//! Engine-neutral playback contracts and the play-queue buffer window.
//!
//! Upstream's playback layer is split along one line: everything above `VlcMediaPlayer` is engine-agnostic
//! (`IMediaPlayer`, `IPlaybackItem`, the track models, `PlayQueueBufferManager`) and everything at or below it is
//! libvlc. The port keeps exactly that line — this module is the half above it, and `screenbox-vlc` (P4-B3) is the
//! half below.
//!
//! | Module | Upstream | Contents |
//! |---|---|---|
//! | [`traits`] | `IMediaPlayer`, `IPlaybackItem`, `IPlayerService` | [`MediaPlayer`], [`PlaybackItem`], [`PlayerService`] |
//! | [`events`] | the eighteen `IMediaPlayer` events | [`MediaPlayerEvent`] + the subscription guard |
//! | [`tracks`] | `MediaTrack`, `AudioTrack`, `VideoTrack`, `SubtitleTrack`, `SingleSelectTrackList<T>`, `ISubtitleTrackList` | same names |
//! | [`state`] | `Windows.Foundation.Rect`, `DeviceInformation` | [`Rect`], [`AudioDevice`] |
//! | [`buffer`] | `PlayQueueBufferManager`, `QueueService.GetMediaBufferIndices` | [`PlayQueueBufferManager`], [`media_buffer_indices`] |
//! | [`dialog`] | `VlcDialogHandler` minus libvlc | [`handle_error`], [`handle_login_async`], [`handle_question_async`] |
//!
//! # What is deliberately not here
//!
//! - **libvlc.** No type in this module names libvlc; `scripts/check-deps.sh` fails the build if one does. The
//!   backend maps its raw `PlayerEvent` stream onto [`MediaPlayerEvent`] and implements the traits.
//! - **Async.** `PlaybackItem::wait_for_parsed` and `expand_sub_items` are synchronous. The core has no async
//!   runtime, and both are called from the blocking pool.
//! - **WinRT storage.** `IStorageFile` parameters are [`MediaFile`](crate::models::MediaFile) paths.
//!
//! # Threading model
//!
//! `MediaPlayer` is `!Send` on purpose (see [`traits`]), [`PlaybackItem`] is `Send + Sync`, and
//! [`MediaPlayerEvent`] handlers run on the thread that raised them — for the backend, a libvlc native thread.
//! Consumers marshal onto the UI thread with [`Dispatcher`](crate::dispatch::Dispatcher) exactly as upstream does
//! with `DispatcherQueue.TryEnqueue`.
//!
//! # Units
//!
//! Times are [`TimeSpan`](crate::time::TimeSpan); volume and buffering progress are `0.0..=1.0`; playback rate is a
//! multiplier; audio and subtitle delays are **milliseconds** (upstream's `double` properties are in seconds), and
//! libvlc's microseconds never escape `screenbox-vlc`.

pub mod buffer;
pub mod dialog;
pub mod events;
pub mod state;
pub mod tracks;
pub mod traits;

pub use buffer::{
    BufferQueueSlot, DEFAULT_BUFFER_SIZE, PlayQueueBufferManager, QueueMedia, media_buffer_indices,
    media_buffer_indices_with_size,
};
pub use dialog::{
    DialogReply, LoginPrompt, QuestionPrompt, handle_error, handle_login_async, handle_question_async,
    send_dialog_request,
};
pub use events::{EventListenerStore, MediaPlayerEvent, MediaPlayerSubscription, PlayerEventHandler};
pub use state::{AudioDevice, Rect};
pub use tracks::{
    AudioTrack, DefaultSubtitleTrackList, MediaTrack, MediaTrackKind, PendingSubtitle, SelectedIndexListener,
    SingleSelectTrackList, SubtitleTrack, SubtitleTrackList, VideoTrack, full_label,
};
pub use traits::{MediaPlayer, PlaybackItem, PlaybackItemError, PlayerService};
