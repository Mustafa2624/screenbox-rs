//! Audio output device enumeration and selection (`VlcMediaPlayer` audio-device members).
//!
//! Upstream's `VlcMediaPlayer.AudioDevice` works through WinRT's `DeviceInformation`: the getter is not
//! implemented (`get => null; // TODO: Implement AudioDevice getter`) and the setter resolves
//! `value?.Id ?? VlcPlayer.OutputDevice` and returns early when both are missing before calling
//! `VlcPlayer.SetOutputDevice(id)`. The port keeps the core [`MediaPlayer`](screenbox_core::playback::MediaPlayer)
//! getter as `None` and implements the same selection rule in [`set_output_device`].
//!
//! Linux libvlc exposes its device list through `libvlc_audio_output_device_enum`, which both 3.x and 4.x
//! declare with the same shape (`AudioOutputDevice { p_next, psz_device, psz_description }`); only the module
//! argument of `audio_output_device_set` differs (3.x takes `NULL` for the module, 4.x takes none). The list
//! must be released with `libvlc_audio_output_device_list_release` exactly once; every string is copied out
//! before that call so nothing borrows libvlc memory.

use screenbox_core::playback::AudioDevice;

use crate::abi::Backend;
use crate::handle;

/// Lists the audio output devices libvlc reports for `player` (`libvlc_audio_output_device_enum`).
///
/// On 3.0.24 this is the ALSA/PipeWire device list (the `"null"`, `"default"`, `"pipewire"` and hardware entries);
/// on 4.0.0-dev it is the audio server's device list (two entries on the reference machine). An empty vector means
/// libvlc returned no list.
#[must_use]
pub fn output_devices(player: &handle::MediaPlayer) -> Vec<AudioDevice> {
    let lib = player.lib();
    // SAFETY: the player is alive; the enum call returns either NULL or a list owned by the caller until it is
    // released below.
    let head = unsafe {
        match lib.backend() {
            Backend::Vlc3 => (lib.v3().expect("v3 table").libvlc_audio_output_device_enum)(player.as_ptr()),
            Backend::Vlc4 => (lib.v4().expect("v4 table").libvlc_audio_output_device_enum)(player.as_ptr()),
        }
    };
    if head.is_null() {
        return Vec::new();
    }

    let mut devices = Vec::new();
    let mut current = head;
    while !current.is_null() {
        // SAFETY: `current` is a node of the list just returned by libvlc; it stays valid until the list is
        // released after this loop.
        let node = unsafe { &*current };
        // SAFETY: the strings are NULL or valid NUL-terminated strings owned by the list node, which is alive for
        // the loop body; `c_string_opt` copies them out.
        let id = unsafe { handle::c_string_opt(node.psz_device) }.unwrap_or_default();
        // SAFETY: as above.
        let name = unsafe { handle::c_string_opt(node.psz_description) }.unwrap_or_default();
        devices.push(AudioDevice::new(id, name));
        current = node.p_next;
    }

    // SAFETY: `head` came from `libvlc_audio_output_device_enum` above and is released exactly once here.
    unsafe {
        match lib.backend() {
            Backend::Vlc3 => {
                (lib.v3()
                    .expect("v3 table")
                    .libvlc_audio_output_device_list_release)(head);
            }
            Backend::Vlc4 => {
                (lib.v4()
                    .expect("v4 table")
                    .libvlc_audio_output_device_list_release)(head);
            }
        }
    }

    devices
}

/// The device libvlc currently has selected for `player`, with its name resolved from [`output_devices`].
///
/// `None` when libvlc reports no current device id. A current id that is missing from the enumeration keeps an
/// empty display name rather than dropping the selection.
#[must_use]
pub fn output_device(player: &handle::MediaPlayer) -> Option<AudioDevice> {
    let devices = output_devices(player);
    resolve_current_device(player, &devices)
}

fn resolve_current_device(player: &handle::MediaPlayer, devices: &[AudioDevice]) -> Option<AudioDevice> {
    let id = player.output_device()?;
    let name = devices
        .iter()
        .find(|device| device.id() == id)
        .map(|device| device.name().to_owned())
        .unwrap_or_default();
    Some(AudioDevice::new(id, name))
}

/// A point-in-time view of the audio output devices and the currently selected one.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AudioDeviceSnapshot {
    devices: Vec<AudioDevice>,
    current: Option<AudioDevice>,
}

impl AudioDeviceSnapshot {
    /// Enumerates the audio devices and reads the current selection from `player`.
    #[must_use]
    pub fn capture(player: &handle::MediaPlayer) -> Self {
        let devices = output_devices(player);
        let current = resolve_current_device(player, &devices);
        Self { devices, current }
    }

    /// All output devices reported by libvlc, in libvlc's order.
    #[must_use]
    pub fn devices(&self) -> &[AudioDevice] {
        &self.devices
    }

    /// The currently selected output device, if any.
    #[must_use]
    pub fn current(&self) -> Option<&AudioDevice> {
        self.current.as_ref()
    }
}

/// The difference observed by [`AudioDeviceWatcher::poll`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioDeviceDelta {
    previous: AudioDeviceSnapshot,
    current: AudioDeviceSnapshot,
}

impl AudioDeviceDelta {
    /// The snapshot before the change.
    #[must_use]
    pub fn previous(&self) -> &AudioDeviceSnapshot {
        &self.previous
    }

    /// The new snapshot.
    #[must_use]
    pub fn current(&self) -> &AudioDeviceSnapshot {
        &self.current
    }

    /// Whether the selected output device changed.
    #[must_use]
    pub fn current_device_changed(&self) -> bool {
        self.previous.current != self.current.current
    }

    /// Whether the enumerated device list changed.
    #[must_use]
    pub fn device_list_changed(&self) -> bool {
        self.previous.devices != self.current.devices
    }
}

/// Polling replacement for WinRT's `MediaDevice.DefaultAudioRenderDeviceChanged` watch.
///
/// Upstream subscribes to `MediaDevice.DefaultAudioRenderDeviceChanged` and calls `SetOutputDevice(args.Id)`
/// when the default render device changes. Linux has no direct equivalent: libvlc exposes an
/// `libvlc_MediaPlayerAudioDevice` event (already translated to `PlayerEvent::AudioDeviceChanged` inside the
/// handle layer) but the default-device concept belongs to the audio server (PipeWire/PulseAudio), not libvlc.
/// This watcher lets settings/UI code poll [`Self::poll`] at a low rate (for example once a second or when a
/// device menu opens) and react to changes in the enumerated list or in libvlc's current selection. It does not
/// allocate on the unchanged path beyond what libvlc's enumeration allocates; do not call it per frame.
#[derive(Debug, Clone)]
pub struct AudioDeviceWatcher {
    last: AudioDeviceSnapshot,
}

impl AudioDeviceWatcher {
    /// Captures the baseline snapshot from `player`.
    #[must_use]
    pub fn new(player: &handle::MediaPlayer) -> Self {
        Self {
            last: AudioDeviceSnapshot::capture(player),
        }
    }

    /// The most recently observed snapshot.
    #[must_use]
    pub fn last(&self) -> &AudioDeviceSnapshot {
        &self.last
    }

    /// Re-reads the devices and selection, returning the delta when anything changed.
    pub fn poll(&mut self, player: &handle::MediaPlayer) -> Option<AudioDeviceDelta> {
        self.observe(AudioDeviceSnapshot::capture(player))
    }

    fn observe(&mut self, snapshot: AudioDeviceSnapshot) -> Option<AudioDeviceDelta> {
        if snapshot == self.last {
            return None;
        }
        let previous = std::mem::replace(&mut self.last, snapshot.clone());
        Some(AudioDeviceDelta {
            previous,
            current: snapshot,
        })
    }
}

/// Selects `device`, or the current output device when `device` is `None` (`VlcMediaPlayer.AudioDevice` setter).
///
/// This is the same rule as
/// [`VlcMediaPlayer::set_audio_device`](screenbox_core::playback::MediaPlayer::set_audio_device): `device?.Id ??
/// OutputDevice`, with no call when neither is known. `None` therefore means "keep the current device", not
/// "unset".
pub fn set_output_device(player: &handle::MediaPlayer, device: Option<&AudioDevice>) {
    let device_id = device
        .map(|device| device.id().to_owned())
        .or_else(|| player.output_device());
    if let Some(device_id) = device_id {
        player.set_output_device(&device_id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snapshot(current: Option<AudioDevice>, names: &[(&str, &str)]) -> AudioDeviceSnapshot {
        let devices = names
            .iter()
            .map(|(id, name)| AudioDevice::new(*id, *name))
            .collect();
        AudioDeviceSnapshot { devices, current }
    }

    #[test]
    fn watcher_reports_no_delta_when_nothing_changed() {
        let a = AudioDevice::new("a", "Speaker A");
        let base = snapshot(Some(a), &[("a", "Speaker A"), ("b", "Speaker B")]);
        let mut watcher = AudioDeviceWatcher { last: base.clone() };
        assert_eq!(watcher.last(), &base);
        assert!(watcher.observe(base).is_none());
    }

    #[test]
    fn watcher_reports_current_device_changes() {
        let a = AudioDevice::new("a", "Speaker A");
        let b = AudioDevice::new("b", "Speaker B");
        let base = snapshot(Some(a.clone()), &[("a", "Speaker A"), ("b", "Speaker B")]);
        let mut watcher = AudioDeviceWatcher { last: base.clone() };
        let next = snapshot(Some(b.clone()), &[("a", "Speaker A"), ("b", "Speaker B")]);
        let delta = watcher.observe(next.clone()).expect("delta");
        assert!(delta.current_device_changed());
        assert!(!delta.device_list_changed());
        assert_eq!(delta.previous(), &base);
        assert_eq!(delta.current(), &next);
        assert_eq!(delta.current().current(), Some(&b));
        assert_eq!(watcher.last(), &next);
        assert!(watcher.observe(next).is_none());
    }

    #[test]
    fn watcher_reports_device_list_changes_separately_from_selection() {
        let a = AudioDevice::new("a", "Speaker A");
        let base = snapshot(Some(a.clone()), &[("a", "Speaker A")]);
        let mut watcher = AudioDeviceWatcher { last: base };
        let next = snapshot(Some(a.clone()), &[("a", "Speaker A"), ("b", "Speaker B")]);
        let delta = watcher.observe(next).expect("delta");
        assert!(!delta.current_device_changed());
        assert!(delta.device_list_changed());
        assert_eq!(delta.current().devices().len(), 2);
    }

    #[test]
    fn watcher_treats_losing_the_current_device_as_a_change() {
        let a = AudioDevice::new("a", "Speaker A");
        let mut watcher = AudioDeviceWatcher {
            last: snapshot(Some(a), &[("a", "Speaker A")]),
        };
        let delta = watcher
            .observe(snapshot(None, &[("a", "Speaker A")]))
            .expect("delta");
        assert!(delta.current_device_changed());
        assert!(!delta.device_list_changed());
        assert!(delta.current().current().is_none());
        assert_eq!(delta.previous().current().map(AudioDevice::id), Some("a"));
    }
}
