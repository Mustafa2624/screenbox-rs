# Handoff Ledger — Phase 3: Persistence, Settings, Playlists, Recent & Search

Plan: `../plan/phase-03-persistence-settings-search.md` · Active handoff: `CURRENT.md`

| Batch | Name | Status | Completed |
|---|---|---|---|
| P3-B1 | SQLite database layer & recovery | DONE | 2026-12-17 |
| P3-B2 | DTOs & library cache queries | IN_PROGRESS | — |
| P3-B3 | Settings storage & contexts | PENDING | — |
| P3-B4 | Playlists, recent & playback progress services | PENDING | — |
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

- **Status:** PENDING · **Plan:** ../plan/phase-03-persistence-settings-search.md#p3-b2---dtos--library-cache-queries

### What is being done
Port `DatabaseService.LibraryCache` read/write APIs (folder replacement, media_records upsert/merge semantics,
raw-load fresh/stale DTO mapping) and JSON serialization parity tests.

### How it is being done
Planned tasks T3.2.1–T3.2.4: inspect exact SQL/multi-value encoding in source, implement conversions, port
`JsonSerializationTests`, add field-complete round-trip tests and 10k-record load benchmark.

### What should be done next
After P3-B1: implement cache queries + DTO conversions, verify round-trips and legacy JSON fixtures, record row
replacement/encoding facts in `context/persistence.md`, promote P3-B3.

---

## P3-B3 — Settings storage & contexts

- **Status:** PENDING · **Plan:** ../plan/phase-03-persistence-settings-search.md#p3-b3---settings-storage--contexts

### What is being done
Implement atomic JSON settings store at `$XDG_CONFIG_HOME/screenbox/settings.json` (corruption quarantine, memory test
store), port all 4 SettingsContexts with exact keys/defaults/enum mappings and `SettingChanged` broadcasts, plus
restart-required metadata.

### How it is being done
Planned tasks T3.3.1–T3.3.4: single descriptor table generated from context source + SettingsPage audit, ported
`SettingsContextTests`, exhaustive key/default test.

### What should be done next
After P1-B2 + P3-B1: implement store + contexts, audit enum storage representations and relaunch flags from source,
fill settings table in `context/persistence.md`, promote P3-B4.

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
