//! The media-transport-controls seam (`ISystemMediaTransportControlsService`).
//!
//! Upstream wires the Windows System Media Transport Controls directly: the coordinator subscribes to
//! `ButtonPressed` and `AutoRepeatModeChangeRequested`, and pushes `IsNextEnabled`/`IsPreviousEnabled`,
//! `AutoRepeatMode` and the display metadata back into the OS widget. On Linux that widget is MPRIS2 (P8-B1), so the
//! coordinator talks to this trait instead and the app supplies either the MPRIS implementation or a fake.
//!
//! The trait deliberately mirrors only the operations the coordinator performs. Everything about how a track is
//! shown (title/artist/caption) is `update_display`, which takes [`TransportDisplay`] so the trait stays object-safe;
//! MPRIS2 resolves artwork from the location.

use crate::enums::MediaPlaybackAutoRepeatMode;

/// A transport-controls button the user pressed (`SystemMediaTransportControlsButton`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransportButton {
    /// "Next track".
    Next,
    /// "Previous track".
    Previous,
    /// "Play" (handled by the player, not the queue).
    Play,
    /// "Pause" (handled by the player, not the queue).
    Pause,
}

/// What the OS media-transport controls show for the current item (`MediaViewModel`'s display half).
///
/// The coordinator fills this from the current slot; MPRIS2 (P8-B1) maps it onto `mpris:trackid`/`xesam:title`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TransportDisplay {
    /// The media's location, which doubles as its identity (`Location`).
    pub location: String,
    /// The display title (`Name`).
    pub title: String,
    /// The caption/subtitle shown under the title (`Caption`), empty when there is none.
    pub caption: String,
}

impl TransportDisplay {
    /// Creates the display value.
    #[must_use]
    pub fn new(location: impl Into<String>, title: impl Into<String>, caption: impl Into<String>) -> Self {
        Self {
            location: location.into(),
            title: title.into(),
            caption: caption.into(),
        }
    }
}

/// The OS media-transport controls the coordinator drives (`SystemMediaTransportControls`).
///
/// Implementations are cheap handles (`&self` everywhere) because the coordinator holds one for the app's lifetime
/// and libvlc/MPRIS callbacks arrive on other threads.
pub trait MediaTransportControls: Send + Sync + 'static {
    /// Enables or disables "next" (`IsNextEnabled`).
    fn set_is_next_enabled(&self, enabled: bool);

    /// Enables or disables "previous" (`IsPreviousEnabled`).
    fn set_is_previous_enabled(&self, enabled: bool);

    /// Sets the OS repeat mode (`AutoRepeatMode`).
    fn set_auto_repeat_mode(&self, mode: MediaPlaybackAutoRepeatMode);

    /// Updates the now-playing display, or clears it for `None` (`UpdateTransportControlsDisplayAsync`).
    ///
    /// It takes [`TransportDisplay`] rather than the media handle so the trait stays object-safe; the coordinator
    /// fills it from the current slot, and an implementation that wants artwork resolves it from `location`.
    fn update_display(&self, display: Option<&TransportDisplay>);

    /// Reports the playback position and duration (`UpdatePlaybackPosition`).
    fn update_playback_position(&self, position_millis: i64, start_millis: i64, end_millis: i64);

    /// Reports the playback status (`UpdatePlaybackStatus`).
    fn update_playback_status(&self, state: crate::enums::MediaPlaybackState);

    /// Closes the transport session (`ClosePlayback`).
    fn close_playback(&self);
}

/// A transport-controls implementation that does nothing, for tests and for the app before MPRIS2 exists.
#[derive(Clone, Copy, Debug, Default)]
pub struct NoopTransportControls;

impl MediaTransportControls for NoopTransportControls {
    fn set_is_next_enabled(&self, _enabled: bool) {}

    fn set_is_previous_enabled(&self, _enabled: bool) {}

    fn set_auto_repeat_mode(&self, _mode: MediaPlaybackAutoRepeatMode) {}

    fn update_display(&self, _display: Option<&TransportDisplay>) {}

    fn update_playback_position(&self, _position_millis: i64, _start_millis: i64, _end_millis: i64) {}

    fn update_playback_status(&self, _state: crate::enums::MediaPlaybackState) {}

    fn close_playback(&self) {}
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};

    use super::*;
    use crate::enums::MediaPlaybackState;

    #[derive(Default)]
    struct RecordingControls {
        next: AtomicBool,
        previous: AtomicBool,
        repeat: AtomicU8,
        displays: Mutex<Vec<Option<String>>>,
        closed: AtomicBool,
    }

    impl MediaTransportControls for RecordingControls {
        fn set_is_next_enabled(&self, enabled: bool) {
            self.next.store(enabled, Ordering::Release);
        }

        fn set_is_previous_enabled(&self, enabled: bool) {
            self.previous.store(enabled, Ordering::Release);
        }

        fn set_auto_repeat_mode(&self, mode: MediaPlaybackAutoRepeatMode) {
            self.repeat.store(mode.as_i32() as u8, Ordering::Release);
        }

        fn update_display(&self, display: Option<&TransportDisplay>) {
            self.displays
                .lock()
                .expect("lock")
                .push(display.map(|display| display.location.clone()));
        }

        fn update_playback_position(&self, _position_millis: i64, _start_millis: i64, _end_millis: i64) {}

        fn update_playback_status(&self, _state: MediaPlaybackState) {}

        fn close_playback(&self) {
            self.closed.store(true, Ordering::Release);
        }
    }

    #[test]
    fn recording_controls_receive_every_push() {
        let controls = RecordingControls::default();
        controls.set_is_next_enabled(true);
        controls.set_is_previous_enabled(false);
        controls.set_auto_repeat_mode(MediaPlaybackAutoRepeatMode::List);

        let display = TransportDisplay::new("https://example.com/song.mp3", "Song", "Artist");
        controls.update_display(Some(&display));
        controls.update_display(None);
        controls.close_playback();

        assert!(controls.next.load(Ordering::Acquire));
        assert!(!controls.previous.load(Ordering::Acquire));
        assert_eq!(controls.repeat.load(Ordering::Acquire), 2);
        assert_eq!(
            *controls.displays.lock().expect("lock"),
            [Some("https://example.com/song.mp3".to_string()), None]
        );
        assert!(controls.closed.load(Ordering::Acquire));
    }

    #[test]
    fn noop_controls_accept_every_call() {
        let controls = NoopTransportControls;
        controls.set_is_next_enabled(true);
        controls.set_auto_repeat_mode(MediaPlaybackAutoRepeatMode::Track);
        controls.update_display(None);
        controls.close_playback();
    }
}
