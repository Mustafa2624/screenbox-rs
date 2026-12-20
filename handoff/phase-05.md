# Handoff Ledger — Phase 5: Coordinators, Library Scanning & Collection ViewModels

Plan: `../plan/phase-05-coordinators-collections.md` · Active handoff: `CURRENT.md`

| Batch | Name | Status | Completed |
|---|---|---|---|
| P5-B1 | LibraryService & LibraryCoordinator | DONE | 2026-12-19 |
| P5-B2 | RecentMediaCoordinator | DONE | 2026-12-19 |
| P5-B3 | Collection ViewModels, factories & grouping | DONE (reopened/fixed) | 2026-12-20 |

---

## P5-B1 — LibraryService & LibraryCoordinator

- **Status:** DONE (2026-12-19) · **Plan:** ../plan/phase-05-coordinators-collections.md#p5-b1---libraryservice--librarycoordinator

### What is being done
Port library scanning/model building (music+videos), cache-aware incremental scan, grouping/sorting (albums/artists/
songs/videos, unknown placeholders), and `LibraryCoordinator` watchers/debounce/rescan scheduling/status context.

### How it was done
Tasks T5.1.1–T5.1.4. `screenbox-core::library` holds the contracts and behaviour: `records`, `entities` (entity
traits + factory seam), `folders` (`LibraryFoldersStorage`, `LibraryHandle`, `MemoryLibraryFolders`), `grouping`
(`album_key`/`artist_key`/`split_artist_names`/`extract_genres`/`AlbumGrouping`/`ArtistGrouping`), `scanner` (scan
contracts, `LibraryWatcher`), `service` (records → entities → snapshots) and `coordinator` (two-phase fetch jobs,
`drain()` pump, 1 s debounce, settings wiring). `screenbox-media::library` holds the Linux half: `FsLibraryScanner`
(sorted recursive walk, hidden/trash exclusions, symlink loop protection, probe batching, cache round-trip),
`JsonLibraryFolders` (`$XDG_CONFIG_HOME/screenbox/library.json`, atomic write, corrupt quarantine) and
`NotifyLibraryWatcher` (`notify` 8, recursive, extension-filtered). UWP `StorageLibrary`/indexer/removable storage
were replaced by the configured folder list, cache-trust vs deep rescan, and a documented no-op respectively.

### Outcome
Fixture tree scan yields 8 songs / 4 videos with tags, albums, artists and unknown placeholders; a warm cache performs
**zero** metadata probes (379k files/s on the 10k-file benchmark vs the 500 files/s budget), and 90 watcher paths
probe exactly 90 files. Cancellation is checked before the walk and between batches and leaves no partial snapshot.
Tests: 32 core library unit, 21 coordinator, 15 media unit, 13 media integration; workspace 1097 passed / 0 failed.
Durable detail: `context/architecture.md` "Library scanning & library state", `context/batch-log.md#p5-b1`,
`context/performance.md` "P5-B1 library scan".

### What should be done next
Promote P5-B2 (`RecentMediaCoordinator`); P5-B3's view models must satisfy `LibraryMediaEntity`/`LibraryAlbum`/
`LibraryArtist`/`LibraryEntityFactory`; P7-B1 calls `ensure_watching()`, runs the fetch jobs on the blocking pool and
pumps `drain()`. Stop here per the plan's End Note.

---

## P5-B2 — RecentMediaCoordinator

- **Status:** DONE (2026-12-19) · **Plan:** ../plan/phase-05-coordinators-collections.md#p5-b2---recentmediacoordinator

### What is being done
Port recent-media tracking per `docs/RECENT_MEDIA_TRACKING.md`: 100-entry cap, ShowRecent gating, queue-session origin
dedupe/replacement, 5 recent kinds with placeholder → deferred relinking, playlist change integration, atomic snapshot
publication to `RecentContext`.

### How it was done
Tasks T5.2.1–T5.2.3. `coordinators/recent.rs` provides `RecentMediaCoordinator<F>` over the `RecentItemFactory` seam
(card traits `RecentItem`/`RecentMedia`/`RecentPlaylist`), a generation-guarded `begin_load`/`RecentLoadJob::run`/
`apply_load` pump (`run` is `Send` for the blocking pool), `load(force)`, recording with live resolution,
hydration/relinking defaults, playlist `Remove`/`Replace` observation with immediate/queued `drain()` and a
subscription guard. `RecentContext<I>` is now `?Sized`-generic; `MemoryDatabase` gained recent-load count/failure
hooks. `tests/recent_media_coordinator.rs` has 31 tests (upstream scenarios plus failure, stale/generation,
coalescing, clear-in-flight, playlist, persistence and off-thread job cases).

### Outcome
Recent entries load, hydrate and relink across the five kinds, prune at 100, gate on `General/ShowRecent`, replace
deferred upgrades in place, reflect playlist rename/delete, and publish immutable snapshots after every mutation.
Port notes: no WinRT MRU/FutureAccess tokens on Linux (container token only; path/URI hydration), playlist rename is a
same-id `CollectionChange::Replace`, and the coordinator is UI-thread-only with no lock across messenger dispatch.
Tests: recent coordinator **31 passed**; workspace **1128 passed / 0 failed / 3 ignored**; fmt, clippy, docs,
`scripts/check-deps.sh` and `cargo deny check` clean. Durable detail: `context/architecture.md` "Recent media
tracking (P5-B2)", `context/persistence.md`, `context/batch-log.md#p5-b2`.

### What should be done next
Promote P5-B3 (`Collection ViewModels, factories & grouping`); its view models must implement `RecentMedia`/
`RecentPlaylist`/`RecentItem<Media>` and the `LibraryMediaEntity`/`LibraryAlbum`/`LibraryArtist`/
`LibraryEntityFactory` traits to become the production `RecentItemFactory`. Stop here per the plan's End Note.

---

## P5-B3 — Collection ViewModels, factories & grouping

- **Status:** DONE (reopened & fixed 2026-12-20) · **Plan:** ../plan/phase-05-coordinators-collections.md#p5-b3---collection-viewmodels-factories--grouping

### What is being done
Port canonical `MediaViewModel` entity (no clone), thin container wrappers (`QueueItemViewModel`,
`PlaylistItemViewModel`, `RecentMediaItemViewModel`, collection/album/artist/playlist VMs), factories, and all
testable ViewModel state/commands for pages (UI binding remains P7).

### How it is being done
Planned tasks T5.3.1–T5.3.4. Port `MediaViewModelTests`, options tests, `MediaCollectionViewModelTests`,
`PlaylistViewModelTests`, `HomePageViewModelTests`, `AlbumsPageViewModelTests`, `SongsPageViewModelTests`,
`SelectionViewModelTests`, `PropertyViewModelTests`, `ContainerPlaybackStateTests`, `MediaViewModelFactoryTests`.

### Outcome
Canonical entities, containers, factories and testable page view models are ported. `MediaViewModel` is the shared
`Arc` entity (no clone); `QueueItemViewModel` keeps per-slot badges and container origins; `PlaylistItemViewModel`,
`RecentMediaItemViewModel`, `MediaCollectionViewModel`, `PlaylistViewModel`, `AlbumViewModel` and
`ArtistViewModel` implement the `RecentItem`/`RecentPlaylist`/`RecentMedia` and library entity traits;
`MediaViewModelFactory` dedupes by normalized location against the live snapshot and also implements
`QueueMediaFactory`; `helpers::grouping` gained `KeyedGroup`/`sync_keyed_groups`. The 11 upstream suites are
ported as 10 integration test files (92 tests) plus the 10k-entity shared-identity bound. Deferred to P7 as UI-bound
with no upstream tests: `NotificationViewModel`, `VolumeViewModel`, `PlaybackSessionViewModel`.
**Reopened 2026-12-20** because `QueueService` bypassed `MediaSourceFactory`, leaving M3U/M3U8 playlists
unexpanded and dropping entry metadata. Fixed by routing file/URI resolution through `QueueMediaFactory`
(`get_or_create_file`/`get_or_create_uri`), expanding entries through `create_expanded` (fresh handles with title
and both durations; canonical library identity preserved), and propagating source errors without a silent
`FileMediaSource` fallback. Real-factory coverage: `tests/queue_service_playlist.rs` and restored playlist-card
scenario in `tests/media_collection_view_model.rs`. Gate after fix: workspace **1237 passed / 0 failed / 3 ignored**;
fmt, clippy (`-D warnings`), docs (`-D warnings`), `scripts/check-deps.sh`, `cargo deny check` and
`./scripts/ci.sh` all clean. Durable detail: `context/architecture.md` "P5-B3 view models" and
`context/batch-log.md#p5-b3-fix--queueservice-playlist-resolution-2026-12-20`.

### What should be done next
Phase 5 is complete. Promote P6-B1 (design tokens, typography, icons & theme); see `handoff/CURRENT.md`. Stop here
per the plan's End Note.
