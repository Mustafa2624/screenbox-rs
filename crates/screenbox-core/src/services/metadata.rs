//! The two metadata contracts, kept separate on purpose (P2-B3, ADR-0005).
//!
//! Upstream splits metadata extraction into two interfaces because the two answers come from different places and
//! fail differently:
//!
//! | Upstream | Rust | Implementation | Owner |
//! |---|---|---|---|
//! | `ISourceMetadataService` | [`SourceMetadataService`] | `StorageMetadataService` (file/tag probing) | `screenbox-media` |
//! | `IPlaybackMetadataService` | [`PlaybackMetadataService`] | `VlcMetadataService` (live libvlc item) | `screenbox-vlc` (P4-B4) |
//!
//! `MediaViewModel.LoadDetailsAsync` is overloaded on both: the list/grid path asks the source service, the player
//! and properties path asks the playback service once an item is buffered or playing. A file's tags can be stale
//! (edited after indexing) and a stream's tags only exist inside libvlc, so the port keeps both seams instead of
//! collapsing them into "probe this thing".
//!
//! # Synchronous by contract
//!
//! Both methods block on I/O (a file read, a libvlc parse). Upstream they are `Task`-returning and run on the
//! thread pool; the port returns plain values and the caller runs them on the blocking pool. This is the same
//! arrangement as [`FilesService`](super::FilesService) and keeps `screenbox-core` free of an async runtime.
//!
//! # Cancellation
//!
//! Upstream returns `null` when the token is cancelled, and the port does the same: cancellation is a *value*, not
//! an error, so callers keep the "no metadata" path instead of unwrapping a result. The implementations check the
//! token before doing any work and again after the expensive step.

use std::any::Any;

use crate::helpers::CancellationToken;
use crate::media_source::MediaSource;
use crate::models::MediaInfo;
use crate::time::TimeSpan;

/// The lightweight display summary of a source (`GetSummaryPropertiesAsync`).
///
/// Upstream returns `(string? Artist, TimeSpan Duration)`. It is used by the storage-item caption
/// (`StorageItemViewModel.UpdateCaptionAsync`): the artist when there is one, otherwise the formatted duration. A
/// struct rather than a tuple so the two fields can grow a doc comment each and so the empty value has a name.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MediaSummary {
    /// The contributing artists joined with `", "`, or `None` when the file has none.
    pub artist: Option<String>,
    /// The media length; [`TimeSpan::ZERO`] when unknown.
    pub duration: TimeSpan,
}

impl MediaSummary {
    /// The empty summary: no artist, zero duration (`(null, TimeSpan.Zero)`).
    pub const EMPTY: Self = Self {
        artist: None,
        duration: TimeSpan::ZERO,
    };

    /// True when neither field carries information, so a caption would be blank.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.artist.is_none() && self.duration.ticks() == 0
    }
}

/// Extracts metadata from a media source by reading the file itself (`ISourceMetadataService`).
///
/// The Linux implementation is [`StorageMetadataService`](https://docs.rs/screenbox-media) in `screenbox-media`:
/// tags and audio properties through `lofty`, container properties through `mp4parse`/a Matroska reader, and
/// `stat` for size and modification time. The name is kept because it is what `CORE_REGISTRATIONS` records.
///
/// # Semantics preserved from upstream
///
/// - A source that is not file-backed (a URL) yields `None`: there is nothing local to probe.
/// - A file that cannot be resolved (missing, unreadable) yields `None`.
/// - A file that resolves but whose properties cannot be read yields a **type-only** [`MediaInfo`] — the media type
///   still comes from the extension, so the caller can show a placeholder of the right kind.
/// - Cancellation yields `None` (and [`MediaSummary::EMPTY`] for the summary).
pub trait SourceMetadataService: Send + Sync + 'static {
    /// Probes `source` and returns its metadata (`GetMediaInfoAsync`).
    ///
    /// `None` means "cancelled, not a local file, or the file could not be resolved" — never "the file has no
    /// tags"; an untagged file still returns a [`MediaInfo`] with the type and filesystem facts filled in.
    fn get_media_info(
        &self,
        source: &dyn MediaSource,
        cancellation_token: &CancellationToken,
    ) -> Option<MediaInfo>;

    /// Returns the artist and duration used for a list caption (`GetSummaryPropertiesAsync`).
    ///
    /// This is deliberately cheaper than [`Self::get_media_info`]: only the artist tag and the length are read. The
    /// default implementation delegates to [`Self::get_media_info`], which is correct but reads more; the
    /// `screenbox-media` implementation overrides it with a targeted probe.
    fn get_summary_properties(
        &self,
        source: &dyn MediaSource,
        cancellation_token: &CancellationToken,
    ) -> MediaSummary {
        if cancellation_token.is_cancelled() {
            return MediaSummary::EMPTY;
        }
        let Some(info) = self.get_media_info(source, cancellation_token) else {
            return MediaSummary::EMPTY;
        };
        summary_from_media_info(&info)
    }
}

/// Derives the caption summary from a full [`MediaInfo`] (`GetSummaryPropertiesAsync`'s observable result).
///
/// Upstream reads the raw `System.Music.Artist` and `System.Media.Duration` properties, so an artist is reported for
/// audio only and the duration for any file type. This helper is the shared rule: music artists joined with `", "`
/// (the port stores them already joined), and the effective duration when it is positive.
#[must_use]
pub fn summary_from_media_info(info: &MediaInfo) -> MediaSummary {
    let artist = &info.music_properties.artist;
    let artist = if artist.trim().is_empty() {
        None
    } else {
        Some(artist.clone())
    };
    let duration = info.effective_duration();
    MediaSummary {
        artist,
        duration: if duration.ticks() > 0 {
            duration
        } else {
            TimeSpan::ZERO
        },
    }
}

/// A playback item that metadata can be read from (`IPlaybackItem`, narrowed to the metadata seam).
///
/// `screenbox-core` does not own the playback item yet — P4-B2 defines `PlaybackItem` with tracks, chapters and
/// parse state. Metadata only needs two things from it, so this trait states exactly those and P4-B2 adds a blanket
/// implementation. That keeps the two batches from colliding while preserving upstream's shape:
/// `VlcMetadataService.GetMediaInfoAsync(IPlaybackItem)` downcasts to `VlcPlaybackItem` and rejects anything else
/// with `NotSupportedException`, which is what [`PlaybackMetadataItem::as_any`] exists for.
pub trait PlaybackMetadataItem: Send + Sync {
    /// The source this item is playing, used to key cached metadata.
    fn source(&self) -> &dyn MediaSource;

    /// The concrete type, for the backend's downcast (`is VlcPlaybackItem`).
    fn as_any(&self) -> &dyn Any;
}

/// Extracts metadata from a live playback item (`IPlaybackMetadataService`).
///
/// Implemented by `screenbox-vlc` in P4-B4, where the item wraps a parsed libvlc `Media`. It exists here now so the
/// view-model contract and the registry entry do not have to change when the backend lands, and so tests can fake
/// it without libvlc.
///
/// # Deviation from upstream
///
/// Upstream throws `NotSupportedException` when the item is not a `VlcPlaybackItem`. A Rust trait method cannot
/// throw, and the port never panics on a value it was handed, so an unsupported item yields `None` — the same value
/// as "parsing failed", which is what every caller already handles.
pub trait PlaybackMetadataService: Send + Sync + 'static {
    /// Probes `item` and returns its metadata (`GetMediaInfoAsync`).
    ///
    /// `None` when the token is cancelled, the item is not supported by this backend, or parsing failed.
    fn get_media_info(
        &self,
        item: &dyn PlaybackMetadataItem,
        cancellation_token: &CancellationToken,
    ) -> Option<MediaInfo>;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enums::MediaPlaybackType;
    use crate::models::MusicInfo;

    #[test]
    fn summary_joins_nothing_and_reports_the_effective_duration() {
        let mut info = MediaInfo::new(MediaPlaybackType::Music);
        info.music_properties.artist = "Artist A, Artist B".to_string();
        info.music_properties.duration = TimeSpan::from_secs(90);
        assert_eq!(
            summary_from_media_info(&info),
            MediaSummary {
                artist: Some("Artist A, Artist B".to_string()),
                duration: TimeSpan::from_secs(90),
            }
        );
    }

    #[test]
    fn summary_has_no_artist_for_video_and_still_reports_duration() {
        let info = MediaInfo::with_metadata(MediaPlaybackType::Video, "Clip", 0, TimeSpan::from_secs(12));
        let summary = summary_from_media_info(&info);
        assert_eq!(summary.artist, None);
        assert_eq!(summary.duration, TimeSpan::from_secs(12));
    }

    #[test]
    fn blank_artist_and_zero_duration_make_an_empty_summary() {
        let mut info = MediaInfo::new(MediaPlaybackType::Music);
        info.music_properties.artist = "   ".to_string();
        assert_eq!(summary_from_media_info(&info), MediaSummary::EMPTY);
        assert!(MediaSummary::EMPTY.is_empty());
        assert!(
            !MediaSummary {
                artist: None,
                duration: TimeSpan::from_ticks(1),
            }
            .is_empty()
        );
    }

    #[test]
    fn negative_durations_are_clamped_to_zero_like_upstream() {
        let mut info = MediaInfo::new(MediaPlaybackType::Music);
        info.music_properties.duration = TimeSpan::from_secs(-5);
        assert_eq!(summary_from_media_info(&info).duration, TimeSpan::ZERO);
    }

    #[test]
    fn summary_from_music_without_tags_is_empty() {
        let info = MediaInfo::from_music(MusicInfo::default());
        assert_eq!(summary_from_media_info(&info), MediaSummary::EMPTY);
    }
}
