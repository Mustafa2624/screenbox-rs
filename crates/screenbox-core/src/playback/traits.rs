//! The engine-neutral playback contracts (`IMediaPlayer`, `IPlaybackItem`, `IPlayerService`).
//!
//! `screenbox-core` owns these traits; `screenbox-vlc` (P4-B3) implements them over libvlc, and the test doubles in
//! [`crate::testing`] implement them without an engine. Nothing here mentions a libvlc type, and
//! `scripts/check-deps.sh` keeps it that way.
//!
//! # Why every method takes `&self`
//!
//! `IMediaPlayer` is a mutable C# object, but the port shares one handle between the player context, the buffer
//! manager and the view models, and libvlc mutates its own state from native threads regardless of what the Rust
//! side holds. Implementing the trait over interior mutability (`Mutex`/`Cell` inside the backend) makes that visible
//! instead of pretending only one caller exists, and it keeps the trait object-safe for `dyn MediaPlayer`.
//!
//! # Thread affinity
//!
//! `MediaPlayer` is deliberately **not** `Send + Sync`. A libvlc player handle must be created, driven and dropped on
//! one thread (see `screenbox-vlc::handle`), and encoding that in the trait would force every implementation—including
//! the scripted test double—to be thread-safe for a use that does not exist. The player is owned by one place
//! (`PlayerContext<P>`), passed as `&dyn MediaPlayer` to whoever needs it on that thread, and events travel out
//! through [`MediaPlayerEvent`](crate::playback::MediaPlayerEvent) instead of the handle travelling between threads.
//!
//! [`PlaybackItem`], by contrast, **is** `Send + Sync`: the buffer manager caches items and hands them to the UI
//! thread, and a track list is read from whichever thread needs it.

use std::any::Any;
use std::sync::Arc;

use crate::helpers::CancellationToken;
use crate::media_source::{ExpandedMediaItem, MediaSource};
use crate::models::{ChapterCue, MediaFile};
use crate::services::{PlaybackMetadataItem, SnapshotSource};
use crate::time::TimeSpan;

use super::events::{EventListenerStore, MediaPlayerSubscription, PlayerEventHandler};
use super::state::{AudioDevice, Rect};
use super::tracks::{AudioTrack, SingleSelectTrackList, SubtitleTrackList, VideoTrack};
use crate::enums::MediaPlaybackState;

/// A media player (`IMediaPlayer`).
///
/// The surface is upstream's, minus the WinRT types: a `DeviceInformation` audio device becomes an [`AudioDevice`],
/// a `Rect` stays a [`Rect`], a `StorageFile` becomes a [`MediaFile`], and the eighteen events become
/// [`MediaPlayerEvent`](super::events::MediaPlayerEvent) on one subscription call.
///
/// Units are upstream's: [`position`](Self::position)/[`natural_duration`](Self::natural_duration) are [`TimeSpan`],
/// [`volume`](Self::volume) and [`buffering_progress`](Self::buffering_progress) are `0.0..=1.0`,
/// [`playback_rate`](Self::playback_rate) is a multiplier, and the two delays are **milliseconds** — upstream's
/// `double` properties are in seconds, but a millisecond is the resolution libvlc actually stores, so the port keeps
/// whole milliseconds and a round trip cannot drift.
/// The libvlc conversions (percent for volume, microseconds for delays and times) belong to `screenbox-vlc`.
pub trait MediaPlayer {
    /// Whether playback can be paused right now (`CanPause`).
    fn can_pause(&self) -> bool;

    /// Whether the media can be seeked right now (`CanSeek`).
    fn can_seek(&self) -> bool;

    /// True when audio output is muted (`IsMuted`).
    fn is_muted(&self) -> bool;

    /// Mutes or unmutes (`IsMuted = value`).
    fn set_is_muted(&self, muted: bool);

    /// Whether the current item restarts when it ends (`IsLoopingEnabled`).
    fn is_looping_enabled(&self) -> bool;

    /// Turns looping on or off (`IsLoopingEnabled = value`).
    fn set_is_looping_enabled(&self, looping: bool);

    /// The audio output device (`AudioDevice`).
    ///
    /// Upstream's getter always answers `None` (`// TODO: Implement AudioDevice getter`); the port keeps that
    /// behaviour instead of inventing a value the backend cannot report yet.
    fn audio_device(&self) -> Option<AudioDevice>;

    /// Selects the audio output device (`AudioDevice = value`).
    ///
    /// Upstream resolves `value?.Id ?? OutputDevice` and returns early when both are missing; the backend keeps that
    /// rule, so passing `None` means "the default device", not "unset".
    fn set_audio_device(&self, device: Option<AudioDevice>);

    /// The current playback state (`PlaybackState`); never `Stopped`, which libvlc's stop maps to `None`.
    fn playback_state(&self) -> MediaPlaybackState;

    /// How far buffering has got, `0.0..=1.0` (`BufferingProgress`).
    fn buffering_progress(&self) -> f64;

    /// The video height in pixels (`NaturalVideoHeight`), `0` when there is no video.
    fn natural_video_height(&self) -> u32;

    /// The video width in pixels (`NaturalVideoWidth`), `0` when there is no video.
    fn natural_video_width(&self) -> u32;

    /// The playback position (`Position`).
    fn position(&self) -> TimeSpan;

    /// Seeks to `position` (`Position = value`).
    fn set_position(&self, position: TimeSpan);

    /// The media's duration (`NaturalDuration`), zero until it is known.
    fn natural_duration(&self) -> TimeSpan;

    /// The chapter containing the playback position (`Chapter`), `None` when the media has no chapters.
    fn chapter(&self) -> Option<ChapterCue>;

    /// The playback rate (`PlaybackRate`), a multiplier; `1.0` is normal speed.
    fn playback_rate(&self) -> f64;

    /// Sets the playback rate (`PlaybackRate = value`).
    fn set_playback_rate(&self, rate: f64);

    /// The audio delay in milliseconds (`AudioDelay`, which is in seconds upstream).
    fn audio_delay(&self) -> f64;

    /// Sets the audio delay in milliseconds (`AudioDelay = value`).
    fn set_audio_delay(&self, delay: f64);

    /// The subtitle delay in milliseconds (`SubtitleDelay`, which is in seconds upstream).
    fn subtitle_delay(&self) -> f64;

    /// Sets the subtitle delay in milliseconds (`SubtitleDelay = value`).
    fn set_subtitle_delay(&self, delay: f64);

    /// The normalized crop rectangle (`NormalizedSourceRect`); [`Rect::FULL`] means no crop.
    fn normalized_source_rect(&self) -> Rect;

    /// Sets the normalized crop rectangle (`NormalizedSourceRect = value`).
    fn set_normalized_source_rect(&self, rect: Rect);

    /// The output volume, `0.0..=1.0` (`Volume`).
    fn volume(&self) -> f64;

    /// Sets the output volume, `0.0..=1.0` (`Volume = value`).
    fn set_volume(&self, volume: f64);

    /// The item currently loaded (`PlaybackItem`).
    fn playback_item(&self) -> Option<Arc<dyn PlaybackItem>>;

    /// Loads an item, `None` unloads the current one (`PlaybackItem = value`).
    ///
    /// The backend stops playback when given `None` and rejects an item it did not create (`NotSupportedException`
    /// upstream, a silent no-op here — a trait method cannot throw, and no caller passes a foreign item).
    fn set_playback_item(&self, item: Option<Arc<dyn PlaybackItem>>);

    /// Stops playback and releases the player (`Close`).
    fn close(&self);

    /// Starts or resumes playback (`Play`).
    fn play(&self);

    /// Pauses playback (`Pause`).
    fn pause(&self);

    /// Advances by one frame (`StepForwardOneFrame`).
    fn step_forward_one_frame(&self);

    /// Rewinds by one frame (`StepBackwardOneFrame`).
    fn step_backward_one_frame(&self);

    /// Adds an external subtitle (`AddSubtitle(file, select)`); `select` is upstream's optional `true`.
    fn add_subtitle(&self, file: &MediaFile, select: bool);

    /// Moves to the next chapter (`NextChapter`); false when there is none.
    fn next_chapter(&self) -> bool;

    /// Moves to the previous chapter (`PreviousChapter`); false when there is none.
    fn previous_chapter(&self) -> bool;

    /// Captures the current frame into `destination_folder_path` (`TryTakeSnapshot`).
    ///
    /// `width`/`height` of `0` keep the video's size, like upstream's optional parameters.
    fn try_take_snapshot(&self, destination_folder_path: &str, width: u32, height: u32) -> bool;

    /// The listener table the implementation raises events through.
    ///
    /// Exposed so [`subscribe`](Self::subscribe) can be a provided method over `dyn MediaPlayer`; the backend only
    /// has to own the store and call `emit`.
    fn events(&self) -> &EventListenerStore;

    /// The concrete type, for the backend's downcast (`is VlcMediaPlayer`).
    fn as_any(&self) -> &dyn Any;

    /// Registers an event handler (`event += handler`); dropping the guard unregisters it.
    fn subscribe(&self, handler: PlayerEventHandler) -> MediaPlayerSubscription {
        self.events().subscribe(handler)
    }
}

impl<T: MediaPlayer + ?Sized> SnapshotSource for T {
    /// `SaveSnapshotAsync` only needs the frame capture half of the player contract.
    fn try_take_snapshot(&self, destination_folder_path: &str) -> bool {
        MediaPlayer::try_take_snapshot(self, destination_folder_path, 0, 0)
    }
}

/// A loaded media item (`IPlaybackItem : IDisposable`).
///
/// Upstream disposes the item with `using`/`Dispose()`, and `PlayQueueBufferManager` calls `Dispose()` when an item
/// slides out of the buffer window. The port keeps an explicit [`dispose`](Self::dispose) for that call site and
/// asks implementations to make it idempotent; implementations also release the native handle in `Drop` so a missed
/// call is not a leak (libvlc's `Media` is reference-counted, so double release is safe).
///
/// `wait_for_parsed` and `expand_sub_items` are synchronous: upstream returns tasks, but the core has no async
/// runtime and both are called from the blocking pool. They return a plain value — `false`/an empty vector — when
/// the timeout expires or the token is cancelled, which is how upstream's `OperationCanceledException` is folded
/// into the caller's existing "parsing failed" path.
pub trait PlaybackItem: Send + Sync + 'static {
    /// The source being played (`Source`).
    fn source(&self) -> &Arc<dyn MediaSource>;

    /// The media's duration (`Duration`), `None` while unknown.
    fn duration(&self) -> Option<TimeSpan>;

    /// The audio tracks (`AudioTracks`); starts with index `0` selected.
    fn audio_tracks(&self) -> &SingleSelectTrackList<AudioTrack>;

    /// The video tracks (`VideoTracks`); starts with index `0` selected.
    fn video_tracks(&self) -> &SingleSelectTrackList<VideoTrack>;

    /// The subtitle tracks (`SubtitleTracks`); starts with index `-1` selected (subtitles off).
    fn subtitle_tracks(&self) -> &dyn SubtitleTrackList;

    /// The media's chapters (`Chapters`), in playback order.
    fn chapters(&self) -> &[ChapterCue];

    /// Waits for the media to be parsed (`WaitForParsedAsync`).
    ///
    /// Returns `true` once parsing finished, `false` on timeout or cancellation.
    fn wait_for_parsed(&self, timeout: TimeSpan, cancellation_token: &CancellationToken) -> bool;

    /// Expands a container into its children (`ExpandSubItemsAsync`).
    ///
    /// Returns an empty vector on timeout, cancellation or a non-container source.
    fn expand_sub_items(
        &self,
        timeout: TimeSpan,
        cancellation_token: &CancellationToken,
    ) -> Vec<ExpandedMediaItem>;

    /// Releases the native media (`Dispose`); idempotent.
    fn dispose(&self);

    /// Whether [`dispose`](Self::dispose) has run (`_isDisposed`).
    fn is_disposed(&self) -> bool;

    /// The concrete type, for the backend's downcast (`is VlcPlaybackItem`).
    fn as_any(&self) -> &dyn Any;
}

impl<T: PlaybackItem + ?Sized> PlaybackMetadataItem for T {
    /// `screenbox-vlc` reads metadata from the backend's concrete item after [`PlaybackItem::as_any`].
    fn source(&self) -> &dyn MediaSource {
        PlaybackItem::source(self).as_ref()
    }

    /// Forwards the backend downcast.
    fn as_any(&self) -> &dyn Any {
        PlaybackItem::as_any(self)
    }
}

/// Why the playback engine reported an item creation failure (`IPlayerService.CreatePlaybackItem` throwing).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PlaybackItemError {
    /// The source is not one the backend can play (`NotSupportedException`).
    #[error("the playback engine does not support this source")]
    UnsupportedSource,
    /// The engine refused the media (`ArgumentOutOfRangeException`, a libvlc failure).
    #[error("{0}")]
    Engine(String),
}

/// Creates players and playback items (`IPlayerService`).
///
/// Upstream resolves this from the DI container; the port passes it to whoever needs it, so `screenbox-core` never
/// knows which engine is behind it. `screenbox-vlc` implements it in P4-B3; the buffer manager only calls
/// [`create_playback_item`](Self::create_playback_item).
///
/// `initialize`/`dispose_player` are on the trait because upstream has them and the app's startup path calls them,
/// but P4-B2 only needs item creation. The trait is not `Send`/`Sync`: a player is created and dropped on one thread.
pub trait PlayerService {
    /// Creates the engine's player handle (`Initialize(swapChainOptions)`).
    ///
    /// `None` means initialization failed; upstream throws `VLCException` and the caller retries without the swap
    /// chain options, which is a decision the caller makes.
    fn initialize(&self, swap_chain_options: &[String]) -> Option<Arc<dyn MediaPlayer>>;

    /// Creates a playback item for `source` (`CreatePlaybackItem(player, source, options)`).
    ///
    /// The returned item is owned by the caller, which must [`dispose`](PlaybackItem::dispose) it.
    fn create_playback_item(
        &self,
        player: &dyn MediaPlayer,
        source: &Arc<dyn MediaSource>,
        options: &[String],
    ) -> Result<Arc<dyn PlaybackItem>, PlaybackItemError>;

    /// Releases a player created by [`initialize`](Self::initialize) (`DisposePlayer`).
    fn dispose_player(&self, player: Arc<dyn MediaPlayer>);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_source_rect_is_full_frame() {
        assert_eq!(Rect::FULL.width, 1.0);
        assert_eq!(Rect::FULL.height, 1.0);
    }

    #[test]
    fn a_playback_item_error_carries_the_engine_message() {
        let error = PlaybackItemError::Engine("libvlc could not open the media".to_string());
        assert_eq!(error.to_string(), "libvlc could not open the media");
        assert_eq!(
            PlaybackItemError::UnsupportedSource.to_string(),
            "the playback engine does not support this source"
        );
    }
}
