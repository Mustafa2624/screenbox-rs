//! Tests for `RecentMediaCoordinator`: upstream scenarios plus Linux persistence, playlist and snapshot rules.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use screenbox_core::coordinators::{
    MAX_RECENT_ITEMS, RecentItem, RecentItemFactory, RecentMedia, RecentMediaCoordinator,
    RecentMediaCoordinatorConfig, RecentPlaylist,
};
use screenbox_core::enums::RecentItemKind;
use screenbox_core::messages::QueueSessionStartedMessage;
use screenbox_core::messaging::{MessageBus, PropertyChangedMessage};
use screenbox_core::models::{MusicLibrary, Named, QueueOrigin, RawMediaRecordDto, RecentEntryDto};
use screenbox_core::services::DatabaseService;
use screenbox_core::state::{GeneralSettingsContext, PlaylistsContext, RecentContext};
use screenbox_core::testing::{MemoryDatabase, MemorySettingsStorage};
use screenbox_core::time::DateTimeOffset;

// ---------------------------------------------------------------------------
// Doubles
// ---------------------------------------------------------------------------

struct FakeMedia {
    location: String,
    name: String,
    details_loaded: AtomicBool,
}

impl FakeMedia {
    fn new(location: &str, name: &str) -> Self {
        Self {
            location: location.to_string(),
            name: name.to_string(),
            details_loaded: AtomicBool::new(false),
        }
    }
}

impl RecentMedia for FakeMedia {
    fn details_loaded(&self) -> bool {
        self.details_loaded.load(Ordering::Acquire)
    }
}

struct Card {
    kind: RecentItemKind,
    name: String,
    media: Option<Arc<FakeMedia>>,
    token: Mutex<Option<String>>,
    playlist_id: String,
}

impl Card {
    fn single(media: Arc<FakeMedia>) -> Self {
        Self {
            kind: RecentItemKind::SingleMedia,
            name: media.name.clone(),
            media: Some(media),
            token: Mutex::new(None),
            playlist_id: String::new(),
        }
    }

    fn placeholder(kind: RecentItemKind, name: &str) -> Self {
        Self {
            kind,
            name: name.to_string(),
            media: None,
            token: Mutex::new(None),
            playlist_id: String::new(),
        }
    }

    fn playlist(id: &str, name: &str) -> Self {
        Self {
            kind: RecentItemKind::Playlist,
            name: name.to_string(),
            media: None,
            token: Mutex::new(None),
            playlist_id: id.to_string(),
        }
    }

    fn collection(title: &str, token: Option<String>) -> Self {
        Self {
            kind: RecentItemKind::MediaCollection,
            name: title.to_string(),
            media: None,
            token: Mutex::new(token),
            playlist_id: String::new(),
        }
    }
}

impl Named for Card {
    fn name(&self) -> &str {
        &self.name
    }
}

impl RecentPlaylist for Card {
    fn id(&self) -> &str {
        &self.playlist_id
    }
}

impl RecentItem<FakeMedia> for Card {
    fn kind(&self) -> RecentItemKind {
        self.kind
    }

    fn media(&self) -> Option<&Arc<FakeMedia>> {
        self.media.as_ref()
    }

    fn token(&self) -> Option<String> {
        self.token.lock().expect("token lock").clone()
    }

    fn set_token(&self, token: Option<String>) {
        *self.token.lock().expect("token lock") = token;
    }
}

struct FakeSong;

fn erase(card: Arc<Card>) -> Arc<dyn RecentItem<FakeMedia>> {
    card
}

#[derive(Default)]
struct FactoryState {
    songs: RefCell<HashMap<String, Arc<FakeMedia>>>,
    playlists: RefCell<HashMap<String, Arc<Card>>>,
    albums: RefCell<HashMap<String, Arc<Card>>>,
    artists: RefCell<HashMap<String, Arc<Card>>>,
    loading_music: Cell<bool>,
    media_from_entry_fails: Cell<bool>,
    wrap_calls: Cell<usize>,
    collection_creates: Cell<usize>,
    playlist_placeholder_calls: RefCell<Vec<String>>,
    album_placeholder_calls: RefCell<Vec<(String, String)>>,
    artist_placeholder_calls: RefCell<Vec<String>>,
    details_loads: RefCell<Vec<String>>,
    media_from_entry_calls: RefCell<Vec<String>>,
}

#[derive(Clone)]
struct Factory {
    state: Rc<FactoryState>,
}

impl Factory {
    fn wrap(&self, media: Arc<FakeMedia>) -> Arc<dyn RecentItem<FakeMedia>> {
        self.state.wrap_calls.set(self.state.wrap_calls.get() + 1);
        erase(Arc::new(Card::single(media)))
    }
}

impl RecentItemFactory for Factory {
    type Media = FakeMedia;
    type Song = FakeSong;
    type Album = Card;
    type Artist = Card;
    type Playlist = Card;

    fn is_loading_music(&self) -> bool {
        self.state.loading_music.get()
    }

    fn single_media_origin(&self, media: &Arc<Self::Media>) -> QueueOrigin {
        QueueOrigin::single_media(media.location.as_str(), media.name.as_str(), "")
    }

    fn wrap_media(&self, media: Arc<Self::Media>) -> Arc<dyn RecentItem<Self::Media>> {
        self.wrap(media)
    }

    fn media_from_entry(&self, entry: &RecentEntryDto) -> Option<Arc<Self::Media>> {
        self.state
            .media_from_entry_calls
            .borrow_mut()
            .push(entry.source_id.clone());
        if self.state.media_from_entry_fails.get() || entry.source_id.is_empty() {
            return None;
        }
        let title = entry
            .media_record
            .as_ref()
            .map(|record| record.title.clone())
            .filter(|title| !title.is_empty())
            .unwrap_or_else(|| entry.title.clone());
        Some(Arc::new(FakeMedia::new(&entry.source_id, &title)))
    }

    fn find_music_song(&self, location: &str) -> Option<Arc<Self::Media>> {
        self.state.songs.borrow().get(location).cloned()
    }

    fn media_collection(
        &self,
        title: String,
        source_id: String,
        token: Option<String>,
    ) -> Arc<dyn RecentItem<Self::Media>> {
        self.state
            .collection_creates
            .set(self.state.collection_creates.get() + 1);
        let _ = source_id;
        erase(Arc::new(Card::collection(&title, token)))
    }

    fn playlist(&self, id: &str) -> Option<Arc<dyn RecentItem<Self::Media>>> {
        self.state.playlists.borrow().get(id).cloned().map(erase)
    }

    fn playlist_placeholder(&self, title: String) -> Arc<dyn RecentItem<Self::Media>> {
        self.state
            .playlist_placeholder_calls
            .borrow_mut()
            .push(title.clone());
        erase(Arc::new(Card::playlist("", &title)))
    }

    fn album(&self, key: &str) -> Option<Arc<dyn RecentItem<Self::Media>>> {
        self.state.albums.borrow().get(key).cloned().map(erase)
    }

    fn album_placeholder(&self, title: String, artist: String) -> Arc<dyn RecentItem<Self::Media>> {
        self.state
            .album_placeholder_calls
            .borrow_mut()
            .push((title.clone(), artist));
        erase(Arc::new(Card::placeholder(RecentItemKind::Album, &title)))
    }

    fn artist(&self, key: &str) -> Option<Arc<dyn RecentItem<Self::Media>>> {
        self.state.artists.borrow().get(key).cloned().map(erase)
    }

    fn artist_placeholder(&self, name: String) -> Arc<dyn RecentItem<Self::Media>> {
        self.state
            .artist_placeholder_calls
            .borrow_mut()
            .push(name.clone());
        erase(Arc::new(Card::placeholder(RecentItemKind::Artist, &name)))
    }

    fn load_details(&self, media: &Arc<Self::Media>) {
        self.state.details_loads.borrow_mut().push(media.location.clone());
        media.details_loaded.store(true, Ordering::Release);
    }
}

struct TestNow {
    next: Cell<i64>,
}

impl TestNow {
    const START_TICKS: i64 = 1_735_732_800_000_000_000;

    fn new() -> Rc<Self> {
        Rc::new(Self {
            next: Cell::new(Self::START_TICKS),
        })
    }

    fn next(&self) -> DateTimeOffset {
        let ticks = self.next.get();
        self.next.set(ticks + 10_000_000);
        DateTimeOffset::from_utc(ticks).expect("valid ticks")
    }
}

struct Harness {
    coordinator: Rc<RefCell<RecentMediaCoordinator<Factory>>>,
    state: Rc<FactoryState>,
    database: Arc<MemoryDatabase>,
    settings: Rc<RefCell<GeneralSettingsContext>>,
    playlists: Rc<RefCell<PlaylistsContext<Arc<Card>>>>,
}

impl Harness {
    fn new() -> Self {
        let state = Rc::new(FactoryState::default());
        let factory = Factory {
            state: Rc::clone(&state),
        };
        let database = Arc::new(MemoryDatabase::new());
        let settings = Rc::new(RefCell::new(GeneralSettingsContext::new(
            MemorySettingsStorage::new(),
            None,
        )));
        let playlists = Rc::new(RefCell::new(PlaylistsContext::new()));
        let recent: RecentContext<dyn RecentItem<FakeMedia>> = RecentContext::new(None);
        let clock = TestNow::new();
        let clock_handle = Rc::clone(&clock);
        let now: Rc<dyn Fn() -> DateTimeOffset> = Rc::new(move || clock_handle.next());
        let coordinator = RecentMediaCoordinator::new(RecentMediaCoordinatorConfig {
            recent,
            settings: Rc::clone(&settings),
            playlists: Rc::clone(&playlists),
            database: Arc::clone(&database) as Arc<dyn DatabaseService>,
            factory,
            now,
        });
        Self {
            coordinator: Rc::new(RefCell::new(coordinator)),
            state,
            database,
            settings,
            playlists,
        }
    }

    fn set_show_recent(&self, enabled: bool) {
        self.settings.borrow_mut().set_show_recent(enabled);
    }

    fn record(&self, origin: QueueOrigin, media: Option<Arc<FakeMedia>>) -> bool {
        self.coordinator
            .borrow_mut()
            .record_session_started(origin, media, None)
    }

    fn record_replacing(
        &self,
        origin: QueueOrigin,
        media: Option<Arc<FakeMedia>>,
        replaced: Option<&str>,
    ) -> bool {
        self.coordinator
            .borrow_mut()
            .record_session_started(origin, media, replaced.map(str::to_string))
    }

    fn load(&self, force: bool) -> bool {
        self.coordinator.borrow_mut().load(force)
    }

    fn entries(&self) -> Vec<Arc<dyn RecentItem<FakeMedia>>> {
        self.coordinator.borrow().context().recent().to_vec()
    }

    fn names(&self) -> Vec<String> {
        self.entries()
            .iter()
            .map(|item| item.name().to_string())
            .collect()
    }

    fn db_entries(&self) -> Vec<RecentEntryDto> {
        self.database.recent_entries()
    }

    fn db_ids(&self) -> Vec<String> {
        self.db_entries().into_iter().map(|entry| entry.id).collect()
    }

    fn seed(&self, entry: RecentEntryDto) {
        self.database
            .upsert_recent_entry(&entry, None, MAX_RECENT_ITEMS)
            .expect("seed");
    }

    fn single_origin(media: &FakeMedia) -> QueueOrigin {
        QueueOrigin::single_media(media.location.as_str(), media.name.as_str(), "")
    }
}

fn media(location: &str, name: &str) -> Arc<FakeMedia> {
    Arc::new(FakeMedia::new(location, name))
}

fn dto(kind: RecentItemKind, source_id: &str, title: &str, last_played_seconds: i64) -> RecentEntryDto {
    RecentEntryDto {
        id: QueueOrigin::entry_id_for(kind, source_id),
        kind,
        source_id: source_id.to_string(),
        title: title.to_string(),
        last_played: DateTimeOffset::from_unix_seconds(last_played_seconds).expect("valid seconds"),
        ..RecentEntryDto::default()
    }
}

fn same(a: &Arc<dyn RecentItem<FakeMedia>>, b: &Arc<dyn RecentItem<FakeMedia>>) -> bool {
    Arc::ptr_eq(a, b)
}

// ---------------------------------------------------------------------------
// Recording & dedupe
// ---------------------------------------------------------------------------

#[test]
fn folder_shortcut_and_loose_files_are_tracked_separately_and_promote() {
    let harness = Harness::new();
    let folder = QueueOrigin::media_collection("Folder", Some("/music"), None);
    let folder_id = folder.entry_id();

    assert!(harness.record(folder.clone(), None));
    assert_eq!(harness.names(), ["Folder"]);
    assert_eq!(harness.entries()[0].kind(), RecentItemKind::MediaCollection);

    let a = media("/music/a.mp3", "A");
    let b = media("/music/b.mp3", "B");
    assert!(harness.record(Harness::single_origin(&a), Some(Arc::clone(&a))));
    assert!(harness.record(Harness::single_origin(&b), Some(Arc::clone(&b))));
    assert_eq!(harness.names(), ["B", "A", "Folder"]);

    // Replaying the folder promotes the existing folder card without duplicating it or its loose tracks.
    assert!(harness.record(folder, None));
    assert_eq!(harness.names(), ["Folder", "B", "A"]);
    assert_eq!(harness.entries().len(), 3);
    assert_eq!(harness.db_ids().len(), 3);
    assert!(harness.db_ids().contains(&folder_id));
}

#[test]
fn deferred_upgrade_replaces_initial_single_media_in_place() {
    let harness = Harness::new();
    let stream = media("https://example.com/live.m3u8", "Live Stream");
    let single = Harness::single_origin(&stream);
    let single_id = single.entry_id();
    assert!(harness.record(single, Some(Arc::clone(&stream))));
    assert_eq!(harness.names(), ["Live Stream"]);
    assert_eq!(harness.db_ids().as_slice(), std::slice::from_ref(&single_id));

    let upgrade = QueueOrigin::media_collection("Live Stream", Some("https://example.com/live.m3u8"), None);
    let upgrade_id = upgrade.entry_id();
    assert_ne!(upgrade_id, single_id);
    assert!(harness.record_replacing(upgrade, None, Some(&single_id)));
    assert_eq!(harness.names(), ["Live Stream"]);
    let entries = harness.entries();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].kind(), RecentItemKind::MediaCollection);
    assert_eq!(harness.db_ids(), [upgrade_id]);
}

#[test]
fn delayed_upgrade_replaces_original_track_not_newest() {
    let harness = Harness::new();
    let stream = media("https://example.com/live.m3u8", "Live Stream");
    let single_id = Harness::single_origin(&stream).entry_id();
    assert!(harness.record(Harness::single_origin(&stream), Some(Arc::clone(&stream))));

    let other = media("/music/other.mp3", "Other");
    assert!(harness.record(Harness::single_origin(&other), Some(Arc::clone(&other))));
    assert_eq!(harness.names(), ["Other", "Live Stream"]);

    let upgrade = QueueOrigin::media_collection("Live Stream", Some("https://example.com/live.m3u8"), None);
    assert!(harness.record_replacing(upgrade, None, Some(&single_id)));
    assert_eq!(harness.names(), ["Live Stream", "Other"]);
    assert_eq!(harness.entries()[0].kind(), RecentItemKind::MediaCollection);
    assert_eq!(harness.db_ids().len(), 2);
    assert!(!harness.db_ids().contains(&single_id));
}

#[test]
fn album_origin_yields_one_entry_and_replayed_tracks_are_not_duplicated() {
    let harness = Harness::new();
    let live_album = Arc::new(Card::placeholder(RecentItemKind::Album, "Live Album"));
    harness
        .state
        .albums
        .borrow_mut()
        .insert("album-key".to_string(), Arc::clone(&live_album));
    let origin = QueueOrigin::album("album-key", "Live Album", "Artist");

    assert!(harness.record(origin.clone(), None));
    assert!(harness.record(origin.clone(), None));
    assert_eq!(harness.entries().len(), 1);
    let entry = &harness.entries()[0];
    assert_eq!(entry.kind(), RecentItemKind::Album);
    assert!(same(entry, &erase(Arc::clone(&live_album))));
    assert!(harness.state.album_placeholder_calls.borrow().is_empty());
    assert_eq!(harness.db_ids(), [origin.entry_id()]);
}

#[test]
fn album_and_artist_origins_fall_back_to_placeholders_and_unknown_playlist_is_ignored() {
    let harness = Harness::new();

    let album_origin = QueueOrigin::album("missing-key", "Missing Album", "Some Artist");
    assert!(harness.record(album_origin, None));
    assert_eq!(harness.names(), ["Missing Album"]);
    assert_eq!(
        harness.state.album_placeholder_calls.borrow().as_slice(),
        [("Missing Album".to_string(), "Some Artist".to_string())]
    );

    let artist_origin = QueueOrigin::artist("missing-artist", "Missing Artist");
    assert!(harness.record(artist_origin, None));
    assert_eq!(harness.names(), ["Missing Artist", "Missing Album"]);
    assert_eq!(
        harness.state.artist_placeholder_calls.borrow().as_slice(),
        ["Missing Artist".to_string()]
    );

    // A playlist origin resolves only to a live playlist; unknown ids are ignored without state changes.
    let before = harness.db_ids();
    assert!(!harness.record(QueueOrigin::playlist("unknown", "Unknown"), None));
    assert_eq!(harness.names(), ["Missing Artist", "Missing Album"]);
    assert_eq!(harness.db_ids(), before);
}

#[test]
fn individually_tracked_origin_without_media_is_ignored() {
    let harness = Harness::new();
    let single = QueueOrigin::single_media("/loose/file.mp3", "File", "");
    assert!(!harness.record(single, None));
    let empty_collection = QueueOrigin::media_collection("Loose Folder", None, None);
    assert!(!harness.record(empty_collection, None));
    assert!(harness.entries().is_empty());
    assert!(harness.db_entries().is_empty());
    assert_eq!(harness.database.recent_load_count(), 0);
}

#[test]
fn live_single_media_instance_replaces_retained_wrapper_and_same_instance_is_kept() {
    let harness = Harness::new();
    let first = media("/music/a.mp3", "A");
    let origin = Harness::single_origin(&first);
    let id = origin.entry_id();
    harness.seed(dto(
        RecentItemKind::SingleMedia,
        "/music/a.mp3",
        "A",
        1_700_000_001,
    ));
    assert!(harness.load(false));
    assert_eq!(harness.entries().len(), 1);
    let loaded = Arc::clone(&harness.entries()[0]);
    assert_eq!(loaded.name(), "A");

    let second = media("/music/a.mp3", "A");
    assert!(harness.record(origin.clone(), Some(Arc::clone(&second))));
    let wrapped = Arc::clone(&harness.entries()[0]);
    assert!(!same(&loaded, &wrapped), "new live instance gets a new wrapper");
    assert!(Arc::ptr_eq(wrapped.media().expect("media"), &second));
    assert_eq!(harness.db_ids(), [id]);

    let wraps = harness.state.wrap_calls.get();
    assert!(harness.record(origin, Some(Arc::clone(&second))));
    assert_eq!(harness.state.wrap_calls.get(), wraps, "same media keeps wrapper");
    assert!(same(&wrapped, &harness.entries()[0]));
}

#[test]
fn prune_keeps_newest_100_entries_and_persists_them() {
    let harness = Harness::new();
    for index in 0..105 {
        let location = format!("/music/track-{index:03}.mp3");
        let name = format!("Track {index:03}");
        let media = media(&location, &name);
        assert!(harness.record(Harness::single_origin(&media), Some(Arc::clone(&media))));
    }
    let entries = harness.entries();
    assert_eq!(entries.len(), MAX_RECENT_ITEMS);
    assert_eq!(entries[0].name(), "Track 104");
    assert_eq!(entries[99].name(), "Track 005");
    assert_eq!(harness.db_entries().len(), MAX_RECENT_ITEMS);
    assert_eq!(harness.database.recent_load_count(), 1);
}

#[test]
fn remove_and_clear_update_the_context_and_database() {
    let harness = Harness::new();
    let a = media("/music/a.mp3", "A");
    let b = media("/music/b.mp3", "B");
    assert!(harness.record(Harness::single_origin(&a), Some(Arc::clone(&a))));
    assert!(harness.record(Harness::single_origin(&b), Some(Arc::clone(&b))));
    assert_eq!(harness.names(), ["B", "A"]);

    let b_card = Arc::clone(&harness.entries()[0]);
    assert!(harness.coordinator.borrow_mut().remove(&b_card));
    assert!(!harness.coordinator.borrow_mut().remove(&b_card));
    assert_eq!(harness.names(), ["A"]);
    assert_eq!(
        harness.db_ids(),
        [QueueOrigin::entry_id_for(
            RecentItemKind::SingleMedia,
            "/music/a.mp3"
        )]
    );

    harness.coordinator.borrow_mut().clear();
    assert!(harness.entries().is_empty());
    assert!(harness.coordinator.borrow().is_loaded());
    assert!(harness.db_entries().is_empty());
}

// ---------------------------------------------------------------------------
// Loading, coalescing, reloads & failure paths
// ---------------------------------------------------------------------------

#[test]
fn failed_first_load_leaves_not_loaded_and_retries() {
    let harness = Harness::new();
    harness.seed(dto(
        RecentItemKind::SingleMedia,
        "/music/a.mp3",
        "A",
        1_700_000_001,
    ));
    harness.database.fail_next_recent_load();
    assert!(!harness.load(false));
    assert!(!harness.coordinator.borrow().is_loaded());
    assert!(harness.entries().is_empty());
    assert_eq!(harness.database.recent_load_count(), 1);

    assert!(harness.load(false));
    assert!(harness.coordinator.borrow().is_loaded());
    assert_eq!(harness.names(), ["A"]);
    assert_eq!(harness.database.recent_load_count(), 2);
    assert!(!harness.load(false), "loaded list short-circuits");
    assert_eq!(harness.database.recent_load_count(), 2);
}

#[test]
fn in_flight_load_coalesces_without_force_and_force_supersedes_it() {
    let harness = Harness::new();
    harness.seed(dto(
        RecentItemKind::SingleMedia,
        "/music/a.mp3",
        "A",
        1_700_000_001,
    ));
    let job = harness
        .coordinator
        .borrow_mut()
        .begin_load(false)
        .expect("first load job");
    let generation = job.generation();
    assert_eq!(
        harness.coordinator.borrow().in_flight_generation(),
        Some(generation)
    );
    assert!(
        harness.coordinator.borrow_mut().begin_load(false).is_none(),
        "in-flight load coalesces"
    );

    // A forced load supersedes the first job.
    let fresh = harness
        .coordinator
        .borrow_mut()
        .begin_load(true)
        .expect("forced load job");
    assert_ne!(fresh.generation(), generation);
    let stale_outcome = job.run();
    assert_eq!(stale_outcome.generation(), generation);
    assert!(!harness.coordinator.borrow_mut().apply_load(stale_outcome));
    assert!(harness.entries().is_empty(), "stale outcome ignored");

    let outcome = fresh.run();
    assert!(harness.coordinator.borrow_mut().apply_load(outcome));
    assert_eq!(harness.names(), ["A"]);
    assert_eq!(harness.coordinator.borrow().in_flight_generation(), None);
    assert!(harness.coordinator.borrow_mut().begin_load(false).is_none());
}

#[test]
fn dropped_load_job_clears_its_in_flight_marker() {
    let harness = Harness::new();
    let job = harness.coordinator.borrow_mut().begin_load(false).expect("job");
    assert!(harness.coordinator.borrow().in_flight_generation().is_some());
    drop(job);
    assert_eq!(harness.coordinator.borrow().in_flight_generation(), None);
    assert!(harness.coordinator.borrow_mut().begin_load(false).is_some());
}

#[test]
fn force_reload_supersedes_stale_in_flight_and_keeps_fresh_result() {
    let harness = Harness::new();
    harness.seed(dto(
        RecentItemKind::SingleMedia,
        "/music/old.mp3",
        "Old",
        1_700_000_001,
    ));
    let old_job = harness
        .coordinator
        .borrow_mut()
        .begin_load(true)
        .expect("old job");
    let old_outcome = old_job.run();

    harness.database.clear_recent_entries().expect("clear seed");
    harness.seed(dto(
        RecentItemKind::SingleMedia,
        "/music/new.mp3",
        "New",
        1_700_000_002,
    ));
    assert!(harness.load(true));
    assert_eq!(harness.names(), ["New"]);
    assert!(!harness.coordinator.borrow_mut().apply_load(old_outcome));
    assert_eq!(harness.names(), ["New"]);
    assert!(harness.coordinator.borrow().is_loaded());
}

#[test]
fn clear_while_load_is_in_flight_leaves_list_empty() {
    let harness = Harness::new();
    harness.seed(dto(
        RecentItemKind::SingleMedia,
        "/music/a.mp3",
        "A",
        1_700_000_001,
    ));
    let job = harness.coordinator.borrow_mut().begin_load(false).expect("job");
    let outcome = job.run();
    harness.coordinator.borrow_mut().clear();
    assert!(harness.entries().is_empty());
    assert!(harness.coordinator.borrow().is_loaded());
    assert!(!harness.coordinator.borrow_mut().apply_load(outcome));
    assert!(harness.entries().is_empty());
    assert!(harness.db_entries().is_empty());
    assert_eq!(harness.coordinator.borrow().in_flight_generation(), None);
}

#[test]
fn recording_while_load_is_in_flight_supersedes_the_stale_load() {
    let harness = Harness::new();
    harness.seed(dto(
        RecentItemKind::SingleMedia,
        "/music/a.mp3",
        "A",
        1_700_000_001,
    ));
    let old_job = harness
        .coordinator
        .borrow_mut()
        .begin_load(true)
        .expect("background job");
    let old_outcome = old_job.run();
    assert_eq!(harness.database.recent_load_count(), 1);

    let b = media("/music/b.mp3", "B");
    assert!(harness.record(Harness::single_origin(&b), Some(Arc::clone(&b))));
    assert_eq!(harness.names(), ["B", "A"]);
    assert_eq!(harness.database.recent_load_count(), 2);
    assert!(!harness.coordinator.borrow_mut().apply_load(old_outcome));
    assert_eq!(harness.names(), ["B", "A"]);
    assert!(harness.coordinator.borrow().is_loaded());
}

#[test]
fn background_load_job_is_send_and_can_run_off_thread() {
    let harness = Harness::new();
    harness.seed(dto(
        RecentItemKind::SingleMedia,
        "/music/a.mp3",
        "A",
        1_700_000_001,
    ));
    let job = harness.coordinator.borrow_mut().begin_load(false).expect("job");
    let outcome = std::thread::spawn(move || job.run())
        .join()
        .expect("worker thread");
    assert!(harness.coordinator.borrow_mut().apply_load(outcome));
    assert_eq!(harness.names(), ["A"]);
}

#[test]
fn show_recent_gates_loading_and_recording_and_preserves_entries() {
    let harness = Harness::new();
    let a = media("/music/a.mp3", "A");
    assert!(harness.record(Harness::single_origin(&a), Some(Arc::clone(&a))));
    assert_eq!(harness.names(), ["A"]);
    let loads = harness.database.recent_load_count();

    harness.set_show_recent(false);
    let b = media("/music/b.mp3", "B");
    assert!(!harness.record(Harness::single_origin(&b), Some(Arc::clone(&b))));
    assert!(!harness.load(true));
    assert!(harness.coordinator.borrow_mut().begin_load(true).is_none());
    assert_eq!(harness.names(), ["A"]);
    assert_eq!(harness.db_ids().len(), 1);
    assert_eq!(harness.database.recent_load_count(), loads);

    harness.set_show_recent(true);
    assert_eq!(harness.names(), ["A"], "disabled recording preserved the list");
}

#[test]
fn force_reload_reuses_existing_collection_card_and_refreshes_placeholder_cards() {
    let harness = Harness::new();
    let folder = dto(RecentItemKind::MediaCollection, "/music", "Folder", 1_700_000_001);
    let playlist = dto(RecentItemKind::Playlist, "playlist-1", "Roadtrip", 1_700_000_002);
    let artist = dto(RecentItemKind::Artist, "artist-1", "Artist One", 1_700_000_003);
    let folder_id = folder.id.clone();
    harness.seed(folder);
    harness.seed(playlist);
    harness.seed(artist);

    assert!(harness.load(false));
    assert_eq!(harness.names(), ["Artist One", "Roadtrip", "Folder"]);
    let first_collection = Arc::clone(&harness.entries()[2]);
    assert_eq!(harness.state.collection_creates.get(), 1);
    assert_eq!(harness.state.playlist_placeholder_calls.borrow().len(), 1);
    assert_eq!(harness.state.artist_placeholder_calls.borrow().len(), 1);
    assert!(first_collection.token().is_none());

    let live_playlist = Arc::new(Card::playlist("playlist-1", "Roadtrip Live"));
    let live_artist = Arc::new(Card::placeholder(RecentItemKind::Artist, "Artist Live"));
    harness
        .state
        .playlists
        .borrow_mut()
        .insert("playlist-1".to_string(), Arc::clone(&live_playlist));
    harness
        .state
        .artists
        .borrow_mut()
        .insert("artist-1".to_string(), Arc::clone(&live_artist));

    let updated_folder = RecentEntryDto {
        token: Some("folder-token".to_string()),
        ..dto(RecentItemKind::MediaCollection, "/music", "Folder", 1_700_000_001)
    };
    harness
        .database
        .upsert_recent_entry(&updated_folder, None, MAX_RECENT_ITEMS)
        .expect("update token");

    assert!(harness.load(true));
    assert_eq!(harness.names(), ["Artist Live", "Roadtrip Live", "Folder"]);
    let entries = harness.entries();
    assert_eq!(
        harness.state.collection_creates.get(),
        1,
        "the existing collection card is reused"
    );
    assert!(same(&first_collection, &entries[2]));
    assert_eq!(entries[2].token().as_deref(), Some("folder-token"));
    assert!(same(&entries[0], &erase(Arc::clone(&live_artist))));
    assert!(same(&entries[1], &erase(Arc::clone(&live_playlist))));
    assert!(harness.db_ids().contains(&folder_id));
}

#[test]
fn restart_loads_placeholders_then_relinks_live_playlist_album_and_artist() {
    let harness = Harness::new();
    harness.seed(dto(
        RecentItemKind::Playlist,
        "pl-1",
        "Saved Playlist",
        1_700_000_001,
    ));
    let mut album = dto(RecentItemKind::Album, "album-1", "Album", 1_700_000_002);
    album.subtitle = Some("Album Artist".to_string());
    harness.seed(album);
    harness.seed(dto(RecentItemKind::Artist, "artist-1", "Artist", 1_700_000_003));
    assert!(harness.load(false));
    let placeholders = harness.entries();
    assert_eq!(placeholders.len(), 3);
    assert_eq!(
        harness.state.album_placeholder_calls.borrow().as_slice(),
        [("Album".to_string(), "Album Artist".to_string())]
    );
    assert_eq!(
        harness.state.playlist_placeholder_calls.borrow().as_slice(),
        ["Saved Playlist"]
    );
    assert_eq!(
        harness.state.artist_placeholder_calls.borrow().as_slice(),
        ["Artist"]
    );

    let live_playlist = Arc::new(Card::playlist("pl-1", "Saved Playlist"));
    let live_album = Arc::new(Card::placeholder(RecentItemKind::Album, "Live Album"));
    let live_artist = Arc::new(Card::placeholder(RecentItemKind::Artist, "Live Artist"));
    harness
        .state
        .playlists
        .borrow_mut()
        .insert("pl-1".to_string(), Arc::clone(&live_playlist));
    harness
        .state
        .albums
        .borrow_mut()
        .insert("album-1".to_string(), Arc::clone(&live_album));
    harness
        .state
        .artists
        .borrow_mut()
        .insert("artist-1".to_string(), Arc::clone(&live_artist));

    assert!(harness.load(true));
    let entries = harness.entries();
    assert!(same(&entries[0], &erase(Arc::clone(&live_artist))));
    assert!(same(&entries[1], &erase(Arc::clone(&live_album))));
    assert!(same(&entries[2], &erase(Arc::clone(&live_playlist))));
    assert_eq!(
        harness.state.playlist_placeholder_calls.borrow().len(),
        1,
        "the existing placeholder is not reused as a live playlist"
    );
}

#[test]
fn library_change_ignores_while_loading_and_invalidates_when_show_recent_is_disabled() {
    let harness = Harness::new();
    harness.seed(dto(RecentItemKind::Album, "album-1", "Album", 1_700_000_001));
    assert!(harness.load(false));
    assert_eq!(harness.names(), ["Album"]);
    let placeholder = Arc::clone(&harness.entries()[0]);
    let live_album = Arc::new(Card::placeholder(RecentItemKind::Album, "Live Album"));
    harness
        .state
        .albums
        .borrow_mut()
        .insert("album-1".to_string(), Arc::clone(&live_album));

    harness.state.loading_music.set(true);
    assert!(!harness.coordinator.borrow_mut().handle_music_library_changed());
    assert!(same(&placeholder, &harness.entries()[0]));
    assert_eq!(harness.database.recent_load_count(), 1);

    harness.state.loading_music.set(false);
    harness.set_show_recent(false);
    assert!(!harness.coordinator.borrow_mut().handle_music_library_changed());
    assert!(!harness.coordinator.borrow().is_loaded());
    assert!(same(&placeholder, &harness.entries()[0]));

    harness.set_show_recent(true);
    assert!(harness.load(false));
    assert!(same(&harness.entries()[0], &erase(Arc::clone(&live_album))));
    assert!(harness.coordinator.borrow().is_loaded());
}

#[test]
fn music_library_change_force_reloads_when_loaded() {
    let harness = Harness::new();
    harness.seed(dto(RecentItemKind::Album, "album-1", "Album", 1_700_000_001));
    assert!(harness.load(false));
    let live_album = Arc::new(Card::placeholder(RecentItemKind::Album, "Live Album"));
    harness
        .state
        .albums
        .borrow_mut()
        .insert("album-1".to_string(), Arc::clone(&live_album));
    assert!(harness.coordinator.borrow_mut().handle_music_library_changed());
    assert_eq!(harness.database.recent_load_count(), 2);
    assert!(same(&harness.entries()[0], &erase(Arc::clone(&live_album))));
}

#[test]
fn force_reload_upgrades_single_media_to_the_linked_library_song_instance() {
    let harness = Harness::new();
    harness.seed(dto(
        RecentItemKind::SingleMedia,
        "/music/a.mp3",
        "A",
        1_700_000_001,
    ));
    assert!(harness.load(false));
    let loaded = Arc::clone(&harness.entries()[0]);
    assert_eq!(harness.state.wrap_calls.get(), 1);

    let library_song = media("/music/a.mp3", "A");
    harness
        .state
        .songs
        .borrow_mut()
        .insert("/music/a.mp3".to_string(), Arc::clone(&library_song));
    assert!(harness.load(true));
    let upgraded = Arc::clone(&harness.entries()[0]);
    assert!(!same(&loaded, &upgraded));
    assert!(Arc::ptr_eq(upgraded.media().expect("media"), &library_song));
    assert_eq!(harness.state.wrap_calls.get(), 2);

    // Already linked: the wrapper is retained.
    assert!(harness.load(true));
    assert!(same(&upgraded, &harness.entries()[0]));
    assert_eq!(harness.state.wrap_calls.get(), 2);
}

// ---------------------------------------------------------------------------
// Hydration details, timestamps & details loading
// ---------------------------------------------------------------------------

#[test]
fn hydration_applies_media_record_and_skips_unresolvable_rows() {
    let harness = Harness::new();
    let mut record_entry = dto(
        RecentItemKind::SingleMedia,
        "/music/a.mp3",
        "Fallback Title",
        1_700_000_003,
    );
    record_entry.media_record = Some(RawMediaRecordDto {
        path: "/music/a.mp3".to_string(),
        title: "Record Title".to_string(),
        ..RawMediaRecordDto::default()
    });
    harness.seed(record_entry);
    let empty_source = RecentEntryDto {
        id: "0|".to_string(),
        kind: RecentItemKind::SingleMedia,
        source_id: String::new(),
        title: "Empty".to_string(),
        last_played: DateTimeOffset::from_unix_seconds(1_700_000_002).expect("valid"),
        ..RecentEntryDto::default()
    };
    harness.seed(empty_source);

    assert!(harness.load(false));
    assert_eq!(harness.names(), ["Record Title"]);
    let entry = &harness.entries()[0];
    let wrapped = entry.media().expect("single media");
    assert_eq!(wrapped.location, "/music/a.mp3");
    assert_eq!(
        harness.state.media_from_entry_calls.borrow().as_slice(),
        ["/music/a.mp3"]
    );
}

#[test]
fn persisted_last_played_comes_from_the_clock() {
    let harness = Harness::new();
    let a = media("/music/a.mp3", "A");
    let b = media("/music/b.mp3", "B");
    assert!(harness.record(Harness::single_origin(&a), Some(Arc::clone(&a))));
    assert!(harness.record(Harness::single_origin(&b), Some(Arc::clone(&b))));
    let rows = harness.db_entries();
    assert_eq!(rows[0].source_id, "/music/b.mp3");
    assert_eq!(
        rows[0].last_played,
        DateTimeOffset::from_utc(TestNow::START_TICKS + 10_000_000).expect("valid")
    );
    assert_eq!(
        rows[1].last_played,
        DateTimeOffset::from_utc(TestNow::START_TICKS).expect("valid")
    );
}

#[test]
fn load_details_probes_only_single_media_cards_with_missing_details() {
    let harness = Harness::new();
    harness.seed(dto(
        RecentItemKind::SingleMedia,
        "/music/a.mp3",
        "A",
        1_700_000_002,
    ));
    harness.seed(dto(
        RecentItemKind::MediaCollection,
        "/music",
        "Folder",
        1_700_000_001,
    ));
    assert!(harness.load(false));
    assert!(harness.state.details_loads.borrow().is_empty());

    harness.coordinator.borrow().load_details();
    assert_eq!(harness.state.details_loads.borrow().as_slice(), ["/music/a.mp3"]);
    harness.coordinator.borrow().load_details();
    assert_eq!(
        harness.state.details_loads.borrow().len(),
        1,
        "cards whose media is already loaded are skipped"
    );

    let b = media("/music/b.mp3", "B");
    assert!(harness.record(Harness::single_origin(&b), Some(Arc::clone(&b))));
    assert_eq!(
        harness.state.details_loads.borrow().as_slice(),
        ["/music/a.mp3", "/music/b.mp3"]
    );
    let folder = QueueOrigin::media_collection("Folder", Some("/music"), None);
    assert!(harness.record(folder, None));
    assert_eq!(harness.state.details_loads.borrow().len(), 2);
}

// ---------------------------------------------------------------------------
// Playlist collection wiring
// ---------------------------------------------------------------------------

#[test]
fn playlist_rename_and_delete_update_recent_and_database_through_subscription() {
    let harness = Harness::new();
    let original = Arc::new(Card::playlist("pl-1", "Roadtrip"));
    harness
        .state
        .playlists
        .borrow_mut()
        .insert("pl-1".to_string(), Arc::clone(&original));
    harness
        .playlists
        .borrow_mut()
        .playlists_mut()
        .insert(0, Arc::clone(&original));
    let bus = Rc::new(MessageBus::new());
    let subscriptions = RecentMediaCoordinator::subscribe(&harness.coordinator, &bus);
    assert_eq!(subscriptions.len(), 2);

    assert!(harness.record(QueueOrigin::playlist("pl-1", "Roadtrip"), None));
    assert_eq!(harness.names(), ["Roadtrip"]);
    let old_entry_id = harness.db_ids()[0].clone();

    let renamed = Arc::new(Card::playlist("pl-1", "Roadtrip Renamed"));
    harness
        .playlists
        .borrow_mut()
        .playlists_mut()
        .replace(0, Arc::clone(&renamed));
    assert_eq!(harness.names(), ["Roadtrip Renamed"]);
    assert!(same(&harness.entries()[0], &erase(Arc::clone(&renamed))));
    assert_eq!(harness.db_ids(), [old_entry_id]);

    let removed = harness.playlists.borrow_mut().playlists_mut().remove_at(0);
    assert!(removed.is_some());
    assert!(harness.entries().is_empty());
    assert!(harness.db_entries().is_empty());
    subscriptions.unsubscribe();
}

#[test]
fn queued_playlist_changes_drain_with_a_report() {
    let harness = Harness::new();
    let playlist = Arc::new(Card::playlist("pl-2", "Queued"));
    harness
        .state
        .playlists
        .borrow_mut()
        .insert("pl-2".to_string(), Arc::clone(&playlist));
    harness
        .playlists
        .borrow_mut()
        .playlists_mut()
        .insert(0, Arc::clone(&playlist));
    let bus = Rc::new(MessageBus::new());
    let subscriptions = RecentMediaCoordinator::subscribe(&harness.coordinator, &bus);
    assert!(harness.record(QueueOrigin::playlist("pl-2", "Queued"), None));

    // Hold the coordinator borrowed while the collection changes so the listener must queue the event.
    let guard = harness.coordinator.borrow_mut();
    let _ = harness.playlists.borrow_mut().playlists_mut().remove_at(0);
    drop(guard);

    assert_eq!(harness.entries().len(), 1, "queued until drained");
    let report = harness.coordinator.borrow_mut().drain();
    assert_eq!(report.playlist_changes, 1);
    assert_eq!(report.removed, 1);
    assert_eq!(report.refreshed, 0);
    assert!(harness.entries().is_empty());
    assert!(harness.db_entries().is_empty());
    let empty = harness.coordinator.borrow_mut().drain();
    assert_eq!(empty.playlist_changes, 0);
    subscriptions.unsubscribe();
}

// ---------------------------------------------------------------------------
// Message bus wiring & snapshot atomicity
// ---------------------------------------------------------------------------

#[test]
fn subscribe_wires_session_library_and_playlist_messages_and_unsubscribes() {
    let harness = Harness::new();
    harness.seed(dto(RecentItemKind::Album, "album-bus", "Album", 1_700_000_001));
    let bus = Rc::new(MessageBus::new());
    let subscriptions = RecentMediaCoordinator::subscribe(&harness.coordinator, &bus);
    assert_eq!(subscriptions.len(), 2);

    // QueueSessionStartedMessage records an entry.
    let song = media("/music/bus.mp3", "Bus Song");
    bus.broadcast(QueueSessionStartedMessage::new(
        Harness::single_origin(&song),
        Some(Arc::clone(&song)),
        None,
    ));
    assert_eq!(harness.names(), ["Bus Song", "Album"]);
    assert_eq!(harness.db_ids().len(), 2);

    // A loaded album list reloads and relinks when a MusicLibrary snapshot arrives.
    let live_album = Arc::new(Card::placeholder(RecentItemKind::Album, "Album Live"));
    harness
        .state
        .albums
        .borrow_mut()
        .insert("album-bus".to_string(), Arc::clone(&live_album));
    let sender = harness.coordinator.borrow().context().id();
    let old_library = MusicLibrary::with_placeholders(
        Arc::new(Card::placeholder(RecentItemKind::Album, "Unknown Album")),
        Arc::new(Card::placeholder(RecentItemKind::Artist, "Unknown Artist")),
    );
    let new_library = MusicLibrary::with_placeholders(
        Arc::new(Card::placeholder(RecentItemKind::Album, "Unknown Album")),
        Arc::new(Card::placeholder(RecentItemKind::Artist, "Unknown Artist")),
    );
    let loads_before = harness.database.recent_load_count();
    bus.broadcast(PropertyChangedMessage::<MusicLibrary<FakeSong, Card, Card>>::new(
        sender,
        "Music",
        old_library,
        new_library,
    ));
    assert_eq!(harness.database.recent_load_count(), loads_before + 1);
    assert_eq!(harness.names(), ["Bus Song", "Album Live"]);

    // Playlist changes are observed while subscribed.
    let playlist = Arc::new(Card::playlist("bus-pl", "Bus Playlist"));
    harness
        .state
        .playlists
        .borrow_mut()
        .insert("bus-pl".to_string(), Arc::clone(&playlist));
    harness
        .playlists
        .borrow_mut()
        .playlists_mut()
        .insert(0, Arc::clone(&playlist));
    bus.broadcast(QueueSessionStartedMessage::<FakeMedia>::new(
        QueueOrigin::playlist("bus-pl", "Bus Playlist"),
        None,
        None,
    ));
    assert_eq!(harness.names()[0], "Bus Playlist");

    subscriptions.unsubscribe();
    let after_unsubscribe = harness.names();
    let other = media("/music/ignored.mp3", "Ignored");
    bus.broadcast(QueueSessionStartedMessage::new(
        Harness::single_origin(&other),
        Some(Arc::clone(&other)),
        None,
    ));
    let loads_after_unsubscribe = harness.database.recent_load_count();
    bus.broadcast(PropertyChangedMessage::<MusicLibrary<FakeSong, Card, Card>>::new(
        sender,
        "Music",
        MusicLibrary::with_placeholders(
            Arc::new(Card::placeholder(RecentItemKind::Album, "Unknown Album")),
            Arc::new(Card::placeholder(RecentItemKind::Artist, "Unknown Artist")),
        ),
        MusicLibrary::with_placeholders(
            Arc::new(Card::placeholder(RecentItemKind::Album, "Unknown Album")),
            Arc::new(Card::placeholder(RecentItemKind::Artist, "Unknown Artist")),
        ),
    ));
    let _ = harness.playlists.borrow_mut().playlists_mut().remove_at(0);
    assert_eq!(harness.names(), after_unsubscribe);
    assert_eq!(harness.database.recent_load_count(), loads_after_unsubscribe);
}

#[test]
fn dropping_the_subscription_guard_unsubscribes() {
    let harness = Harness::new();
    let bus = Rc::new(MessageBus::new());
    {
        let _guard = RecentMediaCoordinator::subscribe(&harness.coordinator, &bus);
        let a = media("/music/a.mp3", "A");
        bus.broadcast(QueueSessionStartedMessage::new(
            Harness::single_origin(&a),
            Some(Arc::clone(&a)),
            None,
        ));
        assert_eq!(harness.names(), ["A"]);
    }
    let b = media("/music/b.mp3", "B");
    bus.broadcast(QueueSessionStartedMessage::new(
        Harness::single_origin(&b),
        Some(Arc::clone(&b)),
        None,
    ));
    assert_eq!(harness.names(), ["A"]);
}

#[test]
fn snapshots_are_atomic_capped_and_distinct_across_loads() {
    let harness = Harness::new();
    for index in 0..130 {
        let source = format!("/music/library-{index:03}.mp3");
        let title = format!("Library {index:03}");
        let mut entry = dto(
            RecentItemKind::SingleMedia,
            &source,
            &title,
            1_700_000_000 + index,
        );
        entry.id = QueueOrigin::entry_id_for(RecentItemKind::SingleMedia, &source);
        harness.seed(entry);
    }
    assert!(harness.load(false));
    let loaded = harness.entries();
    assert_eq!(loaded.len(), MAX_RECENT_ITEMS);
    for left in 0..loaded.len() {
        for right in (left + 1)..loaded.len() {
            assert!(!same(&loaded[left], &loaded[right]));
        }
    }
    assert_eq!(harness.names()[0], "Library 129");

    let lengths = Rc::new(RefCell::new(Vec::new()));
    let lengths_log = Rc::clone(&lengths);
    let _subscription = harness
        .coordinator
        .borrow_mut()
        .context_mut()
        .on_recent_changed(move |_, new| lengths_log.borrow_mut().push(new.len()));
    for index in 0..110 {
        let location = format!("/music/new-{index:03}.mp3");
        let name = format!("New {index:03}");
        let media = media(&location, &name);
        assert!(harness.record(Harness::single_origin(&media), Some(Arc::clone(&media))));
    }
    let observed = lengths.borrow().clone();
    assert_eq!(observed.len(), 110);
    assert!(observed.iter().all(|&len| len == MAX_RECENT_ITEMS));
    let entries = harness.entries();
    assert_eq!(entries.len(), MAX_RECENT_ITEMS);
    assert_eq!(entries[0].name(), "New 109");
    for left in 0..entries.len() {
        for right in (left + 1)..entries.len() {
            assert!(!same(&entries[left], &entries[right]));
        }
    }
}

#[test]
fn max_recent_items_matches_the_context_constant() {
    assert_eq!(MAX_RECENT_ITEMS, RecentContext::<u32>::MAX_RECENT_ITEMS);
}
