# Phase 7 — Pages, Player Surface & Feature Parity

**Goal:** build every user-facing surface on top of the P6 shell/components and P5 ViewModel logic, working through
the app in the same order the upstream app wires pages (`App.xaml.cs` navigation map): startup shell and notifications,
then each page, then the complete player experience (page, playback surface, controls/pickers/OSD, menus/dialogs/actions,
visualizer). Each batch produces a runnable slice verified both by automated tests and scripted manual-input E2E with
screenshots.

**Phase exit criteria:** every page in the parity matrix renders with real data and every documented command works;
all page-focused upstream ViewModel tests pass; the full E2E scenario catalog (happy paths + keyboard-only paths) is
green; visual goldens exist for every page at default & compact sizes, light/dark (English only — no RTL locale).

**Batch rules:** every UI batch must (a) wire its page to the real core services (no fake data in the app path),
(b) add at least one scripted input-injection scenario under `tests/e2e/` with deterministic fixtures, (c) add
screenshots to `tests/golden/p7/`, (d) record measured RSS/frame-time in `context/performance.md` if the batch adds
playback or large lists, (e) update handoff/context before DONE.

| Batch | Name | Depends on | Status |
|---|---|---|---|
| P7-B1 | Startup wiring, shell & notifications | P5-B1/B2, P6-B4, P3-B3 | PENDING |
| P7-B2 | Home page & recent cards | P7-B1, P5-B2 | PENDING |
| P7-B3 | Video library pages | P7-B1, P5-B3 | PENDING |
| P7-B4 | Music library pages | P7-B1, P5-B3 | PENDING |
| P7-B5 | Playlists pages & dialogs | P7-B1, P3-B4 | PENDING |
| P7-B6 | Search experience | P7-B1, P3-B5 | PENDING |
| P7-B7 | Network page & streaming | P7-B1, P4-B4, P8-B3 | PENDING |
| P7-B8 | Play queue UI | P7-B1, P4-B6 | PENDING |
| P7-B9 | Settings page | P7-B1, P3-B3 | PENDING |
| P7-B10 | Player page & playback surface | P7-B1, P4-B5/B6 | PENDING |
| P7-B11 | Player controls, pickers & OSD | P7-B10 | PENDING |
| P7-B12 | Player menus, dialogs & actions | P7-B10/B11 | PENDING |
| P7-B13 | Visualizer & Lively-equivalent backgrounds | P7-B10 | PENDING |

---

## P7-B1 — Startup wiring, shell & notifications

- **Depends on:** P5-B1, P5-B2, P6-B4, P3-B3
- **Source map:** `Screenbox/App.xaml.cs` (startup, DI `IHost`, activation handling, page/VM map),
  `Screenbox/Program.cs` (if present), `Screenbox.Core/ViewModels/MainPageViewModel.cs`, `PlayerPageViewModel`,
  `PlayQueuePanelViewModel`/`PlayerMini` wiring, `Screenbox/Controls/NotificationView.xaml(.cs)`,
  `Screenbox.Core/ViewModels/NotificationViewModel.cs`, `Screenbox.Core/Messages/NotificationMessage.cs`,
  `CriticalErrorMessage`, `CloseNotificationMessage`, `Screenbox.Core/Common/ServiceHelpers.cs` (full `Populate*` graph),
  `Screenbox/Services/*` app-level services (telemetry, launch args).

### Tasks
1. **T7.1.1 Production composition root** — build the full `AppServices` graph in the app from P1-B3 registry:
   real DB (XDG data), settings store, media services, libvlc PlayerService, all coordinators, page ViewModels,
   navigation/window services, notification service, platform services (MPRIS/desktop in P8 wiring hooks). Initialization
   order matches upstream `App.OnLaunched`: DB init → settings contexts → coordinators start → initial navigation →
   background library/recent/playlist loads; keep headless/test mode hooks.
2. **T7.1.2 MainPageViewModel & shell bindings** — navigation items visibility/enabled state, current page title/
   header, player mini-bar state (current media, play/pause, progress bar, click opens player), search box binding
   (Ctrl+F), selection/search state, notification/InfoBar area, app lifecycle (suspend/flush handlers via
   `EventLoop` close + SIGTERM/SIGINT; DB WAL checkpoint; progress save).
3. **T7.1.3 Notifications** — port `NotificationView`/`NotificationViewModel`: queue/stack, kinds/levels
   (Info/Success/Warning/Error/Critical), auto-dismiss timing, action button (e.g. "Open"), close button,
   `NotificationMessage`/`CloseNotificationMessage` handling, animations, placement (top/bottom per upstream), tests.
4. **T7.1.4 Activation & CLI args** — file/URI arguments open playback (P7-B10), `--geometry`, E2E test hooks
   (`SCREENBOX_TEST`, `SBX_E2E` markers, isolated XDG dirs, fast animations flag) integrated; initial window shown
   after first frame; startup timing markers emitted for bench.
5. **T7.1.5 E2E** — `shell_startup`: launch → wait ready → navigate sidebar items with injected clicks/keys →
   trigger a notification (e.g. open missing file or library scan error fixture) → screenshot; close cleanly and assert
   progress flush.

### Rust deliverables
- `crates/screenbox-app/src/{main,app,composition,shell_bindings,notifications}.rs`, notification widget in
  `screenbox-ui`, E2E scenario `tests/e2e/scenarios/p7_b1_startup.*`.

### Verification gate
- App launches to Home with empty isolated data dir in ≤ budget (cold/warm recorded); full service graph resolves with
  real implementations; sidebar navigation and player mini-bar bind to `PlayQueueContext`; notifications appear/dismiss
  via injected input; shutdown flushes progress and exits cleanly (no panic/hang).

### Handoff & context updates
- `context/architecture.md`: production startup sequence + service wiring map.
- `context/performance.md`: first startup measurements.
- `context/batch-log.md`: P7-B1 entry; `handoff/CURRENT.md`: promote P7-B2.

---

## P7-B2 — Home page & recent cards

- **Depends on:** P7-B1, P5-B2
- **Source map:** `Screenbox/Pages/HomePage.xaml(.cs)`, `HomePageViewModel.cs` (312 lines),
  `RecentMediaCoordinator.cs`, `RecentMediaItemViewModel.cs`, `PlaylistsPage`/Home recent section resources,
  `Screenbox.Core.Tests/ViewModels/HomePageViewModelTests.cs`, `RecentMediaCoordinatorTests.cs`,
  `docs/RECENT_MEDIA_TRACKING.md`, `Screenbox/Strings/en-US/Resources.resw` (Home keys).

### Tasks
1. **T7.2.1 Home layout** — port `HomePage.xaml` structure: greeting/header?, "Recent" section with card list/grid
   (upstream `RecentMediaItemViewModel` cards for SingleMedia, MediaCollection, Playlist, Album, Artist), "Playlists"
   section/horizontal cards? (audit exact sections), empty states (welcome/no recent), loading state, responsive
   breakpoints, item templates per kind (artwork, title, subtitle, play badge, context menu).
2. **T7.2.2 Card behavior** — click/double-click semantics (play or open container per recent kind, mirroring
   `HomePageViewModel`/`RecentMediaItemViewModel`): single media plays; media collection opens/plays; playlist/album/
   artist opens detail or plays; play overlay button; playback badge state from queue; placeholder/non-playable state
   for unresolved entries; context menu (play, remove from recent, pin?, open details, properties for playable media);
   remove/clear recent actions; respects `General/ShowRecent` setting (section hidden/empty message).
3. **T7.2.3 Live updates** — bind `RecentContext` snapshot broadcasts; placeholder relinking when libraries finish
   loading; playlist rename/delete updates; new play session prepends card; prune at 100; portrait/landscape card layout.
4. **T7.2.4 Tests & E2E** — port `HomePageViewModelTests` UI-binding portions; E2E `home_recent`: seeded library →
   play items to populate all 5 recent kinds → HScreenshot → replay card → remove entry → clear recent → toggle
   `ShowRecent` off/on; assert logs and goldens (light/dark).

### Rust deliverables
- `crates/screenbox-app/src/pages/home.rs`, recent card widgets, scenario + goldens.

### Verification gate
- Fixture library produces 5 recent card kinds with correct labels/artwork; replay actions match upstream; remove/clear
  persist across restart; ShowRecent toggle hides/restores section; E2E + goldens pass.

### Handoff & context updates
- `context/ui-design.md`: Home layout breakdown + card templates; `context/batch-log.md`: entry;
  `handoff/CURRENT.md`: promote P7-B3.

---

## P7-B3 — Video library pages

- **Depends on:** P7-B1, P5-B3
- **Source map:** `Screenbox/Pages/{VideosPage,AllVideosPage,FolderViewPage,FolderListViewPage}.xaml(.cs)`,
  `Screenbox.Core/ViewModels/{VideosPageViewModel,AllVideosPageViewModel,FolderViewPageViewModel,
  FolderListViewPageViewModel,MediaCollectionViewModel,StorageItemViewModel,SelectionViewModel}.cs`,
  `Screenbox.Core/Controls/` equivalents, `Screenbox/Controls/MediaListViewItem.xaml`, `CommonGridViewItem.xaml`,
  `PlaylistsPage`? (video add-to-playlist flyout), `Screenbox.Core.Tests/ViewModels` relevant tests.

### Tasks
1. **T7.3.1 Videos landing page & AllVideos** — port layout: "Videos" entry (`VideosPage` shows library folders/storage
   items with Add folder action, empty state), `AllVideosPage` (grouped/flat video list/grid with view toggle? audit),
   item templates (thumbnail, title, duration, metadata captions, folder/group headers), sorting/filtering as upstream,
   folder navigation (StorageItemViewModel cards opening `FolderViewPage`/`FolderListViewPage` with parameter), breadcrumb/
   back behavior, virtualization for large lists.
2. **T7.3.2 Folder views** — port FolderView/FolderListView layout (media thumbnails + subfolder tiles, folder header
   with play/enqueue-all actions, `EnqueueAllInFolder` setting behavior, selection bar multi-select actions: play,
   enqueue, add to playlist, properties, copy path? audit), group/sort rules from VMs; error/empty states.
3. **T7.3.3 Item interactions & selection** — single/double click (play vs open), context menu (play, enqueue, insert
   next?, add to playlist submenu, properties, open file location, open with?, selection actions), Ctrl/Shift multi-
   select, Ctrl+A, selection bar, playback badge via queue context, drag start? (drag to playlist/queue if upstream),
   loading/progressive library updates while scanning.
4. **T7.3.4 Tests & E2E** — port video page VM tests (where UI-bound, test state logic); E2E `videos_library`: seed
   fixture library, assert folder cards/counts, open folder views, play a video → player opens, multi-select → enqueue
   all → play queue check, context menu → properties/open location (log stub), goldens.

### Rust deliverables
- `crates/screenbox-app/src/pages/videos/*`, reusable media list/grid widgets, scenarios + goldens.

### Verification gate
- Library fixture (nested video folders) renders correct hierarchy/counts; play/enqueue/selection/context actions work
  via injected input; 1k-item list scroll ≥ 58 fps; warm/cold navigation timings logged; goldens approved.

### Handoff & context updates
- `context/ui-design.md`: video pages layout + command matrix; `context/batch-log.md`: entry;
  `handoff/CURRENT.md`: promote P7-B4.

---

## P7-B4 — Music library pages

- **Depends on:** P7-B1, P5-B3
- **Source map:** `Screenbox/Pages/{MusicPage,SongsPage,AlbumsPage,ArtistsPage,AlbumDetailsPage,ArtistDetailsPage}.xaml(.cs)`,
  `Screenbox.Core/ViewModels/{MusicPageViewModel,BaseMusicContentViewModel,SongsPageViewModel,AlbumsPageViewModel,
  ArtistsPageViewModel,AlbumDetailsPageViewModel,ArtistDetailsPageViewModel,AlbumViewModel,ArtistViewModel,
  MediaCollectionViewModel}.cs`, `Screenbox/Controls/{CommonGridViewItem,MediaListViewItem,SelectionBarControl}.xaml`,
  `Screenbox.Core.Tests/ViewModels/{AlbumsPageViewModelTests,SongsPageViewModelTests,...}`.

### Tasks
1. **T7.4.1 Music landing + Songs** — `MusicPage` tabs/segments (Songs/Albums/Artists via NavigationView or
   Pivot/TabView? audit upstream layout), `SongsPage`: song list with columns/captions (title, album, artist, duration,
   track number, format badges?), group headers? (audit), sort selector honoring `Values/Songs/SortOrder`
   (persisted via SettingsContext; UI options list from upstream), shuffle/play-all/enqueue actions, multi-select.
2. **T7.4.2 Albums & Artists** — `AlbumsPage`: grid/list of album cards (artwork, title, artist, year?, sorting by
   `Values/Albums/SortOrder` Title/Artist/Year/DateAdded? audit), group/letter headers if upstream; `ArtistsPage`:
   artist cards (PersonPicture with photo or initials, name, song/album counts?) + "Unknown Artist"/"Unknown Album"
   buckets; alphabet jump list? (audit).
3. **T7.4.3 AlbumDetails & ArtistDetails** — header (album art, title, artist link, year/genre/duration/song count,
   Play/Shuffle/Enqueue buttons), track list with track numbers, disc grouping if any?, selection/context menus;
   ArtistDetails: artist header, top songs?, albums grid, play/shuffle all, links to album details; back navigation and
   parameter passing; unknown album/artist edge cases.
4. **T7.4.4 Tests & E2E** — port music page VM tests; E2E `music_library`: seeded tagged fixtures (various artists,
   unknown album/artist, multi-disc?), verify counts/ordering, switch sort orders and restart to confirm persistence,
   open album/artist details via injected clicks, play/shuffle, enqueue, goldens for the header layout.

### Rust deliverables
- `crates/screenbox-app/src/pages/music/*` (music_page, songs, albums, artists, album_details, artist_details),
  artwork widgets (bounded cache), scenarios + goldens.

### Verification gate
- Fixture library yields expected songs/albums/artists counts, orderings (both sort modes persisted), unknown buckets;
  detail navigation/play/enqueue verified via injected input; artwork cache bounded (stress scroll 10k songs, RSS
  within budget); goldens approved.

### Handoff & context updates
- `context/ui-design.md`: music pages layout, sort options, command matrix; `context/batch-log.md`: entry;
  `handoff/CURRENT.md`: promote P7-B5.

---

## P7-B5 — Playlists pages & dialogs

- **Depends on:** P7-B1, P3-B4 (plus P2-B4 collage service)
- **Source map:** `Screenbox/Pages/{PlaylistsPage,PlaylistDetailsPage}.xaml(.cs)`,
  `Screenbox.Core/ViewModels/{PlaylistsPageViewModel,PlaylistDetailsPageViewModel,PlaylistViewModel,
  PlaylistItemViewModel}.cs`, `Screenbox/Dialogs/*` playlist dialogs (create/rename/delete confirmation/copy? audit),
  `Screenbox/Flyouts/*` add-to-playlist, `Screenbox/Controls/MediaListViewItem` (playlist items),
  `PlaylistThumbnailService.cs`, tests `PlaylistsPageViewModelTests`, `PlaylistViewModelTests` (UI parts).

### Tasks
1. **T7.5.1 Playlists landing page** — grid of playlist cards with collage thumbnails (from P2-B4 cache, placeholder
   art while building), name, item count; "Create playlist" button; item context menu: open, play, rename, delete,
   export? (audit); create/rename dialogs with validation (empty/duplicate names? match upstream), delete confirmation;
   empty state; sorting (by last updated? audit); update live on playlist change messages.
2. **T7.5.2 Playlist details page** — header (collage/thumbnail, name, count, duration?, Play/Shuffle/Enqueue actions,
   rename shortcut?), item list with track info, missing/unavailable item state, drag reorder? (if upstream supports
   reordering — audit source), remove item, add items via add-to-playlist flyout elsewhere, context menus (play,
   enqueue, insert next, remove from playlist, properties, open location), selection bar actions; export to M3U8 via
   file save picker; playlist item playback camera.
3. **T7.5.3 Add-to-playlist flyouts & dialogs** — port shared flyout used from media lists/context menus (list existing
   playlists + "New playlist…" inline), `Notification` confirmations, thumbnail refresh hook after edits.
4. **T7.5.4 Tests & E2E** — port playlist VM tests; E2E `playlists_crud`: create → add media from music/video pages →
   open details → reorder/remove (if applicable) → export M3U8 (verify file contents) → rename → delete → restart with
   persisted playlist; assert collage generated file; goldens for landing/details/dialogs.

### Rust deliverables
- `crates/screenbox-app/src/pages/playlists/*`, playlist dialogs/flyouts in app UI, scenarios + goldens.

### Verification gate
- Full CRUD + export persist across restart; collage cache exists with expected 400×400 JPEG for 1–4 artworks;
  add-to-playlist from another page works; missing media handling graceful; E2E + goldens pass.

### Handoff & context updates
- `context/ui-design.md`: playlist layouts, dialogs, command matrix; `context/persistence.md`: export format examples;
  `context/batch-log.md`: entry; `handoff/CURRENT.md`: promote P7-B6.

---

## P7-B6 — Search experience

- **Depends on:** P7-B1, P3-B5
- **Source map:** `Screenbox/Pages/SearchResultPage.xaml(.cs)` + `SearchResultPage{Music,Videos,Playlists}...` (audit
  the 6 search pages: `Screenbox/Pages/Search/*`), `Screenbox.Core/ViewModels/SearchResultPageViewModel.cs` + derived,
  `Screenbox/Controls/AutoSuggestBox` usage in `MainPage.xaml`, `SearchService.cs`, `SearchSuggestionType`,
  `Screenbox.Strings` search keys, `KeyboardResources.resw` (Ctrl+F).

### Tasks
1. **T7.6.1 Search box integration** — port shell `AutoSuggestBox`: focus shortcut `Ctrl+F`, placeholder, clear button,
   suggestions dropdown (history/recent? + typed suggestions from `SearchService`: songs/artists/albums/playlists/
   videos per enum), keyboard navigation (Up/Down/Enter/Escape), query submit navigation, debounce/async cancellation
   for live suggestions.
2. **T7.6.2 Search results pages** — port landing "all results" page with grouped sections (Top/See all per category)
   and category-specific result pages (Music/Songs/Albums/Artists/Videos/Playlists per upstream 6 pages); item
   templates reuse library widgets; result click semantics (play single, open details/page, play playlist/album),
   context menus, selection/play/enqueue actions, empty state ("no results"), loading state, query echoed in header/
   back behavior, filters/tabs if any.
3. **T7.6.3 Suggestion actions** — suggestion click behavior (search query vs direct navigation: e.g. artist suggestion
   opens artist details? audit upstream `SearchResultPageViewModel`/suggestion handler), history storage if upstream
   keeps recent searches (audit; if stored, persistence via settings/DB).
4. **T7.6.4 Tests & E2E** — port search VM tests; E2E `search_flow`: Ctrl+F type query via injected text → verify
   suggestions → Enter → results page with seeded hits per category → open category page → play result → Escape/back
   clears query; empty/no-result case; goldens.

### Rust deliverables
- `crates/screenbox-app/src/pages/search/*`, autosuggest wiring, scenarios + goldens.

### Verification gate
- Typed input through injected X11 keyboard events works (including unicode via keysym mapping); suggestions and all
  category pages match fixture data; result actions work; search speed within budget for 50k fixture; goldens pass.

### Handoff & context updates
- `context/ui-design.md`: search page layout + suggestion behavior; `context/batch-log.md`: entry;
  `handoff/CURRENT.md`: promote P7-B7.

---

## P7-B7 — Network page & streaming

- **Depends on:** P7-B1, P4-B4, P8-B3 (P8-B3 network shares contract can be stubbed behind a trait until P8-B3 if
  scheduling forces it, but the final gate requires P8-B3 DONE; see BATCH_INDEX)
- **Source map:** `Screenbox/Pages/NetworkPage.xaml(.cs)`, `NetworkPageViewModel.cs`, `OpenUrlCommand.cs` /
  `OpenUrlDialog`, `VlcLoginDialog` integration (`CastService`? `VlcMediaPlayer`), `Screenbox.Core/Services/`
  network-related (`CastService`? `RendererWatcher` for network?), `Screenbox/Dialogs/*` network login, strings
  `Network*`, `OpenUrl*`, tests if any.

### Tasks
1. **T7.7.1 Network page layout** — port upstream Network page: network locations/shares list (browse discovered
   shares / recently opened URLs per P8-B3), "Open network stream" action, URL entry, empty/loading/error states,
   context menus (open, remove from recents?, properties?).
2. **T7.7.2 Open URL flow** — `OpenUrlDialog`/inline entry: URL validation/normalization, display name, optional
   username/password for authenticated streams (maps to libvlc options / login dialog), "Play" action enqueues and
   starts playback via `QueueOrigin` URI source; error notification on invalid URL / unreachable stream; history
   persistence if upstream stores it.
3. **T7.7.3 Streaming UX** — buffering progress indicator (libvlc buffering events already in P4), delay/connection
   error notifications, stream title from metadata, login dialog handling triggered by libvlc (uses P4 dialog handler +
   login dialog UI), cancel/stop.
4. **T7.7.4 Tests & E2E** — use `scripts/serve_fixtures.py` local HTTP range server for deterministic streaming:
   E2E `network_stream`: open URL via injected input → plays in player → seek/pause → bad URL shows error InfoBar;
   authenticated fixture? (HTTP basic/digest if server supports; otherwise test login dialog via stub in unit tests);
   SMB discovery tests deferred to P8-B3, verify graceful empty/error state.

### Rust deliverables
- `crates/screenbox-app/src/pages/network.rs`, open-url dialog, scenarios + goldens.

### Verification gate
- Local HTTP fixture stream plays, seeks, pauses and ends with correct state/notifications; URL validation tests pass;
  bad URL error path verified; network page navigation via shell works; E2E + goldens pass.

### Handoff & context updates
- `context/ui-design.md`: network page + Open URL dialog; `context/playback.md`: streaming/buffering/login behavior;
  `context/batch-log.md`: entry; `handoff/CURRENT.md`: promote P7-B8.

---

## P7-B8 — Play queue UI

- **Depends on:** P7-B1, P4-B6
- **Source map:** `Screenbox/Pages/PlayQueuePage.xaml(.cs)`, `Screenbox/Controls/PlayQueueControl.xaml(.cs)`,
  `Screenbox/Flyouts/PlayQueuePanel` (audit `PlayQueuePanel.xaml` / flyout), `PlayQueuePageViewModel.cs`,
  `PlayQueuePanelViewModel.cs`, `QueueItemViewModel.cs`, `PlayQueueContext`, `PlayQueueCoordinator`,
  `Screenbox/Strings/en-US/KeyboardResources.resw` queue keys.

### Tasks
1. **T7.8.1 Play queue page** — port layout: header (title, count/duration?, Play/Shuffle?, clear queue action,
   repeat/shuffle toggles?), virtualized list of queue items with per-slot identity, currently-playing indicator/
   highlight, origin badges (queue item `Origin` tooltip/label if shown upstream), drag reorder (if upstream supports
   reorder in page/control — audit), remove item, insert next, context menus (play, remove, insert next?, properties,
   open file location, add to playlist?), selection bar multi-select actions (remove selected, enqueue?), keyboard
   navigation and accelerators (play/pause, next/prev, delete?).
2. **T7.8.2 Queue panel/flyout** — port the compact queue flyout/panel opened from player controls (if upstream has
   one): shows queue list near current item, click to jump, close behavior, updates live.
3. **T7.8.3 Playback state reflection** — bind queue context events: current item change, shuffle/repeat state,
   can-navigate states, duration recomputation when queue changes, badge updates (queue item play/pause toggles only
   current slot), scroll current item into view, drag-drop of media into queue (if supported).
4. **T7.8.4 Tests & E2E** — port remaining page/panel VM tests; E2E `play_queue`: enqueue album + single media →
   open play queue page → jump to item → verify player current item changed → remove current (next becomes current) →
   insert next → toggle shuffle/repeat via UI → reorder (if supported) → clear queue; check empty state; goldens.

### Rust deliverables
- `crates/screenbox-app/src/pages/queue.rs` + queue panel/flyout, scenarios + goldens.

### Verification gate
- Every queue mutation through UI produces the same coordinator state as headless tests; badges/current-row highlight
  correct with duplicate media slots; large queue (1k) scrolls ≥ 58 fps; E2E + goldens pass.

### Handoff & context updates
- `context/ui-design.md`: queue page/panel layout + commands; `context/batch-log.md`: entry;
  `handoff/CURRENT.md`: promote P7-B9.

---

## P7-B9 — Settings page

- **Depends on:** P7-B1, P3-B3
- **Source map:** `Screenbox/Pages/SettingsPage.xaml(.cs)` (814 lines), `SettingsPageViewModel.cs` (416 lines),
  all 4 Settings contexts, `Screenbox/Dialogs/VlcLoginDialog`? (no), `Screenbox.Core/Helpers/FilesHelpers.cs`
  folder picker for frame capture folder, `LivelyPath` setting, `Values/GlobalArguments` validation, tests
  `SettingsPageViewModelTests`? (audit), strings in `Resources.resw` settings keys.

### Tasks
1. **T7.9.1 Settings layout** — port `SettingsPage.xaml` exactly: sections and order for General, Library (Music),
   Video/Player, Playback (Audio & subtitle?), Advanced; every item's control type (ToggleSwitch, ComboBox, Slider,
   TextBox for folder/args, number box/step for seek steps/hide delay), description/help text, icons, "restart required"
   indicators, expander/advanced sections, reset/feedback links? (audit); settings search? (if upstream has none, skip).
2. **T7.9.2 Bind to settings contexts** — each control two-way binds to its `SettingsContext` key with exact
   conversion (enum mappings from P3-B3, clamp rules e.g. volume max, step ranges); live effects where upstream applies
   immediately (theme, captions visibility, etc.); relaunch-required prompt/
   InfoBar where applicable; folder picker for frame capture folder + revert-to-default; Lively path picker/validator;
   advanced mode toggle reveals advanced items; global arguments validation/apply.
3. **T7.9.3 Language & theme controls** — theme combo (Light/Dark/System) always. The language control is **hidden
   while only `en-US` ships** (a one-entry picker is noise); `screenbox-i18n::SUPPORTED_LOCALES` drives it, so it
   appears automatically when a second `resources/<locale>/` directory is added. No language switch/RTL E2E is
   required in this phase.
4. **T7.9.4 Tests & E2E** — port SettingsPageViewModel tests; exhaustive binding test (each descriptor → control
   exists & default displayed); E2E `settings_page`: open Settings via sidebar, scroll sections, toggle ShowRecent,
   change theme, adjust volume/repeat defaults, change seek steps, set frame capture folder, restart and verify
   persistence; screenshots of every section light/dark.

### Rust deliverables
- `crates/screenbox-app/src/pages/settings.rs` (+ section widgets), scenarios + goldens.

### Verification gate
- Every settings key is reachable in UI and verified by injected input; changes persist across restart (except
  documented live-only/relaunch-required); theme and locale switch without restart; relaunch-required prompts match
  upstream; goldens for all sections pass.

### Handoff & context updates
- `context/persistence.md`: settings UI mapping table finalized; `context/ui-design.md`: settings layout sections;
  `context/batch-log.md`: entry; `handoff/CURRENT.md`: promote P7-B10.

---

## P7-B10 — Player page & playback surface

- **Depends on:** P7-B1, P4-B5, P4-B6
- **Source map:** `Screenbox/Pages/PlayerPage.xaml(.cs)` (1,049 lines XAML + code-behind), `PlayerPageViewModel.cs`
  (888), `PlayerElement.xaml(.cs)`, `PlayerElementViewModel.cs` (586), `Screenbox.Core/Services/WindowService.cs`,
  `Screenbox.Core/Helpers/DisplayRequestTracker.cs` (used), `Screenbox/Controls/PlayerControls.xaml` (integration
  surface), `Screenbox/Flyouts/MediaMenuFlyout` (integration surface), `Screenbox.Strings` player keys, tests
  `PlayerPageViewModelTests`? `PlayerElementViewModel` tests? (audit).

### Tasks
1. **T7.10.1 Player page layout & modes** — port full `PlayerPage.xaml`: video surface host (`VideoSurface` from
   P4-B5), overlays (top command bar with back, title/artist, menu items; center play/pause & skip controls? timer
   overlays; bottom `PlayerControls` container; separation of controls layer above video and handling of mouse move/
   visibility), audio-only mode (album art/visualizer placeholder + metadata + controls), visualizer background slot,
   compact/mini/fullscreen layouts, adaptive visual states for window size, backdrop/acrylic gradient per upstream,
   placeholder state (no media), loading/buffering overlay, error state.
2. **T7.10.2 Page/view-model logic** — port `PlayerPageViewModel` behaviors not yet in P5-B3: open/collapse player
   (normal ↔ mini/fullscreen), controls auto-hide timer (`Player/ControlsHideDelay`, ShowControls setting, pause on
   hover/open flyout), mouse movement/pointer hover wake, OSD interactions, `PlaybackSessionViewModel` commands,
   window title updates, media title/artist/metadata binding, video resize behavior (`Player/AutoResize` options:
   window sizes to video dims per option on media open/resize — implement using `WindowService`, exact behavior from
   source), background playback when navigating away, closing player stops/keeps queue per upstream, hardware
   back/escape behavior, display sleep inhibitor start/stop, App lifecycle pause? (desktop: no suspend; keep playing).
3. **T7.10.3 PlayerElement behaviors** — port `PlayerElement.xaml.cs` logic: pointer/touch gestures (tap, double-tap
   fullscreen, swipe/slide via TouchpadHelper from P6-B3, press-and-hold speed, hold timer semantics), pointer
   hiding with controls, focus handling, video surface sizing/aspect/letterboxing, fullscreen toggle on double click,
   drag/drop files onto player, click-to-pause setting? (audit).
4. **T7.10.4 Fullscreen/PiP/mini window transitions** — wire `WindowService` modes (from P6-B4) to player page
   commands/accelerators (`F`/`F11`, Escape, `Ctrl+M` PiP/compact overlay), remember window geometry, video surface
   re-create on window switch, visualizer/Lively background pause when window hidden/minimized, mini-bar behavior.
5. **T7.10.5 Tests & E2E** — port PlayerPage/Element VM tests; E2E `player_core`: play fixture video → surface shows
   frames (screenshot pixel/variance check or app frame counter marker) → mouse move shows controls → auto-hide after
   configured delay → navigate away/back (playback continues) → fullscreen/resize → PiP/compact overlay → Escape/
   close; play audio-only file shows metadata/art layout; verify display inhibitor D-Bus mock called; measure RSS/FPS.

### Rust deliverables
- `crates/screenbox-app/src/player/{page,surface,element,mode_transitions}.rs`, scenarios + goldens + perf capture.

### Verification gate
- Video and audio-only playback render correctly in all modes via injected input; auto-hide/gesture/fullscreen/PiP
  behaviors match upstream; playback continues across page navigation; frame timings/RSS within budgets; E2E + goldens
  pass on Wayland and X11.

### Handoff & context updates
- `context/ui-design.md`: player page layout/overlay/visual states, gesture table, mode transitions;
  `context/performance.md`: playback baseline numbers; `context/batch-log.md`: entry;
  `handoff/CURRENT.md`: promote P7-B11.

---

## P7-B11 — Player controls, pickers & OSD

- **Depends on:** P7-B10
- **Source map:** `Screenbox/Controls/{PlayerControls,SeekBar,VolumeControl,ChapterPicker,PlaybackSpeedControl?,
  TimeDisplay,CompositeTrackPicker,TrackPicker?,AudioVisualSelector?}.xaml(.cs)`,
  `PlayerControlsViewModel.cs` (443), `SeekBarViewModel.cs` (476), `VolumeViewModel`, `PlaybackSessionViewModel`,
  `ChapterViewModel`, `CompositeTrackPickerViewModel`, `ChapterHelper`, `SystemMediaTransportControlsService`
  (integration), `PlayerControls.xaml` context menu/flyouts, `Messages/{ChangeTimeRequestMessage,
  ChangeVolumeRequestMessage,ChangePlaybackRateRequestMessage,PlayerOsdUpdateMessage,OverrideControlsHideDelayMessage,
  TrackNavigationMessage,...}`, tests for these VMs.

### Tasks
1. **T7.11.1 Transport control bar** — port `PlayerControls` layout: play/pause, previous/next, seek bar with
   buffering/chapter markers/hover time preview/seek percentage tooltip, current/total (or remaining) time display
   (toggle via `ShowRemainingTime`), volume button + slider popup (mute state, max volume boost setting), playback
   rate control, shuffle/repeat toggles, subtitle/audio track picker buttons, chapter picker (when chapters & setting),
   fullscreen/PiP/compact overlay toggle, more-options button (MediaMenuFlyout host), visualizer/audio-only toggle?
   (audit exact items/ordering/glyph/icons/tooltips/hotkey hint texts), compact-width overflow behavior.
2. **T7.11.2 State & interactions** — port `SeekBarViewModel`: drag/scrub preview, seek on release/throttle,
   chapter boundaries? (snap? audit), keyboard arrows/J/L/Home/End/numpad percent via P6-B3, buffering indicator;
   `VolumeViewModel`: slider drag, mute toggle `M`, keyboard +/-/Up/Down steps, max volume mapping, Sync with player
   events; transport action enablement (canSeek/canPause/canNext/canPrevious, no media state); repeat/shuffle context
   toggles; rate menu/picker presets (0.5x–2x? audit) and custom selection; time display formatting via i18n.
3. **T7.11.3 Track & chapter pickers** — `CompositeTrackPicker` (audio/subtitle list, "None/Off", track names/
   languages, checkmark current, keyboard/mouse selection, click-outside close, no-tracks state), `ChapterPicker`
   (chapter titles + timestamps, current highlight, click seek; sanitized titles via `ChapterHelper`),
   `PlaybackSpeedControl`; update live on `ESAdded/ESSelected` events.
4. **T7.11.4 OSD** — port `PlayerOsdUpdateMessage` handling: transient OSD (volume changes, seek jumps, mute, speed,
   track changes, gesture feedback), placement/animation, timers via P1-B2 Timer, `OverrideControlsHideDelayMessage`
   for UI-opened menus; timeChangeOverrideMessage during dragging.
5. **T7.11.5 Tests & E2E** — port SeekBar/PlayerControls/Volume/Chapter VM tests; E2E `player_controls`: with MKV
   fixture (2 audio, 2 subtitle tracks, chapters) → play → click/drag seek bar to 50% (verify time/log), volume
   up/down + mute with keys and slider drag, speed change, switch audio/subtitle via picker, pick chapter, toggle
   repeat/shuffle, toggle remaining time, verify OSD appearances in screenshots/log, auto-hide overrides while menu
   open; goldens.

### Rust deliverables
- `crates/screenbox-app/src/player/controls/*`, picker widgets + OSD, scenarios + goldens.

### Verification gate
- All control actions change player state and reflect external changes (MPRIS/keys) correctly; seek UI responds ≤ 50 ms
  and completes ≤ 250 ms; OSD timers/visibility behave like upstream; chapter/track picker matrices pass for fixture;
  E2E + goldens pass.

### Handoff & context updates
- `context/ui-design.md`: controls layout matrix, picker/OSD behavior, tooltip/hotkey labels;
  `context/playback.md`: rate/volume/delay conversion rules used by controls; `context/batch-log.md`: entry;
  `handoff/CURRENT.md`: promote P7-B12.

---

## P7-B12 — Player menus, dialogs & actions

- **Depends on:** P7-B10, P7-B11
- **Source map:** `Screenbox/Flyouts/MediaMenuFlyout.xaml(.cs)`, `Screenbox/Pages/PlayerPage.xaml(.menu items)`,
  `Screenbox/Dialogs/{PropertiesDialog,SetOptionsDialog,VlcLoginDialog,PlaylistDialogs...}.xaml(.cs)`,
  `Screenbox/Commands/{ShowPropertiesCommand,OpenWithCommand,OpenInFileExplorerCommand,SetPlaybackOptionsCommand,
  SetPlaybackRate..., Copy..., Frame..., ...}` (7 commands/518 lines — audit all), `Screenbox/Controls/PropertiesView.xaml`,
  `Screenbox/ViewModels/PropertyViewModel`, `PlayerPageViewModel` menu handlers, `MediaMenuFlyout` open-in-explorer F3/
  properties Ctrl+I accelerators, `Frame capture` feature (`PlayerPageViewModel`/`PlayerPage`), `CaptureFrameCommand`?,
  `SetOptionsDialog` + `VlcArgumentHelper`, `VlcLoginDialog` + login message handler, strings in
  `Resources.resw` menu/dialog/property labels, tests `PropertyViewModelTests`, `SetOptionsDialog*`? (audit).

### Tasks
1. **T7.12.1 Media context/menu flyout** — port `MediaMenuFlyout` items and visibility rules for player vs library
   items: Play/Pause?, Enqueue/Insert next? (per surface), Add to playlist, Properties (Ctrl+I), Open in File Explorer
   (F3; Linux `FileManager1`/`xdg-open`), Open with (Linux submenu of associated apps / xdg-open default), Set playback
   options (VLC options dialog), subtitle loading? (load external subtitle? audit), Frame capture (snapshot/save frame
   folder), copy title/path?, remove from playlist/recent/queue depending on context, selection actions (multi-select),
   open in new window?; icons, separators, accelerator labels, dynamic enable states; Android/Xbox-only items dropped
   with parity note.
2. **T7.12.2 Properties dialog** — port `PropertiesDialog`/`PropertiesView`/`PropertyViewModel`/`ShowPropertiesCommand`:
   metadata sections (title, artist, album, year, genre, duration, resolution, bitrate, file path/size, added date,
   track info, video/audio/subtitle streams?), copy values, scrollable layout, async loading with close handling,
   multi-select behavior (what upstream shows), keyboard/mouse, dialog sizing.
3. **T7.12.3 Playback options dialog** — port `SetOptionsDialog` + `UpdateMediaOptionsMessage` flow: edit libvlc media
   options string (validated via `VlcArgumentHelper`), apply to current item without interruptions per upstream,
   reset to empty; persisted? (options live on `MediaViewModel.Options` session-only per ADR).
4. **T7.12.4 Login dialog & frame capture** — port `VlcLoginDialog` modal triggered by libvlc login callback (title,
   username/password fields, remember? audit, OK/Cancel, returns result to dialog handler with timeout behavior);
   frame capture: snapshot via libvlc `TryTakeSnapshot` into configured folder (default Pictures), filename convention
   (timestamp from source), folder token/path validation flow (`IFilesService.SetFrameCaptureFolder`), save-selection
   dialog? (audit: maybe shows file picker when folder not set), success/error notification with "Open folder" action,
   `OpenInFileExplorer` command reuse.
5. **T7.12.5 Tests & E2E** — port property/command tests; E2E `player_actions`: during playback open media menu →
   properties dialog shows fixture metadata & streams → close; set options (e.g. `:start-time=1`? or invalid string
   validation) → apply; capture frame → file exists in test folder with valid JPEG/PNG dimensions → open folder stub
   log; Load external subtitle path (fixture) → applies; context menu on library item vs player item visibility matrix;
   goldens for menu/dialogs.

### Rust deliverables
- `crates/screenbox-app/src/player/actions/*`, dialogs (`properties`, `set_options`, `login`), capture flow,
  scenarios + goldens.

### Verification gate
- Menu visibility/action matrix verified per surface; all dialogs keyboard-operable and match goldens; options apply
  correctly; frame capture writes valid image and notification action works; login dialog round-trips through dialog
  handler test; E2E + goldens pass.

### Handoff & context updates
- `context/ui-design.md`: menu item matrix, dialogs specs, capture flow; `context/playback.md`: media-option update
  protocol, snapshot API behavior on libvlc 4; `context/batch-log.md`: entry; `handoff/CURRENT.md`: promote P7-B13.

---

## P7-B13 — Visualizer & Lively-equivalent backgrounds

- **Depends on:** P7-B10
- **Source map:** `Screenbox/Assets/Visualizers/Music Tunnel/**` (three.js bundle HTML/JS/CSS + license files),
  `Screenbox/Controls/AudioVisualSelector.xaml(.cs)`? + `Lively*` controls, `Screenbox.Lively/*` (13 files, 923 lines),
  `Screenbox.Core/Services/{LivelyWallpaperService?}` (audit exact service names), `PlayerSettingsContext` Lively path/
  advanced video upscale settings, `PlayerPage.xaml` visualizer/Lively host, `LivelyWebWallpaperPlayer`,
  `Screenbox.Core.Tests` relevant tests (if any), `PRIVACY`/license notes for Music Tunnel assets.

### Tasks
1. **T7.13.1 Visualizer selection UX** — port `AudioVisualSelector` control and its flyout/list (available visualizers:
   Music Tunnel / album art / none? audit exact options), persisted setting key, availability rules (audio-only mode?
   always in player background), keyboard/mouse selection, thumbnails/icons, tooltips.
2. **T7.13.2 Music Tunnel renderer** — execute the shipped Music Tunnel visualizer on Linux: decide between embedding a
   webview (e.g. `wry`/`webkit2gtk` WebKitGTK, heavy RSS — measure) vs porting the WebGL/three.js scene to wgpu
   (preferred for memory/performance if practical) vs running the HTML in an isolated GPU/offscreen context sharing
   audio analysis data. Requirements: audio spectrum data from playback (libvlc lacks direct PCM tap? need audio tap:
   document libvlc 4 audio callbacks / `vmem`-like audio output `libvlc_audio_set_callbacks` to capture PCM for FFT, or
   route audio through our own pipeline; measure CPU), shader look parity (colors/particles/tunnel geometry/fps),
   pause when hidden/player closed, low-power fallback, screenshot golden at fixed audio test pattern (deterministic
   synthetic spectrum test mode for golden). Record chosen approach + license notes (three.js MIT? check bundle
   license files) in `THIRD_PARTY.md`/`context/playback.md`.
3. **T7.13.3 Background provider abstraction (Lively equivalent, ADR-R7)** — implement a `VisualizerBackground` trait
   with Linux backends: in-app GPU visualizer (default, covers normal player background + desktop wallpaper window
   option), album-art fallback, static/color fallback; settings UI (`Player/Lively/Path` reused for custom
   background/video folder or hidden/documented as platform difference; advanced upscale setting applied to background
   rendering quality if relevant); wallpaper mode (borderless bottom-most window on X11/Wayland per compositor
   capabilities — document Hyprland/Sway layer-shell support vs GNOME/KDE limitations).
4. **T7.13.4 Audio tap & visualizer data** — capture PCM from libvlc (or decoded source via our audio path) into
   reusable ring buffer, FFT bands with smoothing, feed visualizer without allocation in render loop; fallback to
   inactive visualizer when no audio/video playing; CPU/RSS budgets.
5. **T7.13.5 Tests & E2E** — deterministic visualizer frame test with synthetic spectrum; E2E `visualizer`: play
   audio fixture with visualizer enabled → screenshots show non-static visualizer frames (compare variance) → switch
   visualizer option → pause/stop idles background; clock RSS/CPU while playing audio with visualizer; goldens.

### Rust deliverables
- `crates/screenbox-app/src/visualizer/{mod,selection,music_tunnel,bg_provider,audio_tap,fft}.rs`, assets + license
  notes, scenarios + goldens.

### Verification gate
- Visualizer renders at ≥ 60 fps (or capped 30 if upstream caps) with CPU/RSS within budgets; audio-reactive frames
  verified deterministically; selection persists; pause/stop/visibility handling correct; background/wallpaper mode
  documented with compositor support matrix; goldens pass; no leaked webview processes if webview path chosen.

### Handoff & context updates
- `context/playback.md` + `context/architecture.md`: audio tap and visualizer data flow; `context/ui-design.md`:
  visualizer UX/options; `context/performance.md`: visualizer CPU/RSS/frame baseline; `THIRD_PARTY.md` updated;
  `context/batch-log.md`: entry; `handoff/phase-07.md`: phase complete; `handoff/CURRENT.md`: promote P8-B1.
