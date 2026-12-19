# CURRENT HANDOFF — Active Batch

**Updated:** 2026-12-19
**Project:** Screenbox → Linux (Rust) port, workspace `/home/zain/Projects/screenbox-rs`
**Reference source:** `/home/zain/Projects/screenbox` @ `e267e222` (GPL-3.0, read-only)
**Knowledge graph:** `/home/zain/Projects/screenbox/graphify-out/`
**Active batch:** **P5-B3 — Collection ViewModels, factories & grouping**
**Plan:** `plan/phase-05-coordinators-collections.md#p5-b3---collection-viewmodels-factories--grouping`
**Previous work:** Phases 0–4 complete; P5-B1 / P5-B2 committed (see `git log`, `context/batch-log.md#p5-b1`,
`#p5-b2`). P4-B1 `9957e54`, P4-B2 `0f503b0`, P4-B3 `7e7c18d`, P4-B4 `0cb0119`, P4-B5 `ebce087`, P4-B6 `1015bb2`,
P5-B1 `4208a28`.
**Phase 5 is in progress (2 of 3 batches done).**

---

## 1. What is being done

Port the canonical `MediaViewModel` entity (no copy constructor/clone; identity is the shared `Arc`), container
wrappers (`QueueItemViewModel`, `PlaylistItemViewModel`, `RecentMediaItemViewModel`, `MediaCollectionViewModel`,
`PlaylistViewModel`, `AlbumViewModel`, `ArtistViewModel`), factories (`MediaViewModelFactory`,
`StorageItemViewModelFactory`, `AlbumViewModelFactory`, `ArtistViewModelFactory`) and the testable
page/state view models for P5-B3. The P5-B2 coordinator exposes `RecentItemFactory`, `RecentItem<M>`,
`RecentMedia`, `RecentPlaylist`; the P5-B3 card types must implement those and the P5-B1 library entity traits
(`LibraryMediaEntity`, `LibraryAlbum<S>`, `LibraryArtist<S>`, `LibraryEntityFactory`) so the coordinator and
library pipeline can use the real view models.

Upstream sources (read-only reference, `e267e222`):

- `Screenbox.Core/ViewModels/*` (49 files, 8,761 lines; exclude XAML/UI-transient dialogs and pages that need UI
  toolkit until P7 — port pure-state/logic modules now, e.g. `MediaViewModel` (261),
  `MediaCollectionViewModel`, `PlaylistViewModel` (553), `PlaylistItemViewModel`, `QueueItemViewModel`,
  `RecentMediaItemViewModel`, `AlbumViewModel`, `ArtistViewModel`, `SelectionViewModel`, `CommonViewModel`,
  `PlaybackSessionViewModel`, `VolumeViewModel`, `NotificationViewModel`, `PropertyViewModel`, page VMs,
  `PlayerControlsViewModel`, `PlayerPageViewModel`, `PlayerElementViewModel`, `SeekBarViewModel`,
  `SettingsPageViewModel`, `HomePageViewModel`, `MainPageViewModel`, folder/library pages, search result VMs,
  `IMediaContainer`, `IMediaPlaybackState`, `IRecentItem`)
- Factories: `MediaViewModelFactory`, `StorageItemViewModelFactory`, `AlbumViewModelFactory`,
  `ArtistViewModelFactory`
- Tests: `Screenbox.Core.Tests/ViewModels/*`, `Factories/MediaViewModelFactoryTests.cs`

Dependencies already satisfied: P5-B1 (library entity traits, scanner/service, `LibraryCoordinator`), P5-B2
(`RecentMediaCoordinator` + card seam), P2-B5 grouping (verify existing collection/grouping layer), P3/P4 state,
services and playback badges/messages.

## 2. Already in place (do not rewrite)

- **P5-B2** (`context/architecture.md` "Recent media tracking (P5-B2)", `context/persistence.md`,
  `context/batch-log.md#p5-b2`): `screenbox-core::coordinators::recent` provides `RecentMediaCoordinator<F>`,
  `RecentMediaCoordinatorConfig`, `RecentMediaCoordinatorSubscriptions`, `RecentLoadJob`/`RecentLoadOutcome`,
  `RecentDrainReport`, traits `RecentMedia`, `RecentPlaylist`, `RecentItem<M>`, `RecentItemFactory` with default
  `resolve`/`hydrate`; `MAX_RECENT_ITEMS = 100`. `RecentContext<I>` accepts `?Sized` item types.
- **P5-B1** (`context/architecture.md` "Library scanning & library state (P5-B1)", `context/batch-log.md#p5-b1`):
  `LibraryCoordinator<F>` (three-step pump, 1s debounce, `drain()`), `LibraryService<F>`, grouping helpers,
  traits `LibraryMediaEntity` (`Located + Named`), `LibraryAlbum<S>`, `LibraryArtist<S>`,
  `LibraryEntityFactory`; media-side scanner/folders/watcher in `screenbox-media`.
- **Core models/state/messaging:** `QueueOrigin` (`entry_id()`, `track_items_individually()`, constructors),
  `QueueSessionStartedMessage`, `PropertyChangedMessage<MusicLibrary<...>>`, `CollectionChange<T>`,
  `ObservableCollection` (including `on_collection_changed`/`off_collection_changed`), `RecentEntryDto`,
  `RecentItemKind`, `PlaylistsContext`, `GeneralSettingsContext`, `DatabaseService`/`MemoryDatabase`.
- **P4-B6** (`context/playback.md` §2f): slot identity is `Arc::ptr_eq`; origin stamped once per session carried
  through shuffle/enqueue/removal; `QueueItemViewModel<M>` = `Slot<M>`; container/individual origin rules.
- **P3-B4** (`context/persistence.md` "Recent entries"): recent/playlist/progress SQL semantics and services.

## 3. What P5-B3 must do (plan summary — read the full plan section before coding)

- **T5.3.1 Canonical entities & container wrappers (ADR-0004):**
  - Port `MediaViewModel` equivalent with all observable properties (`Name`, `IsMediaActive`, `IsAvailable`,
    `Album`, `Caption`, `AltCaption`, `MediaInfo`, `Artists`, `IsPlaying`, thumbnail as weak/bounded handle,
    `Location`, `Source`, `IsFromLibrary`, `DetailsLoaded`, `DateAdded`, `Options`, `MediaType`, `Duration`,
    `TrackNumberText`, `MainArtist`), methods (`LoadDetailsAsync`, `UpdateSource`, `SetOptions`, caption
    updating, `ToString`) and **no clone/copy constructor**.
  - Container wrappers: `QueueItemViewModel` (`IMediaContainer` + `IMediaPlaybackState`, per-slot active/playing,
    optional origin), `PlaylistItemViewModel` (container only, playback badges fall through to canonical media),
    `RecentMediaItemViewModel` (independent card badge state, listens to `QueuePlaybackStateChangedMessage`),
    `MediaCollectionViewModel` (expandable folder/m3u/URI origin), `PlaylistViewModel`, `AlbumViewModel`,
    `ArtistViewModel` implementing `IMediaContainer`/playback-state semantics, ordering (`OrderedSongs`,
    `OrderedAlbums`, etc.), `HasSongs`/`HasItems` placeholder states, album/artist keys.
  - Factories: canonical deduplication (`GetOrCreate`/`TryGetOrCreate`) by source/location; storage item VM for
    folders.
  - Wire concrete cards into P5-B2's `RecentItemFactory`/`RecentItem`/`RecentMedia`/`RecentPlaylist` and P5-B1's
    library entity traits.
- **T5.3.2 Collection/page ViewModel behavior modules:** pure state + commands + message handlers + service calls
  using Rust runtime abstractions; separate UI-rendering hooks (UI wiring in P7). Prioritize `MediaViewModel`,
  `MediaCollectionViewModel`, `PlaylistViewModel`, `SelectionViewModel`, `PropertyViewModel`,
  `AlbumsPageViewModel`, `SongsPageViewModel`, `HomePageViewModel`, `ContainerPlaybackState`, options/factory
  tests. Also `SelectionViewModel` (selection set, ranges, commands), `CommonViewModel` (sort/filter/multi-select
  shared singleton), `PlaybackSessionViewModel`/`VolumeViewModel`, `NotificationViewModel`.
- **T5.3.3 Grouping & sort binding:** connect `ObservableAlbumGroup`, `ObservableArtistGroup`,
  `ObservableMediaGroup`, `AlbumMediaGroup` from P2-B5 to collection VMs; verify sort/filter/genre behavior.
- **T5.3.4 Tests:** port all ViewModel/Factory tests not requiring XAML/UI (`MediaViewModelTests`,
  `MediaViewModelOptionsTests`, `MediaCollectionViewModelTests`, `PlaylistViewModelTests`,
  `HomePageViewModelTests`, `AlbumsPageViewModelTests`, `SongsPageViewModelTests`, `SelectionViewModelTests`,
  `PropertyViewModelTests`, `ContainerPlaybackStateTests`, `MediaViewModelFactoryTests`); mark UI-bound
  verification for P7.

### Rust deliverables
- `crates/screenbox-core/src/view_models/*` (entity/containers/state), `factories/*`, tests. The P5-B2 coordinator
  lives in `coordinators/recent.rs`; P5-B1 library types in `library/*`.

### Verification gate
- All ported ViewModel/Factory tests green; container playback badge behavior verified (duplicate media in
  queue/playlist does not leak badges across wrappers); canonical identity/dedupe tests; memory bounded for the 10k
  entity creation test; `scripts/check-deps.sh` green.

### Handoff & context updates
- `context/architecture.md`: canonical entity/container wrapper mapping, factory dedupe rules.
- `context/batch-log.md`: P5-B3 entry (ported VMs and remaining UI-bound commands).
- `handoff/phase-05.md`: phase complete; `handoff/CURRENT.md`: promote P6-B1; update `plan/phase-05...`,
  `BATCH_INDEX.md`; clear `current_batch.md`; commit; stop.

## 4. Practical commands & environment gotchas

- Build/test offline always: `cargo test --offline -p screenbox-core ...`.
- No libvlc or display is needed for core view-model tests.
- `screenbox-core` is `#![forbid(unsafe_code)]`; only `screenbox-app` may depend on `screenbox-ui`/`screenbox-vlc`.
- Git signing is unavailable: `git -c commit.gpgsign=false commit -F <msg-file>`.
- **End Note in the plan:** stop after each batch when it completes — do not start P6-B1.
- The batch scratchpad rule applies: keep `current_batch.md` four sections, increment read counters, never re-read
  files at counter >= 2 without permission, write design before coding, clear on batch completion.

## 5. Facts worth not re-deriving

- **P5-B2 (full detail in `context/architecture.md` "Recent media tracking (P5-B2)", `context/batch-log.md#p5-b2`):**
  - `RecentMediaCoordinatorConfig<F> { recent, settings, playlists, database, factory, now }`;
    `RecentMediaCoordinator<F>` exposes `context()/context_mut()`, `is_loaded()`, `in_flight_generation()`,
    `begin_load(force)`, `apply_load(outcome)`, `load(force)`, `load_details()`, `record_session_started(origin,
    media, replaced_entry_id)`, `remove(&Arc<dyn RecentItem>)`, `clear()`, `handle_music_library_changed()`,
    `drain()`, `subscribe(&Rc<RefCell<Self>>, &Rc<MessageBus>) -> guard`.
  - Loading: generation-guarded three-step pump; `RecentLoadJob::run` is `Send` for the blocking pool; stale
    outcomes ignored; failed loads leave `is_loaded` unchanged for retry; dropped job clears in-flight marker;
    hydration reuses live items by `Arc` identity, caps at 100, publishes an immutable snapshot.
  - Recording resolves before mutation (failure is a no-op); promotes existing cards (swapping a single-media
    wrapper when the live media pointer differs, refreshing collection tokens); removes `replaced_entry_id` only
    when non-empty and different; upserts with `last_played = now()`; details only for single-media with
    `!details_loaded`.
  - Playlist collection changes: same-id `Replace` swaps live `Arc` card, different-id/replace or `Remove` deletes
    old playlist entries; immediate or queued `drain()`. `PlaylistsContext` stores shared handles; `Named::name`
    returns `&str`.
  - Linux deviations: no WinRT MRU/FutureAccess tokens (single-media token normally `None`, path/URI hydration);
    no `MostRecentlyUsedList.Clear()`; UI-thread-only coordinator with no lock across messenger dispatch.
  - Workspace at P5-B2: 1128 tests passed / 0 failed / 3 ignored; recent coordinator integration 31; fmt, clippy,
    docs, `scripts/check-deps.sh`, `cargo deny check` and `./scripts/ci.sh` — PASSED.
- **P5-B1** (`context/architecture.md` "Library scanning & library state", `context/batch-log.md#p5-b1`,
  `context/performance.md` "P5-B1 library scan"):
  - Configured folders live in `$XDG_CONFIG_HOME/screenbox/library.json`, not the SQLite `library_folders` cache
    table (ADR-0001); no schema or settings change. First run starts empty; `UseIndexer=true` trusts a valid cache
    validated by path-set comparison, `false` forces a deep rescan; in-place edits without a watcher event keep
    cached tags (no mtime column; schema golden-tested).
  - `SearchRemovableStorage` composes to `false` on Linux (`is_xbox()` always false); subscription stays wired.
  - `LibraryCoordinator<F>` is a three-step pump: `begin_*_fetch` → `*FetchJob::run` (blocking pool, `mpsc`) →
    `apply_*_fetch`; `drain()` folds watcher paths, arms 1s `REFRESH_DEBOUNCE` timers with `start()`, polls and
    reports due fetches. `LibraryState<F>`, `FactoryMusicLibrary<F>`, `FactoryVideosLibrary<F>` are aliases for
    the long context/library types.
  - Entity traits: `LibraryMediaEntity` (`Located + Named`), `LibraryAlbum<S>`, `LibraryArtist<S>`,
    `LibraryEntityFactory`; grouping by `Arc` pointer identity; album key
    `"{trim(lower(album))};{trim(lower(album_artist))}"`; artist separators `,`/`;`.
  - `FsLibraryScanner` walks sorted, skips hidden/`lost+found`/trash, follows symlinks with a visited set,
    `PROBE_BATCH = 50`; `NotifyLibraryWatcher` (`notify` 8) is recursive, extension-filtered, reports paths only.
    Benchmark: warm 9k songs 0 probes at 379k files/s (budget ≥ 500 files/s).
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
