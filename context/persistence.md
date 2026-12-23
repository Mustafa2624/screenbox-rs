> **Authority note (2026-12-23):** this file is durable reference knowledge. Active rules, contracts and
> acceptance are in `ui_plan/`. Batch references below (P6–P10) are historical; each maps through
> `ui_plan/COVERAGE-MAP.md`. Status or process claims are not instructions. Where this file conflicts with
> `ui_plan/`, `ui_plan/` wins.

# Context — Persistence, Settings, Playlists, Recent & Progress

## 1. SQLite database — implemented in P3-B1 (`crates/screenbox-db`)

**Files:** `crates/screenbox-db/src/{lib,schema,init,recovery,migrate_legacy,cache,playlists,progress,recent,error}.rs`,
tests in `crates/screenbox-db/tests/database.rs` (24 tests). Driver: `rusqlite 0.41` with `bundled` SQLite
(`libsqlite3-sys 0.39.1` → SQLite 3.54.1). `bundled` is deliberate: the on-disk format, `PRAGMA` behaviour and the
corruption error codes are then fixed by the crate instead of by whatever `libsqlite3` the host ships. `0.41` is the
minimum version because earlier `libsqlite3-sys` releases bundle SQLite affected by RUSTSEC-2026-0459.

### Connection & initialization

- File: `screenbox.db` in the database folder (upstream `DbFolderPath`; target
  `$XDG_DATA_HOME/screenbox/screenbox.db`). The folder is injectable (`SqliteDatabase::new(folder)`) and created on
  first initialize; every path is an opaque string to this layer, so the ported tests keep the upstream `C:\...`
  paths.
- One connection per operation, opened with `SQLITE_OPEN_READ_WRITE | CREATE`, `busy_timeout = 5 s` (upstream's
  connection-string `DefaultTimeout = 5`) and `PRAGMA foreign_keys=ON` (`connect` in `init.rs`). No pooling: the
  layer has no long-lived handle to invalidate, and the SQLite statement cache is off (`default-features = false`).
- `initialize` is **single-flight and retryable**: a `Mutex` guard runs the schema pass once; on success the latch is
  set, on failure it is left clear so the next call retries (upstream clears `_initializationTask` for the same
  reason — the transient-lock test depends on the retry succeeding). Every other method calls `initialize` first.
- Schema pass (`ensure_schema`): `PRAGMA journal_mode=WAL` → `PRAGMA foreign_keys=OFF` → one `IMMEDIATE` transaction
  containing the four cache tables, the durable tables + `user_version`, and the legacy import → commit →
  `PRAGMA foreign_keys=ON` → delete legacy artifacts when the import completed.
- `checkpoint()` = `PRAGMA wal_checkpoint(TRUNCATE)`, called by `Lifecycle::suspend` after the save tasks. The test
  asserts the `-wal` file is 0 bytes afterwards.

### Schema (verbatim in `schema.rs`; golden-diffed by the test)

| Table | Class | Columns |
|---|---|---|
| `library_folders` | cache | `id INTEGER PRIMARY KEY AUTOINCREMENT`, `path TEXT UNIQUE NOT NULL`, `media_type INTEGER NOT NULL` |
| `media_records` | cache | `path TEXT PRIMARY KEY`, `title TEXT`, `media_type INTEGER`, `date_added INTEGER`, `duration_ticks INTEGER`, `year INTEGER`, `artist TEXT`, `album TEXT`, `album_artist TEXT`, `composers TEXT`, `genre TEXT`, `track_number INTEGER`, `bitrate INTEGER`, `subtitle TEXT`, `producers TEXT`, `writers TEXT`, `width INTEGER`, `height INTEGER`, `video_bitrate INTEGER` |
| `playback_progress` | cache | `location TEXT PRIMARY KEY`, `position_ticks INTEGER NOT NULL` |
| `recent_entries` | cache | `id TEXT PRIMARY KEY`, `kind INTEGER NOT NULL`, `source_id TEXT NOT NULL`, `title TEXT NOT NULL`, `subtitle TEXT`, `token TEXT`, `last_played INTEGER NOT NULL` |
| `playlists` | durable | `id TEXT PRIMARY KEY`, `display_name TEXT NOT NULL`, `last_updated INTEGER NOT NULL` |
| `playlist_items` | durable | `id INTEGER PRIMARY KEY AUTOINCREMENT`, `playlist_id TEXT NOT NULL REFERENCES playlists(id) ON DELETE CASCADE`, `path TEXT NOT NULL`, `sort_order INTEGER NOT NULL` |

- **No indexes and no triggers** exist in the upstream schema; the golden test asserts `sqlite_master` holds exactly
  six tables and no non-implicit index/trigger. Adding an index is therefore a schema change to justify, not a free
  optimisation.
- `sqlite_master.sql` stores the statement as written except that SQLite drops `IF NOT EXISTS` and the trailing `;`.
  The golden test normalises those two things and then compares verbatim, so a column/type/constraint edit fails it.
- `PRAGMA user_version = 1` (`CURRENT_DURABLE_SCHEMA_VERSION`). `< 1` → set to 1; `> 1` → warn and leave durable
  tables alone (a newer build owns them). Future durable migrations go sequentially in `ensure_durable_schema` with
  `ALTER TABLE` / temp-table copy-and-rename — never `DROP`.

### Cache drift (`EnsureReplaceableTable`)

`PRAGMA table_info(table)` → set of lowercased column names. Empty set (missing table) → create. Set ≠ expected set
→ `DROP TABLE IF EXISTS` then create. It is a **set** comparison, so reordering is not drift but adding, removing or
renaming a column is. Durable tables only ever get `CREATE TABLE IF NOT EXISTS`, so an extra column on `playlists`
(e.g. `ALTER TABLE playlists ADD COLUMN notes TEXT`) is preserved — asserted for both `user_version` 0 and 2.

### Corruption recovery (`recovery.rs`)

- Triggered **only** by `ErrorCode::DatabaseCorrupt` (11) or `ErrorCode::NotADatabase` (26), and the check wraps the
  whole schema pass, not just the open: a truncated header can open fine and fail on the first `CREATE`. Every other
  failure (busy, read-only, disk full) propagates and leaves the file untouched — `SchemaError` separates
  `Corrupt` from `Other` for exactly this reason.
- **Salvage** (`try_salvage_playlists`): read-only connection, no busy timeout. Playlists: skip NULL/non-text/blank
  ids, keep the first duplicate, blank `display_name` → id, `last_updated` read as UTC ticks with out-of-range or
  wrong-typed values replaced by "now". Only if ≥ 1 playlist survived are `playlist_items` read: skip NULL/blank/
  unknown `playlist_id`, `sort_order`/row id default `i64::MAX`, sorted by `sort_order` then row id. A failed query
  keeps the rows read so far (the C# `while (reader.Read())` with the catch outside). One damaged row never aborts
  the salvage.
- **Quarantine**: `screenbox.db` → `screenbox.db.corrupt` (overwrite); if that rename fails,
  `screenbox.db.corrupt.<utc ticks>` without overwrite. If **both** fail the original file is left in place and the
  error propagates — the corrupt bytes are never deleted. `-wal`/`-shm` are then removed; a failure there is logged
  only.
- **Rebuild**: a brand-new file with all six tables created directly (no drift drop), `user_version = 1`, then the
  salvaged playlists restored (`INSERT OR REPLACE` + items with `sort_order = index`) or the legacy JSON imported
  when nothing was salvageable. Legacy artifacts are deleted only when the *import* path completed.
- Platform note: the Windows tests use `FileShare.None` for the transient-lock case and `FileAttributes.ReadOnly`
  for the backup-fallback case. On Linux an advisory `flock` is not what SQLite waits on and POSIX `rename` replaces
  a read-only file, so the port holds an `BEGIN EXCLUSIVE` transaction from another connection and blocks the backup
  path with a directory (or a read-only parent folder) respectively. Both adaptations are documented on the tests.

### Legacy JSON import (`migrate_legacy.rs`)

- Skipped (`Ok(true)`, i.e. cleanup may run) when `playlists` has any row — including one restored from salvage — or
  when `Playlists/` is missing or holds no `*.json`. This means a database that already has playlists still deletes
  the legacy folder, matching upstream.
- Files are matched case-insensitively on `.json` and sorted by name for deterministic order (upstream's
  `Directory.GetFiles` order is unspecified).
- Per file: read + `serde_json` deserialize into `PlaylistRecordDto` (PascalCase, enums as name or integer);
  a read/parse failure or blank `id` sets `has_import_failure` and skips that file. Display name blank → id;
  `LastUpdated == DateTimeOffset::MIN` → now; blank item paths are skipped but `sort_order` stays the original index
  (a gap, like upstream's `continue` in an indexed loop).
- Cleanup deletes `songs.bin`, `videos.bin` and `Playlists/` recursively; missing entries are fine, other errors are
  logged and swallowed.

### Query semantics (verified against the C#)

- **Cache writes** are whole-snapshot replacements per media type: DELETE that type's `library_folders` rows →
  `INSERT OR IGNORE` the new ones → DELETE that type's `media_records` → `INSERT OR REPLACE` each record, all in one
  transaction. Music writes 13 columns (the 7 video columns become NULL), video writes 12 (the music columns become
  NULL). Two records with the same path in one snapshot: last wins.
- **Time units:** `date_added` stores `DateAdded.UtcDateTime.Ticks` = `DateTimeOffset::utc_ticks` (offset dropped,
  instant kept); `last_played` and `last_updated` store `UtcTicks`; `duration_ticks`/`position_ticks` store
  `TimeSpan::ticks`.
- **`load_library_cache`** reads the fixed 19-column order, not `SELECT *`. Nullable text → `""`, integers → `0`,
  `media_type` → `Unknown` for NULL/unknown, `date_added` → `MIN`, duration → `ZERO`. An out-of-range tick count
  degrades to the default rather than failing the load (the cache is rebuildable).
- **Playlist load** LEFT JOINs `media_records` on path and orders by `sort_order, id`. A missing record falls back
  to `Path.GetFileName` (splitting on `/` **and** `\`), or the whole path when the file name is blank. This JOIN's
  column order differs from the cache read: `bitrate` is after the video text tags.
- **Recent load** LEFT JOINs only for `SingleMedia` (`re.kind = @singleKind AND mr.path = re.source_id`), orders
  `last_played DESC`, `LIMIT @max`. A joined record whose title is NULL falls back to the *entry's* title. Upsert
  deletes `replace_entry_id` only when it is non-empty and differs from the new id, then prunes beyond
  `max_entries` when that is `> 0` (0 means "do not prune", not "keep none").
- **Playlist delete** relies on the `ON DELETE CASCADE`, so `PRAGMA foreign_keys=ON` must be set on the connection
  doing the delete (it is, in `connect`); the test asserts no orphan `playlist_items` remain.

### Cache freshness and the DTO boundary (P3-B2)

`LibraryService.FetchMusicAsync`/`FetchVideosAsync` do not trust a cache just because rows exist. Upstream's
`AreLibraryPathsChanged(cachedFolderPaths, library)` compares the stored `library_folders` list with the configured
one: different **count** → stale; otherwise any cached path missing from the configured list → stale. The comparison
is `StringComparer.OrdinalIgnoreCase`. The port exposes that rule on the DTO it already returns, as
`RawCacheLoadResultDto::folder_paths_changed(&[String])` and `is_empty()`, so P5-B1 can call it without re-deriving
the semantics. Case folding is the same Unicode `to_lowercase` used by `LocationIndex`, with the same documented
divergence for a handful of non-ASCII characters.

`SqlParameter`/`SqlValue` are the port's replacement for `SqlParameterDto` (`string Name`, `object Value = DBNull`).
`screenbox-core` cannot name `rusqlite`, so `crates/screenbox-db/src/bind.rs` is the other half:

- `to_sqlite_value`/`from_sqlite_value` map the five `SqlValue` kinds onto SQLite's dynamic storage classes
  (`Null`, `Integer` for `i64`/`i32`/`u32`/`bool` as 0/1, `Real` for `f64`, `Text` as UTF-8, `Blob` for bytes);
- `bind_parameters` resolves each `@name` through `Statement::raw_bind_parameter`, which is SQLite's own parameter
  index (the equivalent of `cmd.Parameters.AddWithValue("@mt", …)`). A name the statement does not declare is
  `InvalidParameterName`, matching `Microsoft.Data.Sqlite`; a declared placeholder with no parameter stays `NULL`;
- `execute_with_parameters` is upstream's `ExecuteNonQuery(connection, sql, params SqlParameterDto[])`.

Every parameter bound through the binder must be bound that way before the statement runs — that is
`rusqlite`'s contract for `raw_execute`/`raw_query`. The layer's own queries use positional `?1` parameters, so
they do not mix the two styles.

### Cache load benchmark (10k rows, T3.2.4)

`cargo run --release -p screenbox-db --example cache_bench -- 10000` builds a real `screenbox.db` under the temp
directory, writes 10k music rows through `save_music_cache`, then times two `load_library_cache` calls. Recorded in
`context/performance.md` § "P3-B2 library cache load".

## 2. Settings storage & contexts (implemented in P3-B3, `crates/screenbox-core/src/settings` + `src/state/contexts.rs`)

Upstream stores settings in the UWP `ApplicationData.Current.LocalSettings` container — an `IPropertySet` keyed by
string, holding `bool`/`int`/`double`/`string` — through `ISettingsStorage` (`GetValue<T>` / `SetValue<T>`). On
Linux the same `SettingsStorage` contract is implemented by [`SettingsFile`] over
`$XDG_CONFIG_HOME/screenbox/settings.json` (`XdgDirs::settings()`); the test double upstream calls
`MemorySettingsStorage` is `screenbox_core::testing::MemorySettingsStorage`.

### Storage semantics (verified)

- **Typed read:** `GetValue<T>` returns the stored value only when it is a `T`, else the caller's default. The port
  keeps the stored value boxed (`dyn Any`) and downcasts, so a key written with another type reads as the default
  — this is what makes a hand-edited file safe.
- **Enum storage:** `Set<TEnum>` casts the enum to `int` (`(int)(object)value`) and calls `SetValue(key, int)`;
  `Get<TEnum>` reads an `int` and casts it back. The port stores `PersistedEnum::to_i32` and decodes with
  `from_i32`, falling back to the default when the integer is not a member (upstream's blind cast is undefined
  behaviour for an out-of-range value; the fallback is documented on `SettingsCache::get_enum`).
- **First write always writes and notifies.** `SettingsContextBase.SetCore`/`Set<TEnum>` look in the in-memory
  cache first: on a cache miss the write is always sent to storage and `PropertyChanged` + `PropertyChangedMessage<T>`
  + `SettingChangedMessage<TSelf, T>` are always raised, with the previous value read from storage (or the type's
  zero). Only a later write with an equal cached value is a no-op (`return false`).
- **`SettingChangedMessage<TContext, TValue>`** is typed by the context type, so a recipient registered for
  `SettingChangedMessage<PlayerSettingsContext, bool>` never sees a `GeneralSettingsContext` bool change. In the
  port the context type is a routing marker and the instance identity is the context's `ContextId`.
- **The enum/plain cache trap:** a key read through `get_enum` is cached as the enum, a key read through a plain
  getter as the primitive. A plain `i32` read after an enum read misses the cache (boxed type differs), which
  is upstream's `cached is T` behaviour and why enum keys must be read through enum accessors.

### JSON file (`crates/screenbox-core/src/settings/store.rs`)

- **Shape:** one flat JSON object `{ "<key>": <scalar> }`; keys are the upstream key strings verbatim. `bool` →
  JSON bool, `i32`/enums → JSON integer, `double` → JSON number (shortest round-trip, `f64` bit-exact),
  `String` → JSON string. A non-finite `double` is written as `null` (JSON has no NaN/Infinity) and reads back as
  the default.
- **Load:** a missing file is an empty store (all defaults), and opening does **not** create the file. Invalid
  JSON or a non-object document is **quarantined** to `settings.json.corrupt` (overwrite); if that rename fails,
  `settings.json.corrupt.<UtcTicks>` (no overwrite); if both fail the original is left and the store starts
  empty. A supported scalar under the wrong type for its key is kept and simply fails the caller's downcast;
  arrays, objects and `null` are dropped; an integer outside `i32` is kept as `i64` (reads as absent) without
  rejecting the rest of the file. One bad entry never discards the good ones.
- **Write:** always the whole map, atomically — temp file in the same directory (`<pid>` suffix), `fsync`, `rename`
  over the target, then a best-effort `fsync` of the directory. `SettingsStorage::set_stored` has no error return
  (as upstream's setter has none), so a failed write is logged and the value stays in the in-memory map; the next
  write persists the full map again. A crash leaves either the old file or the new one, never a truncated one.
- **Sharing:** each handle keeps its own in-memory map (loaded at `open`) and persists on every write; a second
  handle created later sees the file as of its open. This matches the UWP container-per-process model; the app
  opens one handle per process (`screenbox-app`).

### Descriptor table (`crates/screenbox-core/src/settings/descriptors.rs`)

`ALL_SETTINGS` is the one enumerable list of all **35** settings: key, C# property name, storage kind, default,
owning context, source file:line, and whether the key participates in the relaunch prompt. A test drives all
four contexts through every accessor and compares the keys written to the file with the table, so a key literal
typo fails rather than silently persisting a new key. The table is also the reference for a hand-written
settings file.

| Context | Key | Type | Default | Source |
|---|---|---|---|---|
| General | `General/Theme` | `ElementTheme` | `Default` (system) | GeneralSettingsContext.cs:12,19 |
| General | `General/Language` | string | `""` (system) | :13,25 |
| General | `General/ShowRecent` | bool | `true` | :14,31 |
| General | `General/EnqueueAllInFolder` | bool (`EnqueueAllFilesInFolder`) | `false` | :15,37 |
| General | `Advanced/MultipleInstances` | bool | `false` | :16,43 |
| Library | `Libraries/UseIndexer` | bool | `true` | LibrarySettingsContext.cs:12,19 |
| Library | `Libraries/SearchRemovableStorage` | bool | `true` | :13,25 |
| Library | `Values/Songs/SortOrder` | `SongSortOrder` | `Title` (0) | :14,31 |
| Library | `Values/Albums/SortOrder` | `AlbumSortOrder` | `Title` (0) | :15,37 |
| Playback | `Values/Volume` | int | `100` | PlaybackSettingsContext.cs:12,21 |
| Playback | `Values/MaxVolume` | int | `100` | :13,27 |
| Playback | `Values/RepeatMode` | `MediaPlaybackAutoRepeatMode` | `None` (0) | :14,33 |
| Playback | `Values/SubtitleLanguage` | string | `""` | :15,39 |
| Playback | `Privacy/PersistPlaybackPosition` | bool | `true` | :16,45 |
| Playback | `General/RestorePlaybackPosition` | bool | `false` | :17,51 |
| Player | `Player/AutoResize` | `PlayerAutoResizeOption` | `Never` (2) | PlayerSettingsContext.cs:15,40 |
| Player | `Player/ShowControls` | bool | `true` | :16,46 |
| Player | `Player/ControlsHideDelay` | int (seconds) | `3` | :17,52 |
| Player | `Player/ShowChapters` | bool | `true` | :18,58 |
| Player | `Values/ShowRemainingTime` | bool | `false` | :19,64 |
| Player | `Player/RewindStep` | int (s) | `5` | :20,70 |
| Player | `Player/FastForwardStep` | int (s) | `5` | :21,76 |
| Player | `General/FrameCaptureFolderToken` | string | `""` | :22,82 |
| Player | `Player/Gesture/Tap` | `PlaybackActionKind` | desktop `PlayPause` (1) | :23,88 |
| Player | `Player/Gesture/SwipeUp` | `PlaybackActionKind` | desktop `IncreaseVolume` (5) | :24,94 |
| Player | `Player/Gesture/SwipeDown` | `PlaybackActionKind` | desktop `DecreaseVolume` (4) | :25,100 |
| Player | `Player/Gesture/SwipeLeft` | `PlaybackActionKind` | desktop `Rewind` (2) | :26,106 |
| Player | `Player/Gesture/SwipeRight` | `PlaybackActionKind` | desktop `FastForward` (3) | :27,112 |
| Player | `Player/Gesture/SlideVertical` | bool | `true` (!IsXbox) | :28,118 |
| Player | `Player/Gesture/SlideHorizontal` | bool | `true` (!IsXbox) | :29,124 |
| Player | `Player/Gesture/PressAndHold` | bool | `true` (!IsXbox) | :30,130 |
| Player | `Player/Lively/Path` | string | `""` | :31,136 |
| Player | `Advanced/IsEnabled` | bool | `false` | :32,142 |
| Player | `Advanced/VideoUpscale` | `VideoUpscaleOption` | `Linear` (0) | :33,148 |
| Player | `Values/GlobalArguments` | string | `""` | :34,154 |

Notes: Linux uses desktop gesture defaults (`SystemInformation.IsXbox == false`). `Lively/Path` is a visualizer
background path (ADR-R7). The enum integer values are those above (`PersistedEnum`), so e.g. a stored
`"Player/AutoResize": 2` means `Never`.

### Relaunch prompt (`SettingsPageViewModel.CheckForRelaunch`, ported as `RelaunchSnapshot::relaunch_required`)

The settings page captures the four values that cannot change in a running process when it is constructed
(`_initialValues ??= …`, so the baseline survives later visits) and shows a relaunch banner when, compared with the
current values:

`IsRelaunchRequired = upscalingChanged || languageChanged || whenOn || whenOff || whenOnAndChanged`

where `upscalingChanged` = `Advanced/VideoUpscale` differs, `languageChanged` = `General/Language` differs,
`argsChanged` = `Values/GlobalArguments` differs, `modeChanged` = `Advanced/IsEnabled` differs, `hasArgs` =
current arguments non-empty; `whenOn = modeChanged && AdvancedMode && hasArgs`,
`whenOff = modeChanged && !AdvancedMode && ((!hasArgs && argsChanged) || hasArgs)`,
`whenOnAndChanged = AdvancedMode && argsChanged`.

The four keys that feed the rule are `ALL_SETTINGS` rows with `relaunch: true`: `General/Language`,
`Advanced/VideoUpscale`, `Advanced/IsEnabled`, `Values/GlobalArguments`. It is **value-dependent**, not a flag on a
key — enabling advanced mode with no arguments does not prompt, nor does disabling it with no arguments before or
after. `Advanced/MultipleInstances` does **not** prompt: the single-instance decision is made once in
`Program.Main` (via `AppInstance`), so it takes effect on the next ordinary launch without a banner. All other
settings apply live.

## 3. Playlist thumbnail cache (implemented in P2-B4)

- Constants (`PlaylistThumbnailService.cs:23–28`, ported in `screenbox_core::services::playlist_thumbnails`):
  `ThumbnailCollageSize = 400`, `MaxArtworkCount = 4`, `MaxScanCount = 32`, `BytesPerPixel = 4`,
  `JpegQuality = 0.85f`, `CacheFolderName = "PlaylistThumbnails"`. `MaxScanCount` is public because
  `PlaylistViewModel` reads it.
- Cache path: `$XDG_CACHE_HOME/screenbox/PlaylistThumbnails/<playlistId>.jpg`
  (`XdgDirs::playlist_thumbnails()`); the id is reduced to its last path component (`Path.GetFileName`), so a
  separator in the id cannot escape the directory. Blank/whitespace-only ids are rejected everywhere (read → `None`,
  build → `None`, delete → no-op).
- **Write** (`FilePlaylistThumbnailService::build_and_cache_thumbnail`): `create_dir_all` the cache folder, write
  `<last-component>.<pid>.<serial>.tmp` in the same directory, `rename` over `<id>.jpg`. The temp file is removed
  if either step fails; no `.tmp` survives a successful or failed write (asserted by the ported cache test). Two
  concurrent builds of one playlist resolve last-writer-wins; the view model already cancels superseded builds.
- **Read**: missing, empty (0-byte) or unreadable file → `None`. A corrupt non-empty cache file is still returned as
  bytes; the UI detects the decode failure, calls `delete_thumbnail`, and regenerates
  (`PlaylistViewModel.TryApplyThumbnailBytesAsync` → `ApplyThumbnailResult.Failed`).
- **Self-heal / delete**: an empty item list, no readable artwork, a failed collage decode, or a cancelled build
  before write deletes the existing entry and returns `None`. `delete_thumbnail` is a no-op for a missing file or a
  missing parent directory and logs-and-ignores any other error (never fails).
- **Not plain `ThumbnailCache`**: `ThumbnailCache` (`<cache>/Thumbnails/<fnv>-<size>.ext`) stays the opt-in cache for
  list thumbnails; collages use their own playlist-id-keyed folder because the name is the playlist id, not a hash,
  and the view model reads/deletes by id.
- **Selection** (exact rules in `context/architecture.md` § "Playlist collages & subtitle discovery"): scan
  `min(items.len(), 32)`; at most 4 artworks; group key (else `loc:<location>`) deduped case-insensitively and only
  recorded after a successful open; failed locations probed once. Every artwork is requested at 400 px from
  `MediaThumbnailService` and fitted to its slot with cover-fit (`max(w/pw, h/ph)`, centre crop).
- **Not persisted elsewhere**: no DB row, no settings key; deleting the cache directory only costs a re-render.


## 4. Playlists, recent & progress semantics

The SQL lives in `crates/screenbox-db/src/{playlists,recent,progress}.rs` and was implemented in P3-B1; P3-B4 verified
it line by line against `DatabaseService.{Playlists,Recent,PlaybackProgress}.cs`, added transaction/ordering/
concurrency tests, and ported the two services above it.

### Playlist persistence (`playlists.rs`)

- **Save** (`SavePlaylistAsync`) is one transaction: `INSERT OR REPLACE INTO playlists (id, display_name,
  last_updated)` → `DELETE FROM playlist_items WHERE playlist_id = ?1` → one `INSERT INTO playlist_items
  (playlist_id, path, sort_order)` per item with `sort_order = index`. Replacing a playlist therefore never leaves
  stale items, and an aborted save leaves the previous playlist and its items exactly as they were (covered by a
  `RAISE(ABORT)` trigger test).
- **Load** (`LoadPlaylistAsync`) reads the playlist row, then its items with the LEFT JOIN below. A missing id is
  `Ok(None)`, not an error.
- **List** (`ListPlaylistsAsync`) is `ORDER BY last_updated DESC`, then the items of each playlist in that order.
  There is no secondary sort key upstream, so ties are unspecified here too.
- **Delete** (`DeletePlaylistAsync`) is one `DELETE FROM playlists WHERE id = ?1`; `playlist_items` cascades through
  the foreign key, which is why `PRAGMA foreign_keys = ON` is set on every operational connection (P3-B1).
- **Item JOIN** (`SELECT_PLAYLIST_ITEMS_WITH_METADATA_SQL`): `playlist_items pi LEFT JOIN media_records mr ON
  mr.path = pi.path WHERE pi.playlist_id = ?1 ORDER BY pi.sort_order, pi.id`. The library row *refreshes* the stored
  snapshot, so a playlist opened after a rescan shows current tags. When there is no library row the fallback title
  is `Path.GetFileName(path)` (splitting on `/` **and** `\`), or the whole path when the file name is blank. This
  JOIN's column order differs from the cache read: `bitrate` comes after the video text tags.
- **Durable schema version 1**; future migrations are sequential and never drop `playlists`/`playlist_items`.

### Recent entries (`recent.rs`)

- **Load** (`LoadRecentEntriesAsync`, default 100) joins `recent_entries re LEFT JOIN media_records mr ON re.kind =
  ?1 AND mr.path = re.source_id` — the constant is `SingleMedia`, so a folder/playlist/album/artist entry never
  joins even when a media row shares its `source_id`. `ORDER BY re.last_played DESC LIMIT ?2`. A joined record whose
  title is NULL falls back to the *entry's* title.
- **Upsert** (`UpsertRecentEntryAsync`) is one transaction: delete `replace_entry_id` **only** when it is non-empty
  and differs from the new id (replacing an entry with itself would delete the row it is about to insert) → `INSERT
  OR REPLACE` the entry → prune `WHERE id NOT IN (SELECT id ... ORDER BY last_played DESC LIMIT ?max)` **when
  `max_entries > 0`**. Zero is the "do not prune" sentinel, not "keep none". All three steps roll back together.
- `delete_recent_entry` and `clear_recent_entries` are single statements. `RecentContext::MAX_RECENT_ITEMS = 100`
  is the value the coordinator (P5-B2) passes; the cap is enforced by the query, not the context.
- **Coordinator-side recent facts (P5-B2):** `RecentMediaCoordinator` is the single writer of `RecentContext`
  and delegates persistence to `DatabaseService`. It loads at most `MAX_RECENT_ITEMS = 100` rows with no unsaved
  state; hydration joins `media_records` only for single-media rows (using the record title when present, otherwise
  the entry title). Each recorded session upserts with `last_played = now()` and `media_record = None`; an entry's
  token is `origin.token` for container kinds and normally `None` for single media. Removal matches in-memory cards
  by `Arc` pointer identity and then deletes by entry id; clear empties both in-memory state and the table. A failed
  load logs and leaves state unchanged so a retry can succeed; a forced load uses a new generation so a superseded
  stale result is never applied. The SQL transaction rules (replace only when non-empty and different, prune only
  when `max_entries > 0`) remain as recorded above.
- **Dedupe key** = `QueueOrigin::entry_id()`: `"{kind as int}|{NormalizeLocation(source_id or title)}"` — `source_id`
  when non-empty, else `title` (a loose multi-file collection has no path). `NormalizeLocation` returns `""` for
  empty, lowercases everything **except** an absolute URI whose scheme is not `file` (`https://Example.com/Track`
  keeps its case), and treats Windows drive forms (`C:\x`, `C:/x`, `C|/x`) as file paths (lowercased). The kind
  prefix is why `RecentItemKind`'s discriminants are pinned (`0|` SingleMedia, `1|` MediaCollection, `2|` Playlist,
  `3|` Album, `4|` Artist). Timestamps use `UtcTicks`; `subtitle`/`token` are nullable (`Option<String>`).

### Playback progress (`progress.rs` + `services::PlaybackProgressTracker`)

- **Persistence is a whole-table replacement** (`ReplacePlaybackProgressAsync`): one transaction,
  `DELETE FROM playback_progress` then one `INSERT (location, position_ticks)` per snapshot row
  (`position_ticks = TimeSpan::ticks`). A location missing from the snapshot is gone on purpose. `load` is an
  unordered `SELECT location, position_ticks`; the caller builds the lookup.
- **The tracker is the only writer**, and it never reads a setting. `PersistPlaybackPosition` and
  `RestorePlaybackPosition` gate the *caller* (`SeekBarViewModel`, P4/P7):
  - `UpdateProgress` is skipped when `!PersistPlaybackPosition`, when there is no current item, when
    `NaturalDuration <= 1 min`, or when the tracker's `LastUpdated` is at most 3 s old (the throttle).
  - A position is recorded when `position > 30 s && position + 10 s < NaturalDuration`; otherwise a position `> 5 s`
    is *removed* (the near-end window — a finished item must not resume at the credits).
  - `RestoreLastPosition` runs only when `PersistPlaybackPosition`, only when the tracker has a positive position for
    the item, and seeks only when `RestorePlaybackPosition` is also on.
  - `SettingsPageViewModel.ClearPlaybackPositionHistoryAsync` is `ClearAll()` then `SaveToDiskAsync()`.
- **Capacity 64**, newest first. A new location is inserted at index 0 and, past 64, the entry at index 64 is
  removed. An update-cache hit moves the entry to the front; an update found by search changes the position in
  place (so the list is *not* a strict LRU — only a cache hit reorders). Two one-element caches keep the tick-rate
  path cheap: `_updateCache` (the entry the last update touched) and `_removeCache` (the location the last removal
  handled). `UpdateProgress` clears the remove cache; `ClearAll` clears both.
- **Persistence is explicit**: `save_to_disk` snapshots the list, releases the lock, then replaces the table;
  `load_from_disk` replaces the list and sets `LastUpdated` (that is what makes `is_loaded` true, which is how
  `SeekBarViewModel` tells "no saved position" from "not read yet"). Both swallow and log a database error — a
  failed load is a missing resume point, not a startup failure.
- **Suspend flush:** the tracker registers as a `SuspendingMessage` recipient, so `Lifecycle::suspend` saves it in
  step 3 — before the step-5 WAL checkpoint. The port's `MessageBus` is thread-confined and `Subscription` is
  `!Send`, so registration belongs to the UI-thread composition root (P7-B1) and the handler contributes a
  `SuspendingTask` that owns an `Arc` and may run on any thread; the tracker struct itself stores no subscription.
- **Load cap deviation:** upstream assigns `loaded.Capacity = Capacity`, which throws when the table has more than
  64 rows; the throw lands in the `catch`, so the tracker would silently stay unloaded. Only a foreign writer can
  exceed 64 rows, so the port truncates to the first 64 rows the query returns instead of losing the whole load.

### M3U8 export (`services::PlaylistService::export_playlist_items` + `format_m3u8`)

`StringBuilder` + `AppendLine` produce this (one trailing newline, `\n` on Linux):

```text
#EXTM3U
#EXTINF:<seconds>,<title>
<path>
```

- An item whose `Location` is blank/whitespace or exactly `about:blank` (ordinal) is skipped; the header is written
  once, before the loop, so an empty selection exports just `#EXTM3U\n`.
- `seconds` is `(int)Math.Round(Duration.TotalSeconds)` when the duration is positive — banker's rounding
  (`round_ties_even`: 2.5 s → 2, 3.5 s → 4) — and `-1` for zero or negative.
- `title` is `item.Name` verbatim; a comma is not escaped (upstream does not escape it either).
- `path` is `Uri.TryCreate(Location, Absolute).AbsoluteUri` when that succeeds, else the raw location. The port
  rewrites the two Windows forms .NET parses as file URIs — a rooted drive path → `file:///C:/a%20b.mp3`, a UNC path
  → `file://server/share/a.mp3` — with RFC 3986 path escaping; a POSIX path, a `file:`/`http(s):`/`rtsp:` URI and a
  forward-slash UNC spelling are written verbatim (re-serialising them would change text .NET also leaves alone).
- Bytes are UTF-8 **with no BOM** (`Encoding.UTF8.GetBytes`; `FileIO.WriteBytesAsync` writes no preamble), written
  with `std::fs::write` to the path the save picker produced.

### Playlist service (`services::playlist`)

`DefaultPlaylistService` holds only the two collaborators it calls (`Arc<dyn DatabaseService>` +
`Arc<dyn PlaylistThumbnailService>`); upstream's third dependency, `IQueueService`, exists only for the import.

- `save_playlist` / `load_playlist` / `list_playlists` pass straight through.
- `delete_playlist` deletes the DB row **first**, then the collage: a failed delete must not drop a picture that
  still has a playlist behind it.
- `add_to_playlist` checks the id first (`BlankPlaylistId` for empty/whitespace, upstream's `ArgumentException`),
  then returns `Ok(())` for an empty item list **before** loading — appending nothing to a missing playlist is not
  an error, which is upstream's order. A missing playlist is `PlaylistNotFound` (`InvalidOperationException`).
  Appended items are `RawMediaRecordDto::from_media` rows and `last_updated` becomes now. Upstream's `null`-item
  skip and `ArgumentNullException` for a null list are vacuous for `&[Arc<dyn MediaRecordSource>]`.
- **Import is deferred to P4-B6/P7-B5.** Upstream's `ImportPlaylistItemsAsync` is three lines delegating to
  `IQueueService.ParseQueueAsync(StorageFile)`, and neither `QueueService` nor `MediaViewModel` exists yet. The
  result is already reachable: `MediaSourceFactory::create` turns a `.m3u`/`.m3u8` path into an
  `M3uPlaylistMediaSource` whose `expand` returns the same `ExpandedMediaItem` list. No seam was invented here.

### Legacy Windows JSON playlists

`Playlists/*.json` (`PlaylistRecordDto`) are imported during corruption recovery (`Schema.cs:479`, ported in P3-B1)
and the golden fixture in `crates/screenbox-core/tests/fixtures/json/legacy-playlist.json` is the payload upstream's
own `JsonSerializationTests` produces.

## 5. Linux path layout (target, ADR-R5)

| Purpose | Path |
|---|---|
| DB | `$XDG_DATA_HOME/screenbox/screenbox.db` (default `~/.local/share/screenbox/`) |
| Settings | `$XDG_CONFIG_HOME/screenbox/settings.json` (`~/.config/screenbox/`) |
| Configured library folders | `$XDG_CONFIG_HOME/screenbox/library.json` (`{"music":[..],"videos":[..]}`; corrupt file quarantined as `library.json.corrupt`) |
| Playlist collage cache | `$XDG_CACHE_HOME/screenbox/PlaylistThumbnails/` (`~/.cache/screenbox/`) |
| Frame capture default | `XDG_PICTURES_DIR` / `~/Pictures` (overridable via `General/FrameCaptureFolderToken` path value) |
| Network locations (if persisted separately) | decision in P8-B3 (prefer `$XDG_CONFIG_HOME/screenbox/network-locations.json`) |

`library.json` is user configuration, not cache: the `library_folders` table stays the cache's copy of the folder
list and is replaced wholesale by `save_music_cache`/`save_video_cache` (ADR-0001, `context/architecture.md`
"Library scanning & library state").

WinRT storage tokens/MRU are replaced by path-based resolution (P2-B2); the `token` column stays in the schema for
compatibility but Linux never requires tokens to resolve files. Copying an upstream Windows `screenbox.db` is
best-effort: schema-compatible, but Windows absolute paths are not resolvable on Linux (documented migration caveat).
