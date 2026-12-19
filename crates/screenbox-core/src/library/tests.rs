//! Unit tests for the library pipeline: keys, grouping, genres, snapshot assembly.
//!
//! The tests use a minimal in-memory entity set (`TestSong`/`TestAlbum`/`TestArtist`) so the grouping rules are
//! verified without P5-B3's view models. Every rule asserted here comes from an upstream line quoted in the module
//! docs of [`super::grouping`].

use std::sync::{Arc, Mutex};

use crate::enums::MediaPlaybackType;
use crate::models::library::{Located, Named};
use crate::models::{MediaInfo, MusicInfo, VideoInfo};
use crate::time::DateTimeOffset;

use super::entities::{LibraryAlbum, LibraryArtist, LibraryEntityFactory, LibraryMediaEntity};
use super::grouping::{
    AlbumGrouping, ArtistGrouping, album_display_artist, album_key, artist_key, extract_genres,
    song_identity, split_artist_names,
};
use super::scanner::{MusicScanSnapshot, VideoScanSnapshot};
use super::service::LibraryService;

// -----------------------------------------------------------------------
// Test entities: the smallest thing that satisfies the three traits
// -----------------------------------------------------------------------

#[derive(Debug, Default)]
struct TestSong {
    location: String,
    name: String,
    info: MediaInfo,
    date_added: DateTimeOffset,
    album: Mutex<Option<Arc<TestAlbum>>>,
    artists: Mutex<Vec<Arc<TestArtist>>>,
}

impl TestSong {
    fn music(location: &str, title: &str, artist: &str, album: &str) -> Self {
        Self::with_album_artist(location, title, artist, album, "")
    }

    fn with_album_artist(location: &str, title: &str, artist: &str, album: &str, album_artist: &str) -> Self {
        let mut info = MediaInfo::new(MediaPlaybackType::Music);
        info.music_properties = MusicInfo {
            title: title.to_string(),
            artist: artist.to_string(),
            album: album.to_string(),
            album_artist: album_artist.to_string(),
            ..MusicInfo::default()
        };
        Self {
            location: location.to_string(),
            name: title.to_string(),
            info,
            date_added: DateTimeOffset::MIN,
            album: Mutex::new(None),
            artists: Mutex::new(Vec::new()),
        }
    }

    fn with_year(mut self, year: u32) -> Self {
        self.info.music_properties.year = year;
        self
    }

    fn with_genre(mut self, genre: &str) -> Self {
        self.info.music_properties.genre = genre.to_string();
        self
    }

    fn with_date_added(mut self, date_added: DateTimeOffset) -> Self {
        self.date_added = date_added;
        self
    }

    fn video(location: &str, title: &str) -> Self {
        let mut info = MediaInfo::new(MediaPlaybackType::Video);
        info.video_properties = VideoInfo {
            title: title.to_string(),
            ..VideoInfo::default()
        };
        Self {
            location: location.to_string(),
            name: title.to_string(),
            info,
            date_added: DateTimeOffset::MIN,
            album: Mutex::new(None),
            artists: Mutex::new(Vec::new()),
        }
    }
}

impl Located for TestSong {
    fn location(&self) -> &str {
        &self.location
    }
}

impl Named for TestSong {
    fn name(&self) -> &str {
        &self.name
    }
}

impl LibraryMediaEntity for TestSong {
    type Album = TestAlbum;
    type Artist = TestArtist;

    fn media_info(&self) -> &MediaInfo {
        &self.info
    }

    fn date_added(&self) -> DateTimeOffset {
        self.date_added
    }

    fn set_album(&self, album: Option<Arc<Self::Album>>) {
        *self.album.lock().expect("album lock") = album;
    }

    fn set_artists(&self, artists: Vec<Arc<Self::Artist>>) {
        *self.artists.lock().expect("artist lock") = artists;
    }

    fn album(&self) -> Option<Arc<Self::Album>> {
        self.album.lock().expect("album lock").clone()
    }

    fn artists(&self) -> Vec<Arc<Self::Artist>> {
        self.artists.lock().expect("artist lock").clone()
    }
}

#[derive(Debug)]
struct TestAlbum {
    name: String,
    album_artist: String,
    year: Mutex<Option<u32>>,
    date_added: Mutex<DateTimeOffset>,
    songs: Mutex<Vec<Arc<TestSong>>>,
    display_artist: Mutex<Option<String>>,
}

impl TestAlbum {
    fn new(name: &str, album_artist: &str) -> Self {
        Self {
            name: name.to_string(),
            album_artist: album_artist.to_string(),
            year: Mutex::new(None),
            date_added: Mutex::new(DateTimeOffset::MIN),
            songs: Mutex::new(Vec::new()),
            display_artist: Mutex::new(None),
        }
    }
}

impl LibraryAlbum<TestSong> for TestAlbum {
    fn name(&self) -> &str {
        &self.name
    }

    fn album_artist(&self) -> &str {
        &self.album_artist
    }

    fn year(&self) -> Option<u32> {
        *self.year.lock().expect("year lock")
    }

    fn set_year_if_missing(&self, year: u32) {
        if year == 0 {
            return;
        }
        let mut current = self.year.lock().expect("year lock");
        if current.is_none() {
            *current = Some(year);
        }
    }

    fn date_added(&self) -> DateTimeOffset {
        *self.date_added.lock().expect("date lock")
    }

    fn update_date_added(&self, candidate: DateTimeOffset) {
        if candidate == DateTimeOffset::MIN {
            return;
        }
        let mut current = self.date_added.lock().expect("date lock");
        if *current == DateTimeOffset::MIN || *current > candidate {
            *current = candidate;
        }
    }

    fn add_related_song(&self, song: Arc<TestSong>) {
        self.songs.lock().expect("songs lock").push(song);
    }

    fn remove_related_song(&self, song: &Arc<TestSong>) {
        self.songs
            .lock()
            .expect("songs lock")
            .retain(|candidate| !Arc::ptr_eq(candidate, song));
    }

    fn related_song_count(&self) -> usize {
        self.songs.lock().expect("songs lock").len()
    }

    fn set_display_artist(&self, artist: Option<&str>) {
        *self.display_artist.lock().expect("artist lock") = artist.map(str::to_string);
    }
}

#[derive(Debug)]
struct TestArtist {
    name: String,
    songs: Mutex<Vec<Arc<TestSong>>>,
}

impl TestArtist {
    fn new(name: &str) -> Self {
        Self {
            name: name.to_string(),
            songs: Mutex::new(Vec::new()),
        }
    }
}

impl LibraryArtist<TestSong> for TestArtist {
    fn name(&self) -> &str {
        &self.name
    }

    fn add_related_song(&self, song: Arc<TestSong>) {
        self.songs.lock().expect("songs lock").push(song);
    }

    fn remove_related_song(&self, song: &Arc<TestSong>) {
        self.songs
            .lock()
            .expect("songs lock")
            .retain(|candidate| !Arc::ptr_eq(candidate, song));
    }

    fn related_song_count(&self) -> usize {
        self.songs.lock().expect("songs lock").len()
    }
}

/// A factory that creates the test entities and remembers the placeholders.
#[derive(Default)]
struct TestFactory {
    unknown_album: Mutex<Option<Arc<TestAlbum>>>,
    unknown_artist: Mutex<Option<Arc<TestArtist>>>,
    probe_log: Mutex<Vec<String>>,
}

impl TestFactory {
    fn new() -> Self {
        Self::default()
    }
}

impl LibraryEntityFactory for TestFactory {
    type Song = TestSong;
    type Album = TestAlbum;
    type Artist = TestArtist;
    type Video = TestSong;

    fn create_song(&self, record: &crate::library::LibrarySongRecord) -> Arc<Self::Song> {
        self.probe_log.lock().expect("log lock").push(record.path.clone());
        let mut info = MediaInfo::new(MediaPlaybackType::Music);
        info.music_properties = MusicInfo {
            title: record.title.clone(),
            artist: record.artist.clone(),
            album: record.album.clone(),
            album_artist: record.album_artist.clone(),
            composers: record.composers.clone(),
            genre: record.genre.clone(),
            track_number: record.track_number,
            year: record.year,
            duration: record.duration,
            bitrate: record.bitrate,
        };
        Arc::new(TestSong {
            location: record.path.clone(),
            name: record.title.clone(),
            info,
            date_added: record.date_added,
            album: Mutex::new(None),
            artists: Mutex::new(Vec::new()),
        })
    }

    fn create_video(&self, record: &crate::library::LibraryVideoRecord) -> Arc<Self::Video> {
        let mut info = MediaInfo::new(MediaPlaybackType::Video);
        info.video_properties = VideoInfo {
            title: record.title.clone(),
            subtitle: record.subtitle.clone(),
            duration: record.duration,
            year: record.year,
            width: record.width,
            height: record.height,
            bitrate: record.bitrate,
            ..VideoInfo::default()
        };
        Arc::new(TestSong {
            location: record.path.clone(),
            name: record.title.clone(),
            info,
            date_added: record.date_added,
            album: Mutex::new(None),
            artists: Mutex::new(Vec::new()),
        })
    }

    fn create_album(&self, album: &str, album_artist: &str) -> Arc<Self::Album> {
        Arc::new(TestAlbum::new(album, album_artist))
    }

    fn create_artist(&self, artist: &str) -> Arc<Self::Artist> {
        Arc::new(TestArtist::new(artist))
    }

    fn unknown_album(&self) -> Arc<Self::Album> {
        let mut slot = self.unknown_album.lock().expect("album lock");
        Arc::clone(slot.get_or_insert_with(|| Arc::new(TestAlbum::new("", ""))))
    }

    fn unknown_artist(&self) -> Arc<Self::Artist> {
        let mut slot = self.unknown_artist.lock().expect("artist lock");
        Arc::clone(slot.get_or_insert_with(|| Arc::new(TestArtist::new(""))))
    }
}

fn song_record(path: &str, title: &str, artist: &str, album: &str) -> crate::library::LibrarySongRecord {
    crate::library::LibrarySongRecord {
        path: path.to_string(),
        title: title.to_string(),
        artist: artist.to_string(),
        album: album.to_string(),
        ..crate::library::LibrarySongRecord::default()
    }
}

fn music_snapshot(records: Vec<crate::library::LibrarySongRecord>) -> MusicScanSnapshot {
    MusicScanSnapshot {
        songs: records,
        cache_dirty: true,
        ..MusicScanSnapshot::default()
    }
}

// -----------------------------------------------------------------------
// Keys
// -----------------------------------------------------------------------

#[test]
fn album_key_folds_case_trims_and_joins_with_the_album_artist() {
    assert_eq!(
        album_key("  Abbey Road ", " The Beatles "),
        "abbey road;the beatles"
    );
    assert_eq!(album_key("Abbey Road", ""), "abbey road;");
    assert_eq!(
        album_key("   ", "The Beatles"),
        "",
        "a blank album name is the unknown album"
    );
    assert_eq!(album_key("", ""), "");
}

#[test]
fn artist_key_trims_and_folds_case() {
    assert_eq!(artist_key("  Daft Punk "), "daft punk");
    assert_eq!(artist_key("   "), "");
}

#[test]
fn artist_names_split_on_commas_and_semicolons_and_drop_blanks() {
    assert_eq!(split_artist_names("A, B"), vec!["A".to_string(), "B".to_string()]);
    assert_eq!(split_artist_names("A;B"), vec!["A".to_string(), "B".to_string()]);
    assert_eq!(
        split_artist_names(" A ,, B ; "),
        vec!["A".to_string(), "B".to_string()]
    );
    assert_eq!(split_artist_names("Solo"), vec!["Solo".to_string()]);
    assert!(split_artist_names("   ").is_empty());
}

// -----------------------------------------------------------------------
// Grouping
// -----------------------------------------------------------------------

#[test]
fn songs_with_the_same_album_and_album_artist_share_one_album() {
    let factory = TestFactory::new();
    let mut grouping = AlbumGrouping::new(factory.unknown_album());
    let first = Arc::new(TestSong::music("/m/1.mp3", "One", "Artist", "Album"));
    let second = Arc::new(TestSong::music("/m/2.mp3", "Two", "Artist", "Album"));
    grouping.add_song(&first, &|album, artist| factory.create_album(album, artist));
    grouping.add_song(&second, &|album, artist| factory.create_album(album, artist));

    let first_album = grouping.album_of(&first).cloned().expect("album");
    let second_album = grouping.album_of(&second).cloned().expect("album");
    assert!(Arc::ptr_eq(&first_album, &second_album));
    assert_eq!(first_album.related_song_count(), 2);
    assert_eq!(grouping.albums().len(), 1);
}

#[test]
fn the_same_album_name_by_different_album_artists_is_two_albums() {
    let factory = TestFactory::new();
    let mut grouping = AlbumGrouping::new(factory.unknown_album());
    let a = Arc::new(TestSong::with_album_artist(
        "/m/a.mp3",
        "A",
        "X",
        "Greatest Hits",
        "X",
    ));
    let b = Arc::new(TestSong::with_album_artist(
        "/m/b.mp3",
        "B",
        "Y",
        "Greatest Hits",
        "Y",
    ));
    grouping.add_song(&a, &|album, artist| factory.create_album(album, artist));
    grouping.add_song(&b, &|album, artist| factory.create_album(album, artist));
    assert_eq!(grouping.albums().len(), 2);
}

#[test]
fn a_song_without_an_album_goes_to_the_unknown_album_under_the_empty_key() {
    let factory = TestFactory::new();
    let unknown = factory.unknown_album();
    let mut grouping = AlbumGrouping::new(Arc::clone(&unknown));
    let song = Arc::new(TestSong::music("/m/x.mp3", "X", "Artist", ""));
    grouping.add_song(&song, &|album, artist| factory.create_album(album, artist));

    let album = grouping.album_of(&song).cloned().expect("album");
    assert!(Arc::ptr_eq(&album, &unknown));
    let albums = grouping.albums();
    assert_eq!(albums.len(), 1);
    assert_eq!(albums[0].0, "", "the unknown album is keyed by the empty string");
    assert!(Arc::ptr_eq(&albums[0].1, &unknown));
}

#[test]
fn album_year_is_taken_once_and_zero_is_ignored() {
    let factory = TestFactory::new();
    let mut grouping = AlbumGrouping::new(factory.unknown_album());
    let no_year = Arc::new(TestSong::music("/m/1.mp3", "One", "A", "Album"));
    let with_year = Arc::new(TestSong::music("/m/2.mp3", "Two", "A", "Album").with_year(1999));
    let later = Arc::new(TestSong::music("/m/3.mp3", "Three", "A", "Album").with_year(2005));
    for song in [&no_year, &with_year, &later] {
        grouping.add_song(song, &|album, artist| factory.create_album(album, artist));
    }
    let album = grouping.album_of(&no_year).cloned().expect("album");
    assert_eq!(album.year(), Some(1999), "the first non-zero year wins");
}

#[test]
fn album_date_added_is_the_earliest_song() {
    let factory = TestFactory::new();
    let mut grouping = AlbumGrouping::new(factory.unknown_album());
    let early = DateTimeOffset::from_utc_ticks(1_000, 0).expect("valid");
    let late = DateTimeOffset::from_utc_ticks(9_000, 0).expect("valid");
    let first = Arc::new(TestSong::music("/m/1.mp3", "One", "A", "Album").with_date_added(late));
    let second = Arc::new(TestSong::music("/m/2.mp3", "Two", "A", "Album").with_date_added(early));
    grouping.add_song(&first, &|album, artist| factory.create_album(album, artist));
    grouping.add_song(&second, &|album, artist| factory.create_album(album, artist));
    assert_eq!(grouping.album_of(&first).expect("album").date_added(), early);
}

#[test]
fn non_music_media_is_not_grouped() {
    let factory = TestFactory::new();
    let mut grouping = AlbumGrouping::new(factory.unknown_album());
    let video = Arc::new(TestSong::video("/v/clip.mp4", "Clip"));
    grouping.add_song(&video, &|album, artist| factory.create_album(album, artist));
    assert!(grouping.album_of(&video).is_none());
    assert!(grouping.albums().is_empty());
}

#[test]
fn removing_the_last_song_drops_the_album_entry() {
    let factory = TestFactory::new();
    let mut grouping = AlbumGrouping::new(factory.unknown_album());
    let song = Arc::new(TestSong::music("/m/1.mp3", "One", "A", "Album"));
    grouping.add_song(&song, &|album, artist| factory.create_album(album, artist));
    let album = grouping.album_of(&song).cloned().expect("album");
    assert_eq!(grouping.albums().len(), 1);
    grouping.remove(&song, &album);
    assert!(grouping.albums().is_empty());
    assert!(grouping.album_of(&song).is_none());
}

#[test]
fn artists_are_split_from_one_tag_and_share_entities_across_songs() {
    let factory = TestFactory::new();
    let mut grouping = ArtistGrouping::new(factory.unknown_artist());
    let first = Arc::new(TestSong::music("/m/1.mp3", "One", "A, B", "Album"));
    let second = Arc::new(TestSong::music("/m/2.mp3", "Two", "B", "Album"));
    grouping.add_song(&first, &|artist| factory.create_artist(artist));
    grouping.add_song(&second, &|artist| factory.create_artist(artist));

    let first_artists = grouping.artists_of(&first).expect("artists");
    assert_eq!(first_artists.len(), 2);
    let b = first_artists
        .iter()
        .find(|artist| artist.name() == "B")
        .cloned()
        .expect("B");
    let second_artists = grouping.artists_of(&second).expect("artists");
    assert!(Arc::ptr_eq(&b, &second_artists[0]), "B is one entity");
    assert_eq!(grouping.artists().len(), 2);
    assert_eq!(b.related_song_count(), 2);
}

#[test]
fn a_song_without_an_artist_goes_to_the_unknown_artist() {
    let factory = TestFactory::new();
    let unknown = factory.unknown_artist();
    let mut grouping = ArtistGrouping::new(Arc::clone(&unknown));
    let song = Arc::new(TestSong::music("/m/x.mp3", "X", "", "Album"));
    grouping.add_song(&song, &|artist| factory.create_artist(artist));
    let artists = grouping.artists_of(&song).expect("artists");
    assert_eq!(artists.len(), 1);
    assert!(Arc::ptr_eq(&artists[0], &unknown));
    assert_eq!(grouping.artists()[0].0, "");
}

#[test]
fn parse_artists_returns_existing_entities_and_falls_back_to_unknown() {
    let factory = TestFactory::new();
    let mut grouping = ArtistGrouping::new(factory.unknown_artist());
    let song = Arc::new(TestSong::music("/m/1.mp3", "One", "A", "Album"));
    grouping.add_song(&song, &|artist| factory.create_artist(artist));

    let parsed = grouping.parse_artists("a");
    assert_eq!(parsed.len(), 1);
    assert_eq!(parsed[0].name(), "A");
    let missing = grouping.parse_artists("Nobody");
    assert_eq!(missing[0].name(), "");
    let blank = grouping.parse_artists("");
    assert_eq!(blank.len(), 1);
    assert_eq!(blank[0].name(), "");
}

#[test]
fn removing_a_songs_last_link_drops_the_artist() {
    let factory = TestFactory::new();
    let mut grouping = ArtistGrouping::new(factory.unknown_artist());
    let song = Arc::new(TestSong::music("/m/1.mp3", "One", "Solo", "Album"));
    grouping.add_song(&song, &|artist| factory.create_artist(artist));
    let artists = grouping.artists_of(&song).expect("artists").to_vec();
    grouping.remove(&song, &artists);
    assert!(grouping.artists().is_empty());
    assert!(
        grouping
            .artists_of(&song)
            .is_some_and(<[Arc<TestArtist>]>::is_empty)
    );
}

#[test]
fn the_display_artist_prefers_the_album_artist_then_the_first_artist_then_the_tag() {
    let factory = TestFactory::new();
    let mut grouping = ArtistGrouping::new(factory.unknown_artist());
    let song = Arc::new(TestSong::with_album_artist(
        "/m/1.mp3", "One", "Tagged", "Album", "",
    ));
    grouping.add_song(&song, &|artist| factory.create_artist(artist));
    song.set_artists(grouping.artists_of(&song).expect("artists").to_vec());

    assert_eq!(
        album_display_artist("Album Artist", Some(song.as_ref())),
        "Album Artist"
    );
    assert_eq!(album_display_artist("", Some(song.as_ref())), "Tagged");
    assert_eq!(album_display_artist::<TestSong>("", None), "");

    song.set_artists(Vec::new());
    assert_eq!(album_display_artist("", Some(song.as_ref())), "Tagged");
}

// -----------------------------------------------------------------------
// Genres
// -----------------------------------------------------------------------

#[test]
fn genres_are_split_deduplicated_case_insensitively_and_ordered() {
    let songs = vec![
        Arc::new(TestSong::music("/m/1.mp3", "One", "A", "Album").with_genre("Rock, Pop")),
        Arc::new(TestSong::music("/m/2.mp3", "Two", "A", "Album").with_genre("pop;Jazz")),
        Arc::new(TestSong::music("/m/3.mp3", "Three", "A", "Album").with_genre("")),
    ];
    assert_eq!(extract_genres(&songs), vec!["Jazz", "Pop", "Rock"]);
}

// -----------------------------------------------------------------------
// Snapshot assembly
// -----------------------------------------------------------------------

#[test]
fn a_snapshot_wires_songs_albums_artists_and_genres() {
    let service = LibraryService::new(TestFactory::new());
    let snapshot = music_snapshot(vec![
        song_record("/m/1.mp3", "One", "A, B", "Album"),
        song_record("/m/2.mp3", "Two", "A", "Album"),
        song_record("/m/3.mp3", "Three", "", ""),
    ]);
    let library = service.build_music(&snapshot).expect("snapshot");

    assert_eq!(library.songs().len(), 3);
    assert_eq!(library.albums().len(), 2, "one album plus the unknown album");
    assert_eq!(library.artists().len(), 3, "A, B and the unknown artist");
    assert!(Arc::ptr_eq(library.unknown_album(), library.unknown_album()));
    assert_eq!(
        library.songs()[2].album().map(|album| album.name().to_string()),
        Some(String::new())
    );
    assert_eq!(library.songs()[0].artists().len(), 2);
    assert!(library.find_song_by_location("/M/1.MP3").is_some());
}

#[test]
fn an_empty_scan_produces_an_empty_snapshot_with_the_placeholders() {
    let service = LibraryService::new(TestFactory::new());
    let library = service
        .build_music(&MusicScanSnapshot::default())
        .expect("snapshot");
    assert!(library.is_empty());
    assert!(library.albums().is_empty());
    assert!(library.artists().is_empty());
    assert!(library.genres().is_empty());
}

#[test]
fn cache_rows_come_from_the_built_entities() {
    let service = LibraryService::new(TestFactory::new());
    let mut record = song_record("/m/1.mp3", "One", "A", "Album");
    record.year = 1999;
    record.track_number = 3;
    record.bitrate = 320_000;
    let library = service
        .build_music(&music_snapshot(vec![record]))
        .expect("snapshot");
    let rows = service.music_cache_rows(&library);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].path, "/m/1.mp3");
    assert_eq!(rows[0].title, "One");
    assert_eq!(rows[0].album, "Album");
    assert_eq!(rows[0].year, 1999);
    assert_eq!(rows[0].track_number, 3);
    assert_eq!(rows[0].bitrate, 320_000);
}

#[test]
fn video_snapshots_keep_order_and_cache_rows_use_the_video_bitrate() {
    let service = LibraryService::new(TestFactory::new());
    let videos = vec![
        crate::library::LibraryVideoRecord {
            path: "/v/a.mp4".to_string(),
            title: "A".to_string(),
            width: 1920,
            height: 1080,
            bitrate: 4_000_000,
            ..crate::library::LibraryVideoRecord::default()
        },
        crate::library::LibraryVideoRecord {
            path: "/v/b.mkv".to_string(),
            title: "B".to_string(),
            ..crate::library::LibraryVideoRecord::default()
        },
    ];
    let snapshot = VideoScanSnapshot {
        videos,
        cache_dirty: true,
        ..VideoScanSnapshot::default()
    };
    let library = service.build_videos(&snapshot).expect("snapshot");
    assert_eq!(library.videos().len(), 2);
    assert_eq!(library.videos()[1].name(), "B");
    let rows = service.video_cache_rows(&library);
    assert_eq!(rows[0].video_bitrate, 4_000_000);
    assert_eq!(rows[0].width, 1920);
}

#[test]
fn a_song_entity_satisfies_the_located_and_named_traits_the_snapshot_and_search_need() {
    let song = TestSong::music("/m/1.mp3", "One", "A", "Album");
    let located: &dyn Located = &song;
    let named: &dyn Named = &song;
    assert_eq!(located.location(), "/m/1.mp3");
    assert_eq!(named.name(), "One");
    let handle = Arc::new(song);
    assert_eq!(song_identity(&handle), song_identity(&Arc::clone(&handle)));
}
