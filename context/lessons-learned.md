> **Authority note (2026-12-23):** this file is durable reference knowledge. Active rules, contracts and
> acceptance are in `ui_plan/`. Batch references below (P6–P10) are historical; each maps through
> `ui_plan/COVERAGE-MAP.md`. Status or process claims are not instructions. Where this file conflicts with
> `ui_plan/`, `ui_plan/` wins.

# Lessons learned — P6-B2 Fluent component library completion

Durable engineering lessons from the P6-B2 follow-up (auditor findings P-001..P-034, three user defect rounds,
Wayland verification, independent quality/performance reviews). Read alongside `context/ui-design.md` §1.11,
`context/batch-log.md` and `context/performance.md`.

## 1. Verification discipline

- **Prove the defect before fixing it.** "Maybe it is this/that" is not allowed. Reproduce with a test, a painted-shape
  assertion, or an injected-input screenshot; only then change code. Example: the submenu hover test failed because
  `menu_card` matched the button's stroke — the popup `Area` fades in and gamma-multiplies its stroke colour (`#0F`
  became `#09`). The menu was open; the test was reading the wrong card. Locate rows by painted text or a
  size-independent rect.
- **A user defect report outranks earlier "done" claims and plan wording.** When the user rejected the compact pane
  search icon and the separate "Compact pane" gallery demo, both were removed and the deviation was recorded in
  `context/ui-design.md` §1.11 (with the reason) rather than keeping the earlier plan wording.
- **Every fix gets a regression test and, for visible behaviour, a gallery proof.** Tests: 150 widget tests; proofs:
  `/tmp` screenshots for submenu hover/leave/pin/toggle, checkbox multi-select, drag scroll, keyboard scroll,
  AutoSuggest filtering, integer volume value, title-bar logo, dark/light menu checks, compacted nav, SelectionBar
  Remove, Wayland 7/7 markers.
- **When behaviour changes intentionally, update the old test to the new contract** (e.g. menu check colour from
  accent to item foreground; motion-mode test rewritten from "reduced is static" to normal/reduced/disabled).

## 2. egui 0.38 mechanics that caused real bugs

- **Focus is evaluated in `begin_pass` against last frame's focused widget filter.** Arrow keys queue a directional
  focus move before any widget runs; `set_focus_lock_filter` only applies to a widget that already had focus last
  frame (`had_focus_last_frame`). When a list moves focus itself (`request_focus(row)`), the new row starts with the
  default filter, so egui overrides the list's cursor at `end_pass` — the "focus jumps to the next component" and
  "two rows flash combined" defects. Fix: `lock_focus_arrows_for` calls `memory.move_focus(FocusDirection::None)`
  after consuming the key, and lists request focus immediately on the key frame.
- **`ScrollArea::show_rows` strides rows by `row_height + item_spacing.y`.** Scroll math that uses `row_height`
  alone leaves the focused row below the viewport; the focused row then scrolls out and focus escapes. Always use
  the same stride as `show_rows` (default test spacing 4, gallery 8).
- **`ScrollArea::vertical_scroll_offset` pins the offset every frame it is called** (`state.offset.y =
  offset_y.unwrap_or(state.offset.y)`). Store a pending keyboard offset in temp data and `remove_temp` it when
  applied once, otherwise wheel/drag scrolling stops working after any keyboard move.
- **`DragScroll::OnTouch` is off on desktops** unless touch input is detected; `DragScroll::Always` enables
  finger/pointer drag scrolling. In synthetic tests, move the pointer one frame before pressing: a press frame that
  also carries a large pointer delta is treated as a drag and rubber-bands the list.
- **Popup `Area`s fade in** (opacity multiplies shape colours): tests asserting a card stroke colour need ~16
  frames or should match the content, not the stroke.
- **`ui.set_opacity` multiplies glyph mesh vertex colours**, not the galley layout colour; fade tests must read
  vertex alpha.
- **AccessKit `WidgetInfo` has no toggled field**; set `Toggled::Mixed` via `accesskit_node_builder`. `Role::Label`
  text lives in `node.value()`. `Label`/`Description` on images are set via the node builder.
- **`ui.next_auto_id()` does not advance the counter**; follow with `skip_ahead_auto_ids(1)` or use
  `auto_id_with` for position-unique ids.
- **egui widgets with a `Sense::click()` row vs a painted checkbox:** the painted box is not a widget; hit-test
  `interact_pointer_pos()` inside the box rect to toggle selection without replacing the selection.

## 3. Component design lessons

- **Keep presentation widgets pure; let the caller own data.** `AutoSuggestBox` presents suggestions — the caller
  filters (`matching_suggestions`, upstream `SearchService.SearchLocalLibrary`); `SelectionBar` reports commands —
  the gallery demo mutates its list; `AsyncImage` takes an `ImageDecoder` closure so P7 can plug a real codec.
- **Submenu state needs three sources:** hover (unpinned, closes when the pointer leaves row + child surface),
  click (pins; second click closes), keyboard Right/Enter (pinned). One `sub_pinned` flag plus a dwell timer covers
  it.
- **Motion modes are not binary.** Reduced motion zeroes transitions but must keep essential progress feedback
  moving (half-speed, calmer single pill, ~30 Hz repaint); disabled animations freeze the still frame and request no
  repaint. `is_static()` means disabled animations; `motion_preferences` carries the preference.
- **Theme-correct glyphs:** menu toggle/radio checks are 16 pt monochrome item foreground (white on dark, black on
  light), not a shrunk accent tick; ComboBox selected checks stay accent but full 16 pt. Check both themes in
  screenshots — dark mode exposed the thin cyan tick.
- **Slider snapping belongs on both drag and keyboard:** tick frequency when configured, otherwise step frequency;
  volume (`step(1.0)`) stays an integer, playback speed snaps to 0.25.
- **Title bar icon is the app logo** (`Square44x44Logo.png` upstream: blue square + white play triangle), distinct
  from the navigation Videos `Movies` glyph. `TitleBar::app_logo()` paints the brand mark.
- **Goldens need deterministic motion.** Capturing with `--motion reduce` became non-deterministic once reduced
  motion animates progress; capture with `--motion disabled` and cover reduced animation in unit tests.

## 4. Performance lessons

- **Never build an O(items) index per frame.** `GroupedListView` created a 10,000-entry `item_flats` Vec every frame
  (90 KB/frame), dropping `grouped` from ~63 to 48.8 fps. Walking the group list (`item_flat_at`/`item_position`)
  and checking focus with `focused_id == row_id(state.active)` restored 63.3 fps and cut bytes/frame to 6 KB.
- **The bench catches what tests do not.** Run `scripts/widgets_bench.py` after any collection/menu/paint change;
  gates: ≥ 58 fps on `list`/`grouped`/`controls`, flat 100-vs-10,000 allocation scaling (delta ≤ 0.5), pure pages
  ≤ 0.5 allocs/frame above baseline.
- **Allocation fixes that worked:** `arc` walks points directly (no Vec), Avatar caches `Arc<Mesh>` by texture+rect,
  menu width cached by id+content hash, `clipped_galley` for CommandBar/TitleBar labels, `wrapped_galley` for
  wrapped text, `cached_label` for changing numeric strings.
- **ScrollArea/TextEdit container floors** (~8.5 / ~11.6 allocs/frame) are egui's, not the library's; do not chase
  them as widget allocations.

## 5. Process lessons

- **Independent subagent reviews with explicit criteria** (quality: correctness/state/focus/threading/panic/golden
  script, high-confidence only with file:line+repro; performance: exact gates + hot-path audit) found issues the
  author's tests missed. After a fix from a review, re-test only the affected part plus its regression test, not the
  whole suite.
- **Wayland is a separate gate.** Run the release gallery with `env -u DISPLAY WAYLAND_DISPLAY=screenbox-hl-wl
  WINIT_UNIX_BACKEND=wayland` against the headless Weston socket for all 7 pages and check `P6B2_GALLERY` markers;
  pixel goldens/injected input stay Xwayland-only (headless Weston has no screen-capture protocol).
- **Keep the gate reproducible:** `scripts/compare_widget_goldens.py --candidate DIR` or `--capture`
  (`DISP_LOW`/`DISP_HIGH`) compares with per-channel tolerance 3, max 0.2 % differing pixels, mean abs diff 0.75;
  fresh capture matched 42/42. Verify md5 uniqueness and file count after every recapture.
- **Document as you go:** facts in `Current batch/current_batch.md`, durable decisions in `context/ui-design.md` §1.11, evidence
  in `context/batch-log.md`, measured numbers in `context/performance.md`, handoff in `handoff/CURRENT.md`.
- **Plan scope matters:** P-021 (RadioButton group semantics) is explicitly out of scope per
  `plan/phase-06-ui-foundation.md` (RadioButton listed as not used upstream); document it instead of building it.


## 6. Lessons from the independent reviews (2026-12-23)

- **Single-owner state machines beat duplicated state.** The menu root and submenu child both handled the same
  keys and kept separate highlights; the child's state was stored under a key the close path never cleared.
  Reopening a keyboard-navigated submenu re-read Enter + stale highlight and activated the old item. Make one
  surface own keyboard state and pass the highlight down; clear every key you write.
- **Global accelerators must respect focus and modals.** SelectionBar's Delete/Escape used bare `key_pressed`;
  Delete in a focused TextBox removed items and Escape closing a menu cleared the selection. Check
  `egui_wants_keyboard_input`, `Popup::is_any_open`, modal layer, and consume the key. Note egui clears focus in
  `begin_pass` on Escape, so a focused field's Escape has to be tracked from the previous frame's focus.
- **Never cancel egui's focus direction globally.** A blanket `move_focus(None)` in the arrow-lock helper made Tab
  stop working; `escape: true` made Escape stop surrendering focus. Cancel only directional focus moves that the
  control itself handled (when it consumed an arrow key).
- **egui Tab traversal leaves `give_to_next` set.** Wrapping focus after the buttons render lets the next idle
  frame steal focus to the next button. Intercept only the wrap edge before rendering and request the target.
- **Channel disconnect is an event, not "empty".** `try_recv().ok()` hides `Disconnected` and poisoned locks;
  match every `TryRecvError` and turn a dead decoder into the broken fallback. Bound caches keyed by external
  content (source/rect) so a session with thousands of thumbnails does not retain thousands of textures.
- **Structural O(n) work hides in paint loops.** The grouped list walked every item of each visible group every
  frame; the arithmetic visible range keeps the same 15 built rows without touching the other 4,985. The bench
  caught the regression (48.8 fps, 90 KB/frame) that unit tests could not.
- **Verify reviewer findings before fixing.** The stagger finding looked plausible but was a false positive
  because `motion.normal_ms` is already zero for static motion; record that proof instead of changing code.
- **Test the affected part after a review fix.** Targeted filters (`menu_`, `submenu`, `context_menu`,
  `selection_bar`, `content_unavailable`, `grouped_list`, `list_`, `grid_`, `breadcrumb`, `dialog_`, `slider_`,
  `command_bar`, `drop_down`, `title_bar`, `async_image`, `image_`, `avatar`, `navigation_`, `text_box`,
  `text_and_search`, `combo`, `split_button`, `button_`) plus a grouped/list bench rerun verified the fixes without
  re-running the full suite; the original 150 tests + 13 new targeted tests were all green in those filters.
