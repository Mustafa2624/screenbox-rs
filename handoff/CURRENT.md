# CURRENT HANDOFF — Active Batch

**Updated:** 2026-12-17
**Project:** Screenbox → Linux (Rust) port, workspace `/home/zain/Projects/screenbox-rs`
**Reference source:** `/home/zain/Projects/screenbox` @ `e267e222` (GPL-3.0, read-only)
**Knowledge graph:** `/home/zain/Projects/screenbox/graphify-out/`
**Active batch:** **P3-B1 — SQLite database layer & recovery** (`IN_PROGRESS`)
**Plan:** `plan/phase-03-persistence-settings-search.md#p3-b1---sqlite-database-layer--recovery`
**Previous batches:** Phase 0 complete; Phase 1 complete (P1-B1…P1-B3); **Phase 2 complete** — P2-B1…P2-B5 DONE
(HEAD `0627d9d`, `P2-B5` helpers/grouping/gesture math); P3-B1 now active.

**Phase promotion (End Note):** Phase 2 is complete, so Phase 3 starts without asking. Dependencies are met:
P1-B3 (`DatabaseService` trait, `DatabaseError`, `Lifecycle`, `AppServices`), P1-B1 (`RawMediaRecordDto`,
`PlaylistRecordDto`, `RecentEntryDto`, `MediaPlaybackProgress`, `MusicCacheRecordDto`, `VideoCacheRecordDto`,
`RawCacheLoadResultDto`, `MediaPlaybackType`, `RecentItemKind`), P2-B5 (`helpers`).

---

## 1. What is being done

Implement `screenbox-db` as the real SQLite implementation of `screenbox_core::services::DatabaseService`:
schema creation, WAL, replaceable-cache drift handling, durable playlists (`PRAGMA user_version`), corruption
detection/salvage/quarantine, legacy JSON playlist import/cleanup, and the 15 trait methods. Upstream sources:

- `Screenbox.Core/Services/DatabaseService.cs` (71), `DatabaseService.Schema.cs` (697),
  `DatabaseService.LibraryCache.cs` (228), `DatabaseService.PlaybackProgress.cs` (56),
  `DatabaseService.Playlists.cs` (192), `DatabaseService.Recent.cs` (151), `IDatabaseService.cs` (67).
- Tests: `Screenbox.Core.Tests/Database/DatabaseServiceTests.cs` (16 tests), `LegacyMigrationTests.cs` (2).
- Local reference already read in full for P3-B1 (facts below and in `context/persistence.md` §1).

## 2. How it is being done

### Upstream facts already verified (from source)

- **Constants:** `CurrentDurableSchemaVersion = 1`, corrupt error codes 11/26, `CorruptBackupSuffix = ".corrupt"`,
  DB file `screenbox.db`, legacy folder `Playlists/`, legacy local files `songs.bin` and `videos.bin`.
- **Init single-flight:** `_initializationTask ??= InitializeCoreAsync()` under a lock; on failure the stored task is
  cleared so the next call retries (`EnsureInitializedAsync`). Every trait method awaits it first.
- **Open:** connection string `Data Source=<db>;Mode=ReadWriteCreate;DefaultTimeout=5`; `InitializeCoreAsync` sets
  `PRAGMA foreign_keys=ON` on every created connection (`CreateConnection`), and the schema pass uses
  `PRAGMA journal_mode=WAL`, `PRAGMA foreign_keys=OFF` inside a transaction, then `foreign_keys=ON` after commit.
- **Schema step order (exact):** transaction → `EnsureReplaceableTable` for `library_folders` (cols id, path,
  media_type), `media_records` (19 cols in order path, title, media_type, date_added, duration_ticks, year, artist,
  album, album_artist, composers, genre, track_number, bitrate, subtitle, producers, writers, width, height,
  video_bitrate), `playback_progress` (location, position_ticks), `recent_entries` (id, kind, source_id, title,
  subtitle, token, last_played) → `EnsureDurableSchema` (`CREATE TABLE IF NOT EXISTS` playlists + playlist_items;
  `user_version < 1` → set 1; `> 1` → log warning and leave untouched) → `TryImportLegacyPlaylistsAsync` →
  commit → `PRAGMA foreign_keys=ON` → if `migrationComplete`, `TryDeleteLegacyMigrationArtifacts`.
- **Replaceable drift:** `PRAGMA table_info(table)` → case-insensitive column-name set; missing table (0 columns) →
  create; set ≠ expected → `DROP TABLE IF EXISTS <table>` + create. No `CREATE INDEX`/triggers exist in any of the
  six `CREATE TABLE` statements (confirmed again in `Schema.cs:630–696`).
- **Corruption flow:** only `SqliteException` with code 11/26 enters recovery. `TrySalvagePlaylists(dbPath)` opens
  read-only (no pooling): reads `playlists` rows (skip null/whitespace/duplicate id; display_name blank → id;
  last_updated read as UTC ticks, out-of-range/unreadable → `UtcNow`; per-row cast errors skip the row), and if at
  least one playlist survived reads `playlist_items` (skip null/blank/unknown playlist_id; sort_order and row id
  default `i64::MAX`; per-row errors skip; order by sort_order then id) appending `{path}` items. Then
  `QuarantineCorruptDatabase`: move `screenbox.db` → `screenbox.db.corrupt` (overwrite), on IO failure →
  `screenbox.db.corrupt.<UtcTicks>` (no overwrite); delete `-wal` and `-shm` sidecars (ignore IO errors). Re-open a
  fresh DB, create all six tables directly (replaceable tables are NOT dropped first here), set `user_version = 1`,
  restore salvaged playlists (INSERT OR REPLACE playlist + items with sort_order = index) OR legacy-import if none;
  commit. Log messages as upstream.
- **Legacy import:** skipped (returns `true`) when `playlists` has rows or `Playlists/` is missing/empty; reads
  `*.json` in `Playlists/`, deserializes `PlaylistRecordDto` (our `serde_json` DTO, P1-B1); bad file / null / blank
  id sets `hasImportFailure` and is skipped; display_name blank → id; `last_updated == default` → `UtcNow`; replaces
  playlist and items (blank item paths are skipped, `sort_order = i`); returns `!hasImportFailure`.
  `TryDeleteLegacyMigrationArtifacts` deletes `songs.bin`/`videos.bin` and `Playlists/` recursively (errors logged).
- **Query semantics:** all 15 methods are straightforward SQL; exact statements already read:
  `LoadLibraryCacheAsync` selects folders by `media_type` and `media_records WHERE media_type = @mt` in the fixed
  19-column order; `SaveMusicCache`/`SaveVideoCache` do DELETE folders for type, `INSERT OR IGNORE` folders,
  DELETE records for type, then INSERT OR REPLACE each record in one transaction (music writes the 13 music
  columns, video the 12 video columns; the other columns become NULL); `ReplacePlaybackProgress` DELETE all +
  insert in a transaction; playlists `INSERT OR REPLACE` + DELETE items + insert items in a transaction;
  `ListPlaylists` orders by `last_updated DESC`; `ReadPlaylistItems` LEFT JOINs `media_records` on path, orders by
  `pi.sort_order, pi.id`, falls back to `Path.GetFileName(path)` (or path) when title is NULL; recent
  `LoadRecentEntries` LEFT JOINs `media_records` only for `kind = SingleMedia`, orders `last_played DESC LIMIT @max`,
  `UpsertRecentEntry` deletes `replaceEntryId` when different, upserts, prunes beyond `maxEntries` when > 0 (all in
  one transaction). `date_added` stores `DateAdded.UtcDateTime.Ticks` (not `UtcTicks` — DateTime kind is UTC),
  `last_played`/`last_updated` store `UtcTicks`.

### Planned implementation (tasks T3.1.1–T3.1.5)

- Add `rusqlite` (bundled) to the workspace `Cargo.toml` and `screenbox-db` only. `screenbox-db` keeps
  `#![forbid(unsafe_code)]` and depends only on `screenbox-core` among workspace crates.
- `crates/screenbox-db/src/{schema,init,recovery,migrate_legacy,error}.rs` + existing `cache.rs`, `playlists.rs`,
  `progress.rs`, `recent.rs`. Implement `DatabaseService` for a `SqliteDatabase` (path injectable, `open_in_memory`
  or temp-dir helper for tests). Trait is synchronous (`screenbox_core::services::DatabaseService`); blocking calls
  stay synchronous like the trait (callers on the blocking pool), matching P1-B3.
- Schema SQL string constants identical to upstream (`CREATE TABLE IF NOT EXISTS ...` with the original whitespace
  if practical — the gate diffs `sqlite_master` against upstream constants).
- Use `screenbox_core::models::dto` types as-is; map enum ints with `as_i32()`/`from_i32` helpers (inspect
  `screenbox-core::enums` for the existing conversion helpers before writing).
- Errors: map `rusqlite::Error` to `DatabaseError` (existing enum in `runtime::errors`); corruption detection via
  `rusqlite::ffi::ErrorCode` (`DatabaseCorrupt` = 11, `NotADatabase` = 26).
- Tests in `crates/screenbox-db/tests/database.rs` (port all 16 `DatabaseServiceTests` + 2 `LegacyMigrationTests`,
  plus corruption byte-flip, WAL recovery, concurrent init, rollback and schema golden snapshot).

### Verification gate

- `cargo test -p screenbox-db` green with the ported DB/legacy tests and the new corruption/rollback tests.
- Schema SQL diff against upstream `Schema.cs` constants empty (dump `sqlite_master`).
- `PRAGMA user_version` = 1 on a fresh DB; durable playlists survive drift in a cache table; corrupt DB quarantines
  and salvages playlists.
- `./scripts/ci.sh` CI PASSED, clippy `-D warnings`, rustdoc `-D warnings`, `check-deps.sh`, `cargo deny check`.

### Docs to update when done

- `context/persistence.md`: full schema, pragmas, drift/recovery/import rules, date units (`date_added` uses
  `UtcDateTime.Ticks`, `last_played`/`last_updated` use `UtcTicks`), schema golden.
- `context/batch-log.md`: P3-B1 entry; `handoff/phase-03.md` P3-B1 DONE; `handoff/CURRENT.md`: promote P3-B2;
  `BATCH_INDEX.md` and `plan/phase-03-persistence-settings-search.md` statuses.

### Practical commands & environment gotchas

```bash
cd /home/zain/Projects/screenbox-rs
cargo test -p screenbox-db
cargo test --workspace
cargo clippy --workspace --all-targets --all-features -- -D warnings
RUSTDOCFLAGS='-D warnings' cargo doc --workspace --no-deps
./scripts/check-deps.sh
cargo deny check
./scripts/ci.sh                           # full gate; --quick skips docs + release build
```

- `cargo fmt --all` after any `.rs` edit; CI starts with `cargo fmt --check`.
- Check `deny.toml` license allow-list before adding `rusqlite` (MIT); `cargo::unused_dependencies = "warn"` is
  active, add workspace deps only when used.
- Commit signing unavailable: write message to a file and `git -c commit.gpgsign=false commit -F <file>`.
- Root `tests/fixtures/` and `tests/e2e/out/` are git-ignored; tracked test data lives under
  `crates/.../tests/fixtures/`.
- Keep `tests/e2e/runner.py`, `tests/baselines/budgets.json`, and the `SBX_E2E` marker format untouched (P0-B4).
