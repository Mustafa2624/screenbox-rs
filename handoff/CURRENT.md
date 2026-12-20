# CURRENT HANDOFF — Active Batch

**Updated:** 2026-12-20
**Project:** Screenbox → Linux (Rust) port, workspace `/home/zain/Projects/screenbox-rs`
**Reference source:** `/home/zain/Projects/screenbox` @ `e267e222` (GPL-3.0, read-only)
**Knowledge graph:** `/home/zain/Projects/screenbox/graphify-out/`
**Active batch:** **P6-B2 — Fluent component library (egui/wgpu)**
**Plan:** `plan/phase-06-ui-foundation.md#p6-b2---fluent-component-library-eguiwgpu`
**Previous work:** Phases 0–5 complete. Phase 6 batch 1 (**P6-B1 — design tokens, typography, icons & theme**) is
**DONE** as of 2026-12-20 (see `context/batch-log.md#p6-b1` and `context/ui-design.md` §1). Earlier: P5-B3 `46c1b7a`
(plus the 2026-12-20 `QueueService` playlist fix), P5-B2 `8b1ed4d`, P5-B1 `4208a28`, P4-B6 `1015bb2`, P4-B5 `ebce087`.
**Phase 6 is in progress (batch 2 of 4).**

---

## 1. What is being done

Build the Fluent widget library on top of the P6-B1 design foundation: buttons, text inputs, toggles, sliders, combos,
NavigationView, menus/flyouts/tooltips, ContentDialog, virtualized list/grid/grouped views, scroll, progress/InfoBar/
notifications, image/PersonPicture, selection bar and the animation layer — with AccessKit coverage and no per-frame
allocations in the paint path.

Upstream sources (read-only reference, `e267e222`):

- `Screenbox/Styles/{Button,CommandBar,Flyout,Icon,ItemContainer,NavigationView,Progress}.xaml` (7 files, 2,455 lines)
- `Screenbox.UI/Controls/**` (custom controls plus `*_themeresources.xaml`: `TitleBar`, `SplitButtonEx`,
  `NavigationViewEx`, `ContentUnavailableView`, …)
- `Screenbox/Controls/**` (19 XAML pairs) and `Screenbox/Templates/**` for item/grid templates
- `Screenbox/Dialogs/**`, `Screenbox/Flyouts/**` for overlay composition

## 2. Already in place (do not rewrite)

- **`screenbox-ui` P6-B1 foundation** — use it, do not re-derive it:
  - `tokens.rs`: `Rgba` (WCAG helpers), `PaletteTokens` (light/dark/high-contrast + `with_accent`), `RadiusTokens`,
    `ElevationTokens`, `LayoutTokens`, `FocusTokens`, `MotionTokens`/`Easing`/`MotionPreferences`, `BreakpointTokens`
    (`main_pane_mode`, `properties_layout`), `DesignTokens`/`DESIGN_TOKENS`.
  - `theme.rs`: `Theme` ↔ `ElementTheme` integer mapping, `SystemAppearance`, `ThemeTokens::resolve` (Copy, no
    allocation), `read_portal_appearance`, `PortalAppearanceWatcher`.
  - `typography.rs`: `TextRole`/`TextStyle`/`TYPE_RAMP`, `apply_text_styles`.
  - `fonts.rs`: Inter at four weights + three icon families; `install`, `ui_family`, `icon_family`.
  - `icons.rs`: `Icon` (117 variants) with `font()`/`glyph()`/`upstream()`/`family()`.
  - `scale.rs`: `Scale`, logical/physical point/size/rect, `ScaleTracker::observe`.
  - `examples/tokens_gallery.rs` (visual harness pattern) and `examples/tokens_json.rs` (doc snapshot generator).
- **Tests to keep green:** `crates/screenbox-ui/tests/{icons_fonts,tokens_snapshot}.rs` and
  `crates/screenbox-app/tests/p6_b1_theme.rs`. `context/ui-design.md` §1 holds the token JSON snapshot; changing a token
  requires regenerating it (`cargo run --offline -p screenbox-ui --example tokens_json -- --fenced`).
- **Constraints:** `screenbox-ui` may not depend on any internal workspace crate (`scripts/check-deps.sh`); external
  crates are fine (`egui`, `egui-wgpu`, `wgpu`, `thiserror`, `serde`, `zbus`, and `eframe`/`serde_json` as dev-deps).
  No new settings keys (fixed 35-key `ALL_SETTINGS`). English/LTR only — no RTL work.
- **Phase 0–5 domain layer:** complete; do not change it for P6-B2.

## 3. What P6-B2 must do (plan summary — read the full plan section before coding)

- **T6.2.1 Control inventory & priority:** map every upstream control/style to a widget, ordered primitives → inputs →
  overlays → collections → feedback, with deviations recorded.
- **T6.2.2 Widgets:** implement the library in `screenbox-ui::widgets` (today a placeholder) using `ThemeTokens` for
  every colour, radius, height, padding, focus ring and duration.
- **T6.2.3 Animation:** drive transitions from `MotionTokens` (zero-duration when reduced motion is on) rather than
  hard-coded times.
- **T6.2.4 Accessibility & input:** AccessKit labels/roles for every interactive widget; keyboard traversal and focus
  visuals matching `FocusTokens`; IME-safe text input.
- **T6.2.5 Verification:** widget tests + a component gallery (extend `examples/`), goldens, and a virtualization
  benchmark (10k rows ≥ 58 fps) with zero per-frame allocations in the paint path.

### Rust deliverables
- `crates/screenbox-ui/src/widgets/**` (new modules per control family), gallery example(s) under
  `crates/screenbox-ui/examples/`, goldens under `tests/golden/p6-b2/`.

### Verification gate
- Widget tests green; gallery screenshots (light/dark, 100 %/200 %) stored and visually reviewed; AccessKit coverage
  test; virtualization/alloc gate met; `context/ui-design.md` updated with the control mapping.

### Handoff & context updates
- `context/ui-design.md`: control inventory → widget map, deviations, animation wiring.
- `context/batch-log.md`: P6-B2 entry; `handoff/CURRENT.md`: promote P6-B3; `BATCH_INDEX.md` + `handoff/phase-06.md`.

## 4. Practical commands & environment gotchas

- Build/test offline always: `cargo test --offline`, `cargo clippy --offline --workspace --all-targets --all-features
  -- -D warnings`.
- Visual checks: `scripts/headless_x.sh start 7 1280x720` (100 %) or `start 8 2560x1440` with
  `WINIT_X11_SCALE_FACTOR=2` (200 %); run with `DISPLAY=:N WINIT_UNIX_BACKEND=x11 WAYLAND_DISPLAY=`; capture with
  `scripts/screenshot_x11.py --window <id>`; inject with `scripts/input_inject.py` (`focus-window` first — Xwayland
  has no WM, so `wmctrl -l` fails and the script falls back to `XSetInputFocus`).
- Park the pointer off the widgets before a screenshot (`input_inject.py move <root_w-6> <root_h-6>`) or a tooltip
  lands in the golden.
- Native Wayland works for launching/rendering but the headless Weston has no screen-capture protocol and no XTEST
  equivalent (`wtype`/`ydotool` absent) — pixel/input verification is Xwayland-only.
- `screenbox-core`/`screenbox-ui`/`screenbox-app` are `#![forbid(unsafe_code)]`; only `screenbox-vlc` may use
  `unsafe`/`libloading`.
- Git signing is unavailable: `git -c commit.gpgsign=false commit -F <msg-file>`.
- **End Note in the plan:** stop after each batch when it completes — do not start P6-B3.
- The batch scratchpad rule applies: keep `current_batch.md` four sections, increment read counters, never re-read
  files at counter >= 2 without permission, write design before coding, clear on batch completion.

## 5. Facts worth not re-deriving

- **P6-B1 (full detail in `context/ui-design.md` §1 and `context/batch-log.md#p6-b1`):**
  - Tokens: light bg `#F3F3F3` / dark `#202020`; accent `#005FB8` / `#60CDFF`; radii 4/4/8/12/16/99; control heights
    32/40/48; motion 83/167/250/333/240/300/500/1000 ms; breakpoints 701/1058 and 720.
  - `ThemeTokens::resolve(theme, appearance)` is `Copy`, heap-free, high-contrast aware and zeroes motion when
    reduced/disabled — call it per frame, do not cache a resolved struct across a theme change.
  - Portal here: `color-scheme = 1` (→ Dark under `System`), `contrast = 0`, `accent-color` missing.
  - Icons: 117 variants; 55 in Screenbox Fluent Icons, 1 in MDL2 Assets, 61 from Fluent System Icons. One icon font per
    egui family — the PUA ranges overlap, so mixing them draws the wrong glyph.
  - Fonts: Inter at `wght` 400/500/600/700 as `Inter Regular/Medium/SemiBold/Bold`; `Inter Regular` is also first in
    egui's proportional family. Type ramp: 12/16, 14/20, 14/20, 20/28, 28/36, 40/52, 68/92.
  - The gallery prints `P6B1_GALLERY …` / `P6B1_GALLERY_SCALE …` markers; reuse that pattern for P6-B2 E2E checks.
  - Workspace after P6-B1: **1275 passed / 0 failed / 3 ignored**; fmt, clippy `-D warnings`, `scripts/check-deps.sh`
    clean.
- **Crate boundaries:** only `screenbox-app` depends on `screenbox-vlc`/`screenbox-ui`; only `screenbox-vlc`
  contains `unsafe` and `libloading`; run `scripts/check-deps.sh`.
- `tests/fixtures/` and `tests/e2e/out/` are regenerated/ignored; tracked fixtures live under
  `crates/*/tests/fixtures/`.