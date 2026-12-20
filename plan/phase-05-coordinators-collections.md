# Phase 5 — Coordinators, Library Scanning & Collection ViewModels

**Goal:** port the remaining stateful coordinators (`LibraryCoordinator`, `RecentMediaCoordinator`, plus the
already-ported `PlayQueueCoordinator` wiring) and the collection ViewModel layer (canonical entities, albums,
artists, playlists, media collections, factories, grouping/sorting). End state: all non-UI core services and
ViewModels from upstream exist and pass ported Core tests.

**Phase exit criteria:** Library/Recent coordinators ported with tests; library scan produces identical
`MusicLibrary`/`VideosLibrary` snapshots; collection ViewModels/factories pass ported tests (MediaViewModel,
MediaCollectionViewModel, AlbumsPage, SongsPage, PlaylistViewModel, HomePageViewModel, ContainerPlaybackState,
etc.); all core-only upstream tests green.

| Batch | Name | Depends on | Status |
|---|---|---|---|
| P5-B1 | LibraryService & LibraryCoordinator | P2-B2, P2-B3, P3-B2, P3-B3, P4-B6 | DONE |
| P5-B2 | RecentMediaCoordinator | P3-B4, P4-B6 | DONE |
| P5-B3 | Collection ViewModels, factories & grouping | P5-B1, P5-B2 | DONE |

---

## P5-B1 — LibraryService & LibraryCoordinator — **DONE** (2026-12-19)

- **Depends on:** P2-B2, P2-B3, P3-B2, P3-B3, P4-B6 (P4-B6 only for playback coordination hooks used by VM tests)
- **Source map:** `Screenbox.Core/Services/{ILibraryService.cs, LibraryService.cs (755 lines)}`,
  `Screenbox.Core/Coordinators/{ILibraryCoordinator.cs, LibraryCoordinator.cs (332 lines)}`,
  `Screenbox.Core/Contexts/LibraryContext.cs`,
  `Screenbox.Core/Contexts/Settings/LibrarySettingsContext.cs`,
  `Screenbox.Core/Models/{MusicLibrary.cs, VideosLibrary.cs, MusicInfo.cs, VideoInfo.cs, MusicCacheRecordDto.cs,
  VideoCacheRecordDto.cs, RawCacheLoadResultDto.cs}`,
  `Screenbox.Core/Coordinators/...`, `Screenbox.Core/Helpers/MediaGroupingHelpers.cs`, `AlbumMediaGroup.cs`,
  tests: `Screenbox.Core.Tests/Coordinators/...`, `AlbumsPageViewModelTests`, `SongsPageViewModelTests`
  (these depend on library behaviors).

### Tasks
1. **T5.1.1 Filesystem library model & folder settings**
   - Replace UWP `StorageLibrary`/`StorageFileQueryResult`/indexer queries with configured folder lists (per media
     type) stored in SQLite `library_folders` (and settings/migration parity); initial defaults: nothing added
     until user adds folders (check upstream `InitializeMusicLibraryAsync`/`InitializeVideosLibraryAsync` behavior:
     UWP requests default Music/Videos libraries; Linux equivalent: prompt/use XDG music/videos dirs when user adds
     library? Audit `LibraryService` and Settings page; record exact behavior decision in context, e.g., first-run
     defaults to `XDG_MUSIC_DIR`/`XDG_VIDEOS_DIR` only when user chooses "Add folder" or auto-detect? Upstream
     `RequestAddFolderAsync` shows picker; choose safe parity: start empty, "Add folder" picker uses XDG dirs as
     starting location).
   - `UseIndexer` setting: Linux has no Windows Search indexer; map semantics to "fast metadata cache scan" vs
     "deep rescan"? Document platform difference: keep setting shown (parity) but implement indexer path as cache
     lookup + filesystem metadata validation; record decision.
   - `SearchRemovableStorage` setting: Linux removable mounts via udisks2/GVFS detection (or watcher on common
     `/run/media/$USER/*`, `/media/*`, `/mnt/*` with settings flag) — implement udev/udisks watcher optional with
     graceful fallback; port Xbox removable storage concept as best-effort Linux mount watching.
2. **T5.1.2 Port `LibraryService` scanning pipeline**
   - Enumerate supported media files recursively (`FilesHelpers` extensions); ignore hidden/system/temp/trash paths
     per upstream query options (audit `QueryOptions`: file types, folder depth, hidden, indexing); symlink policy
     (avoid loops), permission-denied handling (collect errors/notifications).
   - Caching flow (read `LibraryService.cs` carefully): load raw cache via `LoadLibraryCacheAsync` →
     resolve fresh/stale records (`RawCacheLoadResultDto` semantics) → batch scan changed/new files with
     metadata probing (P2-B3) on blocking pool with bounded concurrency → `IProgress<MusicLibrary>` equivalent
     callback emitting incremental snapshots → build final immutable `MusicLibrary` (Songs list with canonical
     `MediaViewModel`s, Albums, Artists, UnknownAlbum/UnknownArtist placeholders, relationship wiring
     DetachMediaRelationships logic, song/album ordering) / `VideosLibrary`; persist updated cache
     (`SaveMusicCacheAsync`/`SaveVideoCacheAsync`) with folder paths; cancellation support checks between batches.
   - Fast change detection: upstream uses `StorageLibraryChangeTracker` for incremental updates; Linux equivalent:
     compare mtime/size metadata or watcher events (`notify`) and rescan affected paths; document equivalence and
     ensure same resulting library state.
   - Grouping/sorting: albums by AlbumKey, artists by ArtistKey, genres, song comparers (`SongSortOrder`:
     Title/Album/Artist/Year/DateAdded? audit enum), album sort (`AlbumSortOrder`: Title/Artist/Year/DateAdded?),
     duration sums, album artwork selection rules.
3. **T5.1.3 Port `LibraryCoordinator`**
   - Stateful singleton owning folder watchers (`notify` recommended watcher + debounce timers, exact debounce
     behavior from source), Xbox removable-storage watchers (Linux mount watcher), rescan scheduling on settings
     changes (`RefreshFolderMessage`, library folder add/remove, `UseIndexer`/`SearchRemovableStorage` changes),
     `EnsureWatchingAsync`/start/stop lifecycle, `IDisposable` equivalent; writes `LibraryContext` atomically after
     each progress batch and completion (`Music`, `Videos`, `IsLoadingMusic`, `IsLoadingVideos`,
     `MusicStorageLibrary`/`VideosStorageLibrary` equivalents), sends notifications/errors as upstream.
   - Wire to `MainPageViewModel.FetchLibraries()` / startup flow (P7-B1); expose API mirroring
     `ILibraryCoordinator` for VM tests.
4. **T5.1.4 Tests & benchmarks** — port library-related tests/behavior checks from existing test suite (search
   all tests using LibraryService/LibraryCoordinator, e.g. via `ServiceHelpersTests`, `RecentMediaCoordinatorTests`,
   ViewModel tests); add fixture library tree tests: music/video scan counts, albums/artists grouping, unknown
   album/artist, cache warm start skips probe (count probe calls), incremental change (add/modify/delete file via
   watcher debounce), cancellation mid-scan leaves consistent state, error/permission folder skipped gracefully.
   Benchmark: scan 10k generated files warm/cold; record time, throughput, RSS; enforce P0-B4 budgets in P9-B3.

### Rust deliverables
- `crates/screenbox-media/src/library/{scanner,music,videos,cache}.rs`,
  `crates/screenbox-core/src/coordinators/library.rs`, `contexts/library.rs`, tests + fixture tree script.

### Verification gate
- Fixture tree scan produces expected counts/metadata/album/artist grouping; watcher triggers debounce rescan;
  cancellation safe; warm cache avoids metadata probing (instrument counter); ported tests pass; benchmark numbers
  recorded in `context/performance.md`.

### Outcome (2026-12-19)

Ported as `screenbox-core::library` (contracts, grouping, service, coordinator) + `screenbox-media::library`
(`FsLibraryScanner`, `JsonLibraryFolders`, `NotifyLibraryWatcher`). Gate results: fixture scan 8 songs / 4 videos with
tags and unknown placeholders; warm cache 0 probes at 379k files/s on the 10k-file benchmark (budget ≥ 500);
90 changed paths → 90 probes; cancellation leaves no partial snapshot; 32 core unit + 21 coordinator + 15 media unit +
13 media integration tests pass; workspace 1097 passed / 0 failed. Configured folders live in
`$XDG_CONFIG_HOME/screenbox/library.json` (not the cache table); `UseIndexer` maps to cache-trust vs deep rescan;
`SearchRemovableStorage` composes to false on Linux. Durable detail: `context/architecture.md` "Library scanning &
library state", `context/batch-log.md#p5-b1`, numbers in `context/performance.md`.

### Handoff & context updates
- `context/architecture.md` + `context/persistence.md`: library scan/cache flow, Linux indexer/removable
  differences decision, folder settings behavior.
- `context/batch-log.md`: P5-B1 entry.
- `handoff/CURRENT.md`: promote P5-B2.

---

## P5-B2 — RecentMediaCoordinator — **DONE** (2026-12-19)

- **Depends on:** P3-B4, P4-B6
- **Source map:** `Screenbox.Core/Coordinators/{IRecentMediaCoordinator.cs, RecentMediaCoordinator.cs (699 lines)}`,
  `Screenbox.Core/Contexts/RecentContext.cs`, `docs/RECENT_MEDIA_TRACKING.md`,
  `Screenbox.Core/Models/{QueueOrigin.cs, RecentEntryDto.cs, RecentItemKind}`,
  `Screenbox.Core/ViewModels/{RecentMediaItemViewModel.cs, IMediaContainer.cs, IMediaPlaybackState.cs,
  MediaCollectionViewModel.cs, PlaylistViewModel.cs, AlbumViewModel.cs, ArtistViewModel.cs}` (interaction),
  tests: `Screenbox.Core.Tests/Coordinators/RecentMediaCoordinatorTests.cs`, `Contexts/RecentContextTests.cs`.

### Tasks
1. **T5.2.1 Port recent tracking coordinator faithfully** (use `docs/RECENT_MEDIA_TRACKING.md` as behavioral spec):
   - Load/persist entries via `DatabaseService` recent API; max 100; respects `General/ShowRecent` (skip recording/
     loading when disabled, mark not loaded for refresh on re-enable).
   - Listen to `QueueSessionStartedMessage` → compute `QueueOrigin.GetEntryId()` dedupe key → upsert entry with
     `ReplacedEntryId` atomic replacement for deferred in-place upgrades (expandable URL → collection); remove
     temporary SingleMedia entry safely (only when matching).
   - Live origin shortcut resolution for 5 kinds (`SingleMedia`, `MediaCollection`, `Playlist`, `Album`, `Artist`):
     hydration before libraries load (placeholder non-playable states `HasSongs=false`/`HasItems=false`), deferred
     relinking when libraries/playlists finish loading (`LoadAsync(forceReload: true)` on `LibraryContext` changes
     / `!IsLoadingMusic`; `FindMusicLibrarySong` upgrades `SingleMedia` wrappers; live items for playlist/album/
     artist re-resolution), relink by `QueueOrigin`; disabled-setting handling; thread safety with state lock and
     immutable snapshot publication to `RecentContext` (`IReadOnlyList<IRecentItem>`).
   - Actions: add/remove/clear entries; live card replay behavior is ViewModel layer (P7-B2) but coordinator
     exposes needed lookup/remove APIs; listen to `PlaylistsContext` changes (playlist rename/delete updates entries).
   - Track new entry types exactly per doc table (`RecentItemKind` values).
2. **T5.2.2 Port `RecentContext`** with `MaxRecentItems = 100`, snapshot property broadcast (`NotifyPropertyChangedRecipients`
   equivalent) so `HomePageViewModel` can mirror.
3. **T5.2.3 Tests** — port `RecentMediaCoordinatorTests` and `RecentContextTests`; add scenario tests: play
   tracks from album (one Album entry, not per track), switch origins mid-queue (per-item origins), expandable URL
   placeholder replaced, playlist rename/delete reflected, disable/enable ShowRecent reload, prune 100, restart
   hydration with missing library (placeholder then relink). Concurrency test: simultaneous recording + load.

### Rust deliverables
- `crates/screenbox-core/src/coordinators/recent.rs`, `contexts/recent.rs`, tests with in-memory DB + fake
  services/clock.

### Verification gate
- Ported recent tests pass; scenario matrix above passes; snapshot published atomically (stress with threads);
  no deadlock between coordinator lock and messenger dispatch.

### Handoff & context updates
- `context/architecture.md` (recent flow) + `context/persistence.md` (recent_entries query/upsert facts).
- `context/batch-log.md`: P5-B2 entry.
- `handoff/CURRENT.md`: promote P5-B3.

---

## P5-B3 — Collection ViewModels, factories & grouping — **DONE** (2026-12-19; reopened & fixed 2026-12-20)

- **Depends on:** P5-B1, P5-B2
- **Source map:** `Screenbox.Core/ViewModels/*` (49 files, 8,761 lines; exclude UI-transient dialogs/pages that
  need UI toolkit until P7 — port state/logic modules now): `MediaViewModel` (261), `MediaCollectionViewModel`,
  `PlaylistViewModel` (553), `PlaylistItemViewModel`, `QueueItemViewModel`, `RecentMediaItemViewModel`,
  `AlbumViewModel`, `ArtistViewModel`, `StorageItemViewModel`, `SelectionViewModel`, `CommonViewModel`,
  `PlaybackSessionViewModel`, `VolumeViewModel`, `NotificationViewModel`, `PropertyViewModel`, `ChapterViewModel`,
  `CompositeTrackPickerViewModel`, `PlayerControlsViewModel` (443), `PlayerPageViewModel` (888 — split: pure state/
  command logic where testable; UI binding effects wired in P7), `PlayerElementViewModel` (586), `SeekBarViewModel`
  (476), `SettingsPageViewModel` (416), `HomePageViewModel` (312), `MainPageViewModel` (340), `FolderViewPageViewModel`
  (273), `FolderListViewPageViewModel`, `AlbumsPageViewModel` (251), `SongsPageViewModel` (235), `ArtistsPageViewModel`,
  `AlbumDetailsPageViewModel`, `ArtistDetailsPageViewModel`, `VideosPageViewModel`, `AllVideosPageViewModel`,
  `MusicPageViewModel`, `NetworkPageViewModel`, `PlayQueuePageViewModel`, `PlayQueuePanelViewModel`,
  `PlaylistsPageViewModel`, `PlaylistDetailsPageViewModel`, `SearchResultPageViewModel` (195) + 5 search result VMs,
  `CastControlViewModel`, `SettingsPageViewModel`, `BaseMusicContentViewModel`, `IMediaContainer`,
  `IMediaPlaybackState`, `IRecentItem`.
- Factories: `MediaViewModelFactory`, `StorageItemViewModelFactory`, `AlbumViewModelFactory`, `ArtistViewModelFactory`.
- Tests: `Screenbox.Core.Tests/ViewModels/*`, `Factories/MediaViewModelFactoryTests.cs`.

### Tasks
1. **T5.3.1 Canonical entities & container wrappers (ADR-0004)**
   - Port `MediaViewModel` equivalent (`MediaEntity`/keep type name mapped mentally) with all observable properties
     (Name, IsMediaActive, IsAvailable, Album, Caption, AltCaption, MediaInfo, Artists, IsPlaying, Thumbnail as
     weak/bounded handle, Location, Source, IsFromLibrary, DetailsLoaded, DateAdded, Options, MediaType, Duration,
     TrackNumberText, MainArtist), methods (`LoadDetailsAsync`, `UpdateSource`, `SetOptions`, caption updating,
     `ToString`), NO copy constructor/clone.
   - Container wrappers: `QueueItemViewModel` (`IMediaContainer` + `IMediaPlaybackState`, per-slot active/playing,
     optional `Origin`), `PlaylistItemViewModel` (container only, falls through playback badges to canonical media),
     `RecentMediaItemViewModel` (independent card badge state, listens to `QueuePlaybackStateChangedMessage`),
     `MediaCollectionViewModel` (expandable folder/m3u/URI origin), `PlaylistViewModel`, `AlbumViewModel`,
     `ArtistViewModel` implementing `IMediaContainer`/playback-state semantics, ordering (`OrderedSongs`,
     `OrderedAlbums` etc.), `HasSongs`/`HasItems` placeholder states, album/artist keys.
   - Factories: canonical deduplication (`GetOrCreate`/`TryGetOrCreate`) by source/location; storage item VM for
     folders.
2. **T5.3.2 Port collection/page ViewModels behavior modules**
   - For each page VM, port observable 状態 + commands + message handlers + service calls using the Rust runtime
     abstractions; separate pure state from UI-rendering hooks (UI wiring in P7). Prioritize fully testable ones
     first: `MediaViewModel`, `MediaCollectionViewModel`, `PlaylistViewModel`, `SelectionViewModel`,
     `PropertyViewModel`, `AlbumsPageViewModel`, `SongsPageViewModel`, `HomePageViewModel`, `ContainerPlaybackState`
     tests, `MediaViewModelOptionsTests`, `MediaViewModelFactoryTests`.
   - `SelectionViewModel`: selection set, select/deselect/toggle all, ranges (UWP `ItemIndexRange` equivalent),
     commands `SelectDeselectAllCommand`; port `SelectionViewModelTests`.
   - `CommonViewModel`: shared sort/filter/multi-select/pending state, search/header helpers (MainPage/Common VM
     shared singleton).
   - `PlaybackSessionViewModel` & `VolumeViewModel`: playback customization (rate/aspect/subtitle/delay?) and
     volume state avoiding locks (upstream comment: shared/singleton); check source for fields.
   - `NotificationViewModel`: notification queue/kind/level/auto-dismiss timers (message types already in P1-B2).
3. **T5.3.3 Grouping & sort binding** — connect `ObservableAlbumGroup`, `ObservableArtistGroup`,
   `ObservableMediaGroup`, `AlbumMediaGroup` from P2-B5 to collection VMs; verify sort/filter/genre behavior and
   tests.
4. **T5.3.4 Tests** — port all ViewModel/Factory tests that do not require XAML/UI (`MediaViewModelTests`,
   `MediaViewModelOptionsTests`, `MediaCollectionViewModelTests`, `PlaylistViewModelTests`, `HomePageViewModelTests`,
   `AlbumsPageViewModelTests`, `SongsPageViewModelTests`, `SelectionViewModelTests`, `PropertyViewModelTests`,
   `ContainerPlaybackStateTests`, `MediaViewModelFactoryTests`); for UI-bound page VMs, write unit tests now and
   mark UI binding verification for P7 batches.

### Rust deliverables
- `crates/screenbox-core/src/view_models/*` (entity/containers/state structs), `factories/*`, tests.

### Verification gate
- All ported ViewModel/Factory tests green; container playback badge behavior verified (duplicate media in queue/
  playlist does not leak badges across wrappers); canonical identity/dedupe tests; memory bounded for 10k entity
  creation test; `check-deps` green.

**2026-12-20 fix:** `QueueService` now resolves files/URIs through `QueueMediaFactory`/`MediaViewModelFactory` and
`MediaSourceFactory` (no direct `FileMediaSource` construction), expands M3U/M3U8 files and file URIs, preserves
playlist entry title/durations via `create_expanded`, keeps canonical library identity for lookups and fresh handles
for expanded entries, and propagates source errors (no silent file fallback). Real-factory tests live in
`crates/screenbox-core/tests/queue_service_playlist.rs`; the playlist-based `MediaCollectionViewModel` scenario was
restored in `tests/media_collection_view_model.rs`.

### Handoff & context updates
- `context/architecture.md`: canonical entity/container wrapper mapping, factory dedupe rules.
- `context/batch-log.md`: P5-B3 entry (list of ported VMs and remaining UI-bound commands).
- `handoff/phase-05.md`: phase complete; `handoff/CURRENT.md`: promote P6-B1.
