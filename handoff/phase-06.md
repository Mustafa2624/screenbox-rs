> **Authority note (2026-12-23):** historical ledger. P6 delivered (acceptance re-verified by `ui_plan` U0–U5);
> P7–P10 are frozen and superseded by `ui_plan/` (see `ui_plan/COVERAGE-MAP.md`). Live status lives in
> `ui_plan/LEDGER.md` and `handoff/CURRENT.md`.

# Handoff Ledger — Phase 6: Fluent UI Foundation, Input System & App Shell

Plan: `../plan/phase-06-ui-foundation.md` · Active handoff: `CURRENT.md`

| Batch | Name | Status | Completed |
|---|---|---|---|
| P6-B1 | Design tokens, typography, icons & theme | DONE | 2026-12-20 |
| P6-B2 | Fluent component library (egui/wgpu) | DONE | 2026-12-20 |
| P6-B3 | Input system, accelerators & gestures | DONE | 2026-12-23 |
| P6-B4 | Navigation shell, page stack & window modes | DONE | 2026-12-23 |

---

## P6-B1 — Design tokens, typography, icons & theme

- **Status:** DONE 2026-12-20 · **Plan:** ../plan/phase-06-ui-foundation.md#p6-b1---design-tokens-typography-icons--theme

### What was done
Fluent token set (`tokens.rs`: palette light/dark/high-contrast, radii, elevation, layout, focus, motion, breakpoints),
type ramp + Inter families (`typography.rs`, `fonts.rs`), the 117-icon enum with a bundled-font cmap gate
(`icons.rs`, `tests/icons_fonts.rs`), the light/dark/system theme engine with the freedesktop portal reader and
watcher (`theme.rs`), DPI/logical-vs-physical primitives (`scale.rs`), the token gallery + JSON snapshot examples and
goldens in `tests/golden/p6-b1/` (light/dark/high-contrast, 100 % and 200 %). Token snapshot lives in
`context/ui-design.md` §1.1 and is diff-tested.

### How it was done
Tasks T6.1.1–T6.1.5 in one batch; `screenbox-ui` stayed free of internal workspace dependencies, so the
`General/Theme` bridge is an app-side test (`crates/screenbox-app/tests/p6_b1_theme.rs`). Verification used the
headless Xwayland harness (`scripts/headless_x.sh`, `screenshot_x11.py`, `input_inject.py`) with injected keys and
clicks; native Wayland was verified from log markers only (no capture protocol, no XTEST).

### What was done next
P6-B2 consumes `ThemeTokens` in the widget library and extends the gallery into the component gallery.

---

## P6-B2 — Fluent component library (egui/wgpu)

- **Status:** DONE 2026-12-20 · **Plan:** ../plan/phase-06-ui-foundation.md#p6-b2---fluent-component-library-eguiwgpu

### What was done
`screenbox-ui::widgets` (12 modules, ~8,300 lines): the shared style layer (token-derived colours/metrics, WinUI
focus-on-press, disabled sense, cached galleys and numeric labels, `AtlasEpoch`), buttons (`Button`/`IconButton`/
`ToggleButton`/`SplitButton`/`RepeatButton`/`HyperlinkButton`), inputs (`TextBox`/`PasswordBox`/`SearchBox`/
`AutoSuggestBox`), selection (`CheckBox`/`RadioButton`/`ToggleSwitch`/`Slider`/`ComboBox`), menus/flyouts/tooltips
(`MenuItem`/`Submenu`/`show_menu`/`menu_button`/`context_menu`/`ToolTip`), `ContentDialog` + `Flyout`, `NavigationView`,
virtualized `ListView`/`GridView`/`GroupedListView`/`SelectionBar`, `ScrollView`, progress/`InfoBar`/`TeachingTip`/
`PersonPicture`/`Image`, and the animation layer. Component gallery `examples/widgets_gallery.rs` (7 pages) with 28
reviewed goldens in `tests/golden/p6-b2/`, plus `examples/widgets_bench.rs` + `scripts/widgets_bench.py` +
`scripts/alloc_probe.c` for the frame-rate/virtualization/allocation gates. `context/ui-design.md` §1.10 holds the
control → widget map, keyboard contracts, accessibility coverage, visual verification and the paint-path allocation
table; `context/performance.md` holds the measurements.

### How it was done
Tasks T6.2.1–T6.2.5 in one batch. Widget builders take `&ThemeTokens` explicitly (no global state) and derive
widget-only tints from the existing palette fields so the diff-tested §1.1 token snapshot is untouched. AccessKit
labels/roles are asserted in `tests/widgets.rs`; keyboard contracts and IME typing are driven through egui's event
queue in the same file. Verification used the headless Xwayland harness (`headless_x.sh`, `screenshot_x11.py`,
`input_inject.py`) for goldens and injected input, and a headless `Context::run_ui` loop with an LD_PRELOAD counting
probe for allocations.

### Evidence
- `cargo test --offline -p screenbox-ui`: **97 passed / 0 failed / 1 ignored** (58 lib + 4 icons/fonts + 3 token
  snapshot + 3 text cache + 29 widgets). Workspace on the final tree: **1322 passed / 0 failed / 4 ignored** (`screenbox-vlc`'s `create_playback_item_plays_and_disposes` skipped — that real-libvlc test hung on this host; the full run before the clippy cleanups was 1323 passed / 0 failed / 4 ignored).
- 28 goldens (7 pages × light/dark × 100 %/200 %) captured and reviewed; three defects found and fixed (checkbox/
  switch description overlap, tooltip on a disabled button, washed-out TextBox text), plus the nested-scroll-area
  squeeze and an empty-badge dot found by scrolling the gallery.
- A follow-up defect pass on the user's gallery report fixed five more, each with a regression test where a test
  could reach it: menus/context menus/ComboBox drop-downs vanishing after ~2 frames (raw `Area` + `Popup::open_id`
  is dropped by egui's end-of-pass cleanup; now `style::popup` → `Popup::show`, `CloseOnClickOutside`), the grouped
  list pinning a sticky header over the real one (pin only once the header is fully past the top edge, and slide it
  up as the next header arrives), TextBox/SearchBox text sitting at the top of the control (`min_size` alone does
  not centre — egui's `TextEdit` widget style is `LEFT_TOP`; needs an explicit `.align(LEFT_CENTER)`), the
  indeterminate `ProgressBar`/`ProgressRing` flickering and repainting forever under reduced motion (`ambient_phase`
  + `drive_ambient` now paint a fixed frame and request no repaint), and `stagger_progress` not re-staggering a
  second reveal. The animation layer is now reachable from the gallery (a "Reveal rows" section on the feedback
  page) and interactive transitions go through `animation::progress`.
- `list` 60.2 fps (0.092 ms p95 `ui()`), `grouped` 61.3, `controls` 77.9; `grid` 44.7 (presentation-bound, not gated).
  Collections allocate ~9.5/frame (the egui `ScrollArea` floor) and are flat across 100 vs 10,000 rows (Δ ≤ 0.06);
  pure pages are 0.00 allocs/frame.
- fmt, clippy `-D warnings`, `check-deps.sh`, `RUSTDOCFLAGS="-D warnings" cargo doc`, `check-generated.py` and
  `scripts/ci.sh` clean.

### What was done next
P6-B3 owns the accelerator registry/dispatch, pointer/DnD handling and the touchpad gesture state machine, routing to
the keyboard contracts the widgets already implement.

---

## P6-B3 — Input system, accelerators & gestures

- **Status:** DONE 2026-12-23 · **Plan:** ../plan/phase-06-ui-foundation.md#p6-b3---input-system-accelerators--gestures

### What was done
`screenbox-ui::input::{actions,keyboard,accelerators,pointer,gestures}`: typed `InputAction`/`InputScope`/
`EnabledCondition`/`RepeatPolicy`/`InputContext`, physical `KeyCode` (evdev/OEM/numpad) + chord/tooltip formatting,
96-entry typed `REGISTRY` mirroring `tests/fixtures/accelerators.json` (80 XAML + 1 commented Space + 16 code-behind),
scoped dispatch (dialog > popup/menu > player > page/list > shell > global; text-input/IME ownership; disabled/repeat),
`PlayPauseHold` 500 ms state machine, pointer/wheel/cursor/DnD decisions, touchpad heuristic + `PlayerGestures`.
`screenbox-app::input_bindings` maps UI action/OSD kinds to core enums and wraps dispatch/hold/gestures; the probe
routes egui key events through the registry (no ad-hoc shortcuts). `scripts/extract-accelerators.py` builds the
fixture; `context/ui-design.md` §8 holds the 96-row table, Linux key map, gesture→action map, pointer/DnD rules and
OSD glyphs.

### How it was done
T6.3.1–T6.3.5 (pure layer + bindings + smoke); fixture-diff registry tests, precedence/focus/disabled/repeat/hold
tests, gesture vectors, app binding tests; probe routed through `InputBindings`; E2E harness closes via
`WM_DELETE_WINDOW` (`input_inject.py close-window`) instead of an out-of-registry quit key.

### What was done next
Winit event-loop hookup and the full injected-input E2E matrix were **promoted to P6-B4 T6.4.6** to remove the
B3/B4 boundary ambiguity. P6-B3 gate passed 2026-12-23 (fmt, clippy, tests, check-deps, check-generated, workspace
check, 8/8 E2E on headless X11, native Wayland marker smoke).

---

## P6-B4 — Navigation shell, page stack & window modes

- **Status:** IN_PROGRESS (opened 2026-12-23) · **Plan:** ../plan/phase-06-ui-foundation.md#p6-b4---navigation-shell-page-stack--window-modes
- **Added scope (promoted from P6-B3, 2026-12-23):** T6.4.6 winit event-loop hookup feeding `InputBindings`, full
  shell/player injected-input E2E matrix on X11 + native Wayland, plus its gate bullet and handoff update.

### What is being done
Implement window creation/custom chrome, NavigationView shell (items/compact breakpoints/title bar area/mini player),
page-stack framework for all 22 routes, and window modes (normal/fullscreen/compact-overlay PiP/mini/audio-only hooks).

### How it is being done
Tasks T6.4.1–T6.4.5 plus promoted T6.4.6 (input backend hookup + injected-input E2E); placeholder pages; E2E
injected navigation across all routes via clicks + shortcuts with goldens at default/compact widths and light/dark.

### What should be done next
After P6-B2/B3: build shell + routes + mode transitions, verify Wayland/X11 behavior/limitations, run navigation E2E +
goldens, document route/window tables; Phase 6 complete → promote P7-B1.

---

## P6-B4 — Navigation shell, page stack & window modes (DONE 2026-12-23)

- **Status:** DONE 2026-12-23 · **Plan:** ../plan/phase-06-ui-foundation.md#p6-b4---navigation-shell-page-stack--window-modes

### What was done
- `screenbox-ui::shell` (`mod`, `navigation`, `titlebar`, `transitions`, `page_stack`): `ShellState`/`shell_state`,
  breakpoints, nav item/icon/access-key/tooltip model, titlebar wrapper, motion constants, generic `PageStack`,
  `StackSnapshot`, `NestedStateStore`; NavigationView gained `.pane_keys(false)`, `.minimal_full_overlay(true)`,
  `.tooltip/.access_key` on `NavItem`, back-button own header row, and `NavigationOutcome.controls` rects;
  `TitleBar` gained `.active(bool)` inactive caption tint; `app_icon` embeds the upstream`Square44x44Logo.png`.
- `screenbox-app`: `window.rs` (`WindowModeController`, exact `get_max_window_size`/`resize_window`/`compact_size`),
  `routes.rs` (24 routes = 22 VM pages + Main/Player, params, titles, owners, nested tabs, selection resolution),
  `page_stack.rs` (`Page` trait, `PlaceholderPage`, `ContentFrame` with nested snapshot/restore and duplicate
  suppression), `search_binding.rs`, `shell.rs` (real shell UI + state machine + markers), `winit_host.rs` (custom
  winit 0.30 + egui-winit 0.38 + egui-wgpu 0.38 host, raw event → registry dispatch, AccessKit, repaint scheduling);
  `probe.rs` retired; `cli`/`e2e`/`manifest` moved into the lib crate; `eframe` moved to dev-dependencies.
- Search: real `screenbox_media::search` suggestions/selection/submit/clear/Escape/empty-template; deterministic
  `SCREENBOX_E2E_SEARCH_FIXTURE` test hook; media choose opens the placeholder player overlay (deferred playback,
  no fake OSD); detail navigation clears selection; submit trims and navigates SearchResult placeholder.
- Window modes: fullscreen F/F11/Escape, compact overlay Ctrl+M (240×240 audio), bounds restore in-session,
  external fullscreen loss reset, compact ignores fullscreen, mini-player Minimal state (40 pt bar + Restore),
  Visible full-window placeholder, navigation collapses player, cursor state, no minimum size, default 1280×720,
  `--geometry` hook, no window-state persistence, Wayland graceful always-on-top fallback.
- Critical error state (titlebar Standard 32/margin 16, ErrorInfo with sad face/message/info/GitHub link, shortcuts
  disabled through dialog context).
- User-reported defects recorded/fixed in `Current batch/P6-B4_Problems.md`: (1) back button no longer pushes the pane toggle —
  back takes the 48 pt leading titlebar slot and the hamburger sits on its own row below; (2) real upstream app
  icon extracted and used in titlebar + window icon (same in light/dark); (3) native Wayland exit segfault fixed by
  dropping egui-winit's `smithay-clipboard` feature (clipboard crash on teardown).
- E2E harness: 17 builtin cases (`shell_navigation`, `shell_compact`, `shell_minimal`, `shell_search`,
  `shell_search_details`, `window_modes`, `input_matrix`, `critical_error`, `dnd_drop`, `input`, `click`, `scroll`,
  `startup`, `idle-memory`, CLI); `input_inject.py` `keydown`/`keyup`; goldens `tests/golden/p6-b4/` via
  `scripts/capture_shell_goldens.sh`.
- Docs: `context/ui-design.md` §9 (routes, nav table/keys, breakpoints/titlebar, search, window modes + platform
  limitations, placeholders/owners, hooks/markers, goldens), `context/architecture.md` P6-B4 section,
  `context/batch-log.md` P6-B4 entry, `context/testing-and-input.md` P6-B4 section, `scripts/README.md`.

### What was done next
Phase 6 is complete; P7-B1 starts the production composition root, real startup/library fetch, notifications and
activation using the P6-B4 shell. Placeholder pages are replaced by their owning P7 batches.


## UI rules

Active UI rules: `ui_plan/PROTOCOL.md` + `ui_plan/contracts/` (see `AGENTS.md`). The legacy P6 summary was removed from the tree on 2026-12-23.
