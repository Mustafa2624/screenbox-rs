# CURRENT HANDOFF — Active Batch

**Updated:** 2026-12-19
**Project:** Screenbox → Linux (Rust) port, workspace `/home/zain/Projects/screenbox-rs`
**Reference source:** `/home/zain/Projects/screenbox` @ `e267e222` (GPL-3.0, read-only)
**Knowledge graph:** `/home/zain/Projects/screenbox/graphify-out/`
**Active batch:** **P5-B2 — RecentMediaCoordinator**
**Plan:** `plan/phase-05-coordinators-collections.md#p5-b2---recentmediacoordinator`
**Previous work:** Phases 0–4 complete; P5-B1 committed (see `git log`, `context/batch-log.md#p5-b1`). P4-B1 `9957e54`, P4-B2 `0f503b0`, P4-B3 `7e7c18d`, P4-B4 `0cb0119`, P4-B5 `ebce087`, P4-B6 `1015bb2`.
**Phase 5 is in progress (1 of 3 batches done).**

---

## 1. What is being done

Port `RecentMediaCoordinator` (699 lines) and `RecentContext` behaviour per `docs/RECENT_MEDIA_TRACKING.md` and
upstream `Screenbox.Core/Coordinators/RecentMediaCoordinator.cs`: load/persist up to 100 recent entries through
`DatabaseService`, gate on `General/ShowRecent`, record one entry per play session from
`QueueSessionStartedMessage` using `QueueOrigin::entry_id()` as the dedupe key with `replace_entry_id` atomic
replacement for deferred upgrades, resolve each entry's live origin for the five `RecentItemKind`s, defer relinking
until the libraries/playlists have loaded, react to playlist changes, and publish an immutable snapshot to
`RecentContext`.

Upstream sources (read-only reference, `e267e222`):

- `Screenbox.Core/Coordinators/{IRecentMediaCoordinator.cs, RecentMediaCoordinator.cs (699 lines)}`
- `Screenbox.Core/Contexts/RecentContext.cs`
- `docs/RECENT_MEDIA_TRACKING.md` (behavioural spec, tables of kinds/transitions)
- `Screenbox.Core/Models/{QueueOrigin.cs, RecentEntryDto.cs}`, `Screenbox.Core/Enums/RecentItemKind.cs`
- `Screenbox.Core/ViewModels/RecentMediaItemViewModel.cs`, `IMediaContainer.cs`, `IMediaPlaybackState.cs`
- Tests: `Screenbox.Core.Tests/Coordinators/RecentMediaCoordinatorTests.cs`, `Contexts/RecentContextTests.cs`

Dependencies already satisfied: P3-B4 (recent/progress/playlist services and DB queries), P4-B6
(`QueueSessionStartedMessage`, `QueueOrigin`, `PlayPlaybackStateChanged`), P5-B1 (`LibraryContext`/`LibraryHandle`
folder model the coordinator watches for library reloads).

## 2. Already in place (do not rewrite)

- **`screenbox-core::state::contexts`**: `RecentContext<I>` with `MAX_RECENT_ITEMS = 100`, `recent()`,
  `set_recent(snapshot)` (always notifies, broadcasts `PropertyChangedMessage<Vec<Arc<I>>>`),
  `on_recent_changed`, `notifier()`. `LibraryContext` has `is_loading_music()`/`music()`/`videos()` and the
  `MusicLibrary`/`VideosLibrary` snapshots; `PlaylistsContext` holds the playlist snapshot.
- **`screenbox-core::models::queue`**: `QueueOrigin` (kinds, `entry_id()`, `entry_id_for(kind, key)`,
  `normalize_location`, `matches(kind, source_id)`, `container_origin()`, `track_items_individually()`),
  `SessionId`, `QueueSession<S>`.
- **`screenbox-core::models::dto`**: `RecentEntryDto { id, kind, source_id, title, subtitle, token, last_played }`;
  `enums::recent::RecentItemKind` (5 pinned discriminants `0..=4`).
- **`screenbox-core::services::database::DatabaseService`**: `load_recent_entries(max)`, `upsert_recent_entry(entry,
  replace_entry_id)`, `delete_recent_entry(id)`, `clear_recent_entries()` — all implemented and tested in
  `screenbox-db`/`MemoryDatabase` (P3-B4; semantics in `context/persistence.md` "Recent entries").
- **`screenbox-core::settings`**: `General/ShowRecent` setting key and `GeneralSettingsContext`.
- **`screenbox-core::library`** (P5-B1, `context/architecture.md` "Library scanning & library state"):
  `LibraryHandle`/`shared_handle_for`, `LibraryFoldersStorage`, `LibraryCoordinator` — the library handles change
  value when the folder list changes, which is the signal the recent coordinator uses for deferred relinking.
- **`screenbox-core::playlist_service` / `services::playlist`** (P3-B4): playlist change notifications/messages the
  coordinator listens to for rename/delete updates.
- **Messages already ported** (P1-B2/P4-B6): `QueueSessionStartedMessage`, `SettingChangedMessage<…>`,
  `PropertyChangedMessage<…>`, `PlaylistsContext` changes.

## 3. What P5-B2 must do (plan summary — read the full plan section before coding)

- **T5.2.1 Port `RecentMediaCoordinator` faithfully** per `docs/RECENT_MEDIA_TRACKING.md`:
  - Load/persist via `DatabaseService`; cap at `MAX_RECENT_ITEMS = 100`; respect `General/ShowRecent` (skip
    recording/loading when disabled, mark not loaded so re-enabling refreshes).
  - On `QueueSessionStartedMessage`: compute the `QueueOrigin::entry_id()` key, upsert the entry; use
    `replace_entry_id` for deferred in-place upgrades (expandable URL/placeholder → collection), removing a
    temporary `SingleMedia` entry only when it matches; 5 `RecentItemKind` values exactly per the doc tables.
  - Live origin resolution for `SingleMedia`, `MediaCollection`, `Playlist`, `Album`, `Artist`; placeholder state
    (`HasSongs=false`/`HasItems=false`, not playable) before libraries load; deferred relinking on
    `LibraryContext` changes / `!IsLoadingMusic` and on playlist changes; `FindMusicLibrarySong` upgrades
    `SingleMedia` wrappers; relink by `QueueOrigin`.
  - Actions: add/remove/clear entries; expose lookup/remove APIs the ViewModels (P7-B2) will use.
  - Listen to `PlaylistsContext` changes (rename/delete updates entries).
- **T5.2.2 `RecentContext`** — already exists (`MAX_RECENT_ITEMS = 100`, atomic snapshot); verify the coordinator is
  its only writer and that `recent` snapshot publication matches upstream's property-changed broadcast.
- **T5.2.3 Tests** — port `RecentMediaCoordinatorTests` + `RecentContextTests`; scenario tests:
  play tracks from an album → one Album entry (not per track); switch origins mid-queue → per-item origins;
  expandable URL placeholder replaced; playlist rename/delete reflected; disable/enable `ShowRecent` reloads;
  prune at 100; restart hydration with missing library (placeholder → relink); concurrency test
  simultaneous recording + load (no lock/messenger deadlock).

### Rust deliverables
- `crates/screenbox-core/src/coordinators/recent.rs` (module exists as a placeholder: `coordinators/mod.rs`),
  `screenbox-core/tests/recent_media_coordinator.rs` (or unit tests beside the module), with in-memory DB + fake
  services/clock. `RecentContext` already exists in `state/contexts.rs` (no new context file needed unless a
  wrapper is warranted).

### Verification gate
- Ported recent tests pass; scenario matrix above passes; snapshot published atomically (stress with threads);
  no deadlock between the coordinator lock and messenger dispatch.

### Handoff & context updates
- `context/architecture.md` (recent-media flow section), `context/persistence.md` (recent_entries query/upsert facts
  — already largely recorded in P3-B4; add coordinator-side facts), `context/batch-log.md`: P5-B2 entry.
- `handoff/phase-05.md` P5-B2 DONE, `plan/phase-05...` status, `BATCH_INDEX.md`, `handoff/CURRENT.md` → promote P5-B3,
  clear `current_batch.md`, commit, then stop.

## 4. Practical commands & environment gotchas

- Build/test offline always: `cargo test --offline -p screenbox-core ...`.
- No libvlc or display is needed for this batch.
- Release build with `codegen-units=1` + thin LTO takes ~5 minutes cold; benchmarks use `--release`.
- Git signing is unavailable: `git -c commit.gpgsign=false commit -F <msg-file>`.
- **End Note in the plan:** stop after each batch when it completes — do not start P5-B3.

## 5. Facts worth not re-deriving

- **P5-B1 (full detail in `context/architecture.md` "Library scanning & library state", `context/batch-log.md#p5-b1`,
  `context/performance.md` "P5-B1 library scan"):**
  - Configured library folders live in `$XDG_CONFIG_HOME/screenbox/library.json` (`{"music":[..],"videos":[..]}`,
    atomic write, corrupt → `library.json.corrupt`), **not** in the SQLite `library_folders` cache table (ADR-0001).
    No schema change, no new settings key.
  - First run starts empty; `UseIndexer=true` trusts a valid cache validated by path-set comparison, `false` forces
    a deep rescan; a content change with no watcher event keeps cached tags until a deep rescan (no mtime column).
  - `SearchRemovableStorage` composes to `false` on Linux (`is_xbox()` always false); subscription still wired.
  - Coordinator is a three-step pump: `begin_music_fetch`/`begin_video_fetch` (UI) → `MusicFetchJob`/`VideoFetchJob::run`
    (blocking pool, `mpsc` progress) → `apply_music_fetch`/`apply_video_fetch` (UI). `drain()` folds watcher paths,
    arms 1 s `REFRESH_DEBOUNCE` timers with `start()`, polls the queue, applies progress. A superseded fetch leaves
    `IsLoadingMusic` set for its successor. `LibraryState<F>`, `FactoryMusicLibrary<F>`, `FactoryVideosLibrary<F>`
    are the type aliases for the long `LibraryContext<…>`/`MusicLibrary<…>` types.
  - `LibraryMediaEntity`/`LibraryAlbum<S>`/`LibraryArtist<S>`/`LibraryEntityFactory` are the traits P5-B3's
    `MediaViewModel`/`AlbumViewModel`/`ArtistViewModel` must implement; grouping is by `Arc` pointer identity;
    album key `"{trim(lower(album))};{trim(lower(album_artist))}"`; artist separators `,`/`;`.
  - `FsLibraryScanner` walks sorted, skips hidden/`lost+found`/trash, follows symlinks with a visited set,
    `PROBE_BATCH = 50`; `NotifyLibraryWatcher` (`notify` 8) is recursive and extension-filtered and reports paths
    only. Benchmark: warm 9k songs 0 probes at 379k files/s (budget ≥ 500).
  - Workspace at P5-B1: 1097 tests passed / 0 failed.
- **P4-B6** (`context/playback.md` §2f): slot identity is `Arc::ptr_eq`; origin stamped once per session, carried
  through shuffle/enqueue/removal; `BroadcastSessionStarted` dedupes on `(session_id, entry_id)` unless
  `replaced_entry_id` is set; `QueueOrigin::entry_id()` = `"{kind as int}|{normalize_location(source_id or title)}"`
  (lowercases except non-file absolute URIs; Windows drive forms lowercased); `RecentContext::MAX_RECENT_ITEMS = 100`;
  `MAX_QUEUE_SIZE = 10_000`; `MediaTransportControls` is the MPRIS2 seam; `QueueMedia::options`/`set_options`.
- **P3-B4** (`context/persistence.md` "Recent entries"): `upsert_recent_entry` deletes `replace_entry_id` only when
  non-empty and different from the new id, inserts, then prunes to `max_entries` (0 = do not prune), in one
  transaction; load joins `media_records` only for `SingleMedia`; `RecentContext::MAX_RECENT_ITEMS = 100`.
- **Crate boundaries:** only `screenbox-app` depends on `screenbox-vlc`/`screenbox-ui`; only `screenbox-vlc` contains
  `unsafe` and `libloading`; `screenbox-core`/`screenbox-ui`/`screenbox-app` are `#![forbid(unsafe_code)]`; run
  `scripts/check-deps.sh`.
- `tests/fixtures/` and `tests/e2e/out/` are regenerated/ignored; tracked fixtures live under
  `crates/*/tests/fixtures/`.