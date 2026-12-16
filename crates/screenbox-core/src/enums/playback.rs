//! Playback-related enums.

use super::int_enum::csharp_enum;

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
    fn playback_action_kind_keeps_the_gap_at_the_end() {
        assert_eq!(PlaybackActionKind::None.as_i32(), 0);
        assert_eq!(PlaybackActionKind::NextChapter.as_i32(), 11);
        assert_eq!(PlaybackActionKind::COUNT, 12);
    }
}
