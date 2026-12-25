# CURRENT HANDOFF — Active Batch

**Updated:** 2026-12-20
**Project:** Screenbox → Linux (Rust) port, workspace `/home/zain/Projects/screenbox-rs`
**Reference source:** `/home/zain/Projects/screenbox` @ `e267e222` (GPL-3.0, read-only)
**Knowledge graph:** `/home/zain/Projects/screenbox/graphify-out/`
**Active batch:** **P6-B3 — Input system, accelerators & gestures**
**Plan:** `plan/phase-06-ui-foundation.md#p6-b3---input-system-accelerators--gestures`
**Previous work:** Phases 0–5 complete. Phase 6 batch 2 (**P6-B2 — Fluent component library**) is **DONE** as of
2026-12-20 (see `context/batch-log.md#p6-b2---fluent-component-library-eguiwgpu`, `context/ui-design.md` §1.10 and
`context/performance.md` § "P6-B2 widget library"). P6-B1 (**design tokens, typography, icons & theme**) is DONE
(2026-12-20, `context/ui-design.md` §1). Earlier: P5-B3 `46c1b7a` (plus the 2026-12-20 `QueueService` playlist fix),
P5-B2 `8b1ed4d`, P5-B1 `4208a28`, P4-B6 `1015bb2`, P4-B5 `ebce087`.
**Phase 6 is in progress (batch 3 of 4).**

---

## 1. What is being done

Build the input layer that sits between the Fluent widgets (P6-B2) and the page ViewModels: a scoped accelerator
registry extracted from the upstream XAML/CS, typed action dispatch with WinUI key-repeat semantics, pointer/mouse/DnD
handling, and the touchpad gesture state machine mapped to `PlaybackActionKind`.

Upstream sources (read-only reference, `e267e222`):

- `Screenbox/Pages/*.xaml`, `Screenbox/Controls/*.xaml` — every `<KeyboardAccelerator>` declaration
- `Screenbox/Helpers/KeyboardAcceleratorHelper.cs`, `Screenbox/Commands/*.cs` — accelerator wiring
- `Screenbox/Pages/PlayerPage.xaml(.cs)`, `Screenbox/Controls/PlayerControls.xaml(.cs)`,
  `PlayerElement.xaml(.cs)` — player keys, pointer handling
- `Screenbox/Helpers/TouchpadHelper.cs`, `PlayerPageViewModel` handlers, `PlayerSettingsContext` gesture actions
- `Screenbox/Controls/MediaListViewItem.xaml` — selection keys (Space / Ctrl+A / Shift)
- `Screenbox/Strings/en-US/KeyboardResources.resw` — hotkey labels

## 2. Already in place (do not rewrite)

- **`screenbox-ui` P6-B2 widget library** — the widgets already implement the per-control WinUI keyboard contracts, so
  P6-B3 should route accelerators to them, not re-implement key handling:
  - `widgets/style.rs`: `allocate_control`, `focus_on_click` (WinUI moves focus on press), `lock_focus_arrows`
    (slider/combo/menu keep arrow keys), `cached_galley`/`text_in`/`cached_label`/`text_size`, `AtlasEpoch`.
  - `widgets/button.rs`: `Button`/`IconButton`/`ToggleButton`/`SplitButton`/`RepeatButton`/`HyperlinkButton` —
    Enter/Space activation, focus ring.
  - `widgets/input.rs`: `TextBox`/`PasswordBox`/`SearchBox`/`AutoSuggestBox` — IME-safe typing, arrow/Enter/Escape
    contract, `associate_label` for AccessKit.
  - `widgets/selection.rs`: `CheckBox` (Space), `RadioButton`, `ToggleSwitch`, `Slider` (step/page arrows), `ComboBox`
    (arrows + Enter + Escape) — `combo_open` tells a caller whether the popup owns the keyboard.
  - `widgets/menu.rs`: `show_menu`/`menu_button`/`context_menu`/`tooltip` — menu keyboard walk, `Popup::close_id`.
  - `widgets/dialog.rs`: `ContentDialog` (Enter default / Escape close / focus trap), `Flyout`, `scrim`.
  - `widgets/navigation.rs`: `NavigationView` (selection, badges, `accelerator_hint` label formatting).
  - `widgets/collections.rs`: `ListView`/`GridView`/`GroupedListView`/`SelectionBar` (`SelectionMode`, Ctrl/Shift
    selection outcomes already reported through `CollectionOutcome`).
  - `widgets/animation.rs`, `widgets/scroll.rs`, `widgets/feedback.rs` — transitions honour `MotionTokens`.
- **`screenbox-ui` P6-B1 foundation** — `tokens.rs`, `theme.rs` (`ThemeTokens::resolve`, Copy, heap-free),
  `typography.rs`, `fonts.rs`, `icons.rs`, `scale.rs`. Keep `ThemeTokens::resolve` per frame; do not cache a resolved
  struct across a theme change.
- **Tests to keep green:** `crates/screenbox-ui/tests/{icons_fonts,tokens_snapshot,widgets,widget_text_cache}.rs`,
  `crates/screenbox-app/tests/p6_b1_theme.rs`, and the 28 goldens in `tests/golden/p6-b2/`. Changing a token requires
  regenerating the §1.1 snapshot (`cargo run --offline -p screenbox-ui --example tokens_json -- --fenced`); changing a
  widget's look requires recapturing goldens (`scripts/capture_widget_goldens.sh`) and re-reviewing them.
- **Constraints:** `screenbox-ui` may not depend on any internal workspace crate (`scripts/check-deps.sh`); external
  crates are fine. No new settings keys (fixed 35-key `ALL_SETTINGS`); gesture settings already exist under
  `Player/Gesture/*`. English/LTR only — no RTL work.
- **Phase 0–5 domain layer:** complete; do not change it for P6-B3.

## 3. What P6-B3 must do (plan summary — read the full plan section before coding)

- **T6.3.1 Accelerator registry:** extract the complete upstream table with our own parser, cross-check against
  `context/ui-design.md` §4, and represent each entry as `{scope (Global/Shell/Player/List/Dialog), modifiers, key,
  handler id, enabled condition, label i18n key}`. Scopes stack dialog > player > page > shell > global; shortcuts must
  not fire while a text input has focus unless the entry is global.
- **T6.3.2 Action dispatch:** map accelerators to typed `InputAction`s dispatched to the active ViewModel/Context;
  key-repeat semantics per upstream (seek/volume repeat, frame-step no repeat, play/pause no double-fire); exact
  modifier combinations (`Left/Right/J/L` with Shift/Ctrl, `,`/`.` speed, numpad 0–9/Home/End seek percentages,
  fullscreen `F`/`F11`, PiP `Ctrl+M`, …). Document Linux mappings for Windows-only keys.
- **T6.3.3 Pointer & mouse:** click/double-click (play item, toggle player visibility, double-click fullscreen),
  right-click context menu, middle-click, drag-and-drop import (winit DnD on Wayland), selection (Ctrl/Shift click,
  Ctrl+A), tooltips, wheel behaviour, control drags (seek bar, volume thumb).
- **T6.3.4 Touch/touchpad gestures:** port `TouchpadHelper`'s state machine and `PlaybackActionKind` mapping (tap,
  swipes, two/three-finger slides, press-and-hold 2x, wheel), configurable from `Player/Gesture/*` with desktop
  defaults; test with synthetic sequences ported from `TouchpadHelperTests`.
- **T6.3.5 Input tests:** table-driven accelerator test against the extracted list, precedence/focus tests, and E2E
  injected tests for at least 10 representative shortcuts.

### Rust deliverables
- `crates/screenbox-ui/src/input/{mod,keyboard,accelerators,pointer,gestures,actions}.rs`,
  `crates/screenbox-app/src/input_bindings.rs`, tests + accelerator snapshot fixture.

### Verification gate
- Accelerator table diff test passes against the extracted upstream list (platform differences documented in
  `context/ui-design.md`); gesture vectors match upstream tests; scripted injection verifies ≥ 10 shortcuts; no
  shortcut fires inside a text input except allowed globals.

### Handoff & context updates
- `context/ui-design.md`: full accelerator table, gesture → action table, pointer/DnD behaviour, Linux mapping notes.
- `context/batch-log.md`: P6-B3 entry; `handoff/CURRENT.md`: promote P6-B4; `BATCH_INDEX.md` + `handoff/phase-06.md`.

## 4. Practical commands & environment gotchas

- Build/test offline always: `cargo test --offline`, `cargo clippy --offline --workspace --all-targets --all-features
  -- -D warnings`.
- Visual checks: `scripts/headless_x.sh start 7 1280x720` (100 %) or `start 8 2560x1440` with
  `WINIT_X11_SCALE_FACTOR=2` (200 %); run with `DISPLAY=:N WINIT_UNIX_BACKEND=x11 WAYLAND_DISPLAY=`; capture with
  `scripts/screenshot_x11.py --window <id>`; inject with `scripts/input_inject.py` (`focus-window` first — Xwayland
  has no WM, so `wmctrl -l` fails and the script falls back to `XRaiseWindow`+`XSetInputFocus`).
- Park the pointer off the widgets before a screenshot (`input_inject.py move <root_w-6> <root_h-6>`) or a tooltip
  lands in the golden.
- Native Wayland works for launching/rendering but the headless Weston has no screen-capture protocol and no XTEST
  equivalent (`wtype`/`ydotool` absent) — pixel/input verification is Xwayland-only.
- `screenbox-core`/`screenbox-ui`/`screenbox-app` are `#![forbid(unsafe_code)]`; only `screenbox-vlc` may use
  `unsafe`/`libloading`. The allocation probe (`scripts/alloc_probe.c`) stays outside the crates for that reason.
- Git signing is unavailable: `git -c commit.gpgsign=false commit -F <msg-file>`.
- **End Note in the plan:** stop after each batch when it completes — do not start P6-B4.
- The batch scratchpad rule applies: keep `current_batch.md` four sections, increment read counters, never re-read
  files at counter >= 2 without permission, write design before coding, clear on batch completion.

## 5. Facts worth not re-deriving

- **P6-B2 (full detail in `context/ui-design.md` §1.10, `context/performance.md`, `context/batch-log.md#p6-b2`):**
  - Widget API: builder structs take `&ThemeTokens` explicitly; there is no global token state. Every colour, radius,
    height, padding and duration comes from `widgets/style.rs`, which derives widget-only tints from the existing 23
    palette fields (the §1.1 token JSON is diff-tested, so do not add palette fields).
  - Accessibility: every interactive widget registers a named AccessKit node; roles used are Button, Checkbox
    (`toggled`), RadioButton, ComboBox, ListBox/List, MenuItem (`selected`), Dialog, Alert (error InfoBar),
    ProgressIndicator. `tests/widgets.rs` asserts the coverage.
  - Keyboard contracts already in the widgets: Enter/Space activation, click-focuses (WinUI), slider step/page arrows,
    combo arrows/Enter/Escape, menu arrows, dialog Enter/Escape + focus trap. `style::lock_focus_arrows` keeps arrows
    inside a focused slider/combo/menu.
  - Text: `style::cached_galley` caches an `Arc<Galley>` per widget id keyed by `AtlasEpoch = Option<TextOptions>` +
    80 % atlas-fill flag. epaint rebuilds the atlas when `TextOptions` changes; a galley cached across that change
    renders garbage (the frame-2 bug). `tests/widget_text_cache.rs` pins it. Numeric labels use
    `style::cached_label(ui, id, key, make)` so `format!` runs only when the number changes.
  - Allocations: the library's own paint path is 0.00 allocs/frame (`raw`/`boxes`/`textonly`/`anim`/`widgets` ≤ 0.02).
    egui's `ScrollArea::show_rows` allocates ~8.5/frame and `TextEdit` ~8.5/frame; collections sit at ~9.5/frame
    (the `ScrollArea` floor) and are flat across 100 vs 10,000 rows. Do not "fix" those numbers by chasing egui
    internals; the gate is flatness, not zero, for pages with those containers.
  - Frame rate (headless Xwayland, best of 3): `list` 60.2 fps (0.092 ms p95 `ui()`), `grouped` 61.3, `controls`
    77.9. `grid` is 44.7 and presentation-bound (35 large rounded cards; 0.13 ms `ui()`), reported not gated.
  - **Nested scroll areas:** egui 0.38 caps a `ScrollArea`'s content ui at the viewport height, so a `GridView` /
    `GroupedListView` nested inside an outer scroll area is squeezed. Call `ui.set_max_height(100_000.0)` in the
    enclosing page (the gallery does) or do not nest them.
  - Gallery: `examples/widgets_gallery.rs`, 7 pages (`buttons`, `inputs`, `selection`, `navigation`, `overlays`,
    `collections`, `feedback`), `P6B2_GALLERY page=… theme=… contrast=… motion=… scale=… resolved=…` markers;
    goldens `tests/golden/p6-b2/*.png` (7 × light/dark × 100/200 %). Bench: `examples/widgets_bench.rs` +
    `scripts/widgets_bench.py` (`--headless`, `--novsync`, `--tessellate`, per-page `--page`).
  - Workspace after P6-B2 on the final tree: **1322 passed / 0 failed / 4 ignored** (`screenbox-vlc`'s `create_playback_item_plays_and_disposes` skipped — that real-libvlc test hung on this host; the full run before the clippy cleanups was 1323 passed / 0 failed / 4 ignored); fmt, clippy `-D warnings`, `check-deps.sh`, `RUSTDOCFLAGS="-D warnings" cargo
    doc`, `check-generated.py` and `scripts/ci.sh` clean.
- **P6-B1 (full detail in `context/ui-design.md` §1 and `context/batch-log.md#p6-b1`):**
  - Tokens: light bg `#F3F3F3` / dark `#202020`; accent `#005FB8` / `#60CDFF`; radii 4/4/8/12/16/99; control heights
    32/40/48; motion 83/167/250/333/240/300/500/1000 ms; breakpoints 701/1058 and 720.
  - `ThemeTokens::resolve(theme, appearance)` is `Copy`, heap-free, high-contrast aware and zeroes motion when
    reduced/disabled — call it per frame.
  - Portal here: `color-scheme = 1` (→ Dark under `System`), `contrast = 0`, `accent-color` missing.
  - Icons: 117 variants; 55 in Screenbox Fluent Icons, 1 in MDL2 Assets, 61 from Fluent System Icons. One icon font per
    egui family — the PUA ranges overlap, so mixing them draws the wrong glyph.
  - Fonts: Inter at `wght` 400/500/600/700 as `Inter Regular/Medium/SemiBold/Bold`; `Inter Regular` is also first in
    egui's proportional family. Type ramp: 12/16, 14/20, 14/20, 20/28, 28/36, 40/52, 68/92.
- **Crate boundaries:** only `screenbox-app` depends on `screenbox-vlc`/`screenbox-ui`; only `screenbox-vlc`
  contains `unsafe` and `libloading`; run `scripts/check-deps.sh`.
- `tests/fixtures/` and `tests/e2e/out/` are regenerated/ignored; tracked fixtures live under
  `crates/*/tests/fixtures/`.