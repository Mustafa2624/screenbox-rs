//! Small value types the playback contract carries instead of WinRT structs.
//!
//! Two upstream types come from WinRT rather than `Screenbox.Core`:
//!
//! | Upstream | Port | Notes |
//! |---|---|---|
//! | `Windows.Foundation.Rect` (`NormalizedSourceRect`) | [`Rect`] | normalized crop rectangle, default `(0, 0, 1, 1)` |
//! | `Windows.Devices.Enumeration.DeviceInformation` (`AudioDevice`) | [`AudioDevice`] | the id and name the UI shows |
//!
//! Both are plain values because the core cannot reference WinRT, and because the playback backend
//! (`screenbox-vlc`) is the only thing that ever needs the platform handle behind them.

/// A normalized source rectangle (`Windows.Foundation.Rect`).
///
/// `VlcMediaPlayer.NormalizedSourceRect` is the video crop: the default `(0, 0, 1, 1)` means "no crop" and clears
/// libvlc's crop geometry, any other value is turned into a `"{width}:{height}"` crop ratio computed from the
/// natural video size. The fields are normalized to `0.0..=1.0` by construction upstream; the port does not clamp
/// because the setter's only use is the crop geometry, which libvlc validates itself.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    /// Left edge.
    pub x: f64,
    /// Top edge.
    pub y: f64,
    /// Width.
    pub width: f64,
    /// Height.
    pub height: f64,
}

impl Default for Rect {
    /// `Default` is the full frame, matching `_defaultSourceRect`.
    fn default() -> Self {
        Self::FULL
    }
}

impl Rect {
    /// The rectangle `(0, 0, 1, 1)`, which upstream stores in `_defaultSourceRect` and compares against
    /// (`NormalizedSourceRect = default` means "no crop").
    pub const FULL: Self = Self {
        x: 0.0,
        y: 0.0,
        width: 1.0,
        height: 1.0,
    };

    /// Creates a rectangle from its four fields (`new Rect(x, y, width, height)`).
    #[must_use]
    pub const fn new(x: f64, y: f64, width: f64, height: f64) -> Self {
        Self { x, y, width, height }
    }

    /// True when this is [`Self::FULL`] (`value == _defaultSourceRect`).
    ///
    /// Upstream uses `Rect`'s value equality, so a rectangle that merely covers the frame (`0,0,1,1`) counts as
    /// "no crop" even if it was built by hand.
    #[must_use]
    pub fn is_full(self) -> bool {
        self == Self::FULL
    }
}

/// An audio output device (`Windows.Devices.Enumeration.DeviceInformation`).
///
/// Upstream's `IMediaPlayer.AudioDevice` carries a WinRT device object whose `Id` is what libvlc's
/// `SetOutputDevice` takes and whose `Name` is what the settings page lists. On Linux the id is whatever the audio
/// backend reports (a PulseAudio/PipeWire sink name for VLC), and the display name is resolved separately, so the
/// port keeps exactly those two strings.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct AudioDevice {
    id: String,
    name: String,
}

impl AudioDevice {
    /// Creates a device from its id and display name (`new DeviceInformation(id, name)`).
    #[must_use]
    pub fn new(id: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
        }
    }

    /// The backend identifier handed to `SetOutputDevice` (`DeviceInformation.Id`).
    #[must_use]
    pub fn id(&self) -> &str {
        &self.id
    }

    /// The name the UI shows (`DeviceInformation.Name`).
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_rect_is_the_full_frame() {
        // VlcMediaPlayer keeps `_defaultSourceRect = new Rect(0, 0, 1, 1)` and clears the crop when set to it.
        assert_eq!(Rect::default(), Rect::FULL);
        assert_eq!(
            Rect::new(0.0, 0.0, 1.0, 1.0),
            Rect {
                x: 0.0,
                y: 0.0,
                width: 1.0,
                height: 1.0
            }
        );
        assert!(Rect::FULL.is_full());
        assert!(!Rect::new(0.0, 0.0, 0.5, 1.0).is_full());
    }

    #[test]
    fn audio_device_keeps_the_id_and_name_the_ui_needs() {
        let device = AudioDevice::new("alsa_output.pci-0000_00_1f.3.analog-stereo", "Built-in Audio");
        assert_eq!(device.id(), "alsa_output.pci-0000_00_1f.3.analog-stereo");
        assert_eq!(device.name(), "Built-in Audio");
    }
}
