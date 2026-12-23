# Phase U3 — Inputs, menus & dialogs parity

**Part:** I (compare & fix) · **Status:** PENDING · **Depends on:** U0
**Upstream spec:** `Screenbox/Styles/{Button,Flyout,Icon}.xaml`, `Screenbox.UI/Controls/{SplitButtonEx,Primitives}/**`,
`Screenbox/Controls/{CustomSlider,CompositeTrackPicker,PlaybackSpeedControl}.xaml`, `Screenbox/Flyouts/**`,
`Screenbox/Dialogs/**`, `Screenbox/Pages/SettingsPage.xaml`.

**Goal:** every input, menu, dialog, overlay and button control at L6 with full keyboard, focus and a11y semantics.

**Exit criteria:** all U3 contracts DONE; every control usable keyboard-only; popup focus management verified;
AccessKit semantics verified; user acceptance.

| Batch | Name | Depends on | Status |
|---|---|---|---|
| U3-B1 | Text inputs | U0 | PENDING |
| U3-B2 | Selection controls | U0 | PENDING |
| U3-B3 | Menus & tooltips | U0 | PENDING |
| U3-B4 | Dialogs & overlays | U0 | PENDING |
| U3-B5 | Buttons | U0 | PENDING |

---

## U3-B1 — Text inputs

- **Upstream:** `TextBox`, `PasswordBox`, `AutoSuggestBox`, `SearchBox` usages across Settings, Search, dialogs.
- **Rust:** `screenbox-ui::widgets::input`.
- **Contracts:** `C-INP-TextBox`, `C-INP-PasswordBox`, `C-INP-AutoSuggestBox`, `C-INP-SearchBox` (L6).
- **Scope:** placeholder, header, validation/error state (AccessKit invalid), multiline, read-only, max length,
  clearing button, reveal button (Peek), selection/clipboard where available, IME, suggestion popup
  (filtering, keyboard, commit, dismiss), search submit/clear.

### Tasks

1. **T-U3-B1-1** Map every upstream text-input instance and its properties (`file:line`).
2. **T-U3-B1-2** TextBox: states (normal/focused/invalid/disabled/read-only), multiline, max length, clear button.
3. **T-U3-B1-3** PasswordBox: reveal modes (Peek/Visible/Hidden), AccessKit no-plaintext.
4. **T-U3-B1-4** AutoSuggestBox: suggestion model, filtering, keyboard, popup placement, empty state, commit.
5. **T-U3-B1-5** SearchBox: query icon semantics, submit, clear, Escape.
6. **T-U3-B1-6** IME composition and dead keys; clipboard cut/copy/paste where a backend exists.
7. **T-U3-B1-7** AccessKit: textbox/combobox roles, value, invalid, placeholder.
8. **T-U3-B1-8 Linux input specifics:** Wayland text-input-v3 IME, compose/dead keys, clipboard and primary
   selection through the data device, X11 fallback (`LINUX-SPECIFIC.md` §4). Each path tested or deferred with reason.

### Test matrix

T1 editing/selection model; T3 a11y and keyboard; T4 gallery typing, IME if available; T5 settings binding; T6 long strings; T8 P-015/P-028/P-029.

### Gate

Every instance covered; invalid state exposed; reveal mode verified; auditor sign-off.

---

## U3-B2 — Selection controls

- **Upstream:** `CheckBox`, `RadioButton`, `ToggleSwitch`, `Slider`, `ComboBox` usages in Settings, Player, dialogs.
- **Rust:** `screenbox-ui::widgets::selection`.
- **Contracts:** `C-SEL-CheckBox`, `C-SEL-RadioButton`, `C-SEL-ToggleSwitch`, `C-SEL-Slider`, `C-SEL-ComboBox` (L6).
- **Scope:** checked/unchecked/indeterminate; group semantics and arrow selection for radio; toggle on/off with
  animation; slider step frequency, large step, pointer scrub snapping, keyboard, tick marks; combo box collapsed/
  expanded, popup, keyboard, disabled items, placeholder.

### Tasks

1. **T-U3-B2-1** Enumerate every upstream instance and variant.
2. **T-U3-B2-2** CheckBox: tri-state, Enter/Space rules exactly as upstream (P-004).
3. **T-U3-B2-3** RadioButton: group semantics, arrow-key movement.
4. **T-U3-B2-4** ToggleSwitch: Enter/Space rules, drag if upstream supports.
5. **T-U3-B2-5** Slider: StepFrequency vs large step (P-008), pointer snapping (P-012), ticks, value label.
6. **T-U3-B2-6** ComboBox: popup lifecycle, keyboard, a11y value/expanded state (P-003).
7. **T-U3-B2-7** AccessKit roles/states for all five.

### Test matrix

T1 value reducers; T2 slider property tests; T3 a11y; T4 gallery each control; T5 settings bindings; T6 themes/scales; T8 P-003/P-004/P-008/P-012/P-021/P-027.

### Gate

All five at L6; keyboard matrix passed; auditor sign-off.

---

## U3-B3 — Menus & tooltips

- **Upstream:** `MenuFlyout`, `MediaMenuFlyout`, `MenuFlyoutSubItem`, `RadioMenuFlyoutItem`, `ToolTip`, context-menu usages, `OverflowTextToolTipBehavior`.
- **Rust:** `screenbox-ui::widgets::menu`.
- **Contracts:** `C-MENU-MenuFlyout`, `C-MENU-Submenu`, `C-MENU-ToolTip` (L6).
- **Scope:** open/close, placement/flip, keyboard (Up/Down/Left/Right/Enter/Escape/Tab), submenu hover delay and
  keyboard, toggle rows, separators, icons, disabled items, focus restore, context-menu triggers, tooltip delay
  (400 ms / 100 ms grace upstream) and placement.

### Tasks

1. **T-U3-B3-1** Enumerate every menu instance and its item tree.
2. **T-U3-B3-2** Keyboard model incl. Tab closes (P-010), Escape, first-letter navigation if upstream.
3. **T-U3-B3-3** Submenu hover delay and diagonal travel (P-026).
4. **T-U3-B3-4** Focus move-in/restore after dismissal (P-002).
5. **T-U3-B3-5** Tooltips: delay, grace, wrapping, placement, a11y description.
6. **T-U3-B3-6** Media context menus with real commands.

### Test matrix

T1 menu state; T3 a11y; T4 keyboard-only and pointer flows; T5 real command targets; T8 P-002/P-010/P-020/P-024/P-026.

### Gate

Keyboard-only menu pass; focus restored; tooltip timing test; auditor sign-off.

---

## U3-B4 — Dialogs & overlays

- **Upstream:** `ContentDialog` usages (`Screenbox/Dialogs/**`), `Flyout`, `TeachingTip`.
- **Rust:** `screenbox-ui::widgets::dialog`.
- **Contracts:** `C-DLG-ContentDialog`, `C-DLG-Flyout`, `C-DLG-TeachingTip` (L6).
- **Scope:** modal dialog (title, content, primary/secondary/close buttons, default/cancel, focus trap, Escape,
  return values, async close), flyout (placement, light dismiss, focus move-in/restore, Tab cycle), teaching tip
  (target, Escape, placement inside window).

### Tasks

1. **T-U3-B4-1** Enumerate every dialog and flyout with its buttons/results.
2. **T-U3-B4-2** Focus trap, initial focus, restore, Escape and default/cancel semantics.
3. **T-U3-B4-3** Placement/flip/clamp for flyouts and teaching tips.
4. **T-U3-B4-4** Async dialog results and cancellation.
5. **T-U3-B4-5** AccessKit dialog semantics and labelled title.
6. **T-U3-B4-6** Tests for each upstream dialog flow (delete, properties, playlist name, etc.).

### Test matrix

T1 dialog state; T3 a11y; T4 every dialog flow; T5 real commands; T8 P-011/P-013/P-038.

### Gate

Every upstream dialog flow driven; focus verified; auditor sign-off.

---

## U3-B5 — Buttons

- **Upstream:** `Screenbox/Styles/Button.xaml`, `SplitButtonEx/**`, button usages on every page.
- **Rust:** `screenbox-ui::widgets::button`.
- **Contracts:** `C-BTN-Button`, `C-BTN-SplitButton`, `C-BTN-RepeatButton` (L6).
- **Scope:** Button (accent, standard, subtle, disabled, icon+label, tooltip), HyperlinkButton, IconButton/AppBarButton
  (glyph register), ToggleButton (checked state), RepeatButton (initial delay, repeat, stop on leave/disable),
  SplitButton (two AccessKit nodes, keyboard path to chevron), DropDownButton.

### Tasks

1. **T-U3-B5-1** Enumerate button variants across upstream and map to Rust constructors.
2. **T-U3-B5-2** States: normal/hover/pressed/disabled/focused/checked; accent and subtle styles.
3. **T-U3-B5-3** SplitButton: separate primary/chevron targets, keyboard, a11y (P-001).
4. **T-U3-B5-4** RepeatButton: initial delay, interval, stop conditions (P-019).
5. **T-U3-B5-5** AccessKit: button role, name, toggle/checked, disabled, two nodes for split.

### Test matrix

T1 repeat timing; T3 a11y; T4 gallery press/hold; T6 themes; T8 P-001/P-019.

### Gate

Every variant covered; hold behaviour verified; auditor sign-off.

---

## Phase U3 gate

U3-B1..B5 DONE; keyboard-only pass over all controls; AccessKit audit; popup focus matrix verified; user acceptance;
`context/ui-design.md` § inputs/menus/dialogs updated.