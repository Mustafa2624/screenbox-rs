//! Plain broadcast messages: no payload beyond the type itself, or a single scalar.
//!
//! These are the messages a sender uses as a signal ("clear the queue", "a visualizer was chosen") rather than a
//! data transfer. Ported 1:1 from `Screenbox.Core/Messages/`; the doc comments record what each receiver does with it,
//! because "empty message" hides an action.

use std::sync::Arc;

use crate::enums::TrackNavigationDirection;
use crate::models::QueueOrigin;

/// Clears the global play queue and stops playback (`ClearQueueMessage`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ClearQueueMessage;

/// Closes the currently open notification (`CloseNotificationMessage`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CloseNotificationMessage;

/// A fatal error the user must be told about (`CriticalErrorMessage`).
///
/// Upstream raises it for conditions like "no GPU device" and "libvlc failed to load"; the app shows a dialog and
/// exits. `message` is already localized by the raiser, so the message carries text, not a key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CriticalErrorMessage {
    /// The text to show.
    pub message: String,
}

impl CriticalErrorMessage {
    /// Creates the message (`new CriticalErrorMessage(message)`).
    #[must_use]
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

/// A drag-and-drop of files or a link onto the window (`DragDropMessage`).
///
/// Upstream carries a WinRT `DataPackageView`, which is a platform handle the core cannot name. The port carries the
/// payload the receiver actually needs — file paths and/or a web link — as plain data, because the platform layer
/// (P8) is what reads the OS drop event and builds this message.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DragDropMessage {
    /// Dropped files and folders, in drop order.
    pub files: Vec<std::path::PathBuf>,
    /// A dropped link, when the payload was a URI rather than files.
    pub web_link: Option<String>,
}

impl DragDropMessage {
    /// Creates a message from dropped files (`new DragDropMessage(data)` for a file payload).
    #[must_use]
    pub fn files(files: Vec<std::path::PathBuf>) -> Self {
        Self {
            files,
            web_link: None,
        }
    }

    /// Creates a message from a dropped link.
    #[must_use]
    pub fn web_link(link: impl Into<String>) -> Self {
        Self {
            files: Vec::new(),
            web_link: Some(link.into()),
        }
    }

    /// True when there is nothing to handle.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.files.is_empty() && self.web_link.is_none()
    }
}

/// Signals that the queue's next/previous availability may have changed (`QueueCanNavigateChangedMessage`).
///
/// A signal, not data: the receiver re-asks the coordinator for `CanNext`/`CanPrevious`, which is cheaper than
/// carrying two booleans that could go stale between send and handling.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct QueueCanNavigateChangedMessage;

/// Asks the library coordinator to rescan a folder (`RefreshFolderMessage`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RefreshFolderMessage;

/// Resets the playback session of the current item (`ResetPlaybackSessionMessage`).
///
/// Sent when the current item changes, so the player drops per-item state (buffer, subtitles, position) before the
/// new item is loaded.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ResetPlaybackSessionMessage;

/// Asks the shell to toggle the player page's visibility (`TogglePlayerVisibilityMessage`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TogglePlayerVisibilityMessage;

/// Asks the player to toggle play/pause (`TogglePlayPauseMessage`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TogglePlayPauseMessage {
    /// Whether to also show the OSD badge (`ShowBadge`).
    pub show_badge: bool,
}

impl TogglePlayPauseMessage {
    /// Creates the message (`new TogglePlayPauseMessage(showBadge)`).
    #[must_use]
    pub const fn new(show_badge: bool) -> Self {
        Self { show_badge }
    }
}

/// Asks the player to step to the next or previous track (`TrackNavigationMessage`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrackNavigationMessage {
    /// Which way to step (`Direction`).
    pub direction: TrackNavigationDirection,
}

impl TrackNavigationMessage {
    /// Creates the message.
    #[must_use]
    pub const fn new(direction: TrackNavigationDirection) -> Self {
        Self { direction }
    }
}

/// Reports that the active audio visualizer changed (`VisualizerChangedMessage`).
///
/// An empty `path` means "none" or "the default", which is why the field is a `String` and not an `Option`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VisualizerChangedMessage {
    /// Path of the selected visualizer, or `""`.
    pub path: String,
}

impl VisualizerChangedMessage {
    /// Creates the message.
    #[must_use]
    pub fn new(path: impl Into<String>) -> Self {
        Self { path: path.into() }
    }
}

/// Reports that a new queue origin started (`QueueSessionStartedMessage`).
///
/// Broadcast when a queue begins, upgrades from one file to a folder collection, or advances a track in an
/// individually tracked queue. `replaced_entry_id` tells the recent tracker which entry this one supersedes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueueSessionStartedMessage<M> {
    /// The origin that started.
    pub origin: QueueOrigin,
    /// The media that started it, when there is one.
    pub media: Option<Arc<M>>,
    /// The recent entry this session replaces, when it upgrades an existing one.
    pub replaced_entry_id: Option<String>,
}

impl<M> QueueSessionStartedMessage<M> {
    /// Creates the message (`new QueueSessionStartedMessage(origin, media, replacedEntryId)`).
    #[must_use]
    pub const fn new(origin: QueueOrigin, media: Option<Arc<M>>, replaced_entry_id: Option<String>) -> Self {
        Self {
            origin,
            media,
            replaced_entry_id,
        }
    }
}

/// Overrides how long the player controls stay visible (`OverrideControlsHideDelayMessage`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OverrideControlsHideDelayMessage {
    /// Delay in seconds (`Delay`).
    pub delay: i32,
}

impl OverrideControlsHideDelayMessage {
    /// Creates the message.
    #[must_use]
    pub const fn new(delay: i32) -> Self {
        Self { delay }
    }
}

/// Reports that the queue's playback state changed (`QueuePlaybackStateChangedMessage`).
///
/// `state` is the same snapshot [`QueuePlaybackStateRequestMessage`](super::QueuePlaybackStateRequestMessage) replies
/// with, broadcast so listeners need not poll.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueuePlaybackStateChangedMessage<M> {
    /// The new state.
    pub state: super::QueuePlaybackState<M>,
}

impl<M> QueuePlaybackStateChangedMessage<M> {
    /// Creates the message.
    #[must_use]
    pub const fn new(state: super::QueuePlaybackState<M>) -> Self {
        Self { state }
    }
}

/// Updates the playback options of a media item (`UpdateMediaOptionsMessage`).
///
/// `options` is the libvlc `:option` string (already parsed upstream by `MediaViewModel.Options`); the coordinator
/// applies it to the queue slot and reloads if it is the current item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateMediaOptionsMessage<M> {
    /// The media to update.
    pub media: Arc<M>,
    /// The new option string.
    pub options: String,
}

impl<M> UpdateMediaOptionsMessage<M> {
    /// Creates the message.
    #[must_use]
    pub fn new(media: Arc<M>, options: impl Into<String>) -> Self {
        Self {
            media,
            options: options.into(),
        }
    }
}
