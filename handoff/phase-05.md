# Handoff Ledger — Phase 5: Coordinators, Library Scanning & Collection ViewModels

Plan: `../plan/phase-05-coordinators-collections.md` · Active handoff: `CURRENT.md`

| Batch | Name | Status | Completed |
|---|---|---|---|
| P5-B1 | LibraryService & LibraryCoordinator | DONE | 2026-12-19 |
| P5-B2 | RecentMediaCoordinator | PENDING | — |
| P5-B3 | Collection ViewModels, factories & grouping | PENDING | — |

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

- **Status:** PENDING · **Plan:** ../plan/phase-05-coordinators-collections.md#p5-b2---recentmediacoordinator

### What is being done
Port recent-media tracking per `docs/RECENT_MEDIA_TRACKING.md`: 100-entry cap, ShowRecent gating, queue-session origin
dedupe/replacement, 5 recent kinds with placeholder → deferred relinking, playlist change integration, atomic snapshot
publication to `RecentContext`.

### How it is being done
Planned tasks T5.2.1–T5.2.3; read `RecentMediaCoordinator.cs` (699 lines) + doc tables; port
`RecentMediaCoordinatorTests`/`RecentContextTests`; scenario matrix + concurrency tests with in-memory DB/fake clock.

### What should be done next
After P3-B4 + P4-B6: implement coordinator/context + tests incl. relink/placeholder/disable-enable/prune scenarios,
verify no lock/messenger deadlock, update context, promote P5-B3.

---

## P5-B3 — Collection ViewModels, factories & grouping

- **Status:** PENDING · **Plan:** ../plan/phase-05-coordinators-collections.md#p5-b3---collection-viewmodels-factories--grouping

### What is being done
Port canonical `MediaViewModel` entity (no clone), thin container wrappers (`QueueItemViewModel`,
`PlaylistItemViewModel`, `RecentMediaItemViewModel`, collection/album/artist/playlist VMs), factories, and all
testable ViewModel state/commands for pages (UI binding remains P7).

### How it is being done
Planned tasks T5.3.1–T5.3.4. Port `MediaViewModelTests`, options tests, `MediaCollectionViewModelTests`,
`PlaylistViewModelTests`, `HomePageViewModelTests`, `AlbumsPageViewModelTests`, `SongsPageViewModelTests`,
`SelectionViewModelTests`, `PropertyViewModelTests`, `ContainerPlaybackStateTests`, `MediaViewModelFactoryTests`.

### What should be done next
After P5-B1 + P5-B2: implement entities/containers/factories, port state + tests, verify dedupe/badge isolation and 10k
entity memory bound; record mapping in context; Phase 5 complete → promote P6-B1.
