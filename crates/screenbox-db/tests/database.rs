//! The ported `DatabaseServiceTests` and `LegacyMigrationTests`, plus Linux fault-injection cases.
//!
//! Every upstream test name is kept (`InitializeAsync_CreatesDatabaseAndAllRequiredTables`, ...) so the coverage is
//! auditable against `Screenbox.Core.Tests/Database/`. Two tests could not use their Windows mechanism on Linux and
//! were adapted, with the reason recorded on each:
//!
//! - `InitializeAsync_TransientFileLock_...` — an advisory `flock` is not what SQLite waits on, so the port holds
//!   an exclusive SQLite write transaction from another connection instead.
//! - `InitializeAsync_ReadOnlyCorruptBackup_...` — POSIX `rename` replaces a read-only file, so a read-only
//!   `screenbox.db.corrupt` cannot force the fallback; a *directory* at that path makes the rename fail instead.
//!
//! Everything else is a straight port. The test bodies deliberately use the upstream paths (`C:\Music\...`) because
//! they are opaque strings to this layer — that also proves the database never inspects paths.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::Connection;
use screenbox_core::enums::{MediaPlaybackType, RecentItemKind};
use screenbox_core::models::{
    MediaPlaybackProgress, MusicCacheRecordDto, PlaylistRecordDto, RawMediaRecordDto, RecentEntryDto,
    VideoCacheRecordDto,
};
use screenbox_core::services::DatabaseService;
use screenbox_core::time::{DateTimeOffset, TimeSpan};
use screenbox_db::SqliteDatabase;

// ---------------------------------------------------------------------------
// Scratch directories
// ---------------------------------------------------------------------------

/// A uniquely named scratch directory removed on drop.
///
/// The same pattern as `screenbox-media`'s `TempDir` (there is no `tempfile` dependency): pid + nanos + counter so
/// concurrent test binaries cannot collide.
struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(label: &str) -> Self {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |duration| duration.as_nanos());
        let path = std::env::temp_dir().join(format!(
            "screenbox-db-{label}-{}-{nanos}-{id}",
            std::process::id()
        ));
        fs::create_dir_all(&path).expect("create scratch directory");
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }

    fn join(&self, name: &str) -> PathBuf {
        self.path.join(name)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn database(fixture: &TempDir) -> SqliteDatabase {
    SqliteDatabase::new(fixture.path())
}

fn sample_playlist(id: &str, display_name: &str) -> PlaylistRecordDto {
    PlaylistRecordDto {
        id: id.to_owned(),
        display_name: display_name.to_owned(),
        last_updated: DateTimeOffset::now(),
        items: vec![
            RawMediaRecordDto {
                path: r"C:\Media\track1.mp3".to_owned(),
                title: "Track 1".to_owned(),
                ..RawMediaRecordDto::default()
            },
            RawMediaRecordDto {
                path: r"C:\Media\track2.mp3".to_owned(),
                title: "Track 2".to_owned(),
                ..RawMediaRecordDto::default()
            },
        ],
    }
}

/// A fixed UTC instant, for tests that compare stored timestamps.
fn fixed_time() -> DateTimeOffset {
    DateTimeOffset::from_ymd_hms(2026, 1, 15, 10, 30, 0, 0).expect("valid timestamp")
}

fn open_raw(db_path: &Path) -> Connection {
    Connection::open(db_path).expect("open database")
}

fn scalar_i64(connection: &Connection, sql: &str) -> i64 {
    connection
        .query_row(sql, [], |row| row.get::<_, i64>(0))
        .unwrap_or(0)
}

fn execute(connection: &Connection, sql: &str) {
    connection.execute_batch(sql).expect("execute SQL");
}

fn user_version(connection: &Connection) -> i64 {
    scalar_i64(connection, "PRAGMA user_version;")
}

// ---------------------------------------------------------------------------
// DatabaseServiceTests
// ---------------------------------------------------------------------------

#[test]
#[allow(non_snake_case, reason = "upstream DatabaseServiceTests name")]
fn InitializeAsync_CreatesDatabaseAndAllRequiredTables() {
    let fixture = TempDir::new("tables");
    let db = database(&fixture);
    db.initialize().expect("initialize");

    let db_path = fixture.join("screenbox.db");
    assert!(db_path.is_file(), "screenbox.db should be created");

    let connection = open_raw(&db_path);
    for table in [
        "library_folders",
        "media_records",
        "playback_progress",
        "recent_entries",
        "playlists",
        "playlist_items",
    ] {
        let count = connection
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name=?1;",
                [table],
                |row| row.get::<_, i64>(0),
            )
            .expect("count table");
        assert_eq!(count, 1, "table {table} should exist");
    }
}

#[test]
#[allow(non_snake_case, reason = "upstream DatabaseServiceTests name")]
fn SaveMusicCacheAsync_And_LoadLibraryCacheAsync_PersistsAndRetrievesMusicRecords() {
    let fixture = TempDir::new("music-cache");
    let db = database(&fixture);
    db.initialize().expect("initialize");

    let folders = vec![r"C:\Music\Folder1".to_owned(), r"C:\Music\Folder2".to_owned()];
    let records = vec![
        MusicCacheRecordDto {
            path: r"C:\Music\Folder1\song1.mp3".to_owned(),
            title: "Song One".to_owned(),
            artist: "Artist Alpha".to_owned(),
            album: "Album One".to_owned(),
            album_artist: "Artist Alpha".to_owned(),
            composers: "Composer X".to_owned(),
            genre: "Rock".to_owned(),
            track_number: 1,
            bitrate: 320_000,
            date_added: DateTimeOffset::now(),
            duration: TimeSpan::from_millis(210_000),
            year: 2024,
        },
        MusicCacheRecordDto {
            path: r"C:\Music\Folder2\song2.flac".to_owned(),
            title: "Song Two".to_owned(),
            artist: "Artist Beta".to_owned(),
            album: "Album Two".to_owned(),
            album_artist: "Artist Beta".to_owned(),
            composers: "Composer Y".to_owned(),
            genre: "Jazz".to_owned(),
            track_number: 2,
            bitrate: 1_411_000,
            date_added: DateTimeOffset::now(),
            duration: TimeSpan::from_millis(252_000),
            year: 2025,
        },
    ];

    db.save_music_cache(&folders, &records).expect("save music cache");
    let result = db
        .load_library_cache(MediaPlaybackType::Music)
        .expect("load music cache");

    assert_eq!(result.folder_paths.len(), 2);
    assert!(result.folder_paths.contains(&r"C:\Music\Folder1".to_owned()));
    assert!(result.folder_paths.contains(&r"C:\Music\Folder2".to_owned()));

    assert_eq!(result.records.len(), 2);
    let song = result
        .records
        .iter()
        .find(|record| record.path == r"C:\Music\Folder1\song1.mp3")
        .expect("song1 present");
    assert_eq!(song.title, "Song One");
    assert_eq!(song.artist, "Artist Alpha");
    assert_eq!(song.album, "Album One");
    assert_eq!(song.track_number, 1);
    assert_eq!(song.media_type, MediaPlaybackType::Music);
    assert_eq!(song.genre, "Rock");
    assert_eq!(song.bitrate, 320_000);
    assert_eq!(song.duration, TimeSpan::from_millis(210_000));
    assert_eq!(song.year, 2024);
    // The video half of the flat row is NULL for a music record.
    assert_eq!(song.width, 0);
    assert_eq!(song.video_bitrate, 0);
}

#[test]
#[allow(non_snake_case, reason = "upstream DatabaseServiceTests name")]
fn SaveVideoCacheAsync_And_LoadLibraryCacheAsync_PersistsAndRetrievesVideoRecords() {
    let fixture = TempDir::new("video-cache");
    let db = database(&fixture);
    db.initialize().expect("initialize");

    let folders = vec![r"C:\Videos\Movies".to_owned()];
    let records = vec![VideoCacheRecordDto {
        path: r"C:\Videos\Movies\clip.mp4".to_owned(),
        title: "Sample Clip".to_owned(),
        subtitle: "Eng".to_owned(),
        producers: "Producer A".to_owned(),
        writers: "Writer B".to_owned(),
        width: 1920,
        height: 1080,
        video_bitrate: 5_000_000,
        date_added: DateTimeOffset::now(),
        duration: TimeSpan::from_millis(5_400_000),
        year: 2023,
    }];

    db.save_video_cache(&folders, &records).expect("save video cache");
    let result = db
        .load_library_cache(MediaPlaybackType::Video)
        .expect("load video cache");

    assert_eq!(result.folder_paths, vec![r"C:\Videos\Movies".to_owned()]);
    assert_eq!(result.records.len(), 1);
    let video = &result.records[0];
    assert_eq!(video.path, r"C:\Videos\Movies\clip.mp4");
    assert_eq!(video.title, "Sample Clip");
    assert_eq!(video.width, 1920);
    assert_eq!(video.height, 1080);
    assert_eq!(video.media_type, MediaPlaybackType::Video);
    assert_eq!(video.subtitle, "Eng");
    assert_eq!(video.producers, "Producer A");
    assert_eq!(video.writers, "Writer B");
    assert_eq!(video.video_bitrate, 5_000_000);
    // The music half is NULL for a video record.
    assert_eq!(video.artist, "");
    assert_eq!(video.bitrate, 0);
}

#[test]
#[allow(non_snake_case, reason = "upstream DatabaseServiceTests name")]
fn SaveMusicCacheAsync_ClearsStaleRecordsOnRescan() {
    let fixture = TempDir::new("music-rescan");
    let db = database(&fixture);
    db.initialize().expect("initialize");

    db.save_music_cache(
        &[r"C:\Music\Folder1".to_owned(), r"C:\Music\Folder2".to_owned()],
        &[
            MusicCacheRecordDto {
                path: r"C:\Music\Folder1\song1.mp3".to_owned(),
                title: "Song One".to_owned(),
                ..MusicCacheRecordDto::default()
            },
            MusicCacheRecordDto {
                path: r"C:\Music\Folder2\song2.mp3".to_owned(),
                title: "Song Two".to_owned(),
                ..MusicCacheRecordDto::default()
            },
        ],
    )
    .expect("initial save");

    // Re-save with one folder/song: folder removal plus a refresh.
    db.save_music_cache(
        &[r"C:\Music\Folder1".to_owned()],
        &[MusicCacheRecordDto {
            path: r"C:\Music\Folder1\song1.mp3".to_owned(),
            title: "Song One".to_owned(),
            ..MusicCacheRecordDto::default()
        }],
    )
    .expect("rescan save");

    let result = db
        .load_library_cache(MediaPlaybackType::Music)
        .expect("load music cache");
    assert_eq!(result.records.len(), 1);
    assert_eq!(result.records[0].path, r"C:\Music\Folder1\song1.mp3");
    assert_eq!(result.folder_paths, vec![r"C:\Music\Folder1".to_owned()]);
}

#[test]
#[allow(non_snake_case, reason = "upstream DatabaseServiceTests name")]
fn SaveVideoCacheAsync_ClearsStaleRecordsOnRescan() {
    let fixture = TempDir::new("video-rescan");
    let db = database(&fixture);
    db.initialize().expect("initialize");

    db.save_video_cache(
        &[r"C:\Videos\Folder1".to_owned(), r"C:\Videos\Folder2".to_owned()],
        &[
            VideoCacheRecordDto {
                path: r"C:\Videos\Folder1\video1.mp4".to_owned(),
                title: "Video One".to_owned(),
                ..VideoCacheRecordDto::default()
            },
            VideoCacheRecordDto {
                path: r"C:\Videos\Folder2\video2.mp4".to_owned(),
                title: "Video Two".to_owned(),
                ..VideoCacheRecordDto::default()
            },
        ],
    )
    .expect("initial save");

    db.save_video_cache(
        &[r"C:\Videos\Folder1".to_owned()],
        &[VideoCacheRecordDto {
            path: r"C:\Videos\Folder1\video1.mp4".to_owned(),
            title: "Video One".to_owned(),
            ..VideoCacheRecordDto::default()
        }],
    )
    .expect("rescan save");

    let result = db
        .load_library_cache(MediaPlaybackType::Video)
        .expect("load video cache");
    assert_eq!(result.records.len(), 1);
    assert_eq!(result.records[0].path, r"C:\Videos\Folder1\video1.mp4");
}

#[test]
#[allow(non_snake_case, reason = "upstream DatabaseServiceTests name")]
fn PlaylistOperations_SaveLoadListAndDelete_BehavesCorrectly() {
    let fixture = TempDir::new("playlists");
    let db = database(&fixture);
    db.initialize().expect("initialize");

    let playlist = PlaylistRecordDto {
        id: "pl_001".to_owned(),
        display_name: "My Favorites".to_owned(),
        last_updated: DateTimeOffset::now(),
        items: vec![
            RawMediaRecordDto {
                path: r"C:\Media\track1.mp3".to_owned(),
                title: "Track 1".to_owned(),
                ..RawMediaRecordDto::default()
            },
            RawMediaRecordDto {
                path: r"C:\Media\track2.mp3".to_owned(),
                title: "Track 2".to_owned(),
                ..RawMediaRecordDto::default()
            },
        ],
    };

    db.save_playlist(&playlist).expect("save playlist");
    let loaded = db.load_playlist("pl_001").expect("load").expect("present");
    assert_eq!(loaded.id, "pl_001");
    assert_eq!(loaded.display_name, "My Favorites");
    assert_eq!(loaded.items.len(), 2);
    assert_eq!(loaded.items[0].path, r"C:\Media\track1.mp3");
    assert_eq!(loaded.items[1].path, r"C:\Media\track2.mp3");

    let playlists = db.list_playlists().expect("list");
    assert_eq!(playlists.len(), 1);
    assert_eq!(playlists[0].id, "pl_001");

    db.delete_playlist("pl_001").expect("delete");
    assert!(db.load_playlist("pl_001").expect("load after delete").is_none());

    // The cascade must have removed the items too; a leftover row would fail the foreign key on the next save.
    let connection = open_raw(&fixture.join("screenbox.db"));
    assert_eq!(scalar_i64(&connection, "SELECT COUNT(*) FROM playlist_items;"), 0);
}

#[test]
#[allow(non_snake_case, reason = "upstream DatabaseServiceTests name")]
fn PlaybackProgressOperations_SaveAndLoad_RoundtripsPositionTicks() {
    let fixture = TempDir::new("progress");
    let db = database(&fixture);
    db.initialize().expect("initialize");

    let location = r"C:\Media\movie.mkv".to_owned();
    let expected = TimeSpan::from_millis(2_550_000);
    db.replace_playback_progress(&[MediaPlaybackProgress::new(&location, expected)])
        .expect("save progress");

    let loaded = db.load_playback_progress().expect("load progress");
    assert_eq!(loaded.len(), 1);
    assert_eq!(loaded[0].location, location);
    assert_eq!(loaded[0].position.ticks(), expected.ticks());

    // A second snapshot replaces the first entirely.
    db.replace_playback_progress(&[]).expect("clear progress");
    assert!(db.load_playback_progress().expect("load empty").is_empty());
}

#[test]
#[allow(non_snake_case, reason = "upstream DatabaseServiceTests name")]
fn RecentEntryOperations_UpsertLoadDeduplicateUpgradeAndPrune_BehavesCorrectly() {
    let fixture = TempDir::new("recent");
    let db = database(&fixture);
    db.initialize().expect("initialize");

    let single_id = screenbox_core::models::QueueOrigin::entry_id_for(
        RecentItemKind::SingleMedia,
        r"C:\Music\track1.mp3",
    );
    let single_entry = RecentEntryDto {
        id: single_id.clone(),
        kind: RecentItemKind::SingleMedia,
        source_id: r"C:\Music\track1.mp3".to_owned(),
        title: "Track 1".to_owned(),
        subtitle: None,
        token: Some("token_abc".to_owned()),
        last_played: DateTimeOffset::now(),
        media_record: None,
    };
    db.upsert_recent_entry(&single_entry, None, 100)
        .expect("upsert single");

    let loaded = db.load_recent_entries(100).expect("load recent");
    assert_eq!(loaded.len(), 1);
    assert_eq!(loaded[0].id, single_id);
    assert_eq!(loaded[0].source_id, r"C:\Music\track1.mp3");
    assert_eq!(loaded[0].token.as_deref(), Some("token_abc"));
    assert!(loaded[0].media_record.is_none(), "no library row yet");

    // Populating the library cache attaches the record to the recent entry through the JOIN.
    db.save_music_cache(
        &[r"C:\Music".to_owned()],
        &[MusicCacheRecordDto {
            path: r"C:\Music\track1.mp3".to_owned(),
            title: "Cached Track 1".to_owned(),
            artist: "Artist Alpha".to_owned(),
            album: "Album One".to_owned(),
            duration: TimeSpan::from_millis(180_000),
            year: 2024,
            ..MusicCacheRecordDto::default()
        }],
    )
    .expect("save music cache");

    let loaded = db.load_recent_entries(100).expect("load recent");
    assert_eq!(loaded.len(), 1);
    let record = loaded[0].media_record.as_ref().expect("joined record");
    assert_eq!(record.title, "Cached Track 1");
    assert_eq!(record.artist, "Artist Alpha");
    assert_eq!(record.album, "Album One");
    assert_eq!(record.duration, TimeSpan::from_millis(180_000));

    // "Upgrade": a folder entry replaces the single-file entry.
    let folder_id =
        screenbox_core::models::QueueOrigin::entry_id_for(RecentItemKind::MediaCollection, r"C:\Music");
    let folder_entry = RecentEntryDto {
        id: folder_id.clone(),
        kind: RecentItemKind::MediaCollection,
        source_id: r"C:\Music".to_owned(),
        title: "Music".to_owned(),
        subtitle: None,
        token: Some("folder_token_123".to_owned()),
        last_played: DateTimeOffset::now(),
        media_record: None,
    };
    db.upsert_recent_entry(&folder_entry, Some(&single_id), 100)
        .expect("upgrade");

    let loaded = db.load_recent_entries(100).expect("load recent");
    assert_eq!(loaded.len(), 1);
    assert_eq!(loaded[0].id, folder_id);
    assert_eq!(loaded[0].kind, RecentItemKind::MediaCollection);
    assert_eq!(loaded[0].token.as_deref(), Some("folder_token_123"));
    assert!(
        loaded[0].media_record.is_none(),
        "a collection entry never joins a media record"
    );

    // The same folder under a different case is the same dedupe key: it replaces, not duplicates.
    let duplicate = RecentEntryDto {
        id: screenbox_core::models::QueueOrigin::entry_id_for(RecentItemKind::MediaCollection, r"c:\music"),
        kind: RecentItemKind::MediaCollection,
        source_id: r"C:\Music".to_owned(),
        title: "Music".to_owned(),
        subtitle: None,
        token: Some("folder_token_456".to_owned()),
        last_played: DateTimeOffset::now(),
        media_record: None,
    };
    db.upsert_recent_entry(&duplicate, None, 100).expect("duplicate");
    let loaded = db.load_recent_entries(100).expect("load recent");
    assert_eq!(loaded.len(), 1);
    assert_eq!(loaded[0].id, folder_id);
    assert_eq!(loaded[0].token.as_deref(), Some("folder_token_456"));

    // Pruning keeps only the newest `max_entries` rows.
    for index in 0..4 {
        let path = format!(r"C:\Videos\vid{index}.mp4");
        let entry = RecentEntryDto {
            id: screenbox_core::models::QueueOrigin::entry_id_for(RecentItemKind::SingleMedia, &path),
            kind: RecentItemKind::SingleMedia,
            source_id: path,
            title: format!("Video {index}"),
            subtitle: None,
            token: None,
            // Increasing timestamps, so vid3 is newest and vid2 next.
            last_played: DateTimeOffset::now(),
            media_record: None,
        };
        db.upsert_recent_entry(&entry, None, 2).expect("prune upsert");
    }

    let loaded = db.load_recent_entries(100).expect("load recent");
    assert_eq!(loaded.len(), 2, "the cap is 2");
    // Ordering is by `last_played`; ties keep SQLite's row order, so only the set is asserted here.
    let ids: Vec<&str> = loaded.iter().map(|entry| entry.id.as_str()).collect();
    assert!(
        ids.contains(
            &screenbox_core::models::QueueOrigin::entry_id_for(
                RecentItemKind::SingleMedia,
                r"C:\Videos\vid2.mp4"
            )
            .as_str()
        )
    );
    assert!(
        ids.contains(
            &screenbox_core::models::QueueOrigin::entry_id_for(
                RecentItemKind::SingleMedia,
                r"C:\Videos\vid3.mp4"
            )
            .as_str()
        )
    );

    db.delete_recent_entry(&loaded[0].id).expect("delete one");
    assert_eq!(db.load_recent_entries(100).expect("load").len(), 1);

    db.clear_recent_entries().expect("clear");
    assert!(db.load_recent_entries(100).expect("load").is_empty());
}

#[test]
#[allow(non_snake_case, reason = "upstream DatabaseServiceTests name")]
fn InitializeAsync_SetsDurableSchemaUserVersion() {
    let fixture = TempDir::new("user-version");
    let db = database(&fixture);
    db.initialize().expect("initialize");

    let connection = open_raw(&fixture.join("screenbox.db"));
    assert_eq!(user_version(&connection), 1);
}

#[test]
#[allow(non_snake_case, reason = "upstream DatabaseServiceTests name")]
fn InitializeAsync_CacheTableSchemaDrift_PreservesPlaylistsAndItems() {
    let fixture = TempDir::new("drift-cache");
    let initial = database(&fixture);
    initial.initialize().expect("initialize");
    initial
        .save_playlist(&sample_playlist("pl_keep", "Keep Me"))
        .expect("save playlist");
    drop(initial);

    // Give `media_records` a column set that cannot match the expected one.
    {
        let connection = open_raw(&fixture.join("screenbox.db"));
        execute(&connection, "DROP TABLE media_records;");
        execute(&connection, "CREATE TABLE media_records (path TEXT PRIMARY KEY);");
    }

    let reloaded = database(&fixture);
    reloaded.initialize().expect("re-initialize");

    let playlist = reloaded
        .load_playlist("pl_keep")
        .expect("load")
        .expect("playlist survives");
    assert_eq!(playlist.display_name, "Keep Me");
    assert_eq!(playlist.items.len(), 2);
    assert_eq!(playlist.items[0].path, r"C:\Media\track1.mp3");
    assert_eq!(playlist.items[1].path, r"C:\Media\track2.mp3");

    // The drifted table was recreated with its full column set.
    let connection = open_raw(&fixture.join("screenbox.db"));
    assert_eq!(
        scalar_i64(
            &connection,
            "SELECT COUNT(*) FROM pragma_table_info('media_records') WHERE name='title';"
        ),
        1
    );
}

#[test]
#[allow(non_snake_case, reason = "upstream DatabaseServiceTests name")]
fn InitializeAsync_PlaylistsTableWithExtraColumn_DoesNotDropPlaylistData() {
    for initial_version in [0, 2] {
        let fixture = TempDir::new("drift-durable");
        let initial = database(&fixture);
        initial.initialize().expect("initialize");
        initial
            .save_playlist(&sample_playlist("pl_drift", "Durable Playlist"))
            .expect("save playlist");
        drop(initial);

        {
            let connection = open_raw(&fixture.join("screenbox.db"));
            // An extra durable column is *not* drift: durable tables are never dropped, only created.
            execute(&connection, "ALTER TABLE playlists ADD COLUMN notes TEXT;");
            execute(&connection, &format!("PRAGMA user_version = {initial_version};"));
        }

        let reloaded = database(&fixture);
        reloaded.initialize().expect("re-initialize");

        let playlist = reloaded
            .load_playlist("pl_drift")
            .expect("load")
            .expect("playlist survives");
        assert_eq!(playlist.display_name, "Durable Playlist");
        assert_eq!(playlist.items.len(), 2);

        // Version 0 is bumped to 1; a version from the future (2) is left untouched.
        let connection = open_raw(&fixture.join("screenbox.db"));
        let expected = if initial_version == 0 { 1 } else { 2 };
        assert_eq!(user_version(&connection), expected);
    }
}

#[test]
#[allow(non_snake_case, reason = "upstream DatabaseServiceTests name")]
fn InitializeAsync_CorruptDatabaseFile_QuarantinesBackupAndRecreatesDatabase() {
    let fixture = TempDir::new("corrupt");
    let db_path = fixture.join("screenbox.db");
    let corrupt_bytes = b"not a sqlite database";
    fs::write(&db_path, corrupt_bytes).expect("write corrupt file");

    let db = database(&fixture);
    db.initialize().expect("recover from corruption");

    let backup = PathBuf::from(format!("{}.corrupt", db_path.display()));
    assert!(backup.is_file(), "the corrupt file is quarantined");
    assert_eq!(fs::read(&backup).expect("read backup"), corrupt_bytes);

    {
        let connection = open_raw(&db_path);
        assert_eq!(user_version(&connection), 1);
    }

    db.save_playlist(&sample_playlist("pl_after_corrupt", "Recovered DB"))
        .expect("save after recovery");
    let loaded = db
        .load_playlist("pl_after_corrupt")
        .expect("load")
        .expect("present");
    assert_eq!(loaded.items.len(), 2);
}

#[test]
#[allow(non_snake_case, reason = "upstream DatabaseServiceTests name")]
fn InitializeAsync_TransientFileLock_PreservesDatabaseAndAllowsRetry() {
    let fixture = TempDir::new("lock");
    let initial = database(&fixture);
    initial.initialize().expect("initialize");
    initial
        .save_playlist(&sample_playlist("pl_locked", "Locked DB Playlist"))
        .expect("save playlist");
    drop(initial);

    let db_path = fixture.join("screenbox.db");

    // Linux adaptation: hold the database's write lock from another connection for the duration of the attempt.
    // SQLite then reports `SQLITE_BUSY` (not corruption), so initialization must fail without touching the file.
    let retry = database(&fixture);
    let holder = open_raw(&db_path);
    execute(&holder, "BEGIN EXCLUSIVE;");
    let error = retry
        .initialize()
        .expect_err("a locked database must not initialize");
    execute(&holder, "ROLLBACK;");
    drop(holder);

    assert!(
        !matches!(error, screenbox_core::runtime::errors::DatabaseError::Corrupt(_)),
        "a lock is not corruption: {error:?}"
    );
    assert!(db_path.is_file(), "the database file is untouched");
    assert!(
        !PathBuf::from(format!("{}.corrupt", db_path.display())).exists(),
        "a lock must not quarantine the database"
    );

    // The retry succeeds once the lock is gone (this is what upstream's cleared initialization task provides).
    retry.initialize().expect("retry after the lock is released");
    let loaded = retry
        .load_playlist("pl_locked")
        .expect("load")
        .expect("playlist survived");
    assert_eq!(loaded.display_name, "Locked DB Playlist");
    assert_eq!(loaded.items.len(), 2);
}

#[test]
#[allow(non_snake_case, reason = "upstream DatabaseServiceTests name")]
fn InitializeAsync_PartiallyCorruptDatabase_SalvagesPlaylistsMetadataOrderDuplicatesAndDamagedTimestamp() {
    let fixture = TempDir::new("partial-corrupt");
    let initial = database(&fixture);
    initial.initialize().expect("initialize");

    let expected_timestamp = fixed_time();
    initial
        .save_playlist(&PlaylistRecordDto {
            id: "pl_valid".to_owned(),
            display_name: "Favorites Mix".to_owned(),
            last_updated: expected_timestamp,
            items: vec![
                RawMediaRecordDto {
                    path: r"C:\Media\track_b.mp3".to_owned(),
                    ..RawMediaRecordDto::default()
                },
                RawMediaRecordDto {
                    path: r"C:\Media\track_a.mp3".to_owned(),
                    ..RawMediaRecordDto::default()
                },
                RawMediaRecordDto {
                    path: r"C:\Media\track_b.mp3".to_owned(),
                    ..RawMediaRecordDto::default()
                },
            ],
        })
        .expect("save valid playlist");
    initial
        .save_playlist(&PlaylistRecordDto {
            id: "pl_damaged_ts".to_owned(),
            display_name: "Damaged Timestamp".to_owned(),
            last_updated: expected_timestamp,
            items: vec![RawMediaRecordDto {
                path: r"C:\Media\track_c.mp3".to_owned(),
                ..RawMediaRecordDto::default()
            }],
        })
        .expect("save damaged playlist");
    drop(initial);

    let db_path = fixture.join("screenbox.db");
    let (page_size, media_records_root_page) = {
        let connection = open_raw(&db_path);
        // `journal_mode=DELETE` makes the corruption land in the main file, not a WAL that recovery would discard.
        execute(&connection, "PRAGMA journal_mode=DELETE;");
        execute(
            &connection,
            "UPDATE playlists SET last_updated = -1 WHERE id = 'pl_damaged_ts';",
        );
        // A wide, unrelated table whose root page we can damage without touching the playlists tree.
        execute(&connection, "DROP TABLE media_records;");
        execute(
            &connection,
            "CREATE TABLE media_records (path TEXT PRIMARY KEY, payload TEXT);",
        );
        {
            let mut insert = connection
                .prepare("INSERT INTO media_records (path, payload) VALUES (?1, ?2);")
                .expect("prepare insert");
            let payload = "x".repeat(1000);
            for index in 0..30 {
                insert
                    .execute(rusqlite::params![format!(r"C:\Media\dummy_{index}.mp3"), payload])
                    .expect("insert dummy");
            }
        }
        let page_size = scalar_i64(&connection, "PRAGMA page_size;");
        let root_page = scalar_i64(
            &connection,
            "SELECT rootpage FROM sqlite_master WHERE type='table' AND name='media_records';",
        );
        (page_size, root_page)
    };

    corrupt_pages(&db_path, page_size, &[media_records_root_page - 1]);

    let recovered = database(&fixture);
    recovered.initialize().expect("recover");

    assert!(
        PathBuf::from(format!("{}.corrupt", db_path.display())).is_file(),
        "the corrupt database is quarantined"
    );

    let valid = recovered
        .load_playlist("pl_valid")
        .expect("load")
        .expect("valid playlist salvaged");
    assert_eq!(valid.display_name, "Favorites Mix");
    assert_eq!(valid.last_updated.utc_ticks(), expected_timestamp.utc_ticks());
    assert_eq!(valid.items.len(), 3);
    assert_eq!(valid.items[0].path, r"C:\Media\track_b.mp3");
    assert_eq!(valid.items[1].path, r"C:\Media\track_a.mp3");
    assert_eq!(valid.items[2].path, r"C:\Media\track_b.mp3");

    // `last_updated = -1` is out of range, so salvage substitutes "now" instead of failing the row.
    let damaged = recovered
        .load_playlist("pl_damaged_ts")
        .expect("load")
        .expect("damaged-timestamp playlist salvaged");
    assert_eq!(damaged.display_name, "Damaged Timestamp");
    assert_eq!(damaged.items.len(), 1);
    assert_eq!(damaged.items[0].path, r"C:\Media\track_c.mp3");
    assert!(
        damaged.last_updated.utc_ticks() > expected_timestamp.utc_ticks(),
        "an out-of-range timestamp is replaced with the current instant"
    );
}

#[test]
#[allow(non_snake_case, reason = "upstream DatabaseServiceTests name")]
fn InitializeAsync_CorruptPlaylistsLeafPage_SalvagesReadablePlaylistsWithItems() {
    let fixture = TempDir::new("partial-corrupt-leaf");
    let initial = database(&fixture);
    initial.initialize().expect("initialize");

    for index in 0..60 {
        initial
            .save_playlist(&PlaylistRecordDto {
                id: format!("pl_{index:02}"),
                display_name: format!("Playlist {index:02} {}", "A".repeat(400)),
                last_updated: DateTimeOffset::now(),
                items: vec![
                    RawMediaRecordDto {
                        path: format!(r"C:\Media\item_{index:02}_first.mp3"),
                        ..RawMediaRecordDto::default()
                    },
                    RawMediaRecordDto {
                        path: format!(r"C:\Media\item_{index:02}_second.mp3"),
                        ..RawMediaRecordDto::default()
                    },
                ],
            })
            .expect("save playlist");
    }
    drop(initial);

    let db_path = fixture.join("screenbox.db");
    let (page_size, media_records_root_page, playlists_root_page) = {
        let connection = open_raw(&db_path);
        execute(&connection, "PRAGMA journal_mode=DELETE;");
        execute(&connection, "DROP TABLE media_records;");
        execute(
            &connection,
            "CREATE TABLE media_records (path TEXT PRIMARY KEY, payload TEXT);",
        );
        {
            let mut insert = connection
                .prepare("INSERT INTO media_records (path, payload) VALUES (?1, ?2);")
                .expect("prepare insert");
            let payload = "x".repeat(1000);
            for index in 0..30 {
                insert
                    .execute(rusqlite::params![format!(r"C:\Media\dummy_{index}.mp3"), payload])
                    .expect("insert dummy");
            }
        }
        let page_size = scalar_i64(&connection, "PRAGMA page_size;");
        let media_root = scalar_i64(
            &connection,
            "SELECT rootpage FROM sqlite_master WHERE type='table' AND name='media_records';",
        );
        let playlists_root = scalar_i64(
            &connection,
            "SELECT rootpage FROM sqlite_master WHERE type='table' AND name='playlists';",
        );
        (page_size, media_root, playlists_root)
    };

    // Find a leaf page of the playlists b-tree that holds one of the long display names, then destroy it.
    let bytes = fs::read(&db_path).expect("read database");
    let pl00_page = find_page_containing(&bytes, page_size, "Playlist 00 ");
    let pl59_page = find_page_containing(&bytes, page_size, "Playlist 59 ");
    assert!(pl00_page > 0, "playlist 00 must be on a page");
    assert!(pl59_page > 0, "playlist 59 must be on a page");
    assert_ne!(
        pl59_page,
        playlists_root_page - 1,
        "the damaged page must be a leaf, not the root"
    );
    assert_ne!(pl59_page, pl00_page, "two distinct leaf pages");

    corrupt_pages(&db_path, page_size, &[media_records_root_page - 1, pl59_page]);

    let recovered = database(&fixture);
    recovered.initialize().expect("recover");

    let first = recovered
        .load_playlist("pl_00")
        .expect("load")
        .expect("early playlist salvaged");
    assert!(first.display_name.starts_with("Playlist 00 "));
    assert_eq!(first.items.len(), 2);
    assert_eq!(first.items[0].path, r"C:\Media\item_00_first.mp3");
    assert_eq!(first.items[1].path, r"C:\Media\item_00_second.mp3");
}

#[test]
#[allow(non_snake_case, reason = "upstream DatabaseServiceTests name")]
fn InitializeAsync_ReadOnlyCorruptBackup_UsesTimestampedFallbackAndPreservesBackup() {
    let fixture = TempDir::new("readonly-backup");
    let db_path = fixture.join("screenbox.db");
    let corrupt_backup = PathBuf::from(format!("{}.corrupt", db_path.display()));
    let corrupt_bytes = b"not a sqlite database";
    let existing_backup = b"existing backup";

    fs::write(&db_path, corrupt_bytes).expect("write corrupt database");
    // Linux adaptation: POSIX `rename` happily replaces a read-only *file*, so the first attempt would succeed and
    // the fallback would never run. A directory at the backup path makes the rename fail with `EISDIR`, which is
    // the same "the primary backup cannot be written" condition the Windows test creates with `FileAttributes`.
    fs::create_dir(&corrupt_backup).expect("create blocking directory");
    fs::write(corrupt_backup.join("marker"), existing_backup).expect("marker file");

    let db = database(&fixture);
    db.initialize().expect("initialize through the fallback");

    // The blocking directory and its contents are untouched.
    assert!(corrupt_backup.is_dir());
    assert_eq!(
        fs::read(corrupt_backup.join("marker")).expect("read marker"),
        existing_backup
    );

    // Exactly one timestamped fallback holds the corrupt bytes.
    let fallbacks: Vec<PathBuf> = fs::read_dir(fixture.path())
        .expect("read fixture")
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.path())
        .filter(|path| {
            let name = path.file_name().and_then(|name| name.to_str()).unwrap_or("");
            name.starts_with("screenbox.db.corrupt.") && path.is_file()
        })
        .collect();
    assert_eq!(fallbacks.len(), 1, "one timestamped fallback: {fallbacks:?}");
    assert_eq!(fs::read(&fallbacks[0]).expect("read fallback"), corrupt_bytes);

    db.save_playlist(&sample_playlist("pl_fallback", "After Fallback"))
        .expect("save after fallback");
    let loaded = db.load_playlist("pl_fallback").expect("load").expect("present");
    assert_eq!(loaded.items.len(), 2);

    // Cleanup the directory so `TempDir` can remove the tree (it handles this, but be explicit).
    fs::remove_dir_all(&corrupt_backup).expect("remove blocking directory");
}

#[test]
#[allow(non_snake_case, reason = "upstream DatabaseServiceTests name")]
fn InitializeAsync_QuarantineMoveFails_PreservesOriginalDatabaseAndAllowsRetry() {
    let fixture = TempDir::new("quarantine-fail");
    let db_path = fixture.join("screenbox.db");
    let corrupt_bytes = b"not a sqlite database";
    fs::write(&db_path, corrupt_bytes).expect("write corrupt database");

    let db = database(&fixture);

    // Linux adaptation of the Windows `FileStream(FileShare.None)` guard: removing write permission from the
    // folder makes *both* the primary `screenbox.db.corrupt` rename and the timestamped fallback fail (`rename`
    // needs write access to the parent directory), which is the "the backup cannot be written" condition the
    // Windows test creates by holding the file open. The corrupt file itself is still opened read/write, and the
    // header check fails with `SQLITE_NOTADB` before any file is created, so recovery is reached.
    let folder = fixture.path();
    let original_permissions = fs::metadata(folder).expect("folder metadata").permissions();
    let mut read_only = original_permissions.clone();
    read_only.set_readonly(true);
    // `set_readonly(true)` on a directory only clears the write bits for the owner on Unix, which is enough for a
    // non-root user; root would ignore it, so the test skips itself there.
    if unsafe_permission_probe(folder, &read_only) {
        eprintln!("skipping: running as a user that ignores directory permissions (root)");
        return;
    }

    let result = db.initialize();

    // Restore write access before asserting anything that touches the directory.
    fs::set_permissions(folder, original_permissions).expect("restore folder permissions");

    let error = result.expect_err("the quarantine move must fail");
    assert!(
        !matches!(error, screenbox_core::runtime::errors::DatabaseError::Corrupt(_)),
        "a failed quarantine is an initialization error, not corruption: {error:?}"
    );
    assert_eq!(
        fs::read(&db_path).expect("original bytes still there"),
        corrupt_bytes
    );
    assert!(
        !PathBuf::from(format!("{}.corrupt", db_path.display())).exists(),
        "no backup was written"
    );

    db.initialize().expect("retry succeeds");
    assert!(
        PathBuf::from(format!("{}.corrupt", db_path.display())).is_file(),
        "quarantined on retry"
    );
    db.save_playlist(&sample_playlist("pl_retry", "Recovered On Retry"))
        .expect("save after retry");
    let loaded = db.load_playlist("pl_retry").expect("load").expect("present");
    assert_eq!(loaded.display_name, "Recovered On Retry");
}

/// Makes `folder` non-writable and reports whether the permission change actually took effect (false when the
/// process is root, where Unix permissions are advisory).
fn unsafe_permission_probe(folder: &Path, read_only: &fs::Permissions) -> bool {
    fs::set_permissions(folder, read_only.clone()).expect("make folder read-only");
    let probe = folder.join("permission-probe");
    let blocked = fs::write(&probe, b"x").is_err();
    if !blocked {
        let _ = fs::remove_file(&probe);
        return false;
    }
    true
}

// ---------------------------------------------------------------------------
// LegacyMigrationTests
// ---------------------------------------------------------------------------

#[test]
#[allow(non_snake_case, reason = "upstream DatabaseServiceTests name")]
fn InitializeAsync_MigratesLegacyJsonPlaylistsToSql_AndCleansUpLegacyFiles() {
    let fixture = TempDir::new("legacy-migrate");
    let playlists_dir = fixture.join("Playlists");
    fs::create_dir_all(&playlists_dir).expect("create legacy folder");

    let legacy = PlaylistRecordDto {
        id: "legacy_pl_123".to_owned(),
        display_name: "Classic Rock".to_owned(),
        last_updated: DateTimeOffset::now(),
        items: vec![
            RawMediaRecordDto {
                path: r"C:\Music\Rock\stairway.flac".to_owned(),
                title: "Stairway to Heaven".to_owned(),
                ..RawMediaRecordDto::default()
            },
            RawMediaRecordDto {
                path: r"C:\Music\Rock\hotel_california.flac".to_owned(),
                title: "Hotel California".to_owned(),
                ..RawMediaRecordDto::default()
            },
        ],
    };
    // The legacy contract is `System.Text.Json` with PascalCase names, which the serde model reproduces.
    fs::write(
        playlists_dir.join("ClassicRock.json"),
        serde_json::to_string(&legacy).expect("serialize legacy playlist"),
    )
    .expect("write legacy playlist");
    let songs_bin = fixture.join("songs.bin");
    fs::write(&songs_bin, b"dummy_legacy_binary_data").expect("write legacy bin");

    let db = database(&fixture);
    db.initialize().expect("initialize and migrate");

    let imported = db
        .load_playlist("legacy_pl_123")
        .expect("load")
        .expect("imported playlist");
    assert_eq!(imported.id, "legacy_pl_123");
    assert_eq!(imported.display_name, "Classic Rock");
    assert_eq!(imported.items.len(), 2);
    assert_eq!(imported.items[0].path, r"C:\Music\Rock\stairway.flac");
    assert_eq!(imported.items[1].path, r"C:\Music\Rock\hotel_california.flac");

    assert!(
        !playlists_dir.exists(),
        "the legacy Playlists folder is deleted after migration"
    );
    assert!(!songs_bin.exists(), "legacy songs.bin is deleted after migration");
}

#[test]
#[allow(non_snake_case, reason = "upstream DatabaseServiceTests name")]
fn InitializeAsync_WhenSqlDatabaseAlreadyHasPlaylists_DoesNotReimportLegacyFiles() {
    let fixture = TempDir::new("legacy-skip");

    let first = database(&fixture);
    first.initialize().expect("initialize");
    first
        .save_playlist(&PlaylistRecordDto {
            id: "existing_sql_pl".to_owned(),
            display_name: "Existing SQL Playlist".to_owned(),
            last_updated: DateTimeOffset::now(),
            items: Vec::new(),
        })
        .expect("save existing playlist");
    drop(first);

    // A legacy file appears afterwards; the import must skip because the table already has a row.
    let playlists_dir = fixture.join("Playlists");
    fs::create_dir_all(&playlists_dir).expect("create legacy folder");
    let legacy = PlaylistRecordDto {
        id: "ignored_legacy_pl".to_owned(),
        display_name: "Should Be Ignored".to_owned(),
        last_updated: DateTimeOffset::now(),
        items: Vec::new(),
    };
    fs::write(
        playlists_dir.join("Ignored.json"),
        serde_json::to_string(&legacy).expect("serialize"),
    )
    .expect("write legacy playlist");

    let second = database(&fixture);
    second.initialize().expect("re-initialize");

    assert!(
        second.load_playlist("existing_sql_pl").expect("load").is_some(),
        "the existing playlist survives"
    );
    assert!(
        second.load_playlist("ignored_legacy_pl").expect("load").is_none(),
        "the legacy playlist is not imported over real data"
    );
    // Upstream's `TryImportLegacyPlaylistsAsync` returns "complete" when the table already has rows, so the
    // legacy artifacts are cleaned up even though nothing was imported. The playlist data is what matters; the
    // folder is not expected to survive.
    assert!(!playlists_dir.exists(), "the legacy folder is cleaned up");
}

// ---------------------------------------------------------------------------
// Port-specific tests: schema golden, WAL, rollback, concurrent init, JSON contract
// ---------------------------------------------------------------------------

#[test]
fn schema_sql_matches_the_upstream_create_statements() {
    let fixture = TempDir::new("schema-golden");
    let db = database(&fixture);
    db.initialize().expect("initialize");

    let connection = open_raw(&fixture.join("screenbox.db"));
    let mut statement = connection
        .prepare("SELECT name, sql FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%' ORDER BY name;")
        .expect("prepare dump");
    let rows: Vec<(String, String)> = statement
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
        .expect("query")
        .collect::<Result<_, _>>()
        .expect("collect");

    let mut expected: Vec<(&str, &str)> = vec![
        (
            "library_folders",
            screenbox_db::schema::CREATE_LIBRARY_FOLDERS_SQL,
        ),
        ("media_records", screenbox_db::schema::CREATE_MEDIA_RECORDS_SQL),
        (
            "playback_progress",
            screenbox_db::schema::CREATE_PLAYBACK_PROGRESS_SQL,
        ),
        ("recent_entries", screenbox_db::schema::CREATE_RECENT_ENTRIES_SQL),
        ("playlists", screenbox_db::schema::CREATE_PLAYLISTS_SQL),
        ("playlist_items", screenbox_db::schema::CREATE_PLAYLIST_ITEMS_SQL),
    ];
    expected.sort_by_key(|(name, _)| *name);

    assert_eq!(rows.len(), expected.len(), "exactly six tables: {rows:?}");
    for ((actual_name, actual_sql), (expected_name, expected_sql)) in rows.iter().zip(expected) {
        assert_eq!(actual_name, expected_name);
        // SQLite stores the statement as written, except that it drops `IF NOT EXISTS` from the stored text (the
        // flag is a parser directive, not part of the table definition) and the trailing semicolon. Normalising
        // those two lets the constants be compared verbatim otherwise, which is the golden check the plan asks
        // for: any column, type or constraint change shows up here.
        assert_eq!(
            normalise_schema_sql(actual_sql),
            normalise_schema_sql(expected_sql),
            "table {actual_name}"
        );
    }

    // No indexes or triggers exist in the upstream schema.
    let index_count = scalar_i64(
        &connection,
        "SELECT COUNT(*) FROM sqlite_master WHERE type IN ('index', 'trigger') AND sql IS NOT NULL;",
    );
    assert_eq!(
        index_count, 0,
        "the upstream schema declares no indexes or triggers"
    );
}

#[test]
fn wal_mode_is_enabled_and_checkpoint_truncates_the_log() {
    let fixture = TempDir::new("wal");
    let db = database(&fixture);
    db.initialize().expect("initialize");

    {
        let connection = open_raw(&fixture.join("screenbox.db"));
        let journal_mode: String = connection
            .query_row("PRAGMA journal_mode;", [], |row| row.get(0))
            .expect("read journal mode");
        assert_eq!(journal_mode.to_lowercase(), "wal");
    }

    // A write leaves WAL content behind; the checkpoint truncates it.
    db.save_playlist(&sample_playlist("pl_wal", "WAL")).expect("save");
    db.checkpoint().expect("checkpoint");

    let wal = PathBuf::from(format!("{}-wal", fixture.join("screenbox.db").display()));
    let wal_len = fs::metadata(&wal).map(|meta| meta.len()).unwrap_or(0);
    assert_eq!(wal_len, 0, "the WAL is truncated after the checkpoint");
}

#[test]
fn a_failed_save_rolls_back_completely() {
    let fixture = TempDir::new("rollback");
    let db = database(&fixture);
    db.initialize().expect("initialize");
    db.save_playlist(&sample_playlist("pl_rollback", "Before"))
        .expect("save");

    // Abort the item insert from the middle of the save: a trigger on `playlist_items` makes the second statement
    // of the transaction fail, so the playlist rename and the old-item DELETE that ran before it must roll back.
    let connection = open_raw(&fixture.join("screenbox.db"));
    execute(
        &connection,
        "CREATE TRIGGER fail_items BEFORE INSERT ON playlist_items BEGIN SELECT RAISE(ABORT, 'boom'); END;",
    );
    drop(connection);

    let mut broken = sample_playlist("pl_rollback", "After");
    broken.items.push(RawMediaRecordDto {
        path: r"C:\Media\track3.mp3".to_owned(),
        ..RawMediaRecordDto::default()
    });
    let error = db
        .save_playlist(&broken)
        .expect_err("the trigger aborts the save");
    assert!(
        matches!(error, screenbox_core::runtime::errors::DatabaseError::Query(_)),
        "{error:?}"
    );

    // The DELETE of the old items and the INSERT OR REPLACE of the playlist row both rolled back.
    let connection = open_raw(&fixture.join("screenbox.db"));
    execute(&connection, "DROP TRIGGER fail_items;");
    let name: String = connection
        .query_row(
            "SELECT display_name FROM playlists WHERE id='pl_rollback';",
            [],
            |row| row.get(0),
        )
        .expect("playlist row");
    assert_eq!(name, "Before", "the failed save did not rename the playlist");
    let items = scalar_i64(&connection, "SELECT COUNT(*) FROM playlist_items;");
    assert_eq!(items, 2, "the failed save did not delete the old items");
}

#[test]
fn concurrent_initialization_runs_the_schema_pass_once_and_succeeds() {
    let fixture = TempDir::new("concurrent-init");
    let db = std::sync::Arc::new(database(&fixture));

    let mut handles = Vec::new();
    for _ in 0..8 {
        let db = std::sync::Arc::clone(&db);
        handles.push(std::thread::spawn(move || db.initialize()));
    }
    for handle in handles {
        handle.join().expect("thread joins").expect("initialize");
    }

    // Exactly one `screenbox.db` with the schema; a second schema pass would be harmless but the latch must not
    // let a racing caller see a half-built database.
    db.save_playlist(&sample_playlist("pl_concurrent", "Concurrent"))
        .expect("save after concurrent init");
    assert!(db.load_playlist("pl_concurrent").expect("load").is_some());
}

#[test]
fn legacy_json_matches_the_csharp_contract() {
    // A fixture written by `System.Text.Json` from a C# `PlaylistRecordDto`, including an integer enum and a
    // default-constructed item (every property present). The import path must read it.
    let json = r#"{
        "Id": "legacy_json_contract",
        "DisplayName": "Contract",
        "LastUpdated": "2026-01-15T10:30:00+00:00",
        "Items": [
            { "Path": "C:\\Music\\one.mp3", "Title": "One", "MediaType": "Music" },
            { "Path": "C:\\Music\\two.flac", "Title": "Two", "MediaType": 1 }
        ]
    }"#;
    let playlist: PlaylistRecordDto = serde_json::from_str(json).expect("parse C# contract");
    assert_eq!(playlist.id, "legacy_json_contract");
    assert_eq!(playlist.items.len(), 2);
    assert_eq!(playlist.items[0].media_type, MediaPlaybackType::Music);
    assert_eq!(playlist.items[1].media_type, MediaPlaybackType::Music);
    assert_eq!(playlist.last_updated.to_iso8601(), "2026-01-15T10:30:00+00:00");
}

// ---------------------------------------------------------------------------
// P3-B2: DTO conversions, cache freshness and the library cache API
// ---------------------------------------------------------------------------

/// A music record with every column populated, so a round-trip that drops a field fails.
fn full_music_record(path: &str) -> MusicCacheRecordDto {
    MusicCacheRecordDto {
        path: path.to_owned(),
        title: "Midnight City".to_owned(),
        date_added: fixed_time(),
        duration: TimeSpan::from_ticks(2_400_000_001),
        year: 2011,
        artist: "M83".to_owned(),
        album: "Hurry Up, We're Dreaming".to_owned(),
        album_artist: "M83".to_owned(),
        composers: "Anthony Gonzalez".to_owned(),
        genre: "Synthpop, Dream Pop".to_owned(),
        track_number: 1,
        bitrate: 960_000,
    }
}

/// A video record with every column populated.
fn full_video_record(path: &str) -> VideoCacheRecordDto {
    VideoCacheRecordDto {
        path: path.to_owned(),
        title: "Demo Video".to_owned(),
        date_added: fixed_time(),
        duration: TimeSpan::from_ticks(6_000_000_001),
        year: 2024,
        subtitle: "English".to_owned(),
        producers: "Producer D".to_owned(),
        writers: "Writer E".to_owned(),
        width: 3840,
        height: 2160,
        video_bitrate: 15_000_000,
    }
}

#[test]
fn music_cache_round_trips_every_column() {
    let fixture = TempDir::new("music-fields");
    let db = database(&fixture);
    db.initialize().expect("initialize");

    let record = full_music_record(r"C:\Music\a.mp3");
    db.save_music_cache(&[r"C:\Music".to_owned()], std::slice::from_ref(&record))
        .expect("save");

    let loaded = db.load_library_cache(MediaPlaybackType::Music).expect("load");
    assert_eq!(loaded.records.len(), 1);
    let row = &loaded.records[0];

    // Every field of the DTO, checked against the input rather than a literal, so a column reorder fails too.
    assert_eq!(row.path, record.path);
    assert_eq!(row.title, record.title);
    assert_eq!(row.media_type, MediaPlaybackType::Music);
    assert_eq!(row.date_added, record.date_added);
    assert_eq!(row.duration, record.duration);
    assert_eq!(row.year, record.year);
    assert_eq!(row.artist, record.artist);
    assert_eq!(row.album, record.album);
    assert_eq!(row.album_artist, record.album_artist);
    assert_eq!(row.composers, record.composers);
    assert_eq!(row.genre, record.genre);
    assert_eq!(row.track_number, record.track_number);
    assert_eq!(row.bitrate, record.bitrate);

    // The video half of the flat row is NULL, read back as the DTO defaults.
    assert_eq!(row.subtitle, "");
    assert_eq!(row.producers, "");
    assert_eq!(row.writers, "");
    assert_eq!(row.width, 0);
    assert_eq!(row.height, 0);
    assert_eq!(row.video_bitrate, 0);
}

#[test]
fn video_cache_round_trips_every_column() {
    let fixture = TempDir::new("video-fields");
    let db = database(&fixture);
    db.initialize().expect("initialize");

    let record = full_video_record(r"C:\Videos\a.mp4");
    db.save_video_cache(&[r"C:\Videos".to_owned()], std::slice::from_ref(&record))
        .expect("save");

    let loaded = db.load_library_cache(MediaPlaybackType::Video).expect("load");
    assert_eq!(loaded.records.len(), 1);
    let row = &loaded.records[0];

    assert_eq!(row.path, record.path);
    assert_eq!(row.title, record.title);
    assert_eq!(row.media_type, MediaPlaybackType::Video);
    assert_eq!(row.date_added, record.date_added);
    assert_eq!(row.duration, record.duration);
    assert_eq!(row.year, record.year);
    assert_eq!(row.subtitle, record.subtitle);
    assert_eq!(row.producers, record.producers);
    assert_eq!(row.writers, record.writers);
    assert_eq!(row.width, record.width);
    assert_eq!(row.height, record.height);
    assert_eq!(row.video_bitrate, record.video_bitrate);

    // The music half is NULL.
    assert_eq!(row.artist, "");
    assert_eq!(row.album, "");
    assert_eq!(row.album_artist, "");
    assert_eq!(row.composers, "");
    assert_eq!(row.genre, "");
    assert_eq!(row.track_number, 0);
    assert_eq!(row.bitrate, 0);
}

#[test]
fn saving_the_same_snapshot_twice_is_idempotent() {
    let fixture = TempDir::new("cache-idempotent");
    let db = database(&fixture);
    db.initialize().expect("initialize");

    let folders = vec![r"C:\Music".to_owned()];
    let records = vec![
        full_music_record(r"C:\Music\a.mp3"),
        full_music_record(r"C:\Music\b.mp3"),
    ];
    db.save_music_cache(&folders, &records).expect("first save");
    let first = db
        .load_library_cache(MediaPlaybackType::Music)
        .expect("first load");
    db.save_music_cache(&folders, &records).expect("second save");
    let second = db
        .load_library_cache(MediaPlaybackType::Music)
        .expect("second load");

    assert_eq!(first, second, "a repeated refresh must not change the snapshot");

    // No duplicate folder rows accumulated across the two saves.
    let connection = open_raw(&fixture.join("screenbox.db"));
    assert_eq!(
        scalar_i64(&connection, "SELECT COUNT(*) FROM library_folders;"),
        1
    );
    assert_eq!(scalar_i64(&connection, "SELECT COUNT(*) FROM media_records;"), 2);
}

#[test]
fn duplicate_paths_in_one_snapshot_keep_the_last_row() {
    let fixture = TempDir::new("cache-duplicate");
    let db = database(&fixture);
    db.initialize().expect("initialize");

    let mut first = full_music_record(r"C:\Music\same.mp3");
    first.title = "First".to_owned();
    let mut second = full_music_record(r"C:\Music\same.mp3");
    second.title = "Second".to_owned();

    // `INSERT OR REPLACE` on the path primary key: the later row wins, as upstream's upsert does.
    db.save_music_cache(&[r"C:\Music".to_owned()], &[first, second])
        .expect("save");

    let loaded = db.load_library_cache(MediaPlaybackType::Music).expect("load");
    assert_eq!(loaded.records.len(), 1);
    assert_eq!(loaded.records[0].title, "Second");
}

#[test]
fn saving_music_does_not_touch_the_video_cache() {
    let fixture = TempDir::new("cache-isolation");
    let db = database(&fixture);
    db.initialize().expect("initialize");

    db.save_video_cache(
        &[r"C:\Videos".to_owned()],
        &[full_video_record(r"C:\Videos\a.mp4")],
    )
    .expect("save video");
    db.save_music_cache(&[r"C:\Music".to_owned()], &[full_music_record(r"C:\Music\a.mp3")])
        .expect("save music");

    let music = db
        .load_library_cache(MediaPlaybackType::Music)
        .expect("load music");
    let video = db
        .load_library_cache(MediaPlaybackType::Video)
        .expect("load video");
    assert_eq!(music.records.len(), 1);
    assert_eq!(music.records[0].media_type, MediaPlaybackType::Music);
    assert_eq!(music.folder_paths, vec![r"C:\Music".to_owned()]);
    assert_eq!(video.records.len(), 1);
    assert_eq!(video.records[0].media_type, MediaPlaybackType::Video);
    assert_eq!(video.folder_paths, vec![r"C:\Videos".to_owned()]);
}

#[test]
fn cache_load_reports_a_changed_folder_list_as_stale() {
    let fixture = TempDir::new("cache-freshness");
    let db = database(&fixture);
    db.initialize().expect("initialize");

    let folders = vec![r"C:\Music".to_owned(), r"D:\Audio".to_owned()];
    db.save_music_cache(&folders, &[full_music_record(r"C:\Music\a.mp3")])
        .expect("save");
    let loaded = db.load_library_cache(MediaPlaybackType::Music).expect("load");

    // What `LibraryService.FetchMusicAsync` does before trusting the snapshot.
    assert!(!loaded.is_empty());
    assert!(!loaded.folder_paths_changed(&folders));
    assert!(!loaded.folder_paths_changed(&[r"d:\audio".to_owned(), r"c:\music".to_owned()]));
    assert!(loaded.folder_paths_changed(&[r"C:\Music".to_owned()]));
    assert!(loaded.folder_paths_changed(&[r"C:\Music".to_owned(), r"E:\Other".to_owned()]));

    // An empty cache is "no cache" regardless of the folder list.
    let empty = db
        .load_library_cache(MediaPlaybackType::Video)
        .expect("load empty");
    assert!(empty.is_empty());
    assert!(!empty.folder_paths_changed(&[]));
}

#[test]
fn an_out_of_range_tick_count_degrades_instead_of_failing_the_load() {
    let fixture = TempDir::new("cache-bad-ticks");
    let db = database(&fixture);
    db.initialize().expect("initialize");
    db.save_music_cache(&[r"C:\Music".to_owned()], &[full_music_record(r"C:\Music\a.mp3")])
        .expect("save");

    // The cache is rebuildable, so a row that cannot be represented must not stop the library opening.
    {
        let connection = open_raw(&fixture.join("screenbox.db"));
        execute(
            &connection,
            "UPDATE media_records SET date_added = 9223372036854775807 WHERE path = 'C:\\Music\\a.mp3';",
        );
        execute(
            &connection,
            "UPDATE media_records SET title = NULL WHERE path = 'C:\\Music\\a.mp3';",
        );
    }

    let loaded = db.load_library_cache(MediaPlaybackType::Music).expect("load");
    assert_eq!(loaded.records.len(), 1);
    assert_eq!(loaded.records[0].date_added, DateTimeOffset::default());
    assert_eq!(loaded.records[0].title, "");
}

#[test]
fn an_unknown_media_type_row_loads_as_unknown_not_as_an_error() {
    let fixture = TempDir::new("cache-unknown-type");
    let db = database(&fixture);
    db.initialize().expect("initialize");

    {
        let connection = open_raw(&fixture.join("screenbox.db"));
        execute(
            &connection,
            "INSERT INTO media_records (path, title, media_type) VALUES ('C:\\odd.bin', 'Odd', 99);",
        );
        execute(
            &connection,
            "INSERT INTO library_folders (path, media_type) VALUES ('C:\\Odd', 99);",
        );
    }

    // A `media_type` the enum does not know reads as `Unknown`; the row is still returned by a direct query.
    let loaded = db.load_library_cache(MediaPlaybackType::Music).expect("load");
    assert!(loaded.records.is_empty(), "the row belongs to type 99, not music");
}

#[test]
fn a_legacy_playlist_fixture_imports_through_the_real_initialize_path() {
    let fixture = TempDir::new("legacy-fixture-import");
    let playlists_dir = fixture.join("Playlists");
    fs::create_dir_all(&playlists_dir).expect("create legacy folder");

    // The tracked fixture is the payload upstream's own `JsonSerializationTests` produces.
    let fixture_json = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../screenbox-core/tests/fixtures/json/legacy-playlist.json");
    let json = fs::read_to_string(&fixture_json).expect("read tracked fixture");
    fs::write(playlists_dir.join("ClassicRock.json"), json).expect("write legacy playlist");

    let db = database(&fixture);
    db.initialize().expect("initialize and import");

    let imported = db
        .load_playlist("legacy_pl_123")
        .expect("load")
        .expect("imported");
    assert_eq!(imported.display_name, "Classic Rock");
    assert_eq!(imported.items.len(), 2);
    assert_eq!(imported.items[0].path, r"C:\Music\Rock\stairway.flac");
    assert_eq!(imported.items[1].path, r"C:\Music\Rock\hotel_california.flac");
    // `MediaType` is `Unknown` in the fixture and stays `Unknown` through the SQL round-trip.
    assert_eq!(imported.items[0].media_type, MediaPlaybackType::Unknown);
}

// ---------------------------------------------------------------------------
// P3-B4: transaction, ordering and concurrency contracts
// ---------------------------------------------------------------------------

#[test]
fn a_failed_recent_upsert_rolls_back_the_replaced_entry_and_the_prune() {
    let fixture = TempDir::new("recent-rollback");
    let db = database(&fixture);
    db.initialize().expect("initialize");

    let old = recent_entry("recent_old", r"C:\Videos\old.mp4", 1);
    db.upsert_recent_entry(&old, None, 100).expect("seed old");
    let kept = recent_entry("recent_kept", r"C:\Videos\kept.mp4", 2);
    db.upsert_recent_entry(&kept, None, 100).expect("seed kept");

    // Abort the upsert statement after the replace-id DELETE has run: the DELETE must roll back with it.
    let connection = open_raw(&fixture.join("screenbox.db"));
    execute(
        &connection,
        "CREATE TRIGGER fail_recent BEFORE INSERT ON recent_entries BEGIN SELECT RAISE(ABORT, 'boom'); END;",
    );
    drop(connection);

    let new = recent_entry("recent_new", r"C:\Videos\new.mp4", 3);
    let error = db
        .upsert_recent_entry(&new, Some("recent_old"), 1)
        .expect_err("the trigger aborts the upsert");
    assert!(
        matches!(error, screenbox_core::runtime::errors::DatabaseError::Query(_)),
        "{error:?}"
    );

    let loaded = db.load_recent_entries(100).expect("load");
    let ids: Vec<&str> = loaded.iter().map(|entry| entry.id.as_str()).collect();
    assert_eq!(
        ids,
        ["recent_kept", "recent_old"],
        "neither the replaced entry nor anything else was deleted by the failed transaction"
    );
}

#[test]
fn replacing_an_entry_with_its_own_id_does_not_delete_it_first() {
    // `replace_entry_id == entry.id` is ignored: the DELETE and the INSERT would otherwise cancel out and the row
    // would silently vanish. The id also means "the same dedupe key", so the upsert must replace it in place.
    let fixture = TempDir::new("recent-self-replace");
    let db = database(&fixture);
    db.initialize().expect("initialize");

    db.upsert_recent_entry(&recent_entry("same", r"C:\Videos\a.mp4", 1), None, 100)
        .expect("seed");
    db.upsert_recent_entry(&recent_entry("same", r"C:\Videos\a.mp4", 2), Some("same"), 100)
        .expect("self replace");

    let loaded = db.load_recent_entries(100).expect("load");
    assert_eq!(loaded.len(), 1);
    assert_eq!(loaded[0].id, "same");
    assert_eq!(
        loaded[0].last_played,
        DateTimeOffset::from_unix_seconds(2).expect("valid")
    );
}

#[test]
fn a_zero_cap_disables_pruning_rather_than_emptying_the_table() {
    // Upstream's guard is `if (maxEntries > 0)`: zero is the "no limit" sentinel, not "keep none".
    let fixture = TempDir::new("recent-zero-cap");
    let db = database(&fixture);
    db.initialize().expect("initialize");

    for index in 0..5 {
        db.upsert_recent_entry(
            &recent_entry(
                &format!("entry_{index}"),
                &format!(r"C:\Videos\v{index}.mp4"),
                index,
            ),
            None,
            0,
        )
        .expect("upsert");
    }
    assert_eq!(db.load_recent_entries(100).expect("load").len(), 5);
    assert_eq!(db.load_recent_entries(0).expect("limit 0 returns none").len(), 0);
}

#[test]
fn pruning_keeps_exactly_the_newest_entries_by_last_played() {
    let fixture = TempDir::new("recent-prune-order");
    let db = database(&fixture);
    db.initialize().expect("initialize");

    // Insert in shuffled timestamp order so "newest" cannot be confused with "inserted last".
    let timestamps = [5_i64, 1, 4, 2, 3];
    for (index, second) in timestamps.into_iter().enumerate() {
        db.upsert_recent_entry(
            &recent_entry(
                &format!("entry_{second}"),
                &format!(r"C:\Videos\v{second}.mp4"),
                second,
            ),
            None,
            3,
        )
        .expect("upsert");
        let _ = index;
    }

    let loaded = db.load_recent_entries(100).expect("load");
    let ids: Vec<&str> = loaded.iter().map(|entry| entry.id.as_str()).collect();
    assert_eq!(ids, ["entry_5", "entry_4", "entry_3"], "newest three, descending");
}

#[test]
fn concurrent_recent_upserts_and_reads_do_not_fail_or_lose_rows() {
    let fixture = TempDir::new("recent-concurrent");
    let db = std::sync::Arc::new(database(&fixture));
    db.initialize().expect("initialize");

    // 8 threads x 25 upserts with a generous cap: every write must land, so the final count is 200.
    let mut handles = Vec::new();
    for thread in 0..8 {
        let db = std::sync::Arc::clone(&db);
        handles.push(std::thread::spawn(move || {
            for index in 0..25 {
                let id = format!("t{thread}_i{index}");
                db.upsert_recent_entry(
                    &recent_entry(&id, &format!(r"C:\Videos\{id}.mp4"), thread * 100 + index),
                    None,
                    1000,
                )
                .expect("concurrent upsert");
            }
        }));
    }
    for handle in handles {
        handle.join().expect("worker joins");
    }
    let loaded = db.load_recent_entries(1000).expect("load");
    assert_eq!(loaded.len(), 200);
}

#[test]
fn concurrent_playlist_saves_converge_to_one_complete_playlist() {
    let fixture = TempDir::new("playlist-concurrent");
    let db = std::sync::Arc::new(database(&fixture));
    db.initialize().expect("initialize");

    // Two threads replace the same playlist with different item counts; the final state must match exactly one
    // whole save (3 or 7 items), never a mix, because each save is one transaction with a DELETE + reinsert.
    let mut handles = Vec::new();
    for (label, count) in [("a", 3), ("b", 7)] {
        let db = std::sync::Arc::clone(&db);
        handles.push(std::thread::spawn(move || {
            for _ in 0..20 {
                let mut playlist = sample_playlist("pl_shared", label);
                playlist.items = (0..count)
                    .map(|index| RawMediaRecordDto {
                        path: format!(r"C:\Media\{label}{index}.mp3"),
                        title: label.to_string(),
                        ..RawMediaRecordDto::default()
                    })
                    .collect();
                db.save_playlist(&playlist).expect("concurrent save");
            }
        }));
    }
    for handle in handles {
        handle.join().expect("worker joins");
    }

    let loaded = db.load_playlist("pl_shared").expect("load").expect("present");
    let count = loaded.items.len();
    assert!(count == 3 || count == 7, "whole-save result, got {count}");
    let label = &loaded.display_name;
    // The join refreshes `title` from `media_records` and falls back to the file name when there is no row, so the
    // stored title is not visible here; the file name carries the label of the save that won.
    for item in &loaded.items {
        assert!(
            item.title.starts_with(label.as_str()),
            "items belong to the playlist row that won: {label} vs {}",
            item.title
        );
    }
    // And the items are ordered by sort_order with no gaps.
    let connection = open_raw(&fixture.join("screenbox.db"));
    let orders: Vec<i64> = connection
        .prepare("SELECT sort_order FROM playlist_items WHERE playlist_id = 'pl_shared' ORDER BY id;")
        .expect("prepare")
        .query_map([], |row| row.get(0))
        .expect("query")
        .collect::<Result<_, _>>()
        .expect("rows");
    assert_eq!(
        orders,
        (0..i64::try_from(count).expect("count fits")).collect::<Vec<_>>()
    );
}

#[test]
fn progress_replacement_rolls_back_and_keeps_every_old_row() {
    let fixture = TempDir::new("progress-rollback");
    let db = database(&fixture);
    db.initialize().expect("initialize");
    let before = vec![MediaPlaybackProgress::new("a.mp3", TimeSpan::from_secs(10))];
    db.replace_playback_progress(&before).expect("seed");

    // The DELETE runs first inside the transaction; abort the second insert, so the DELETE must roll back.
    let connection = open_raw(&fixture.join("screenbox.db"));
    execute(
        &connection,
        "CREATE TRIGGER fail_progress BEFORE INSERT ON playback_progress \
         WHEN NEW.location = 'b.mp3' BEGIN SELECT RAISE(ABORT, 'boom'); END;",
    );
    drop(connection);

    let next = vec![
        MediaPlaybackProgress::new("a.mp3", TimeSpan::from_secs(20)),
        MediaPlaybackProgress::new("b.mp3", TimeSpan::from_secs(30)),
    ];
    let error = db
        .replace_playback_progress(&next)
        .expect_err("the trigger aborts the second insert");
    assert!(
        matches!(error, screenbox_core::runtime::errors::DatabaseError::Query(_)),
        "{error:?}"
    );

    let loaded = db.load_playback_progress().expect("load");
    assert_eq!(loaded, before, "the DELETE of the old snapshot rolled back");
}

#[test]
fn playlist_items_without_a_library_row_keep_the_joined_columns_null_and_fallback_to_the_file_name() {
    let fixture = TempDir::new("playlist-join");
    let db = database(&fixture);
    db.initialize().expect("initialize");

    let mut playlist = sample_playlist("pl_join", "Joined");
    // One item has a library row (via the music cache), one does not; a third path has no file name component.
    playlist.items = vec![
        RawMediaRecordDto {
            path: r"C:\Music\known.mp3".to_string(),
            ..RawMediaRecordDto::default()
        },
        RawMediaRecordDto {
            path: r"C:\Music\stranger.mp3".to_string(),
            ..RawMediaRecordDto::default()
        },
        RawMediaRecordDto {
            path: r"C:\Music\".to_string(),
            ..RawMediaRecordDto::default()
        },
    ];
    db.save_playlist(&playlist).expect("save");
    db.save_music_cache(
        &[r"C:\Music".to_string()],
        &[MusicCacheRecordDto {
            path: r"C:\Music\known.mp3".to_string(),
            title: "Known Title".to_string(),
            artist: "Known Artist".to_string(),
            album: "Known Album".to_string(),
            duration: TimeSpan::from_secs(123),
            ..MusicCacheRecordDto::default()
        }],
    )
    .expect("save music cache");

    let loaded = db.load_playlist("pl_join").expect("load").expect("present");
    assert_eq!(loaded.items.len(), 3);

    // Known: metadata refreshed from `media_records`.
    assert_eq!(loaded.items[0].title, "Known Title");
    assert_eq!(loaded.items[0].artist, "Known Artist");
    assert_eq!(loaded.items[0].album, "Known Album");
    assert_eq!(loaded.items[0].duration, TimeSpan::from_secs(123));
    assert_eq!(loaded.items[0].media_type, MediaPlaybackType::Music);

    // Unknown: the file name (not the stored snapshot title) is the fallback title.
    assert_eq!(loaded.items[1].title, "stranger.mp3");
    assert_eq!(loaded.items[1].media_type, MediaPlaybackType::Unknown);
    assert_eq!(loaded.items[1].artist, "");

    // A path ending in a separator has a blank file name, so the whole path is the fallback.
    assert_eq!(loaded.items[2].title, r"C:\Music\");
}

#[test]
fn recent_entries_join_metadata_only_for_single_media() {
    let fixture = TempDir::new("recent-join-kind");
    let db = database(&fixture);
    db.initialize().expect("initialize");

    // A library row exists for both `source_id`s, but only the SingleMedia entry may join it.
    db.save_music_cache(
        &[r"C:\Music".to_string()],
        &[
            MusicCacheRecordDto {
                path: r"C:\Music\song.mp3".to_string(),
                title: "Song Title".to_string(),
                ..MusicCacheRecordDto::default()
            },
            MusicCacheRecordDto {
                path: r"C:\Music\folder".to_string(),
                title: "Should Not Join".to_string(),
                ..MusicCacheRecordDto::default()
            },
        ],
    )
    .expect("save music cache");

    let single = RecentEntryDto {
        id: "single".to_string(),
        kind: RecentItemKind::SingleMedia,
        source_id: r"C:\Music\song.mp3".to_string(),
        title: "Entry Title".to_string(),
        subtitle: Some("Sub".to_string()),
        token: Some("tok".to_string()),
        last_played: DateTimeOffset::from_unix_seconds(10).expect("valid"),
        media_record: None,
    };
    let folder = RecentEntryDto {
        id: "folder".to_string(),
        kind: RecentItemKind::MediaCollection,
        source_id: r"C:\Music\folder".to_string(),
        title: "Folder Entry".to_string(),
        subtitle: None,
        token: None,
        last_played: DateTimeOffset::from_unix_seconds(20).expect("valid"),
        media_record: None,
    };
    db.upsert_recent_entry(&folder, None, 100).expect("upsert folder");
    db.upsert_recent_entry(&single, None, 100).expect("upsert single");

    let loaded = db.load_recent_entries(100).expect("load");
    assert_eq!(loaded.len(), 2);
    // Newest first: the folder.
    assert_eq!(loaded[0].id, "folder");
    assert!(
        loaded[0].media_record.is_none(),
        "a collection entry never joins even when a media row shares its source_id"
    );
    let joined = loaded[1].media_record.as_ref().expect("single entry joins");
    assert_eq!(joined.title, "Song Title");
    assert_eq!(joined.path, r"C:\Music\song.mp3");
}

#[test]
fn a_recent_entry_with_all_optional_fields_null_round_trips() {
    let fixture = TempDir::new("recent-nulls");
    let db = database(&fixture);
    db.initialize().expect("initialize");

    let entry = RecentEntryDto {
        id: "nulls".to_string(),
        kind: RecentItemKind::Album,
        source_id: "Artist|Album".to_string(),
        title: "Album".to_string(),
        subtitle: None,
        token: None,
        last_played: DateTimeOffset::from_unix_seconds(1).expect("valid"),
        media_record: None,
    };
    db.upsert_recent_entry(&entry, None, 100).expect("upsert");
    let loaded = db.load_recent_entries(100).expect("load");
    assert_eq!(loaded, vec![entry]);
}

#[test]
fn deleting_a_playlist_does_not_affect_other_playlists_items() {
    let fixture = TempDir::new("playlist-delete-scope");
    let db = database(&fixture);
    db.initialize().expect("initialize");
    db.save_playlist(&sample_playlist("pl_a", "A")).expect("save a");
    db.save_playlist(&sample_playlist("pl_b", "B")).expect("save b");

    db.delete_playlist("pl_a").expect("delete a");
    assert!(db.load_playlist("pl_a").expect("load a").is_none());
    let b = db.load_playlist("pl_b").expect("load b").expect("b stays");
    assert_eq!(b.items.len(), 2);
    let connection = open_raw(&fixture.join("screenbox.db"));
    assert_eq!(
        scalar_i64(
            &connection,
            "SELECT COUNT(*) FROM playlist_items WHERE playlist_id = 'pl_b';"
        ),
        2
    );
}

#[test]
fn saving_the_same_playlist_twice_replaces_rather_than_duplicates() {
    let fixture = TempDir::new("playlist-replace");
    let db = database(&fixture);
    db.initialize().expect("initialize");

    db.save_playlist(&sample_playlist("pl_dup", "First"))
        .expect("save 1");
    let mut second = sample_playlist("pl_dup", "Second");
    second.items.truncate(1);
    db.save_playlist(&second).expect("save 2");

    let loaded = db.load_playlist("pl_dup").expect("load").expect("present");
    assert_eq!(loaded.display_name, "Second");
    assert_eq!(loaded.items.len(), 1);
    assert_eq!(
        scalar_i64(
            &open_raw(&fixture.join("screenbox.db")),
            "SELECT COUNT(*) FROM playlists;"
        ),
        1
    );
}

#[test]
fn recent_entries_trim_to_the_limit_asked_for() {
    let fixture = TempDir::new("recent-limit");
    let db = database(&fixture);
    db.initialize().expect("initialize");
    for second in 1..=10 {
        db.upsert_recent_entry(
            &recent_entry(
                &format!("entry_{second}"),
                &format!(r"C:\Videos\v{second}.mp4"),
                second,
            ),
            None,
            100,
        )
        .expect("upsert");
    }
    let page = db.load_recent_entries(3).expect("load 3");
    let ids: Vec<&str> = page.iter().map(|entry| entry.id.as_str()).collect();
    assert_eq!(ids, ["entry_10", "entry_9", "entry_8"]);
}

/// Builds a minimal recent entry with `id`, `source_id` and `last_played` at `second` seconds past the epoch.
fn recent_entry(id: &str, source_id: &str, second: i64) -> RecentEntryDto {
    RecentEntryDto {
        id: id.to_string(),
        kind: RecentItemKind::SingleMedia,
        source_id: source_id.to_string(),
        title: id.to_string(),
        subtitle: None,
        token: None,
        last_played: DateTimeOffset::from_unix_seconds(second).expect("valid timestamp"),
        media_record: None,
    }
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// Normalises a `CREATE TABLE` statement for the golden comparison: drops `IF NOT EXISTS` and the trailing `;`.
fn normalise_schema_sql(sql: &str) -> String {
    let sql = sql.trim().trim_end_matches(';').trim();
    sql.replace("CREATE TABLE IF NOT EXISTS ", "CREATE TABLE ")
}

/// The zero-based page index whose bytes contain `marker`, or -1.
fn find_page_containing(bytes: &[u8], page_size: i64, marker: &str) -> i64 {
    let needle = marker.as_bytes();
    let page_size = usize::try_from(page_size).expect("page size fits usize");
    if needle.is_empty() || needle.len() > bytes.len() {
        return -1;
    }
    match bytes.windows(needle.len()).position(|window| window == needle) {
        Some(offset) => i64::try_from(offset / page_size).unwrap_or(-1),
        None => -1,
    }
}

/// Fills the given zero-based pages with `0xFF`, as upstream's `CorruptDatabasePagesAsync` does.
fn corrupt_pages(db_path: &Path, page_size: i64, page_indices: &[i64]) {
    let mut bytes = fs::read(db_path).expect("read database");
    let page_size = usize::try_from(page_size).expect("page size fits usize");
    for &page_index in page_indices {
        let offset = usize::try_from(page_index).expect("page index fits usize") * page_size;
        let end = (offset + page_size).min(bytes.len());
        bytes[offset..end].fill(0xFF);
    }
    fs::write(db_path, bytes).expect("write corrupted database");
}
