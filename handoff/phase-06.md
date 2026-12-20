# Handoff Ledger — Phase 6: Fluent UI Foundation, Input System & App Shell

Plan: `../plan/phase-06-ui-foundation.md` · Active handoff: `CURRENT.md`

| Batch | Name | Status | Completed |
|---|---|---|---|
| P6-B1 | Design tokens, typography, icons & theme | DONE | 2026-12-20 |
| P6-B2 | Fluent component library (egui/wgpu) | PENDING | — |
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

- **Status:** PENDING · **Plan:** ../plan/phase-06-ui-foundation.md#p6-b2---fluent-component-library-eguiwgpu

### What is being done
Build the full custom Fluent widget library on the chosen stack: buttons, text/autosuggest/password inputs, toggles,
sliders, combos, NavigationView, menus/flyouts/tooltips, ContentDialog, virtualized list/grid/grouped views, scroll,
progress/InfoBar/notifications, image/PersonPicture, selection bar, animations; AccessKit coverage.

### How it is being done
Planned tasks T6.2.1–T6.2.5: XAML control usage inventory → priority table; widget tests + gallery demo; keyboard/IME/
AccessKit tests via input harness; 10k virtualized rows ≥ 58 fps; zero per-frame allocations in paint path.

### What should be done next
After P6-B1: build components in dependency order (primitives → inputs → overlays → collections → feedback), run
gallery/E2E/alloc tests + goldens, record mapping/deviations in `context/ui-design.md`, promote P6-B3.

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
