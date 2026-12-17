//! The persistence contract implemented by `screenbox-db` (P3-B1).
//!
//! Upstream's `IDatabaseService` is a set of `Task`-returning methods. The port keeps the method surface and the
//! argument/return shapes but makes every method synchronous: `screenbox-core` has no async runtime, and the
//! database crate runs these on a blocking thread (P3-B1) while the caller sees the result. That is also how the
//! `SuspendingMessage` shutdown tasks work: each task is a synchronous `FnOnce` run off the UI thread.
//!
//! The trait lives in the core so the registry and lifecycle can depend on the interface without depending on
//! `rusqlite` or on the `screenbox-db` crate. `initialize` and `checkpoint` are the two lifecycle hooks P1-B3 uses;
//! the rest are the full upstream interface so P3-B1 implements one trait rather than two.

use crate::enums::MediaPlaybackType;
use crate::models::{
    MediaPlaybackProgress, MusicCacheRecordDto, PlaylistRecordDto, RawCacheLoadResultDto, RecentEntryDto,
    VideoCacheRecordDto,
};
use crate::runtime::errors::DatabaseError;

/// Manages the application's SQLite database (`IDatabaseService`).
///
/// Implementations must be safe to call from several threads: the UI thread, the blocking pool that runs
/// coordinator work, and shutdown tasks may all reach the same instance. The database crate serialises access
/// internally (single writer / pooled readers), which is why the trait requires `Send + Sync`.
pub trait DatabaseService: Send + Sync + 'static {
    /// Creates the database if needed, rebuilds cache tables on schema drift, runs durable migrations, and recovers
    /// from corruption (`InitializeAsync`).
    ///
    /// Called once during lifecycle startup. A failure is logged and startup continues in a degraded state, as
    /// upstream's `StartupInitAsync` catches and logs the exception.
    fn initialize(&self) -> Result<(), DatabaseError>;

    /// Reads cached library folders and media records for `media_type` (`LoadLibraryCacheAsync`).
    fn load_library_cache(
        &self,
        media_type: MediaPlaybackType,
    ) -> Result<RawCacheLoadResultDto, DatabaseError>;

    /// Replaces the music cache with a complete snapshot (`SaveMusicCacheAsync`).
    fn save_music_cache(
        &self,
        folder_paths: &[String],
        records: &[MusicCacheRecordDto],
    ) -> Result<(), DatabaseError>;

    /// Replaces the video cache with a complete snapshot (`SaveVideoCacheAsync`).
    fn save_video_cache(
        &self,
        folder_paths: &[String],
        records: &[VideoCacheRecordDto],
    ) -> Result<(), DatabaseError>;

    /// Replaces every playback-progress row with `snapshot` (`ReplacePlaybackProgressAsync`).
    fn replace_playback_progress(&self, snapshot: &[MediaPlaybackProgress]) -> Result<(), DatabaseError>;

    /// Loads every saved playback position (`LoadPlaybackProgressAsync`).
    fn load_playback_progress(&self) -> Result<Vec<MediaPlaybackProgress>, DatabaseError>;

    /// Inserts or replaces a playlist and its items (`SavePlaylistAsync`).
    fn save_playlist(&self, playlist: &PlaylistRecordDto) -> Result<(), DatabaseError>;

    /// Loads one playlist with its items (`LoadPlaylistAsync`); `None` when the id is unknown.
    fn load_playlist(&self, id: &str) -> Result<Option<PlaylistRecordDto>, DatabaseError>;

    /// Lists every playlist with its items, newest `last_updated` first (`ListPlaylistsAsync`).
    fn list_playlists(&self) -> Result<Vec<PlaylistRecordDto>, DatabaseError>;

    /// Deletes a playlist; cascades to its items (`DeletePlaylistAsync`).
    fn delete_playlist(&self, id: &str) -> Result<(), DatabaseError>;

    /// Loads recent entries ordered by `last_played` descending, up to `max_entries` (`LoadRecentEntriesAsync`).
    fn load_recent_entries(&self, max_entries: usize) -> Result<Vec<RecentEntryDto>, DatabaseError>;

    /// Upserts a recent entry, optionally removing `replace_entry_id`, and prunes older entries beyond
    /// `max_entries` (`UpsertRecentEntryAsync`).
    fn upsert_recent_entry(
        &self,
        entry: &RecentEntryDto,
        replace_entry_id: Option<&str>,
        max_entries: usize,
    ) -> Result<(), DatabaseError>;

    /// Deletes one recent entry (`DeleteRecentEntryAsync`).
    fn delete_recent_entry(&self, id: &str) -> Result<(), DatabaseError>;

    /// Clears every recent entry (`ClearRecentEntriesAsync`).
    fn clear_recent_entries(&self) -> Result<(), DatabaseError>;

    /// Flushes the write-ahead log into the main database file (`PRAGMA wal_checkpoint(TRUNCATE)`).
    ///
    /// Called by the lifecycle *after* `SuspendingMessage` tasks have saved progress, recents and playlists.
    fn checkpoint(&self) -> Result<(), DatabaseError>;
}
