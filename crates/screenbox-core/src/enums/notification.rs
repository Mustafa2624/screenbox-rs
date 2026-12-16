//! Notification enums.

use super::int_enum::csharp_enum;

csharp_enum! {
    /// What a notification is about (`Screenbox.Core.Enums.NotificationKind`).
    ///
    /// The port keeps every member even where the Linux behaviour differs, because the value selects the localized
    /// message template and is part of the notification pipeline's contract. Members are grouped exactly as upstream
    /// declares them: access failures, hard failures, successes, then resume.
    pub enum NotificationKind {
        /// No notification.
        None = 0,
        /// The music library could not be accessed.
        MusicLibraryAccessDenied = 1,
        /// The pictures library could not be accessed.
        PicturesLibraryAccessDenied = 2,
        /// The videos library could not be accessed.
        VideosLibraryAccessDenied = 3,
        /// Application initialization failed.
        InitializationFailed = 4,
        /// A file could not be opened.
        FileOpenFailed = 5,
        /// A folder could not be added to the library.
        FolderAddFailed = 6,
        /// A media item could not be loaded.
        MediaLoadFailed = 7,
        /// A subtitle file could not be loaded.
        SubtitleLoadFailed = 8,
        /// A frame could not be saved.
        FrameSaveFailed = 9,
        /// A frame was saved.
        FrameSaved = 10,
        /// A subtitle track was added.
        SubtitleAdded = 11,
        /// A playlist was created.
        PlaylistCreated = 12,
        /// A playlist was deleted.
        PlaylistDeleted = 13,
        /// A playlist was renamed.
        PlaylistRenamed = 14,
        /// Items were added to a playlist.
        PlaylistItemsAdded = 15,
        /// A resume position is available for the media.
        ResumePosition = 16,
    }
}

csharp_enum! {
    /// Notification severity (`Screenbox.Core.Enums.NotificationLevel`).
    ///
    /// Selects the icon and colour; `Info` is the default because it is the first member.
    pub enum NotificationLevel {
        /// Informational.
        Info = 0,
        /// Warning.
        Warning = 1,
        /// Error.
        Error = 2,
        /// Success.
        Success = 3,
    }
}

impl NotificationKind {
    /// True for the kinds that report a failure and therefore always carry [`NotificationLevel::Error`].
    ///
    /// The port needs this when mapping a service error to a notification: the failure kinds are exactly the ones
    /// where a retry hint is useful.
    #[must_use]
    pub const fn is_failure(self) -> bool {
        matches!(
            self,
            Self::MusicLibraryAccessDenied
                | Self::PicturesLibraryAccessDenied
                | Self::VideosLibraryAccessDenied
                | Self::InitializationFailed
                | Self::FileOpenFailed
                | Self::FolderAddFailed
                | Self::MediaLoadFailed
                | Self::SubtitleLoadFailed
                | Self::FrameSaveFailed
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failure_kinds_are_the_first_block_after_none() {
        // Upstream declares the access/failure block, then the successes; this pins the split.
        assert_eq!(NotificationKind::MusicLibraryAccessDenied.as_i32(), 1);
        assert_eq!(NotificationKind::FrameSaveFailed.as_i32(), 9);
        assert_eq!(NotificationKind::FrameSaved.as_i32(), 10);
        assert_eq!(NotificationKind::ResumePosition.as_i32(), 16);
        assert_eq!(NotificationKind::COUNT, 17);
        assert!(!NotificationKind::None.is_failure());
        assert!(!NotificationKind::FrameSaved.is_failure());
        assert!(NotificationKind::MediaLoadFailed.is_failure());
    }

    #[test]
    fn levels_order_from_info_to_success() {
        assert_eq!(NotificationLevel::Info.as_i32(), 0);
        assert_eq!(NotificationLevel::Success.as_i32(), 3);
        assert_eq!(NotificationLevel::default(), NotificationLevel::Info);
    }
}
