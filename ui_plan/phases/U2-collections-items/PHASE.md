# Phase U2 — Collections & item surfaces parity

**Part:** I (compare & fix) · **Status:** PENDING · **Depends on:** U0 (uses U1 contracts for page context)
**Upstream spec:** `Screenbox/Controls/{MediaListViewItem,CommonGridViewItem,SelectionBarControl}.xaml`,
`Screenbox/Templates/**`, `Screenbox/Styles/ItemContainer.xaml`, `Screenbox.Core/ViewModels/**`,
`Screenbox/Behaviors/{ListViewContextBehavior,AlternatingListViewBehavior,GroupingOverviewBehavior,ThumbnailGridViewBehavior,ListViewSelectionBehavior}.cs`.

**Goal:** every list, grid, item template, selection bar and scroll surface at L6, including virtualization,
keyboard cursor/selection, grouping and context menus.

**Exit criteria:** U2 contracts DONE; 10k-row performance verified or deferred with reason; keyboard/selection model verified; AccessKit list semantics verified; user acceptance.

| Batch | Name | Depends on | Status |
|---|---|---|---|
| U2-B1 | ListView & item container | U0 | PENDING |
| U2-B2 | GridView & item templates | U0 | PENDING |
| U2-B3 | ItemsRepeater, GroupedListView & grouping | U2-B1 | PENDING |
| U2-B4 | Media item templates (MediaListViewItem / CommonGridViewItem) | U2-B1, U2-B2 | PENDING |
| U2-B5 | SelectionBar | U2-B1 | PENDING |
| U2-B6 | ScrollView, virtualization & performance | U2-B1..B3 | PENDING |

---

## U2-B1 — ListView & item container

- **Upstream:** `Screenbox/Styles/ItemContainer.xaml`, `CommonGridViewItem.xaml`, list usages in every page,
  `ListViewSelectionBehavior.cs`, `ListViewContextBehavior.cs`.
- **Rust:** `screenbox-ui::widgets::collections` (ListView + item container).
- **Contract:** `C-COL-ListView` (L6).
- **Scope:** single/extended/multiple selection, keyboard cursor vs activation (Up/Down/Home/End/PageUp/PageDown,
  Ctrl+Space, Shift+arrows, Ctrl+A, Enter), focus visual, hover/pressed/selected states, disabled items, context menu
  (right-click, Shift+F10, menu key), alternating rows, item sizing, empty state, virtualization.

### Tasks

1. **T-U2-B1-1** Map upstream item-container states and each list page variant to the Rust API.
2. **T-U2-B1-2** Selection model: single/extended/multiple with anchor and cursor, matching upstream exactly.
3. **T-U2-B1-3** Keyboard model incl. PageUp/PageDown, Home/End, Ctrl+Space, Shift+arrows, Ctrl+A, Enter activation.
4. **T-U2-B1-4** Context menu triggers and placement; focus and dismissal.
5. **T-U2-B1-5** Focus/hover/pressed/selected/disabled visuals from tokens.
6. **T-U2-B1-6** AccessKit: list/listitem roles, selection state, position in set, name from content.
7. **T-U2-B1-7** Virtualization correctness: item range, recycling state reset, scroll-to-selected.

### Test matrix

T1 selection reducer (all modes); T2 random selection sequences vs a reference model; T3 a11y and keyboard; T4 gallery; T5 real collection ViewModel; T6 widths/themes; T7 10k rows; T8 P-007/P-017.

### Gate

Selection model matches upstream on every sequence; keyboard-only pass; auditor sign-off.

---

## U2-B2 — GridView & item templates

- **Upstream:** `CommonGridViewItem.xaml`, `ThumbnailGridViewBehavior.cs`, `GridViewItemTemplates`, grid pages
  (Albums, Artists, Videos thumbnail views...).
- **Rust:** `screenbox-ui::widgets::collections` (GridView).
- **Contract:** `C-COL-GridView` (L6).
- **Scope:** item sizing/columns by available width, keyboard cursor (arrows grid-aware), selection modes, hover/
  focus/selected states, thumbnail loading states, context menu, virtualization, AccessKit grid semantics.

### Tasks

1. **T-U2-B2-1** Column/row math and responsive breakpoints from upstream templates.
2. **T-U2-B2-2** Grid-aware keyboard navigation (left/right/up/down across rows, Home/End, PageUp/PageDown).
3. **T-U2-B2-3** Selection and focus visuals per item.
4. **T-U2-B2-4** Thumbnail placeholder/loading/error states.
5. **T-U2-B2-5** Context menu and activation.
6. **T-U2-B2-6** AccessKit grid/griditem semantics.

### Test matrix

T1 layout math; T3 a11y/keyboard; T4 gallery; T5 page; T6 scales; T7 10k items; T8 P-017.

### Gate

Grid traversal correct at every width; auditor sign-off.

---

## U2-B3 — ItemsRepeater, GroupedListView & grouping

- **Upstream:** `GroupingOverviewBehavior.cs`, `AlternatingListViewBehavior.cs`, grouped templates, grouped pages (Music sections, folder views).
- **Rust:** `screenbox-ui::widgets::collections` (ItemsRepeater, GroupedListView).
- **Contract:** `C-COL-GroupedList` (L6).
- **Scope:** group headers, sticky headers, group collapse/expand if upstream has it, keyboard reachability of headers,
  alternating styles, grouping overview jump list substitute, empty groups.

### Tasks

1. **T-U2-B3-1** Extract upstream grouping structure and header templates.
2. **T-U2-B3-2** Implement grouped iteration, sticky headers, recycling across groups.
3. **T-U2-B3-3** Header keyboard reachability and AccessKit group semantics.
4. **T-U2-B3-4** Alternating row/column styles exactly as upstream.
5. **T-U2-B3-5** Grouping overview (jump list) substitute behaviour and deviation record if different.

### Test matrix

T1 group flattening/recycling ranges; T3 header a11y; T4 gallery grouped page; T5 real grouped collection; T7 large groups; T8 P-018.

### Gate

Grouped navigation works; headers reachable; auditor sign-off.

---

## U2-B4 — Media item templates

- **Upstream:** `MediaListViewItem.xaml(.cs)`, `CommonGridViewItem.xaml(.cs)`, `MediaListViewItemBehavior.cs`, `ThumbnailGridViewBehavior.cs`.
- **Rust:** `screenbox-ui::widgets::collections` item templates + `screenbox-app::pages` media item usage.
- **Contract:** `C-COL-MediaItem` (L6).
- **Scope:** title/subtitle/metadata lines, thumbnail (image/fallback), duration badge, flag badges, playing indicator,
  hover actions, selection overlay, truncation, tooltip, context menu.

### Tasks

1. **T-U2-B4-1** Map every template element and binding to Rust.
2. **T-U2-B4-2** Implement list and grid variants with correct sizing/truncation.
3. **T-U2-B4-3** Thumbnail pipeline integration (loading/placeholder/error).
4. **T-U2-B4-4** Playing/selected/focused/hover overlays and badges.
5. **T-U2-B4-5** Context menu and activation wiring.
6. **T-U2-B4-6** AccessKit name/subtitle aggregation.

### Test matrix

T1 formatting; T3 a11y; T4 gallery variants; T5 real media model; T6 long titles; T8 existing items.

### Gate

Both variants match upstream anatomy; auditor sign-off.

---

## U2-B5 — SelectionBar

- **Upstream:** `SelectionBarControl.xaml(.cs)`, `SelectionBarViewModel`, usages in library pages.
- **Rust:** `screenbox-ui::widgets::collections` (SelectionBar).
- **Contract:** `C-COL-SelectionBar` (L6).
- **Scope:** count text (AccessKit exposed), select-all checkbox (tri-state), command buttons with tooltips and
  accelerators (play, queue, delete…), entrance/exit animation (167 ms upstream), visibility rules, dynamic command set.

### Tasks

1. **T-U2-B5-1** Enumerate upstream commands and their enablement per selection context.
2. **T-U2-B5-2** Implement count + select-all semantics and accessibility.
3. **T-U2-B5-3** Implement commands, tooltips, accelerators (Delete et al.).
4. **T-U2-B5-4** Entrance/exit animation durations/easings from upstream tokens.
5. **T-U2-B5-5** Tests for every command and tri-state.

### Test matrix

T1 tri-state logic; T3 a11y count and buttons; T4 gallery; T5 page selection; T8 P-009/P-023.

### Gate

Count exposed to a11y; every command enabled correctly; auditor sign-off.

---

## U2-B6 — ScrollView, virtualization & performance

- **Upstream:** `muxc:ScrollView`/ScrollViewer usages, scroll behaviours, BringIntoViewWithOffsetBehavior.
- **Rust:** `screenbox-ui::widgets::scroll`.
- **Contract:** `C-COL-ScrollView` (L6) + performance acceptance for lists.
- **Scope:** scrollbars (auto/hidden/visible), scroll-to-item, bring-into-view with offset, sticky headers,
  mouse wheel/touchpad/gamepad scroll, scroll position restore, virtualization window.

### Tasks

1. **T-U2-B6-1** Map upstream scroll settings per page.
2. **T-U2-B6-2** Implement scrollbars, fade behaviour, keyboard scrolling, gamepad scrolling.
3. **T-U2-B6-3** Bring-into-view with offset used by navigation.
4. **T-U2-B6-4** Scroll position save/restore in page stack.
5. **T-U2-B6-5** Benchmark 10k rows >= target fps and allocation gate; record numbers or defer with reason.

### Test matrix

T1 scroll math; T3 scrollbar a11y; T4 gallery; T6 scales; T7 benchmarks.

### Gate

Performance numbers recorded or explicitly deferred; no per-frame allocation regression; auditor sign-off.

---

## Phase U2 gate

U2-B1..B6 DONE; all collection contracts at L6 or approved deferrals; 10k performance recorded; keyboard/selection
matrix verified; user acceptance; `context/ui-design.md` § collections updated.