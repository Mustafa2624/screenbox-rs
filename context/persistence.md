# Context — Persistence, Settings, Playlists, Recent & Progress

## 1. SQLite database (verified from `Screenbox.Core/Services/DatabaseService.Schema.cs`)

- File: `screenbox.db` (folder injectable for tests; target dev path `$XDG_DATA_HOME/screenbox/screenbox.db`;
  Windows upstream default `ApplicationData.Current.LocalFolder.Path` — `DatabaseService.cs:21`).
- Pragma/setup: `PRAGMA journal_mode=WAL` (`Schema.cs:76,107`), `PRAGMA foreign_keys=OFF` during migration then `ON`
  (`:77,92,108,132`), busy `DefaultTimeout = 5` s (`:55`), `PRAGMA user_version = 1` (`CurrentDurableSchemaVersion`,
  `:15,118,171`). If `user_version > CURRENT` → warn and leave durable tables untouched (`:173–178`); `< CURRENT` →
  durable migration path.
- **ADR-0001 boundaries:** cache tables are rebuildable (schema drift → drop/recreate that table); durable tables are
  only `CREATE TABLE IF NOT EXISTS` and must never be dropped by cache maintenance.
- Schema (exact columns, `Schema.cs:630–700`):
  - `library_folders` (cache): `id INTEGER PRIMARY KEY AUTOINCREMENT`, `path TEXT UNIQUE NOT NULL`,
    `media_type INTEGER NOT NULL`.
  - `media_records` (cache): `path TEXT PRIMARY KEY`, `title TEXT`, `media_type INTEGER`, `date_added INTEGER`,
    `duration_ticks INTEGER`, `year INTEGER`, `artist TEXT`, `album TEXT`, `album_artist TEXT`, `composers TEXT`,
    `genre TEXT`, `track_number INTEGER`, `bitrate INTEGER`, `subtitle TEXT`, `producers TEXT`, `writers TEXT`,
    `width INTEGER`, `height INTEGER`, `video_bitrate INTEGER`. (Multi-value fields are TEXT — exact encoding TBD
    P3-B2 from `LibraryCache.cs`.)
  - `playback_progress` (cache): `location TEXT PRIMARY KEY`, `position_ticks INTEGER NOT NULL`.
  - `recent_entries` (cache): `id TEXT PRIMARY KEY`, `kind INTEGER NOT NULL`, `source_id TEXT NOT NULL`,
    `title TEXT NOT NULL`, `subtitle TEXT`, `token TEXT`, `last_played INTEGER NOT NULL`. (Window/iterable table —
    rebuildable cache per ADR-0001; no durable guarantee required.)
  - `playlists` (durable): `id TEXT PRIMARY KEY`, `display_name TEXT NOT NULL`, `last_updated INTEGER NOT NULL`.
  - `playlist_items` (durable): `id INTEGER PRIMARY KEY AUTOINCREMENT`, `playlist_id TEXT NOT NULL REFERENCES
    playlists(id) ON DELETE CASCADE`, `path TEXT NOT NULL`, `sort_order INTEGER NOT NULL`.
  - No `CREATE INDEX`/trigger statements were found in `Schema.cs` at P0-B1 (only the UNIQUE constraint); re-confirm
    in P3-B1 when diffing `sqlite_master`.
- **Corruption recovery:** detect SQLite error codes 11 (`SQLITE_CORRUPT`) / 26 (`SQLITE_NOTADB`)
  (`Schema.cs:64` log message); change? salvage durable playlist rows from corrupt DB (`Schema.cs:251,300,320`), move
  DB to `screenbox.db.corrupt` (`:18,601–609`, timestamped `.corrupt.<utc ticks>` fallback if move/overwrite fails),
  recreate schema, restore salvaged playlists; else import legacy JSON `Playlists/*.json` (`:479`
  `PlaylistRecordDto` deserialization), then cleanup legacy artifacts. Transient lock/IO errors must never wipe DB.
  Exact salvage query/eligibility rules **TBD P3-B1** (read `Schema.cs` lines 180–625).
- **Replaceable-table drift:** `EnsureReplaceableTable` compares actual columns vs expected list and drops/recreates on
  mismatch — reproduce column order exactly (**TBD P3-B1** exact implementation).

## 2. Settings contexts & keys (verified from `Screenbox.Core/Contexts/Settings/*.cs`)

Storage: `ISettingsStorage` (`SettingsStorage.cs` wrapper); upstream Windows stores settings in UWP `ApplicationData`
local settings. Target: atomic JSON key-value file `$XDG_CONFIG_HOME/screenbox/settings.json` + `MemorySettingsStorage`
for tests (P3-B3). **Exact enum storage representation must be audited in P3-B3** (`SettingsContextBase.Get/Set`).

| Context | Key | Type | Default | Source |
|---|---|---|---|---|
| General | `General/Theme` | `ElementTheme` | `Default` (system) | GeneralSettingsContext.cs:12,19 |
| General | `General/Language` | string | `""` (system) | :13,25 |
| General | `General/ShowRecent` | bool | `true` | :14,31 |
| General | `General/EnqueueAllInFolder` | bool (`EnqueueAllFilesInFolder`) | `false` | :15,37 |
| General | `Advanced/MultipleInstances` | bool | `false` | :16,43 |
| Library | `Libraries/UseIndexer` | bool | `true` | LibrarySettingsContext.cs:12,19 |
| Library | `Libraries/SearchRemovableStorage` | bool | `true` | :13,25 |
| Library | `Values/Songs/SortOrder` | `SongSortOrder` | `Title` | :14,31 |
| Library | `Values/Albums/SortOrder` | `AlbumSortOrder` | `Title` | :15,37 |
| Playback | `Values/Volume` | int | `100` | PlaybackSettingsContext.cs:12,21 |
| Playback | `Values/MaxVolume` | int | `100` | :13,27 |
| Playback | `Values/RepeatMode` | `MediaPlaybackAutoRepeatMode` | `None` | :14,33 |
| Playback | `Values/SubtitleLanguage` | string | `""` | :15,39 |
| Playback | `Privacy/PersistPlaybackPosition` | bool | `true` | :16,45 |
| Playback | `General/RestorePlaybackPosition` | bool | `false` | :17,51 |
| Player | `Player/AutoResize` | `PlayerAutoResizeOption` | `Never` | PlayerSettingsContext.cs:15,40 |
| Player | `Player/ShowControls` | bool | `true` | :16,46 |
| Player | `Player/ControlsHideDelay` | int (seconds) | `3` | :17,52 |
| Player | `Player/ShowChapters` | bool | `true` | :18,58 |
| Player | `Values/ShowRemainingTime` | bool | `false` | :19,64 |
| Player | `Player/RewindStep` | int (s) | `5` | :20,70 |
| Player | `Player/FastForwardStep` | int (s) | `5` | :21,76 |
| Player | `General/FrameCaptureFolderToken` | string | `""` | :22,82 |
| Player | `Player/Gesture/Tap` | `PlaybackActionKind` | desktop `PlayPause`, Xbox `None` | :23,88 |
| Player | `Player/Gesture/SwipeUp` | `PlaybackActionKind` | desktop `IncreaseVolume`, Xbox `None` | :24,94 |
| Player | `Player/Gesture/SwipeDown` | `PlaybackActionKind` | desktop `DecreaseVolume`, Xbox `None` | :25,100 |
| Player | `Player/Gesture/SwipeLeft` | `PlaybackActionKind` | desktop `Rewind`, Xbox `None` | :26,106 |
| Player | `Player/Gesture/SwipeRight` | `PlaybackActionKind` | desktop `FastForward`, Xbox `None` | :27,112 |
| Player | `Player/Gesture/SlideVertical` | bool | `!IsXbox` (true on desktop) | :28,118 |
| Player | `Player/Gesture/SlideHorizontal` | bool | `!IsXbox` (true) | :29,124 |
| Player | `Player/Gesture/PressAndHold` | bool | `!IsXbox` (true) | :30,130 |
| Player | `Player/Lively/Path` | string | `""` | :31,136 |
| Player | `Advanced/IsEnabled` | bool | `false` | :32,142 |
| Player | `Advanced/VideoUpscale` | `VideoUpscaleOption` | `Linear` | :33,148 |
| Player | `Values/GlobalArguments` | string | `""` | :34,154 |

Notes: Linux uses desktop gesture defaults (`IsXbox == false`). Target "Lively Path" semantics decided in ADR-R7
(visualizer/background provider path). Relaunch-required settings and exact UI mapping: **TBD P3-B3/P7-B9** (audit
`SettingsPage.xaml` / `SettingsPageViewModel.cs`). Changes broadcast `SettingChangedMessage` and property changed
recipients.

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

- Durable playlist schema version 1; future migrations sequential (never drop durable tables). Save/load queries, JOIN
  with `media_records` refresh, M3U8 export format, recent upsert/`replacedEntryId`/prune 100, and progress
  full-replacement/debounce/near-end rules are **TBD P3-B2/P3-B4** (read `DatabaseService.{Playlists,Recent,
  PlaybackProgress,LibraryCache}.cs`, `PlaylistService.cs`, `PlaybackProgressTracker.cs`).
- `recent_entries` query joins on `kind = @singleKind AND mr.path = re.source_id` ordered `last_played DESC` with max
  100 (from deep audit; exact column list **TBD P3-B4**).
- Recent entry dedupe key = `QueueOrigin.GetEntryId()`: `"{kind as int}|{NormalizeLocation(sourceId or title)}"`,
  where the key is `SourceId` when non-empty else `Title` (a loose multi-file collection has no path). Resolved in
  P1-B1 from `QueueOrigin.cs` and verified in `models/queue.rs`: `NormalizeLocation` returns `""` for empty,
  lowercases everything **except** an absolute URI whose scheme is not `file` (e.g. `https://Example.com/Track` keeps
  its case), and treats Windows drive forms (`C:\x`, `C:/x`, `C|/x`) as file paths (lowercased). The kind prefix is
  why `RecentItemKind`'s discriminants are pinned (`0|` SingleMedia, `1|` MediaCollection, `2|` Playlist, `3|` Album,
  `4|` Artist). Timestamps in `recent_entries` use `UtcTicks`; `subtitle`/`token` are nullable (`Option<String>`).
- Legacy Windows JSON playlists (`Playlists/*.json`, `PlaylistRecordDto`) are importable after corruption recovery
  (`Schema.cs:479`).

## 5. Linux path layout (target, ADR-R5)

| Purpose | Path |
|---|---|
| DB | `$XDG_DATA_HOME/screenbox/screenbox.db` (default `~/.local/share/screenbox/`) |
| Settings | `$XDG_CONFIG_HOME/screenbox/settings.json` (`~/.config/screenbox/`) |
| Playlist collage cache | `$XDG_CACHE_HOME/screenbox/PlaylistThumbnails/` (`~/.cache/screenbox/`) |
| Frame capture default | `XDG_PICTURES_DIR` / `~/Pictures` (overridable via `General/FrameCaptureFolderToken` path value) |
| Network locations (if persisted separately) | decision in P8-B3 (prefer `$XDG_CONFIG_HOME/screenbox/network-locations.json`) |

WinRT storage tokens/MRU are replaced by path-based resolution (P2-B2); the `token` column stays in the schema for
compatibility but Linux never requires tokens to resolve files. Copying an upstream Windows `screenbox.db` is
best-effort: schema-compatible, but Windows absolute paths are not resolvable on Linux (documented migration caveat).
