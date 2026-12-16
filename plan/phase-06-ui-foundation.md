# Phase 6 — Fluent UI Foundation, Input System & App Shell

**Goal:** build `screenbox-ui` and the window/shell layer so every upstream page can be built on identical visual
primitives: Fluent design tokens, themes, typography, icon fonts, the component library (custom Fluent layer on the
chosen UI stack from P0-B2), input/accelerators/gestures, and the NavigationView shell with adaptive visual states
and window modes.

**Phase exit criteria:** component gallery demo passes visual review against upstream XAML references; light/dark/
system themes + accent/locale switch live; keyboard accelerator table matches upstream and has tests; focus order,
AccessKit labels, and IME text input work; shell navigation across all 22 routes works via injected input; golden
screenshots for the gallery are stored.

| Batch | Name | Depends on | Status |
|---|---|---|---|
| P6-B1 | Design tokens, typography, icons & theme | P0-B2 | PENDING |
| P6-B2 | Fluent component library (egui/wgpu) | P6-B1 | PENDING |
| P6-B3 | Input system, accelerators & gestures | P6-B2, P2-B5 | PENDING |
| P6-B4 | Navigation shell, page stack & window modes | P6-B2, P6-B3 | PENDING |

---

## P6-B1 — Design tokens, typography, icons & theme

- **Depends on:** P0-B2 (UI stack ADR + spike)
- **Source map:** `Screenbox.UI/Themes/Generic.xaml`, `Screenbox.UI/Themes/*.xaml`, `Screenbox/Styles/{Theme,Colors,
  Typography,Controls,...}.xaml` (7 files, 2,455 lines), `Screenbox/Assets/Fonts/` (`ScreenboxFluentIcons.ttf`,
  `ScreenboxMDL2Assets.ttf`), `Screenbox/Assets/**` icons, `Screenbox/Controls/*.xaml` local resources,
  `Settings/GeneralSettingsContext.cs` (Theme, Language), `Screenbox/Pages/SettingsPage.xaml` appearance section,
  upstream `docs/` screenshots and `README.md` screenshots.

### Tasks
1. **T6.1.1 Token inventory** — walk every upstream style file and extract: palette (light/dark/system: background,
   card, acrylic/mica-like surfaces, stroke, text primary/secondary/disabled, accent, hyperlink, error/warning/success),
   corner radii (4/7/8 etc.), elevation/shadow set, control heights (32/40/48), paddings/margins, focus stroke,
   animation durations/easings (Composition animations in `Screenbox.UI/Animations` — page transitions, connected
   animations, implicit show/hide), breakpoints from `VisualStateManager`/`AdaptiveTrigger` in pages (e.g.,
   `MinWindowWidth` values). Store as Rust token structs + JSON dump in `context/ui-design.md` with source line refs.
2. **T6.1.2 Typography & fonts** — copy `ScreenboxFluentIcons.ttf` and `ScreenboxMDL2Assets.ttf` (record licenses from
   upstream `THIRD_PARTY`/font metadata into `THIRD_PARTY.md`); define type ramp (`Caption`, `Body`, `BodyStrong`,
   `Subtitle`, `Title`, `TitleLarge`, `Display`) from upstream; choose metric-compatible open UI font (e.g. Inter or
   Segoe-alternative shipped with a permissive license) and register via font-kit/cosmic-text or egui font loader;
   icon mappings as an `Icon` enum with glyph codepoints discovered from XAML `FontIcon Glyph="&#x....;"` and
   `SymbolIcon` usages; verify every glyph renders from the bundled fonts (test iterates all icons and checks glyph
   exists).
3. **T6.1.3 Theme engine** — implement `Theme { Light, Dark, System }` following `General/Theme` setting and live
   switching (no restart); follow `System` via portal/D-Bus `org.freedesktop.portal.Settings` color-scheme +
   `xdg-desktop-portal` accent color (fallback defaults); expose `ThemeTokens` resource resolved per frame without
   allocations; animation timing tokens (honor reduce-motion/disable animations).
4. **T6.1.4 Scaling primitives (no RTL)** — DPI scale-change events and logical vs physical coordinates; high-contrast/
   accessibility contrast variant if feasible (document parity). **No RTL work:** the port ships English only, which is
   LTR (scope decision, `context/localization.md`). Layout code should still avoid hardcoded left/right where a logical
   "start/end" is natural, so an RTL locale stays a later data drop rather than a rewrite, but no mirroring, RTL flag or
   RTL test is required.
5. **T6.1.5 Visual verification** — token swatch + typography + icon gallery page; capture golden screenshots
   (light, dark, 100%, 200%) and record commands in `context/ui-design.md`.

### Rust deliverables
- `crates/screenbox-ui/src/{tokens,theme,fonts,icons,typography,scale}.rs`, `assets/fonts/*`,
  `examples/tokens_gallery.rs`, golden images under `tests/golden/p6-b1/`.

### Verification gate
- Icon glyph test passes for 100% of icons; token snapshot test matches `context/ui-design.md` JSON; gallery
  screenshots stored and visually pass against upstream XAML/README references; theme switch via `General/Theme`
  test and injected input works on Wayland and X11.

### Handoff & context updates
- `context/ui-design.md`: token tables, type ramp, icon list/source refs, breakpoints, theme switching behavior.
- `context/batch-log.md`: P6-B1 entry.
- `handoff/CURRENT.md`: promote P6-B2.

---

## P6-B2 — Fluent component library (egui/wgpu)

- **Depends on:** P6-B1
- **Source map:** `Screenbox/Controls/*.xaml` base controls usage, `Screenbox.UI/Controls/*` (25 files, 4,362 lines
  — inspect list), `Screenbox/Styles/*.xaml` control templates, `Screenbox/Pages/*.xaml` patterns, WinUI 3 design
  references (NavigationView, NavigationViewItem, AppBarButton, CommandBar, MenuFlyout, ContentDialog,
  AutoSuggestBox, ListView/GridView items, ToggleSwitch, ComboBox, Slider, ToolTip, InfoBar, TeachingTip?, ProgressRing,
  PersonPicture, Image, ScrollViewer, Pivot/TabView?, BreadcrumbBar?, ContentDialog, Flyout, TabView, Frame, Page).

### Tasks
1. **T6.2.1 Component inventory** — scan all XAML for WinUI control types used (including implicit control usage),
   produce a table (control → upstream usage count → parity priority) in `context/ui-design.md`. Every used control
   needs a `screenbox-ui::widgets` equivalent or a documented substitute approved in the ADR.
2. **T6.2.2 Core widgets** (custom Fluent layer on egui/wgpu, style-driven from tokens):
   - Buttons: `Button` (standard/accent/subtle/transparent), `AppBarButton`, `ToggleButton`, `HyperlinkButton`,
     `RepeatButton`, split/dropdown buttons as used.
   - Inputs: `TextBox` (with IME, selection, clipboard, placeholder, header, error state), `AutoSuggestBox`
     (suggestions list, query submitted, clear), `PasswordBox` (login dialogs), `CheckBox`, `RadioButton`,
     `ToggleSwitch`, `Slider` (volume/seek with keyboard), `ComboBox` (virtualized dropdown, keyboard nav),
     `NumberBox` if used, `SearchBox`.
   - Navigation/commands: `NavigationView` (expanded/compact/minimal visual states, footer items, settings item
     bottom, title bar area with custom chrome), `BreadcrumbBar` equivalent if used, `CommandBar`/`AppBar` overflow,
     `MenuFlyout` (context menu + submenus + accelerator text + icons + separators + toggle items), `Flyout`,
     `ToolTip`, `ContentDialog` (primary/secondary/close, default button, focus trap, Enter/Esc), `ContentDialog
     host` stacking.
   - Collections: `ListView`/`GridView` virtualized data-driven views with Fluent item container styling (hover,
     selection, focus visual, drag handles, context menu), `ItemsRepeater`-style virtualized layouts (grid + list +
     grouped list with sticky headers), `ScrollViewer` (smooth scrolling, scrollbar styling, edge fade), `SelectionBar`
     (app-specific), `RefreshContainer`/pull-to-refresh if used.
   - Feedback: `ProgressBar`, `ProgressRing`, `InfoBar`, `TeachingTip`, `ContentIsland`-like overlay host,
     `Notification`/toast area (app `NotificationView`), `PersonPicture` (artist/album art circle), `Image` with
     async placeholder/decoded textures, `AnimatedIcon`/implicit animations (page transitions, menu enter/exit, list
     item reveal, connected animation equivalent for media item → player).
   - `ScrollView`/`NavigationView` adaptive breakpoints per upstream visual states.
3. **T6.2.3 Accessibility** — AccessKit roles/names/values for every widget; focus ring tokens; logical focus order
   APIs; screen-reader-friendly labels from i18n keys; keyboard operability for every interactive widget; test with
   AccessKit tree assertions.
4. **T6.2.4 Widget gallery & tests** — gallery demo exercising every widget in all states/themes; interaction tests
   using the P0-B4 input harness (keyboard tab/enter/escape/arrows, mouse hover/click, text typing incl. IME-like
   composition events); golden screenshots light/dark/200%; performance test (10k virtualized rows, steady-state
   allocations counted = 0 in paint path).
5. **T6.2.5 Fallback check** — if a blocking widget (e.g., rich text IME or a11y) cannot meet the bar, record in
   context and follow the P0-B2 fallback ADR rather than patching around it.

### Rust deliverables
- `crates/screenbox-ui/src/widgets/*` (button, text_input, autosuggest, toggle, slider, combo, navigation, menu,
  dialog, flyout, tooltip, list, grid, scroll, progress, info_bar, image, person_picture, selection_bar, animations),
  gallery example, widget tests under `crates/screenbox-ui/tests/`.

### Verification gate
- Gallery demo runs on Wayland + X11; keyboard-only traversal reaches and operates every widget (accesskit tree
  snapshot test); text input/IME test passes (compose unicode text incl. Chinese/Japanese sample via input method
  event simulation or XTEST unicode key); virtualized list 10k rows ≥ 58 fps; golden screenshots recorded;
  allocation counter shows no per-frame heap allocations in idle/paint of the gallery.

### Handoff & context updates
- `context/ui-design.md`: component → upstream control mapping, widget API notes, accessibility status, deviations.
- `context/batch-log.md`: P6-B2 entry.
- `handoff/CURRENT.md`: promote P6-B3.

---

## P6-B3 — Input system, accelerators & gestures

- **Depends on:** P6-B2, P2-B5
- **Source map:** all `Screenbox/Pages/*.xaml` and `Screenbox/Controls/*.xaml` `<KeyboardAccelerator>` declarations,
  `Screenbox/Helpers/KeyboardAcceleratorHelper.cs`, `Screenbox/Commands/*.cs` (`KeyboardAccelerator` wiring),
  `Screenbox/Pages/PlayerPage.xaml.cs` handlers, `Screenbox/Pages/PlayerPage.xaml` Grid.KeyboardAccelerators,
  `Screenbox/Controls/PlayerControls.xaml(.cs)`, `PlayerElement.xaml(.cs)`, `TouchpadHelper.cs`,
  `PlayerPageViewModel` key/gesture handlers, `PlayerSettingsContext` gesture actions, `MainPage.xaml` accelerators,
  `MediaListViewItem.xaml` selection keys (Space/Ctrl+A/Shift etc.), `KeyboardResources.resw` strings (hotkey labels).

### Tasks
1. **T6.3.1 Accelerator registry** — extract the complete table from XAML/CS with our own parser script (keep in
   `scripts/extract-accelerators.py`?) and cross-check against `context/ui-design.md`; represent each as
   `{scope (Global/Shell/Player/List/Dialog), modifiers, key, handler id, enabled condition, label i18n key}`.
   Scopes stack (dialog > player > page > shell > global) matching WinUI `KeyboardAccelerator` scoping/precedence;
   shortcuts must not fire while a text input has focus unless global (Ctrl+O etc. behavior per upstream).
2. **T6.3.2 Action dispatch** — map accelerators to typed `InputAction` commands dispatched to the active
   ViewModel/Context (upstream `KeyboardAccelerator_OnInvoked` handlers); handle key repeat semantics (seek/volume
   repeat, frame-step no repeat, play/pause no double-fire on key up); modifier combinations exactly as upstream
   (`Left/Right/J/L` with Shift/Ctrl modifiers, `,`/`.` speed modifiers, numpad 0–9/Home/End seek percentages,
   fullscreen `F`/`F11`, PiP `Ctrl+M`, etc.). Keep Windows-only keys only if meaningful; document Linux mapping.
3. **T6.3.3 Pointer & mouse input** — click/double-click (play item, toggle player visibility/double-click fullscreen
   as upstream), right-click context menu invocation, middle-click, drag-and-drop file/folder import (`DragDropMessage`
   path; Wayland drag-and-drop via winit DnD events), selection (Ctrl+click, Shift+click, Ctrl+A, marquee if used),
   hover tooltips, mouse wheel volume/seek? (upstream gesture mapping uses touchpad; keep desktop wheel scroll for
   lists, Ctrl+wheel zoom controls? verify source), playback controls drag (SeekBar, VolumeControl thumb).
4. **T6.3.4 Touch/touchpad gestures** — port `TouchpadHelper`-driven state machine + `PlaybackActionKind` mapping:
   tap → play/pause or show controls, swipe directions → seek/volume/prev/next, slide horizontal/vertical (two/three
   finger), press-and-hold → speed 2x (or configured), scroll wheel mapping; configurability from
   `Player/Gesture/*` settings with desktop defaults; tests with synthetic event sequences ported from
   `TouchpadHelperTests` + `PlayerPageViewModel` gesture tests.
5. **T6.3.5 Input tests** — table-driven accelerator test: for every extracted upstream accelerator, assert our
   registry maps same handler/action (except documented platform differences); precedence/focus tests; E2E injected
   tests for top accelerators on gallery/shell.

### Rust deliverables
- `crates/screenbox-ui/src/input/{mod,keyboard,accelerators,pointer,gestures,actions}.rs`,
  `crates/screenbox-app/src/input_bindings.rs`, tests + accelerator snapshot fixture.

### Verification gate
- Accelerator table diff test passes against extracted upstream list (document any intentional platform differences
  in `context/ui-design.md`); gesture vectors match upstream tests; scripted input injection verifies at least 10
  representative shortcuts (navigation, search, play/pause, seek, volume, fullscreen, PiP, theme toggle? etc.) in
  gallery/shell; no shortcut fires inside text input except allowed globals.

### Handoff & context updates
- `context/ui-design.md`: full accelerator table (scope + keys + action + i18n label), gesture→action mapping table,
  pointer/DnD behavior, Linux mapping notes.
- `context/batch-log.md`: P6-B3 entry.
- `handoff/CURRENT.md`: promote P6-B4.

---

## P6-B4 — Navigation shell, page stack & window modes

- **Depends on:** P6-B2, P6-B3
- **Source map:** `Screenbox/Pages/MainPage.xaml(.cs)` (456 lines), `Screenbox.Core/ViewModels/MainPageViewModel.cs`
  (340), `Screenbox.Core/Services/{NavigationService.cs, WindowService.cs, WindowService...}`,
  `Screenbox/Styles` ThemeResources/ title bar custom chrome, `Screenbox/App.xaml.cs` page/VM navigation map,
  `Screenbox/Pages/PlayerPage.xaml(.cs)` windowing parts (compact overlay/PiP/mini mode), `SettingsPage` window
  settings, `Screenbox/Strings/en-US/KeyboardResources.resw` nav labels.

### Tasks
1. **T6.4.1 Window & custom chrome** — winit window creation (Wayland + X11), minimum size, default size/centering,
   custom title bar area per upstream Material (drag region, caption buttons drawn or client-side decorations;
   on Wayland prefer CSD; fallback to system title bar if needed — document), app icon, focus state, window state
   persistence? (audit upstream), multi-monitor handling, DPI change, `--geometry` test flag, single vs multiple
   instances behavior hook (P8-B2).
2. **T6.4.2 NavigationView shell** — implement `MainPage` layout: NavigationView items (Home, Music, Videos,
   Playlists, Network? — audit exact items/icons/labels/order from upstream), compact/minimal breakpoints, pane
   toggle `Ctrl+E`? (verify), navigation content frame with page transition animations, back stack (`NavigationService`:
   `NavigateTo`, `GoBack`, `CanGoBack`, parameter passing, page caching behavior/`NavigationCacheMode`), title bar
   drag area, custom title bar content per page (search box / page title/command bar), player mini-bar/now-playing
   area, pane footer items; commands for global accelerators (Home/Music/Videos/Playlists/...).
3. **T6.4.3 Page stack framework** — page trait/component model: `Page` with `on_navigate(parameter)`, `on_back`,
   cached vs transient, `update(dt)`/`render`, command binding to ViewModels, page-level accelerators; route table
   with all 22 routes + parameters (album/artist/playlist/folder/search/video ids) mirroring `App.xaml.cs`/
   `NavigationService` map (record table in context). Keyboard focus restoration on back.
4. **T6.4.4 Window modes** — normal player page vs fullscreen (borderless + hide chrome, remember previous bounds,
   `F`/`F11`/Escape), compact overlay (PiP-like always-on-top small window; Wayland/X11 limitations: X11 `_NET_WM_STATE`
   keep-above via winit `WindowLevel::AlwaysOnTop`; document compositor differences), mini mode (now-playing bar),
   audio-only, visualizer window background hooks (P7-B13); `WindowService` equivalent APIs for pages.
5. **T6.4.5 Shell placeholder routes & tests** — placeholder pages for each route so navigation is testable; E2E
   injected-input test navigates via sidebar clicks and keyboard shortcuts through all routes, verifies header/focus
   and back stack; screenshot goldens at default/compact widths, light/dark.

### Rust deliverables
- `crates/screenbox-ui/src/shell/{mod,navigation,titlebar,page_stack,transitions}.rs`,
  `crates/screenbox-app/src/{window,shell,routes}.rs`, placeholder pages, E2E scenario `shell_navigation`.

### Verification gate
- All 22 routes navigable via injected input (click sidebar + keyboard shortcuts), back/forward and parameter passing
  tested; adaptive pane states match upstream breakpoints; window modes switch correctly on X11 and Wayland (fullscreen,
  always-on-top, restore); golden screenshots match approved references; focus returns correctly after navigation.

### Handoff & context updates
- `context/ui-design.md`: route table, NavigationView item table, breakpoints, title bar layout, window-mode
  behavior + platform limitations.
- `context/architecture.md`: Page trait and navigation service contract; window service API.
- `context/batch-log.md`: P6-B4 entry.
- `handoff/phase-06.md`: phase complete; `handoff/CURRENT.md`: promote P7-B1.
