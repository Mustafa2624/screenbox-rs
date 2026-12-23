# Phase U1 — Shell & navigation parity

**Part:** I (compare & fix) · **Status:** PENDING · **Depends on:** U0
**Upstream spec:** `Screenbox/Pages/MainPage.xaml`, `Screenbox.UI/Controls/NavigationViewEx/**`, `TitleBar/**`,
`CommandBarEx/**`, `Screenbox/Styles/{NavigationView,CommandBar,Icon}.xaml`, `Screenbox.Core/ViewModels/ShellViewModel`,
`MainPageViewModel`, `Screenbox/Behaviors/GamepadXYNavigationBehavior.cs`.

**Goal:** the shell is at L6: navigation model, pane modes, titlebar, command bar, page stack, breadcrumb and search
behave exactly as upstream, with the accessibility semantics upstream exposes.

**Exit criteria:** all U1 contracts DONE at L6, zero open audit findings, keyboard-only traversal of the shell passes,
AccessKit tree matches upstream semantics, user accepts the shell.

| Batch | Name | Depends on | Status |
|---|---|---|---|
| U1-B1 | NavigationView | U0 | PENDING |
| U1-B2 | TitleBar & window chrome | U0 | PENDING |
| U1-B3 | CommandBar / CommandBarEx | U0 | PENDING |
| U1-B4 | Page stack, breadcrumb & transitions | U0 | PENDING |
| U1-B5 | Shell search, accelerators & shortcuts | U1-B1, U1-B4 | PENDING |

---

## U1-B1 — NavigationView

- **Upstream:** `Screenbox.UI/Controls/NavigationViewEx/*`, `Screenbox/Styles/NavigationView.xaml`,
  `MainPage.xaml`, `Screenbox/Behaviors/GamepadXYNavigationBehavior.cs`.
- **Rust:** `screenbox-ui::widgets::navigation`, `screenbox-ui::shell::navigation`.
- **Contract:** `C-NAV-NavigationView` (required L6).
- **Scope:** pane display modes (Expanded, Compact, CompactPaneOverlay, Minimal), overlay pane + scrim + light dismiss,
  toggle, menu items (icon/label/tooltip/info badge), selection (single), footer items, settings item, back button,
  search integration, header/content area, display-mode breakpoints (expanded >1057, compact 701–1057, minimal <701),
  gamepad/XY navigation, access keys, automation semantics.

### Tasks

1. **T-U1-B1-1** Verify every `VisualState` group in `NavigationViewEx` styles against the Rust implementation; list gaps in the contract.
2. **T-U1-B1-2** Implement pane modes and transitions: widths, animation, overlay-above-content, scrim, light dismiss.
3. **T-U1-B1-3** Implement item model: icon, label, tooltip, badge, enabled/visible per context, selection, footer, settings.
4. **T-U1-B1-4** Implement back button visibility/enablement and its navigation behaviour.
5. **T-U1-B1-5** Implement keyboard: Tab order, arrows, Home/End, Enter/Space, Escape closes overlay, access keys.
6. **T-U1-B1-6** Implement gamepad navigation and focus return after pane close.
7. **T-U1-B1-7** AccessKit: navigation landmark, item roles/names/selection state, pane expanded state, back button.
8. **T-U1-B1-8** Bind to the real navigation service and MainPageViewModel properties (visible/enabled per context).

### Test matrix

| Level | Required |
|---|---|
| T1 | pane mode reducer, breakpoint selection, selection state, back-stack enablement |
| T2 | invariants: exactly one selected item; overlay closes on dismiss; mode transitions never lose selection |
| T3 | AccessKit roles/names/states; Tab traversal; arrow navigation; Escape; access keys |
| T4 | gallery: open/close pane in each mode, click scrim, keyboard-only pass, gamepad pass |
| T5 | shell navigation service integration with a fake page set |
| T6 | light/dark/high contrast; 100/200 %; expanded/compact/minimal widths |
| T7 | nav item render cost with 30 items (no per-frame allocation regression) |
| T8 | regression per legacy P-005/P-016 items |

### Gate

Contract boxes evidenced; overlay/light-dismiss/keyboard/gamepad verified in the running gallery; auditor finds zero open issues.

---

## U1-B2 — TitleBar & window chrome

- **Upstream:** `Screenbox.UI/Controls/TitleBar/**`, `MainPage.xaml` titlebar region, `Screenbox.App` window setup.
- **Rust:** `screenbox-ui::shell::titlebar`, `screenbox-app::window`.
- **Contract:** `C-SHELL-TitleBar` (L6).
- **Scope:** app icon, title text, **caption button: close only** (Linux deviation `LINUX-SPECIFIC.md` §1: no
  minimize/maximize, tiling compositors own them), drag region vs interactive region, double-click behaviour under
  tiling compositors, no Windows snap layouts, fullscreen/compact/PiP modes, bounds restore on X11 /
  compositor-managed placement on Wayland, cursor visibility in player mode, theme changes.

### Tasks

1. **T-U1-B2-1** Map upstream titlebar element tree to Rust; record every difference.
2. **T-U1-B2-2** Caption button (close only): glyph from the icon register, hover/pressed/disabled states, close action, keyboard & AccessKit role. Exactly one caption button must exist in the tree.
3. **T-U1-B2-3** Drag region and double-click behaviour; no drag from buttons.
4. **T-U1-B2-4** Window modes: normal, maximized, fullscreen, compact, PiP; bounds save/restore on X11 (Wayland:
   compositor-managed placement); transition animations.
5. **T-U1-B2-5** Cursor hide/show in player mode with upstream timing.
6. **T-U1-B2-6** Tests for each mode transition and bounds edge case (multi-monitor, negative coordinates,
   scale-factor change).
7. **T-U1-B2-7 Linux caption policy:** assert the titlebar exposes exactly one caption button (close), that no
   minimize/maximize controls exist, that compositor keybinds still change window state, and that the deviation is
   recorded in `C-SHELL-TitleBar` § deviations and `LINUX-SPECIFIC.md` §10. Drive it under a tiling compositor
   (Hyprland if runnable, otherwise headless wlroots + recorded deferral).
8. **T-U1-B2-8 Wayland constraints:** clients cannot position toplevels, so `--geometry` and bounds restore are
   X11-only and must be documented as ignored under Wayland; negotiate CSD (`xdg-decoration`) and suppress double
   chrome if the compositor forces server-side decorations; use `xdg-activation` for raise/focus. Tests for both paths.

### Test matrix

T1 mode/bounds state; T3 button roles and keyboard; T4 gallery + app window driving; T6 100/200 %, X11/Wayland; T8 regressions.

### Gate

All modes driven and verified; exactly one caption button (close); no off-screen restore; tiling-compositor
behaviour verified or explicitly deferred; auditor sign-off.

---

## U1-B3 — CommandBar / CommandBarEx

- **Upstream:** `Screenbox.UI/Controls/CommandBarEx/**`, `Screenbox/Styles/CommandBar.xaml`, every page that hosts a command bar.
- **Rust:** `screenbox-ui::widgets::command_bar`.
- **Contract:** `C-SHELL-CommandBar` (L6).
- **Scope:** primary commands, secondary/overflow menu with labels ("Show labels" behaviour), icons, app-bar button
  margins, separator, ordering, disabled state, keyboard (Tab/arrows/Enter), focus return after overflow action,
  AccessKit toolbar semantics, dynamic commands per page/selection state.

### Tasks

1. **T-U1-B3-1** Enumerate every upstream command-bar instance and its commands (`file:line`), including selection state variants.
2. **T-U1-B3-2** Implement layout: primary row, overflow button, overflow flyout, labels, separators, margins.
3. **T-U1-B3-3** Implement command model: id, label, icon, tooltip, shortcut, enabled/visible predicate, action.
4. **T-U1-B3-4** Keyboard & focus: traversal, overflow open/close, Escape, focus return to invoker.
5. **T-U1-B3-5** AccessKit: toolbar role, button names, disabled state, overflow menu semantics.
6. **T-U1-B3-6** Test every page command set against upstream (enabled/visible matrix per selection state).

### Test matrix

T1 enabled/visible matrix; T3 roles and keyboard; T4 gallery overflow flow; T5 page-level command sets; T6 widths; T8 P-030.

### Gate

Every upstream command instance covered; overflow focus return verified; auditor sign-off.

---

## U1-B4 — Page stack, breadcrumb & transitions

- **Upstream:** `MainPage.xaml`/`MainPage.xaml.cs` frame navigation, `Screenbox/Pages/**` navigation parameters,
  `muxc:BreadcrumbBar` usages, page transitions in `Screenbox/Styles`/theme resources.
- **Rust:** `screenbox-ui::shell::{page_stack,transitions}`, `screenbox-app::{page_stack,routes}`.
- **Contract:** `C-SHELL-PageStack` (L6), `C-NAV-Breadcrumb` (L6).
- **Scope:** forward navigation, back stack, parameter passing, nested page state snapshot/restore, page transitions
  (entrance/exit, reduced motion), breadcrumb data/behaviour (folder pages), title/header updates, cancel mid-transition.

### Tasks

1. **T-U1-B4-1** Verify upstream navigation call sites and parameters (every `Navigate(typeof(...))`).
2. **T-U1-B4-2** Back stack semantics: push/pop/clear, back button enablement, deep chain.
3. **T-U1-B4-3** Nested state snapshot/restore per page (scroll position, selection, tabs).
4. **T-U1-B4-4** Transitions: durations/easings from theme resources; reduced-motion behaviour.
5. **T-U1-B4-5** Breadcrumb bar: item model, click navigation, overflow, AccessKit.
6. **T-U1-B4-6** Tests for navigation from every entry point (nav item, link, back, command, search result).

### Test matrix

T1 stack reducer; T2 random navigation sequences keep stack invariants; T3 breadcrumb a11y; T4 gallery transitions and back navigation; T5 route table with placeholders; T6 reduced motion; T8 existing regressions.

### Gate

All upstream navigation call sites exercised; state restore verified; auditor sign-off.

---

## U1-B5 — Shell search, accelerators & shortcuts

- **Upstream:** `AutoSuggestBox` in MainPage, `KeyboardAccelerator`s, `GamepadXYNavigationBehavior`, `SystemAccelerator`.
- **Rust:** `screenbox-app::{search_binding, input_bindings}`, `screenbox-ui::input::{accelerators,keyboard}`.
- **Contract:** `C-SHELL-Search` (L6), `C-INPUT-Accelerators` (L6).
- **Scope:** search box in shell (placeholder, query icon, suggestions, submit, clear, Escape), Ctrl+E/Ctrl+F/Ctrl+Q
  and every upstream accelerator, their scopes, conflict resolution, gamepad bindings, mini-player shortcuts.

### Tasks

1. **T-U1-B5-1** Extract every upstream `KeyboardAccelerator`/`AcceleratorKey` with scope and action.
2. **T-U1-B5-2** Implement scope stack (global, page, focused control) and conflict rules.
3. **T-U1-B5-3** Search box behaviour: suggestion list, keyboard, submission, empty state, dismissal.
4. **T-U1-B5-4** Gamepad mapping and focus navigation.
5. **T-U1-B5-5** AccessKit for search (combobox/listbox/option semantics) and shortcut discoverability (tooltips).
6. **T-U1-B5-6** Tests for each accelerator: fires in scope, does not fire outside, does not fire while typing in a text field (unless upstream does).

### Test matrix

T1 accelerator resolution; T3 search a11y and keyboard; T4 every accelerator in the gallery/app; T6 gamepad; T8 P-029/P-016.

### Gate

Every upstream accelerator verified; search accessible; auditor sign-off.

---

## Phase U1 gate

U1-B1..B5 DONE; shell keyboard-only pass; AccessKit shell audit; user acceptance of shell visuals and behaviour;
`context/ui-design.md` § shell updated; P7 shell dependencies satisfied.