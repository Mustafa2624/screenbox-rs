//! The album entity (`AlbumViewModel`).
//!
//! An album is a grouping target for the library pipeline and a playable container for the pages. Like
//! [`MediaViewModel`] it is `Send + Sync` and shared as `Arc`, because the grouping pass appends to its related-song
//! list from a worker thread and the page reads it on the UI thread.
//!
//! # The key is not the display artist
//!
//! `AlbumKey` is computed from the album name and the *constructor's* album artist, never from the display artist.
//! An album created with an empty album artist keeps its key when the first song's artist arrives and the display
//! artist changes (upstream's `AlbumViewModelTests` pins this), which is what keeps the queue origin stable while the
//! library is still loading.
//!
//! # Messaging
//!
//! [`MessageBus`] is `Rc`-based and UI-thread confined, so the entity does not own a subscription. Playback badges are
//! updated through an external RAII binding ([`bind_playback`]) and the commands take the bus as a parameter.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, PoisonError, RwLock};

use crate::enums::RecentItemKind;
use crate::helpers::StableText;
use crate::library::entities::LibraryAlbum;
use crate::library::grouping::album_key;
use crate::messages::{QueuePlaybackState, TogglePlayPauseMessage};
use crate::messaging::{MessageBus, Subscription};
use crate::models::library::Named;
use crate::models::{QueueOrigin, QueueSession};
use crate::services::{MediaThumbnailService, Thumbnail};
use crate::time::DateTimeOffset;
use crate::view_models::media::MediaViewModel;
use crate::view_models::queue_item::QueueItemViewModel;

use crate::helpers::messenger_extensions;

/// An album (`AlbumViewModel`).
pub struct AlbumViewModel {
    name: String,
    album_artist: String,
    artist_name: StableText,
    year: AtomicU32,
    date_added: RwLock<DateTimeOffset>,
    related_songs: RwLock<Vec<Arc<MediaViewModel>>>,
    album_art: RwLock<Option<Arc<Thumbnail>>>,
    is_playing: AtomicBool,
    is_queue_active: AtomicBool,
}

impl AlbumViewModel {
    /// Creates an album (`new AlbumViewModel(album, albumArtist)`).
    #[must_use]
    pub fn new(album: impl Into<String>, album_artist: impl Into<String>) -> Self {
        let album_artist = album_artist.into();
        Self {
            name: album.into(),
            artist_name: StableText::new(album_artist.clone()),
            album_artist,
            year: AtomicU32::new(0),
            date_added: RwLock::new(DateTimeOffset::MIN),
            related_songs: RwLock::new(Vec::new()),
            album_art: RwLock::new(None),
            is_playing: AtomicBool::new(false),
            is_queue_active: AtomicBool::new(false),
        }
    }

    /// The album name (`Name`).
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The album key computed from the name and the constructor's album artist (`AlbumKey`).
    #[must_use]
    pub fn album_key(&self) -> String {
        album_key(&self.name, &self.album_artist)
    }

    /// The artist the album shows (`ArtistName`).
    #[must_use]
    pub fn artist_name(&self) -> &str {
        self.artist_name.as_str()
    }

    /// The release year (`Year`), `None` when unknown.
    #[must_use]
    pub fn year(&self) -> Option<u32> {
        match self.year.load(Ordering::Acquire) {
            0 => None,
            year => Some(year),
        }
    }

    /// Sets the year (`Year = value`); zero is ignored, like the upstream setter.
    pub fn set_year(&self, value: u32) {
        if value > 0 {
            self.year.store(value, Ordering::Release);
        }
    }

    /// When the album entered the library (`DateAdded`).
    #[must_use]
    pub fn date_added(&self) -> DateTimeOffset {
        *self.date_added.read().unwrap_or_else(PoisonError::into_inner)
    }

    /// Sets `DateAdded`.
    pub fn set_date_added(&self, value: DateTimeOffset) {
        *self.date_added.write().unwrap_or_else(PoisonError::into_inner) = value;
    }

    /// The album's songs in insertion order (`RelatedSongs`), as a copy of the handles.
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

    /// How many songs the album has.
    #[must_use]
    pub fn related_song_count(&self) -> usize {
        self.related_songs
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .len()
    }

    /// Whether the album has any songs (`HasSongs`).
    #[must_use]
    pub fn has_songs(&self) -> bool {
        self.related_song_count() > 0
    }

    /// The songs in play order (`OrderedSongs`): track number, then name, culture-insensitively.
    #[must_use]
    pub fn ordered_songs(&self) -> Vec<Arc<MediaViewModel>> {
        let mut songs = self.related_songs();
        songs.sort_by(|left, right| {
            left.media_info()
                .music_properties
                .track_number
                .cmp(&right.media_info().music_properties.track_number)
                .then_with(|| compare_names(left.name(), right.name()))
        });
        songs
    }

    /// The album art (`AlbumArt`), when loaded.
    #[must_use]
    pub fn album_art(&self) -> Option<Arc<Thumbnail>> {
        self.album_art
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Whether the album's queue is the active one (`IsQueueActive`).
    #[must_use]
    pub fn is_queue_active(&self) -> bool {
        self.is_queue_active.load(Ordering::Acquire)
    }

    /// Whether the album is playing (`IsPlaying`).
    #[must_use]
    pub fn is_playing(&self) -> bool {
        self.is_playing.load(Ordering::Acquire)
    }

    /// Recomputes the display artist and cover from the related songs (`UpdateProperties`).
    pub fn update_properties(&self) {
        let songs = self.related_songs();
        let Some(first) = songs.first() else {
            *self.album_art.write().unwrap_or_else(PoisonError::into_inner) = None;
            self.artist_name.set(self.album_artist.clone());
            return;
        };

        *self.album_art.write().unwrap_or_else(PoisonError::into_inner) = first.thumbnail();
        let display = if !self.album_artist.is_empty() {
            self.album_artist.clone()
        } else if let Some(artist) = first.main_artist() {
            artist.name().to_string()
        } else {
            first.media_info().music_properties.artist.clone()
        };
        self.artist_name.set(display);
    }

    /// Loads the cover from the first song only (`LoadAlbumArtAsync`).
    pub fn load_album_art(&self, service: &dyn MediaThumbnailService) {
        if let Some(first) = self.related_songs().first() {
            first.load_thumbnail(service);
            self.update_properties();
        }
    }

    /// Applies a queue playback state (`UpdatePlaybackState`).
    pub fn apply_playback_state(&self, state: &QueuePlaybackState<MediaViewModel>) {
        let is_active = !state.session_id.is_empty()
            && state.current_item.is_some()
            && state
                .origin
                .as_ref()
                .is_some_and(|origin| origin.matches(RecentItemKind::Album, &self.album_key()));
        self.is_queue_active.store(is_active, Ordering::Release);
        self.is_playing
            .store(is_active && state.is_playing, Ordering::Release);
    }

    /// The origin a queue started from this album carries (`QueueOrigin.ForAlbum`).
    #[must_use]
    pub fn queue_origin(&self) -> QueueOrigin {
        QueueOrigin::album(self.album_key(), self.name.clone(), self.album_artist.clone())
    }

    /// Plays the album, or toggles pause when its queue is already active (`PlayAlbum`).
    pub fn play_album(&self, bus: &MessageBus) {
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

    /// Queues the album after the current item (`PlayAlbumNext`).
    pub fn play_album_next(&self, bus: &MessageBus) {
        if !self.has_songs() {
            return;
        }
        messenger_extensions::send_play_next_media_list(
            bus,
            &self.ordered_songs(),
            Some(self.queue_origin()),
        );
    }

    /// Appends the album to the queue (`AddAlbumToQueue`).
    pub fn add_album_to_queue(&self, bus: &MessageBus) {
        if !self.has_songs() {
            return;
        }
        messenger_extensions::send_add_to_queue_media(bus, &self.ordered_songs(), Some(self.queue_origin()));
    }
}

impl Default for AlbumViewModel {
    fn default() -> Self {
        Self::new("", "")
    }
}

impl std::fmt::Debug for AlbumViewModel {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("AlbumViewModel")
            .field("name", &self.name)
            .field("album_key", &self.album_key())
            .field("songs", &self.related_song_count())
            .finish_non_exhaustive()
    }
}

impl Named for AlbumViewModel {
    fn name(&self) -> &str {
        &self.name
    }
}

impl crate::coordinators::RecentItem<MediaViewModel> for AlbumViewModel {
    fn kind(&self) -> RecentItemKind {
        RecentItemKind::Album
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
        self.play_album(bus);
    }

    fn to_album(self: Arc<Self>) -> Option<Arc<AlbumViewModel>> {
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

impl LibraryAlbum<MediaViewModel> for AlbumViewModel {
    fn name(&self) -> &str {
        &self.name
    }

    fn album_artist(&self) -> &str {
        &self.album_artist
    }

    fn year(&self) -> Option<u32> {
        self.year()
    }

    fn set_year_if_missing(&self, year: u32) {
        if self.year.load(Ordering::Acquire) == 0 && year > 0 {
            self.year.store(year, Ordering::Release);
        }
    }

    fn date_added(&self) -> DateTimeOffset {
        self.date_added()
    }

    fn update_date_added(&self, candidate: DateTimeOffset) {
        if candidate == DateTimeOffset::MIN {
            return;
        }
        let current = self.date_added();
        if current == DateTimeOffset::MIN || current > candidate {
            self.set_date_added(candidate);
        }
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

    fn set_display_artist(&self, artist: Option<&str>) {
        self.artist_name.set(artist.unwrap_or_default());
    }
}

/// Compares two display names case-insensitively, tie-breaking on the original spelling.
///
/// Upstream sorts with `StringComparer.CurrentCulture`; Unicode lowercase is the documented approximation the rest of
/// the port uses for culture-sensitive keys.
#[must_use]
pub fn compare_names(left: &str, right: &str) -> std::cmp::Ordering {
    left.to_lowercase()
        .cmp(&right.to_lowercase())
        .then_with(|| left.cmp(right))
}

/// Subscribes `album` to playback-state changes and syncs its badges immediately (`Register` + request).
///
/// The returned [`Subscription`] keeps the handler alive; dropping it unregisters. The handler holds a weak handle,
/// so a dropped album does not stay alive through the bus.
#[must_use]
pub fn bind_playback(bus: &MessageBus, album: &Arc<AlbumViewModel>) -> Subscription {
    let weak = Arc::downgrade(album);
    let subscription = bus.subscribe(
        move |message: &mut crate::messages::QueuePlaybackStateChangedMessage<MediaViewModel>| {
            if let Some(album) = weak.upgrade() {
                album.apply_playback_state(&message.state);
            }
        },
    );
    if let Some(state) =
        bus.send_request(crate::messages::QueuePlaybackStateRequestMessage::<MediaViewModel>::new())
    {
        album.apply_playback_state(&state);
    }
    subscription
}

/// Builds a session over the album's songs stamped with its origin (`QueueSession(0, songs, origin)`).
#[must_use]
pub fn album_queue_session(album: &AlbumViewModel) -> QueueSession<QueueItemViewModel<MediaViewModel>> {
    let slots = album
        .ordered_songs()
        .into_iter()
        .map(|song| Arc::new(QueueItemViewModel::new(song, Some(album.queue_origin()))))
        .collect();
    QueueSession::with_current_index(0, slots, None)
}
