# Handoff Ledger — Phase 3: Persistence, Settings, Playlists, Recent & Search

Plan: `../plan/phase-03-persistence-settings-search.md` · Active handoff: `CURRENT.md`

| Batch | Name | Status | Completed |
|---|---|---|---|
| P3-B1 | SQLite database layer & recovery | DONE | 2026-12-17 |
| P3-B2 | DTOs & library cache queries | DONE | 2026-12-17 |
| P3-B3 | Settings storage & contexts | DONE | 2026-12-18 |
| P3-B4 | Playlists, recent & playback progress services | DONE | 2026-12-18 |
| P3-B5 | Search service & index | DONE | 2026-12-18 |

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

- **Status:** DONE (2026-12-18) · **Plan:** ../plan/phase-03-persistence-settings-search.md#p3-b4---playlists-recent--playback-progress-services

### What was done
The database layer for playlists, recent entries and playback progress already existed (P3-B1); this batch verified it
line by line against `DatabaseService.{Playlists,Recent,PlaybackProgress}.cs` and covered the gaps the ported upstream
tests leave — 14 new tests in `crates/screenbox-db/tests/database.rs` for transaction rollback (replace-id delete,
prune, progress full replacement), prune order, `max_entries = 0`, self-replace, concurrent upserts and concurrent
whole-playlist saves, join misses and delete scoping.

On top of it: `crates/screenbox-core/src/services/playlist.rs` (`PlaylistService` trait, `DefaultPlaylistService`,
`PlaylistServiceError`, pure `format_m3u8` + `export_location`) and
`crates/screenbox-core/src/services/progress_tracker.rs` (`PlaybackProgressTracker`: 64-entry capacity, the
`_updateCache`/`_removeCache` pair, whole-table save/load, injected clock, `register_suspend_handler`). 17 playlist
tests (including the 3 upstream `PlaylistServiceTests`) and 27 tracker tests (including the suspend flush through
`Lifecycle::suspend`). `context/persistence.md` §4 rewritten; a new services section added to
`context/architecture.md`.

### Deviations from the plan
- **The DB modules needed no rewrite** — the plan's T3.4.1/T3.4.2 deliverables were already in place from P3-B1, so
  this batch verified and extended them rather than re-implementing. No files were moved to `screenbox-media`.
- **`ImportPlaylistItemsAsync` is deferred.** It is a delegate to `IQueueService.ParseQueueAsync`, and neither
  `QueueService` (P4-B6) nor `MediaViewModel` (P5-B3) exists. `MediaSourceFactory::create` +
  `M3uPlaylistMediaSource::expand` already yield the same list, so P7-B5 builds the import without a seam here.
- **No debounce and no settings gating in the tracker.** Upstream has neither: `PersistPlaybackPosition` /
  `RestorePlaybackPosition`, the 3 s throttle, the 1-minute minimum and the near-end window belong to
  `SeekBarViewModel` (P4/P7). Only the suspend hook lives in the tracker.
- **The tracker does not store its `Subscription`.** `MessageBus` is thread-confined (`Rc`) and `Subscription` is
  `!Send`, so `register_suspend_handler(&Arc<Self>, &Rc<MessageBus>)` is called by the composition root on the UI
  thread (P7-B1); the contributed `SuspendingTask` owns an `Arc` and may run on any thread.
- **A >64-row progress table is truncated on load** instead of throwing the way upstream's `List.Capacity` assignment
  does (the throw would be caught, leaving the tracker unloaded). Only a foreign writer can create that state.
- **`RawMediaRecordDto::from_media` relaxed to `&(impl MediaRecordSource + ?Sized)`** so `&dyn MediaRecordSource`
  works; every existing call site is unchanged.

### What should be done next
None — promote P3-B5 (active in `CURRENT.md`). P5-B2 passes `MAX_RECENT_ITEMS`; P5-B3 implements `MediaRecordSource`
on `MediaViewModel`; P7-B1 constructs the service and registers the suspend handler.

---

## P3-B5 — Search service & index

- **Status:** DONE (2026-12-18) · **Plan:** ../plan/phase-03-persistence-settings-search.md#p3-b5---search-service--index
- **Phase 3 is complete.**

### What was done
- `screenbox-core/src/models/library.rs`: added the `Named` trait (`fn name(&self) -> &str`) next to `Located` and
  re-exported it from `models`.
- `crates/screenbox-media/src/search/mod.rs`: pure functions over borrowed snapshots — `search_local_library`
  (explicit slices/maps), `search_library` (`MusicLibrary`/`VideosLibrary` shape), `get_suggestions`,
  `suggestions_for_library`, `find_ignore_case`, `get_ranking`, `rank_with_query`, `Query` (prepared query), and
  `MAX_SUGGESTIONS_PER_CATEGORY = 6`, `MAX_TOTAL_SUGGESTIONS = 10`, `INDEX_WEIGHT_FACTOR = 0.1`.
- `crates/screenbox-media/tests/search.rs`: 30 tests. `crates/screenbox-media/examples/search_bench.rs`: 50k-song
  benchmark. `context/performance.md` new "P3-B5 search" subsection; `context/architecture.md` new
  "Local-library search (P3-B5) — phase 3 complete" section.

### Matching semantics (verified against `SearchService.cs`)
- Only `Name` is searched for all five categories; not artist/album/genre tags and not paths.
- `search_local_library(query)`: match index (char index) with a stable sort by index, so equal ranks keep library
  order. **No result cap, no empty-query guard** (`""` matches everything at index 0).
- `get_suggestions(query)`: blank → `[]`; trim; 6 candidates per category in category order (songs, videos,
  artists, albums, playlists); rank by `get_ranking`, stable ascending, take 10; no match → one `None` row with the
  trimmed query and no data.
- `get_ranking(text, query)`: blank text or query → `-1`; query contains a space or absent → index as `f64`;
  otherwise `index * 0.1 + average(word index)` over the space-separated words of `text` that contain the query.

### Deviations from the plan
- **No prebuilt index.** A linear scan meets the budget (p95 7.8 ms ASCII, 10.0 ms non-ASCII at 50k songs).
- **No trait / no `DefaultSearchService`.** The functions are stateless and generic; `CORE_REGISTRATIONS` is a
  data-only checklist. `SearchResult<S, A, B, P>` is unchanged; songs and videos share `S`.
- **`CurrentCultureIgnoreCase` → Unicode lowercase folding** (`ı`, `ß`/`SS` differ; English identical) — the same
  deviation as `LocationIndex`/`helpers::genre`.
- **Char index ranking**, not UTF-16 code-unit or byte index: keeps "same starting character ties" true.
- **Album/artist tie order** is `BTreeMap` key order, not `Dictionary.Values` insertion order; only equal-rank
  entries can reorder because the sort is stable.
- **`get_ranking` returns `-1` for an absent query** (upstream's negative `IndexOf`); unreachable from
  `get_suggestions`.
- The first non-ASCII implementation folded every name and measured 20.5 ms p50 (over budget); `Query` now folds
  once and prefilters names on the query's first character → 6.7 ms p50 / 10.0 ms p95.

### What should be done next
None — **phase 3 complete; promote P4-B1** (active in `CURRENT.md`). Follow-ups: P5-B3 implements `Named` on the
view models and calls the search functions; P7-B6 builds the `AutoSuggestBox` + results page; P7-B1 wires
`ISearchService` (nothing to construct).

---

## Phase 3 — COMPLETE (2026-12-18)

P3-B1 (SQLite layer & recovery), P3-B2 (DTOs & library cache), P3-B3 (settings storage & contexts), P3-B4
(playlists/recent/progress services) and P3-B5 (search) are all DONE. Next phase: Phase 4 — playback engine
(`handoff/phase-04.md`), starting at P4-B1.
