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
(b) add at least one scripted input-injection scenario under `tests/e2e/` with deterministic fixtures, (c) record visual verification notes in chat (no screenshot files/goldens per the
2026-12-23 user rule; the user reviews component visuals), (d) record measured RSS/frame-time in `context/performance.md` if the batch adds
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
- **Source map:** `Screenbox/App.xaml.cs` (startup/activation/DI map/OnSuspending), `Screenbox.Core/Common/ServiceHelpers.cs`
  (full service/VM graph: `PopulateCoreServices`), `Screenbox.Core/ViewModels/MainPageViewModel.cs` (shell bindings,
  `FetchLibraries`, search, gamepad, DnD), `Screenbox/Pages/MainPage.xaml(.cs)` (`MainPage_Loaded`, notification host
  lines 238-244, `ErrorInfo`), `Screenbox/Controls/NotificationView.xaml(.cs)`, `NotificationViewModel.cs`,
  `Messages/NotificationMessage.cs`, `Messages/CloseNotificationMessage.cs`, `Enums/NotificationKind.cs`,
  `Enums/NotificationLevel.cs`, `Messages/SuspendingMessage.cs`, `Screenbox.Core/Coordinators/*` startup methods,
  `Screenbox.Core/Services/{LibraryService,PlaylistService,RecentMediaService,...}`, `Screenbox.Core/Contexts/*`,
  `Screenbox/Strings/en-US/Resources.resw` notification/message keys, `KeyboardResources.resw` keys. Upstream ref
  `e267e222`.

### Tasks
1. **T7.1.1 Production composition root** — build the real app service graph in `crates/screenbox-app` from the
   P1-B3 registry: XDG DB + migrations, settings store + all settings contexts, media/metadata services, libvlc
   `PlayerService` + playback contexts, coordinators (library/recent/playlist/queue), all page/viewmodel services
   with upstream **transient** lifetime (shared contexts/singletons per `ServiceHelpers.cs`), navigation service with
   the 22-row VM→page map, window service, notification service, telemetry (opt-in per P0/P10). Startup order mirrors
   upstream `App.OnLaunched`: init root frame/theme → initialize libvlc → kick off DB `InitializeAsync` (log and
   continue on DB error; do not block first frame) → navigate MainPage(parameter true when launched with files) or
   normal → activate/show after first frame → if not player-visible, `FetchLibraries()` in background. Keep headless
   `SCREENBOX_TEST`/isolated-XDG hooks and a test composition root with fakes for non-criteria hardware. No fake data
   in the production app path.
2. **T7.1.2 MainPageViewModel & shell bindings** — bind NavigationView items (visible/enabled per context), pane
   open state (two-way), current page/header resolution via NavigationService/Frame events, player mini-bar/restore
   state (`PlayerVisible` tied to `PlayerVisibility == Visible`; mini placeholder from P6-B4 replaced per P7-B10 when
   that batch arrives), shell search box (P6-B4 contract with real SearchService), notification host area,
   critical-error state (`CriticalErrorMessage`/`HasCriticalError`), gamepad shell handlers (P6-B3 table),
   drag/drop (`DragDropMessage`), and app lifecycle: close/`SIGTERM`/`SIGINT` intercept → flush DB WAL checkpoint,
   save playback progress/queue/settings via the same `SuspendingMessage` responders upstream uses, stop watchers/
   timers/libvlc, release display inhibitor, exit 0 (clean fallback if a responder hangs/errors with timeout); no
   crash/hang on second close signal.
3. **T7.1.3 Notifications** — port `NotificationView`/`NotificationViewModel` and message contracts exactly: one
   current in-app notification (new message replaces current after reset), InfoBar rendering with severity map
   Info→Informational, Success→Success, Warning→Warning, Error→Error; per-kind title/message/action rendering from
   en-US resource keys (table in contract); close button/CloseNotificationMessage; timers/durations; action buttons;
   host placement/max width/acoustic styling; queue behavior (single-slot replacement, no stacking) and resume
   guard; tests for every NotificationKind/action, durations, replacement, close, timer cancellation, actions.
4. **T7.1.4 Activation & CLI args** — file/URI activation entry path from upstream `OnFileActivated`/`OnLaunched`:
   activate existing/new window, if not MainPage navigate MainPage with `playFilesOnStart=true`, then
   `PlayFilesAsync(files, queueService, EnqueueAllFilesInFolder, neighboringFilesQuery)`; folders/multiple files,
   unsupported entries filtered/logged, failure notifications; `--geometry`, E2E markers (`SCREENBOX_TEST`,
   `SBX_E2E`), isolated XDG dirs, fast-animation flag, startup timing markers, initial window shown after first
   rendered frame; clean handling of second launch (forward hook completed in P8-B2); no prelaunch/xbox-only code.
5. **T7.1.5 E2E** — scenario `shell_startup`: launch with isolated data dir → wait ready marker → verify Home route
   (placeholder until P7-B2 if run before) → navigate sidebar via injected click and Ctrl+shortcut → trigger
   notification (deterministic fixture/message hook, e.g. library scan access error or invalid open-file) → assert
   InfoBar title/message/severity/action → action/close/auto-dismiss timing with fake clock or fast timers → screenshot;
   SIGTERM/close cleanly and assert DB progress flush/WAL checkpoint marker; repeat with seeded library and recent
   playlist data ensuring startup library fetch order markers (music/videos/playlists then playlists again then recent
   force reload).

### Behavioral contracts
- **Startup sequence/state.** No splash screen upstream; window becomes visible after the first frame renders
  (avoid white flash) and shows Home shell or player overlay on file activation. While background startup runs:
  shell is interactive; library lists show loading/empty states owned by page batches (not a blocking splash); DB
  init failure logs error and continues (ZDP: app usable, notifications may report errors); libvlc init failure
  surfaces `CriticalErrorMessage` + critical-error UI (P6-B4) or `InitializationFailed` notification where upstream
  does; plugin/runtime diagnostics later (P10). First navigation: if `MainPage` loaded with no file activation and
  player not visible → navigate `home` once; if file activation → `MainPage(true)`/`PlayerPage` starts visible with
  `OnFileLaunched` preview/auto-resize flags; no duplicate Home push after player collapses (deferred dispatch on
  MainPage property change, upstream `MainPage.xaml.cs:149-165`). Startup library fetch background: `EnsureWatching`
  → parallel music/video/playlist fetches → second playlist fetch after libraries → recent media force reload;
  per-library failures emit exactly one Error notification (UnauthorizedAccess → kind MusicLibraryAccessDenied/
  VideosLibraryAccessDenied; other exception → kind None with message), playlist load failures log per playlist and
  emit error notification; fetch never crashes app. Shutdown flushes DB/progress/queue/settings; second signal forces
  exit; all timers/threads joined; exit code 0.
- **Notification kinds/display (exact from NotificationView.cs/ViewModel.cs).** Single current notification:
  receiving `NotificationMessage` resets fields then sets level/kind/title/message/numeric/action and opens; named
  kind replaces title/message (missing optional args render empty, no crash); auto-close duration = Error 15 s,
  Warning 8 s, Info 5 s, Success 5 s, other 8 s; `DurationOverride` wins; timer resets on replacement (debounce = new
  close deadline); closing via Close button sends `CloseNotificationMessage`/closes and cancels timer; receiving
  `CloseNotificationMessage` closes; **ResumePosition guard**: if kind `ResumePosition` and current severity Error
  and currently open, new message is ignored (do not overwrite an error with resume prompt); replacement of any
  other kind resets previous action/title/message/numeric fields so stale values never leak. Kind table:
  - `None`: title = message.Title, message = message.Message (caller supplied), informational default unless level.
  - `MusicLibraryAccessDenied`/`PicturesLibraryAccessDenied`/`VideosLibraryAccessDenied`: title
    `AccessDeniedMusicLibraryTitle`/`AccessDeniedPicturesLibraryTitle`/`AccessDeniedVideosLibraryTitle`; message
    `AccessDeniedMessage`; action HyperlinkButton `OpenPrivacySettingsButtonText` + trailing glyph `E8A7` 12 pt,
    margin 8,1.95,0,0.9, mirrored; upstream opens `ms-settings:privacy-*`; Linux substitution navigates to app
    Settings route (P7-B9) and records parity deviation (no Windows privacy pane).
  - `InitializationFailed`, `FileOpenFailed`, `FolderAddFailed`, `MediaLoadFailed`, `SubtitleLoadFailed`,
    `FrameSaveFailed`: titles `FailedToInitializeNotificationTitle`, `FailedToOpenFilesNotificationTitle`,
    `FailedToAddFolderNotificationTitle`, `FailedToLoadMediaNotificationTitle`, `FailedToLoadSubtitleNotificationTitle`,
    `FailedToSaveFrameNotificationTitle`; message = caller message; no default action.
  - `SubtitleAdded`: title `SubtitleAddedNotificationTitle`, message caller message (filename); no action.
  - `FrameSaved`: title `FrameSavedNotificationTitle`, message generated? (NotificationView doesn't override message
    except falls through `_ => null`; preserve upstream — verify caller sets message); action HyperlinkButton with
    caller `ActionContent` + trailing `E8A7`, executes caller `ActionCommand` (P7-B12 open folder), does not
    auto-close until timeout/close unless command closes.
  - `PlaylistCreated`/`PlaylistDeleted`/`PlaylistRenamed`: titles from `PlaylistCreatedNotificationTitle(title)`/
    `PlaylistDeletedNotificationTitle(title)`/`PlaylistRenamedNotificationTitle(title)`; message null.
  - `PlaylistItemsAdded`: numericValue count + title -> `PlaylistItemsAddedNotificationTitle(count, title)`.
  - `ResumePosition`: title `ResumePositionNotificationTitle`; message? upstream falls through null (check caller);
    action Button `GoToPosition(actionContent)` invoking `ActionCommand`; usually Info/Success.
  - `PicturesLibraryAccessDenied` etc. kind list from enum; any unknown kind falls back to None/title/message.
  InfoBar: `IsOpen` two-way; Title/Message computed; Severity converted; ActionButton replaced/removed on reset;
  CloseButtonCommand calls Close; CornerRadius 8; informational background acrylic brush from
  NotificationView.xaml (dark fallback #2C2C2C tint #2C2C2C luminosity 0.96 opacity 0.15; light fallback #F9F9F9
  tint #FCFCFC luminosity 0.85 opacity 0.0; high contrast SystemColorWindowColorBrush). Host in MainPage: max width
  400, margin 10,0,10,16, right/bottom aligned; appears above content/player? if player visible hook per MainPage
  hidden state (notification host hidden behind player in upstream when PlayerVisible hides NavView.Content; player
  notifications are handled by player OSD not shell InfoBar except notifications? keep upstream host placement).
  Keyboard: InfoBar close/action reachable by Tab, Enter/Space trigger, AccessKit Alert/Status role with severity,
  accessible names from text/action label; focus not stolen when notification appears; Escape does not dismiss
  InfoBar unless focused? follow P6-B2 InfoBar contract.
- **Shell bindings/lifecycle.** Window close/SIGTERM/SIGINT triggers single ordered shutdown promise: stop accepting
  new UI actions → persist playback progress + queue snapshot/settings (same message responders as upstream
  `SuspendingMessage`) → SQLite WAL checkpoint/close → stop library watchers/timers → stop libvlc/player →
  telemetry flush if enabled → exit; errors logged, still exits within timeout; repeated signal force-quits safely.
  Critical errors (`CriticalErrorMessage` message) set `HasCriticalError=true`/message and shell shows P6-B4 error
  state; no further navigation. File activation with 1 file, multiple files, folder, mixed items, unsupported item,
  missing file, duplicate activation: route through P4/P5 `PlayFilesAsync`/`EnqueueAllFilesInFolder` semantics (no
  reimplementation in app UI); activation before initial window ready queues until shell ready; app remains
  responsive; `neighboringFilesQuery` failure logs warning and still plays files. Player mini-bar/restore shell
  placeholder from P6-B4 must reflect queue/player state enough for B1 E2E: clicking mini-bar restores player; when
  queue empty player hidden; replaced with full P7-B10 player surface. Platform integration traits for MPRIS/
  desktop notifications/single-instance are no-op/log-only in P7-B1 and replaced in P8-B1/B2 (documented, not UI
  placeholders); in-app NotificationView is the real notification path now.

### Design & icon contract
- **NotificationView/InfoBar**: InfoBar 2 pt accent severity icon/track colors per Fluent/theme tokens; rounded
  8 px overlay radius; InfoBar default title/message typography (BodyStrong title/Body message) and close button
  icon (InfoBar standard Cancel glyph); action button appended on right; informational background acrylic per
  `NotificationView.xaml:14-33` (dark/light/high-contrast values above); centered horizontal inside right-aligned
  400 px host, bottom margin 16, side margin 10; entrance/exit InfoBar animation (reduced motion instant); severity
  icons: Info `E946` (segui/Fluent info), Success check `E73E`, Warning/Error from Fluent icon register (ensure
  glyphs registered in P6-B2 icon table); trailing action glyph `E8A7` 12 pt with margin 8,1.95,0,0.9, mirrored
  RTL. Title/message strings never hardcoded; all from `Resources.resw` keys above. Action hyperlinks use
  HyperlinkButton style (accent text, trailing icon); ResumePosition action uses standard button (accent/default
  as upstream Button).
- **Shell startup visuals**: window appears only on first rendered frame; no splash/logo overlay; initial state
  matches P6-B4 shell; Home/route placeholders per P6-B4 until replaced; titlebar drag region refreshed when player
  toggles; no new icons beyond P6-B2/P6-B4 register + notification severity/trailing icon.
- **Critical error**: P6-B4 `ErrorInfo` design (Sad emoticon 128 px, Title 28/36 message, signed-out GitHub link,
  titlebar Standard 32/margin 16, NavView collapsed). Startup fatal errors route here when upstream sets
  CriticalErrorMessage (e.g. libvlc init failure message); non-fatal errors use notifications.
- **State/accessibility**: notification appears without focus steal, status role reads title/message/action; close
  button accessible name from InfoBar; action button AccessKit name includes text; timers don't animate under
  reduced motion; high contrast brushes honored; screenshots/goldens include Notification Info/Success/Warning/
  Error, action variants, critical error state, startup shell (light/dark).

### Placeholder & deferral rules
- **Real in P7-B1:** composition root/service wiring, startup sequence/background library fetch, shell bindings,
  notification system/host/actions/timers, activation/CLI hooks, lifecycle flush/shutdown, startup E2E/goldens,
  gamepad/DnD shell hooks (action targets from P6-B3). No fake services in the app path; headless fakes only in tests.
- **Still placeholders from P6-B4:** every page route not yet implemented stays its P6-B4 placeholder and is replaced
  in its owning batch (Home B2, videos B3, music B4, playlists B5, search results B6, network B7, queue B8, settings
  B9, player B10, etc.); shell navigation/search/window modes are real. Player mini bar placeholder is real enough
  for restore/collapse state until P7-B10 replaces it. **Deferred:** MPRIS/desktop notifications/GApplication single
  instance/file associations -> P8-B1/B2 (traits exposed now, no desktop UI); notification action for access-denied
  opens Settings page once P7-B9 exists — until then the action navigates the placeholder Settings route (button
  present and invokes route; no dead action); frame-save/open-folder flow -> P7-B12; playlist notifications arise as
  pages use them (kinds/actions implemented now). Resume-position prompt flow uses player progress context from
  P4/P5; if not triggered yet by P7-B1, its message path tests cover it and P7-B10 wires playback resume.

### Upstream reference method
From `/home/zain/Projects/screenbox`:
1. Startup/composition: `App.xaml.cs` (InitRootFrame 347-389, ConfigureServices 145-190, OnFileActivated 220-252,
   OnLaunched 260-292, OnSuspending 298-330, StartupInitAsync 332-345); `ServiceHelpers.cs` full graph;
   `MainPage.xaml.cs` MainPage_Loaded 96-131, ViewModel_PropertyChanged 143-166, FetchLibraries order.
2. Notifications: `NotificationView.xaml` full, `.xaml.cs` 20-140, `NotificationViewModel.cs` full,
   `NotificationMessage.cs` 1-149, `CloseNotificationMessage.cs`, `NotificationKind.cs`, `NotificationLevel.cs`;
   `MainPage.xaml:238-244` host placement; `Resources.resw` keys `AccessDenied*`, `*NotificationTitle*`,
   `OpenPrivacySettingsButtonText`, `GoToPosition`, `ResumePosition*`.
3. Lifecycle: `OnSuspending` + `SuspendingMessage` responders (`rg -n '"SuspendingMessage'` in
   `Screenbox.Core`); DB/config services from earlier phases.
4. Graph map: `graphify explain "NotificationViewModel"`, `graphify explain "NotificationView"`,
   `graphify explain "MainPageViewModel"`, `graphify explain "App"`; `graphify query "app startup notifications
   lifecycle" --budget 200`; verify refs with `rg -n`.
5. Tests/evidence: no upstream Notification/MainPage unit tests; behavior is source-derived and verified by new B1
   unit/integration tests + E2E `shell_startup`; record exact `NotificationKind` mapping table in
   `context/ui-design.md` and test every enum member.

### Rust deliverables
- `crates/screenbox-app/src/{main,app,composition,shell_bindings,notifications,lifecycle}.rs`,
  `crates/screenbox-ui/src/widgets/notification.rs` (or composed InfoBar view), `tests/e2e/scenarios/p7_b1_startup.*`,
  notifications unit/integration tests, startup/shutdown tests.

### Verification gate
- App launches to Home (placeholder or real) with empty isolated XDG dirs within cold/warm startup budget; full
  service graph resolves with real implementations; DB init failure path continues with error log/notification;
  library fetch order (music/videos/playlists then playlists then recent force reload) and notification error paths
  verified; shell navigation/shortcuts/mini placeholder work; notification matrix (all kinds/levels/actions/durations/
  duration override/replacement/close/resume guard/no stale fields) unit-tested; E2E shows InfoBar action/close/
  auto-dismiss and screenshot; SIGTERM/window close flushes DB/progress/settings with markers and exits cleanly
  (no panic/hang); file activation launches player visible/paths via PlayFilesAsync; critical error state works;
  startup/notification goldens approved light/dark; no hardcoded strings; no `Current batch/ui_components.md` edits.

### Handoff & context updates
- `context/architecture.md`: production startup sequence, service wiring map, activation/shutdown lifecycle;
  `context/ui-design.md`: notification design/kind matrix/action deviations (privacy settings link), startup visual
  notes; `context/performance.md`: first startup measurements; `context/batch-log.md`: P7-B1 entry;
  `handoff/CURRENT.md`: promote P7-B2.

---

## P7-B2 — Home page & recent cards

- **Depends on:** P7-B1, P5-B2
- **Source map:** `Screenbox/Pages/HomePage.xaml` (318 lines) + `HomePage.xaml.cs`, `Screenbox.Core/ViewModels/HomePageViewModel.cs`
  (312), `RecentMediaItemViewModel.cs`, `RecentMediaCoordinator.cs`, `RecentContext`, `SelectionViewModel.cs`,
  `Screenbox/Controls/CommonGridViewItem.xaml(.cs)`, `Templates/{RecentItemTemplateSelector,GridViewItemTemplates.xaml}`,
  `Behaviors/{MediaListViewItemBehavior,ListViewContextBehavior,ListViewSelectionBehavior,BringIntoViewWithOffsetBehavior,
  ThumbnailGridViewBehavior}.cs`, `Flyouts/MediaMenuFlyout.xaml(.cs)`, `Screenbox/Styles/ItemContainer.xaml`,
  `Screenbox/Styles/Icon.xaml`, `Screenbox/App.xaml` (CommonGridViewItem sizes/card tokens), `Strings/en-US/Resources.resw`
  Home/card/menu keys, tests `Screenbox.Core.Tests/ViewModels/HomePageViewModelTests.cs` (9 tests),
  `Coordinators/RecentMediaCoordinatorTests.cs`, `Contexts/RecentContextTests.cs`, `docs/RECENT_MEDIA_TRACKING.md`.
  Upstream ref `e267e222`.

### Tasks
1. **T7.2.1 Home layout** — port exact `HomePage.xaml` structure (no greeting text, no Playlists section — audit
   resolved): header grid row 0 (min-height 48, `TitleMediumTextBlockStyle` 32 "Home" title left; header `SplitButtonEx`
   right, standard style, FolderOpen glyph E838 + "Open file(s)", main = Open files, chevron = `OpenFlyout` with
   Open files/Open folder/Open URL; AutoFocus); Recent subheader row 1 (min-height 48, `SubtitleTextBlockStyle` 20
   "Recent" left with HeadingLevel=Level2, SelectionBar overlay when selection mode active); GridView row 2
   (`RecentFilesGridView`, margin top 16, `MediaContentPagePadding`, item container `GridViewItemMediaCardStyle`,
   `IsItemClickEnabled=True`, `SelectionMode=None`, item template selector for 5 card kinds, footer bottom reserve,
   virtualized scrollbar margin, context flyout) and empty-state Welcome ScrollViewer row 2 (`ContentUnavailableView`
   title `WelcomePanelHeader` "Welcome to Screenbox", message `WelcomePanelSubtext`, Content wave emoji U+1F44B 128 px
   `Segoe UI Emoji`-equivalent, margin 0,-16,-8,0; action accent `SplitButtonEx` Open files/flyout with FolderOpen
   glyph + label; AutoFocus). Visual states: minimal display mode reduces paddings to `ContentPageMinimalPadding` /
   `MediaContentPageMinimalPadding`, hides header button text (icon-only split button), shrinks welcome icon to 96 px
   with margin 0,0,-16,0; selection mode hides "Recent" header and shows SelectionBar and switches GridView to
   Multiple + disables item click; content states Welcome when `Recent` empty (hide header Open button,
   Recent subheader/GridView; show Welcome viewer/panel) vs normal; RTL mirrors folder-list icon. No leftover
   placeholder page: this batch replaces P6-B4 Home placeholder.
2. **T7.2.2 Card behavior** — implement 5 recent card templates on `CommonGridViewItem` with exact template fields and
   art/placeholder icons (section below): SingleMedia (`RecentMediaItemViewModel`), Album, Artist, Playlist,
   MediaCollection. Card activation: click/Enter (ListViewExtensions.Command -> `PlayCommand` with item; in selection
   mode item-click disabled); card `Play` overlay button (40×40 accent circle bottom-right margin 8, glyph play/pause
   E768/E769, hidden opacity 0 until hover, replaced by 40×40 acrylic playing badge PauseGlyph E769 when
   `IsPlaying`; visibility `CanPlay`); Play semantics: RecentMediaItem currently active -> toggle pause
   (`TogglePlayPauseMessage(false)`); paused single item in individual queue resumes without replacing queue; single
   media plays via PlayMedia; album -> PlayAlbumCommand; artist -> PlayArtistCommand; playlist -> PlayCommand;
   collection -> PlayAsync; unplayable/placeholder containers (no songs/items yet) disable Play/PlayNext/AddToQueue
   (CanExecute false), keep Remove and open-details/context actions; playing/paused badge reflects queue state for
   same item. Context menu (`MediaMenuFlyout` ItemFlyout, right-click/Shift+F10/Menu key, anchored at pointer/item):
   Play (localized Play/Pause label/icon via converter, target ContextMedia), Play next (PlayAddGlyph F5EB), Add to
   queue (PlaylistMusicAddGlyph F00C2), separator, Add to playlist submenu (for playable media; P7-B5 flyout),
   Remove from recent (Clear icon E894; calls `RemoveAsync` no confirmation), separator, Select (selection mode +
   select item), additional items shown conditionally: Show album (E93C, enabled when ContextAlbum resolves from
   album/ media/ artist? exact `ContextAlbum`/`ContextArtist`/`ContextPlaylist` rules), Show artist (E77B), Open
   playlist (PlaylistGlyph F00A8, text "Open") when ContextPlaylist; OpenWith/FileExplorer/Properties/PlaybackOptions
   items hidden on Home (no local media context binding there? verify MediaMenuFlyout visibility rules; show only
   items bound/available — explicit matrix in contract/test). Remove/clear actual actions: remove single via context
   Remove or selection bar Remove; no bulk "clear all" command exists upstream (audit resolved: remove entries
   individually or via multi-select Remove; no Clear-all UI). `General/ShowRecent=false`: Home clears Recent/empties
   -> Welcome state with accent Open split button (no Recent section); toggling it on/back to Home re-syncs recent
   list; persist across restart.
3. **T7.2.3 Live updates** — bind `RecentContext.Recent` snapshot `PropertyChangedMessage<IReadOnlyList<IRecentItem>>`
   only when sender is RecentContext; `Recent` observable sync preserves order/items without flicker (`SyncItems`);
   `OnLoaded`: if ShowRecent true sync + `recentMediaCoordinator.LoadAsync()` + `LoadDetailsAsync()` (loads
   thumbnails/details asynchronously, updates cards); if false clears; new play session prepends card; prune at 100
   (coordinator P5-B2); placeholder album/artist/playlist/media-collection cards relink to full models when libraries
   finish (`MainPageViewModel.FetchLibraries` reloads playlists then recent forceReload) and re-enable commands;
   playlist rename/delete updates via playlist context/coordinator; removing item updates snapshot/persists; card
   placeholder state while unresolved shows fallback title (Unknown Album/Unknown Artist; playlist/collection name
   from placeholder) + placeholder icon art and disabled play commands; no skeleton/loading spinner required upstream
   (empty library shows Welcome only after load; during initial load list is simply empty/syncing). Responsive: cards
   wrap in a responsive grid with fixed card width 168 / thumbnail height from `App.xaml` tokens (`CommonGridViewItemWidth`/
   `CommonGridViewItemThumbnailHeight`, 168×160 standard token; no portrait/landscape template variant upstream).
4. **T7.2.4 Tests & E2E** — port UI-binding logic of 9 `HomePageViewModelTests` (PlaySelectedNext natural forward
   order, PlaySelected multi-item origin clearing, ContextMedia album/artist/playlist resolution, Play media toggle
   only when playing individually, Recent snapshot ordering/removals, placeholder container command disable +
   remove allowed, paused media resume without replacing queue, ShowRecent disabled hides items, mixed-origin
   selected queue order); add widget-level Home tests with seeded fixtures; E2E `home_recent`: empty dir → Welcome
   screen + accent Open/OpenFlyout → seed recent of all 5 kinds via playback/library/playlist fixture → all card
   templates render labels/art/fallback icons → hover Play button → click single card plays/toggles → right-click
   context menu items (Play next/Add to queue/Remove/Show album/Show artist/Open playlist) → selection mode
   (Ctrl+A, click, select-all tri-state, Play/PlayNext/AddToQueue/Remove selected, Escape clears) → remove to empty →
   ShowRecent off/on/restart persistence → minimal width + light/dark goldens.

### Behavioral contracts
- **Card/template contract (5 kinds).**
  | Kind | Title | Caption | Art/Thumbnail | Placeholder glyph | Accessible name | Notes |
  |---|---|---|---|---|---|---|
  | Single media | `Media.Name` | `Media.Caption` | `Media.Thumbnail` | media type glyph (music E8D6/video E8B2/image E91B/doc E8A5) | `FormatAccessibleName(Name, Caption)` | 2-line title, 1-line caption; play/pause badge current queue item |
  | Album | `Name` or `UnknownAlbum` | `ArtistName` or `UnknownArtist` | `AlbumArt` | `E93C` | `FormatAccessibleName(Name, ArtistName)` | fallback texts from resources |
  | Artist | `Name` or `UnknownArtist` | none | circular avatar surface (no photo binding upstream; placeholder art) | `E77B` | `Name` | `CircularCornerRadius` 99, centered title, no caption |
  | Playlist | `Name` | `ItemsCount(n)` | `Thumbnail` collage | `PlaylistGlyph F00A8` | `FormatAccessibleName(Name, ItemsCount)` | live updates on rename/delete/add |
  | Media collection (folder/playlist file) | `Name` | `GetMediaCollectionCaption(IsPlaylistFile)` | none upstream (placeholder surface) | `ToMediaCollectionGlyph`: folder `E8B7` / playlist `F00A8` | `FormatAccessibleMediaCollectionName(Name, IsPlaylistFile)` | command enabled only when playable items resolve |
  Card layout: inner padding 4, row spacing 4; thumbnail height token, 1 px secondary border radius 8 (or 99 circle), image
  UniformToFill; placeholder fill `SolidBackgroundFillColorSecondary`, icon 56 pt secondary foreground; title
  BodyStrong 14/20 max 2 lines + overflow tooltip; caption Caption 12/16 tertiary opacity 1 line + tooltip; card width
  168, thumbnail height from token; hover card fill/border per ItemContainer; play overlay/playing badge as above;
  disabled/unplayable steps: no hover play button, no click play, context Play/Next/Queue disabled, Remove/Select still
  available; missing/invalid thumbnail shows placeholder without layout shift (async load/failure keeps icon).
- **Open split button/menu.** Header button and Welcome button behave identically (except Accent on Welcome):
  main segment -> `Common.OpenFilesCommand` (file picker multi-file, PlayFilesAsync with
  `EnqueueAllFilesInFolder`; cancel no-op); chevron -> `OpenFlyout` (`Placement=BottomEdgeAlignedRight`, mirrored RTL)
  with Open files (FolderOpenGlyph E838; AccessKey F `MenuItemFileKey`), Open folder (FolderListGlyph F2CE; AccessKey
  O; picks folder, PlayFilesAsync folder), Open URL (SymbolIcon Globe E774/E774; AccessKey U; invokes shared
  OpenUrlCommand with continuation ViewModel.OpenUrl(url) -> PlayMediaMessage(_mediaFactory.Create(url))). Split
  button separate tooltips/help/access keys (`CF`/`CM`), both segments disabled together when action unavailable,
  AutoFocusBehavior lands focus on header button normal state / Welcome button welcome state. Open URL dialog shell
  belongs to the shared Open URL component: P7-B2 makes the item open the real prompt (modal URL TextBox +
  Open/Cancel; placeholder `OpenUrlPlaceholder`) and P7-B7 completes URL validation/credentials/history/streaming
  behavior and tests; note this ownership in handoff so no behavior is duplicated or stubbed.
- **Selection mode.** Entering: SelectionBar "Select" context action, Ctrl+A when Recent non-empty (enables selection
  mode and toggles select-all via `SelectDeselectAllCommand`; empty list does nothing), or item selection command;
  in selection mode grid selection mode Multiple, click selects/toggles item (no play), standard checkboxes shown,
  header "Recent" hidden, SelectionBar visible with implicit entrance animation; selected count text
  `ItemsSelected(n)` and tri-state select-all (unchecked/checked/indeterminate with CheckBoxToSelectionToolTip
  converter + Clear Selection/Select All string, AccessKit mixed); Clear button/Escape clears selection & exits
  selection mode; selection parameter passed to commands:
  - Play selected: exactly 1 item -> same semantics as Play(item) (toggle active single media / play album/artist/
    playlist/collection) and exit selection mode; >1 -> resolve each selected to queue items preserving natural
    order and per-origin metadata (Recent media item individually with no container origin per test; album/artist/
    playlist/collection resolved via `ResolveQueueItemsAsync` with their origins), clear container origin so mixed
    origins preserved, send `SetQueueMessage(new QueueSession(0, items), shouldPlay:true)`, exit selection mode.
  - Play next: resolve selected in natural order and `SendPlayNext(items)`, exit mode.
  - Add to queue: resolve selected and `SendAddToQueue(items)`, exit mode.
  - Remove: copy selected, await `RemoveAsync` for each (updates persist), exit mode; removing all -> Welcome state.
  Commands CanExecute = selection has ranges; notify on selection changes; disabled while no selection; selection bar
  Remove button uses remove icon/`Del`; AddToQueue uses PlaylistMusicAdd; Play uses Play; PlayNext uses PlayAdd; no
  AddToPlaylist in Home selection bar upstream (audit: actions are Play/PlayNext/AddToQueue/Remove only).
- **Context menu action matrix (Home).** Play item localized Play/Pause with icon Play/Pause glyph
  (ToPlayPauseGlyph of target IsPlaying); Play next (PlayAddGlyph F5EB; disabled/omitted for unplayable); Add to
  queue (PlaylistMusicAddGlyph F00C2; disabled/omitted for unplayable); Add to playlist submenu (hidden for
  unplayable/containers without media? follows MediaMenuFlyout rules: only when selection has playable media; P7-B5
  supplies playlist entries/New playlist); Remove (Clear icon; always for recent entry); Select (SelectionItem icon
  Selection glyph; enters selection mode + selects target); Additional "Show album" (E93C; visible/enabled when
  ContextAlbum non-null), "Show artist" (E77B; ContextArtist), "Open" playlist (PlaylistGlyph F00A8; ContextPlaylist
  non-null) invoke navigation to details routes; no pin, no clear-all, no properties/open-with/open-folder/playback
  options on Home context (those are media-library/player surfaces). Right-click cards do not alter selection; menu
  closes on selection/Escape/outside click and returns focus to card; context item updated via `ContextMedia`
  two-way when menu opens (including right-click element position). Action failure (e.g. remove error) shows Error
  Notification and keeps/restores list state.
- **Empty/loading/error/state edge cases.** Empty Recent (first run, all removed, ShowRecent=false) shows Welcome
  state with accent Open + wave emoji; no "Recent" heading/selection bar/header button; library loading with no
  recent remains Welcome then cards appear as recent snapshot arrives (no spinner upstream); thumbnail load failure
  shows placeholder; unplayable/relinked cards maintain stable positions; removing while selection mode active
  updates selection/count; duplicate media entries (different recent entries same media) each behave independently
  for selection/remove while play/pause badge follows active media identity; restart preserves Recent order/art/
  ShowRecent; clicking Open files canceled leaves state unchanged; OpenUrl cancel no-op; file picker errors show
  FileOpenFailed notification; folder pick with no supported media produces empty queue/no crash.

### Design & icon contract
- **Home layout**: header row min-height 48, padding `ContentPagePadding` 56,0 (minimal 16), title "Home" 32 px
  `TitleMediumTextBlockStyle`; open split button right top standard style (accent in Welcome action), FolderOpen icon
  E838 16 pt optical margin + 8 px label; Recent subheader min-height 48, `SubtitleTextBlockStyle` 20 px, heading
  level 2; GridView margin top 16, padding 52,0,52,0 (minimal 12), media card grid; footer bottom reserve.
- **Welcome empty state**: centered `ContentUnavailableView` max-width 680 horizontal layout: wave emoji FontIcon
  `U+1F44B` 128 pt (96 minimal) margin 0,-16,-8,0, e.g. Noto Color Emoji/system emoji font; title
  `WelcomePanelHeader` 28/36 title style; message `WelcomePanelSubtext` Body secondary; action accent SplitButton
  (FolderOpen + "Open file(s)") with same OpenFlyout; entrance animation; in minimal icon margin 0,0,-16,0 and header
  open button collapsed.
- **Card visuals/icons** table above, Card hover overlay animation (opacity play button), playing badge acrylic
  circle with PauseGlyph, selection checkboxes, focus ring; card scrollbar; ensure emoji/wave renders in golden and
  fallback documented if system lacks color emoji.
- **Menu/selection icons**: OpenFlyout Open files E838, Open folder F2CE, Globe E774; context Play E768/Pause E769,
  PlayNext F5EB, AddToQueue F00C2, AddToPlaylist F00AA, Remove Clear/E894, Select SingleSelect EA20? (upstream
  SelectionItemIcon uses converter/Selection glyph likely E762 or EA20; inspect `MediaMenuFlyout.cs` selection icon
  and record; use exact glyph), Show album E93C, Show artist E77B, Playlist F00A8; SelectionBar icons per P6-B2
  (Play E768, PlayAdd F5EB, PlaylistMusicAdd F00C2, Remove Clear E894). No glyphs outside icon register; all strings
  from `Resources.resw` keys (`Home`, `Recent`, `OpenFiles`, `OpenFilesToolTip`, `OpenFilesSecondaryToolTip`,
  `OpenFolder`, `OpenUrl`, `OpenUrlPlaceholder`, `WelcomePanelHeader`, `WelcomePanelSubtext`, `UnknownAlbum`,
  `UnknownArtist`, `ItemsCount`, `ItemsSelected`, `ShowAlbum`, `ShowArtist`, `Open`, `Select`, `Remove`, etc.).

### Placeholder & deferral rules
- **Real now (P7-B2):** Home page replaces P6-B4 placeholder completely; 5 cards, all Play/Queue/Remove/Select/
  Show-album/artist/playlist actions, Open files/folder/URL menu, selection mode, ShowRecent, live updates/relink,
  empty Welcome state, persistence, E2E/goldens. "Placeholder containers" are real recent entries whose library
  details have not loaded yet: exact visual fallback + commands disabled except Remove/Select/Open where context
  resolves; they must relink live when coordinator/libraries load (no permanent stubs).
- **Deferred/wired later:** Open URL prompt shell opens here via shared component, but full validation/credentials/
  error/history/streaming UX is P7-B7 (P7-B7 must keep this entry working and test it); Add-to-playlist submenu
  beyond existing entries + "New playlist…" uses P7-B5's shared `AddToPlaylistFlyoutBehavior`/playlist creation
  (in P7-B2 the submenu lists real existing playlists via P3-B4 service and New playlist action opens P7-B5 dialog
  once available; if P7-B5 not yet built, the flyout lists existing playlists and its New playlist item is disabled
  with explicit tooltip/marker until P7-B5 replaces — record in handoff); Show album/artist/playlist navigate to
  P6-B4 placeholder detail routes until P7-B4/B5 replace them (navigation real, no fake detail page); frame capture/
  player actions remain P7-B12. **No fake cards/data in app path; test fixture injection only through services.**
- **Out of scope (not upstream Home):** greeting text, Playlists section/carousel, clear-all recent button, pinning
  recent items, drag reordering recent cards, portrait-specific template, loading spinner. Do not invent them.

### Upstream reference method
From `/home/zain/Projects/screenbox`:
1. `Pages/HomePage.xaml` (all 318 lines) + `.xaml.cs` (Selection Ctrl+A handler), `HomePageViewModel.cs` (all 312;
   registered messages, Play/PlayNext/AddToQueue/Remove/OpenFolder/OpenUrl/selection commands, ResolveQueueItems,
   CanPlayItem, Context* properties), `RecentMediaItemViewModel.cs`, `Coordinators/RecentMediaCoordinator.cs`,
   `Contexts/RecentContext.cs`, `SelectionViewModel.cs`, `docs/RECENT_MEDIA_TRACKING.md`.
2. Card templates/design: `Templates/GridViewItemTemplates.xaml` (Album/Artist/Media/Playlist/MediaCollection),
   `Templates/RecentItemTemplateSelector.cs`, `Controls/CommonGridViewItem.xaml(.cs)` +
   `Behaviors/MediaListViewItemBehavior.cs`, `OverflowTextToolTipBehavior.cs`, `Styles/ItemContainer.xaml`,
   `App.xaml` resources (`CommonGridViewItemWidth/ThumbnailHeight`, `CircularCornerRadius`, `TitleMedium*`,
   `ContentPage*Padding`, `MediaContentPage*Padding`, `FooterBottomPadding*`), `Styles/Icon.xaml`.
3. Menu/selection: `Flyouts/MediaMenuFlyout.xaml(.cs)` (visibility rules for Play/Next/Queue/AddToPlaylist/Remove/
   OpenWith/FileExplorer/Properties/Options/Select, AddToPlaylistFlyoutBehavior), `Controls/SelectionBarControl.xaml`,
   `Styles/CommandBar.xaml` (`SelectionBarEntranceImplicitAnimation`), `HomePage.xaml` ItemFlyout AdditionalItems.
4. Strings: XML query `Resources.resw` for keys in design section; verify plurals `ItemsSelected_One/Other`,
   `ItemsCount_One/Other`, `PlaylistItemsAdded...`, fallback names.
5. Tests: read `Screenbox.Core.Tests/ViewModels/HomePageViewModelTests.cs`, `RecentMediaCoordinatorTests.cs`,
   `RecentContextTests.cs`; port assertions 1:1 to `screenbox-app` tests; graph map `graphify explain
   "HomePageViewModel"`, `graphify explain "CommonGridViewItem"`, `graphify explain "MediaMenuFlyout"`,
   `graphify query "Home recent media cards selection context menu" --budget 200`.
6. Record exact `ContextAlbum/Artist/Playlist` resolution and MediaMenuFlyout visibility matrix in
   `context/ui-design.md`; resolve any open question by reading `MediaMenuFlyout.cs` before coding — no "audit?"
   left in implementation.

### Rust deliverables
- `crates/screenbox-app/src/pages/home.rs`, reusable media card widgets in `screenbox-ui`/app, selection-bar binding,
  Open split/flyout + shared URL prompt shell, tests, E2E scenario `tests/e2e/scenarios/p7_b2_home.*`, goldens in
  `tests/golden/p7/home-*`.

### Verification gate
- Empty dir shows Welcome state (wave emoji, title/subtext, accent Open split); seeded fixture produces all 5 card
  kinds with exact titles/captions/art/placeholder glyphs/accessible names and 5 template layouts; click/Enter/Play
  button/context menu/selection actions produce exact queue/player/navigation calls (unit tests for all
  HomePageViewModelTests semantics + UI binding tests); unplayable placeholder containers disable Play/Next/Queue
  and relink/enable live; remove/clear selection/ShowRecent off/on/restart persistence verified; selection bar
  tri-state/Play/PlayNext/AddToQueue/Remove/Escape/Ctrl+A verified via injected input; Open files/folder/cancel and
  Open URL prompt entry work; context action matrix matches upstream; E2E `home_recent` + minimal-width/light-dark
  goldens pass; no per-frame allocations/decode on UI thread; no hardcoded strings; no fake data; no
  `Current batch/ui_components.md` edits.

### Handoff & context updates
- `context/ui-design.md`: Home layout breakdown, 5 card templates/metrics/icons, context/selection action matrix,
  Open menu behavior, empty-state design/emoji handling, ShowRecent behavior, Open URL shared-prompt ownership;
  `context/batch-log.md`: P7-B2 entry; `handoff/CURRENT.md`: promote P7-B3.

---

## P7-B3 — Video library pages

- **Depends on:** P7-B1, P5-B3
- **Source map:** `Screenbox/Pages/VideosPage.xaml` (214) + `.xaml.cs` (125), `Screenbox/Pages/AllVideosPage.xaml` (97) + `.xaml.cs`,
  `Screenbox/Pages/FolderViewPage.xaml` (152) + `.xaml.cs`, `Screenbox/Pages/FolderListViewPage.xaml` (124) + `.xaml.cs`,
  `Screenbox.Core/ViewModels/{VideosPageViewModel,AllVideosPageViewModel,FolderViewPageViewModel,
  FolderListViewPageViewModel,StorageItemViewModel}.cs`, `StorageItemViewModelFactory`, `LibraryContext`,
  `CommonViewModel` (NavigationStates/SavePageState/TryGetPageState, OpenFiles/PlayFiles/scroll margins),
  `Templates/GridViewItemTemplates.xaml` (WideMedia template), `Controls/CommonGridViewItem.xaml(.cs)`,
  `Behaviors/{AlternatingListViewBehavior,FocusOnItemClickBehavior,ListViewContextBehavior,BringIntoViewWithOffsetBehavior,
  ThumbnailGridViewBehavior,AutoFocusBehavior,OverflowTextToolTipBehavior,GamepadXYNavigationBehavior}.cs`,
  `Flyouts/MediaMenuFlyout.xaml(.cs)`, `Styles/{ItemContainer,Icon}.xaml`, `Strings/en-US/Resources.resw`
  (`VideoLibrary`, `VideoFolders`, `AllVideos`, `AddFolder`, `AddVideoFolderToolTip`, `EmptyFolder`,
  `NoVideosPanelHeader/Subtext`, `StorageItem` captions, menu strings), `KeyboardResources.resw` (`TopNavigationItem*`,
  `CommandAddFolderKey`, `CommandBreadcrumbBarKey`). Upstream has **no dedicated unit tests** for these VMs
  (verified: no Videos/Folder/StorageItem tests under `Screenbox.Core.Tests`); write new VM/widget tests covering
  the exact contracts below. Upstream ref `e267e222`.

### Tasks
1. **T7.3.1 Videos landing page & AllVideos** — port `VideosPage`: top `NavigationView` (`PaneDisplayMode=Top`,
   no back/settings, ContentBackground transparent/Mica, top-nav border 0/margin 0, pane header "Videos"
   `TitleMediumTextBlockStyle` margin 56,0,16,0); menu items `folders` "Video folders" (AccessKey `TO`) and `all`
   "All videos" (AccessKey `TV`, font `TopNavigationViewItemFontSize`), default `folders`; footer Add folder button
   (NewFolderGlyph E8F4 + label, desktop only, AccessKey `CO`, tooltip `AddVideoFolderToolTip`, `AddFolderCommand`,
   disabled when no library) and matching empty-state accent action; `BreadcrumbBar` row (display-only on VideosPage:
   updated from nested navigation parameter; no ItemClicked handler upstream — do not invent click navigation there);
   nested `ContentFrame` (Folders -> `FolderViewPage` with parameter `"VideosLibrary"`; All -> `AllVideosPage` with
   parameter `"VideosLibrary"`; suppressed transitions; duplicate-route check; nested navigation state saved/restored
   in `CommonViewModel.NavigationStates[typeof(VideosPage)]`; selected tab synced on `ContentFrame.Navigated`;
   `OnNavigatedFrom` calls FolderViewPage.ViewModel.OnNavigatedFrom); empty library state hides tabs/Add button/
   breadcrumb/content and shows `NoVideosViewer` (`ContentUnavailableView` title `NoVideosPanelHeader`, message
   `NoVideosPanelSubtext`, icon MoviesOffGlyph F0022 128 accent, margin 0,0,16,0, accent Add folder button with
   NewFolderGlyph E8F4, tooltip; minimal: margins minimal, icon 96/margin 0, button text collapsed). AllVideosPage:
   indeterminate `ProgressBar` top while `IsLoading` (library loading), GridView of wide media cards
   (`WideMediaGridViewItemTemplate`: 232×128, title, duration caption, thumbnail, media-type placeholder glyph),
   `SelectionMode=None`, `IsItemClickEnabled` -> `PlayCommand` (queues all current Videos and plays selected with
   `QueueOrigin.ForLibraryQueue(media)`; no-op if list empty), margin top-large, media padding/minimal, footer
   reserve, context `MediaMenuFlyout`, no sort/filter/view-toggle/selection bar upstream (audit resolved: AllVideos
   is a flat wide grid, updated progressively; no multi-select; no folder header play/enqueue-all actions;
   `EnqueueAllFilesInFolder` applies to external/Home/Player file-open flows, not folder browsing). VM sync:
   listens `PropertyChangedMessage<VideosLibrary>` queued to UI; updates `IsLoading = LibraryContext.IsLoadingVideos`;
   sync items when count <5000 else replace-all (avoid UI hang); while loading debounce re-read every 5 s, stop when
   done; empty state implicit (no cards, no extra message on AllVideos; VideosPage empty library handles).
2. **T7.3.2 Folder views** — port `FolderViewPage` + `FolderViewPageViewModel` (shared by FolderListViewPage):
   TitleText = last breadcrumb folder Name (TitleMedium 32, max 2 lines + overflow tooltip), hidden along with
   BreadcrumbBar when navigation parameter is `"VideosLibrary"` (root library nested in VideosPage) or in other
   root-style navigation per upstream; interactive BreadcrumbBar (AccessKey `CB`, ItemClicked -> index; crumbs from
   `BreadcrumbLocations`; click index 0 -> `NavigationService.Navigate(RootViewModelType)`, other index -> navigate
   FolderViewPage with `NavigationMetadata(RootViewModelType, crumbs[0..index])`; root fallback when NavData null =
   `FolderViewPageViewModel` root); async folder fetch via `IFilesService.GetSupportedItems(folder)` in batches of
   30 (`GetFilesAsync` for query parameter; preserve insertion order; `_playableItems` = file items whose Media exists
   and Source is not `IExpandableMediaSource`); loading indicator only after 800 ms debounce (indeterminate
   ProgressBar top; no spinner for fast loads); stop/cancel loop when inactive (`OnNavigatedFrom` sets inactive;
   `RefreshFolderMessage` while active re-fetches current folder; library property changes update root breadcrumbs/
   `HasVideos`; `HasLibrary` gates AddFolder); folder item Count via `GetSupportedItemCountAsync`; file CaptionText =
   Media.Caption if nonempty else metadata summary artist if present else humanized duration if >0 else empty; title/
   empty/loading states; item grid `CommonGridViewItem` wide template (232×128; CanPlay=IsFile; placeholder
   `ToStorageItemGlyph` folder E8B7, video E8B2, audio E8D6, document E8A5; caption `GetStorageItemCaption(IsFile,
   CaptionText, ItemCount)`; accessible `FormatAccessibleStorageItemName`; thumbnail for files, folder card has
   placeholder/no play button); ClickCommand: folder item -> append to BreadcrumbLocations and navigate new
   FolderViewPage with NavigationMetadata(RootViewModelType, crumbs); media item -> Play(item) (if Source is
   `IExpandableMediaSource` send PlayMedia(media, showBadge? false) else queue all `_playableItems` and play selected);
   context menu only for media items (`ContextRequested` marks handled for folder/Media null); `EmptyFolder` state
   (`ContentUnavailableView` message `EmptyFolder`, vertical top); scroll offset save/restore on back using
   `Common.SavePageState/TryGetPageState(nameof(FolderViewPage), Frame.BackStackDepth, offset)` (Back NavigationMode
   restores vertical offset once scroll viewer ready; ViewChanging saves `NextView.VerticalOffset`);
   `RefreshFolderMessage` refresh; root `"VideosLibrary"` initializes breadcrumb root and `NavigationMetadata(
   typeof(VideosPageViewModel), crumbs)`. `FolderListViewPage` (shared list layout, used only as NetworkPage's nested
   folder view — see Placeholder/deferral): ProgressBar loading, ListView item template columns icon 32 + name
   Caption 12 no-wrap + trailing caption Caption 12, alternating card backgrounds/border, EmptyFolder TextBlock,
   ClickCommand, focus-on-item-click, context menu only media, scroll state restore, `NavigateExisting` override for
   same-page navigation; build page/VM/base-folder behavior now; NetworkPage wiring/E2E in P7-B7.
   Error/edge cases: folder permission/IO errors caught per fetch -> log + Error notification (kind None/message)
   + leave previous items cleared and show empty state, never crash; navigating away cancels fetch; empty folder or
   all-unsupported items shows EmptyFolder; huge folders virtualize grid/list; `AddFolder` error -> Error notification
   `FolderAddFailed`; cancel picker no-op; library root with zero folders shows EmptyFolder; multiple breadcrumb
   levels preserve names/types; back from nested FolderView restores previous folder page scroll/title.
3. **T7.3.3 Item interactions & selection** — single click/Enter item: video plays (V not queue? exact semantics
   above); folder opens; play overlay button dispatches same Play; right-click/Shift+F10/Menu key context anchored
   at pointer/item only on media items; context menu matrix = shared MediaMenuFlyout (P7-B12 owns full matrix):
   live in B3: Play (localized Play/Pause glyph), Play next (PlayAddGlyph), Add to queue
   (PlaylistMusicAddGlyph), Add to playlist submenu existing playlists (P7-B5 New playlist item deferred/disabled
   with tooltip until P7-B5; existing playlist adds live), Remove-from/Open-with/FileExplorer/Properties/Options
   per matrix where bound; items whose owning commands arrive in P7-B12 or P8-B2 are rendered disabled with a
   reason/tooltip marker and enabled by their owning batch (explicit deferral list below) — never fake success;
   selection: **none** in Videos/AllVideos/FolderView/FolderListView upstream (SelectionMode None, no SelectionBar,
   no Ctrl+A, no multi-select/context Select) — build no multi-select UI; hover/focus/pressed states per card/list
   widget; queue playback badge reflects active item; keyboard navigation grid/list arrows/Home/End/PageUp/PageDown
   and Enter; scrollbar/footer reserve; loading progressive updates do not reset scroll/focus (stable ids); Back
   returns to previous folder/page with restored scroll and nav selection; error/loading/empty states above.
4. **T7.3.4 Tests & E2E** — new VM tests (no upstream tests): VideosPage UpdateVideos root breadcrumb/HasVideos/
   AddFolder success+error, AllVideos sync/replace threshold, 5 s loading debounce/progressive updates, Play queue
   origin/list, FolderView fetch batching/paging 30, loading 800 ms debounce/cancel on inactive, folder vs media
   click/play (expandable vs normal, `_playableItems` excludes expandable), PlayNext/AddToQueue, caption update
   rules for folders/files/metadata errors, breadcrumb navigation index 0/other/NavData null/root, scroll state
   save/restore, RefreshFolderMessage, empty/error/refresh, FolderListView NavigateExisting; widget tests for
   templates/icons/AccessKit/selection-none/focus; E2E `videos_library`: seeded nested video folders → VideosPage
   renders tabs + Add folder + breadcrumb root → default Folders view folder items counts/placeholders/captions →
   open folder → breadcrumb/title updates → open subfolder → back restores previous folder scroll/selection → All
   videos tab flat wide grid hides breadcrumb → click video plays/opens player placeholder/real player → context
   menu Play next/Add queue/Add to playlist → empty folder and empty library states → Add folder cancel/error
   notification → progressive loading fixtures → goldens default/minimal/light/dark.

### Behavioral contracts
- **VideosPage state machine.** Default tab Folders; clicking/Enter tab switches nested frame with suppressed
  transition and does not duplicate same page; selected tab synced even when inner folder navigation changes
  (source page type matches FolderView/FolderListView -> Folders selected; AllVideos -> All). Nested state
  serialized on leave and restored on revisit including back stack; root route selected nav item Videos; returning
  from deep pages restores VideosPage nested state. Empty library (`HasVideos=false`) hides menu items/footer add/
  breadcrumb/content and shows NoVideos state; once library gets videos, tabs show Folders default/restored and
  content appears; Add folder button hidden in minimal text-only icon-collapsed state but remains keyboard/pointer
  operable with tooltip/AccessKey; empty-state accent Add folder hidden on non-desktop device helper upstream? Linux
  desktop shows it; Add folder enabled iff StorageLibrary exists (`HasLibrary`), disabled otherwise (AccessKit
  disabled + tooltip); picker cancel leaves state; failures notification FolderAddFailed Error.
- **VideosPage breadcrumb behavior.** Header-level BreadcrumbBar is display-only (reflects root first folder name or
  crumbs passed from FolderView frame navigation via `OnContentFrameNavigated`; hidden on AllVideos/FileView and
  NoVideos state; updates when FolderView navigates; no click navigation because no ItemClicked handler upstream —
  keyboard focus maybe still enters crumb? Contract: crumbs are informational labels/links per BreadcrumbBar widget
  but activating does nothing; focus back to content; record upstream omission). FolderViewPage's own BreadcrumbBar
  is interactive as above (hidden on `"VideosLibrary"` nested root); AccessKey `CB`; Active key tip right; clicking
  crumbs truncates path; index 0 root navigation; path display names; long paths overflow to ellipsis flyout per
  P6-B2 BreadcrumbBar.
- **AllVideos behavior.** No header/title inside page (parent tab header visible); loading ProgressBar visible iff
  `IsLoading`; update on context message queued; while loading refresh every 5 s; when loading ends timer stops/
  final update; lists <5000 synced preserving items/scroll where possible, >=5000 replace-all (no per-item diff);
  Play selected queues current snapshot in order with library origin and starts selected; empty library appears
  via VideosPage NoVideos state not AllVideos; no selection bar/sort/filter/view toggle; context menu anchors on
  media item; scroll/focus unaffected by background library updates except replaced items; card hover play overlay
  and playing badge behave per CommonGridViewItem.
- **FolderView/FolderListView behavior.** Loading debounce 800 ms: fast fetch never flashes ProgressBar; while
  loading previous/cleared items? VM clears Items at fetch start, so list empties then fills; IsEmpty computed at
  end (not true during loading? set at end); on error set empty/log/notify; item batch 30 appended asynchronously;
  navigating away aborts loop (`_isActive=false`) and pending UI updates do not touch disposed page; folder click
  pushes new FolderViewPage (root route maintained via NavigationMetadata), media click plays; context menu only
  media items, folder/no-media context suppressed; Root `"VideosLibrary"` hides Title/Breadcrumb; scroll restored
  only when `NavigationMode.Back` and saved offset exists; saving on every ViewChanging next offset; state keyed by
  type+BackStackDepth and cleaned when page leaves (`ViewModel.OnNavigatedFrom` / Common state service drops stale
  depths); RefreshFolderMessage only when active; file metadata caption async update never blocks list; folder
  count async; empty folder shows `EmptyFolder`; broken/shortcut folders skipped or show error per services; no
  selection/multi-select; FolderListView alternating rows and focus-on-click; navigate-existing for its own route.
- **Shared card/item visuals.** Wide card 232×128 (title BodyStrong 2 lines max, caption Caption 1 line, thumbnail
  1 px secondary border/radius 8, placeholder background secondary + glyph 44 wide placeholder, hover play circle
  40 accent + pause badge 40 acrylic circle, press scale .95); list row columns 32/1*/Auto min 54 with Caption text
  and overflow tooltips; alternating row background/border; all strings from en-US resources; focus ring on
  card/row; empty/loading states as above.

### Design & icon contract
- **VideosPage**: top navigation title "Videos" 32 px TitleMedium, pane header margin 56,0,16,0; top items font
  `TopNavigationViewItemFontSize` (18 px from App.xaml per context), AccessKeys `TO`/`TV`; selection indicator
  accent; footer Add folder `NewFolderGlyph` E8F4 16 px optical margin + 8 gap label; transparent content
  background/Mica, top nav overhead margins 0; Breadcrumb row padding 56,0 (minimal 16) with 32 px row; minimal
  hides header/footer labels and reduces paddings; content padding 52/12; page header min-height 48.
- **Empty library**: `ContentUnavailableView` max width 680, horizontal icon MoviesOffGlyph F0022 128 px accent
  foreground margin 0,0,16,0 (minimal 96/0) + title `NoVideosPanelHeader` 28/36 + message `NoVideosPanelSubtext`
  Body secondary + accent Button Add folder with NewFolderGlyph + label 8 gap (minimal text? empty button not
  collapsed in minimal? verify XAML setters: only HeaderAddFolderButton text collapses, empty-state button text
  remains; keep), tooltip `AddVideoFolderToolTip`, AccessKey CO; entrance transition; no other iconography.
- **FolderView**: title 32/2-line overflow tooltip top padding 56,0; BreadcrumbBar interactive; indeterminate
  ProgressBar 2 pt; grid wide cards 232×128 gap; placeholder glyphs folder E8B7/video E8B2/audio E8D6/document
  E8A5 44 px; filename/caption from StorageItemViewModel; folder count caption `ItemsCount` style/format from
  `GetStorageItemCaption`/`FormatAccessibleStorageItemName` (query exact strings/format in `ItemLabelHelper`);
  EmptyFolder message secondary; context menu icons per P6-B2/P7-B12 register; minimal paddings.
- **AllVideos**: flat wide grid 232×128, no title; ProgressBar top 2 pt indeterminate; hover/focus card states;
  minimal padding; footer reserve.
- **FolderListView**: list rows with 32 px icon column, name Caption 12 no wrap + overflow tooltip, right caption
  Caption 12; alternating `CardBackgroundFillColorDefaultBrush` background / `CardStrokeColorDefaultBrush` 1 px
  border; padding 52/12; top ProgressBar; EmptyFolder text centered top-large; footer reserve; focus/selected none
  (SelectionMode None); item click focuses row.
- **Icons**: MoviesOffGlyph F0022, NewFolderGlyph E8F4, FolderOpen/FolderList icons where used, storage item glyphs
  folder E8B7/video E8B2/audio E8D6/document E8A5, media type glyphs (music/video/image/doc), WideMedia placeholder
  per media type, Play E768/Pause E769/PlayAdd F5EB/PlaylistMusicAdd F00C2 etc. all from P6-B2 register; no missing
  glyph; verify cmap test.

### Placeholder & deferral rules
- **Real in P7-B3:** VideosPage, AllVideosPage, FolderViewPage and shared FolderListViewPage/VM/base folder
  behaviors fully implemented and tested; replaces P6-B4 placeholders for Videos, AllVideos, FolderView (and shared
  FolderList placeholder shell); uses real LibraryContext/IFilesService/metadata/thumbnail services; no fake library
  data in app path. **No multi-select UI** (not upstream): existing task's "SelectionBar multi-select actions" is
  resolved as not applicable for these pages — do not add selection bar/Ctrl+A/Delete here.
- **Deferred/explicit:** `FolderListViewPage` is not reachable from VideosPage; it is hosted only by NetworkPage
  nested `FolderViewFrame` and wired/E2E-tested in **P7-B7** (network discovery/breadcrumb/empty states) while its
  page/list/folder VM behavior is built/tested with local folder fixtures in P7-B3. Add-to-playlist "New playlist"
  flow + shared `AddToPlaylistFlyoutBehavior` owner = **P7-B5**; in P7-B3 Add to playlist lists existing playlists
  and adds items live via core playlist service, New playlist item is disabled with explicit tooltip marker and is
  enabled/replaced by P7-B5 (record in handoff). MediaMenuFlyout properties dialog/Open with/Open in file explorer/
  Set playback options = **P7-B12** (file manager implementation finalized P8-B2): in P7-B3 those menu entries are
  present with upstream visibility prerequisites but disabled with explicit tooltip until P7-B12/P8-B2 enables them;
  Play/PlayNext/AddToQueue/AddToPlaylist(existing) must work now. Player surface opened on video click is P6-B4
  placeholder until **P7-B10** replaces it (click still routes through real queue/player state). Thumbnail decode
  real from P2-B4 cache (no placeholder spinner; upstream placeholder art shown only when thumbnail null/broken).
  No `EnqueueAllInFolder` folder-header play/enqueue-all action (not upstream); no sort/filter/view toggle in
  AllVideos; no folder view toggle; no pin/playing of folders; no "Open in new window".

### Upstream reference method
From `/home/zain/Projects/screenbox`:
1. Videos flow: `Pages/VideosPage.xaml` (all 214; top nav, breadcrumbs, empty state, visual states) +
   `.xaml.cs` (pages map, nav state snapshot/restore, parameter "VideosLibrary", selected tab sync); `VideosPageViewModel.cs`
   (breadcrumbs/HasVideos/HasLibrary/AddFolder/notifications); `AllVideosPage.xaml` (97) + `.xaml.cs` +
   `AllVideosPageViewModel.cs` (IsLoading/debounce/sync threshold/Play queue origin).
2. Folder flow: `Pages/FolderViewPage.xaml` (152) + `.xaml.cs` (title/breadcrumb visibility, `"VideosLibrary"`,
   scroll state, context suppression); `FolderViewPageViewModel.cs` (273; fetch batches, loading debounce,
   Breadcrumb click/Navigate, Play/PlayNext/AddToQueue/Click, expandable source, RefreshFolderMessage,
   FetchFolderContentAsync library 0/1/many folders); `FolderListViewPage.xaml` (124) + `.xaml.cs` +
   `FolderListViewPageViewModel.cs`; `StorageItemViewModel.cs` (caption logic) + factory; `NetworkPage.xaml.cs:43-90`
   (only FolderListViewPage usage site; P7-B7).
3. Widgets/design: `Templates/GridViewItemTemplates.xaml` WideMedia; `Controls/CommonGridViewItem.xaml`;
   `Behaviors/*`; `Styles/{ItemContainer,Icon}.xaml`; `App.xaml` tokens (`TopNavigationViewItemFontSize`,
   `WideGridViewItemWidth/ThumbnailHeight`, `NoContentPanel*`, `EmptyFolder`); `ItemLabelHelper.GetStorageItemCaption/
   FormatAccessibleStorageItemName/GetMediaCollectionCaption`.
4. Strings: XML-query `Resources.resw` keys `VideoLibrary`, `VideoFolders`, `AllVideos`, `AddFolder`,
   `AddVideoFolderToolTip`, `EmptyFolder`, `NoVideosPanelHeader`, `NoVideosPanelSubtext`, `ItemsCount`,
   `ShowAlbum/Artist`, etc.; `KeyboardResources.resw` `TopNavigationItemFoldersKey/VideosKey`, `CommandAddFolderKey`,
   `CommandBreadcrumbBarKey`.
5. Tests: verify no upstream tests (`find Screenbox.Core.Tests -iname '*Videos*' -o -iname '*Folder*'` empty);
   write new tests from VM/source behavior; use `graphify explain "VideosPageViewModel"`, `graphify explain
   "FolderViewPageViewModel"`, `graphify explain "AllVideosPageViewModel"`, `graphify explain "StorageItemViewModel"`,
   `graphify query "video library folder breadcrumb play" --budget 200`; verify line refs with `rg -n`.

### Rust deliverables
- `crates/screenbox-app/src/pages/videos/{videos,all_videos,folder_view,folder_list_view,storage_item}.rs`, reusable
  wide media card/list row widgets, tests, E2E scenario `tests/e2e/scenarios/p7_b3_videos.*`, goldens
  `tests/golden/p7/videos-*`.

### Verification gate
- Seed fixture nested video folders: VideosPage tabs/header/Add folder/breadcrumb render; Folders default shows
  folder tiles with counts/captions/placeholders; open folder/subfolder updates title/breadcrumb and click crumbs
  navigates up (index 0 root); back restores previous folder and scroll offset; All Videos switches flat wide grid
  and hides breadcrumb; progressive loading indicator 800 ms debounce/5 s refresh/batch 30 and cancellation on
  navigate-away verified; empty library state (title/message/icon/accent Add folder) and empty folder states match;
  Add folder cancel/success/error notification works; play click/overlay queues folder/library with correct origin
  and expandable handling; context menu media-only, Play/PlayNext/AddToQueue/AddToPlaylist(existing) verified,
  deferred items disabled with marker; no selection UI exists; 1k-item scroll ≥ 58 fps; memory/thumbnail cache
  bounded; E2E `videos_library` + goldens light/dark/default/minimal approved; AccessKit names/roles/focus order
  and keyboard-only traversal verified; no hardcoded strings; no `Current batch/ui_components.md` edits.

### Handoff & context updates
- `context/ui-design.md`: video page layouts/templates/icons/empty/loading states, command/context matrix and
  deferred items, breadcrumb behaviors (Videos display-only vs Folder interactive), FolderListView ownership;
  `context/batch-log.md`: P7-B3 entry; `handoff/CURRENT.md`: promote P7-B4.

---

## P7-B4 — Music library pages

- **Depends on:** P7-B1, P5-B3
- **Source map:** `Screenbox/Pages/{Music,Songs,Albums,Artists,AlbumDetails,ArtistDetails}Page.xaml(.cs)` (194/286/259/150/261/353),
  `Screenbox.Core/ViewModels/{MusicPageViewModel,BaseMusicContentViewModel,SongsPageViewModel,AlbumsPageViewModel,
  ArtistsPageViewModel,AlbumDetailsPageViewModel,ArtistDetailsPageViewModel,AlbumViewModel,ArtistViewModel}.cs`,
  `Screenbox.Core/Contexts/Settings/LibrarySettingsContext.cs` (`Values/Songs/SortOrder`, `Values/Albums/SortOrder`),
  `Screenbox.Core/Enums/{SongSortOrder,AlbumSortOrder}.cs`, `Screenbox.Core/Helpers/{MediaGroupingHelpers,GenreHelpers}.cs`,
  `Screenbox/Templates/{GridViewItemTemplates,GroupedViewTemplates}.xaml`, `Screenbox/Controls/MediaListViewItem.xaml(.cs)`,
  `Screenbox/Controls/CommonGridViewItem.xaml(.cs)`, `Screenbox/Behaviors/{AlternatingListViewBehavior,
  ListViewContextBehavior,FocusOnItemClickBehavior,BringIntoViewWithOffsetBehavior,ThumbnailGridViewBehavior,
  GroupingOverviewBehavior,AutoFocusBehavior,OverflowTextToolTipBehavior,GamepadXYNavigationBehavior}.cs`,
  `Screenbox/Flyouts/MediaMenuFlyout.xaml(.cs)`, `Screenbox/Styles/{ItemContainer,Icon}.xaml`,
  `Screenbox/Strings/en-US/Resources.resw` (music/no-music/sort/genre/unknown/songs-count/run-time/artist/detail keys),
  `KeyboardResources.resw` (`TopNavigationItemSongs/Albums/ArtistsKey`, `CommandShuffleAndPlayKey`,
  `CommandSortByKey`, `CommandFilterByGenreKey`, `CommandPlayKey`), tests
  `Screenbox.Core.Tests/ViewModels/{SongsPageViewModelTests,AlbumsPageViewModelTests}.cs` (8+8 tests; no
  Artists/Details tests upstream — add new tests). Existing core modules already provide grouping in
  `crates/screenbox-core/src/helpers/media_grouping.rs`, `view_models/{songs_page,albums_page,base_music_content,
  music_page,artist}.rs`; extend/align rather than duplicate. Upstream ref `e267e222`.

### Tasks
1. **T7.4.1 Music landing + Songs** — port `MusicPage`: top `NavigationView` (`PaneDisplayMode=Top`, no back/settings,
   Mica/transparent content, top-nav border/margins 0, header "Music" `TitleMediumTextBlockStyle` margin 56,0,16,0),
   menu items `songs`/`albums`/`artists` (labels `Songs`/`Albums`/`Artists`, AccessKeys `TS`/`TA`/`TP`, top-nav item
   font `TopNavigationViewItemFontSize`), default Songs; footer Add folder button (NewFolderGlyph E8F4 + label,
   desktop only, AccessKey `CO`, tooltip `AddMusicFolderToolTip`, AddFolderCommand, enabled when library exists) and
   empty-state accent Add folder; nested ContentFrame with suppressed transitions, duplicate-route checks, navigation
   state saved/restored via `Common.NavigationStates[typeof(MusicPage)]`, selected tab synced, `UpdateSongs` on
   navigate; empty library (`HasContent=false`) hides tabs/footer/content and shows NoMusic state: `NoMusicPanel` with
   AudioOffGlyph F0036 128 accent, title `NoMusicPanelHeader`, message `NoMusicPanelSubtext`, accent Add folder
   NewFolderGlyph action; minimal margins/icon 96/text collapsed; RTL mirrors NewFolder glyph; AddFolder errors
   FolderAddFailed notification. SongsPage: top row accent Shuffle and play button (ShuffleGlyph E8B1 mirrored +
   label, AccessKey `CH`, command ShuffleAndPlay filtered songs) left; right action stack: Sort dropdown
   (transparent, sort icon E8CB + `Sort by: ` + accent current value; items Title/Album/Artist/ReleasedYear/DateAdded
   as RadioMenuFlyoutItems GroupName SortOrder, AccessKey `CS`, automation `SortByAutomationName(...)`), Genre dropdown
   (filter icon E71C + `Genre: ` + accent value truncated 140; items AllGenres (null), UnknownGenre (empty string),
   then dynamic Genres list; RadioMenuFlyoutItems GroupName GenreFilter, AccessKey `CG`, automation
   `FilterByGenreAutomationName(...)`); minimal hides sort/genre text leaving icon-only buttons; indeterminate
   ProgressBar while IsLoading; `SemanticZoom` with grouped `ListView` (ZoomedIn) of `MediaListViewItem` tracks
   grouped by selected sort + letter/album/artist/year/date headers, alternating rows, footers, context flyout,
   focus-on-click, scroll restoration; ZoomedOut `GroupOverview` grid of group-label buttons (SubtleButton, SemiBold
   Subtitle, max 8 rows, group jump via GroupingOverviewBehavior); sort changes save `Values/Songs/SortOrder`, reset
   scroll; genre changes reset scroll; page back restores sort/genre/scroll via `Common.SavePageState/TryGetPageState`;
   no selection UI (SelectionMode None; no SelectionBar/Ctrl+A). Song click plays clicked song with queue = filtered
   Songs in displayed order and library origin; ShuffleAndPlay shuffles filtered Songs; context item flyout
   Play/PlayNext/AddToQueue/AddToPlaylist(existing)/ShowAlbum(E93C)/ShowArtist(E77B) etc.; empty songs/loading
   handled (no separate empty state; MusicPage HasContent handles empty music library).
2. **T7.4.2 Albums & Artists** — AlbumsPage: same Shuffle+Sort+Genre layout (sort items Title/Artist/Year/DateAdded
   persisted `Values/Albums/SortOrder`; genre filter includes albums with any matching genre; automation names);
   grouped GridView of `AlbumGridViewItemTemplate` cards (168×160, art, title fallback UnknownAlbum, caption artist
   fallback UnknownArtist) with SemanticZoom group overview (0-9/A-Z/… group labels), group headers and card click
   opens AlbumDetails (`Common.OpenAlbumCommand`), ContainerContentChanging phase 0 loads album art async, no
   selection; album context flyout: Play/PlayNext/AddToQueue album commands, separator, ShowAlbum, ShowArtist; no other
   media items; scroll restoration; no sort visual-state hack beyond shared SemanticZoom. ArtistsPage: no sort/genre
   controls; accent Shuffle and play all songs button (`CH`); grouped circular `ArtistGridViewItemTemplate` cards
   (168×160, circular radius 99, centered title fallback UnknownArtist, no caption, placeholder Contact E77B 56;
   upstream has **no artist photo loading** — TODO comment in `ArtistDetailsPage`/`ArtistsPage`; do not fetch from
   internet); group labels via `MediaGroupingHelpers` (0-9/A-Z/…, accented Latin folding per existing core deviation),
   alphabetic groups with empty placeholder groups; click opens ArtistDetails; context flyout Play/PlayNext/
   AddToQueue/ShowArtist; ContainerContentChanging intentionally does nothing (record); no selection; scroll restore.
   All group overviews use `GroupOverviewLetterItemTemplate` (SubtleButton, SemiBold Subtitle, 8 max rows, keyboard
   Enter/Space jump, disabled for empty groups), group headers `GroupHeaderTemplate` SemiBold trimmed + tooltip.
3. **T7.4.3 AlbumDetails & ArtistDetails** — AlbumDetails: scroll-linked acrylic header (background host margin
   top -136, header margin bottom -80, acrylic rectangle radius X8/Y12, elevation shadow, 192×192 cover art radius 8
   with placeholder E93C 64, title 32 TitleMedium fallback UnknownAlbum, subtitle Subtitle 20 artist fallback
   UnknownArtist, caption Body tertiary `GetSubtext(Year, SongsCount, RunTime)` -> `[year • ]N songs • runtime`,
   Play accent AppBarButton PlayGlyph E768 + label Play + AutoFocus + AccessKey CP, Shuffle AppBarButton
   ShuffleGlyph + label + AccessKey CH, transparent CommandBarEx with overflow; cover/background/buttons animate with
   scroll (cover scale 0.5/0.6 minimal, background 0.625/0.75, clamp 96/64, button offset 64/56, header padding 12)
   and background gradient from first song thumbnail; ListView header 112 padding, grouped? flat ordered tracks
   (track number ascending, 0 last, then title) via `MediaListViewItem` track number visible/album column hidden;
   click track plays queue of `SortedItems` with album origin; ShuffleAndPlay album sorted items; context media flyout
   Play/PlayNext/AddToQueue/AddToPlaylist/ShowArtist; no selection; snapshot `SortedItems` built once per navigation
   (progressive library updates not reflected until revisit — explicit upstream behavior); invalid parameter ->
   error state/back, not crash (upstream throws ArgumentException; map to user-visible error + shell back).
   ArtistDetails: same acrylic/cover header but circular 192 avatar (radius 96, solid secondary background, Contact
   icon E77B 64, no photo), title name fallback UnknownArtist, subtitle `AlbumsCount • SongsCount • RunTime`, caption
   Artist, Play + Shuffle buttons; ListView grouped by album with album header tile 72×72 (art or E93C 32, album name
   fallback UnknownAlbum BodyStrong, year Caption tertiary), groups ordered by album Year descending (unknown year
   last), tracks ordered by track number then title, no sticky headers (`AreStickyGroupHeadersEnabled=False`), group
   headers not tab stops, 112 header padding, alternating rows, click track plays flattened album-grouped item list
   with artist origin; ShuffleAndPlay flattened list; context media flyout ShowAlbum E93C; cover/background scroll
   animation constants same as album (minimal variants); invalid parameter handled gracefully. Unknown album/artist
   edge cases: UnknownArtist/UnknownAlbum groups/buckets display fallback names/placeholders and are navigable.
4. **T7.4.4 Tests & E2E** — port `SongsPageViewModelTests`/`AlbumsPageViewModelTests` 1:1 (constructor sort from
   settings, sort persistence, SetSortBy/SetGenre, genre filtering + grouped results, load updates, missing genre
   retained while loading/reset when complete) into core/app tests; add missing tests for Artists/AlbumDetails/
   ArtistDetails (grouping order/unknown buckets/empty groups, track ordering/0 last, snapshot behavior, play/shuffle
   queue origins, parameter validation); widget tests for group overview/headers, card templates, details header
   metrics/animation/reduced motion, focus/scroll state; E2E `music_library`: seed tagged fixtures (various artists,
   unknown album/artist, multi-genre, years, dates, accented names) → Songs default sort/group headers/semantic zoom
   letter jump → change sort Title/Album/Artist/Year/DateAdded and restart to confirm persisted → genre filter
   all/unknown/genre match (comma/semicolon) → play a song check queue filtered order → Artists tab groups/circular
   placeholders → open ArtistDetails albums grouping/track order/play/shuffle → Albums tab sort/filter/art → open
   AlbumDetails header/metadata/track order/play/shuffle → back restores sort/genre/scroll/tab → empty library state
   → minimal-width + light/dark goldens.

### Behavioral contracts
- **MusicPage shell/state.** Tabs switch nested page with suppressed transitions; same-page click no-op; nested
  navigation state snapshot/restore; selected tab synced from frame navigations; initial default Songs when no saved
  state; header/footer/empty state per design; AddFolder disabled when no library; empty library while loading:
  `HasContent` true if songs >0 OR IsLoadingMusic, so tabs/content remain during loading and NoMusic state only when
  load complete with zero songs; when loading completes to zero -> NoMusic; when songs appear -> restore tab content.
  Navigation away from Music/albums/songs stops refresh timers; back to Music restores nested tab/scroll. Music pages
  replace P6-B4 placeholders; no fake data.
- **Songs ordering/grouping.** Sort enum order as above; default Title; persisted immediately on change and on page
  back restored from page state (page state t also restores genre+scroll). Grouping per selected sort:
  - Title: character groups via `MediaGroupingHelpers` labels `0-9`, `A`–`Z`, `…` in that order, every label present
    even if empty (empty `ListGrouping` retained to keep index stable; `HidesIfEmpty=True` hides empty headers in
    list), accented Latin folded to base letter per existing core deviation (record; upstream WinRT CLDR would
    locale-sort; en-US only scope).
  - Album: group key `Media.Album.Name` else `LibraryContext.Music.UnknownAlbum.Name`, ordered alphabetically,
    UnknownAlbum group moved to first position.
  - Artist: group key `MainArtist.Name` else UnknownArtist.Name, alphabetical, UnknownArtist first.
  - Year: year string if >0 else `…`, order descending numeric with unknown last (0 key last).
  - DateAdded: group by local date, display `ToString("d", CurrentCulture)`, unknown/default date -> `…`, descending.
  Genre filter: null all; empty string only songs with blank genre; nonempty `GenreHelpers.MatchesGenre`
  (splits `,`/`;`, trims, case-insensitive current culture); Genres list from library; while loading, missing selected
  genre is retained; when library finishes and genre no longer exists -> SelectedGenre=null and refetch; changing
  genre/sort resets scroll (page state vertical offset 0) and updates groups immediately.
  Song click: queue filtered Songs (display order across groups) and play clicked, origin `QueueOrigin.ForLibraryQueue
  (media)`; no-op on empty; shuffle and play shuffles filtered Songs (same set); loading refresh every 5 s; list
  sync <5000 else replace; context item live; group headers not sticky for songs? Zoomed-in ListView group styles
  MediaListViewHeaderItemStyle with sticky? SemanticZoom ListView default sticky group headers; behavior per template;
  alternating rows.
- **Albums ordering/grouping/filter.** Sort enum Title/Artist/Year/DateAdded persisted key; default Title; album
  grouping: Title = character group of album Name, UnknownAlbum mapped to `…` (last label group, not first),
  empty alphabet groups retained; Artist = `ArtistName` group alphabetical, UnknownArtist group first; Year =
  group year descending, unknown last; DateAdded date descending, unknown `…`; albums with any song matching genre;
  songs set = all filtered songs for shuffle; album art loaded phase 0 on container realization; `UpdateProperties`
  before grouping; card click opens details (no queue action); context flyout album commands; group overview labels
  jump; grouping updates replace collection; no selection; page state/scroll restore; no sort visual-state except
  shared.
- **Artists grouping.** No sort/genre UI; groups only Title character groups with same label set and UnknownArtist
  mapped to `…`; groups sorted by character labels, empty groups retained; artists data `LibraryContext.Music.Artists`;
  `Songs` for shuffle = all library songs; group/card click opens details; card no photo; context artist commands;
  loading refresh every 5 s; sync groups; scroll restore; no selection.
- **AlbumDetails.** Navigation accepts `AlbumViewModel` or `NavigationMetadata{Parameter: AlbumViewModel}`; else
  invalid -> log + error notification/back (do not crash). On navigate: `UpdateProperties`, `SortedItems` = related
  songs ordered by TrackNumber (0 -> uint max) then Name current culture; empty album -> empty list/no crash; load
  album art if null; year nullable; SongsCount; TotalDuration sum; caption formatting exact; Play command requires a
  first item (`FirstOrDefaultConverter` parameter) and queues all sorted items with album origin; Shuffle queues
  sorted items shuffled; no Enqueue-all button in CommandBar (audit resolved; context menu on tracks only provides
  item/queue actions); track click same queue; context ShowArtist when MainArtist resolves; scroll-linked header
  animation values above; scrollbar margin adjusted by cover height+header margin; no sticky group; snapshot once
  per navigation; back returns to album grid with prior sort/filter/scroll.
- **ArtistDetails.** Navigation accepts `ArtistViewModel`/metadata else invalid path; `GroupedAlbums` = related songs
  ordered TrackNumber then Name, grouped by Album or UnknownAlbum, groups ordered Year descending (null 0 last),
  each `AlbumMediaGroup`; async load missing album art for all groups; SongsCount/TotalDuration; Play(media) queues
  flattened groups with artist origin; if media null use first item (guard empty); Shuffle same list shuffled; header
  formatting `N albums • N songs • runtime`; album group headers 72 art/name/year; track rows track numbers, album
  column hidden; no sticky headers; group header not tab stop; scroll animation; back restores artist grid scroll.
- **Context menus/common item UI.** Media item flyout per shared matrix: Play (Play/Pause glyph per state), PlayNext
  (PlayAdd F5EB), AddToQueue (PlaylistMusicAdd F00C2), AddToPlaylist(existing; New playlist deferred P7-B5),
  Properties/OpenWith/OpenInFileExplorer/SetPlaybackOptions deferred items disabled with tooltip until P7-B12/P8-B2,
  ShowAlbum (E93C)/ShowArtist (E77B)/ShowPlaylist (F00A8) conditional; album context flyout uses album commands and
  ShowAlbum/ShowArtist; artist context uses artist commands + ShowArtist. No selection/checkbox/Ctrl+A anywhere in
  music pages (SelectionMode None; no SelectionBar). Keyboard: Tab/arrows/Home/End/PageUp/PageDown/Enter, group
  overview jump, flyout keyboard per P6-B2; focus ring/AccessKit card/list/group labels.
- **Edge/error/async states.** Empty library displays NoMusic; empty albums/artists lists (possible if songs exist
  but no tagged albums? unknown buckets ensure at least Unknown; still handle empty groups) show empty grid/overview,
  no crash; metadata missing -> UnknownAlbum/UnknownArtist/UnknownGenre; invalid art -> placeholder; I/O/metadata
  errors logged and per-item safe; loading indicators debounced? Music page uses immediate `IsLoading` from library,
  no 800ms debounce (only folder pages do); progressive 5 s refresh; navigating away stops timer; sort/filter values
  persisted; page state cleaned; no internet artist images; no multi-disc grouping (group by album only; track
  numbers order; disc metadata not used upstream — do not invent); no playlist creation from music pages (P7-B5).

### Design & icon contract
- **MusicPage**: header "Music" 32 TitleMedium margin 56,0,16,0 (minimal 16? `ContentPageMinimalPadding`), top-nav
  items 18 px `TopNavigationViewItemFontSize`, AccessKeys, selection accent; footer Add folder NewFolderGlyph E8F4
  16 optical + 8 label, desktop; Mica/transparent; empty NoMusic: AudioOffGlyph F0036 128 accent (minimal 96/margin
  0), title/message, accent Add button with NewFolderGlyph; minimal icon/text collapse; top/nested paddings.
- **SongsPage**: Shuffle accent button with ShuffleGlyph E8B1 mirrored + 8 gap label; Sort DropDown transparent
  sort glyph E8CB + label "Sort by: " + accent value; Genre filter E71C + "Genre: " + accent value max 140;
  sort/genre menus BottomEdgeAlignedRight (mirror RTL), RadioMenuFlyoutItems; group header SemiBold trimmed with
  tooltip, `MediaListViewHeaderItemStyle`; group overview buttons SubtleButton SemiBold Subtitle, 8-column wrap,
  min size `GridViewHeaderItemMinHeight`, disabled if no integer count/empty; grouped ListView tracks use
  `MediaListViewItem` full row (track/album/artist/duration columns per template), alternating row backgrounds/border,
  playing badge; minimal hides sort/genre text, paddings, group overview padding.
- **AlbumsPage**: Shuffle button; sort E8CB, genre E71C same dropdown style; album cards `AlbumGridViewItemTemplate`
  168×160 art, title/artist fallbacks, placeholder E93C 56, 8 radius/hover play; group headers; overview grid; art
  loads on container content changing phase 0; click opens details; context album flyout.
- **ArtistsPage**: Shuffle button; circular artist cards 168×160 with radius 99, centered title, placeholder E77B
  56, no art/photo/caption; group headers/overview; click opens details; context artist flyout; no sort/filter.
- **AlbumDetails**: header stack/design exact metrics above; cover 192 radius Overlay 8, placeholder E93C 64,
  acrylic header radius X8/Y12, shadow, 1 px elevation border; title 32 TitleMedium, subtitle 20 Subtitle, caption
  Body tertiary; Play accent AppBarButton PlayGlyph E768 label Play, Shuffle default ShuffleGlyph label; transparent
  CommandBarEx DefaultLabelPosition Right, MoreButton EllipsisDefaultButtonStyle, margins/padding set to match;
  list header 112; track rows `MediaListViewItem` track number visible/album false; alternating rows; scroll header
  animation constants (cover/background/button/clamp) with reduced-motion static end state.
- **ArtistDetails**: header same acrylic/cover pattern; circular cover 192 radius 96 solid secondary + Contact E77B
  64; title/subtitle/caption as formulas; Play/Shuffle buttons; album group header tile 72×72 radius 4/elevation
  shadow with art or E93C 32, album name BodyStrong, year Caption tertiary; tracks `MediaListViewItem` track numbers;
  group padding top medium, no sticky headers, non-tab-stop headers; alternating rows.
- **Icons**: Shuffle E8B1 (mirror F0021), Play E768, Pause E769, Add F5EB, Playlist add F00AA/F00AB, Playlist F00A8,
  Album E93C, Artist Contact E77B, Sort E8CB, Filter E71C, MusicOff F0036, NewFolder E8F4, document/folder/media
  glyphs from P6-B2 register; all strings from en-US keys (NoMusicPanel*, NoMusic, Music, Songs, Albums, Artists,
  ShuffleAndPlay, SortBy, FilterByGenre, AllGenres, UnknownGenre, UnknownAlbum, UnknownArtist, SongsCount,
  AlbumsCount, RunTime, ShowAlbum, ShowArtist, Play, etc.); no hardcoded UI copy.

### Placeholder & deferral rules
- **Real in P7-B4:** MusicPage, SongsPage, AlbumsPage, ArtistsPage, AlbumDetailsPage, ArtistDetailsPage replacing
  their P6-B4 placeholders; all sorting/genre/grouping/scroll/persistence/play/shuffle/details/context live actions;
  no fake library data; real LibraryContext/metadata/thumbnail services; context menus live for Play/Next/Queue/
  ShowAlbum/ShowArtist and existing-playlist add.
- **Explicit deferrals:** AddToPlaylist "New playlist" flow/creation = P7-B5 (existing playlist adds work now; New
  playlist item disabled/tooltip until P7-B5 enables; no duplicate dialog here). Properties/OpenWith/OpenInFileExplorer/
  SetPlaybackOptions context entries = P7-B12/P8-B2 (rendered disabled with reason until owning batch, enabled then,
  matrix tested in B12). Player surface/detail playback destination = P7-B10 placeholder until real player (clicks
  queue/play through real state now). Artist photos/internet loading: upstream TODO/no implementation; do **not**
  fetch internet images; circular placeholder avatar is final upstream parity (document). Multi-disc grouping, track
  "disc" column, selection/multi-select/Ctrl+A/Delete, album enqueue-all button, playlist creation/import, "pin" are
  not upstream music-page features — do not add. Snapshot-only details pages intentionally do not live-update with
  progressive library changes (record; revisit only if upstream changes). Search results/details from B6 later.

### Upstream reference method
From `/home/zain/Projects/screenbox`:
1. Shell/pages: `MusicPage.xaml` (194) + `.xaml.cs` (118; nested state), `MusicPageViewModel.cs` (63);
   `SongsPage.xaml` (286) + `.xaml.cs` (223; sort/genre handlers, page state), `SongsPageViewModel.cs` (235);
   `AlbumsPage.xaml` (259) + `.xaml.cs` (212), `AlbumsPageViewModel.cs` (251; grouping/filter/art);
   `ArtistsPage.xaml` (150) + `.xaml.cs` (69), `ArtistsPageViewModel.cs` (99).
2. Details: `AlbumDetailsPage.xaml` (261) + `.xaml.cs` (261; header animation constants/subtext), `AlbumDetailsPageViewModel.cs`
   (101); `ArtistDetailsPage.xaml` (353) + `.xaml.cs` (181), `ArtistDetailsPageViewModel.cs` (116); Album/Artist VMs.
3. Helpers/templates: `MediaGroupingHelpers.cs`, `GenreHelpers.cs`, `LibrarySettingsContext.cs` keys/defaults,
   enums; `GroupedViewTemplates.xaml`, `GridViewItemTemplates.xaml`, `MediaListViewItem.xaml`, `CommonGridViewItem.xaml`,
   `Behaviors/*`, `Styles/ItemContainer.xaml`; `Humanizer.ToDuration`, `ItemLabelHelper.GetValueOrFallback`.
4. Strings: XML-query keys listed in design; plural variants `SongsCount_*`, `AlbumsCount_*`, `ItemsCount_*`,
   run time, fallbacks, sort/genre automation names.
5. Tests: port `SongsPageViewModelTests.cs` + `AlbumsPageViewModelTests.cs` (8 each) exactly; no upstream
   Artists/Details tests -> source-derived new tests. Use `graphify explain "SongsPageViewModel"`,
   `graphify explain "AlbumsPageViewModel"`, `graphify explain "ArtistDetailsPageViewModel"`, `graphify explain
   "AlbumDetailsPageViewModel"`, `graphify query "music library sort genre group album artist details" --budget 200`.
6. Existing core: `crates/screenbox-core/src/view_models/{songs_page,albums_page,base_music_content,music_page,artist}.rs`,
   `helpers/media_grouping.rs`; retain documented en-US CLDR deviation (0-9/A-Z/…, Latin folding) and extend
   `context/localization.md`/ui-design; verify with core tests.

### Rust deliverables
- `crates/screenbox-app/src/pages/music/{music,songs,albums,artists,album_details,artist_details}.rs`, grouped
  list/grid widgets and semantic-zoom jump list, album/artist cards/details header widgets, tests, E2E scenario
  `tests/e2e/scenarios/p7_b4_music.*`, goldens `tests/golden/p7/music-*`.

### Verification gate
- Fixture library yields exact songs/albums/artists counts/orderings for every sort (Title/Album/Artist/Year/
  DateAdded) with group labels 0-9/A-Z/…, empty groups stable, UnknownAlbum/UnknownArtist/UnknownGenre buckets,
  accented Latin folding per recorded deviation; sort/genre persist across restart; genre filter (all/unknown/
  comma/semicolon/case-insensitive) matches; selected missing genre reset behavior while loading vs complete passes;
  song click queues filtered displayed order; album/artist click opens details; album art async load; album/artist
  details header metrics/subtext/track ordering/group-by-album/unknown groups verified; play/shuffle queue origins
  correct; snapshot details behavior asserted; no selection UI exists; context menu live/deferred matrix matches;
  invalid parameters error/back; loading progressive 5 s/refresh-stop; scroll/sort/filter state restores on back;
  E2E `music_library` + goldens light/dark/default/minimal approved; accessibility/keyboard/focus/AccessKit groups
  and rows verified; 10k songs scroll ≥58 fps and bounded artwork cache; no hardcoded strings; no `Current batch/ui_components.md`
  edits.

### Handoff & context updates
- `context/ui-design.md`: music layouts/cards/group header/jump list/details header metrics+animations, sort/filter
  options and icons, unknown bucket behavior, no-selection/no-artist-photo facts, deferred context items;
  `context/persistence.md`: sort keys/defaults; `context/localization.md`/grouping deviation; `context/batch-log.md`:
  P7-B4 entry; `handoff/CURRENT.md`: promote P7-B5.

---

## P7-B5 — Playlists pages & dialogs

- **Depends on:** P7-B1, P3-B4 (plus P2-B4 collage service)
- **Source map:** `Screenbox/Pages/PlaylistsPage.xaml` (306) + `.xaml.cs` (86),
  `Screenbox/Pages/PlaylistDetailsPage.xaml` (298) + `.xaml.cs` (265),
  `Screenbox.Core/ViewModels/{PlaylistsPageViewModel,PlaylistDetailsPageViewModel,PlaylistViewModel,PlaylistItemViewModel}.cs`,
  `Screenbox/Dialogs/{CreatePlaylistDialog,RenamePlaylistDialog,DeletePlaylistDialog}.xaml(.cs)`,
  `Screenbox/Behaviors/AddToPlaylistFlyoutBehavior.cs`, `Screenbox/Flyouts/MediaMenuFlyout.xaml(.cs)`,
  `Screenbox/Controls/{SelectionBarControl,MediaListViewItem}.xaml(.cs)`, `Screenbox/Templates/GridViewItemTemplates.xaml`
  (Playlist card), `Screenbox/Styles/{ItemContainer,CommandBar,Icon}.xaml`, `Screenbox/App.xaml` tokens,
  `PlaylistThumbnailService` (P2-B4), `IPlaylistService.List/Delete/Import/Export/Save`, `IFilesService.Pick*`,
  `CommonViewModel`/queue origin messages, `Strings/en-US/Resources.resw` playlist/dialog/notification keys,
  `KeyboardResources.resw` (`CommandMoreOptionsKey`, `CommandPlayKey`, `CommandShuffleAndPlayKey`,
  `CommandMultiSelectKey`). Tests: no dedicated PlaylistsPage/Details unit tests upstream; existing
  `PlaylistViewModelTests`, `PlaylistThumbnailService` tests, `PlaylistItemViewModel`/persistence tests in P2/P5 are
  reused; add B5 tests for page/dialog behaviors. Upstream ref `e267e222`.

### Tasks
1. **T7.5.1 Playlists landing page** — port `PlaylistsPage`: header row Playlists title (`TitleMediumTextBlockStyle`,
   left) + header create `SplitButtonEx` (main `CreatePlaylistCommand`; chevron `CreatePlaylistFlyout` with
   `ImportPlaylistCommand` E8B5 mirrored; standard split style, `IsSecondaryButtonTabStop=True`, secondary AccessKey
   `CM`; label `NewPlaylist`, Folder? no, Add glyph E710 + 8 gap text); subheader row with MultiSelect ToggleButton
   (icon E762 + label `Multiselect`, AccessKey `CE`, two-way `Selection.IsSelectionModeActive`), SelectionBar
   overlay, then GridView of playlist cards (`PlaylistGridViewItemTemplate`, `GridViewItemMediaCardStyle`,
   `IsItemClickEnabled`, click opens PlaylistDetails via `Common.OpenPlaylistCommand`, no selection mode by default,
   Context ItemFlyout, ThumbnailGridViewBehavior, Ctrl+A select-all, footer reserve); empty state hides header
   create/subheader/grid and shows `NoPlaylistsViewer` (`ContentUnavailableView` title `NoPlaylistsPanelHeader`,
   message `NoPlaylistsPanelSubtext`, icon PlaylistOffGlyph F00A9 128 accent, accent `SplitButtonEx` create/import
   with Add glyph E710 + label, AutoFocus); minimal state hides header/subheader labels, shrinks empty icon to 96
   with margin 0, minimal paddings; selection state hides MultiSelect toggle, shows SelectionBar, GridView Multiple/
   item-click off; RTL multiselect glyph EA98; list/card live updates from `PlaylistsContext.Playlists`.
   Behavior: card order = context order (DB list order; new create/import inserted at index 0; no sort UI; rename/
   delete do not reorder); card title Name, caption `ItemsCount(n)` (no duplicate check); card click opens details;
   card context menu Play/PlayNext/AddToQueue playlist commands (with playlist origin), Select, then Rename (Symbol
   Rename), Export (EDE1 mirrored), separator, Delete (Symbol Delete, critical red foreground in all menu states);
   header create/import actions, empty-state same; dialogs/validation below; notifications for create/rename/delete/
   import success; import picker `.m3u8`/`.m3u`, cancel/empty no-op; export M3U8 via save picker; no clear-all;
   no multi-select delete confirmation (bulk DeleteSelected calls per-playlist delete directly); thumbnail collage
   loaded/updated by P2 service.
2. **T7.5.2 Playlist details page** — port `PlaylistDetailsPage`: scroll-linked acrylic header (cover 192×192
   radius Overlay 8, collage image or PlaylistGlyph 64 placeholder, shadow; title 32 TitleMedium Name no-wrap;
   caption Body tertiary margin 20 top `GetSubtext(items)` = `N items • runtime`; transparent CommandBarEx with
   Play accent PlayGlyph E768/label/AccessKey CP/AutoFocus, Shuffle ShuffleGlyph + label CH, Add files Symbol Add +
   label `AddFiles`, Rename Symbol Rename, Export EDE1 mirrored + label `Export`, Delete Symbol Delete + label
   `Delete`; CommandBar AccessKey CM; button panel offset 40; cover/background/button scroll animation constants
   clamp 96/64, background scale 0.625/0.75, cover scale 0.5/0.6; header padding 12; no background image (upstream
   background visual commented out — acrylic only); ListView tracks `MediaListViewItem` with album column visible,
   track number hidden, header padding 112, alternating rows, footer reserve, context ItemFlyout, AllowDrop,
   CanReorderItems true, FocusOnItemClick, drag/drop; empty state `NoPlaylistItems`; no selection). Behavioral:
   playlist parameter validation (`PlaylistViewModel` or NavigationMetadata wrapper; invalid -> log+error/back);
   subscribe Source.Items.CollectionChanged, FirstItem = first, debounce 50 ms Play/Shuffle CanExecute; Play(item)
   builds queue at item's index across all playlist items with playlist origin, plays; Shuffle shuffles all item
   media with playlist origin; Add files picker multi-file supported filter, load details async, append via
   `AddItemsAsync` (Success PlaylistItemsAdded notification); Remove item removes then SaveAsync immediately (no
   confirmation); drag reorder built-in updates collection -> 50 ms debounced SaveAsync; external drop accepts only
   StorageItems (Copy, caption AddToPlaylist), computes drop index, `TryParseQueueAsync` expands folders/playlist
   files, `AddItemsAtIndexAsync` inserts at drop index (append if invalid/end) with Success notification; empty/
   unsupported drop no-op; Export save picker default Source.Name, type `FileDisplayNameM3U8`, extension `.m3u8`,
   start MusicLibrary, service writes items in current order; cancel no-op; Rename dialog then no-op if same; Delete
   confirm dialog -> delete service -> Success PlaylistDeleted -> if Frame.CanGoBack go back (to Playlists); playlist
   thumbnail refresh after edit (collage cache) per P2; unavailable items greyed/disabled foreground but remain,
   playback failure surfaces Error MediaLoadFailed; no selection.
3. **T7.5.3 Add-to-playlist flyouts & dialogs** — port shared `AddToPlaylistFlyoutBehavior` exactly: populate target
   MenuFlyout/SubItem on every Opening; first item Create new playlist (Symbol Add) -> CreatePlaylistDialog, resolve
   targets to media, create PlaylistViewModel with name, add all items, SaveAsync, insert at `PlaylistsContext.Playlists`
   index 0 (no explicit PlaylistCreated notification in this path upstream; test/document), no-op on cancel/empty;
   separator; if no playlists -> disabled `NoPlaylists` item; else one MenuFlyoutItem per playlist name -> resolve
   targets best-effort (StorageItemViewModel.Media, MediaViewModel, IMediaContainer.Media, Album.OrderedSongs,
   Artist.OrderedSongs, Playlist items, MediaCollection.GetPlayableItemsAsync best-effort catches failures,
   SelectionViewModel selected items, lists) then `Playlist.AddItemsCommand`; Success PlaylistItemsAdded from
   PlaylistViewModel; no item when targets resolve empty (no crash); flyout closes on selection; keyboard per P6-B2.
   Dialogs: CreatePlaylistDialog (Title CreateNewPlaylist, primary Create accent default, close Cancel, TextBox
   placeholder CreatePlaylistPlaceholder, initial selected text `NewPlaylistDefaultName` "Untitled playlist", max
   length 100, primary enabled iff trimmed non-empty and length ≤100, cancel/blank returns null; duplicates allowed);
   RenamePlaylistDialog (Title RenamePlaylist, primary Rename, close Cancel, current name selected-all, same
   validation/trim, page ignores unchanged name); DeletePlaylistDialog (Title DeletePlaylist, message
   DeletePlaylistConfirmation(name), close Cancel, primary Delete danger red critical fill/opacity states, no
   secondary/default primary specified upstream, Esc cancel, scrim no dismiss; cancel leaves playlist). Dialogs trap
   focus, Enter default primary for create/rename (Delete has no DefaultButton), Esc close; focus restoration;
   dialogs themed/FlowDirection; errors from save/rename/delete/export/import notify Error + preserve state.
4. **T7.5.4 Tests & E2E** — port/extend playlist VM/core tests (P2/P5 cover persistence/collage); new tests for
   PlaylistsPage create/rename/delete/import/export/selection commands, ordering/notification behavior, bulk delete
   no-confirm, dialogs validation (trim/blank/max 100/duplicate allowed/same-name no-op), AddToPlaylist target
   resolution matrix/no playlists/new playlist path, PlaylistDetails parameter validation, play index/origin, shuffle,
   remove/save, add files filtering/details/append, drop index/expansion/unsupported, reorder debounce save, export
   file contents/cancel, delete/back, thumbnail refresh, unavailable items; E2E `playlists_crud`: empty state →
   create via dialog (validation) → import M3U → add media from Home/Music/Video context → open details → reorder via
   drag → external file drop at index → remove item → export M3U8 verify contents → rename → delete confirm (cancel
   then confirm) → bulk select play/queue/delete selected (no confirm) → restart persistence/collage cache → empty
   state; goldens landing/details/dialogs/empty/minimal/light/dark.

### Behavioral contracts
- **Playlists landing state.** Empty `Playlists` -> empty state (header create/subheader/grid hidden); nonempty ->
  header/subheader/grid visible. Selection mode: toggle via MultiSelect, Ctrl+A when nonempty (enters mode + select
  all), card Select command; MultiSelect toggle hidden while active; GridView Multiple and no item click; SelectionBar
  visible; Escape/Clear exits/clears; select-all tri-state/count `PlaylistsSelected(n)` (One/Other), no AddToPlaylist/
  Remove standard buttons; extra Delete AppBarButton with `Delete` accelerator. Commands:
  - PlaySelected: flatten selected playlists in selection order, each item's QueueItem origin ForPlaylist(playlist),
    set queue at 0 play true; if no queue items, still clear selection; clear selection after.
  - PlaySelectedNext: reverse selected playlist order then for each send PlayNext of its items with playlist origin
    (so final insertion order matches original selection order); clear selection.
  - AddSelectedToQueue: append each selected playlist's items with playlist origin in selection order; clear.
  - DeleteSelected: for each selected playlist call delete directly (no confirmation), fire-and-forget async; clear.
  Selection CanExecute updates on SelectedRanges CollectionChanged; empty selection disables. Create dialog cancel/
  blank no creation; success new card at index 0 + Success PlaylistCreated; rename dialog cancel/blank/same no-op;
  success Success PlaylistRenamed; delete confirmation primary -> service delete + remove from context + Success
  PlaylistDeleted; cancel no-op; bulk delete no dialog but still notifications per playlist; import cancel/empty
  no-op; success new card index 0 + Success PlaylistCreated; export cancel no-op; export error no partial. Card context
  Delete uses dialog; red critical Delete menu foreground; no Clear all/favorites/pin/sort; card order stable otherwise.
- **Playlist details state.** Parameter invalid -> error notification + back. Header live binds Name/Thumbnail/Items/
  FirstItem; collection changes update caption/FirstItem/thumbnail debounce/commands. Play(item) start index = item
  index (fallback 0), queue every item in current order with playlist origin, shouldPlay true; Shuffle uses all media
  shuffled with playlist origin; Add files appends supported files (filter `IsSupported`), loads details, emits one
  PlaylistItemsAdded; Remove removes exactly item then immediate save; reorder uses ListView move + debounced save;
  external drop only storage items; drop index; folders/M3U expanded via queue parser; insert order preserves source
  order; success notification count; unsupported items ignored; drag-over non-storage sets None (no drop). Export
  current order as M3U8, picker default name Source.Name, cancel no-op; Rename/Delete dialogs as above; delete returns
  to Playlists if possible; no selection/multi-select; item context flyout: Play/PlayNext/AddToQueue/AddToPlaylist/
  ShowArtist (E77B), Remove (E894), deferred properties/file items disabled per B12; unavailable media greyed
  (`ViewModel.IsAvailable=false` disabled foreground) remains visible/removable; playback error notification.
- **Collage/thumbnail.** Use P2-B4 `PlaylistThumbnailService`: 400×400 JPEG from 1–4 artworks, placeholder
  PlaylistGlyph while empty/building, refresh 50ms after changes within scan window, delete cached file when empty,
  cache read even for empty playlist placeholders, dedupe/cancel superseded operations; card/details update live;
  not a fake image. P2 tests retained; B5 asserts UI refresh after add/remove/reorder/rename/delete.
- **Dialogs/edge cases.** Create: open with default "Untitled playlist" selected; typing trims; whitespace-only/
  >100 disables primary; primary Enter creates only when enabled; cancel/Esc/scrim (no close) returns null; duplicate
  names allowed (new record/id; cards may show same name). Rename: current name selected all; whitespace/>100 disabled;
  cancel/same no-op; success notification uses new name. Delete: message includes name; red Danger primary only;
  cancel/Esc no deletion; primary deletes then back; errors notify and keep page. Focus trap/initial focus/focus
  restore per P6-B2. Import: picker filters .m3u8/.m3u; imported name = file DisplayName (extension stripped by
  platform display name); empty playlist no creation; items inserted preserving M3U order; success PlaylistCreated.
  Export: save picker type display `FileDisplayNameM3U8`, extension .m3u8; file contents UTF-8 M3U8 with one line per
  item in order; cancel no file; failure Error notification. All dialogs/pages no hardcoded strings; no confirmation
  added where upstream has none (bulk delete) — document this behavior explicitly in parity notes/tests.

### Design & icon contract
- **Playlists landing**: header title Playlists 32 TitleMedium, content padding 56 (minimal 16); header create split
  button standard style, Add glyph E710 16 + 8 gap label NewPlaylist; chevron E96E with import menu item E8B5
  mirrored; subheader minheight 48, MultiSelect ToggleButton icon E762 (RTL EA98) + label, AccessKey CE; selection
  bar card 48/radius 8/commands per P6-B2; playlist cards `PlaylistGridViewItemTemplate` (168×160, collage thumbnail
  UniformToFill, placeholder PlaylistGlyph F00A8 56, title BodyStrong 2 lines, caption ItemsCount Caption tertiary,
  hover accent play circle/Pause badge); empty state icon PlaylistOffGlyph F00A9 128 accent (96 minimal), title/
  message, accent split create/import; minimal labels hidden, paddings reduced; RTL flyout placement mirrored.
- **Playlist details**: acrylic header (radius X8/Y12, shadow, 1px elevation border), cover 192 radius 8 with collage/
  placeholder PlaylistGlyph 64, title 32, caption Body tertiary `N items • runtime`; transparent CommandBarEx
  DefaultLabelPosition Right, play accent E768, shuffle E8B1 mirrored, Add Symbol Add, Rename Symbol Rename, Export
  EDE1 mirrored, Delete Symbol Delete; header scroll animation (background scale/opacity, cover scale/translate,
  text translate, caption fade, button panel translate 40); list header 112; rows `MediaListViewItem` album column
  visible/track hidden, alternating card rows/border, playing indicator accent entire row when active, unavailable
  disabled foreground, context menu icons per shared register; empty `NoPlaylistItems`; no selection controls.
- **Dialogs**: ContentDialog standard modal surface/radius 8/elevation/focus trap; create/rename text field header?
  (no Header, placeholder), primary accent default, cancel close; delete danger primary red at normal/hover/pressed
  opacity 1/0.9/0.8, message body, cancel close; all typography from tokens; buttons right aligned; FlowDirection
  from app; no new icon other than Symbol Add/Rename/Delete and export EDE1.
- **Icons**: PlaylistGlyph F00A8, PlaylistOffGlyph F00A9, PlaylistAdd F00AA/F00AB, Add E710/Symbol Add, Delete Symbol
  Delete/E74D, Rename Symbol Rename, Export EDE1 mirrored, Import E8B5 mirrored, Play E768, Shuffle E8B1/F0021, Add
  F5EB, queue add F00C2, ShowArtist E77B, Remove Clear E894, MultiSelect E762/EA98; all present in P6-B2 register.
- **Strings** from `Resources.resw`: Playlists, NewPlaylist, CreateNewPlaylist, ImportPlaylist, Export, Rename,
  Delete, DeletePlaylist, DeletePlaylistConfirmation, Cancel, Create, RenamePlaylist, Playlist placeholders/default
  name, NoPlaylistsPanelHeader/Subtext, NoPlaylistItems, ItemsSelected/PlaylistsSelected, ItemsCount, RunTime,
  Multiselect, AddFiles, Play, ShuffleAndPlay, notifications PlaylistCreated/Deleted/Renamed/ItemsAdded, AddToPlaylist,
  NoPlaylists; no hardcoded UI copy.

### Placeholder & deferral rules
- **Real in P7-B5:** PlaylistsPage and PlaylistDetailsPage replace their P6-B4 placeholders fully; create/rename/
  delete/import/export/add/remove/reorder/drop/play/queue/selection/dialogs/collage/context/shared add-to-playlist
  are live against real P3/P2/P5 services. This batch owns the shared `AddToPlaylistFlyoutBehavior` and playlist
  dialogs; other pages (Home/Music/Videos/PlayQueue) consume them. Reorder persistence, missing item visuals,
  unavailable playback errors, empty states and notifications complete.
- **Explicit deferrals:** Properties/OpenWith/OpenInFileExplorer/SetPlaybackOptions context entries = **P7-B12/P8-B2**
  (render disabled with reason until owning batch; Play/Next/Queue/AddToPlaylist/Remove/ShowArtist live now). Player
  surface after clicking Play = **P7-B10** placeholder until real player; queue/navigation calls are real now.
  Playlist search/category pages = **P7-B6**; MPRIS/desktop notifications/file associations = **P8** (in-app
  notifications functional). Collage generation service itself P2-B4 is already complete; B5 only wires UI/refresh.
  Bulk selection Delete intentionally **no confirmation** and detail Delete returns back; do not add confirmations/
  extra safety UI that upstream lacks (record in parity notes). No pin/favorites/clear-all/sort controls, no
  playlist-item multi-select/selection bar, no nested playlist inside playlist, no cloud sync.
- **No fake data:** fixtures only through services/tests; production pages use persisted playlists; empty state
  real when zero playlists; placeholder PlaylistGlyph/collage placeholders are visual loading states, not fake data.

### Upstream reference method
From `/home/zain/Projects/screenbox`:
1. Landing: `Pages/PlaylistsPage.xaml` all; `.xaml.cs` create/rename/delete/export/dialog/Ctrl+A; `PlaylistsPageViewModel.cs`
   all (create/rename/delete/import/export/selection commands); `PlaylistViewModel.cs` (collection save 50ms/thumbnail
   refresh/scan window/AddItems/AddItemsAtIndex/Rename/Save); `PlaylistItemViewModel.cs`.
2. Details: `Pages/PlaylistDetailsPage.xaml` all; `.xaml.cs` (header animation constants/subtext/drop/drag/rename/
   delete/export commands); `PlaylistDetailsPageViewModel.cs` (parameter/play/shuffle/remove/add files/drop/export/
   delete/rename/collection debounce); `MediaListViewItem` unavailable states.
3. Dialogs/behavior: `Dialogs/{CreatePlaylistDialog,RenamePlaylistDialog,DeletePlaylistDialog}.xaml(.cs)`;
   `Behaviors/AddToPlaylistFlyoutBehavior.cs` all (target resolution/populate/create/add); `MediaMenuFlyout` for
   playlist/item commands; SelectionBar/CommandBar styles.
4. Collage: `PlaylistThumbnailService.cs`, P2-B4 tests (`LoadThumbnailAsync_*`, `RefreshThumbnailAsync_*`), document
   400×400 JPEG/cache behavior.
5. Strings: XML-query playlist/dialog/notification keys listed above; plural variants.
6. Tests/evidence: reuse P2/P5 playlist/collage tests; add page/dialog/behavior tests; use
   `graphify explain "PlaylistsPageViewModel"`, `graphify explain "PlaylistDetailsPageViewModel"`,
   `graphify explain "AddToPlaylistFlyoutBehavior"`, `graphify query "playlist creation import export reorder
   selection" --budget 200`; verify exact lines with `rg -n`.

### Rust deliverables
- `crates/screenbox-app/src/pages/playlists/{playlists,details}.rs`, playlist dialogs (create/rename/delete),
  shared add-to-playlist menu builder, drag/drop/reorder wiring, tests, E2E scenario `tests/e2e/scenarios/p7_b5_playlists.*`,
  goldens `tests/golden/p7/playlists-*`.

### Verification gate
- Empty state/create/import/card order/notifications exact; create/rename validation (blank/trim/max 100/duplicate/
  same), cancel/scrim/Esc/Enter/focus trap; delete confirm/cancel/danger styling/back; bulk select play/queue/delete
  (no confirm) semantics and selection clearing; cards/context actions; details play index/order/origin, shuffle,
  remove+save, add files filter/append, external drop index/folder/M3U expansion/unsupported/copy caption, reorder
  persistence debounced, export file contents/order/cancel, unavailable item state/play error, empty state; collage
  400×400 JPEG/placeholder/refresh/delete and cache dedupe tests; AddToPlaylist target matrix/new playlist/no
  playlists/existing add; no selection bar in details; all dialogs keyboard/accessibility/goldens; E2E `playlists_crud`
  across restart + light/dark/minimal goldens; no hardcoded strings; no `Current batch/ui_components.md` edits.

### Handoff & context updates
- `context/ui-design.md`: playlist layouts/cards/empty/details header/dialogs/command matrix, collage behavior,
  deferred context entries, no-confirm bulk delete parity note; `context/persistence.md`: M3U8 import/export format
  examples and playlist save/reorder semantics; `context/batch-log.md`: P7-B5 entry; `handoff/CURRENT.md`: promote
  P7-B6.

---

## P7-B6 — Search experience

- **Depends on:** P7-B1, P3-B5
- **Source map:** `Screenbox/Pages/Search/{SearchResultPage,SongSearchResultPage,AlbumSearchResultPage,
  ArtistSearchResultPage,VideoSearchResultPage,PlaylistSearchResultPage}.xaml(.cs)` (340/109/106/97/98/86 XAML),
  `Screenbox.Core/ViewModels/SearchResultPageViewModel.cs` (195) + empty placeholder VMs for each category
  (`SongSearchResultPageViewModel` etc. are marker types; pages receive a `SearchResultPageViewModel` instance),
  `Screenbox.Core/Services/SearchService.cs` (131), `Models/{SearchResult,SearchSuggestion}.cs`,
  `Enums/SearchSuggestionType.cs`, `Pages/MainPage.xaml(.cs)` (search box/suggestion handling, P6-B4 wiring),
  `Screenbox/Controls/MediaListViewItem.xaml`, `Templates/{GridViewItemTemplates,SearchSuggestionTemplateSelector}.xaml`,
  `Screenbox/Helpers/ItemLabelHelper.cs`/`GlyphConverter` (suggestion accessible labels/icons),
  `Strings/en-US/Resources.resw` search keys (`SearchBoxPlaceholderText`, `SearchBoxToolTip`, `SearchResult*Header`,
  `SearchNoResults`, `SeeAll`, `Artists/Albums/Songs/Videos/Playlists`), `KeyboardResources.resw` Ctrl+F/access keys.
  No upstream search tests exist (verified); add B6 unit/E2E. Upstream ref `e267e222`.

### Tasks
1. **T7.6.1 Search box integration** — keep the P6-B4 shell wiring complete and align it with `SearchService`: focus via
   Ctrl+F/AccessKey `NF`/pane search button; placeholder `SearchBoxPlaceholderText`, accessible name
   `SearchBoxToolTip`, Find query icon; every UserInput TextChanged calls `SearchService.GetSuggestions(sender.Text)`
   directly (no debounce/async/history upstream) and updates suggestions preserving order; suggestion list rows show
   category icons and accessible names; Up/Down previews text without re-searching (UpdateTextOnSelect=False);
   Enter chooses highlighted suggestion (media -> play; album/artist/playlist -> details) or submits raw text; Escape
   closes list first (second clears text/focus per P6-B4); clear button clears; outside click/focus loss closes;
   query submitted trims, `SearchLocalLibrary(trimmed)` navigates `SearchResultPage` with `SearchResult`, then clears
   input/suggestions and closes overlay pane in compact/minimal; whitespace submit no-op; no recent-search/history
   storage (audit resolved: upstream has none); suggestion list per-keystroke performance measured for 50k library
   and must show latest query results (cancellation/sequence guard only if implementation becomes async; no stale
   suggestion list). Implement/verify the exact suggestion ordering/caps and None fallback below.
2. **T7.6.2 Search results pages** — port all six pages with shared `SearchResultPageViewModel`:
   - `SearchResultPage` landing: header `SearchResultHeader(query)` (`Search results for "{0}"`) TitleMedium;
     ScrollViewer content with sections in exact upstream order **Artists, Albums, Songs, Videos, Playlists**; each
     section StackPanel margin bottom 24, header min-height 32/margin bottom 12/padding 56 with Subtitle 20 title and
     right-aligned `SeeAll` HyperlinkButton when HasMore; only sections with results are visible; Artists/Albums use
     artist/album card GridViews; Songs uses MediaListViewItem ListView; Videos wide media GridView; Playlists
     PlaylistGridViewItemTemplate GridView; all cards/rows context flyouts with category-appropriate commands; no
     section pagination beyond caps; footer bottom reserve.
   - Category pages `Song/Album/Artist/Video/PlaylistSearchResultPage`: header `SearchResultSongHeader/Album/Artist/
     Video/PlaylistHeader(query)` (e.g. `Song results for "{0}"`), full result list/grid for that category only (no
     SeeAll), same item templates/row designs/context menus, footer reserve; page constructors do not resolve a new
     VM — OnNavigatedTo receives the `SearchResultPageViewModel` instance passed by SeeAll and sets DataContext;
     direct navigation without a VM parameter leaves no data (empty page) rather than crashing; all pages bind
     query/results from the captured SearchResult (snapshot; no live refresh).
   - Landing caps/adaptive count: songs = first 5 (`Take(5)`), videos/playlists = first 6 each; artists/albums initial
     counts derived from `SearchResultPage.GridView_OnSizeChanged`: desiredCount =
     floor(width / (CommonGridViewItemWidth + 10)) applied to Artists and Albums via `UpdateGridItems` (grow/shrink
     collections without resetting order; if width 0 no items until sized); HasMore* = visible < total after update;
     `SeeAll` commands only enabled when HasMore and navigate category page with `this` VM; category pages show full
     lists.
   - Result actions: song row click/play -> queue all `SearchResult.Songs` and play clicked with library queue origin
     (`PlaySong`), video click/play -> play that video media (`Play`), artist/album/playlist click -> open details,
     context menus: artists Play/Next/Queue/ShowArtist; albums Play/Next/Queue/separator ShowAlbum/ShowArtist; songs/
     videos Play/Next/Queue/AddToPlaylist + ShowAlbum/ShowArtist when resolved; playlists Play/Next/Queue with
     AddToPlaylist hidden; no selection in any search page; no empty-state panel — when no result exists the page shows
     only its query header (upstream exact; before submit the AutoSuggestBox None row shows `SearchNoResults(text)`),
     record this in parity notes.
3. **T7.6.3 Suggestion actions & semantics** — implement exact `SearchService` semantics: local-only, case-insensitive
   current-culture substring match on **Name only** (songs, videos, artists, albums, playlists; no genre, path,
   metadata fields), results ordered by match index ascending; suggestions per category max 6, total max 10,
   candidates in order Songs → Videos → Artists → Albums → Playlists, ranked by
   `(index*0.1)+average(word match indices)` when query has no spaces and matches, otherwise `index`; lowest first;
   if no candidates return one `SearchSuggestion(None, trimmedQuery)` whose row shows `SearchNoResults(trimmedQuery)`,
   no icon; choosing/clicking None calls SelectSuggestion which is a no-op for null Data and then clears input/
   suggestions (upstream quirk; keep and test); suggestion text substitution when navigating keyboard does not
   trigger TextChanged; selecting real suggestion navigates/plays and clears; no search history persistence, no
   recent-query list, no fuzzy/prefix-only/filter/tab/search-in-playlist behavior; `SearchResult` construction order
   and fields exact (Query, Songs, Videos, Artists, Albums, Playlists).
4. **T7.6.4 Tests & E2E** — new tests (no upstream): SearchService substring/order/culture caps/ranking/None fallback
   with 50k fixture; suggestion list update per keystroke/latest query; MainPage submit/selection/clear/focus/overlay
   close; SearchResultPage Load caps/show flags/HasMore/UpdateGridItems width math/SeeAll command navigation/pass VM;
   category pages DataContext/header/full lists/empty parameter; result play/queue/navigation/context matrices; no
   history persistence across restart; performance budget; E2E `search_flow`: Ctrl+F type query via injected text →
   suggestion icons/order/None row → keyboard Up/Down preview → Enter suggestion navigates/plays → Escape/clear →
   submit raw query → landing sections/caps/SeeAll → open each category page → play/open results → context menus →
   empty query/no-results header-only → compact/minimal overlay close → light/dark goldens.

### Behavioral contracts
- **Search query/suggestions.** Query handling trims for submit/suggestions; matching is case-insensitive
  `IndexOf` under current culture (accent-sensitive as platform collation; no normalization beyond `IndexOf`);
  suggestion caps/order/ranking exact above; song/video/artist/album/playlist suggestion icons Audio E8D6, Movies
  E8B2, Contact E77B, MusicAlbum E93C, Playlist F00A8; None has no icon and text `SearchNoResults(query)`;
  suggestion row accessible name formatted from category+text via `ItemLabelHelper.FormatAccessibleSearchSuggestionName`;
  keyboard Up/Down cycles items (wrap? upstream AutoSuggestBox default wrap/list behavior; implement standard list
  navigation with Home/End optional, Enter choose, Escape close; verify golden); selecting media plays via
  PlayMediaMessage, album/artist/playlist navigate details; raw submit with no suggestion goes to results page;
  clearing after any submit (chosen or raw) always empties query and suggestions; pane overlay closes after selection/
  submit in compact/minimal; focus moves to input after clear/escape, to results/page content after navigation.
- **Results page composition/flags.** `SearchResultPageViewModel.Load(result)` sets SearchQuery, stores result,
  ShowArtists/Albums when counts>0, ShowSongs/Videos/Playlists when counts>0 with Songs Take(5), Videos Take(6),
  Playlists Take(6); Show=false and empty lists when count 0; artists/albums collections start empty and fill via
  width-driven `UpdateGridItems`; HasMore* computed against full counts. No result -> all Show false, no empty panel,
  header only. `UpdateGridItems` calls SyncCollection for Artists/Albums with desiredCount clamped to source count,
  preserving existing prefix and appending/removing tails via BulkObservableCollection (no full replacement/flicker),
  then recomputes HasMore; width changes apply dynamically; categories order as upstream; all content snapshot for
  page lifetime (no live library updates/requery).
- **Category pages.** Receive the landing VM object via navigation parameter; bind DataContext exactly; header uses
  category-specific query string (`Song results for "{0}"`, etc.); show full `SearchResult.Category` collection with
  no SeeAll/pagination; direct navigation without VM leaves DataContext null/empty view (no crash); back returns to
  landing with same VM/caps/scroll positions (Frame back stack); category page has no extra filtering/sorting.
- **Actions/context.** Landing songs `PlaySong` queues `SearchResult.Songs` full ordered list and starts clicked at
  its index with library queue origin (not only visible 5); videos `Play` single media; click actions as above;
  album/artist/playlist context commands use their VM play/queue commands; AddToPlaylist available for media/mixed
  targets per P7-B5 (hidden for Playlist cards search landing/category); ShowAlbum/Artist hidden when null; no
  selection/multi-select in search pages; deferred Properties/OpenWith/FileExplorer/PlaybackOptions items follow
  shared B12 disabled-marker policy until enabled; player surface placeholder until P7-B10; errors from playback/
  navigation notify through existing channels.
- **Empty/edge states.** Empty library/dir: suggestions empty (GetSuggestions whitespace empty; no query no list),
  submit whitespace no-op; query with no matches -> None row before submit, landing header only after submit;
  category page with zero category results -> header only; long query/truncation handled by widget; rapid typing
  shows only latest query results (if async, sequence guard); duplicate names results ordered by match index and
  stable collection order; accents/case matched per current culture; huge 50k library responsive; no search history,
  persistence, filters, tabs, fuzzy matching, field-specific search, web/online results.

### Design & icon contract
- **Search landing/results**: header TitleMedium 32 page padding 56/minimal 16; section headers Subtitle 20 with
  32 min-height, bottom medium margin 12, right `See all` HyperlinkButton (accent) only if more; sections spacing
  24; grids use media content padding 52/minimal 12; songs ListView alternating row backgrounds/borders; artists
  circular cards; albums/playlists standard cards; videos wide cards; footer bottom reserve; ScrollViewer scrollbar
  margin; minimal padding switches; no new surfaces/section icons except item/category icons already registered.
- **Category pages**: same header style/margins/padding, full lists/grids with footer; no SeeAll; minimal padding
  switches via visual states; scroll position per page route default.
- **Search box/suggestions**: AutoSuggestBox Find icon E721, placeholder, clear button; suggestion row 16 icon + 8
  gap text; None row text-only; menu/list surface radius 8/elevation; accessible names/roles; focus underline; tooltip
  Ctrl+F; category icons as above; search box hides when `.search(false)` (gallery only).
- **Strings/icons**: all `SearchResult*Header`, `SearchNoResults`, `SeeAll`, `SearchBox*`, category labels from
  en-US resources; icon set uses P6-B2 register (E721/E8D6/E8B2/E77B/E93C/F00A8); no hardcoded copy; no new icons.

### Placeholder & deferral rules
- **Real in P7-B6:** all six search pages replace their P6-B4 placeholders; full SearchService suggestion semantics,
  landing sections/caps/adaptive artist-album counts/SeeAll, category pages, result actions/context, E2E/goldens.
  Shell search wiring from P6-B4 remains and is completed/tested here; no fake search data in app path.
- **Explicit deferrals:** AddToPlaylist/new playlist menu uses P7-B5's already-built shared behavior (real now);
  Properties/OpenWith/FileExplorer/PlaybackOptions context items disabled until P7-B12/P8-B2; player surface after
  play/click placeholder until P7-B10. **No** search history/recent queries (upstream has none), no filters/tabs,
  no online/fuzzy search; do not add. The None suggestion no-op is upstream parity (the no-results text is shown in
  the suggestion row; raw submit still reaches the results page when no suggestion is chosen) — test and record,
  do not silently change. Search result pages do not live-refresh after library changes (snapshot); no pagination
  on category pages beyond virtualization; category pages receive the same VM instance by design.
- **Out of scope:** search in network/SMB results, search within playlists/queue, offline/remote index, debounce/
  cancellation that changes observable suggestion order, search history storage, highlight/rank explanation UI.

### Upstream reference method
From `/home/zain/Projects/screenbox`:
1. Shell: `MainPage.xaml:201-228` AutoSuggestBox; `.xaml.cs` TextChanged/SuggestionChosen/QuerySubmitted/focus/
   overlay close; `MainPageViewModel.UpdateSearchSuggestions/SubmitSearch/SelectSuggestion`.
2. Service/model: `SearchService.cs` all (SearchLocalLibrary/GetSuggestions/ranking/caps/None), `SearchResult.cs`,
   `SearchSuggestion.cs`, `SearchSuggestionType.cs`; `ItemLabelHelper.FormatAccessibleSearchSuggestionName`;
   `GlyphConverter.ToSearchSuggestionGlyph`.
3. Pages/VM: `SearchResultPage.xaml(.cs)` (sections/caps/width update/SeeAll), `SearchResultPageViewModel.cs` all;
   each category page `.xaml(.cs)` and marker VMs; `CommonViewModel.OpenAlbum/Artist/Playlist`; MediaMenuFlyout.
4. Templates/design: GridViewItemTemplates, MediaListViewItem, SearchSuggestionTemplateSelector, Icon.xaml,
   App.xaml paddings/tokens; minimal visual states.
5. Strings: XML-query `SearchResultHeader`, `SearchResult{Artist,Album,Song,Video,Playlist}Header`,
   `SearchNoResults`, `SeeAll`, `SearchBoxPlaceholderText`, `SearchBoxToolTip`, category names.
6. No upstream search tests: source-derived tests; use `graphify explain "SearchService"`, `graphify explain
   "SearchResultPageViewModel"`, `graphify query "search suggestions results categories see all" --budget 200`;
   verify refs with `rg -n`.

### Rust deliverables
- `crates/screenbox-app/src/pages/search/{results,songs,albums,artists,videos,playlists}.rs`, shared result section/
  card widgets, suggestion row binding, tests, E2E scenario `tests/e2e/scenarios/p7_b6_search.*`, goldens
  `tests/golden/p7/search-*`.

### Verification gate
- SearchService results/order/caps/ranking/None/culture semantics match source (unit + 50k fixture perf ≤ budget);
  Ctrl+F/focus/typing suggestions latest-query/icons/accessible names/keyboard preview/choose/submit/clear/Escape/
  outside/overlay-close verified; landing sections order/caps/HasMore/width-based artist-album counts/SeeAll/pass VM;
  all five category pages header/full lists/empty parameter; result play/queue/navigation/context matrix; no history
  or filters; empty/no-result header-only behavior + None row exact; AddToPlaylist works via B5; deferred items
  disabled and enabled by owners; E2E `search_flow` + light/dark/minimal goldens; keyboard-only and AccessKit labels;
  no hardcoded strings; no `Current batch/ui_components.md` edits.

### Handoff & context updates
- `context/ui-design.md`: search layouts/sections/caps/SeeAll/category headers, suggestion row design/icons,
  empty-result parity note, no-history/no-filter facts; `context/testing-and-input.md`: search fixture/perf; 
  `context/batch-log.md`: P7-B6 entry; `handoff/CURRENT.md`: promote P7-B7.

---

## P7-B7 — Network page & streaming

- **Depends on:** P7-B1, P4-B4, P8-B3 (the network-discovery backend may start as a capability-false trait until
  P8-B3 is DONE; final gate requires P8-B3 backend DONE; see BATCH_INDEX)
- **Source map:** `Screenbox/Pages/NetworkPage.xaml` (102) + `.xaml.cs` (95), `Screenbox.Core/ViewModels/NetworkPageViewModel.cs`
  (43), `Screenbox/Pages/FolderListViewPage.xaml(.cs)`/`FolderListViewPageViewModel` (shared network folder list; P7-B3),
  `Screenbox/Dialogs/OpenUrlDialog.xaml(.cs)`, `Screenbox/Commands/OpenUrlCommand.cs`,
  `Screenbox/Controls/{VlcLoginDialog?}` (login dialog source under `Dialogs/VlcLoginDialog.xaml(.cs)`; full UI owner
  P7-B12), `Screenbox.Core/Playback/VlcDialogHandler.cs`, `Screenbox.Core/Services/CastService?`/network discovery
  backend (Linux `NetworkDiscovery`/library folder source from P8-B3), `Screenbox.Core/MediaSources` URI sources,
  libvlc buffering/error messages from P4, `Screenbox/Strings/en-US/Resources.resw` (`Network`, `NoNetworkDrivePanel*`,
  `OpenConnectedDevicesSettingsButtonText`, `OpenUrl`, `OpenUrlPlaceholder`, `Open`, `Close`, network error keys),
  `KeyboardResources.resw` (`CommandBreadcrumbBarKey`, menu URL AccessKeys). Upstream ref `e267e222`.

### Tasks
1. **T7.7.1 Network page layout (audit-corrected)** — port the actual upstream Network page: header `TitleMedium`
   text = `ViewModel.TitleText` fallback `Network`; interactive BreadcrumbBar (AccessKey `CB`, ItemClicked navigates
   inner frame); inner `FolderViewFrame` hosting the shared `FolderListViewPage`/`FolderListViewPageViewModel` pointed
   at the network root (`KnownFolders.MediaServerDevices` upstream; Linux `NetworkDiscovery` root folder list from
   P8-B3); empty-root state `NoNetworkDriveViewer`/`ContentUnavailableView` with icon `E8CD` 128 accent, title
   `NoNetworkDrivePanelHeader`, message `NoNetworkDrivePanelSubtext`, action HyperlinkButton
   `OpenConnectedDevicesSettingsButtonText` (upstream `ms-settings:connecteddevices`; Linux platform substitute opens
   desktop network settings via a documented launcher, or shows a notification/hides with approved deviation if no
   settings handler exists); VisualStates FolderView vs NoNetworkDrive toggled when the root folder's IsEmpty changes
   (only at breadcrumb count 1); minimal state reduces paddings/icon 96/margin 0; no alternative "Open network stream"
   entry or URL input on this page (not upstream — audit resolved). Navigation: OnNavigatedTo always navigates inner
   frame to root list with suppressed transition; breadcrumb click uses crumb locations up to index and navigates
   `FolderListViewPage` with crumbs; OnNavigatedFrom unsubscribes view-model property changes; `GoBack`/`NavigateContent`
   delegate to inner frame with suppressed transitions; root/child title/crumbs update on inner frame navigated; deeper
   empty folder uses shared `EmptyFolder` text, not the root NoNetworkDrive panel. Linux discovery empty/error states
   degrade gracefully (no gvfs/avahi => empty root, log; no crash/blocking); discovery capability/status recorded.
2. **T7.7.2 Open URL flow (owned here)** — implement shared `OpenUrlCommand`/`OpenUrlDialog` exactly: modal
   ContentDialog Title `OpenUrl`, close button `Close`, primary `Open` (default primary), TextBox placeholder
   `OpenUrlPlaceholder`, primary enabled iff `Uri.TryCreate(text, UriKind.Absolute, out _)` succeeds; no trim or
   prefix/normalization; any absolute URI scheme accepted (http/https/rtsp/smb/file/etc.); Enter primary invokes Open,
   Esc/Close returns null; cancel/invalid primary disabled; `GetUrlAsync` returns absolute `Uri` on primary else null;
   command invokes `NextCommand(uri)` even when null (targets treat null as no-op). Wire this dialog from every upstream
   entry that uses it: Home Open menu, Play Queue Add URL menu, player/MediaMenuFlyout Open URL (where present); replace
   the P7-B2 shared-prompt shell with this exact dialog when P7-B7 lands (B2 must not diverge). On success, create URI
   media via existing `MediaViewModelFactory`/`UriMediaSource` and play/enqueue according to entry (Home PlayMedia,
   Queue AddUrl appended, player Open Files semantics); title from stream metadata when available; no saved URL
   history/list (upstream has none). Streaming UX: use real libvlc P4 behavior — opening/buffering state drives
   player loading/ProgressRing/buffering overlay; seek/pause/stop/end update real state; libvlc error/dialog callbacks
   produce Error notifications (`MediaLoadFailed`/message) and player error state; auth-required streams use the
   P4 dialog handler request path; login dialog UI/credentials round-trip is owned by P7-B12, so in P7-B7 test
   authenticated fixtures through the P4 dialog trait/fake responses and record the temporary missing-UI deferral;
   no fake success/notification. Login dialog request/cancel/timeout behavior covered in B12.
3. **T7.7.3 Network browsing/stream integration** — root network locations from `NetworkDiscovery` (P8-B3 backend or
   capability-false trait until then) browse through the shared FolderListViewPage: folder click drills in, file/media
   click plays via URI/media source, breadcrumbs navigate up, loading/empty/error states shared with P7-B3; no shell
   out on UI thread; timeouts/cancel; unsupported locations/paths ignored with log/notification; root discovery
   unavailable shows empty root state (never fake entries). No new Network-page controls beyond upstream; manual saved
   network locations if added by P8-B3 must surface through the same root folder list (not new URL/list UI here).
   Credentials for SMB/FTP/etc. are handled by libvlc options/dialog prompt from P4/P8-B3; no plaintext storage in UI
   layer; security policy from P8-B3.
4. **T7.7.4 Tests & E2E** — unit tests for NetworkPage navigation state/title/breadcrumbs/root-empty visual state,
   FolderListView integration, OpenUrlDialog absolute-URI validation incl. schemes/whitespace/invalid/close/cancel,
   OpenUrlCommand null/uri propagation, URI media creation/queue semantics; integration/E2E `network_stream` with
   `scripts/serve_fixtures.py` local HTTP range server: open URL via Home menu and Play Queue Add URL (injected input)
   -> plays real fixture, buffering indicator resolves, seek/pause/stop/end, metadata/title, bad/unreachable URL shows
   Error notification/player error, range/seek requests deterministic; network page E2E: capability-false/empty
   discovery shows NoNetworkDrive state/action behavior, root folder browsing with fake discovery fixture (P8-B3
   backend) navigates breadcrumbs/back/plays local HTTP media; auth fixture uses P4 dialog fake credentials (real
   login UI deferred B12); SMB/avahi real tests gated P8-B3 with skip notice; goldens network empty/folder/minimal,
   open-url dialog light/dark.

### Behavioral contracts
- **Network page.** Header title = last breadcrumb name else `Network`; BreadcrumbBar hidden/empty if no crumbs; inner
  frame root list; root empty -> NoNetworkDrive content state only when `Breadcrumbs.Count == 1` and folder VM IsEmpty
  true; nonempty -> FolderView state; breadcrumb click truncates path and replaces inner frame content (suppressed
  transition, no duplicate/back stack explosion? Navigate appends; back returns previous folder); inner frame GoBack
  works with shell back precedence; OnNavigatedFrom detaches VM property handler; discovery unavailable/empty root
  shows same empty state with platform action; root error logged, no crash; child folder empty shows shared EmptyFolder
  in list; folder loads batched/cancellable via shared VM; title updates. No URL list/add-share controls on Network
  page; no fake shares; network capability matrix recorded.
- **Open URL dialog/command.** Open modal; TextBox starts empty (no persisted/last URL), placeholder; primary Open
  disabled until absolute URI; allowed schemes include any `Uri` absolute (http/https/rtsp/rtmp/smb/ftp/file etc.),
  no reachability/scheme whitelist; whitespace/relative strings keep primary disabled; cancel/close/Esc -> null/do
  nothing; primary -> Uri; NextCommand called with Uri or null; no history/recent entries; no display-name/auth fields;
  no auto-prefix `http://`; no trim (Uri parser handles/declines); dialog focus/trap/theme per P6-B2; failure later in
  playback surfaces Error notification. Entry behavior: Home Open URL plays immediately (PlayMedia), Play Queue Add URL
  enqueues/appends via queue origin URI, player Open URL opens media as appropriate; after Open, dialog closes and
  focus returns to invoker; invalid/cancel no state change.
- **Streaming state/UX.** Opening/buffering: player loading overlay/ProgressRing while media opening; buffering
  progress/wait events from libvlc drive UI state; slow network shows buffering not frozen; seek while buffering
  allowed when CanSeek; pause/stop/close transitions normal; end-of-stream normal; network errors (DNS/connect/HTTP
  status/auth/decoder) -> Error notification with upstream kind/message, player error state, retry only if upstream
  exposes; auth required -> VLC dialog request -> credentials dialog (P7-B12 UI; P4 handler in unit tests); cancel
  returns to stopped/error without crash; credentials not logged; timeout/cancellation on navigation/closing;
  no blocking UI thread; stream title/metadata from P4; no playlist/history persistence; local HTTP range fixture
  seek verified.
- **Network discovery integration.** Root items are OS/discovery folders only; P8-B3 trait returns discovered/fixture
  list; until backend available returns empty with capability false; root empty state; no synthetic locations;
  child URI/media sources open via P4 queue; unsupported file types ignored; discovery errors logged; GVFS/SMB/avahi
  optional and gated; no shell interpolation; no UI-thread subprocess calls; saved-location data (if P8-B3 chooses)
  is backend-owned, not invented in UI.
- **Edge cases.** Empty/whitespace URL -> disabled primary; valid-looking but unreachable -> accepted dialog then
  playback error; `file://` URI -> plays local file; unusual schemes parser accepts -> P4 attempts and reports;
  malformed URI relative -> disabled; extremely long URL accepted by parser (widget scrolls); concurrent open dialogs
  not allowed (single modal); network page with discovery tools absent => empty state no repeated error spam; root
  folder disappears during browsing -> error/empty not crash; back after root no-op; breadcrumb long paths overflow.

### Design & icon contract
- **Network page**: header TitleMedium 32, padding 56/minimal 16; BreadcrumbBar interactive row with chevrons
  E76C/AccessKey CB; inner folder list shares FolderListView design (32/1*/Auto columns, alternating card rows/border,
  1 px, Caption text, footer reserve); empty root: ContentUnavailableView max 680, icon `E8CD` (network/map-drive
  glyph) 128 accent margin 0,0,16,0 (96 minimal/margin 0), title 28/36, message Body secondary, HyperlinkButton
  action text `OpenConnectedDevicesSettingsButtonText` accent; state transitions reduced-motion safe; no other icons.
- **Open URL dialog**: ContentDialog standard modal/radius/elevation/focus trap; title `OpenUrl`, single TextBox
  placeholder `OpenUrlPlaceholder`, no header; close `Close`, primary `Open` accent default; button right-aligned;
  validation no inline error (primary disabled only); light/dark goldens.
- **Streaming UI**: reuse PlayerPage loading ProgressRing/buffering overlay/OSD from P7-B10/B11 (not new custom
  controls here); Error notifications use InfoBar severity/icon from P6-B2; login dialog (when B12 lands) uses
  VlcLoginDialog design (username TextBox/PasswordBox/Store credential CheckBox/Login-Cancel) exactly; no extra
  network icons beyond E8CD/E721 and player icons.
- **Strings**: Network, NoNetworkDrivePanelHeader/Subtext, OpenConnectedDevicesSettingsButtonText, OpenUrl,
  OpenUrlPlaceholder, Open, Close, network/media error strings; no hardcoded copy; platform settings launcher text
  keeps upstream string with documented Linux behavior.

### Placeholder & deferral rules
- **Real in P7-B7:** NetworkPage replaces P6-B4 placeholder with real browsing frame/header/breadcrumb/empty state;
  OpenUrlDialog/Command fully implemented and wired from Home/Queue/player entries (B2's prompt shell replaced by
  this exact dialog); URI streaming through real P4/libvlc with buffering/seek/errors/metadata; network root discovery
  trait + shared folder list; E2E local HTTP streaming; goldens.
- **Explicit deferrals:** network discovery backend/real SMB/avahi/GVFS capabilities = **P8-B3** (P7-B7 starts with
  capability-false trait; final P7-B7 gate requires P8-B3 DONE; no fake locations before); VlcLoginDialog UI and
  credential round-trip = **P7-B12** (P7-B7 integrates via P4 dialog request/fake responses, records temporary UI
  deferral; B12 must verify real dialog); player surface/loading/OSD = **P7-B10/B11** (B7 reuses placeholder/real as
  available; stream state contract tested when player lands); cast = **P8-B4**; desktop settings launch for empty
  state uses documented platform substitute (desktop network settings command or notification/hidden action with
  approved deviation) because `ms-settings:connecteddevices` has no direct Linux equivalent. **No URL history/manual
  URL list/Network-page URL entry/saved streams** (upstream none); no scheme allowlist; no authentication fields in
  OpenUrlDialog; no fake successful stream.
- **Out of scope:** UPnP/DLNA browser beyond P8-B3 backend, Chromecast/cast UI (P8-B4), custom network credentials UI
  beyond VlcLoginDialog, network page "add share" controls not in upstream.

### Upstream reference method
From `/home/zain/Projects/screenbox`:
1. Network page: `NetworkPage.xaml` all (header/breadcrumb/frame/empty/visual states); `.xaml.cs` all
   (root MediaServerDevices navigation, breadcrumbs, frame events, empty-state toggle, back/delegate);
   `NetworkPageViewModel.cs` all; shared FolderListView/VM (P7-B3 upstream refs).
2. Open URL: `Dialogs/OpenUrlDialog.xaml(.cs)` (validation/primary/close), `Commands/OpenUrlCommand.cs`,
   callers (`HomePage.xaml` OpenFlyout, `PlayQueuePage.xaml` AddToPlaylist? URL item, `PlayerControls`/MediaMenuFlyout
   where Open URL appears); `MainPage.xaml.cs`/Home VM `OpenUrl` action semantics.
3. Streaming/login: P4 `VlcDialogHandler.cs` login/error/question/progress callbacks, messages; `VlcLoginDialog.xaml(.cs)`
   (`GetCredentialsAsync`, fields/StoreCredential, defaults); P4 buffering/error state messages; P4 media URI source.
4. Strings: XML-query `Network`, `NoNetworkDrivePanelHeader/Subtext`, `OpenConnectedDevicesSettingsButtonText`,
   `OpenUrl`, `OpenUrlPlaceholder`, `Open`, `Close`, media error strings.
5. P8-B3 contract for Linux discovery (root locations, GVFS/avahi/smb, empty/error graceful) and credential policy.
6. Tests/evidence: no upstream network tests; write new unit/integration; use `graphify explain "NetworkPageViewModel"`,
   `graphify explain "OpenUrlDialog"`, `graphify explain "OpenUrlCommand"`, `graphify explain "VlcDialogHandler"`,
   `graphify query "network page URL streaming login dialog" --budget 200`; verify refs with `rg -n`.

### Rust deliverables
- `crates/screenbox-app/src/pages/network.rs`, shared folder-list wiring, Open URL dialog (`open_url`), URI streaming
  integration/tests, E2E scenario `tests/e2e/scenarios/p7_b7_network.*`, goldens `tests/golden/p7/network-*`.

### Verification gate
- NetworkPage root/title/breadcrumb/folder navigation/back/empty states/minimal layout verified; inner frame
  navigation state and root-empty state toggle only at breadcrumb 1; discovery capability-false/empty/real fixture
  both degrade/behave; no fake shares; platform settings action documented.
- OpenUrl dialog validation matrix (absolute schemes/whitespace/relative/invalid/close/cancel/Enter/focus), command
  null/uri propagation, callers Home/Queue/player all open same dialog and enqueue/play correctly; no history; no
  trims/prefix.
- Local HTTP range fixture: open/play/buffer resolve/seek/pause/stop/end/metadata; bad/unreachable URL Error
  notification/player error; authenticated fixture via P4 dialog fake; no UI blocking/leaks; login UI deferral noted
  and B12 verifies real dialog; P8-B3 discovery DONE before P7-B7 final gate; E2E `network_stream` + network page
  goldens light/dark/minimal; 50k/search unaffected; no hardcoded strings; no `Current batch/ui_components.md` edits.

### Handoff & context updates
- `context/ui-design.md`: NetworkPage layout/empty action/platform substitute, OpenUrl dialog behavior, streaming
  state UX; `context/playback.md`: URI streaming/buffering/error/login handoff; `context/architecture.md`: network
  discovery trait/capability; `context/batch-log.md`: P7-B7 entry; `handoff/CURRENT.md`: promote P7-B8.

---

## P7-B8 — Play queue UI

- **Depends on:** P7-B1, P4-B6
- **Source map:** `Screenbox/Pages/PlayQueuePage.xaml` (151) + `.xaml.cs` (30),
  `Screenbox/Controls/PlayQueueControl.xaml` (328) + `.xaml.cs` (153),
  `Screenbox.Core/ViewModels/{PlayQueuePageViewModel,PlayQueuePanelViewModel,QueueItemViewModel}.cs`,
  `PlayQueueContext`, `IPlayQueueCoordinator`, `QueueOrigin`, `SelectionViewModel`,
  `Screenbox/Pages/PlayerPage.xaml:560-586` (queue flyout host) + PlayerPage.xaml.cs `PlayQueueFlyout_OnOpening/OnOpened`,
  `Screenbox/Controls/{SelectionBarControl,MediaListViewItem}.xaml`, `Behaviors/{ListViewContextBehavior,
  ListViewSelectionBehavior,FocusOnItemClickBehavior,AlternatingListViewBehavior,BringIntoViewWithOffsetBehavior,
  GamepadXYNavigationBehavior}.cs`, `Flyouts/MediaMenuFlyout.xaml(.cs)`, `Styles/{ItemContainer,CommandBar}.xaml`,
  `Strings/en-US/Resources.resw` (PlayQueue, AddFiles, AddFolder, AddUrl, Clear, AddToPlaylist, Multiselect, MoveUp,
  MoveDown, ItemsCount, RunTime, ItemsSelected, PlayNext, Remove, ShowAlbum/Artist), `KeyboardResources.resw`
  (`CommandAddOpenFilesKey`, `CommandMoreOptionsKey`, `CommandClearKey`, `CommandMultiSelectKey`), P4-B6 queue tests.
  Upstream ref `e267e222`.

### Tasks
1. **T7.8.1 Play queue page** — port `PlayQueuePage`: header row min-height 48, padding 56 with PlayQueue title 32
   `TitleMedium` (no wrap + overflow tooltip) and right `SplitButtonEx` Add (main Add files; chevron
   `AddToPlayQueueFlyout` BottomEdgeAlignedRight mirrored with Add files FolderOpenGlyph E838, Add folder
   FolderListGlyph F2CE, Add URL Symbol Globe E774 via OpenUrlCommand -> ViewModel.AddUrlCommand; secondary
   AccessKey CM; main AccessKey CF; tooltips AddFilesToPlayQueueToolTip/AddFilesToPlayQueueSecondaryToolTip;
   AutoFocus); row 1 `PlayQueueControl` padding ContentPagePadding / QueueItemsPadding MediaContentPagePadding;
   page root AllowDrop with control drag/drop handlers; loaded -> smooth scroll active current item into view center;
   minimal state reduces header/control paddings and collapses add label; RTL mirrors folder-list icon; page-level
   gamepad navigation; no clear-all/repeat/shuffle controls in header (audit resolved: Clear is inside control;
   shuffle/repeat live in player controls only). AddUrl behavior exact: null no-op; non-null sends PlayMediaMessage
   (upstream does not call Enqueue; record whether this plays immediately vs queue append, test source behavior);
   AddFolder: pick folder, supported items, TryParseQueueAsync, enqueue playlist items; cancel/empty no-op; error
   Error FileOpenFailed notification. Add files uses PlayQueuePanelViewModel.AddFiles (multi-file picker -> queue
   parse -> coordinator.Enqueue append).
   Control design/behavior:
   - Toolbar row: Add files button (FolderOpenGlyph + AddFiles label, AccessKey CF) visible only in flyout mode;
     Clear button (DeleteGlyph E74D + `Clear`, AccessKey `CommandClearKey`), disabled when queue empty, calls
     coordinator.Clear; AddToPlaylist DropDownButton (PlaylistAddGlyph F00AA mirrored RTL, label AddToPlaylist,
     disabled empty) opens MenuFlyout populated by P7-B5 AddToPlaylistFlyoutBehavior with `ViewModel.Queue.Items`
     targets; MultiSelect ToggleButton (E762/RTL EA98, label Multiselect, bound Selection.IsSelectionModeActive,
     disabled empty); right caption Body tertiary `GetSubtext(queue.Items)` = `ItemsCount(n) • RunTime(total)`
     (durations summed only when collection changes, not live item duration updates — explicit upstream behavior;
     hidden in selection mode); toolbar has keytip placement bottom.
   - Selection mode: toolbar/caption hidden, SelectionBar shown with tri-state select-all `ItemsSelected(n)`, Clear,
     PlayNext, Remove, and AdditionalCommands MoveUp (E74A)/MoveDown (E74B); no Play button, no AddToQueue button
     (IsPlayButtonVisible=false/IsAddToQueueButtonVisible=false); ListView SelectionMode Multiple and alternating
     rows; Ctrl+A when HasItems enters selection mode + toggles all; Escape/Clear exits; selection commands:
     RemoveSelected copies selection, clears selection, removes each slot via coordinator; PlaySelectedNext reverses
     selected slots then inserts each next (restores original order), clears selection; MoveSelectedItemUp/Down only
     enabled for a single one-item selection not at boundary, preserve selection using insert/remove/reselect
     sequence; empty queue disables selection mode.
   - List: virtualized `ListView` of QueueItemViewModel slots, `MediaListViewItem IsIconVisible=True`, play command
     PlaySingle; click/Enter/play overlay toggles pause if same slot currently playing else coordinator.PlayAsync(item)
     (resumes/restarts per coordinator); current slot indicator/highlight per MediaListViewItem active/playing states;
     duplicate media slots independent (identity per slot/origin); origin metadata retained in QueueItemViewModel
     (individual origins cleared when `TrackItemsIndividually=false` by constructor); context menu: Play/PlayNext/
     Remove/Select/AddToPlaylist plus MoveUp E74A, MoveDown E74B, ShowAlbum E93C (if Album), ShowArtist E77B (if
     MainArtist), conditional/deferred entries per B12; no per-item shuffle/repeat; no selection when not in mode.
   - Queue mutations: Clear empties; Remove single removes slot; RemoveSelected batch; PlayNext inserts next slot
     (duplicate media allowed) via coordinator.InsertNext; MoveItemUp/Down via direct Items reorder (single item
     commands), MoveSelected up/down with selection preservation; drag reorder built-in `CanReorderItems=True/
     CanDragItems=True` updates Queue.Items directly (current playback/media continues; current item identity follows
     slot); external storage-item drop accepted Copy caption AddToQueue, inserted at drop index via
     queue parser+coordinator.Enqueue(items,index); unsupported/non-storage drop None/no-op; drag-over handled.
   - Scroll: page loaded/queue flyout opened smooth-scroll current into center; BringIntoViewWithOffset reserves
     footer; current item focus on control loaded; scroll preserved during reorders; queue empty -> no empty panel
     (blank list/toolbar disabled — audit exact), caption 0 items.
   - Panel/flyout: build same control with IsFlyout=true in a flyout host with exact PlayerPage properties to be
     embedded by P7-B10: width 432, min-height 200, max-height 500, padding 12,0, QueueItemsPadding 8,0, flyout
     placement BottomEdgeAlignedLeft, presenter padding 0,12,0,0, vertical scrollbar disabled, `IsAccessKeyScope=True`;
     lazy creation on flyout Opening (`x:Load=False` + FindName equivalent), on opened smooth scroll active item;
     no separate queue panel state/duplicate VM (same PlayQueuePanelViewModel/context); closing flyout does not alter
     queue/selection? selection likely persists; verify.
2. **T7.8.2 Queue panel/flyout (component + host test)** — implement the flyout/panel component and a test host that
   exercises the exact width/height/padding/placement/lazy-load/smooth-scroll behavior; wire the final player host in
   P7-B10 (queue button/GamepadY/player titlebar) using the component with the same properties. Opening refreshes
   nothing (bindings live), closing retains queue; flyout keyboard/focus per P6-B2; selection mode/toolbar/flyout
   visual states (`MinimalFlyout` shows Add files, collapses labels/footer/scrollbar margin; `Minimal` non-flyout
   collapses AddToPlaylist/MultiSelect labels and selection bar labels); flyout mode `AddFiles` visible; page mode
   hidden.
3. **T7.8.3 Playback state reflection** — bind QueueContext/QueueItemViewModel state: current item changes ->
   `IsMediaActive`/`IsPlaying` per slot only (never all duplicates), accent row/playing indicator; queue add/remove/
   move/clear reflected live; `PlaybackSession` repeat/shuffle state not duplicated here (player controls); duration/
   caption recompute on collection change only; selection clears/deactivates when queue empties; has-items disables
   toolbar; smooth scroll new current only on page load/flyout open and explicit GoToCurrent; no auto-scroll on every
   track change during page open (upstream only loaded/opened) — record; playback does not stop on navigation away;
   closing player doesn't clear queue; queue page back returns shell.
4. **T7.8.4 Tests & E2E** — tests for PlayQueuePanelVM (clear, remove/current advance per coordinator, remove selected,
   play single toggle/pause/resume, insert next, move item up/down boundaries, move selected preserve selection,
   add files/folder/url parse/append/insert, drop at index, selection commands CanExecute, empty queue state, caption
   math, duplicate slot identity/active states, origin preservation), PlayQueuePage add URL/folder behaviors, control
   visual/selection/flyout states, scroll/focus; E2E `play_queue`: enqueue album + single media + folder + URL →
   open Play Queue page → current row highlighted/centered → click different slot plays → pause/resume current →
   remove current (next becomes current) → play next inserts duplicate next → reorder via drag and keyboard move
   up/down (boundaries disabled) → Ctrl+A/select subset/PlayNext/Remove selected/Move selected → Add files/folder/
   Add URL (OpenUrl dialog) → clear queue (no confirm) → empty toolbar/blank list → external drop at index →
   close/reopen shell, playback continues, queue retained → player queue flyout (host test then P7-B10) width/scroll/
   lazy load → goldens page/flyout/minimal/light/dark.

### Behavioral contracts
- **Queue data/identity.** Queue is an ordered list of slots; each slot wraps canonical MediaViewModel plus optional
  QueueOrigin (origin dropped to null when TrackItemsIndividually false) and per-slot IsMediaActive/IsPlaying; duplicate
  media slots remain distinct rows with independent active/playing state/origin; removal/insertion/reorder operate on
  slot objects, not media identity; current item changes highlight only matching slot; queue mutations delegate to
  coordinator for semantic operations (remove/insert next/enqueue/clear/play) or directly reorder Items for move
  commands/drag reorder, matching headless coordinator behavior. No queue persistence beyond P4-B6 contract; no
  serialization of UI selection/scroll across restart.
- **Toolbar/selection.** HasItems drives clear/add-to-playlist/multiselect enabled and caption; empty queue ListView
  blank, no empty-state panel (exact upstream); toolbar labels collapse in minimal/flyout; tooltips provide names.
  Selection entering via multiselect/context Select/Ctrl+A; selection bar no Play/AddToQueue; RemoveSelected
  clears selection first then coordinator removals; PlaySelectedNext reversal/insert semantics; MoveSelected only
  single-range single-item; selection preserved across move up/down; Escape/Clear closes; queue empty deactivates
  selection. AddToPlaylist flyout targets all queue items via shared behavior; clear has no confirmation/dialog
  (exact upstream; record); clear disabled empty; Add files picker parse errors notify FileOpenFailed; AddUrl null
  no-op; AddFolder empty/cancel no-op.
- **Reorder/keyboard/drag.** List supports up/down/home/end/page navigation and enter/space activation, Ctrl+A; drag
  reorder single/multiple? built-in CanReorderItems semantics; reordering current/playing slot keeps it current and
  playing (slot object identity), order updates immediately; keyboard move item up/down and selected up/down disabled
  at boundaries/single-selection rules; drag external storage items accepted copy only, caption AddToQueue, insert at
  computed index; non-storage/no items no-op; drop does not replace queue; no URL/text drop.
- **Playback synchronization.** Clicking current playing slot pauses (TogglePlayPause false, no OSD badge from queue);
  clicking current paused/other slot calls coordinator.PlayAsync; current/playing visual states update from queue
  context/messages; current removal advances to next per coordinator (or stops if none) and UI follows; adding items
  does not start playback; clear stops/empties per coordinator; shuffle/repeat handled by player controls and reflected
  via queue context only; no local duplicate playback state in queue VM; no auto-scroll on track changes except
  loaded/opened/explicit GoToCurrent (upstream).
- **Caption/flyout.** Caption = `ItemsCount(n) • RunTime(total duration)` recomputed on collection changes only (media
  duration updates do not recalc; documented), right-aligned Body tertiary, hidden in selection; flyout exact host
  dimensions/placement/padding/lazy load/scroll/focus; queue control in flyout same bindings/actions, AddFiles visible,
  footer/scrollbar margin collapsed; opening centers current; closing retains selection/queue; page/flyout minimal
  visual states exact.

### Design & icon contract
- **Page**: header PlayQueue 32 TitleMedium, padding 56/minimal 16; Add split standard style, FolderOpen E838 main,
  add menu icons FolderOpen E838/FolderList F2CE/Globe E774, secondary chevron E96E, tooltips; page root transparent
  drop target; control padding 56/QueueItems 52 (minimal 16/12); no queue-specific empty illustration.
- **Toolbar**: Add files FolderOpen E838; Clear DeleteGlyph E74D + label Clear (not a trash-specific new glyph);
  AddToPlaylist PlaylistAdd F00AA (mirror F00AB) + label; MultiSelect E762 (RTL EA98) + label; caption Body
  tertiary right; buttons subtle/standard 32 height; minimal/flyout labels hidden with tooltips; selection bar
  48 card/radius 8 per P6-B2; MoveUp E74A/MoveDown E74B; PlayNext PlayAdd F5EB; Remove Clear E894.
- **List rows**: MediaListViewItem full row with media-type icon visible, title/artist/album/duration columns per
  template, alternating card row background/border 1 px, active row accent foreground/playing indicator, playing
  row state, unavailable media disabled foreground (shared), footer bottom reserve; slot duplicates render
  independently; context menu icons MoveUp/Down E74A/E74B, ShowAlbum E93C, ShowArtist E77B, Play/Next/Remove/Select/
  AddToPlaylist from shared register.
- **Flyout**: width 432, min 200/max 500, flyout placement BottomEdgeAlignedLeft, presenter padding 0,12,0,0,
  vertical scrollbar disabled, content padding 12,0/8,0; lazy created; scrollbar margin 0; footer collapsed;
  AccessKit scope; no separate chrome/icons.
- **Strings**: PlayQueue, AddFiles, AddFolder, AddUrl, Clear, AddToPlaylist, Multiselect, MoveUp/Down, PlayNext,
  Remove, ShowAlbum/Artist, ItemsCount/RunTime/ItemsSelected, tooltips; no hardcoded copy.

### Placeholder & deferral rules
- **Real in P7-B8:** PlayQueuePage, PlayQueueControl, toolbar/selection/list/reorder/drag/drop/clear/add files/
  folder/url/context/panel component all implemented against real P4-B6 queue/coordinator and P7-B5 add-to-playlist;
  replaces P6-B4 PlayQueue placeholder; no fake queue data in app path; flyout component + test host complete.
- **Explicit deferrals:** player queue flyout final host/button/GamepadY wiring = **P7-B10** (B8 builds the exact
  component/host properties and tests it in isolation; B10 embeds at PlayerPage lines 560-586 and verifies
  integration); properties/OpenWith/FileExplorer/PlaybackOptions context entries = **P7-B12/P8-B2** (disabled marker
  policy until then); AddToPlaylist uses P7-B5 real behavior; Open URL dialog P7-B7 real. **No** clear confirmation,
  repeat/shuffle controls on queue page, play/add-to-queue selection actions, empty-state illustration, saved queue
  UI, drag handles/new icons outside register — all match upstream omissions. No URL drops (only storage items).
- **Out of scope:** queue search/filter/sort, multi-queue tabs, persistence UI, cross-window queue, per-slot editing/
  properties beyond shared matrix.

### Upstream reference method
From `/home/zain/Projects/screenbox`:
1. Page: `PlayQueuePage.xaml` all + `.xaml.cs` (loaded smooth scroll); `PlayQueuePageViewModel.cs` (AddUrl/AddFolder/
  error); `PlayQueuePage.xaml` AddToPlayQueueFlyout/OpenUrlCommand.
2. Control: `PlayQueueControl.xaml` all (toolbar/selection/ListView/visual states/RTL); `.xaml.cs` all (drop/drag/
  scroll/focus/Ctrl+A/minimal); `PlayQueuePanelViewModel.cs` all (clear/remove/remove selected/play single/play next/
  move up/down/move selected/add files/enqueue drop/CanExecute); `QueueItemViewModel.cs`; PlayQueueContext/Coordinator.
3. Flyout host: `PlayerPage.xaml:560-586` and `.xaml.cs:391-401`; verify B10 integration.
4. Widgets: MediaListViewItem, SelectionBarControl, MediaMenuFlyout, ItemContainer/CommandBar styles, behaviors.
5. Strings: XML-query keys listed; plural ItemsCount/ItemsSelected/RunTime.
6. Tests: P4-B6 queue/coordinator tests; add B8 VM/control tests; use `graphify explain "PlayQueuePanelViewModel"`,
   `graphify explain "PlayQueueControl"`, `graphify explain "QueueItemViewModel"`, `graphify query "play queue
   selection reorder remove play next" --budget 200`; verify refs with `rg -n`.

### Rust deliverables
- `crates/screenbox-app/src/pages/queue.rs`, shared queue control/panel/flyout component, reorder/drop/selection
  tests, E2E scenario `tests/e2e/scenarios/p7_b8_queue.*`, goldens `tests/golden/p7/queue-*`.

### Verification gate
- Queue page/toolbar/selection/list/caption/empty state render exact; all VM commands and boundaries tested
  (clear/remove/remove selected/play single toggle+coordinator/insert next/move up/down/move selected preserve/add
  files/folder/url/enqueue drop at index/selection CanExecute/empty); duplicate slots/origin/active states; drag
  reorder updates order without interrupting current; external drop copy/insert/unsupported; add URL dialog behavior;
  add folder parse errors; no selection play/addqueue actions; no clear confirm; no empty panel; flyout exact size/
  lazy load/scroll/visual states and B10 integration tracked; E2E `play_queue` + page/flyout/minimal/light-dark
  goldens; keyboard/AccessKit/focus; queue mutations match headless coordinator; large queue 1k ≥58 fps; no hardcoded
  strings; no `Current batch/ui_components.md` edits.

### Handoff & context updates
- `context/ui-design.md`: queue page/toolbar/selection/context/flyout layout + icons/states, exact omissions
  (no clear confirm/empty panel/repeat-shuffle); `context/architecture.md`: queue UI ↔ coordinator command map and
  reorder/identity rules; `context/batch-log.md`: P7-B8 entry; `handoff/CURRENT.md`: promote P7-B9.

---

## P7-B9 — Settings page

- **Depends on:** P7-B1, P3-B3
- **Source map:** `Screenbox/Pages/SettingsPage.xaml` (814) + `.xaml.cs` (120), `Screenbox.Core/ViewModels/SettingsPageViewModel.cs`
  (416), all 4 settings contexts (`General/Library/Playback/Player`; `context/persistence.md` key table),
  `Screenbox/Dialogs/SetOptionsDialog`/`VlcArgumentHelper` (global arguments, P7-B12 UI), `Screenbox/Commands/SetPlaybackOptionsCommand`,
  `Screenbox/Controls/LivelyWallpaperSelector` (P7-B13), `Screenbox/Helpers/FilesHelpers`/`IFilesService` folder picker,
  `Screenbox/Helpers/ItemLabelHelper`/`ResourceNameToResourceStringConverter`, `Screenbox/App.xaml` settings styles,
  CommunityToolkit `SettingsCard`/`SettingsExpander` templates, `Strings/en-US/Resources.resw` all Settings* keys,
  `ManifestResources.resw` app name, `KeyboardResources.resw` access keys. Tests: no dedicated SettingsPageVM tests
  upstream; add exhaustive binding/behavior tests and E2E. Upstream ref `e267e222`.

### Tasks
1. **T7.9.1 Settings layout** — port exact section/order and items (table below): page title Settings 32px; ScrollViewer
   content with entrance 50px stagger/reposition transitions; sections **Libraries, Personalization, General, Player,
   Advanced, Privacy, About** using `SettingsSectionHeaderTextBlockStyle` (margin 1,28,0,8, heading level 2);
   CommunityToolkit SettingsCard/Expander composition with `SettingsCardMargin=0,0,0,4`, button min width 120,
   header/description/icon/trailing-control layout, expander item spacing, XY navigation behavior; footer bottom reserve;
   minimal paddings. Render every item in the table with exact control type/options/visibility; do not omit hidden
   platform-specific items (render per platform rule). Non-closable Warning InfoBar top-right (`PendingChanges`,
   `RelaunchForChangesMessage`, IsOpen=IsRelaunchRequired, Reposition transition).
2. **T7.9.2 Bind to settings contexts** — two-way bind each control to its exact context/property with conversions/clamps:
   theme order Light/Dark/System applied immediately by setting root theme; language hidden while one locale ships,
   otherwise system-default + manifest locales, sets PrimaryLanguageOverride and relaunch warning; enqueue setting;
   frame-capture path + Change picker + Open folder; auto-resize enum; volume boost 100/125/150/200; rewind/forward
   steps 5/10/15/20/30 seconds; show-controls/show-chapters; hide delay 1–5s; gesture action enum options (swipe fields
   disabled by slide toggles) + slide vertical/horizontal/hold; audio visual selector/import (B13-owned selector,
   B9 shell binding); upscaling Linear/Point/Super; multiple instances; advanced mode and global arguments dialog/active
   args; show recent + clear; persist/restore playback position + clear; About/version/links. Changes persist live via
   contexts and reload correctly after restart; relaunch-required InfoBar exactly for language/upscaling/advanced mode/
   global args per VM rules; no Save/Reset-all button; theme applies immediately; multiple-instance effective next launch
   without upstream relaunch prompt; library actions update folder lists/live refresh; visualizer selector/import
   behavior defers to B13; global arguments dialog defers to B12 but binding/command must be present now.
3. **T7.9.3 Language & theme controls** — theme combo exact order and localized labels, immediate apply (light/dark/system
   follows portal); language control **hidden while only `en-US` ships** (one-entry picker is noise; `SUPPORTED_LOCALES`
   drives visibility), automatically appears when second `resources/<locale>/` dir lands; when shown, options system
   default + supported locales, sets `GeneralSettings.Language`/PrimaryLanguageOverride, shows relaunch warning; no
   language-switch E2E now. Do not add RTL or other-locale loading in B9 (P9 scope).
4. **T7.9.4 Tests & E2E** — exhaustive descriptor/binding tests: every settings key in `context/persistence.md` reachable,
   correct control/default/options/help/heading/icon, exact two-way persistence per change (restart verification), clamps,
   disabled dependencies (restore only when persist on; swipe combos disabled when slide on; advanced items/global args
   enabled only when advanced on; clear buttons availability), relaunch warning matrix incl. revert behavior, theme
   immediate application, language hidden/shown logic, library add/remove/refresh states, frame folder change/open,
   visualizer/global-args command hooks/deferrals, about links/version. E2E `settings_page`: open via sidebar/Ctrl+G,
   scroll all sections, toggle ShowRecent, theme switch, volume/seek/hide-delay/gesture options, add/remove library folder
   (fixture), frame capture folder picker, refresh libraries, clear recent/history, advanced mode + args dialog hook,
   restart and verify all persistence/relaunch InfoBar absent after relaunch, screenshots every section light/dark + minimal.

### Exact settings inventory (section → item; control/options; icon)
**Libraries** (`SettingsCategoryLibraries`)
- Search removable storage — Xbox-only expander (`Visibility=IsXbox`; hidden on Linux desktop), toggle
  `SettingsSearchRemovableStorage`/`LibrarySettings.SearchRemovableStorage`, header/desc keys, icon E88E; item list
  removable folders. Not rendered on Linux; retain setting data/no UI.
- Music library locations — desktop expander, header `SettingsMusicLibraryLocationsHeader`, description
  `LocationSpecified(MusicLocations.Count)`, icon MusicLibraryGlyph F00B9, items = each `StorageFolder` card
  (DisplayName/Path + 32×32 subtle E894 Remove button -> `RemoveMusicFolderCommand`); Add folder button NewFolderGlyph
  E8F4 + label/tooltips -> `AddMusicFolderCommand`; picker cancel no-op; remove no confirmation; list updates on
  StorageLibrary DefinitionChanged; errors -> Error notification (FolderAddFailed/message) and preserved state.
- Video library locations — same with `SettingsVideoLibraryLocationsHeader`, icon MoviesLibraryGlyph F00B7,
  `VideoLocations`, Add/Remove video folder commands/tooltips.
- Refresh libraries — desktop expander, Header `RefreshLibraries`, icon Symbol Repair; action Button
  `RefreshLibrariesCommand` label Refresh; items: UseIndexer CheckBox (header `SettingsUseIndexerHeader`,
  description `SettingsUseIndexerDescription`, binds `LibrarySettings.UseIndexer`, default true; Linux semantics =
  cache-trust vs deep rescan per `context/architecture.md:947-951`) + "Manage system indexing settings" clickable card
  (header `ManageSystemIndexingLink`, action icon E8A7, opens `ms-settings:search` upstream; **Linux hides this card**
  with approved deviation since no system indexing settings) ; Refresh triggers music/video refetch deep=false and error
  notifications (Unauthorized -> AccessDenied kinds, other Error/message), no success notification.
**Personalization** (`SettingsCategoryPersonalization`)
- App theme — card icon FiltersGlyph E795; ComboBox MinWidth 150, items Light, Dark, Default(System) in that order,
  localized via resource-name converter; SelectedItem `GeneralSettings.Theme`; SelectionChanged applies root theme
  immediately; no relaunch; persists.
- App language — card icon F2B7; ComboBox MinWidth 150 items system default + manifest languages, labels localized;
  SelectedItem page `SelectedLanguage` maps empty→system sentinel; sets `GeneralSettings.Language` +
  `ApplicationLanguages.PrimaryLanguageOverride`; relaunch warning. **Hidden while only en-US ships** (port decision;
  `SUPPORTED_LOCALES` count >1 shows it); no E2E locale switch now.
**General** (`SettingsCategoryGeneral`)
- Enqueue all files in folder — card icon FolderListGlyph F2CE; ToggleSwitch binds
  `GeneralSettings.EnqueueAllFilesInFolder`, desc/help exact, default false.
- Frame capture location — card icon ImageExportGlyph EE71, header `SettingsFrameCaptureLocationHeader`; description
  shows `FrameCaptureFolder.Path` + inline `Change` HyperlinkButton (opens folder picker via
  `ChangeFrameCaptureLocationCommand`; updates token/path); trailing Button `OpenFolder` min width 120 ->
  `OpenFrameCaptureFolderCommand` (loads folder then opens via file manager; errors logged; no dialog); no default
  reset action beyond setting another folder; path selectable? upstream TextBlock not selectable in description.
**Player** (`SettingsCategoryPlayer`)
- Auto resize — desktop card icon E799; ComboBox items enum Always, OnLaunch, Never (`ResourceNameToResourceString`
  labels), SelectedItem `PlayerSettings.AutoResize`; default Never; applies per P4/P7-B10 auto-resize behavior.
- Volume boost — card icon E767 mirrored; ComboBox int options 100,125,150,200 with `GetVolumeBoostLabel`; SelectedItem
  `PlaybackSettings.MaxVolume`; default 100; affects volume max/boost UI (P7-B11).
- Rewind — card icon ED3C; ComboBox int 5,10,15,20,30, template `SecondsCount(n)`, binds `PlayerSettings.RewindStep`;
  default 5.
- Fast forward — card icon ED3D; same options, binds `FastForwardStep`; default 5.
- On-screen controls — expander icon E75A; items: ShowControls ToggleSwitch (default true), ShowChapters ToggleSwitch
  (default true), Controls hide delay ComboBox 1–5 seconds (`SecondsCount`) binds `ControlsHideDelay` default 3.
- Gestures — desktop expander icon EDA4; items: Tap ComboBox GestureOptions; Swipe up/down ComboBoxes disabled when
  GestureSlideVertical=true; Swipe left/right disabled when GestureSlideHorizontal=true; labels; Slide vertically to
  adjust volume ToggleSwitch GestureSlideVertical; Slide horizontally to seek ToggleSwitch GestureSlideHorizontal;
  press-and-hold ToggleSwitch GesturePressAndHold; options all PlaybackActionKind enum values with localized resource
  names; defaults per PlayerSettingsContext desktop (tap PlayPause, swipe up IncreaseVolume, down DecreaseVolume, left
  Rewind, right FastForward; slides/hold true); changes apply live to P6-B3 gesture machine.
- Audio & visual — expander icon MusicVisualizerGlyph F010D (mirror state), header/description; content shows current
  selected visualizer title; item SettingsCard hosts `LivelyWallpaperSelector` (P7-B13) and Import visuals card with
  BrowseFiles button -> BrowseVisualizerCommand; footer related links style; B9 builds/holds shell and binds current
  selection; selector implementation/visualizer data deferred B13 (explicit placeholder disabled “available in P7-B13”
  marker until B13 replaces; no fake visualizer actions). Minimal/advanced layout per cards.
**Advanced** (`SettingsCategoryAdvanced`)
- Video upscaling — desktop card icon ImagePixelGlyph F30C; ComboBox items in order `VideoUpscalingLinear` (Bilinear),
  `VideoUpscalingPoint` (Point), `VideoUpscalingSuper` (Super resolution), SelectedIndex two-way `VideoUpscaling`
  (`PlayerSettings.VideoUpscale` enum); requires relaunch; description warns compatible hardware/driver; default Linear.
- Use multiple instances — desktop card icon F5ED mirrored; ToggleSwitch `GeneralSettings.UseMultipleInstances`
  default false; effective next launch (P8-B2), no relaunch InfoBar upstream.
- Advanced mode — expander icon E756, header/desc, ToggleSwitch `AdvancedMode` (default false), IsExpanded bound to
  toggle IsOn; items: Global arguments card (header/description, enabled only advanced on, Button SetArguments opens
  `SetPlaybackOptionsCommand` dialog P7-B12 with ViewModel; current args sanitized), Active arguments card (header
  ActiveArguments, enabled only advanced on, visible only if GlobalArguments nonempty via StringVisibility, description
  selectable text, no edit); relaunch warning rules include advanced toggle with args and args changes while on.
**Privacy** (`SettingsCategoryPrivacy`)
- Show recent — expander dynamic icon RecentGlyph F00F0 / RecentEmptyGlyph F00F1 mirrored; ToggleSwitch ShowRecent (default
  true); item Clear recent history card + Button Clear (min width 120) -> `ClearRecentHistoryCommand`; no confirmation,
  no success notification; hidden recent immediately reflected after Home reload (P7-B2).
- Save playback position — expander icon EF3B; ToggleSwitch `PlaybackSettings.PersistPlaybackPosition`; items:
  Restore playback position ToggleSwitch, **IsEnabled bound PersistPlaybackPosition**, Save key
  `General/RestorePlaybackPosition`; Clear playback position history Button Clear min width 120 ->
  `ClearPlaybackPositionHistoryCommand` (clears tracker + saves; errors swallowed); no confirmation.
**About** (`SettingsCategoryAbout`)
- App expander header ManifestResources.FriendlyAppDisplayName, description literal "Made with ❤️ by Tung Huynh",
  icon `Assets/StoreLogo.png` BitmapIcon; content VersionText selectable secondary text; items SettingsCard with
  HyperlinkButtons PrivacyPolicy, License, ThirdPartyNotices, HyperlinkSourceCode pointing at upstream GitHub URLs;
  footer linked Style card (secondary background, top border 1, minheight 56, padding 18,10,44,12, radius 0) then
  external HyperlinkButtons HyperlinkDiscord, HyperlinkSponsor, HyperlinkTranslate in a vertical StackPanel margin
  0,8,0,28 with inline hyperlink margin and keyboard XY navigation. External link failures logged/no crash; on Linux
  open via xdg-open/portal, no shell injection.

### Behavioral contracts
- **Persistence/application.** All controls are two-way/live; no Save/Apply/Reset-all button. Each setting writes its
  exact key from `context/persistence.md`; values clamp/validate (volume 100–200, seek steps offered only, hide delay
  1–5, upscaling index 0–2, sanitized global args). Theme applies immediately to root theme (no relaunch); language,
  upscaling, advanced mode/global args may require relaunch and show non-closable Warning InfoBar at top-right; the VM
  compares to the first-loaded `InitialValues` and recomputes on every relevant change (reverting to initial may clear
  based on exact upstream conditions); multiple-instance persists but takes effect next launch with no InfoBar
  (upstream). InfoBar message `RelaunchForChangesMessage`, title `PendingChanges`, Warning severity, Reposition
  transition, no close button. Tooltips/help text exact from en-US keys; every control has AccessKit name/help.
- **Library/folder actions.** Music/video location expanders populate from real StorageLibrary folders (desktop only);
  changes via DefinitionChanged update lists live; Add uses folder picker, cancel no-op, add errors notify and leave
  list unchanged; Remove is immediate/no confirmation, remove RPC-cancel swallowed, other errors logged/notified; no
  duplicate manual location state stored in UI beyond library service. Refresh refetches music/videos (deep=false),
  shows Error notifications on Unauthorized/other, no success toast; UseIndexer toggles scanner cache-trust semantics
  live for next scan, description retained; Manage-system-indexing card hidden on Linux (no OS settings); no
  removable-storage expander on desktop.
- **Theme/language.** Theme options exactly Light/Dark/System(Default) in order; localized labels; selecting updates
  context and root theme immediately; system follows freedesktop appearance (P6-B1), no restart. Language hidden while
  one locale; when available, system-default option maps empty string, changing sets GeneralSettings.Language and
  PrimaryLanguageOverride, triggers relaunch warning (no immediate full relocalization guarantee); no RTL testing.
- **Player/gesture options.** Option lists/defaults exact above; ComboBoxes commit on selection and keyboard per
  P6-B2; swipe combos disable when slide toggles enable (and re-enable when off) with disabled AccessKit state, no
  value change; gesture changes apply to P6-B3 live; hide delay/show controls/chapters affect P7-B10/B11 immediately;
  auto resize/upscaling/volume boost/seek steps consumed by player/volume; no validation dialogs needed (bounded
  options).
- **Advanced/global args.** Advanced mode expander auto-expands while on; its items disabled when off; Global arguments
  button opens the shared SetOptions dialog (P7-B12) with current ViewModel; returned args sanitized by
  `VlcArgumentHelper.SanitizeArguments` and persisted; Active arguments shows exact current string, selectable; no
  history; relaunch warning per rules; advanced mode affects context menus/player more-options visibility
  (`Common.IsAdvancedModeEnabled`/PlayerSettings.AdvancedMode).
- **Frame capture.** Change opens folder picker, cancel no-op, updates path/token and persists; Open folder resolves
  token/path and opens via platform file manager, errors logged (no dialog); no reset-to-default button upstream
  (setting another folder only); default path from P2/P3 (Pictures). Help/automation name exact.
- **Privacy actions.** ShowRecent persists immediately; Clear recent history clears coordinator/recent context and
  persists (no confirmation/success notification); Save playback position toggle controls persist, Restore disabled
  when persist off; clear playback history clears tracker + disk (no confirmation/success), errors swallowed; neither
  action clears settings/playlists; after restart values reflect setting and cleared data.
- **About/external links.** Version text selectable; links open exact upstream URLs; Linux uses safe URI opener
  (portal/xdg-open) with no shell interpolation; failures logged/ignored; no network access unless user clicks; footer
  social links same. About app icon from upstream StoreLogo asset; description literal matches upstream.
- **Navigation/UX.** Settings page opens via nav/ctrl+G placeholder replaced; scroll position preserved? upstream
  page transient and no explicit page state for settings (audit: no SavePageState); returning to Settings restarts at
  top (record), sections expandable state resets except Advanced auto-expanded from setting; focus AutoFocus page,
  tab order top→bottom, expanders keyboard-operable; minimal padding; relaunch InfoBar overlays top-right without
  shifting content; no settings search/reset-all.

### Design & icon contract
- **Page frame**: Settings title 32 TitleMedium; ScrollViewer vertical; ContentRoot margin footer, padding 56/minimal
  16; EntranceThemeTransition from 50 staggering + Reposition; section header style BaseTextBlock margin 1,28,0,8,
  HeadingLevel 2; cards margin 0,0,0,4, min width button 120; CommunityToolkit SettingsCard/Expander default card
  surface/radius/border/minheight/icon slot (capture exact template values from CommunityToolkit 8.x in P6-B1 table),
  header BodyStrong 14/20, description Caption 12/16 secondary, trailing control right-aligned; expander items indented,
  header icon 20pt; links footer style exact above.
- **Icons inventory**: E88E removable (hidden), MusicLibraryGlyph F00B9, MoviesLibraryGlyph F00B7, Refresh Symbol
  Repair, NewFolderGlyph E8F4, remove folder E894, ManageSystemIndexing action E8A7, FiltersGlyph E795 (theme),
  language F2B7, FolderListGlyph F2CE (enqueue), ImageExportGlyph EE71 (frame), E799 auto resize, E767 mirrored volume,
  ED3C rewind, ED3D fast forward, E75A on-screen controls, EDA4 gestures, MusicVisualizerGlyph F010D/010E, ImagePixel
  F30C upscaling, F5ED mirrored multiple instances, E756 advanced mode, Recent F00F0/F00F1, EF3B playback position,
  StoreLogo.png about; all from P6-B2 register/upstream assets. No new invented icons.
- **InfoBar**: Warning severity, title/message, top-right margin 56, non-closable, Reposition transition, theme-aware.
- **Accessibility**: every card header is heading level? section headers Level2; controls have AutomationProperties
  HelpText from descriptions; icon-only folder remove button tooltip/name `RemoveFolder`; expanders accessible
  expanded/collapsed state; disabled dependencies AccessKit disabled; light/dark/high-contrast/minimal goldens for every
  section.

### Placeholder & deferral rules
- **Real in P7-B9:** full SettingsPage replacing P6-B4 placeholder; all non-deferred cards/toggles/combos/actions and
  persistence/relaunch/library/frame/privacy behavior; About/links; exhaustive tests/goldens. No fake settings/data.
- **Explicit deferrals:** AudioVisual `LivelyWallpaperSelector` selection/import internals = **P7-B13**; B9 renders the
  expander shell/current title and disabled selector/import with explicit marker (no fake visualizer list), B13
  replaces/enables and verifies. Global arguments SetArguments dialog = **P7-B12** (`SetPlaybackOptionsDialog`); B9
  binds command/enabled state and tests via command hook, B12 implements real dialog. Manage system indexing settings
  = Windows-only; Linux hides card with approved deviation (no system indexer; UseIndexer maps to cache-trust per
  context). Search removable storage = Xbox-only; hidden on Linux. Language card hidden while one locale (port
  decision; shows automatically later). MultipleInstances effective P8-B2 (toggle live now, no UI relaunch prompt).
  Player effects of auto resize/upscaling/hide delay/gestures/volume boost consumed in B10/B11; B9 stores/binds and
  tests context values. No settings search/reset-all/import-export-settings UI (upstream none); no RTL/locale loading.
- **Out of scope:** arbitrary device/audio settings, network settings, theme custom accent editor (accent follows OS),
  advanced Lively path manual editing beyond upstream selector, telemetry privacy toggles not in upstream.

### Upstream reference method
From `/home/zain/Projects/screenbox`:
1. `SettingsPage.xaml` all 814 lines (sections/cards/icons/options/visibility/InfoBar/visual states); `.xaml.cs` all
   (LanguageOptions/SelectedLanguage, ManageSystemIndexing ms-settings, Theme/Language handlers, navigation load).
2. `SettingsPageViewModel.cs` all (properties/options/commands/OnChanged handlers/LoadLibraryLocations/LoadFrameCapture/
   Refresh libraries/CheckForRelaunch); settings contexts for defaults/keys; `context/persistence.md` settings table.
3. Player/enum sources: `SettingsOptions.cs` (auto resize/upscale enums), PlaybackSettings MaxVolume, PlayerSettings
   gesture defaults, LibrarySettings UseIndexer; `ItemLabelHelper.GetVolumeBoostLabel/GetLanguageLabel`;
   `ResourceNameToResourceStringConverter`; `SecondsCount` template.
4. Dialogs/controls: `Dialogs/SetOptionsDialog`/`VlcArgumentHelper` (global args), `Commands/SetPlaybackOptionsCommand`,
   `LivelyWallpaperSelector` (B13); files service folder pick/set frame/open folder.
5. Strings/assets: XML-query all Settings*, PendingChanges/RelaunchForChangesMessage, ManageSystemIndexingLink,
   ActiveArguments, VideoUpscaling*; ManifestResources app name; StoreLogo.
6. Tests: no upstream Settings tests; write exhaustive descriptor test from `context/persistence.md`; use
   `graphify explain "SettingsPageViewModel"`, `graphify explain "SettingsPage"`, `graphify query "settings page
   library folders theme gestures advanced mode relaunch" --budget 200`; verify refs with `rg -n`.

### Rust deliverables
- `crates/screenbox-app/src/pages/settings.rs` (+ section/card widgets), settings bindings/actions tests,
  E2E scenario `tests/e2e/scenarios/p7_b9_settings.*`, goldens `tests/golden/p7/settings-*`.

### Verification gate
- Every settings key/reachable item in the exact inventory renders with correct control/default/options/help/icon and
  two-way persists across restart; exhaustive descriptor test covers all keys and all controls; disabled dependencies
  (restore/swipe/advanced) correct; relaunch InfoBar matrix exact incl. revert; theme immediate/app language hidden;
  library add/remove/refresh/UseIndexer and platform-hidden items; frame capture change/open; clear recent/history
  no-confirm; About links/version/assets; visualizer/global-args placeholder deferrals explicit and enabled by B13/B12;
  no Save/Reset-all/settings search; focus/AccessKit/heading/help; E2E `settings_page` every section light/dark/minimal
  goldens; no hardcoded strings except documented upstream literal About tagline; no `Current batch/ui_components.md` edits.

### Handoff & context updates
- `context/persistence.md`: settings UI mapping finalized (key → control → options/defaults); `context/ui-design.md`:
  settings sections/cards/icons/InfoBar/relaunch/platform substitutions; `context/batch-log.md`: P7-B9 entry;
  `handoff/CURRENT.md`: promote P7-B10.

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
