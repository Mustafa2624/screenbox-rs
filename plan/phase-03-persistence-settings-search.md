# Phase 3 — Persistence, Settings, Playlists, Recent & Search

**Goal:** port the full data layer: SQLite schema/recovery/queries, JSON DTO compatibility, settings storage with
exact upstream keys/defaults, playlist/recent/progress services, and cross-domain search. Honors ADR-0001
(cache vs durable) and ADR-0005 (injectable I/O, pure service inputs).

**Phase exit criteria:** `screenbox-db` passes ported Database/LegacyMigration tests including corruption recovery;
schema SQL matches upstream table/column definitions exactly; settings key table is exhaustive and tested;
playlists/recent/progress services tests green; search tests + benchmark green.

| Batch | Name | Depends on | Status |
|---|---|---|---|
| P3-B1 | SQLite database layer & recovery | P1-B3 | IN_PROGRESS |
| P3-B2 | DTOs & library cache queries | P3-B1 | PENDING |
| P3-B3 | Settings storage & contexts | P1-B2, P3-B1 | PENDING |
| P3-B4 | Playlists, recent & playback progress services | P3-B2 | PENDING |
| P3-B5 | Search service & index | P2-B5, P3-B2 | PENDING |

---

## P3-B1 — SQLite database layer & recovery

- **Depends on:** P1-B3
- **Source map:** `Screenbox.Core/Services/{IDatabaseService.cs, DatabaseService.cs (71 lines),
  DatabaseService.Schema.cs (~710 lines), DatabaseService.LibraryCache.cs (~230), DatabaseService.PlaybackProgress.cs,
  DatabaseService.Playlists.cs (~190), DatabaseService.Recent.cs (~160)}`,
  `Screenbox.Core.Tests/Database/{DatabaseServiceTests.cs, LegacyMigrationTests.cs}`.

### Tasks
1. **T3.1.1 Database open/init semantics**
   - `screenbox.db` in data dir (DB folder path injectable for tests, mirroring `DbFolderPath`);
     `rusqlite` with bundled SQLite (consistent version features; enable `bundled`); `PRAGMA journal_mode=WAL`,
     `foreign_keys=OFF` during migration then `ON`; write/read connection strategy with proper busy timeout (5 s
     as upstream connection string); blocking operations executed on blocking pool (async API via channels/spawn)
     so UI never blocks.
   - Preserve `InitializeAsync` single-flight semantics (lock around initialization task; failed init retried) and
     in-memory/test temp dir operation.
2. **T3.1.2 Exact schema (ADR-0001)**
   - `library_folders(id INTEGER PRIMARY KEY AUTOINCREMENT, path TEXT UNIQUE NOT NULL, media_type INTEGER NOT NULL)`
   - `media_records(path TEXT PRIMARY KEY, title, media_type INTEGER, date_added INTEGER, duration_ticks INTEGER,
     year INTEGER, artist TEXT, album TEXT, album_artist TEXT, composers TEXT, genre TEXT, track_number INTEGER,
     bitrate INTEGER, subtitle TEXT, producers TEXT, writers TEXT, width INTEGER, height INTEGER, video_bitrate INTEGER)`
   - `playback_progress(location TEXT PRIMARY KEY, position_ticks INTEGER NOT NULL)`
   - `recent_entries(id TEXT PRIMARY KEY, kind INTEGER NOT NULL, source_id TEXT NOT NULL, title TEXT NOT NULL,
     subtitle TEXT, token TEXT, last_played INTEGER NOT NULL)`
   - durable: `playlists(id TEXT PRIMARY KEY, display_name TEXT NOT NULL, last_updated INTEGER NOT NULL)` +
     `playlist_items(id INTEGER PRIMARY KEY AUTOINCREMENT, playlist_id TEXT NOT NULL REFERENCES playlists(id)
     ON DELETE CASCADE, path TEXT NOT NULL, sort_order INTEGER NOT NULL)`
   - Add any indexes present in upstream source (audit `Schema.cs` fully; reproduce every `CREATE INDEX`/trigger).
   - `PRAGMA user_version`: durable schema version 1; future durable migrations must be sequential ALTER/table-copy
     (never DROP); newer version → log warning, leave durable tables untouched.
3. **T3.1.3 Replaceable cache tables & drift handling**
   - Reproduce `EnsureReplaceableTable` logic: compare actual columns vs expected column list; if drift → DROP then
     CREATE; durable tables only `CREATE TABLE IF NOT EXISTS`. Keep exact table/column order for drift check.
4. **T3.1.4 Corruption recovery & legacy migration**
   - Detect SQLite errors 11 (`SQLITE_CORRUPT`) / 26 (`SQLITE_NOTADB`) only; attempt read-only playlist salvage
     (exact salvaging rules from `Schema.cs`), quarantine DB to `screenbox.db.corrupt` (including WAL/SHM sidecars —
     inspect deletion/rename rules), recreate schema, restore salvaged playlists, else import legacy JSON playlists
     from `Playlists/*.json` (`PlaylistRecordDto`/`RawMediaRecordDto`), then remove legacy artifacts
     (`TryDeleteLegacyMigrationArtifacts` exact rules). Transient lock/IO errors must never wipe DB.
5. **T3.1.5 Tests** — port `DatabaseServiceTests` and `LegacyMigrationTests`; add fault-injection corruption test
   (corrupt bytes / wrong header + valid playlists salvage), WAL recovery, concurrent init test, rollback tests,
   schema golden snapshot test.

### Rust deliverables
- `crates/screenbox-db/src/{lib,schema,init,recovery,migrate_legacy,error}.rs`; trait definitions in
  `screenbox-core` (or db crate interface re-exported per architecture decision), tests.

### Verification gate
- Ported DB tests + new corruption/rollback tests pass (`cargo test -p screenbox-db`).
- Generated schema SQL diff against upstream `Schema.cs` constants is empty (dump `sqlite_master`).
- `PRAGMA user_version` = 1 for fresh DB; durable playlists survive schema drift in a cache table; corrupt DB
  quarantines and salvages playlists.

### Handoff & context updates
- `context/persistence.md`: full schema, pragmas, migration/recovery rules, template for future tables.
- `context/batch-log.md`: P3-B1 entry.
- `handoff/CURRENT.md`: promote P3-B2.

---

## P3-B2 — DTOs & library cache queries

- **Depends on:** P3-B1 (models/DTOs from P1-B1)
- **Source map:** `DatabaseService.LibraryCache.cs`, `RawMediaRecordDto.cs`, `MusicCacheRecordDto.cs`,
  `VideoCacheRecordDto.cs`, `RawCacheLoadResultDto.cs`, `PlaylistRecordDto.cs`, `RecentEntryDto.cs`,
  `MediaPlaybackProgress.cs`, `SqlParameterDto.cs`, `CoreJsonContext.cs`.

### Tasks
1. **T3.2.1 Library cache read/write APIs**
   - Port `SaveMusicCacheAsync(folderPaths, records)`, `SaveVideoCacheAsync(folderPaths, records)`,
     `LoadLibraryCacheAsync(mediaType)`: full-type row replacement for library rows per ADR-0001; replace
     `library_folders` for that media type; handle `music` vs `videos` mapping to `media_type` integers; transactions.
   - Exact SQL semantics: upsert/patch behavior for `media_records` (inspect source: partial metadata update paths,
     fields updated on refresh, how missing/null fields merge with existing rows), `date_added` handling, duration
     ticks, arrays (artists/composers/genres maybe joined strings? inspect SQL and DTO mapping — record exact
     encoding in `context/persistence.md`).
2. **T3.2.2 DTO <-> model conversions** — implement serde-compatible DTO conversions and the SQL parameter mapping
   (SqlParameterDto equivalent); fit with `RawCacheLoadResultDto` (distinguish fresh vs stale/missing records).
3. **T3.2.3 JSON serialization tests** — port `Serialization/JsonSerializationTests.cs`; legacy playlist JSON
   fixtures; ensure `serde_json` rejects/accepts same cases as `System.Text.Json` source-gen context (property
   names, null handling).
4. **T3.2.4 Tests** — port relevant cache tests from `DatabaseServiceTests`; add round-trip tests for music/video
   cache with full field coverage, folder replacement, repeated refresh idempotence.

### Rust deliverables
- `crates/screenbox-db/src/{cache,library_folders}.rs`, DTO conversion modules, JSON golden fixtures.

### Verification gate
- Round-trip tests for every field of music/video cache rows pass; folder replacement tests pass; legacy JSON
  fixture tests pass; query plans/benchmark for loading 10k records logged.

### Handoff & context updates
- `context/persistence.md`: exact row replacement SQL, multi-value encoding (artists/genres/etc.), date/time units.
- `context/batch-log.md`: P3-B2 entry.
- `handoff/CURRENT.md`: promote P3-B3.

---

## P3-B3 — Settings storage & contexts

- **Depends on:** P1-B2, P3-B1 (or can start once P1-B2 is done; store independent of SQLite)
- **Source map:** `Screenbox.Core/Services/{ISettingsStorage.cs, SettingsStorage.cs}`,
  `Screenbox.Core/Contexts/Settings/{SettingsContextBase, GeneralSettingsContext, LibrarySettingsContext,
  PlaybackSettingsContext, PlayerSettingsContext}.cs`, `Messages/SettingChangedMessage.cs`,
  `Screenbox.Core.Tests/Contexts/SettingsContextTests.cs`, `Screenbox.Core.Tests/Helpers/MemorySettingsStorage.cs`,
  `Screenbox/Pages/SettingsPage.xaml` (which settings are advanced/relaunch-required).

### Tasks
1. **T3.3.1 Portable settings store**
   - JSON key-value store at `$XDG_CONFIG_HOME/screenbox/settings.json` (atomic temp+rename write, debounced flush
     or write-through with fsync policy, corruption fallback to defaults + backup `.corrupt`); typed get/set with
     exact upstream keys; test implementation `MemorySettingsStorage`.
   - Storage value types: ints/doubles/bools/strings. Enums stored as their upstream storage representation
     (inspect `SettingsContextBase.Get/Set` serialization: e.g. `ElementTheme`, `MediaPlaybackAutoRepeatMode`,
     `PlayerAutoResizeOption`, `VideoUpscaleOption`, `PlaybackActionKind`, `SongSortOrder`, `AlbumSortOrder` —
     reproduce on-disk values or map via explicit enum<->int/string conversion; record exact mapping).
2. **T3.3.2 Port all 4 settings contexts with exact keys/defaults**
   - General: `General/Theme` (default), `General/Language` (""), `General/ShowRecent` (true),
     `General/EnqueueAllInFolder` (false), `Advanced/MultipleInstances` (false).
   - Library: `Libraries/UseIndexer` (true), `Libraries/SearchRemovableStorage` (true),
     `Values/Songs/SortOrder` (Title), `Values/Albums/SortOrder` (Title).
   - Playback: `Values/Volume` (100), `Values/MaxVolume` (100), `Values/RepeatMode` (None),
     `Values/SubtitleLanguage` (""), `Privacy/PersistPlaybackPosition` (true),
     `General/RestorePlaybackPosition` (false).
   - Player: `Player/AutoResize` (Never), `Player/ShowControls` (true), `Player/ControlsHideDelay` (3),
     `Player/ShowChapters` (true), `Values/ShowRemainingTime` (false), `Player/RewindStep` (5),
     `Player/FastForwardStep` (5), `General/FrameCaptureFolderToken` (""), gesture keys
     (`Player/Gesture/{Tap,SwipeUp,SwipeDown,SwipeLeft,SwipeRight,SlideVertical,SlideHorizontal,PressAndHold}`)
     with defaults (desktop vs Xbox defaults — Linux = desktop path), `Player/Lively/Path` (""),
     `Advanced/IsEnabled` (false), `Advanced/VideoUpscale` (Linear), `Values/GlobalArguments` ("").
   - Emit typed `SettingChanged` messages (`SettingChangedMessage<TContext,TValue>` map) on changes; contexts
     broadcast property changes to recipients.
   - Pending/relaunch-required flags: audit `SettingsPageViewModel`/`SettingsPage.xaml` for which changes require
     restart (e.g. multiple instances, global arguments, language?); encode as metadata on settings descriptors.
3. **T3.3.3 Optional Windows data migration** — importer for a copied `screenbox.db` and legacy settings (if a
   practical mapping exists; at minimum keep DB schema compatible with upstream so users can copy `screenbox.db`).
   Document path mapping caveat (Windows paths not resolvable on Linux) — mark as best-effort.
4. **T3.3.4 Tests** — port `SettingsContextTests`; exhaustive key/default table test generated from a single
   descriptor list; change-notification tests; persistence round-trip + corruption test.

### Rust deliverables
- `crates/screenbox-core/src/settings/{store,contexts,descriptors}.rs`, `screenbox-core::messages::setting`.
- `crates/screenbox-db` untouched by settings (file-backed store in core/media).

### Verification gate
- Key/default parity table test lists every key (count recorded) and matches upstream source lines.
- Ported `SettingsContextTests` pass; restart-required metadata verified against SettingsPage source.
- File store handles concurrent writes atomically; corruption test restores defaults and quarantines file.

### Handoff & context updates
- `context/persistence.md`: full settings key table (key, type, default, relaunch flag, source line).
- `context/batch-log.md`: P3-B3 entry.
- `handoff/CURRENT.md`: promote P3-B4.

---

## P3-B4 — Playlists, recent & playback progress services

- **Depends on:** P3-B2 (and P3-B3 for progress settings)
- **Source map:** `DatabaseService.Playlists.cs`, `DatabaseService.Recent.cs`, `DatabaseService.PlaybackProgress.cs`,
  `Screenbox.Core/Services/{IPlaylistService.cs, PlaylistService.cs, IPlaybackProgressTracker.cs,
  PlaybackProgressTracker.cs}`, `Models/{PlaylistRecordDto, RecentEntryDto, MediaPlaybackProgress,
  PlaylistThumbnailItem}.cs`, `Screenbox.Core.Tests/Services/{PlaylistServiceTests,
  PlaylistThumbnailServiceTests}.cs`, `Screenbox.Core.Tests/Database/DatabaseServiceTests.cs` (playlist/recent cases).

### Tasks
1. **T3.4.1 Playlist CRUD persistence**
   - `SavePlaylistAsync(PlaylistRecordDto)` (transactional replace playlist + ordered items; preserve IDs/order;
     handle new/existing), `LoadPlaylistAsync(id)` (JOIN media_records to refresh metadata: inspect
     `SelectPlaylistItemsWithMetadataSql` exact merging of stored snapshot vs cached media_record), `ListPlaylistsAsync`
     (with item counts/first metadata? inspect), `DeletePlaylistAsync` (cascade + thumbnail cleanup hook).
   - `PlaylistService`: `SavePlaylistAsync`, `DeletePlaylistAsync`, `AddToPlaylistAsync(playlistId, items)`,
     `ExportPlaylistItemsAsync(items, file)` (M3U8 export format — port exact header/extinf/rules from source).
2. **T3.4.2 Recent persistence**
   - `LoadRecentEntriesAsync(maxEntries=100)`: LEFT JOIN `recent_entries` → `media_records` on
     `kind = @singleKind AND mr.path = re.source_id`, preserve ordering `last_played DESC`; exact columns/order.
   - `UpsertRecentEntryAsync(entry, replaceEntryId, maxEntries)`: transaction upsert + optional delete replaced id
     + prune beyond 100; `DeleteRecentEntryAsync`, `ClearRecentEntriesAsync`.
   - `RecentEntryDto` <-> `IRecentItem` hydration hooks are P5-B2.
3. **T3.4.3 Playback progress tracker**
   - `ReplacePlaybackProgressAsync(snapshot)` and `LoadPlaybackProgressAsync` (table full replacement in txn);
     `PlaybackProgressTracker`: in-memory map location→position, `UpdateProgress`, `RemovePosition`, `ClearAll`,
     `SaveToDiskAsync`, `LoadFromDiskAsync`, honors `PersistPlaybackPosition` setting (do not update/persist when
     disabled; clear when setting turns off? audit source), throttled/debounced persistence, save on app suspend
     (P1-B3 lifecycle hook), position validity rules (minimum/max threshold, near-end clearing — inspect source).
4. **T3.4.4 Tests** — port `PlaylistServiceTests` + DB playlist/recent/progress tests; add concurrency tests
   (parallel upserts), pruning order, replace-id atomicity, export M3U8 golden file.

### Rust deliverables
- `crates/screenbox-db/src/{playlists,recent,progress}.rs`,
  `crates/screenbox-media/src/services/{playlist,progress_tracker,export}.rs` (crate placement per architecture
  dependency decision; service traits remain in core).

### Verification gate
- All ported tests pass; playlist export golden matches; recent pruning keeps exactly 100 newest; replace-entry
  transaction atomic under injected failure; progress flush on simulated suspend.

### Handoff & context updates
- `context/persistence.md`: playlist/recent/progress SQL + semantics, export format.
- `context/batch-log.md`: P3-B4 entry.
- `handoff/CURRENT.md`: promote P3-B5.

---

## P3-B5 — Search service & index

- **Depends on:** P2-B5, P3-B2 (and P3-B3/B4 data models)
- **Source map:** `Screenbox.Core/Services/{ISearchService.cs, SearchService.cs (131 lines)}`,
  `Models/{SearchResult.cs, SearchSuggestion.cs}`, `Enums/SearchSuggestionType.cs`,
  `ViewModels/{SearchResultPageViewModel.cs, *SearchResultPageViewModel.cs}` (query construction expectations),
  `Screenbox.Core.Tests` search-related cases (audit).

### Tasks
1. **T3.5.1 Port search model & API** — read `SearchService.cs` fully; reproduce query semantics: input text
   normalization/trim, case-insensitive matching, which fields are searched (Title/Artist/Album/Genre?) for music
   songs/albums/artists/videos/playlists, prefix/substring/word rules, grouping and `SeeAll` thresholds, suggestion
   generation (`SearchSuggestionType`: Song/Artist/Album/Playlist/Video/History? verify enum).
2. **T3.5.2 Index/data structures** — operate over library snapshot containers (`MusicLibrary`, `VideosLibrary`,
   playlists) — decide live-filter vs prebuilt lowercase key index based on measured speed; keep correctness first,
   then optimize to budget (50k songs search < 16 ms in test bench). Zero allocations in hot filter loops where
   practical (reusable buffers, `eq_ignore_ascii_case`/Unicode lowercase handling notes).
3. **T3.5.3 Tests** — unit tests covering matching rules, unicode/diacritics behavior (match upstream: likely
   `StringComparison` culture/invariant — inspect source and document), empty query, no results, result caps,
   suggestions ordering/dedup; benchmark on synthetic 50k library.

### Rust deliverables
- `crates/screenbox-media/src/search.rs` (or `screenbox-core::search` if pure data), tests + bench.

### Verification gate
- Search behavior tests green; benchmark meets budget; memory overhead for 50k index recorded in perf context.

### Handoff & context updates
- `context/batch-log.md`: P3-B5 entry (matching semantics documented).
- `handoff/phase-03.md`: phase complete; `handoff/CURRENT.md`: promote P4-B1.

### End Note
- Move to the next phase when phase 3 is compeleted. You don't need to ask to move to nth phase.
