# Handoff Ledger — Phase 6: Fluent UI Foundation, Input System & App Shell

Plan: `../plan/phase-06-ui-foundation.md` · Active handoff: `CURRENT.md`

| Batch | Name | Status | Completed |
|---|---|---|---|
| P6-B1 | Design tokens, typography, icons & theme | DONE | 2026-12-20 |
| P6-B2 | Fluent component library (egui/wgpu) | DONE | 2026-12-20 |
| P6-B3 | Input system, accelerators & gestures | PENDING | — |
| P6-B4 | Navigation shell, page stack & window modes | PENDING | — |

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

- **Status:** PENDING · **Plan:** ../plan/phase-06-ui-foundation.md#p6-b3---input-system-accelerators--gestures

### What is being done
Extract the complete upstream accelerator table; implement scoped accelerator registry/dispatch, pointer/mouse/DnD
handling, and touchpad gesture state machine mapped to `PlaybackActionKind` settings.

### How it is being done
Planned tasks T6.3.1–T6.3.5; table diff test against extracted upstream accelerators (document platform diffs);
gesture vector tests from `TouchpadHelperTests`; injected-input smoke for 10+ shortcuts.

### What should be done next
After P6-B2 + P2-B5: implement input modules + bindings, verify table diff + focus precedence + gesture tests, record
full accelerator/gesture tables in `context/ui-design.md`, promote P6-B4.

---

## P6-B4 — Navigation shell, page stack & window modes

- **Status:** PENDING · **Plan:** ../plan/phase-06-ui-foundation.md#p6-b4---navigation-shell-page-stack--window-modes

### What is being done
Implement window creation/custom chrome, NavigationView shell (items/compact breakpoints/title bar area/mini player),
page-stack framework for all 22 routes, and window modes (normal/fullscreen/compact-overlay PiP/mini/audio-only hooks).

### How it is being done
Planned tasks T6.4.1–T6.4.5; placeholder pages; E2E injected navigation across all routes via clicks + shortcuts with
goldens at default/compact widths and light/dark.

### What should be done next
After P6-B2/B3: build shell + routes + mode transitions, verify Wayland/X11 behavior/limitations, run navigation E2E +
goldens, document route/window tables; Phase 6 complete → promote P7-B1.
