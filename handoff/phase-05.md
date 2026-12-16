# Handoff Ledger — Phase 5: Coordinators, Library Scanning & Collection ViewModels

Plan: `../plan/phase-05-coordinators-collections.md` · Active handoff: `CURRENT.md`

| Batch | Name | Status | Completed |
|---|---|---|---|
| P5-B1 | LibraryService & LibraryCoordinator | PENDING | — |
| P5-B2 | RecentMediaCoordinator | PENDING | — |
| P5-B3 | Collection ViewModels, factories & grouping | PENDING | — |

---

## P5-B1 — LibraryService & LibraryCoordinator

- **Status:** PENDING · **Plan:** ../plan/phase-05-coordinators-collections.md#p5-b1---libraryservice--librarycoordinator

### What is being done
Port library scanning/model building (music+videos), cache-aware incremental scan, grouping/sorting (albums/artists/
songs/videos, unknown placeholders), and `LibraryCoordinator` watchers/debounce/rescan scheduling/status context.

### How it is being done
Planned tasks T5.1.1–T5.1.4. Replace UWP StorageLibrary/indexer/removable storage with configured SQLite folders,
cache+filesystem scan (`UseIndexer` semantics documented), `notify` watchers, Linux mount watching for removable
storage; ported tests + fixture tree scan + 10k benchmark.

### What should be done next
After P2-B2/B3 + P3-B2/B3 + P4-B6: implement scanner + coordinator, verify fixture counts/grouping/watcher/cancellation,
benchmark scan throughput/RSS, record Linux folder/indexer decisions in context, promote P5-B2.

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
