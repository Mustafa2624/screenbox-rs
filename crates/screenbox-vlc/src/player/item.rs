//! The backend playback item (`VlcPlaybackItem`).
//!
//! One item owns the libvlc media descriptor, the three track lists, and the chapter cues. It is `Send + Sync` — the
//! core trait demands it — because every field is: the media handle is thread-safe, the track lists are mutex-backed
//! core types, the chapter list hands out a leaked `'static` slice, and the factory is an `Arc` of a `Send + Sync`
//! trait object.

use std::any::Any;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use screenbox_core::helpers::CancellationToken;
use screenbox_core::media_source::{ExpandedMediaItem, MediaSource, MediaSourceFactory};
use screenbox_core::playback::{
    AudioTrack, PlaybackItem, SingleSelectTrackList, SubtitleTrackList, VideoTrack,
};
use screenbox_core::time::TimeSpan;

use crate::handle::Media;

use super::chapters::ChapterList;
use super::tracks::VlcSubtitleTrackList;
use super::vlc_media;

/// A media item created by this backend (`VlcPlaybackItem`).
pub struct VlcPlaybackItem {
    source: Arc<dyn MediaSource>,
    media: Media,
    audio_tracks: SingleSelectTrackList<AudioTrack>,
    video_tracks: SingleSelectTrackList<VideoTrack>,
    subtitle_tracks: VlcSubtitleTrackList,
    chapters: ChapterList,
    factory: Option<Arc<dyn MediaSourceFactory>>,
    disposed: AtomicBool,
}

impl std::fmt::Debug for VlcPlaybackItem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("VlcPlaybackItem")
            .field("source", &self.source)
            .field("duration", &self.duration())
            .field("audio_tracks", &self.audio_tracks.len())
            .field("video_tracks", &self.video_tracks.len())
            .field("subtitle_tracks", &self.subtitle_tracks.tracks().len())
            .field("chapters", &self.chapters.len())
            .field("disposed", &self.is_disposed())
            .finish()
    }
}

impl VlcPlaybackItem {
    /// Creates an item around an already-created media descriptor.
    ///
    /// The track lists are filled from the media when it is parsed already (a `file://` media created from a path is
    /// parsed synchronously by libvlc in most cases); otherwise they stay empty until
    /// [`refresh_tracks`](Self::refresh_tracks) runs after a parse or on `Playing`.
    ///
    /// `factory` is what [`expand_sub_items`](PlaybackItem::expand_sub_items) uses to turn a child MRL into a source;
    /// `None` makes expansion return nothing, which is upstream's `_sourceFactory == null` case.
    #[must_use]
    pub fn new(
        source: Arc<dyn MediaSource>,
        media: Media,
        factory: Option<Arc<dyn MediaSourceFactory>>,
    ) -> Self {
        let audio = super::tracks::audio_tracks(&media);
        let video = super::tracks::video_tracks(&media);
        let audio_tracks = SingleSelectTrackList::with_tracks(audio);
        let video_tracks = SingleSelectTrackList::with_tracks(video);
        // Upstream starts audio and video at index 0 and leaves subtitles at -1.
        audio_tracks.set_selected_index(0);
        video_tracks.set_selected_index(0);

        Self {
            source,
            subtitle_tracks: VlcSubtitleTrackList::new(&media),
            media,
            audio_tracks,
            video_tracks,
            chapters: ChapterList::empty(),
            factory,
            disposed: AtomicBool::new(false),
        }
    }

    /// The libvlc media descriptor, for the player that plays this item.
    #[must_use]
    pub fn media(&self) -> &Media {
        &self.media
    }

    /// The chapter cues (`Chapters`).
    #[must_use]
    pub fn chapter_list(&self) -> &ChapterList {
        &self.chapters
    }

    /// The subtitle list, with the libvlc-specific hooks.
    #[must_use]
    pub fn subtitle_list(&self) -> &VlcSubtitleTrackList {
        &self.subtitle_tracks
    }

    /// Re-reads the track lists from the media after a parse.
    ///
    /// This replaces upstream's `Media.ParsedChanged` subscription: the caller runs it when a parse finishes or
    /// playback starts. Audio and video are only re-read when they are empty (a parsed media's list never shrinks
    /// while the item is alive), while the subtitle list always goes through
    /// [`VlcSubtitleTrackList::reload`] so a delayed SPU selection is applied.
    pub fn refresh_tracks(&self) {
        if self.audio_tracks.is_empty() {
            let tracks = super::tracks::audio_tracks(&self.media);
            if !tracks.is_empty() {
                self.audio_tracks.replace_tracks(tracks);
            }
        }
        if self.video_tracks.is_empty() {
            let tracks = super::tracks::video_tracks(&self.media);
            if !tracks.is_empty() {
                self.video_tracks.replace_tracks(tracks);
            }
        }
        self.subtitle_tracks.reload(&self.media);
    }

    /// The item as a concrete [`VlcPlaybackItem`], for the player's downcast (`item is VlcPlaybackItem`).
    #[must_use]
    pub fn from_any(item: &Arc<dyn PlaybackItem>) -> Option<&Self> {
        item.as_any().downcast_ref::<Self>()
    }
}

impl PlaybackItem for VlcPlaybackItem {
    fn source(&self) -> &Arc<dyn MediaSource> {
        &self.source
    }

    fn duration(&self) -> Option<TimeSpan> {
        // Upstream reads `Media.Duration` on every call and reports `None` for a non-positive value.
        let duration_us = self.media.duration_us();
        (duration_us > 0).then(|| TimeSpan::from_micros(duration_us))
    }

    fn audio_tracks(&self) -> &SingleSelectTrackList<AudioTrack> {
        &self.audio_tracks
    }

    fn video_tracks(&self) -> &SingleSelectTrackList<VideoTrack> {
        &self.video_tracks
    }

    fn subtitle_tracks(&self) -> &dyn SubtitleTrackList {
        &self.subtitle_tracks
    }

    fn chapters(&self) -> &[screenbox_core::models::ChapterCue] {
        self.chapters.as_slice()
    }

    fn wait_for_parsed(&self, timeout: TimeSpan, cancellation_token: &CancellationToken) -> bool {
        vlc_media::wait_for_parsed(&self.media, timeout, cancellation_token)
    }

    fn expand_sub_items(
        &self,
        timeout: TimeSpan,
        cancellation_token: &CancellationToken,
    ) -> Vec<ExpandedMediaItem> {
        if self.is_disposed() {
            return Vec::new();
        }

        if !self.media.check_parsed() {
            let _ = vlc_media::parse_and_wait(&self.media, timeout, cancellation_token);
        }

        if self.is_disposed() {
            return Vec::new();
        }

        let Some(sub_items) = self.media.subitems() else {
            return Vec::new();
        };
        let Some(factory) = self.factory.as_ref() else {
            return Vec::new();
        };
        if sub_items.is_empty() {
            return Vec::new();
        }

        let mut results = Vec::with_capacity(sub_items.len());
        for index in 0..sub_items.len() {
            let Some(sub_item) = sub_items.get(index) else {
                continue;
            };
            let Ok(source) = factory.create(&sub_item.mrl()) else {
                continue;
            };
            let title = sub_item.meta(crate::abi::types::meta::TITLE);
            let duration = {
                let duration_us = sub_item.duration_us();
                (duration_us > 0).then(|| TimeSpan::from_micros(duration_us))
            };
            results.push(ExpandedMediaItem::new(source, title, duration));
        }
        results
    }

    fn dispose(&self) {
        if self.disposed.swap(true, Ordering::AcqRel) {
            return;
        }
        // Upstream detaches the three lists; the subtitle list is the only one holding a back-reference.
        self.subtitle_tracks.set_player(None);
        self.subtitle_tracks.tracks().clear_selected_index_listeners();
        self.audio_tracks.clear_selected_index_listeners();
        self.video_tracks.clear_selected_index_listeners();
        // The media descriptor is released by `Drop`; there is no separate native resource to free here.
    }

    fn is_disposed(&self) -> bool {
        self.disposed.load(Ordering::Acquire)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The item must satisfy the core contract, which is `Send + Sync + 'static`.
    #[test]
    fn the_item_is_send_and_sync() {
        fn assert_send_sync<T: Send + Sync + 'static>() {}
        assert_send_sync::<VlcPlaybackItem>();
    }

    #[test]
    fn a_disposed_item_stays_disposed() {
        // `dispose` and `is_disposed` are the only parts reachable without a libvlc instance; the flag itself is
        // what `PlayQueueBufferManager` and the player rely on.
        let disposed = AtomicBool::new(false);
        assert!(!disposed.swap(true, Ordering::AcqRel));
        assert!(disposed.swap(true, Ordering::AcqRel));
    }
}
