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
| P6-B1 | Design tokens, typography, icons & theme | P0-B2 | DONE |
| P6-B2 | Fluent component library (egui/wgpu) | P6-B1 | DONE |
| P6-B3 | Input system, accelerators & gestures | P6-B2, P2-B5 | DONE |
| P6-B4 | Navigation shell, page stack & window modes | P6-B2, P6-B3 | DONE |

**UI inspection & verification policy (all phase-6 batches).** Functional inspection of the running gallery/shell is
MCP-first via the `egui` MCP tools (`ui_attach` once to `127.0.0.1:5719`, then `ui_widget_tree`, `ui_get_widget`,
`ui_click`, `ui_hover`, `ui_drag`, `ui_scroll`, `ui_press_key`, `ui_type_text`, `ui_resize`, `ui_wait_for`,
`ui_batch`; `ui_disconnect` when done). Reuse one running instance; do not relaunch or screenshot after every
interaction. The app must be built with eframe's `inspection` feature and run with `EGUI_INSPECTION=1` (the
workspace default does not enable it):
`EGUI_INSPECTION=1 cargo run -p screenbox-ui --example widgets_gallery --features eframe/inspection`.
Screenshots remain mandatory for visual evidence (initial look, state/layout changes, light/dark, window sizes,
typography/spacing/icons/clipping, final goldens) and no existing golden requirement is weakened. MCP complements,
never replaces, unit/component/accessibility/golden/E2E tests. If MCP cannot connect, record the exact blocker and
fall back to automated tests plus limited screenshots; never claim MCP verification without a real session. Full
policy: `handoff/PROTOCOL.md` § "UI inspection policy (MCP-first)"; commands/status:
`context/testing-and-input.md`.

**UI testing delegation (all phase-6 batches).** When the user asks to test/inspect/verify UI components or the
Widgets Gallery, the main agent delegates the interactive UI testing to the `p6b2-problem-auditor` subagent
(configured with SubQ Savant 1.4): launch it for the requested scope (background when independent), continue
independent work, do not modify components under inspection, review its findings before declaring testing
complete, and delegate regression re-testing to the same subagent after a fix. The auditor drives the running app
through the `egui` MCP workflow above, probes mouse/keyboard/focus/scroll/menus/popups/state changes, reasons about
implicit UX requirements, reports confirmed/suspected/untested findings separately, and must not modify code or fix
defects. For P6-B2 it records findings in `Current batch/P6-B2_Problems.md`, preserving earlier results (append-only). Builds,
unit/integration tests and CI remain the main agent's job; never claim a UI interaction passed from a build or unit
test alone. Rule: `handoff/PROTOCOL.md` § "UI testing delegation (mandatory)".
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
- **Source map:** component usage in all 24 `Screenbox/Pages/*.xaml` and 19 `Screenbox/Controls/*.xaml`;
  `Screenbox/Styles/{Button,CommandBar,Flyout,Icon,ItemContainer,NavigationView,Progress}.xaml`;
  `Screenbox.UI/Controls/{SplitButtonEx,NavigationViewEx,ContentUnavailableView,TitleBar,CommandBarEx}/*`;
  `Screenbox.UI/Controls/CommonStyles/SplitButton_themeresources.xaml`; `Screenbox/App.xaml` (page layout resources);
  WinUI 3 Fluent defaults for controls upstream consumes without overriding; `Screenbox/Strings/en-US/Resources.resw`
  and `KeyboardResources.resw` (all labels/tooltips); `context/ui-design.md` §1.1–1.10 (tokens already produced by
  P6-B1). Upstream ref `e267e222`.

### Tasks
1. **T6.2.1 Component inventory** — script-scan every XAML tag, implicit style/template, attached property and
   control‑specific code-behind in `Screenbox` and `Screenbox.UI`; produce the control → usage count → widget mapping
   table in `context/ui-design.md`. Resolve the inventory to the exact scope below (no "if used"/"?" left in plan):
   **required now** = Button, HyperlinkButton, AppBarButton, ToggleButton, RepeatButton, SplitButton, DropDownButton,
   TextBox, PasswordBox, AutoSuggestBox/SearchBox, CheckBox, ToggleSwitch, Slider, ComboBox, MenuFlyout* (incl.
   RadioMenuFlyoutItem, MenuFlyoutSubItem, MenuFlyoutSeparator), ToolTip, Flyout, ContentDialog, NavigationView,
   BreadcrumbBar, ListView, GridView, ItemsRepeater-equivalent, GroupedListView, SelectionBarControl, ScrollViewer,
   ProgressBar, ProgressRing, InfoBar, ContentUnavailableView, Image, AnimatedIcon/implicit animations, CommandBarEx,
   TitleBar interface. **Not used upstream and out of scope** (must not add acceptance work): RadioButton,
   TeachingTip, NumberBox, TabView, Pivot, TreeView, RatingControl, SplitView, ItemsView, SelectorBar, RefreshContainer,
   NavigationViewItemSeparator (only `muxc:NavigationViewItemSeparator` inside MainPage's `NavigationView.MenuItems`,
   i.e. a 1 px divider row, not a standalone widget), AppBarToggleButton. `PersonPicture` is not a standalone upstream
   control; artist avatars are circular-clipped `Image`/artwork and must be produced by an `avatar` helper on `Image`.
2. **T6.2.2 Core widgets** — implement the complete Fluent layer over egui/wgpu, style-driven from P6-B1
   `ThemeTokens` (no global token state), covering every widget in the Behavioral Contracts and Design & Icon
   Contract below: buttons/split/dropdown, text and selection inputs, menus/popups/dialogs, NavigationView with real
   pane search and overlay, interactive BreadcrumbBar, media-ready collections/SelectionBar, scroll, feedback/empty
   states, async images, animations. Each API must expose enabled, selected/checked, hover/press/focus visual state,
   accessible name/description, command/event result, and a deterministic test id.
3. **T6.2.3 Accessibility** — every interactive widget registers AccessKit role/name/value/state/enabled and is
   keyboard-operable per contract; focus ring visible in all themes/high contrast; logical Tab/Shift-Tab order;
   modal focus trap + focus restoration; disabled widgets expose Disabled state and cannot receive focus/click;
   labels come from i18n keys (no hardcoded UI strings); icon-only controls require tooltip/AccessKit name; verify
   with AccessKit tree dumps for every gallery state.
4. **T6.2.4 Widget gallery & tests** — gallery pages (one per family: buttons, inputs, selection, menus/overlays,
   navigation, collections, feedback/animation) exercise every mandatory widget in every state and in light/dark,
   100%/200% scale, reduced motion, high contrast. Inspect the running gallery through the `egui` MCP first
   (attach once, reuse the instance, discover controls by role/label/id, click/type/press keys/scroll/resize, read the
   resulting widget state) for functional checks; keep screenshots for visual evidence. The interactive gallery
   pass is delegated to `p6b2-problem-auditor` (phase policy); its findings go to `Current batch/P6-B2_Problems.md` and feed the
   acceptance ledger. Drive automated tests with
   the P0-B4 input harness: Tab/Shift-Tab,
   Enter/Space, arrows, Home/End, Escape, Ctrl+A/C/V/X, IME composition, pointer hover/press/drag/wheel/right-click,
   outside click, menu/submenu/tab order, disabled controls, focus restoration. Record goldens and run performance
   checks (10k virtualized rows, zero per-frame heap allocations in paint).
5. **T6.2.5 Fallback check** — if a blocking widget (e.g. rich-text IME, AccessKit behaviour, WebKit-free clipboard)
   cannot meet a contract, record the exact failed assertion, upstream/egui evidence and follow the P0-B2 fallback ADR
   rather than hiding a failure; no widget may ship as a visual-only placeholder.

### Behavioral contracts
Each widget contract is binding for P6-B2 and for every page that consumes it. Upstream defaults apply where
upstream consumes a WinUI control without overriding its template (record the WinUI 3 resource/template in
`context/ui-design.md` §1.10); where this plan states a value/behaviour it is the acceptance value.

- **Shared widget rules.** Interactive controls are 32 pt high by default (`ControlContentThemeFontSize` 14,
  `ButtonPadding`/control padding from Fluent tokens), min interactive target 32×32, `ControlCornerRadius` = 4
  (`context/ui-design.md` §1.3), `FocusVisual` = 2 pt outer + 1 pt inner, 2 pt offset, 4 pt radius, visible in
  light/dark/high-contrast. A pointer press focuses the control (`style::focus_on_click`); Tab/Shift-Tab move focus;
  Enter/Space activate focused controls once per press (no double-fire on release); disabled controls have Disabled
  AccessKit state, do not focus, hover, press, open menus or fire commands; hover/pressed/selected/checked/disabled
  are distinct rendered visual states with ≥ 83 ms Brush transitions (or instant under reduced motion). Every
  control has a stable AccessKit node role, label/help text and value/state; no unlabeled icon-only button.
- **Buttons (`Button`, `HyperlinkButton`, `AppBarButton`, `IconButton`, `ToggleButton`, `RepeatButton`,
  `SplitButton`, `DropDownButton`).** Standard/Accent/Subtle/AppBar/Hyperlink/Danger variants use the P6-B1 role
  colours (`button::Button` variants; Accent maps to `Role::DefaultButton`). Hover/pressed/disabled/checked fills and
  text/outline follow upstream resource keys in `Styles/Button.xaml` and `Styles/CommandBar.xaml`; no colour may be
  derived by an ad-hoc hex value. `Button` activates on click and on Enter/Space; `ToggleButton` toggles checked state
  on activation and reports it to AccessKit (State/Checked), indeterminate supported; `RepeatButton` repeats while
  held with initial delay then interval, stops on release/leave/disable; `HyperlinkButton` contributes an inline link
  appearance (accent/hyperlink colour, hand cursor, focus ring, keyboard activation). `AppBarButton` may carry icon
  and label, renders the 16 pt icon with `IconButtonStandardIconMargin` (0, 1.95, 0, 0.9), uses
  `AppBarButtonDefaultWidth` 68 in command bars, `AppBarButtonTextLabelMargin` 6,0,6,10 and inner-border margin
  4,8,4,8; it collapses to icon-only in compact CommandBar and moves to the overflow menu when width is insufficient;
  overflow keeps label, icon and accelerator text. `IconButton` is square 32 (PlayerButton 40×40, SmallPlayer 36×36)
  with 16 pt glyph and tooltip/AccessKit name.
  **SplitButton** (T6.2.2, upstream `SplitButtonEx`): primary segment is the wide left action (minimum width WinUI
  `SplitButtonPrimaryButtonSize` = 190 pt, height 32, corner radii left side only), divider 1 px, secondary chevron
  segment is 32 pt wide (right corner radii), chevron is glyph `E96E` at 8 pt in a 12×12 box. Clicking the primary
  segment fires only the primary command and does **not** open the menu; clicking the chevron opens/toggles only the
  attached menu/flyout and does **not** fire the primary command. Pointer hover/press fills apply only to the segment
  under the pointer; both segments share one border/outline and the divider; focused segment paints the standard focus
  ring. Enter/Space on a focused primary executes primary; the secondary must be reachable when
  `IsSecondaryButtonTabStop=True` (upstream sets it on all 3 menu-bearing split buttons) and Enter/Space on it opens
  the menu; Left/Right arrow (gamepad-equivalent) moves between primary and secondary segments; primary and secondary
  have separate AccessKeys/tooltips (`PrimaryButtonAccessKey`/`SecondaryButtonAccessKey`,
  `PrimaryButtonToolTip`/`SecondaryButtonToolTip`), and AccessKit exposes two distinct nodes: action button with
  primary name + help and "more options" menu button with secondary name + has-popup/expanded state. `IsEnabled=false`
  disables the whole split button and **both** segments become inert (no focus, hover, click, menu; AccessKit both
  disabled). Menu selection activates the item command and closes the menu; outside click dismisses without invoking
  primary/menu item and restores focus to the segment that opened it; Escape closes the topmost menu and restores
  focus to the opener. `DropDownButton` is a single button (content + chevron) that only opens its flyout; clicking
  content or chevron toggles the menu, Enter/Space/Down opens it, Escape/outside click closes it and restores focus;
  the menu uses the same contract as MenuFlyout below. Upstream `DropDownButton`s set transparent background/border
  (sort/genre controls) with content icon + accent-coloured current value.
- **Inputs (`TextBox`, `PasswordBox`, `AutoSuggestBox`/`SearchBox`).** TextBox: single-line/multiline, header,
  placeholder, description/help, error validation text, character limit (`MaxLength`), selection/caret,
  clipboard cut/copy/paste, undo/redo, drag-select, Home/End/Shift-select/words, IME preedit+commit with composition
  underline (no shortcut fires while composing), focus underline (accent 2 px), error state (error colour + AccessKit
  invalid), read-only/disabled states; Enter submits only when contract says (default single-line does not close
  containing dialog unless it is the default button). Upstream uses Header/Placeholder/MaxLength/SelectedText in
  playlist and login dialogs, and `PlayerControls` has a transient seek/time edit TextBox. PasswordBox: masked
  value, never exposes password in AccessKit/value string; upstream uses default WinUI `PasswordRevealMode=Peek`:
  an eye/reveal button (glyph `E7B3`) appears while focused/typing, reveals only while pressed (or toggled where
  explicitly configured), hides on release/focus loss, disabled when control disabled; header, placeholder, paste,
  password char; AccessKit role PasswordInput only reports masked state. AutoSuggestBox/SearchBox: editable text
  field with query icon `Find` (`E721`), placeholder, clear button when non-empty, suggestion list popup with item
  template (icon + text) and empty template (`SearchNoResults(text)` when suggestions exist-but-empty after query) or
  closed when no suggestions; typing updates suggestions with the caller's debounce/cancellation; Up/Down move
  highlight (no text commit until Enter/chosen), Enter submits highlighted suggestion or raw text, Escape closes the
  suggestion list first (second Escape may clear/defocus per caller); mouse click chooses suggestion; chosen
  suggestion updates text (upstream `UpdateTextOnSelect=False` suppresses default overwrite during keyboard
  navigation — preserve upstream handler behaviour in P6-B4/T7.6.1), list dismisses on outside click/focus loss and
  returns focus to input; Ctrl+F focuses the shell search box (P6-B4); `SearchBox` is the same implementation with
  Find icon, no separate placeholder state. Suggestions must be keyboard accessible (list items expose ListItem/
  MenuItem-like role + label + category icon) and never swallow page shortcuts once closed.
- **Selection controls (`CheckBox`, `ToggleSwitch`, `Slider`, `ComboBox`).** CheckBox: 20×20 box, checkmark glyph
  `E73E`/indeterminate dash `E738`, Box/Checked/Indeterminate/Disabled/focus/hover states; Space toggles (respects
  three-state cycle only when `IsThreeState=True`), click label/box toggles, AccessKit CheckBox with checked/mixed;
  upstream SelectionBar select-all uses `IsThreeState=True` with name "Select All", count content, tooltip and
  command. ToggleSwitch: 40×20 track, 12 pt thumb travel, On/Off states, focus ring on track, Space toggles, click
  toggles, optional OnContent/OffContent labels, AccessKit Switch role with checked state; disabled inert. Slider:
  horizontal/vertical, track 4 pt (`SliderTrackThemeHeight`), thumb 20 pt, value/min/max/step/frequency, keyboard
  Left/Right/Up/Down step, PageUp/PageDown large step, Home/End min/max, pointer drag/scrub with thumb tooltip, tick
  snap only when configured, disabled and focus states, AccessKit Slider with numeric value/min/max; upstream uses
  volume (0..MaxVolume, boost region >100), playback speed (0.25..4), track pickers. ComboBox:
  closed shows selected item or placeholder + chevron `E70D`; opens below/above, left/right arrows move highlight
  (not selection), Enter commits highlighted, Space toggles, Escape cancels without changing selection (restores
  focus to combo), click selects+closes, outside click closes without change, type-ahead matches item prefix, empty
  and disabled states, max popup height with scroll, AccessKit ComboBox with expanded/selected/value; must support
  `ComboBox.ItemTemplate` and `MaxWidth`/truncation; upstream Settings uses 17 ComboBoxes (sorting, theme, language,
  playback options) and `Coerce`/clamp values per P3-B3.
- **Menus, flyouts, dialogs and tooltips.** MenuFlyout: surface with Overlay radius 8, flyout elevation, overlay
  padding matching `FlyoutPresenterMenuFlyoutStyle`, items 32 pt high with 16 pt icon slot, label left, accelerator
  text right-aligned in secondary colour, submenu chevron `E76C`, separator 1 px inset; disabled items skip hover and
  keyboard nav and show Disabled Accessibility state. Open via anchor click, keyboard (Enter/Space/Down/context key),
  `Flyout` attached; placement honours `BottomEdgeAlignedRight`/mirrored RTL etc. Keyboard: Up/Down skip
  separators/disabled, Home/End first/last, Right opens/changes submenu, Left closes submenu, Enter/Space activates,
  Escape closes topmost submenu/menu, Tab closes; type-ahead optional. Checkable rows
  (`RadioMenuFlyoutItem`/toggle): show a 16 pt checkmark (`E73E`) when selected, GroupName mutual exclusion, clicking
  selects/checks and closes the menu (upstream sort/repeat/speed/aspect/theme items), selected state persists in
  AccessKit Toggle/Checked. Clicking an item invokes its Command/Click once and closes all ancestor flyouts unless
  explicitly `StaysOpenOnClick`; clicking outside dismisses without activation; focus returns to invoker (menu
  button/right-clicked item) on dismissal; menus opened from keyboard open at focused item, not pointer. Context
  menu: right-click / `Shift+F10` / Menu key / touch long-press requests context on the item under pointer or focused
  item, opens at pointer (right-click) or item bounds (keyboard), targets that item, does not alter list selection by
  itself, Escape/outside click dismisses and restores focus to item. ToolTip: attached tooltip, body/caption text
  style, subtle border/shadow, 400 ms show delay / 100 ms between items / hide on leave/focus change/press/Escape;
  combines label + keyboard accelerator text as upstream `AcceleratorService.ToolTip`; not exposed as a focusable
  node; disabled controls may show tooltip only if upstream sets it. Flyout: anchored popup
  (`Flyout`/`DropDownButton`/`AppBarButton`), placement edges, 4 pt gap and flip/clamp at screen edges, focus moves
  to first focusable inside, Tab cycles inside, Escape/outside click closes, focus restores to anchor, content
  changes live; nested flyout/submenu rules above; closing animation 167 ms Flyout token. ContentDialog: modal with
  scrim over whole window, dialog surface Overlay radius 8 + dialog elevation, max width from WinUI ContentDialog
  defaults (320–548 pt depending content), title/body/command area layout; Primary/Secondary/Close buttons via labels,
  `DefaultButton` primary (Enter activates primary if enabled; Esc activates close/cancel button), focus trap,
  initial focus first focusable content control (or default button if none), Tab/Shift-Tab cycle, disabled primary
  cannot submit; clicking scrim does not close unless explicitly enabled; opening stacks above pages/menus and
  suppresses background accelerators; on close focus returns to invoking control; async closing while content
  loading must keep dialog alive until result resolves (P7-B12 properties); closing via Escape/close button returns
  `None`/cancel result.
- **NavigationView and shell navigation primitives.** Design: left pane with app title/header, scrollable items,
  footer items, settings item in footer (upstream custom animated settings item with gear fallback), pane toggle
  button and pane search button; expanded open width 320 pt, compact rail 48 pt, item height/icon layout per WinUI
  NavigationView defaults (16 pt icon, label, 3 pt accent selection indicator, rounded 4 pt item hover/press/selected
  fills, disabled opacity), pane background acrylic in minimal/overlay and window/mica surface in expanded/compact
  (upstream `NavigationViewDefaultPaneBackground` = AcrylicInAppFillColorBaseBrush), content grid border 1 px left
  only and 0 corner radius (custom title-bar seamless layout); breakpoints `CompactModeThresholdWidth=701`,
  `ExpandedModeThresholdWidth=1058` from MainPage.xaml. Modes: expanded ≥1058 (pane open by default, content shrinks),
  compact 701–1057 (48 pt rail; toggle/search/reopen may show overlay pane above content), minimal <701 (pane hidden
  as overlay; toggle opens overlay with scrim/light-dismiss). Pane overlay as `NavigationViewEx.Overlay` occupies
  content area in expanded/compact and full window in minimal; clicking light-dismiss layer closes an open
  non-expanded pane; pane toggle click/Enter/Space and Ctrl+E toggle; Up/Down move item focus, Enter/Space invokes;
  selected item follows current route/frame (detail routes resolve to root nav item via parameter metadata), back
  button enabled only when frame can go back; back button/Alt+Left/mouse XButton1/shell back close overlay pane
  first then delegate player/page/frame back; disabled/absent items remain visible with Disabled state where
  configured. Pane search button is a 36 pt subtle icon button with 20×20 Find icon (fallback glyph `E721`,
  animated find visual optional; Ctrl+F and its AccessKey focus the AutoSuggestBox; bound per T6.4.2/T7.6.1). The
  search box itself is the AutoSuggestBox contract above, placed inside the pane header via
  `NavigationView.AutoSuggestBox`, with Find query icon, `SearchBoxPlaceholderText`, `SearchBoxToolTip` name and
  suggestion template icons per category; selecting a suggestion navigates/plays per shell logic and closes the
  overlay pane in compact/minimal; Enter submits trimmed query; suggestions cleared after submit; Ctrl+F focuses
  from anywhere; `.search(false)`/no search-box configuration hides the pane search entirely (gallery). Gallery must
  exercise real navigation item activation, pane toggle, search typing/filtering/selection, selection persistence
  across frames, and compact/minimal overlay outcomes (no discarded selection). BreadcrumbBar: horizontal crumb
  trail with 12 pt chevron separators (`E76C`), link-coloured clickable crumbs, last crumb non-clickable/current
  (bold/primary), AccessKit links + current, click/Enter on a crumb raises item-index callback (upstream
  FolderView/Network navigate up to that folder), when width insufficient keep the last crumb and collapse leading
  crumbs into a leading `…` overflow button that opens a flyout of hidden crumbs (keyboard reachable), no wrap/truncate
  per crumb (ellipsis), disabled/hidden state when no path; upstream VideosPage uses it as the folder path header,
  FolderViewPage/NetworkPage wire `BreadcrumbBar_OnItemClicked` -> VM `OnBreadcrumbBarItemClicked(index)`.
- **Collections (`ListView`, `GridView`, grouped list, SelectionBar, ScrollView`).** Virtualize rows/cells with
  visible-window construction only (10k rows/cells: only visible + small overscan built; per-frame allocations zero
  in steady paint); keyboard focus moves with Up/Down/Left/Right/Home/End/PageUp/PageDown and scrolls focus into
  view; single/multiple/extended selection modes (click selects; Ctrl+click toggles; Shift+click range; Shift+arrow
  extends; Space toggles in multiple mode; Ctrl+A page-level; selection survives virtual scroll via stable ids);
  Enter/Space item activation reports clicked/activated to page (play/open per page contract); hover/pressed/selected/
  focus/disabled item states; media containers use press scale 0.95, media card corner radius 8, hover border/fill
  keys from `Styles/ItemContainer.xaml`, selection checkbox overlay in multi-select, editing/drag handled by page
  where upstream supports it; right-click/shortcut context as above. GridView columns/gutters use 168×160 standard and
  232×128 wide media item tokens with even spacing; ListView rows have 4 pt vertical rhythm, hover/pressed subtle
  fills; grouped list sticky headers (`GroupedListView`) pin only after the header scrolls fully past the viewport
  top and slide out with the next group, group headers remain keyboard reachable, empty groups hidden unless
  upstream config. `SelectionBar`: 48 pt card/overlay bar (background `CardBackgroundFillColorDefaultBrush`, border
  `CardStrokeColorDefaultBrush`, radius 8, elevation shadow) containing tri-state select-all CheckBox with count
  text (`ItemsSelected(n)` etc.) + bullet + inline Clear button (Escape accelerator), then CommandBar AppBarButtons
  (Play `E768`, Play Next `F5EB`, AddToQueue `PlaylistMusicAddGlyph`, AddToPlaylist `PlaylistAddGlyph`, Remove
  `Clear`/`E894` with `Del` accelerator text) shown/hidden per command presence; Delete accelerator works only when
  remove is available; labels right/bottom per available width; Escape clears selection; button click/Enter/Space
  invokes supplied commands with selection parameter; hidden when selection mode inactive, animates in/out.
  ScrollView: horizontal/vertical axes, smooth scroll, styled overlay scrollbars that fade when idle, edge fade
  where configured, keyboard/wheel/touchpad scrolling, scroll into view API, nested scrolling disabled across
  virtualized collections, content padding respects page bottom reserve (`BottomMediumMargin`/footer).
- **Feedback, images, animations.** ProgressBar: 2 pt track (`ProgressBarTrackHeight`), determinate value
  0..1, indeterminate ambient pill sweep with no repaint when hidden/reduced motion fixed frame; states
  Normal/Determinate/Updating/UpdatingError/Error/Paused/Indeterminate/IndeterminateError/IndeterminatePaused
  from `Styles/Progress.xaml` with matching colour roles; ChapterProgressBar uses the same style; AccessKit
  ProgressIndicator with value when determinate. ProgressRing: 20–32 pt indeterminate spinner requires repaint while
  visible only, reduced-motion fixed frame; hidden stops animation. InfoBar: severity Informational/Success/Warning/
  Error colours/icon glyphs (Info `E946`, success/warning/error from Fluent icon register), title/message, close
  button, optional action button, icon slot, open/closed transitions; used by Settings restart notice and
  NotificationView host (P7-B1 builds queue/levels on this). ContentUnavailableView (`Screenbox.UI`): max width 680,
  horizontal layout icon Content (column 0, margin 0,0,16,0) + title (`TitleTextBlockStyle` 28/36) with 8 pt bottom
  margin + message (Body secondary) with 12 pt bottom margin + action content; `IsOpen` toggles open/closed states,
  each child collapses when null, entrance transition; icon sizes are 128 pt standard / 96 pt minimal empty-state
  (`Styles/Icon.xaml`), grid placeholder 56 / wide 44. Image/avatar: async load with in-memory texture cache,
  placeholder or dominant-colour card while loading, decode off UI thread, aspect fill/uniform, rounded/circular
  clip helper, fade-in on decode, broken-image fallback; no UI-thread decode. AnimatedIcon/implicit animations:
  show/hide fade/slide/reposition, page transition (SuppressNavigationTransitionInfo supported for shell/player),
  menu/flyout enter/exit 167 ms, controls hide 300 ms, selection bar reveal/stagger, list item reveal; all
  durations/easings from P6-B1 motion tokens, all zeroed/jump to end under reduced motion; animations must not block
  input or allocate per frame.
- **CommandBar/CommandBarEx/TitleBar interfaces.** CommandBar hosts primary commands with overflow ellipsis
  `E712`/overflow flyout glyphs (`AppBarButtonOverflowFlyoutGlyph`/`AppBarButtonFlyoutGlyph` in
  `Styles/CommandBar.xaml`), labels/priority/overflow ordering, compact label position, keyboard focus order;
  CommandBarEx preserves upstream overflow behavior; TitleBar contract is finalized here for P6-B4: `Standard` 32 pt
  / `Tall` 48 pt height modes, transparent background over app backdrop, app icon 16×16 max with margin 16,0,16,0,
  title Caption 12 pt trimmed single line, header/content/footer slots centered/right per resources, drag region
  excludes interactive children, caption buttons (minimize/maximize/close) drawn on Linux with 46 pt width x
  titlebar height hover fills, foreground resources for normal/hover/pressed/inactive (`TitleBar_themeresources.xaml`),
  double-click titlebar maximize/toggle, system menu on Alt+Space if compositor allows; app logo from
  `Assets/Square44x44Logo.png` via `ImageIcon` in MainPage.

### Design & icon contract
1. **Source of truth.** Visual values come from P6-B1 tokens (`context/ui-design.md` §1.1–1.6) plus the upstream
   resource keys below. Do not hand-pick colours; use `ThemeTokens` roles and `style::control_colors`/derived states.
   Every state (`Normal`, `PointerOver`, `Pressed`, `Disabled`, `Checked`, `CheckedPointerOver`, `CheckedPressed`,
   `CheckedDisabled`, `Indeterminate`, `Focused`, `Selected`, `PointerOverSelected`, `PressedSelected`) must be
   visibly distinct where upstream defines it; verify with light/dark/contrast goldens at 100% and 200%.
2. **Typography/layout.** Caption 12/16, Body 14/20, BodyStrong 14/20, Subtitle 20/28, Title 28/36, TitleLarge
   40/52 (P6-B1). Page header min height 48, page content padding 56 horizontal (minimal 16), media content padding
   52 (minimal 12), top/bottom medium margin 12, large 16, player reserve 148/142, settings card gap 4 (all
   `App.xaml:60-85`; Settings page details in P7-B9). Icon sizes: standard 16, grid placeholder 56, wide placeholder
   44, empty panel 128, minimal 96 (`Styles/Icon.xaml:12-16`).
3. **Component anatomy & key metrics (upstream refs).**
   - Button: min-height 32, radius 4, standard/accent/subtle fills from `Styles/Button.xaml` keys; Hyperlink padding
     11,6.75 with inline -12 left margin (`Button.xaml:76-78`); IconButton optical margin token
     `IconButtonStandardIconMargin` = 0,1.95,0,0.9 (`Button.xaml:81`); PlayerButton 40×40, SmallPlayer 36×36
     (`:187-204,418-432`).
   - AppBarButton: width 68, label margin 6,0,6,10, inner border margin 4,8,4,8, transitions 83 ms
     (`Styles/CommandBar.xaml:12-20,444+`); overflow/ellipsis glyph resources at `:180,190`, selection bar entrance
     animation `:23-43`.
   - SplitButton/DropDownButton: `DefaultSplitButtonStyle`/`AccentSplitButtonStyle`
     (`SplitButton_themeresources.xaml`), primary min 190, secondary 32, divider 1, chevron 12×12 with 8 pt glyph
     `E96E` (`:97-101,185-195`), 83 ms state transitions; SplitButtonEx adds independent access key/tooltip/tab stop
     (`SplitButtonEx.cs`); DropDownButton content icons upstream `E8CB` sort, `E71C` filter, accent current-value
     text (`SongsPage.xaml:96-162`).
   - TextBox/PasswordBox: control fill/stroke/bottom focus accent 2 px, radius 4, text/padding/header per
     `ThemeTokens`/WinUI Fluent; PasswordBox reveal glyph `E7B3`; AutoSuggestBox query icon `E721` Find, clear
     button standard Cancel glyph (`E711`), suggestion row icon 16 + 8 gap, empty template `SearchNoResults(text)`
     (`MainPage.xaml:44-53`).
   - CheckBox 20×20 box radius 4, check `E73E`/dash `E738`; ToggleSwitch 40×20 track/12 thumb; Slider track uses
     `SliderTrackThemeHeight`/`SliderTrackCornerRadius`, thumb 20; ComboBox chevron `E70D` (standard glyph), popup
     radius 8.
   - Menu/Flyout: padding `FlyoutPresenterMenuFlyoutStyle` (`Styles/Flyout.xaml:9-24`), overlay radius 8,
     elevation flyout; item height 32, icon column 16, submenu chevron `E76C`, check glyph `E73E`, separator inset;
     Context/Notification surfaces per P7.
   - ContentDialog: modal surface radius 8, elevation dialog, primary accent button/close text button; button layout
     right-aligned; content padding per WinUI Fluent, max width 548 (default) / min 320 unless content narrower;
     upstream dialogs set `DefaultButton="Primary"`.
   - NavigationView: sidebar metrics in Behavior Contracts; pane search button 36 high, 20×20 Find icon fallback
     `E721` (`Styles/NavigationView.xaml:31-74`), content left border 1 px/corner 0 (`:26-29`), pane background
     acrylic key (`:8-21`). Nav icons per MainPage: Home `Home` E80F, Music `Audio` E8D6, Videos `MoviesGlyph`
     E8B2, Network `MapDrive` E8CE, Queue `PlaylistMusicGlyph` E93F (mirror `F006F`), Playlists `PlaylistGlyph`
     F00A8, Footer Settings animated gear with fallback Symbol `Setting` E713 (`MainPage.xaml:105-197`).
   - BreadcrumbBar: chip/list row 32 pt high, crumb text Body 14, chevron `E76C` 12 pt between crumbs, last crumb
     primary text no hover fill, earlier crumbs subtle hover/press + accent/link hover, overflow `…` button 32 pt.
   - Collections: media cards 168×160 / wide 232×128 (`App.xaml:66-69`), media corner radius 8
     (`ItemContainer.xaml:70`), pressed scale 0.95 (`:71`), hover/press backgrounds `MediaGridViewItem*` keys
     (`:11-33`), header style accent foreground keys; SelectionBar design above (`SelectionBarControl.xaml:17-38`).
   - Feedback: ProgressBar track 2 (`Styles/Progress.xaml:9`), ChapterProgressBar template/9 visual states
     (`:13-315`); ContentUnavailableView max width 680 and margins (`ContentUnavailableView_themeresources.xaml`);
     InfoBar/notification icons use glyphs from the icon register; empty-state icons sizes above.
   - TitleBar: heights 32/48, icon max 16, margins 16/0/16/0, title Caption trimmed, slots alignment
     (`TitleBar_themeresources.xaml:70-88`), transparent default style (`TitleBar.xaml:9-18`), caption button
     brushes per light/dark/high-contrast.
4. **Icon register.** Every glyph/symbol used by upstream XAML/C# must exist in `screenbox-ui::icons` with its
   upstream codepoint, font family and claimed parity (custom `Screenbox Fluent Icons` first, `Screenbox MDL2 Assets`
   fallback, per P6-B1); no invented glyph and no missing glyph. The P6-B2 icon register covers at minimum:
   `Icon.xaml` keys (Play E768, PlaySolid F5B0, Pause E769, PauseSolid E62E, Shuffle E8B1/Off F002A (+mirrors),
   RepeatAll E8EE/One E8ED/Off F5E7 (+mirror), MiniExpand EE47/MiniContract EE49, SpeedOff EC48/SpeedLow F00A4/
   SpeedMedium EC49/SpeedHigh EC4A/AutoRacing EB24, ImageExport EE71, MoviesLibrary F00B7 (+mirror F00B8),
   MusicLibrary F00B9/F00BA, Filters E795, MusicVisualizer F010D/F010E, ImagePixel F30C, SystemMediaPlayer F0131,
   Movies E8B2/Off F0022, Audio E8D6/Off F0036, Playlist F00A8/Off F00A9/Add F00AA/F00AB, Delete E74D,
   StatusPlaying E93D, PlaylistMusic E93F/F006F, PlaylistMusicAdd F00C2/F00C3, PlayAdd F5EB, SingleSelect EA20/EA66,
   Folder E8B7/FolderOpen E838/FolderList F2CE/F2CF, NewFolder E8F4/F003F), converter glyphs (Previous E892,
   Next E893, Mute E74F, Volume0-3 E992–E995, OSD Rewind E627/FastForward E628, chevrons E973/E974, Contact E77B,
   MusicAlbum E93C, Photo E91B, Media EA69, Document E8A5, Globe E774, Folder E8B7, Playlist F00A8, Renderer
   audio/video E7F5/E7F4, recent F00F0/F00F1, play/pause play E768/pause E769, solid play F5B0/pause E62E),
   direct XAML glyphs (E70D/E70E chevrons, E710 Add, E712 More, E71C Filter, E72B back, E762 multi-select, E77B
   contact, E7AC, E892/E893 previous/next, E894 clear, E8B5 import, E8CB sort, E8CD network, E93C album, E946 info,
   E96E split chevron, E974, E994 volume, EC50, ED1F, EDE1, plus Symbol `Clear`, `Setting`, `Home`, `Audio`,
   `MapDrive`). UI-specific component icons: check E73E, indeterminate E738, chevron down E70D, chevron right E76C,
   search E721, password reveal E7B3, overflow ellipsis E712/AppBar overflow E96E or E974 as upstream style; these
   must be in the register with tests and documented source/fallback. Brand/app icon assets (`Assets/*.png`,
   `Square44x44Logo*.png`, DefaultAudioVisual.png) must be copied/used at their upstream sizes for P8-B2/P7 use.
5. **RTL/mirroring.** Upstream marks directional icons `MirroredWhenRightToLeft=True` (playlist music, folder list,
   shuffle, etc.). In this Linux port only `en-US` ships in P6–P9 (no RTL locale path), but the icon API and mirroring
   metadata must be retained; no mirrored variant may be missing. Do not add a locale switch/RTL UI now (P7-B9/T9.4).
6. **Design verification.** Every gallery family has light/dark 100%/200% goldens, plus reduced-motion and high
   contrast state snapshots; each golden is compared against the upstream control screenshot/design reference or
   recorded as an approved platform substitute (e.g. WinUI AnimatedVisualSource animations without upstream source
   art use fallback glyph + documented deviation). T6.2.4's gallery must expose the icon name/upstream glyph for
   each icon component (tooltip or info line) so reviewers can diff against the upstream register.

### Placeholder & deferral rules
- **In P6-B2** there are **no page placeholders**: all widgets above are real, live, interactive and covered by
  gallery/tests. A widget rendered only as a static drawing (no hover/press/keyboard/AccessKit/command) fails the
  gate. `input::SearchBox`/`AutoSuggestBox` suggestion data may come from a deterministic gallery fixture; real
  `SearchService` suggestions and result navigation are wired in P6-B4/T7.6.1/B6 — the widget itself must already
  support open/close, keyboard, suggestions/empty template and focus restoration.
- **Deferred to later batches (explicit).** `NavigationView` page content/routes, titlebar window drag/caption
  behaviour and actual shell navigation wiring = P6-B4 (the NavigationView/BreadcrumbBar/TitleBar visual and input
  behaviour is complete here; P6-B4 binds them to routes/existing window service). `NotificationView` queue/levels/
  auto-dismiss and `ErrorInfo` critical error UI = P7-B1, composed from `InfoBar`/feedback primitives; in P6-B2 only
  `InfoBar`/ContentUnavailableView/BreadcrumbBar primitives must be complete. Settings `SettingsCard`/
  `SettingsExpander` composition and their page behaviour = P7-B9 (CommunityToolkit-style cards built from P6-B2
  primitives; no widget is stubbed now). `MediaMenuFlyout` and page-specific context menus = P7 pages/B12; in P6-B2
  `MenuFlyout`/context-menu primitive must support all item kinds, submenus, checkable rows, icons, accelerators and
  dismissal. Player controls/cast/chapter/seek/volume custom controls compose these primitives in P7-B10–B12; any
  needed component-specific sub-widget (e.g. seek bar hover preview) is only accepted if built on the primitives
  and covered by the Design & Icon Contract. `RadioButton`/`TeachingTip`/`NumberBox`/`TabView`/`Pivot`/
  `TreeView`/`RatingControl`/`SplitView`/`ItemsView`/`SelectorBar`/`RefreshContainer` are not built because upstream
  uses none of them; if a later batch proves an upstream usage, add the widget and its contract to the owning batch
  instead of silently substituting. WinUI `AnimatedVisualSource` animations (find/settings gear) are optional visual
  parity: show the exact fallback glyph immediately; reproducing WinUI's proprietary animation is not required and
  must be recorded as a documented deviation if skipped.
- **Substitutions (approved in P6-B1/B2, keep recorded in `context/ui-design.md`):** `ItemsRepeater`/grouped
  `ListViewBase` compose virtualized list/grid primitives; `BreadcrumbBar` is a real compose-from-primitives widget
  here (not the earlier "page title" shortcut, which does not reproduce FolderView/Network clickable crumbs);
  `PersonPicture` is an `Image` avatar helper. Any other substitute requires the fallback ADR + parity note.
- **Placeholder state in gallery only:** gallery may show seeded examples for dropdown/suggestion items (fixed
  fixture), but the interaction path is real and observable. Test fixtures must not be reachable from the app path.

### Upstream reference method
Run from `/home/zain/Projects/screenbox` (read-only @ `e267e222`). For each component/task:
1. Locate usages and code-behind with `rg -n '<ControlName\\b|ControlName\\.' Screenbox Screenbox.UI` (exclude
   `Styles/*/CommonStyles` when counting page usage; include `Screenbox.UI` for templates/custom controls).
2. Read the exact upstream definition file/line and record it in `context/ui-design.md`: styles
   `Screenbox/Styles/*.xaml`, `Screenbox.UI/Controls/**`; resource values `Screenbox/App.xaml:1-120` and
   `Screenbox.UI` theme dictionaries; labels/tooltips via Python/XML query of
   `Screenbox/Strings/en-US/Resources.resw` and `KeyboardResources.resw` (key → value; never invent copy).
3. Use the knowledge graph as a map before deep reading: `graphify explain "<Symbol>"` (e.g.
   `SplitButtonEx`, `NavigationViewEx`, `BreadcrumbBar`, `HomePage`, `MainPageViewModel`) and
   `graphify query "<question>" --budget 200`; node evidence lives in
   `/home/zain/Projects/screenbox/graphify-out/graph.json` (`nodes[].source_file/source_location`).
4. For behavior beyond XAML, read the named upstream class and its tests (`rg -n "class X|public .*\\("` then the
   method lines; `Screenbox.Core.Tests/**`). For WinUI defaults that upstream does not vendor, record the exact
   resource key/template expectation in `context/ui-design.md` and validate with a golden against upstream visual
   references; do not claim an unobserved upstream behavior — mark it "WinUI 3 default, no upstream override".
5. Per-family upstream anchors: Buttons `Screenbox/Styles/Button.xaml` (all variants/state keys), `CommandBar.xaml`;
   SplitButton `Screenbox.UI/Controls/SplitButtonEx/*` + `CommonStyles/SplitButton_themeresources.xaml`; inputs
   `Screenbox/Dialogs/{CreatePlaylistDialog,RenamePlaylistDialog,VlcLoginDialog,SetOptionsDialog,OpenUrlDialog}.xaml`,
   `Pages/MainPage.xaml:201-228`; selection/ComboBox `Pages/SettingsPage.xaml` (all ComboBox/ToggleSwitch/
   CheckBox/Slider usages), `Controls/{VolumeControl,PlaybackSpeedControl,CompositeTrackPicker}.xaml`; menus/dialogs
   `Screenbox/Flyouts/MediaMenuFlyout.xaml`, `Dialogs/*.xaml`, `Styles/Flyout.xaml`; navigation
   `Pages/MainPage.xaml(.cs)`, `Screenbox.UI/Controls/NavigationViewEx/*`, `Styles/NavigationView.xaml`,
   `Pages/{Videos,FolderView,Network}Page.xaml(.cs)` for BreadcrumbBar; collections
   `Controls/{SelectionBarControl,CommonGridViewItem,MediaListViewItem}.xaml`, `Templates/GridViewItemTemplates.xaml`,
   `Styles/{ItemContainer,CommandBar}.xaml`, `Behaviors/{ListViewContextBehavior,ListViewSelectionBehavior,
   MediaListViewItemBehavior,AlternateListViewBehavior}.cs`; feedback
   `Screenbox.UI/Controls/ContentUnavailableView/*`, `Controls/NotificationView.xaml(.cs)`, `Controls/ErrorInfo.xaml`,
   `Styles/Progress.xaml`; titlebar `Screenbox.UI/Controls/TitleBar/*`; icons `Screenbox/Styles/Icon.xaml`,
   `Converters/{GlyphConverter,RendererGlyphConverter}.cs`, all `<FontIcon Glyph>` / `Symbol=` occurrences and
   `crates/screenbox-ui/src/icons.rs` tests.
6. Record the lookup commands used and the resolved upstream file:line pairs in the batch log / `context/ui-design.md`
   so reviewers can reproduce every mapping.

### Rust deliverables
- `crates/screenbox-ui/src/widgets/*` (button, input/autosuggest/SearchBox, selection, combo, menu/flyout/tooltip,
  dialog, navigation (+BreadcrumbBar), collections (List/Grid/Grouped/SelectionBar), scroll, progress/info_bar/image/
  avatar animations), gallery example, widget tests under `crates/screenbox-ui/tests/`, gallery goldens.

### Verification gate
- Inventory table lists every upstream XAML/code-behind control and attached behavior, with required-now vs
  out-of-scope resolved (no "audit?" placeholders); every required-now widget has a contract test and gallery demo.
- Gallery runs on Wayland + X11; functional interactions are checked through the `egui` MCP on one running
  instance (or the exact MCP blocker is recorded) in addition to automated tests; keyboard-only traversal
  reaches/operates every widget (AccessKit tree snapshot checks names/roles/values/states, disabled inertness,
  focus restoration); all widget contracts above pass,
  including SplitButton primary/chevron separation, keyboard chevron access, disabled-both-segments,
  menu checkable/select/Escape/outside-click/focus-return, AutoSuggestBox suggestions/empty/Enter/Escape, password
  peek, ComboBox commit/cancel, dialog trap/default/Esc, NavigationView modes/search/toggle, BreadcrumbBar click/
  overflow, SelectionBar count/select-all/Delete/Escape, BreadcrumbBar/context-menu keyboard paths, tab order,
  reduced-motion instant states, 200% scale and light/dark/high-contrast goldens.
- Text input/IME test passes (compose unicode incl. Chinese/Japanese via input method event simulation or XTEST
  unicode key); clipboard cut/copy/paste and PasswordBox reveal tests pass; 10k virtualized rows ≥ 58 fps; golden
  screenshots recorded for every family/state; no per-frame heap allocations in idle/paint of the gallery; no
  glyph missing from the icon register (`icons_fonts` tests + register golden).
- Auditor findings reviewed: `Current batch/P6-B2_Problems.md` contains confirmed/suspected/untested sections with earlier
  findings preserved; every confirmed problem is fixed with a regression test or recorded as an approved
  deviation, and the auditor re-tested the fixes.
- Everything individual component should be tested visually for its working. 

### Handoff & context updates
- `context/ui-design.md`: component → upstream control mapping with exact refs, widget API notes, state/design/icon
  tables, accessibility status, deviations; upgrade §1.10 to the complete table from T6.2.1.
- `context/batch-log.md`: P6-B2 entry (including commands/evidence and golden paths); `handoff/CURRENT.md`: promote
  P6-B3 only after this gate passes.
- Do not modify `Current batch/ui_components.md` as part of plan execution; it is a separate work-in-progress audit artifact. The
  P6-B2 plan above is the authoritative contract for implementation and verification.

---

## P6-B3 — Input system, accelerators & gestures

- **Status:** IN_PROGRESS (opened 2026-12-23) — pure input layer, app bindings and probe routing through the
  registry complete; winit event-loop hookup and shell-level injected E2E **promoted to P6-B4 T6.4.6** to remove
  the B3/B4 boundary ambiguity (see "Placeholder & deferral rules").
- **Depends on:** P6-B2, P2-B5
- **Source map:** all `<KeyboardAccelerator>` declarations in `Screenbox/Pages/*.xaml` and
  `Screenbox/Controls/*.xaml` (81 elements; full table below; `rg -n '<KeyboardAccelerator' Screenbox`),
  `Screenbox/Helpers/KeyboardAcceleratorHelper.cs` (OemPlus/Comma/Minus/Period VirtualKey constants 0xBB/0xBC/0xBD/0xBE,
  modifier/key display names), `Screenbox/Extensions/AcceleratorService.cs` (tooltip formatting), `Screenbox/Commands/*`
  (`OpenUrlCommand` and menu command wiring), `Screenbox/Pages/MainPage.xaml(.cs)` (shell accelerators, Back/BackRequested,
  drag-drop, focus search, gamepad), `MainPageViewModel.HandleGamepadKey/OnDrop`,
  `Screenbox/Pages/PlayerPage.xaml(.cs)` (`Grid.KeyboardAccelerators`, `LayoutRoot_OnPreviewKeyDown/Up`,
  `EscapeKeyboardAccelerator`, `VideoView_OnDoubleTapped`), `Screenbox/Controls/PlayerControls.xaml(.cs)`
  (transport/menu/visibility accelerators and handlers), `PlayerControlsViewModel.HandlePlaybackStateToggleKey/
  HandleTrackNavigationKey/HandleSubtitleToggleKey`, `PlayerPageViewModel.Handle*` (volume/seek/percent/rate/
  frame-step/resize/hold), `PlayerElement.xaml(.cs)` + `PlayerElementViewModel` (click, double-click, wheel, swipe,
  slide, hold), `VolumeViewModel.HandleMuteToggleKey`, `VolumeControl.xaml(.cs)`, `SeekBar.xaml(.cs)` +
  `SeekBarViewModel.OnSeekBarPointerWheelChanged`, `TouchpadHelper.cs` + `TouchpadHelperTests.cs`,
  `Screenbox.Core/Contexts/Settings/PlayerSettingsContext.cs` (gesture settings/defaults),
  `PlayQueueControl.xaml(.cs)`, `SelectionBarControl.xaml`, `HomePage.xaml.cs`, `PlaylistsPage.xaml`,
  `MediaMenuFlyout.xaml(.cs)`, `KeyboardResources.resw` (en-US hotkey names/access keys) and `Resources.resw`
  (tooltip labels). Upstream ref `e267e222`.

### Tasks
1. **T6.3.1 Accelerator registry** — create `scripts/extract-accelerators.py` that parses every `<KeyboardAccelerator>`
   (including nested menu resources and code-behind enablement), cross-check against `context/ui-design.md` and the
   complete table below; represent each as `{id, scope (Global/Shell/Player/List/Dialog), modifiers, key, handler
   id/action, enabled condition, repeat policy, label i18n key, optional display string}`. Scopes stack
   `dialog > popup/menu > player > page > shell > global`; focused text input handles character input and its own
   editing shortcuts; Ctrl/Alt/function accelerators still fire from text inputs unless captured by an open
   dialog/menu or IME composition; bare keys (Space, arrows, J/L/M/etc.) never fire while a text input/menu owns
   keyboard. All action IDs must be typed `InputAction` values; nothing dispatched by string matching.
2. **T6.3.2 Action dispatch** — map registry entries to typed commands dispatched to active target
   (`PlayerPageViewModel`/`PlayerControlsViewModel`/`VolumeViewModel`/`SeekBarViewModel`/`PlayQueue`/current page/
   app window) with exact modifiers and enabled conditions in the table. Repeat policy: volume, seek, percent jump,
   window-resize +/- and slider/combo arrows may repeat on OS key-repeat; play/pause, frame-step, toggles
   (shuffle/repeat/subtitle/mute/fullscreen/PiP), menu items and modal dialogs fire once per distinct press (ignore
   auto-repeat). Play/pause hold semantics: Space/GamepadX preview keydown starts a 500 ms debounce if
   `GesturePressAndHold` and playing; keyup before hold elapsed toggles play/pause exactly once; if hold started,
   set rate to 2.0 (or 4.0 when current rate ≥ 2.0), show RateUp OSD for the hold, restore original rate and show
   RateDown OSD on release; P/K accelerators toggle immediately with badge; no double-fire from preview + accelerator.
   Windows-only constants are mapped to Linux keysyms (OEM `=`/`+` 0xBB, `,`/`<` 0xBC, `-`/`_` 0xBD, `.`/`>` 0xBE,
   NumPad0–9, PageUp/PageDown, Home/End, F11); numpad vs top-row keys distinguished; keyboard layout uses physical
   keycodes so `,`/`.`/`+`/`-` match Windows OEM keys regardless of layout (document Linux mapping in
   `context/ui-design.md`).
3. **T6.3.3 Pointer & mouse input** — port exact mouse semantics: list/grid item click/activation, double-click
   player fullscreen (`VideoView_OnDoubleTapped`), right-click/keyboard context request anchored at pointer/item
   (P6-B2 menu contract), mouse wheel scrolling in lists, player wheel vertical/horizontal, volume/seek slider wheel,
   seek bar thumb drag/scrub, titlebar drag/double-click, hover tooltips/cursor hide in player, mouse back button
   (`XButton1`) -> shell GoBack, middle/forward buttons inert (no upstream action), drag-and-drop file/folder/URL
   ingestion with Wayland data-device and X11 XDND via winit (accepted operation Link on shell + caption "Play",
   drop dispatch to focused target/queue/playlist as defined by page contracts). All pointer events use the P0-B4
   input harness; synthetic click/drag/wheel sequences in tests reproduce coordinates and modifiers.
4. **T6.3.4 Touch/touchpad gestures** — port `TouchpadHelper.IsTouchpadDelta` exactly (120 wheel detent, 300 ms
   after last granular delta; granular = |delta| < 120 or delta % 120 != 0; delta 0 -> false; thread-local timer,
   `Reset()`), including direction inversion per surface (player wheel/volume slider/seek bar invert touchpad vs
   mouse direction as upstream; seek bar modifiers Ctrl=10 s, Shift=2 s, default 5 s). Port
   `PlayerElementViewModel` gesture state machine: tap debounce 200 ms -> configured `GestureTap` action
   (action change=5); double tap cancels single tap and triggers fullscreen via page handler; swipe threshold
   100 px cumulative (only when perpendicular slide gesture disabled), fixed change=5; slide orientation lock
   threshold 50 px (vertical = volume `-deltaY/scale` per event; horizontal = seek `200 ms * deltaX/scale` per event,
   baseline position at orientation lock); holding gesture: enabled only when `GesturePressAndHold`, not paused,
   effective speed 2.0/4.0, infinite RateUp OSD, restore on Completed/Canceled; P1-B2 timer abstraction; settings
   from `Player/Gesture/*` with desktop defaults (Tap=PlayPause, SwipeUp=IncreaseVolume, SwipeDown=DecreaseVolume,
   SwipeLeft=Rewind, SwipeRight=FastForward, SlideVertical/Horizontal/PressAndHold=true; Xbox defaults None/false
   not used on Linux). Support all 11 `PlaybackActionKind` actions (None/PlayPause/Rewind/FastForward/
   DecreaseVolume/IncreaseVolume/DecreaseRate/IncreaseRate/PreviousTrack/NextTrack/PreviousChapter/NextChapter),
   OSD/status emissions per action. Tests: port `TouchpadHelperTests` + gesture vectors from
   `PlayerElementViewModel` behavior (tap, double-tap, swipe four directions, slide lock/volume/seek, hold
   start/release/cancel/paused/disabled) with synthetic event sequences.
5. **T6.3.5 Input tests** — table-driven registry test covering every row below (modifiers, key, scope, enabled
   condition, action id, label key); precedence/focus tests (dialog > menu > text input > player > page > shell >
   global); injected-input smoke through the real registry on headless X11 (`tests/e2e/runner.py` `input` case:
   Ctrl+E/Ctrl+F/Ctrl+H/Ctrl+U/Alt+Left, typed text blocked from bare-key shortcuts) plus native Wayland marker
   smoke. The full injected-input E2E matrix (all shell/player shortcuts, pointer/wheel/gesture/DnD/gamepad,
   text-input and disabled-condition block cases) is **promoted to P6-B4 T6.4.6**, where the winit event-loop
   hookup and the real shell/window exist.

### Complete upstream accelerator table (81 declarations + code-behind keys)
Unless noted "global/when focused", enabled conditions are evaluated against the current target; scope follows the
owning element's visual scope. `*` = key handled in code-behind/VM, not a XAML element. AccessKey hints are listed
in parentheses. Upstream declaration refs are exact `file:line` at `e267e222`.

**Shell / global (`MainPage`)**
- `Ctrl+E` — toggle NavigationView pane (`NavigationViewEx.PaneToggleButtonKeyboardAccelerators`, `MainPage.xaml:97-99`).
- `Ctrl+F` — focus pane search / AutoSuggestBox (`PaneSearchButtonKeyboardAccelerators`, `:100-102`; mirrored on
  `AutoSuggestBox.KeyboardAccelerators` `:219-224`; both dispatch once; focus search; AccessKey `NF`).
- `Ctrl+H` Home (`:110-112`, AccessKey `NH`), `Ctrl+U` Music (`:121-123`, `NM`), `Ctrl+D` Videos (`:134-136`, `NV`),
  `Ctrl+N` Network (`:145-147`, `NN`), `Ctrl+Q` Play Queue (`:162-164`, `NQ`), `Ctrl+P` Playlists (`:175-177`,
  `NP`), `Ctrl+G` Settings (`:196-198`, `NS`) — invoke matching nav item; ignored if already selected route
  (`NavView_Navigate` duplicate check); closes player via `NavigateContent`; disabled/hidden when a graph modal/menu
  owns keyboard. Menu item gamepad/access keys live in P6-B4.
- `Alt+Left` — back (`CoreDispatcher_AcceleratorKeyActivated`, `MainPage.xaml.cs:208-222`); `XButton1` mouse back
  (`:239-246`); `NavigationView.BackRequested`/back button; `Escape` is not a global shell key; `Tab/Shift+Tab`
  follow focus order; AccessKeys (`NH/NM/NV/NN/NQ/NP/NS`, `NE` pane toggle, `NF` search, `NB` back/close) open
  key-tip mode on Alt.

**Player page (`PlayerPage` Grid.KeyboardAccelerators, scope: player visible unless noted; `IsEnabled` shown)**
- Volume: `=`/`+` (OemPlus 0xBB or Add) / `-`/`_` (OemMinus 0xBD or Subtract) ±5 (any visibility with media);
  `Up`/`Down` ±5 only `PlayerVisibility == Visible`; sends change + Volume OSD badge (`PlayerPage.xaml:123-128`,
  `PlayerPageViewModel.cs:446-465`; repeat allowed).
- Seek: `Left`/`Right` (visible) and `Ctrl+Left/Right` (2×), `Shift+Left/Right` (0.2×); `J`/`L` (any visibility)
  ±RewindStep/FastForwardStep seconds (settings default 5 s; `Ctrl` 2×, `Shift` 0.2×; other modifier combinations
  ignored) -> seek with position status; repeat allowed (`:130-149`, `:488-525`).
- Frame step: `.`/`,` (OemPeriod/OemComma) — only visible + `CanSeek` + playback **Paused**; `StepForwardOneFrame`/
  `StepBackwardOneFrame`; no OSD; repeat ignored (`:151-152`, `:623-643`).
- Playback rate: `Shift+.`/`Shift+,` ±0.25×, clamp 0.25–4.0, only visible, RateUp/RateDown OSD badge with new rate
  (`:154-160`, `:582-619`); repeat allowed per key-repeat tick.
- Window resize: `Ctrl+=`/`Ctrl+-` grow/shrink current window by 10% of current size preserving aspect (step =
  `min(round(w*0.1)/w, round(h*0.1)/h)`), `Number1` 50% of video, `Number2` 100% of video, `Number3` 150% of
  video, `Number4` fill work area (fit max work area minus 16 px each side, preserve aspect); only when media
  present; no-op in compact/fullscreen (`WindowService.ResizeWindow`); OSD `Scale` message with value; repeat
  allowed (`:163-174`, `:658-690`, `:860-895`). Window size method: `WindowService.ResizeWindow` uses video/current
  desired size & scalar, clamps width to max, derives height from aspect ratio; scalar 0 fits work-area max minus
  16 px; returns actual scalar or -1 on failure.
- Seek percent: `Numpad0`–`Numpad9` = 0%,10%,…,90% of natural duration (extra label `"N%"`), `Home` = 0, `End` =
  natural duration; only visible + media; position OSD; top-row digits are not seek percent (`:176-187`, `:531-580`).
- `Escape` — enabled only when player visible; Compact or FullScreen -> `GoBack()` exits to Default; Default ->
  `TryHideControls()` (no-op if controls already hidden or hold/drag/menu open) (`:189-192`, `PlayerPage.xaml.cs:538-551`,
  `PlayerPageViewModel.cs:759-795`).
- Player overlay buttons: `I` on `RestorePlayerButton` (collapse/mini restore; AccessKey `I`, visible only when
  player in minimal/restore state) and `I` on `MinimizePlayerButton` (fullscreen/minimize button; AccessKey `B`
  upstream, visible only in that state) — button click commands; no repeat (`PlayerPage.xaml:383-386,527-530`).
- `Space`/`GamepadX` — preview keydown/keyup hold behavior above; also declared as PlayerControls transport
  accelerator but page preview handles when visible (`PlayerPage.xaml.cs:471-492`).

**Player controls (`PlayerControls`, active in player page; disabled when `IsEnabled=false`/no active item as noted)**
- Transport: `P`, `K`, `Space` play/pause (buttons have `Invoked=PlayPauseKeyboardAccelerator_OnInvoked`; requires
  active item; `P`/`K` immediate toggle with badge, Space hold behavior above; repeat ignored) (`PlayerControls.xaml:369-371`,
  `PlayerControls.xaml.cs:108-113`, `PlayerControlsViewModel.cs:181-189`).
- Previous/Next: `Shift+P`/`PageUp` previous, `Shift+N`/`PageDown` next; requires active item+media; if focused
  element is a `SelectorItem` (list item) and key is PageUp/PageDown the handler returns unhandled (page/list
  scroll wins); sends TrackNavigation + OSD badge (`:387-409`, `PlayerControls.xaml.cs:115-125`,
  `PlayerControlsViewModel.cs:201-221`); repeat allowed? one navigation per key press (ignore auto-repeat to avoid
  skipping many tracks; upstream handler fires per invocation).
- Subtitles: `C` (no modifier: toggle only when exactly one subtitle track, otherwise ignored/unhandled),
  `Ctrl+C` cycle forward through subtitle tracks/Off, `Ctrl+Shift+C` cycle backward (Off -> last -> …); no tracks =
  ignore; sends Subtitle/SubtitleOff OSD message (`:562-567`, `PlayerControls.xaml.cs:127-135`,
  `PlayerControlsViewModel.cs:233-263`); repeat ignored.
- Volume/mute: `M` on `VolumeControl` toggle (and `VolumeButton` when collapsed) toggles `IsMute`, OSD badge
  Mute/Volume; VolumeViewModel clamps 0..MaxVolume, unmutes when value > 0, persists `PlaybackSettingsContext.Volume`
  (`VolumeControl.xaml:59`, `PlayerControls.xaml:511`, `VolumeViewModel.cs:99-121`); repeat ignored.
- Shuffle/Repeat toggles: `Ctrl+S` Shuffle, `Ctrl+R` Repeat (three-state Off/All/One via ToggleButton
  `IsThreeState`, `PlayQueue.ShuffleMode/RepeatMode`; disabled when `IsEnabled=false`/no active item) (`:532,548`);
  repeat ignored.
- Audio & Captions flyout button: `C`/`Ctrl+C`/`Ctrl+Shift+C` accelerators (same handler as above; button opens
  `CompositeTrackPicker` flyout; only one dispatch per press because button/flyout scope) (`:562-567`).
- Compact overlay: `Ctrl+M` on `CompactOverlayButton` (desktop only; always enabled when button present) +
  menu-item mirror `Ctrl+M` (`CompactOverlayMenuItemKeyboardAccelerator`, IsEnabled=False until More flyout opens);
  toggles compact layout (`:599`, `:290-294`, `:654-657`); dedupe to one command.
- Fullscreen: `F` and `F11` on `FullscreenButton` (desktop only) + menu-item mirrors (`FullscreenMenuItem*`, enabled
  while More flyout open); toggles fullscreen (`:617-618`, `:306-312`, `:654-655`); dedupe to one command. `F` is
  **not** handled while a text input/seek edit field has focus or a modal dialog is open.
- More menu items (`PlayerControls` context menu resources, active while menu open): `Ctrl+O` Open files
  (`:76`), `Ctrl+I` Properties (`:110`), `Shift+S` Save current frame (desktop only, `:191`), `Ctrl+K` Cast
  (`:203`, `OnClick` opens cast flyout if `IsCastButtonEnabled`), `Ctrl+M` compact overlay, `F`/`F11` fullscreen
  (`:290,306,310`); menu item accelerator labels shown right-aligned; disabled/menus per item visibility rules
  (P7-B11/B12).
- Media menu (`MediaMenuFlyout`): `F3` Open in File Explorer — enabled only while a MediaMenuFlyout is loaded/open
  and target has file location (`MediaMenuFlyout.xaml:69-73`, `.xaml.cs:195-207,248`); no repeat.
- Selection controls: `Delete` in `SelectionBarControl` (enabled when remove visible, removes selection);
  `Delete` on PlaylistsPage delete menu item (while menu open) and additional selection-bar Delete button; `Escape`
  on SelectionBar clear button (clears selection); HomePage/PlaylistsPage/PlayQueueControl `Ctrl+A` (only when
  target list has items; enters selection mode + toggles select-all through `SelectDeselectAllCommand`) (`HomePage.xaml:200`,
  `PlaylistsPage.xaml:193`, `PlayQueueControl.xaml:244`, `SelectionBarControl.xaml:44,110`).

**Code-behind / non-XAML key handlers**
- Gamepad on shell (`MainPageViewModel.HandleGamepadKey`, `MainPage.xaml.cs:80-88`): only when queue non-empty:
  RightThumbstickLeft/LeftShoulder rewind step; RightThumbstickRight/RightShoulder fast-forward step; LeftTrigger
  when PlayerVisible rewind step ×4; RightTrigger when PlayerVisible fast-forward ×4; RightThumbstickUp/Down volume
  ±2 with OSD; GamepadX toggle play/pause; GamepadView when PlayerVisible or NavigationView expanded toggles player
  visibility; unknown keys pass through.
- Player page gamepad (`PlayerPage.xaml.cs:73-101`): visible only; GamepadY (unless Compact mode) shows controls +
  opens PlayQueue flyout at PlayQueueButton (BottomEdgeAlignedLeft mirrored); GamepadMenu opens context flyout at
  PlayerControls (TopEdgeAlignedRight mirrored); GamepadB hides controls when default mode & controls shown.
- Titlebar/dialog keys: Enter default button, Esc close/cancel, Tab trap in ContentDialog (P6-B2); titlebar double-click
  max/restore, Alt+Space system menu if compositor supports.
- Mouse/keyboard focus: Tab/Shift-Tab through interactive controls; text input editing keys handled by TextBox;
  Up/Down/Home/End/PageUp/PageDown/Enter/Space inside lists/combos/sliders follow P6-B2 contracts.

### Pointer, touch and drag-drop contract
- **Tap/click**: press captures pointer; release inside same target triggers activation; double-click on VideoView
  toggles fullscreen; double-click on titlebar toggles maximize; click on player surface when controls visible and
  `GestureTap == None` hides controls; when controls hidden shows controls and restarts auto-hide delay; when
  `GestureTap != None` single click is debounced 200 ms and dispatches configured action instead (PlayerElement
  contract; page uses `OnClick`/`OnPlayerClick` exactly as upstream). `PointerCanceled` releases capture/gesture
  cleanly; context menu requests do not synthesize taps.
- **Hover/cursor**: mouse move shows controls (unless visibility override), restarts `ControlsHideDelay`
  (default 3 s; 0? clamp per Settings P7-B9), hides cursor when controls hide via WindowService; leaving window
  does not hide controls immediately; tooltips per P6-B2; trackpad/wheel scroll handled per target.
- **Wheel**: player vertical wheel volume ±2 per event (touchpad direction inverted); player horizontal seek
  `-(delta/12)` seconds with min magnitude 0.5 s (touchpad higher precision), debounced 1 s baseline, sends
  TimeChangeOverride(true) and position status; volume slider wheel ±5 (touchpad inverted); seek bar wheel ±5 s
  default, Ctrl ±10 s, Shift ±2 s (touchpad inverted), debounced seek + signed-time OSD; lists scroll normally; no
  Ctrl+wheel zoom anywhere upstream.
- **Touch/touchpad gestures**: exact `TouchpadHelper` heuristics above; tap/swipe/slide/hold thresholds and actions
  above; pointer device type only affects hold suppression of next click (touch/pen holding does not suppress tap);
  second tap within 200 ms cancels tap action (double-tap fullscreen on VideoView handled separately); gesture
  settings read live from P3-B3 context; disabled gesture consumes nothing; all gestures no-op when player not
  visible/disabled.
- **Drag & drop**: shell NavigationView accepts file/folder/URI drops (`AllowDrop=True`, DragOver sets Link +
  caption `Play`; Drop -> `DragDropMessage`); PlayerPage root DragOver/Drop and PlayerPageViewModel.OnDropAsync:
  a single dropped supported subtitle file adds external subtitle to current playback and shows Success
  `SubtitleAdded` notification (filename); otherwise PlayFilesAsync with `GeneralSettings.EnqueueAllFilesInFolder`
  or WebLink -> play URI; exceptions show Error `MediaLoadFailed` notification; PlayQueuePage/PlayQueueControl drop
  appends files to queue (`PlayQueueControl.PlaylistListView_OnDrop`), PlaylistDetailsPage drop adds items to the
  playlist (and internal reorder if upstream supports — see P7-B5); drop on unsupported target rejected with no
  change; Wayland/X11 implementations use winit DnD and must not block UI thread.

### Design & label contract (hotkey hints, cursor, gesture feedback)
- **Hotkey display names** come from `KeyboardResources.resw`: modifiers render in Windows order `Ctrl`, `Alt`,
  `Windows`, `Shift` (`VirtualKeyModifiersControl/Menu/Windows/Shift`), joined by `+`; keys use resource names
  (`Esc`, `Space`, `PageUp`, `PageDown`, `Home`, `End`, `Left/Up/Right/Down`, `Delete`, `Num 0`–`Num 9`, literals
  for letters/digits/F-keys/OEM keys as upstream `KeyboardAcceleratorHelper.ToDisplayName`). Tooltips with attached
  `AcceleratorService.ToolTip` render `"{label} ({accelerator})"` using only the **first enabled** accelerator;
  if no keyboard present (Linux always present unless explicitly headless flag) no suffix; Hebrew/RTL embedding is
  not shipped in en-US but formatter keeps the hook. Where upstream sets `KeyboardAcceleratorTextOverride` (Remove
  `Del`, menu items) show that exact text.
- **SelectionBar/CommandBar hotkey hints**: `KeyboardAcceleratorPlacementMode="Hidden"` on SelectionBar CommandBar
  (accelerator only in tooltip/menu), menu items show accelerator text right-aligned; AppBarButton uses
  `KeyboardAcceleratorTextOverride` or ToolTip suffix; never show duplicate hint for mirrored menu item/button.
- **Icons/OSD**: OSD badge glyph mapping is binding for P7-B11 and uses the register: Play E768, Pause E769,
  Rewind/FastForward (OSD) ChevronLeftMed E973 / ChevronRightMed E974, Next E893, Previous E892, Volume via
  GlyphConverter level glyphs E992–E995, Mute E74F, RateUp E628, RateDown E627 (`GlyphConverter.ToOsdBadgeGlyph`,
  `GlyphConverter.cs:187-223`); Play/Pause solid buttons use E768/E769 (or PlaySolid F5B0/PauseSolid E62E where
  upstream uses solid). Shuffle/Repeat/Subtitle/Fullscreen/PiP icons from Icon.xaml/nav register. OSD surfaces,
  animation timers and layout are specified in P7-B11; P6-B3 only emits typed action/OSD messages with badge/value
  and ensures reduced-motion/timer hygiene.
- **Cursor**: player hides cursor only when controls hidden, restores previous cursor on show/exit/close; text
  inputs/combo/sliders use standard pointer/I-beam/resize cursors per target; drag-over shows copy/link cursor per
  accepted operation; no custom cursor assets upstream.
- **Accessibility**: every accelerator has AccessKit shortcut/keyboard hint where API supports it; icon-only buttons
  expose tooltip + AccessKit name; keyboard-only parity for pointer/fullscreen/volume/seek/menus; focus visible;
  screen-reader announcement of OSD via status/alert role? P7-B11 defines live region; P6-B3 ensures no trap/steal
  from focused text inputs.

### Placeholder & deferral rules
- **Now (P6-B3):** registry/action dispatch/pointer/wheel/gesture/DnD/hotkey formatting are complete and tested
  with deterministic action targets. Shell navigation/player action handlers that physically live in page widgets
  (e.g. fullscreen mode switch, OSD rendering, cast flyout, frame capture, properties dialog, current page list
  actions) are wired through the typed `InputAction`/message interface; in P6-B3 they may be exercised with test
  targets but must not be faked in the app path.
- **Promoted to P6-B4 (T6.4.6, 2026-12-23):** winit event-loop hookup (`eframe::App::raw_input_hook`/
  `output_hook` or an equivalent egui event adapter) feeding `screenbox-ui::input` + `InputBindings` — raw physical
  keycodes (`KeyCode::from_evdev`/winit `KeyCode` for exact OEM `=`/`,`/`-`/`.` and numpad identity), pointer
  buttons (incl. `XButton1`/`Extra1` back), wheel with the touchpad heuristic, DnD `hovered_files`/`dropped_files`,
  gamepad events — and all shell-level injected-input E2E on headless X11 + native Wayland. P6-B3 delivers the pure
  registry/dispatch/pointer/gesture/DnD layer, the app bindings, the probe routed through the registry (no ad-hoc
  shortcuts), and smoke proof of that wiring; the winit hookup and full E2E need the real window/shell built in
  P6-B4 and are never faked in the app path.
- **Later wiring (explicit):** fullscreen/PiP/mini window mode actions execute in P6-B4; player transport/seek/
  volume/rate/chapter/OSD actions execute against real playback state in P7-B10/B11; media menu/properties/capture/
  cast actions in P7-B12/P8-B4; page-specific Ctrl+A/Delete/context actions in P7-B3/B5/B8; search suggestion/result
  actions in P7-B6. No page may introduce a shortcut outside this registry without updating the registry fixture,
  the table in `context/ui-design.md`, and the accelerator diff test.
- **Non-goals:** Windows-specific behavior that has no Linux meaning (GamepadView on Xbox hardware, `XButton2`
  forward, touchscreen pen barrel button) is not emulated; all gamepad keys above are still mapped for Linux
  controllers via gilrs/SDL/winit if a controller is present and tested via injected events with documented mapping.
  Gesture actions remain configurable/disable-able as upstream; no gesture is a debug-only stub.

### Upstream reference method
Run from `/home/zain/Projects/screenbox`:
1. `python3` XML/rg scan of every `<KeyboardAccelerator>` (all 81; keep script output in
   `context/ui-design.md` or `scripts/extract-accelerators.py` fixture) with owning element path/x:Name/handler;
   cross-check the table above against `MainPage.xaml`, `PlayerPage.xaml`, `PlayerControls.xaml`,
   `VolumeControl.xaml`, `SelectionBarControl.xaml`, `HomePage.xaml`, `PlaylistsPage.xaml`, `PlayQueueControl.xaml`,
   `MediaMenuFlyout.xaml`.
2. Read handler bodies and constants: `KeyboardAcceleratorHelper.cs` (OEM VK constants 21-48, `ToDisplayName`
   69-230, modifier order), `AcceleratorService.cs` (tooltip suffix 60-100), `MainPage.xaml.cs` (back/gamepad/DnD
   80-88, 208-247, 280-456), `PlayerPage.xaml.cs` (471-551), `PlayerPageViewModel.cs` (381-700, 720-930),
   `PlayerControlsViewModel.cs` (181-263), `PlayerElementViewModel.cs` (229-470), `TouchpadHelper.cs`,
   `TouchpadHelperTests.cs`, `PlayerSettingsContext.cs` (gesture defaults 88-137), `VolumeViewModel.cs` (99-121),
   `SeekBarViewModel.cs` (182-245), `VolumeControl.xaml.cs` (72-99), `PlayerControls.xaml.cs` (108-142),
   `MediaMenuFlyout.xaml.cs` (180-260), `PlayQueueControl.xaml.cs` (70-100), `HomePage.xaml.cs`,
   `PlaylistsPage.xaml.cs`.
3. Use `graphify explain "PlayerPageViewModel"`, `graphify explain "PlayerControlsViewModel"`,
   `graphify explain "TouchpadHelper"`, `graphify query "keyboard accelerator player gesture" --budget 200` to
   locate related nodes (`graphify-out/graph.json` `source_file/source_location`), then verify line numbers via
   `rg -n`.
4. Copy exact label/access-key strings from `KeyboardResources.resw`/`Resources.resw` with a Python XML query; do
   not transcribe translated values from memory. For platform key mapping, record Linux keysym/keycode table in
   `context/ui-design.md` and test against synthetic events in P0-B4 harness.
5. Gesture vectors: derive from `PlayerElementViewModel` thresholds/formulas and add `TouchpadHelperTests` fixtures;
   include direction inversion cases for touchpad vs mouse.

### Rust deliverables
- `crates/screenbox-ui/src/input/{mod,keyboard,accelerators,pointer,gestures,actions}.rs`,
  `crates/screenbox-app/src/input_bindings.rs`, `scripts/extract-accelerators.py`, accelerator registry fixture,
  gesture/pointer unit tests, input integration tests under `crates/screenbox-app/tests/`.

### Verification gate
- Accelerator fixture diff test passes against the extracted upstream table (all 81 declarations + code-behind keys;
  any intentional platform deviation listed in `context/ui-design.md` with reason); for every entry, action id,
  enabled condition, modifiers, scope, repeat policy and label key are asserted; precedence/focus tests pass
  (dialog > menu > text input > player > page > shell > global; no bare key while text input/menu owns keyboard;
  Ctrl/Alt shell shortcuts survive except captured globals; play/pause double-fire test).
- Gesture vectors match upstream thresholds/defaults/formulas; touchpad heuristic tests + mouse/touch direction
  inversion cases pass; pointer tests cover click/double-click, right-click/context keyboard, wheel per surface,
  slider/seek drag, cursor hide/restore, mouse-back, inert middle/forward; DnD drop paths for shell, player subtitle
  vs media, queue, playlist and rejection cases pass on X11 and Wayland (or documented hook).
- Injected-input smoke in P6-B3 (`tests/e2e/runner.py` `input` case + native Wayland marker run) proves real
  injected keys reach the app through `InputBindings`/the registry: Ctrl+E toggles the probe pane, Ctrl+F focuses
  search, Ctrl+H → Home, Ctrl+U → Music, Alt+Left → Back, typed text reaches the focused search box without firing
  bare-key accelerators, and Ctrl+Q does **not** quit (upstream Ctrl+Q is NavigateQueue; the harness closes the
  window with `WM_DELETE_WINDOW` instead of an out-of-registry shortcut). Hotkey tooltip strings match
  `AcceleratorService` formatting and en-US keys; OSD badge glyph/value mapping verified against `GlyphConverter`.
- **Promoted to P6-B4 T6.4.6 gate (injected-input E2E matrix):** shell Ctrl+E/Ctrl+F/nav shortcuts, Back
  Alt+Left/XButton1, player P/K/Space hold, seek ±/Ctrl/Shift + J/L, volume/Esc, fullscreen F/F11, PiP Ctrl+M, mute
  M, shuffle Ctrl+S/repeat Ctrl+R, subtitle C/Ctrl+C/Ctrl+Shift+C, selection Ctrl+A/Delete/Escape, player
  wheel/swipe/slide/hold; no shortcut fires in a text input except allowed globals; disabled conditions block action
  and emit no OSD; auto-repeat policy asserted; DnD drop paths pass on X11 + Wayland (or documented hook); all
  inputs work on headless Xwayland and native Wayland. These need the real shell/player and the winit hookup.

### Handoff & context updates
- `context/ui-design.md`: full accelerator table (scope + keys + action + enabled condition + repeat + i18n label),
  Linux key mapping, gesture→action mapping table with thresholds/defaults, pointer/DnD behavior, hotkey display and
  cursor rules.
- `context/batch-log.md`: P6-B3 entry; `handoff/CURRENT.md`: promote P6-B4 only after gate passes.

---

## P6-B4 — Navigation shell, page stack & window modes

- **Depends on:** P6-B2, P6-B3
- **Source map:** `Screenbox/Pages/MainPage.xaml` (456 lines) + `MainPage.xaml.cs` (456), `Screenbox.Core/ViewModels/MainPageViewModel.cs`
  (340), `Screenbox.Core/Services/{NavigationService,IWindowService,WindowService}.cs`,
  `Screenbox.Core/Contexts/WindowContext.cs`, `Screenbox.Core/Enums/WindowViewMode.cs`,
  `Screenbox.Core/Common/NavigationMetadata.cs`, `Screenbox.Core/Common/ServiceHelpers.cs`,
  `Screenbox/App.xaml.cs` (DI/page map/startup/activation), `Screenbox.UI/Controls/NavigationViewEx/*`,
  `Screenbox.UI/Controls/TitleBar/*`, `Screenbox/Styles/NavigationView.xaml`, `Screenbox/App.xaml` (`AppTitleBar*`
  margins, `PageHeaderMinHeight`, `ContentPagePadding`, `MediaContentPagePadding`, `TitleMediumTextBlockStyle`),
  `Screenbox/Pages/PlayerPage.xaml` (overlay/window states), `PlayerPageViewModel` (visibility/GoBack/modes),
  `PlayerControlsViewModel.ToggleCompactLayoutAsync/ToggleFullscreen`, `Screenbox/Strings/en-US/KeyboardResources.resw`
  (nav/access keys) and `Resources.resw` (labels/tooltips). P6-B3 input layer to hook up:
  `crates/screenbox-ui/src/input/{actions,keyboard,accelerators,pointer,gestures}.rs`,
  `crates/screenbox-app/src/input_bindings.rs`, `crates/screenbox-ui/tests/fixtures/accelerators.json` (registry
  fixture), `context/ui-design.md` §8 (accelerator/gesture/pointer tables). Upstream ref `e267e222`.

### Tasks
1. **T6.4.1 Window & custom chrome** — create the single winit window on Wayland + X11 with app identity/icon from
   upstream assets; default 1280×720 centered (platform choice; upstream sets no explicit size) and **no app-enforced
   minimum size** (upstream `SetMinWindowSize` is commented out; only compositor constraints apply — record this
   audit fact and do not invent a 480×270 clamp); custom client-side titlebar (`TitleBar` contract from P6-B2) on
   normal shell with caption buttons, drag region, double-click maximize/restore, Alt+Space system menu where the
   compositor allows, focus-active/inactive titlebar colours, DPI change handling, multi-monitor placement and
   fullscreen on current monitor; `--geometry WxH+X+Y` test hook; window state (size/position/maximized) is **not
   persisted across launches** (upstream has no such setting; in-session bounds are remembered for fullscreen/compact
   restore); single/multi-instance activation hook is exposed for P8-B2. Platform differences (Wayland CSD vs X11)
   recorded in `context/ui-design.md`.
2. **T6.4.2 NavigationView shell** — implement `MainPage` structure from `MainPage.xaml`: root backdrop
   (`BackdropMaterial.ApplyToRootOrPageBackground=True` / Mica-like background in Linux tokens), `TitleBar` overlay
   with app icon/name, `NavigationViewEx` with pane search button, pane toggle, menu items, footer settings item,
   AutoSuggestBox in `NavigationView.AutoSuggestBox`, `NavigationViewEx.Overlay` hosting `PlayerFrame`, content
   grid with padding top 48, `ContentFrame`, `NotificationView` host area (max width 400, right/bottom margin
   10,0,10,16; populated in P7-B1), and `ErrorInfo` critical-error overlay. Bind exact items/order/icons/labels and
   shortcuts; handle item invoke/null parameter/back/display-mode/pane-open state, overlay and light-dismiss; wire
   pane search to real `ISearchService` suggestions and shell navigation/play actions (exact contract below);
   drag/drop hooks from P6-B3; titlebar drag area; custom shell states (`Expanded`, `Compact`, `CompactPaneOverlay`,
   `Minimal`, `Hidden`, critical-error state); mini/restore player state hooks (`PlayerVisible` and player overlay
   placeholder from P7-B10 contract).
3. **T6.4.3 Page stack framework** — `Page`/`ContentFrame` trait with `on_navigate(NavigationMetadata)`,
   `on_back`, `can_go_back`, `go_back`, `navigate_content`, `content_source_page_type`, `frame_content`,
   `navigation_state` snapshot/restore, parameter passing (`NavigationMetadata(RootViewModelType, Parameter)`),
   transient page/VM lifetime (`service AddTransient`; no `NavigationCacheMode` in upstream; nested-frame state
   preserved in-memory in `CommonViewModel.NavigationStates[pageType]` like `MusicPage`), route table with all 22
   VM→page routes + `MainPage`/`PlayerPage` shell routes, duplicate-route suppression, suppressed transitions for
   top-level/nested tab switches (upstream `SuppressNavigationTransitionInfo`), focus restoration on back, and
   deep-link route resolution (`TryGetPageTypeFromParameter` uses `NavigationMetadata.RootViewModelType`). Record
   route table + parameter types in `context/architecture.md`.
4. **T6.4.4 Window modes** — implement `WindowViewMode::{Default, Compact, FullScreen}` through a Linux
   `WindowService` trait matching `IWindowService`: normal (custom titlebar + shell), fullscreen (borderless,
   current monitor, previous bounds remembered, exit restores; `F`/`F11`/GoBack/Escape per P6-B3; if compositor
   exits fullscreen externally reset context to Default), compact overlay/PiP (always-on-top small window: size
   240×240 when audio/no video, else width = 240×video aspect, height 240; toggle exits; fullscreen toggle ignored
   while compact; restore previous bounds/mode on exit; X11 `_NET_WM_STATE_ABOVE`/window level via winit; Wayland
   document compositor limitations and use layer-shell only if available), in-app mini player state
   (`PlayerVisibilityState::{Hidden, Minimal, Visible}`: Visible shows overlay full-window with shell hidden;
   Minimal when queue has items shows mini/restore bar over shell; Hidden when queue empty), audio-only/visualizer
   hooks reserved for P7-B10/B13, `HideCursor`/`ShowCursor` (only hides arrow cursor when hidden; restores),
   `GetMaxWindowSize` (work area minus 16 px on each axis; fallback raw screen pixels/scale minus 48 then 16
   for height), `ResizeWindow` exact algorithm from P6-B3, `TryEnterFullScreen`/`ExitFullScreen`/
   `TryEnterCompactLayoutAsync(Size)`/`TryExitCompactLayoutAsync` semantics.
5. **T6.4.5 Shell placeholder routes & tests** — register a real placeholder page for every route not built until
   P7 (exact placeholder contract below), so every route is navigable and back/focus/parameter tests run now.
   Inspect the shell interactively through the `egui` MCP (attach once; drive items/search/pane/window modes and read
   widget state) where the surface is compatible, keeping screenshots for visual evidence. E2E
   injected-input scenario `shell_navigation`: launch → navigate every sidebar item via click and shortcut →
   check selected item, title/header, focus and back stack → back/forward paths → pane toggle/overlay in
   expanded/compact/minimal widths → search box typing/suggestions/selection/query submit/clear/Escape/overlay
   close → player overlay show/hide/minimal placeholder → window mode transitions in Xvfb and headless Wayland;
   goldens at default/compact/minimal, light/dark, and critical-error state.

6. **T6.4.6 Input backend hookup & injected-input E2E (promoted from P6-B3, 2026-12-23)** — replace the probe's
   egui-event adapter with the real winit event loop (`eframe::App::raw_input_hook`/`output_hook` or an equivalent
   event adapter) feeding `screenbox-ui::input` + `screenbox-app::input_bindings`: physical keycodes via
   `KeyCode::from_evdev`/winit `KeyCode` so OEM `=`/`,`/`-`/`.` and numpad `0..9` keep their exact identity,
   modifiers/repeat, pointer buttons (`XButton1`/`Extra1` → Back; middle/forward inert), wheel with the touchpad
   heuristic and per-surface inversion, DnD `hovered_files`/`dropped_files` target matrix, gamepad events (injected
   when no virtual device exists); text-input/IME ownership from egui focus so bare keys never fire while typing.
   Extend `tests/e2e/runner.py` with the full injected-input matrix and native Wayland marker smoke; close the
   window via `WM_DELETE_WINDOW` (`scripts/input_inject.py close-window`), never an out-of-registry quit shortcut
   (Ctrl+Q is NavigateQueue). No page may add a shortcut outside the P6-B3 registry.

### Behavioral contracts
- **Shell layout & adaptive modes.** Window root shows a transparent `TitleBar` over Mica-like background; normal
  shell content is offset top 48 px. NavigationView pane uses open/expanded width 320 px and compact rail 48 px;
  breakpoints `< 701` minimal, `701–1057` compact, `≥ 1058` expanded (exact MainPage thresholds
  `CompactModeThresholdWidth=701`, `ExpandedModeThresholdWidth=1058`). Display modes:
  - **Expanded**: pane open with icon+label items (320 wide), content shrinks beside it; pane toggle collapses the
    pane (unless disabled by mode) / Ctrl+E; titlebar left margin `AppTitleBarExpandedMargin` 48,0,0,0; content
    border left 1 px, corner radius 0.
  - **Compact**: 48 px icon rail visible; pane closed by default; toggle or Ctrl+E opens the pane as an overlay
    above content (`CompactPaneOverlay` state; light-dismiss scrim over content; selecting an item closes the
    overlay); titlebar margin 72,0,0,0 when closed, 48,0,0,0 when overlay open; pane overlay occupies content column
    only.
  - **Minimal**: pane hidden; toggle/search button opens full-width overlay pane with light-dismiss scrim; titlebar
    margin 100,0,0,0; overlay occupies full window width; selecting item/search suggestion closes overlay; back
    button closes overlay first.
  - Selected item paints 3 pt accent indicator/selected fill; footer settings item always at bottom; separator
    between Network and Play Queue items; tooltips (`AcceleratorService` with first accelerator), AccessKeys
    (`NH/NM/NV/NN/NQ/NP/NS`, pane toggle `NE`, search `NF`, back/close `B`) and key tips placement Right for items;
    focused item scrolls into view; disabled items inaccessible; `NavItems` visibility/enablement bound to state
    (all top-level items present in P6-B4; settings always present).
  - **Hidden (player visible)**: when player `PlayerVisibility == Visible`, shell titlebar collapsed, NavigationView
    content collapsed, overlay z-index raised (2) so PlayerPage fills window; no nav pointer/keyboard hit target;
    shell errors/notifications hidden behind player (upstream behavior); returning player to Minimal/Hidden restores
    shell and titlebar. **Critical error**: when `HasCriticalError`, titlebar uses margin 16,0,0,0 + Standard height,
    NavigationView collapsed, `ErrorInfo` shown with heading/message and GitHub link (`MainPage.xaml:250-289`);
    navigation/shortcuts disabled until resolved; app still exits cleanly.
- **Pane search box (shell wiring; widget in P6-B2).** Placed in the pane header via
  `NavigationView.AutoSuggestBox`; visible in expanded and when pane overlay is open; hidden in compact/minimal when
  pane closed; `.search(false)` (gallery) hides it. `Ctrl+F` and pane-search button/AccessKey `NF` focus it
  (`FocusState.Keyboard`), auto-select? upstream focuses without selecting existing text; pane overlay stays open.
  Placeholder `SearchBoxPlaceholderText`; Find query icon; Accessible name `SearchBoxToolTip`; tooltip includes
  Ctrl+F; initial text empty. Typing (UserInput reason only, all other reasons ignored) calls
  `SearchService.GetSuggestions(text)` synchronously/incrementally and updates the suggestion collection with stable
  order and no flicker/animation for empty results; each suggestion row shows category icon (`GlyphConverter`):
  Song=Audio E8D6, Album=MusicAlbum E93C, Artist=Contact E77B, Video=Movies E8B2, Playlist=Playlist F00A8, plus
  8 px gap text; row AccessKit name = formatted accessible name (`ItemLabelHelper.FormatAccessibleSearchSuggestionName`
  — category + text, see upstream helper); empty results (when text yields no suggestions) shows
  `SearchNoResults(Text)` template only if the suggestion list is open; zero text closes suggestions/clears list.
  Up/Down moves highlight and previews suggestion text in the box **without** changing query source
  (`UpdateTextOnSelect=False`; choose-updates-text via `SuggestionChosen` directly, no TextChanged loop), Enter
  chooses highlighted suggestion; Escape closes suggestion list first and keeps text; second Escape (list closed)
  clears text and keeps focus (verify against WinUI default; document as resolved contract); outside click/focus
  loss closes list; clear button (when non-empty) clears text and suggestions and keeps focus; clicking suggestion
  chooses it. `SuggestionChosen` sets input text to suggestion.Text without triggering new search; `QuerySubmitted`
  with chosen suggestion calls `SelectSuggestion`: media → play (navigate player/play message), album → navigate
  `AlbumDetailsPage`, artist → `ArtistDetailsPage`, playlist → `PlaylistDetailsPage` (placeholder route in P6-B4;
  real page in P7-B4/B5); with raw query trims whitespace and if non-empty calls
  `SearchService.SearchLocalLibrary(trimmed)` and navigates `SearchResultPage` with the result object (placeholder
  page in P6-B4; real in P7-B6); after either path clears `SearchQuery` and suggestions; if pane is open and display
  mode is not Expanded, sets `IsPaneOpen=false` (closes overlay); invalid/whitespace-only submit does nothing and
  clears suggestions. Focus after submit moves to results/page content (list/post-navigation focus restore) unless
  overlay closed (focus returns to toggle/search button). Keyboard shortcuts (Ctrl+H etc.) remain inactive while
  the suggestion list is open/typing? They are text-input global exceptions per P6-B3; no printable key hijack.
- **Selection, back & navigation stack.** Shell item click/Enter invokes navigation; duplicate current page type
  does not push a new back entry or remount content (`NavView_Navigate` type equality check); navigation while
  player visible first collapses player (`MainPage.NavigateContent` sets `PlayerVisible=false`, `PlayerPageViewModel`
  collapses to Minimal/Hidden) then navigates; navigation from service/algorithm also triggers player collapse
  (`OnNavigationServiceNavigated`). Back request order in `TryGoBack`: (1) if pane open and display mode
  Compact/Minimal, close pane; (2) if player visible, `PlayerPageViewModel.GoBack()` (fullscreen/compact exit;
  default -> Minimal if queue has items else Hidden); (3) if current nested page `CanGoBack`, nested `GoBack()`;
  (4) if root `ContentFrame.CanGoBack`, frame GoBack; otherwise unhandled. Back triggers: back button click/Enter,
  `Alt+Left`, mouse `XButton1`, gamepad B via NavigationView close. Selected nav item updates on
  `ContentFrame.Navigated`: matching page tag, else resolve `NavigationMetadata.RootViewModelType` via
  `TryGetPageTypeFromParameter` and select its top-level nav parent (detail/search/folder pages highlight their
  root nav item; if none matched clear selection); settings in FooterMenuItems must select correctly. Back button
  enabled = root `ContentFrame.CanGoBack`; nested page back does not change root nav selection until navigation
  changes. Each frame/page is transient; nested tab pages restore their `ContentFrame.GetNavigationState()` from
  `CommonViewModel.NavigationStates[pageType]` on `on_navigate` and save on `on_navigate_from` (Music/Videos
  contract; placeholders implement this mechanism with test child pages), including selected top tab item
  restoration; module-level state in contexts/services persists.
- **Route table (all 24 pages + shell).** Shell routes: `MainPage` (root frame; parameter `bool playFilesOnStart` for
  file activation), `PlayerPage` (overlay `PlayerFrame`; parameter propagated from MainPage; player states P7-B10).
  Top-level nav tags/routes: `home` → `HomePage`/`HomePageViewModel` (P7-B2); `videos` → `VideosPage`/
  `VideosPageViewModel` (P7-B3), nested top-tab routes `folders` → `FolderViewPage`/`FolderListViewPage`
  (parameters `FolderViewNavigationData`/`StorageItem`; P7-B3) and `all` → `AllVideosPage`/`AllVideosPageViewModel`
  (P7-B3); `music` → `MusicPage`/`MusicPageViewModel` (P7-B4) with nested top-tab routes `songs` → `SongsPage`/
  `SongsPageViewModel`, `albums` → `AlbumsPage`/`AlbumsPageViewModel`, `artists` → `ArtistsPage`/
  `ArtistsPageViewModel` (P7-B4); `network` → `NetworkPage`/`NetworkPageViewModel` (P7-B7); `playlists` →
  `PlaylistsPage`/`PlaylistsPageViewModel` (P7-B5); `queue` → `PlayQueuePage`/`PlayQueuePageViewModel` (P7-B8);
  `settings` → `SettingsPage`/`SettingsPageViewModel` (footer item, P7-B9). Root detail/search routes navigated via
  `NavigationService` and App map: `PlaylistDetailsPage`/`PlaylistDetailsPageViewModel` (P7-B5),
  `AlbumDetailsPage`/`AlbumDetailsPageViewModel`, `ArtistDetailsPage`/`ArtistDetailsPageViewModel` (P7-B4),
  `SearchResultPage`/`SearchResultPageViewModel` + `SongSearchResultPage`/`SongSearchResultPageViewModel`,
  `AlbumSearchResultPage`/..., `ArtistSearchResultPage`/..., `VideoSearchResultPage`/..., `PlaylistSearchResultPage`/
  ... (P7-B6), `FolderViewPage`/`FolderListViewPage` (P7-B3). Parameters: view model instances / `SearchResult` /
  `NavigationMetadata(rootVmType, parameter)` / `FolderListViewNavigationData`; unknown/missing VM mapping navigates
  nowhere and logs; parameter of any placeholder must be safely accepted (no crash) and passed to replacement.
- **Window modes & visibility state machine.** `ViewMode` single source in `WindowContext`; updates broadcast via
  messenger; pages react without direct OS calls. Normal: custom chrome, shell interactive; fullscreen: borderless
  on current monitor, shell still in tree but visually behind player if player visible, previous bounds stored
  in-session; exiting fullscreen restores exact previous windowed bounds/mode; external fullscreen loss resets
  `ViewMode=Default`; compact/PiP: always-on-top small window as size rules above, toggling Ctrl+M/F? (F/F11 no-op
  while compact; `ToggleFullscreen` returns immediately if compact), exits restore previous bounds/mode; Esc/GoBack
  in compact/fullscreen exits mode, not shell; closing window while player active follows app flush behavior
  (P7-B1). `PlayerVisibility` transitions: Hidden↔Minimal↔Visible; player file activation passes `true` to
  MainPage/PlayerPage to start Visible; navigating away collapses visible player to Minimal/Hidden based on queue
  emptiness; `MainPage.PlayerVisible` true only when Visible; restored mini bar placeholder must consume the same
  states (click/restore/Enter -> RestorePlayer; visible shell notification area unaffected). `ResizeWindow` and
  `GetMaxWindowSize` exact algorithms in P6-B3/P6-B4 source anchors; window title `Screenbox`? App title from
  `ManifestResources.AppShortName` in titlebar/Window title (P8-B2 finalizes WM title/app id).
- **Placeholder pages (P6-B4 only).** Every not-yet-built route in the table above renders a real page component
  through the same Page/page-stack framework (not an exception/skip) with: correct route title as page heading
  (from en-US resource key or route name), a centered non-interactive marker (dev/test build visible text
  `Placeholder — <Page> (<P7-Bx>)`; release builds may hide marker behind test flag but must still render an empty
  valid page), no fake controls, no fake data, no crash for any parameter, correct back stack/selection/focus
  landing and AccessKit heading. The search shell still executes for real against `ISearchService` and navigates
  to the placeholder results; notification trigger path is not yet built; window modes/player overlay placeholder
  must still switch states and collapse/restore; no placeholder may remain after the owning P7 batch replaces it.
  Exact replacement owners: Home → P7-B2; Videos/AllVideos/FolderView/FolderListView → P7-B3; Music/Songs/Albums/
  Artists/AlbumDetails/ArtistDetails → P7-B4; Playlists/PlaylistDetails → P7-B5; all 6 Search pages → P7-B6;
  Network → P7-B7; PlayQueue → P7-B8; Settings → P7-B9; PlayerPage overlay → P7-B10; notifications → P7-B1. P7
  batch verification must explicitly test that its placeholder is gone and its real page renders.

### Design & icon contract
- **TitleBar**: 48 px tall (`Tall`) on normal shell, 32 px (`Standard`) on critical-error state; transparent style
  over Mica-like background; app icon `Assets/Square44x44Logo.png` (Viewbox max 16×16) with margin 16,0,16,0; app
  title `ManifestResources.AppShortName` in Caption 12/16 trimmed no-wrap with optical margin trim; drag region
  covers titlebar behind content except interactive controls; caption buttons right-aligned drawn per
  `TitleBar_themeresources.xaml`: hover subtle secondary fill, pressed tertiary, inactive foreground #717171 dark /
  #9B9B9B light, normal #FFFFFF/#191919, 46 px wide per button, visual glyphs minimize/maximize/restore/close
  (standard Fluent window glyphs, verify in golden); drag region cursor default; double-click toggles maximize;
  focus active/inactive state updates foregrounds; titlebar margins per display mode above; `AppTitleBar.RefreshDragRegion`
  refreshes after player/nav changes; title bar never steals keyboard focus (Tab skips caption buttons? upstream
  caption buttons are WinUI chrome; Linux implementation makes them keyboard reachable only through Alt+Tab/window
  manager or include in tab order? contract: caption buttons are pointer-operable and keyboard-focusable in titlebar
  order after header content, AccessKit names Minimize/Maximize/Restore/Close and window role; record any platform
  deviation).
- **Navigation icons/order** (exact `MainPage.xaml:105-197`): Home `Home` (E80F), Music `Audio` (E8D6), Videos
  `MoviesGlyph` (E8B2), Network `MapDrive` (E8CE), separator, Play Queue `PlaylistMusicGlyph` (E93F, RTL mirror
  F006F), Playlists `PlaylistGlyph` (F00A8), footer Settings `AnimatedSettingsVisualSource` with fallback gear
  `Setting` E713 (animated gear optional; fallback exact). Pane toggle icon is WinUI NavigationView hamburger
  (E700), back button E72B, close pane button standard glyph; pane search button 36×36 with 20×20 Find visual
  fallback E721 and accent/hover states from `Styles/NavigationView.xaml:31-74`; item labels in Body 14 / selected
  weight/indicator 3 px accent; AccessKey key-tips on items (`NH` etc.).
- **Pane search visuals**: AutoSuggestBox inside pane header with Find icon, placeholder, suggestion rows category
  icon + text (8 px gap), empty template text only, list surface radius 8/elevation flyout, normal input states,
  focus underline accent, clear button; accessible names and tooltips as above.
- **Shell surfaces/layout**: Mica/acrylic-like background from P6-B1 tokens; content grid border 1 px left only,
  corner 0 (`Styles/NavigationView.xaml:26-29`); page content padding 56 horizontal (media 52) / minimal 16/12;
  page header min height 48; `ContentTranslationDirection="Top"` for content transitions; Reposition animation
  offsets: TitleBar 24 px and PlayerFrame -272 px during Compact↔Expanded transitions (`MainPage.xaml:318-329`),
  label opacity 0→1 over 200 ms (`NavItemTextShowDuration`); pane show/hide implicit animations from
  `NavigationViewEx.cs:74-88,546-570`; top-level nav transitions suppressed per Music/Videos code-behind; reduced
  motion zeroes all.
- **Player overlay shell visual**: Hidden state collapses titlebar/nav content and z-index 2; PlayerPage layout/
  controls/backgrounds are P7-B10; P6-B4 placeholder uses the same overlay bounds, does not paint opaque content
  over shell when Hidden, and displays only a centered/empty page marker when Visible; mini-state placeholder is a
  36/40 px bar region at bottom of content with restore affordance wired to RestorePlayer (no fake now-playing
  controls; minimal placeholder marker text), consumed/replaced by P7-B10. Mini bar must not cover page bottom
  reserve (148 scroll / 142 player reserve tokens).
- **State/critical error design**: `ErrorInfo` centered with emoticon Sad (128 px), message Title 28/36, accent
  progress/illustration path (upstream `MainPage.xaml:250-289`), link to upstream GitHub in accent/link style;
  titlebar changes to Standard 32 with 16 left margin; no nav visible; accessible Alert/Status role.
- **Placeholder visual**: title in `TitleMediumTextBlockStyle` (32 pt from App.xaml:60/110-115) at page top-left
  padding, centered `ContentUnavailableView`/marker in secondary text; no icons beyond route/domain key
  placeholders; distinct light/dark goldens; later batch replaces exact pixels (goldens tagged P6-B4 are superseded,
  not kept as final page goldens).
- **Icons added/verified for shell**: E700 toggle, E72B back/close, E721 search, E713 settings fallback, E80F/E8D6/
  E8B2/E8CE/E93F/F006F/F00A8 nav, standard window caption glyphs (min/max/restore/close — use Fluent icon register
  equivalents; record upstream source/fallback in `context/ui-design.md`), `ErrorInfo` emoji/path illustration and
  GitHub link; all included in P6-B2 icon register and P6-B4 golden screenshots.

### Placeholder & deferral rules
- **Real in P6-B4 (no placeholders):** window creation/chrome/titlebar, NavigationView shell with all items/icons/
  keys/search box real interactions, shell search service suggestions/selection/navigation, back stack/route
  resolution/selection sync, adaptive pane modes/overlay, window modes (normal/fullscreen/compact + mini visibility
  states) with bounds restore, drag-drop hooks, critical-error state, page stack/nested navigation-state
  preservation, shell E2E/goldens.
- **Placeholders allowed only as listed above** (per-route non-interactive pages with marker; exact owning P7
  batch replaces them; they must not fake commands/data). Settings is **not** an inert/absent button: it is a real
  footer nav route to a placeholder page now, with real selection/Ctrl+G/AccessKey and back; its settings controls
  arrive in P7-B9 (theme/language/etc. are not built in P6-B4). Notification area container is present but empty
  until P7-B1; notification queue/levels/auto-dismiss are deferred to P7-B1. Player placeholder only handles
  visibility/overlay/minimize/restore/collapse; real surfaces/controls/OSD/menus arrive P7-B10–B12. Page-specific
  top/nested navigation shells (VideosPage/MusicPage top NavigationView) are specified in P7-B3/B4; in P6-B4 the
  Videos/Music route placeholders need only the route title/Page contract, not fake tabs. Search result pages
  (including category pages/history) deferred to P7-B6; shell search interactions are complete now. `WindowService`
  platform capability gaps on Wayland (always-on-top) must degrade gracefully to Default with log/UI note, not a
  fake success; record matrix in context/ui-design.md.

### Upstream reference method
From `/home/zain/Projects/screenbox` (read-only @ `e267e222`):
1. Shell XAML/CS: `Pages/MainPage.xaml` (titlebar 55-75, NavigationView 76-199, AutoSuggestBox 201-228, overlay/
   content/notification 230-245, ErrorInfo 247-291, visual states 291-456) and `MainPage.xaml.cs` (pages map 48-58,
   navigation/back/display/search/DnD 160-456); `MainPageViewModel.cs` (nav item state 23-107, gamepad 109-166,
   search 174-243, FetchLibraries 245-340).
2. Window/modes: `Screenbox.Core/Services/WindowService.cs` (fullscreen/compact 29-77, max size 79-110, resize
   111-138, cursor 140-153), `IWindowService.cs`, `WindowContext.cs`, `WindowViewMode.cs`; Player mode commands
   `PlayerControlsViewModel.cs:371-401`; `PlayerPageViewModel.cs` GoBack 730-756, visibility/AutoResize 806-895;
   `PlayerPage.xaml` LayoutGroup states 821-993, ContentStates 671-804.
3. Routes/state: `Screenbox/App.xaml.cs` ConfigureServices map 145-190, activation 220-345; `NavigationService.cs`
   Navigate/NavigateChild/NavigateExisting 20-90; `NavigationMetadata.cs`; `MusicPage.xaml.cs` OnNavigatedTo/From
   state snapshot 46-75 and VideosPage.xaml.cs equivalent; `ServiceHelpers.cs` transient VM graph 16-55.
4. NavigationViewEx/TitleBar: `Screenbox.UI/Controls/NavigationViewEx/*` (overlay placement 280-395, pane toggle/
   search/back/close 396-520, animations 524-570; props 12-330), `Screenbox.UI/Controls/TitleBar/*` (template
   1-181, resources 1-88, code-behind 1-432), `Styles/NavigationView.xaml` entire 105 lines.
5. Labels/icons: `KeyboardResources.resw` (`Navigation*Key`, `TopNavigation*Key`, `MenuItem*Key`) and
   `Resources.resw` (`Home`, `MusicLibrary`, `VideoLibrary`, `Network`, `PlayQueue`, `Playlists`, `Settings`,
   `SearchBox*`, `SearchNoResults`, `ItemsSelected`, etc.) via XML query; `GlyphConverter.ToSearchSuggestionGlyph`;
   `ItemLabelHelper.FormatAccessibleSearchSuggestionName`; `SearchService.GetSuggestions/SearchLocalLibrary`.
6. Graph map: `graphify explain "MainPage"`, `graphify explain "NavigationViewEx"`, `graphify explain "WindowService"`,
   `graphify explain "NavigationService"`, `graphify query "MainPage navigation search back stack" --budget 200`;
   verify every referenced line via `rg -n`. Record resolved commands in `context/architecture.md` and batch log.

### Rust deliverables
- `crates/screenbox-ui/src/shell/{mod,navigation,titlebar,page_stack,transitions}.rs`,
  `crates/screenbox-app/src/{window,shell,routes,page_stack,search_binding}.rs`, route table + placeholder pages,
  shell titlebar/window-mode tests, E2E scenario `shell_navigation` and goldens in `tests/golden/p6-b4/`.

### Verification gate
- Shell renders at 1280×720 default, compact (e.g. 800×600), minimal (e.g. 600×360), and 200% scale; breakpoints
  switch at 701/1058; expanded/compact/minimal pane behaviour, overlay light-dismiss, pane toggle/back, selection
  sync (including detail routes/placeholder root mapping, settings footer), titlebar margins/icons/buttons/drag/
  double-click, focus order and AccessKit tree all verified on X11 and Wayland.
- All 24 page routes + MainPage/PlayerPage routes navigable via injected clicks and keyboard shortcuts (plus
  MCP-driven interactive inspection of the shell where compatible, with session evidence recorded); route
  table parameter propagation/unknown route safety; duplicate navigation does not push back entries; nested
  navigation-state snapshot/restore; back request precedence (pane → player → nested → frame) and focus
  restoration pass; placeholder pages show correct title/marker, accept any parameter and are replaced by owning
  P7 batches (tracked in handoff).
- Search box shell E2E: Ctrl+F/access key/pane search button focus; typed text suggestions with category icons/
  accessible names; empty template; Up/Down preview; Enter/choose; suggestion-to-media play vs detail navigation;
  submit trims/navigates results placeholder/clears query/suggestions; Escape/clear/outside-click; overlay closes
  in compact/minimal; no suggestion flicker/empty-list animation; search unaffected by page shortcuts.
- Window modes: fullscreen enter/exit/restore bounds on X11 + Wayland; compact overlay sizing (240×240 audio /
  240×aspect video), always-on-top X11/layer-shell where available, graceful fallback; Esc/GoBack/F/F11/Ctrl+M
  dispatch via P6-B3; external fullscreen loss resets state; cursor hide/show; get-max-size/resize tests satisfy
  exact formulas; player overlay Hidden/Visible/Minimal placeholder states work and navigation-away collapses
  player; critical error state shows ErrorInfo/titlebar changes; `--geometry` hook works; no window-state persistence
  across restart.
- Responsive/interaction/layout visuals reviewed by the user in chat in light/dark for expanded/compact/minimal and
  critical error (no screenshot files/goldens per the 2026-12-23 user rule); shell animations honor reduced motion;
  screen-reader labels/keyboard shortcuts for all shell controls verified.
- Input hookup & E2E (promoted from P6-B3 T6.3.5): real winit events reach the registry through `InputBindings`;
  injected X11 E2E proves shell Ctrl+E/Ctrl+F/nav shortcuts, Back Alt+Left/XButton1, player P/K/Space hold, seek
  ±/Ctrl/Shift + J/L, volume/Esc, fullscreen F/F11, PiP Ctrl+M, mute M, shuffle Ctrl+S/repeat Ctrl+R, subtitle
  C/Ctrl+C/Ctrl+Shift+C, selection Ctrl+A/Delete/Escape, player wheel/swipe/slide/hold; no shortcut fires in a text
  input except allowed globals; disabled conditions block action and emit no OSD; auto-repeat policy asserted; DnD
  drop paths pass on X11 + Wayland (or documented hook); native Wayland smoke markers pass.
- No `Current batch/ui_components.md` edits; handoff/context updated.

### Handoff & context updates
- `context/ui-design.md`: route table, NavigationView item table + icons/keys, breakpoints, titlebar layout/
  caption buttons, search box behaviour, window-mode behavior + platform limitations, placeholder page list with
  owning P7 batch; `context/architecture.md`: Page/ContentFrame trait, navigation service contract, WindowService
  API, nested navigation state; `context/batch-log.md`: P6-B4 entry (commands/evidence); `handoff/phase-06.md`:
  phase complete; `handoff/CURRENT.md`: promote P7-B1 only after gate.

---
