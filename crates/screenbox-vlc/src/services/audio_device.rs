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
    let id = player.output_device()?;
    let name = output_devices(player)
        .into_iter()
        .find(|device| device.id() == id)
        .map(|device| device.name().to_owned())
        .unwrap_or_default();
    Some(AudioDevice::new(id, name))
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
