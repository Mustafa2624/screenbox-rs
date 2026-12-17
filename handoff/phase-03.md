# Handoff Ledger — Phase 3: Persistence, Settings, Playlists, Recent & Search

Plan: `../plan/phase-03-persistence-settings-search.md` · Active handoff: `CURRENT.md`

| Batch | Name | Status | Completed |
|---|---|---|---|
| P3-B1 | SQLite database layer & recovery | DONE | 2026-12-17 |
| P3-B2 | DTOs & library cache queries | DONE | 2026-12-17 |
| P3-B3 | Settings storage & contexts | DONE | 2026-12-18 |
| P3-B4 | Playlists, recent & playback progress services | IN_PROGRESS | — |
| P3-B5 | Search service & index | PENDING | — |

---

## P3-B1 — SQLite database layer & recovery

- **Status:** DONE (2026-12-17) · **Plan:** ../plan/phase-03-persistence-settings-search.md#p3-b1---sqlite-database-layer--recovery

### What was done
Implemented `screenbox-db` on `rusqlite 0.41` (bundled SQLite, `default-features = false`) with the exact six-table
schema, WAL + `user_version = 1`, replaceable-cache drift handling, single-flight retryable initialization,
corruption detection/salvage/quarantine, legacy `Playlists/*.json` import/cleanup, and `SqliteDatabase` implementing
all 15 `DatabaseService` methods (`lib`, `schema`, `init`, `recovery`, `migrate_legacy`, `cache`, `playlists`,
`progress`, `recent`, `error`). Ported all 16 `DatabaseServiceTests` + 2 `LegacyMigrationTests` and added 6 extras
(schema golden, WAL checkpoint, rollback, concurrent init, legacy JSON contract) — 24 integration + 1 unit test.
Details and evidence are in `context/batch-log.md` P3-B1 and `context/persistence.md` §1.

### Deviations from the plan
- `rusqlite 0.41` (not `0.39`) because `cargo deny` flagged RUSTSEC-2026-0459 in bundled SQLite < 3.54.0.
- Two Linux test adaptations (user-approved): `BEGIN EXCLUSIVE` for the transient lock and a directory at
  `screenbox.db.corrupt` for the read-only-backup fallback.
- No connection pool (one connection per operation); sqlite_master drops `IF NOT EXISTS`/`;`, normalised in the
  golden diff.

### What should be done next
None — promote P3-B2 (active in `CURRENT.md`). P3-B2 builds fresh/stale DTO mapping and JSON fixtures on top of
`cache.rs`; `screenbox-app` still uses `MemoryDatabase` until P3-B4/P5-B1 wires `SqliteDatabase`.

---

## P3-B2 — DTOs & library cache queries

- **Status:** DONE (2026-12-17) · **Plan:** ../plan/phase-03-persistence-settings-search.md#p3-b2---dtos--library-cache-queries

### What was done
Added `crates/screenbox-db/src/bind.rs` (the `SqlValue`/`SqlParameter` → `rusqlite` boundary: `to_sqlite_value`,
`from_sqlite_value`, `bind_parameters` via `raw_bind_parameter`, `execute_with_parameters` = upstream's
`ExecuteNonQuery`), `RawCacheLoadResultDto::folder_paths_changed`/`is_empty` (upstream `AreLibraryPathsChanged` plus
the caller's empty-cache check), 8 new integration tests in `crates/screenbox-db/tests/database.rs` (full-field music
and video round-trips, repeated-save idempotence, duplicate-path last-wins, music/video isolation, stale-folder
detection, tick/NULL degradation, unknown `media_type`, legacy-fixture import through the real `initialize()`), and
`crates/screenbox-db/examples/cache_bench.rs` (10k/50k save + cold/warm load, peak RSS). Details and evidence in
`context/batch-log.md` P3-B2; freshness/binder rules in `context/persistence.md`; numbers in
`context/performance.md`.

### Deviations from the plan
- **T3.2.1 needed no new implementation:** P3-B1's `cache.rs` already had the SQL constants, whole-snapshot
  replacement, `INSERT OR REPLACE` last-wins semantics and the 19-column reader with tests. P3-B2 added the
  conversion/binding boundary and the coverage instead of duplicating the queries.
- **T3.2.3 added no cache-DTO JSON fixtures:** upstream's `CoreJsonContext` registers only `PlaylistRecordDto` and
  `RawMediaRecordDto`; the cache DTOs never cross JSON. `json_parity.rs` already covers both plus defaults, integer
  enums, fractional seconds, non-UTC offsets, NULL subtitle/token and the legacy fixture.
- The DB layer's own statements stay positional (`?1`); the named binder exists for upstream-shaped call sites.
  Mixing both styles in one statement is invalid in `rusqlite`.

### What should be done next
None — promote P3-B3 (active in `CURRENT.md`). P5-B1 consumes `folder_paths_changed`/`is_empty`; `screenbox-app`
still uses `MemoryDatabase` until P3-B4/P5-B1.

---

## P3-B3 — Settings storage & contexts

- **Status:** DONE (2026-12-18) · **Plan:** ../plan/phase-03-persistence-settings-search.md#p3-b3---settings-storage--contexts

### What was done
`crates/screenbox-core/src/settings/` with three modules: `store.rs` (`SettingsFile`, the atomic JSON store at
`$XDG_CONFIG_HOME/screenbox/settings.json` behind the existing `SettingsStorage` trait — flat object with the
verbatim upstream keys, enums as integers, temp+`fsync`+`rename` writes, corrupt/non-object file quarantined,
per-entry type tolerance), `descriptors.rs` (`ALL_SETTINGS`: 35 rows of key/property/kind/default/context/source/
relaunch), and `relaunch.rs` (`RelaunchSnapshot::relaunch_required`, the literal port of
`SettingsPageViewModel.CheckForRelaunch`). 25 integration tests in `crates/screenbox-core/tests/settings.rs`,
including a parity test that drives all four contexts through every accessor and compares the persisted keys with
the table. `context/persistence.md` §2 rewritten.

### Deviations from the plan
- **T3.3.2's contexts already existed** (P1-B2); P3-B3 verified them and added the descriptor table, the key-parity
  test and the relaunch rule rather than rewriting the contexts.
- **`Advanced/MultipleInstances` is not a relaunch-required setting** (the plan guessed it might be): `Program.Main`
  reads it once via `AppInstance`, so it applies on the next ordinary launch without a banner. Only
  `General/Language`, `Advanced/VideoUpscale`, `Advanced/IsEnabled` and `Values/GlobalArguments` feed the rule, and
  the rule is value-dependent (advanced mode on prompts only with arguments set).
- **Write-through store, no debounce** (upstream's `IPropertySet` is write-through and a debounce needs a
  flush-on-exit path that can lose the last change).
- **No Windows settings migration:** UWP `settings.dat` has no practical mapping; the descriptor table is the
  documented hand-migration reference.
- `serde_json` moved from a dev-dependency to a dependency of `screenbox-core` (it is the store's format).

### What should be done next
None — promote P3-B4 (active in `CURRENT.md`). Real store wiring (`SettingsFile::open(dirs.settings())`) lands in
P7-B1 with the composition root; P7-B9 binds the settings page and the relaunch banner.

---

## P3-B4 — Playlists, recent & playback progress services

- **Status:** PENDING · **Plan:** ../plan/phase-03-persistence-settings-search.md#p3-b4---playlists-recent--playback-progress-services

### What is being done
Port playlist CRUD persistence + M3U8 export, recent entries (max 100, replace-entry, prune, LEFT JOIN hydration
query), playback progress full-replace tracker with debounce/suspend flush and settings gating.

### How it is being done
Planned tasks T3.4.1–T3.4.4 using `DatabaseService.{Playlists,Recent,PlaybackProgress}.cs`,
`PlaylistService.cs`, `PlaybackProgressTracker.cs`; port `PlaylistServiceTests` + DB cases; add concurrency/atomicity
tests + export golden.

### What should be done next
After P3-B2 (and P3-B3 for progress setting): implement DB modules + services, verify transactions/goldens, record
SQL/export rules in `context/persistence.md`, promote P3-B5.

---

## P3-B5 — Search service & index

- **Status:** PENDING · **Plan:** ../plan/phase-03-persistence-settings-search.md#p3-b5---search-service--index

### What is being done
Port `SearchService` matching/suggestion semantics over library snapshots + playlists; build optional prebuilt index
only if needed for 50k-song ≤ 16 ms budget.

### How it is being done
Planned tasks T3.5.1–T3.5.3: read `SearchService.cs` fully for normalization/comparison rules, implement, tests for
unicode/matching/caps/suggestions, 50k synthetic benchmark.

### What should be done next
After P2-B5 + P3-B2: implement + test + bench, record matching semantics in batch log; Phase 3 complete → promote P4-B1.
