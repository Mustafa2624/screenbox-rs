//! The artist entity (`ArtistViewModel`).
//!
//! The artist is the second grouping target: the pipeline appends each song to every artist its tag names. It is
//! `Send + Sync` and shared as `Arc` for the same reasons as [`AlbumViewModel`](super::album::AlbumViewModel), and it
//! follows the same messaging rule: the bus is passed in, not stored.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, PoisonError, RwLock};

use crate::enums::RecentItemKind;
use crate::library::entities::LibraryArtist;
use crate::library::grouping::artist_key;
use crate::messages::{QueuePlaybackState, TogglePlayPauseMessage};
use crate::messaging::{MessageBus, Subscription};
use crate::models::QueueOrigin;
use crate::models::library::Named;
use crate::view_models::media::MediaViewModel;
use crate::view_models::queue_item::QueueItemViewModel;

use super::album::compare_names;
use crate::helpers::messenger_extensions;

/// An artist (`ArtistViewModel`).
pub struct ArtistViewModel {
    name: String,
    related_songs: RwLock<Vec<Arc<MediaViewModel>>>,
    is_playing: AtomicBool,
    is_queue_active: AtomicBool,
}

impl ArtistViewModel {
    /// Creates an artist (`new ArtistViewModel(artist)`).
    #[must_use]
    pub fn new(artist: impl Into<String>) -> Self {
        Self {
            name: artist.into(),
            related_songs: RwLock::new(Vec::new()),
            is_playing: AtomicBool::new(false),
            is_queue_active: AtomicBool::new(false),
        }
    }

    /// The artist name (`Name`).
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The artist key computed from the name (`ArtistKey`).
    #[must_use]
    pub fn artist_key(&self) -> String {
        artist_key(&self.name)
    }

    /// The artist's songs in insertion order (`RelatedSongs`).
    #[must_use]
    pub fn related_songs(&self) -> Vec<Arc<MediaViewModel>> {
        self.related_songs
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Appends a song (`RelatedSongs.Add`).
    pub fn add_related_song(&self, song: Arc<MediaViewModel>) {
        self.related_songs
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .push(song);
    }

    /// Removes a song by identity (`RelatedSongs.Remove`).
    pub fn remove_related_song(&self, song: &Arc<MediaViewModel>) {
        self.related_songs
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .retain(|candidate| !Arc::ptr_eq(candidate, song));
    }

    /// How many songs the artist has.
    #[must_use]
    pub fn related_song_count(&self) -> usize {
        self.related_songs
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .len()
    }

    /// Whether the artist has any songs (`HasSongs`).
    #[must_use]
    pub fn has_songs(&self) -> bool {
        self.related_song_count() > 0
    }

    /// The songs in play order (`OrderedSongs`): album year descending, track number, then name.
    #[must_use]
    pub fn ordered_songs(&self) -> Vec<Arc<MediaViewModel>> {
        let mut songs = self.related_songs();
        songs.sort_by(|left, right| {
            let left_year = left.album().and_then(|album| album.year()).unwrap_or(0);
            let right_year = right.album().and_then(|album| album.year()).unwrap_or(0);
            right_year
                .cmp(&left_year)
                .then_with(|| {
                    left.media_info()
                        .music_properties
                        .track_number
                        .cmp(&right.media_info().music_properties.track_number)
                })
                .then_with(|| compare_names(left.name(), right.name()))
        });
        songs
    }

    /// Whether the artist's queue is the active one (`IsQueueActive`).
    #[must_use]
    pub fn is_queue_active(&self) -> bool {
        self.is_queue_active.load(Ordering::Acquire)
    }

    /// Whether the artist is playing (`IsPlaying`).
    #[must_use]
    pub fn is_playing(&self) -> bool {
        self.is_playing.load(Ordering::Acquire)
    }

    /// Applies a queue playback state (`UpdatePlaybackState`).
    pub fn apply_playback_state(&self, state: &QueuePlaybackState<MediaViewModel>) {
        let is_active = !state.session_id.is_empty()
            && state.current_item.is_some()
            && state
                .origin
                .as_ref()
                .is_some_and(|origin| origin.matches(RecentItemKind::Artist, &self.artist_key()));
        self.is_queue_active.store(is_active, Ordering::Release);
        self.is_playing
            .store(is_active && state.is_playing, Ordering::Release);
    }

    /// The origin a queue started from this artist carries (`QueueOrigin.ForArtist`).
    #[must_use]
    pub fn queue_origin(&self) -> QueueOrigin {
        QueueOrigin::artist(self.artist_key(), self.name.clone())
    }

    /// Plays the artist, or toggles pause when its queue is already active (`PlayArtist`).
    pub fn play_artist(&self, bus: &MessageBus) {
        if !self.has_songs() {
            return;
        }
        if self.is_queue_active() {
            bus.broadcast(TogglePlayPauseMessage::new(false));
            return;
        }
        let songs = self.ordered_songs();
        if let Some(first) = songs.first() {
            messenger_extensions::send_queue_and_play(bus, first, &songs, false, Some(self.queue_origin()));
        }
    }

    /// Queues the artist after the current item (`PlayArtistNext`).
    pub fn play_artist_next(&self, bus: &MessageBus) {
        if !self.has_songs() {
            return;
        }
        messenger_extensions::send_play_next_media_list(
            bus,
            &self.ordered_songs(),
            Some(self.queue_origin()),
        );
    }

    /// Appends the artist to the queue (`AddArtistToQueue`).
    pub fn add_artist_to_queue(&self, bus: &MessageBus) {
        if !self.has_songs() {
            return;
        }
        messenger_extensions::send_add_to_queue_media(bus, &self.ordered_songs(), Some(self.queue_origin()));
    }
}

impl Default for ArtistViewModel {
    fn default() -> Self {
        Self::new("")
    }
}

impl std::fmt::Debug for ArtistViewModel {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ArtistViewModel")
            .field("name", &self.name)
            .field("songs", &self.related_song_count())
            .finish_non_exhaustive()
    }
}

impl Named for ArtistViewModel {
    fn name(&self) -> &str {
        &self.name
    }
}

impl crate::coordinators::RecentItem<MediaViewModel> for ArtistViewModel {
    fn kind(&self) -> RecentItemKind {
        RecentItemKind::Artist
    }

    fn media(&self) -> Option<&Arc<MediaViewModel>> {
        None
    }

    fn token(&self) -> Option<String> {
        None
    }

    fn set_token(&self, _token: Option<String>) {}

    fn can_play(&self) -> bool {
        self.has_songs()
    }

    fn play_card(&self, bus: &MessageBus) {
        self.play_artist(bus);
    }

    fn to_artist(self: Arc<Self>) -> Option<Arc<ArtistViewModel>> {
        Some(self)
    }

    fn queue_items(&self) -> Vec<Arc<QueueItemViewModel<MediaViewModel>>> {
        let origin = self.queue_origin();
        self.ordered_songs()
            .into_iter()
            .map(|song| Arc::new(QueueItemViewModel::new(song, Some(origin.clone()))))
            .collect()
    }
}

impl LibraryArtist<MediaViewModel> for ArtistViewModel {
    fn name(&self) -> &str {
        &self.name
    }

    fn add_related_song(&self, song: Arc<MediaViewModel>) {
        self.add_related_song(song);
    }

    fn remove_related_song(&self, song: &Arc<MediaViewModel>) {
        self.remove_related_song(song);
    }

    fn related_song_count(&self) -> usize {
        self.related_song_count()
    }
}

/// Subscribes `artist` to playback-state changes and syncs its badges immediately.
///
/// The returned [`Subscription`] keeps the handler alive; dropping it unregisters.
#[must_use]
pub fn bind_playback(bus: &MessageBus, artist: &Arc<ArtistViewModel>) -> Subscription {
    let weak = Arc::downgrade(artist);
    let subscription = bus.subscribe(
        move |message: &mut crate::messages::QueuePlaybackStateChangedMessage<MediaViewModel>| {
            if let Some(artist) = weak.upgrade() {
                artist.apply_playback_state(&message.state);
            }
        },
    );
    if let Some(state) =
        bus.send_request(crate::messages::QueuePlaybackStateRequestMessage::<MediaViewModel>::new())
    {
        artist.apply_playback_state(&state);
    }
    subscription
}
