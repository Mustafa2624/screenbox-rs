//! Playback-related enums.

use super::int_enum::csharp_enum;

csharp_enum! {
    /// The engine-neutral playback state (`Windows.Media.Playback.MediaPlaybackState`).
    ///
    /// Upstream takes this from WinRT rather than declaring it, and the interface in `Screenbox.Core` exposes it
    /// directly (`IMediaPlayer.PlaybackState`, `PlaybackStateChanged`). It has **five** members — there is no
    /// `Stopped`: `VlcMediaPlayer` maps libvlc's `Stopped`/`EndReached` to [`Self::None`]
    /// (`VlcMediaPlayer.cs:293,338,414`), so "stopped" and "nothing loaded" are the same state.
    ///
    /// The discriminants are the WinRT declaration order. They are not persisted anywhere, but keeping the exact
    /// values means a future interop boundary or a log line matches the Windows SDK.
    pub enum MediaPlaybackState {
        /// Nothing is loaded, or playback stopped.
        None = 0,
        /// The media is opening.
        Opening = 1,
        /// The media is buffering.
        Buffering = 2,
        /// The media is playing.
        Playing = 3,
        /// The media is paused.
        Paused = 4,
    }
}

impl MediaPlaybackState {
    /// True while the player is doing something that should keep the display awake
    /// (`PlayerElementViewModel.UpdateDisplayRequest`: `Playing`, `Buffering` or `Opening`).
    #[must_use]
    pub const fn keeps_display_awake(self) -> bool {
        matches!(self, Self::Playing | Self::Buffering | Self::Opening)
    }

    /// True for [`Self::Playing`] or [`Self::Opening`], which `PlayerControlsViewModel` treats as "the play button
    /// shows pause" (`IsPlaying = state is Playing or Opening`).
    #[must_use]
    pub const fn is_playing_or_opening(self) -> bool {
        matches!(self, Self::Playing | Self::Opening)
    }
}

csharp_enum! {
    /// The playback action just taken, used to decide which on-screen display to show
    /// (`Screenbox.Core.Enums.PlaybackActionKind`).
    ///
    /// Brightness actions are commented out upstream and are not ported. The numeric values are unpersisted; the
    /// order is kept because `PlayerPageViewModel` maps actions to OSD messages positionally.
    pub enum PlaybackActionKind {
        /// No action.
        None = 0,
        /// Play/pause toggled.
        PlayPause = 1,
        /// Rewound.
        Rewind = 2,
        /// Fast-forwarded.
        FastForward = 3,
        /// Volume decreased.
        DecreaseVolume = 4,
        /// Volume increased.
        IncreaseVolume = 5,
        /// Playback rate decreased.
        DecreaseRate = 6,
        /// Playback rate increased.
        IncreaseRate = 7,
        /// Moved to the previous track.
        PreviousTrack = 8,
        /// Moved to the next track.
        NextTrack = 9,
        /// Moved to the previous chapter.
        PreviousChapter = 10,
        /// Moved to the next chapter.
        NextChapter = 11,
    }
}

csharp_enum! {
    /// What an on-screen display update announces (`Screenbox.Core.Enums.PlaybackCommandKind`).
    ///
    /// Upstream's `None` member is commented out; `Play` is therefore value 0.
    pub enum PlaybackCommandKind {
        /// Playing.
        Play = 0,
        /// Paused.
        Pause = 1,
        /// Stopped.
        Stop = 2,
        /// Rewinding.
        Rewind = 3,
        /// Fast-forwarding.
        FastForward = 4,
        /// Next track.
        Next = 5,
        /// Previous track.
        Previous = 6,
        /// Next chapter.
        NextChapter = 7,
        /// Previous chapter.
        PreviousChapter = 8,
        /// Volume changed.
        Volume = 9,
        /// Muted or unmuted.
        Mute = 10,
        /// Playback rate raised.
        RateUp = 11,
        /// Playback rate lowered.
        RateDown = 12,
        /// Aspect ratio changed.
        AspectRatio = 13,
        /// Video scale changed.
        Scale = 14,
        /// Subtitle track changed.
        Subtitle = 15,
        /// Subtitles turned off.
        SubtitleOff = 16,
    }
}

csharp_enum! {
    /// Which track a navigation command steps to (`Screenbox.Core.Enums.TrackNavigationDirection`).
    pub enum TrackNavigationDirection {
        /// Forward to the next track.
        Next = 0,
        /// Back to the previous track.
        Previous = 1,
    }
}

csharp_enum! {
    /// How the track picker combines its lists (`Screenbox.Core.Enums.TrackPickerDisplayMode`).
    pub enum TrackPickerDisplayMode {
        /// One list with every track kind.
        Composite = 0,
        /// Audio tracks only.
        Audio = 1,
        /// Subtitle tracks only.
        Subtitle = 2,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn playback_command_kind_starts_at_play_not_none() {
        // The commented-out `None` upstream means `Play` is 0; a `#[repr]` copied without reading would add one.
        assert_eq!(PlaybackCommandKind::Play.as_i32(), 0);
        assert_eq!(PlaybackCommandKind::SubtitleOff.as_i32(), 16);
        assert_eq!(PlaybackCommandKind::COUNT, 17);
    }

    #[test]
    fn media_playback_state_has_five_members_and_no_stopped() {
        // WinRT's enum has no `Stopped`; `VlcMediaPlayer` reports `None` for both. A six-member port would put a
        // variant in `PlaybackStateChanged` that no consumer expects.
        assert_eq!(MediaPlaybackState::None.as_i32(), 0);
        assert_eq!(MediaPlaybackState::Opening.as_i32(), 1);
        assert_eq!(MediaPlaybackState::Buffering.as_i32(), 2);
        assert_eq!(MediaPlaybackState::Playing.as_i32(), 3);
        assert_eq!(MediaPlaybackState::Paused.as_i32(), 4);
        assert_eq!(MediaPlaybackState::COUNT, 5);
        assert_eq!(MediaPlaybackState::from_i32(5), None);
    }

    #[test]
    fn media_playback_state_helpers_match_the_view_model_predicates() {
        // PlayerElementViewModel.UpdateDisplayRequest
        assert!(MediaPlaybackState::Playing.keeps_display_awake());
        assert!(MediaPlaybackState::Buffering.keeps_display_awake());
        assert!(MediaPlaybackState::Opening.keeps_display_awake());
        assert!(!MediaPlaybackState::Paused.keeps_display_awake());
        assert!(!MediaPlaybackState::None.keeps_display_awake());

        // PlayerControlsViewModel: `IsPlaying = state is Playing or Opening`
        assert!(MediaPlaybackState::Playing.is_playing_or_opening());
        assert!(MediaPlaybackState::Opening.is_playing_or_opening());
        assert!(!MediaPlaybackState::Buffering.is_playing_or_opening());
    }

    #[test]
    fn playback_action_kind_keeps_the_gap_at_the_end() {
        assert_eq!(PlaybackActionKind::None.as_i32(), 0);
        assert_eq!(PlaybackActionKind::NextChapter.as_i32(), 11);
        assert_eq!(PlaybackActionKind::COUNT, 12);
    }
}
