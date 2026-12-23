# Phase U4 — Feedback, media & motion parity

**Part:** I (compare & fix) · **Status:** PENDING · **Depends on:** U0
**Upstream spec:** `Screenbox/Styles/Progress.xaml`, `Screenbox.UI/Controls/ContentUnavailableView/**`,
`Screenbox/Controls/{ErrorInfo,NotificationView,PlayQueueControl,PropertiesView}.xaml`, `Screenbox/Assets/Animations/**`,
`Screenbox/Themes/**`, `Screenbox.UI/Themes/**`.

**Goal:** status, feedback, media and motion primitives at L6, with the exact upstream transitions and tokens.

**Exit criteria:** U4 contracts DONE; every animation duration/easing verified from upstream resources; reduced-motion
matrix passes; AccessKit live-region semantics verified; user acceptance.

| Batch | Name | Depends on | Status |
|---|---|---|---|
| U4-B1 | InfoBar | U0 | PENDING |
| U4-B2 | ProgressBar & ProgressRing | U0 | PENDING |
| U4-B3 | PersonPicture & Image | U0 | PENDING |
| U4-B4 | ContentUnavailableView & empty states | U0 | PENDING |
| U4-B5 | Motion, transitions & theme tokens | U0 | PENDING |

---

## U4-B1 — InfoBar

- **Upstream:** `InfoBar` usages (ErrorInfo, network, player errors), `InfoBarSeverity` mapping, `NotificationView` relationship.
- **Rust:** `screenbox-ui::widgets::feedback` (InfoBar).
- **Contract:** `C-FB-InfoBar` (L6).
- **Scope:** four severities, icon/colour, title/message wrapping, action button, close button, open/closed
  transition, auto-dismiss timers (Error 15 s, Warning 8 s, Info/Success 5 s), override duration, single-slot replacement.

### Tasks

1. **T-U4-B1-1** Enumerate upstream InfoBar instances and their severity/action/timer.
2. **T-U4-B1-2** Layout: multi-line message wrap, icon, action width, close button.
3. **T-U4-B1-3** Open/close transitions from tokens; reduced motion.
4. **T-U4-B1-4** Timer behaviour: default per severity, override, pause on hover/focus if upstream.
5. **T-U4-B1-5** AccessKit: alert/status role, live region, action and close names.

### Test matrix

T1 timer/severity mapping; T3 a11y; T4 gallery each severity/action; T6 reduced motion; T8 P-013.

### Gate

All four severities and timers verified; wrapping verified; auditor sign-off.

---

## U4-B2 — ProgressBar & ProgressRing

- **Upstream:** `Screenbox/Styles/Progress.xaml`, `muxc:ProgressBar` usages (9 files).
- **Rust:** `screenbox-ui::widgets::feedback`.
- **Contracts:** `C-FB-ProgressBar`, `C-FB-ProgressRing` (L6).
- **Scope:** determinate/indeterminate, value range/clamping, animation, height, colour states, paused state if
  upstream, reduced motion, AccessKit value semantics.

### Tasks

1. **T-U4-B2-1** Enumerate variants and properties.
2. **T-U4-B2-2** Determinate animation and indeterminate loop timing from upstream.
3. **T-U4-B2-3** AccessKit: no numeric value when indeterminate; range otherwise (P-033).
4. **T-U4-B2-4** Reduced motion behaviour.

### Test matrix

T1 value math; T3 a11y; T4 gallery; T6 reduced motion; T8 P-033.

### Gate

Both controls verified; a11y value rules correct; auditor sign-off.

---

## U4-B3 — PersonPicture & Image

- **Upstream:** `PersonPicture` usages (artist pages, account), `Image` usages across templates.
- **Rust:** `screenbox-ui::widgets::feedback`.
- **Contracts:** `C-FB-PersonPicture`, `C-FB-Image` (L6).
- **Scope:** initials/avatar/fallback, placeholder image, fit modes (Uniform/UniformToFill/Fill/None), async loading,
  decode errors, rounded corners, name/alt semantics.

### Tasks

1. **T-U4-B3-1** Enumerate usages and sizes.
2. **T-U4-B3-2** Implement fit modes distinctly (P-014) and verify each.
3. **T-U4-B3-3** Async image pipeline: load/decode/error/cancel, placeholder.
4. **T-U4-B3-4** AccessKit name/description for images and avatars.

### Test matrix

T1 fit math; T3 a11y; T4 gallery with cached/missing/corrupt images; T7 decode cost; T8 P-014.

### Gate

Every fit mode visually distinct; async pipeline tested; auditor sign-off.

---

## U4-B4 — ContentUnavailableView & empty states

- **Upstream:** `Screenbox.UI/Controls/ContentUnavailableView/**`, usages (7 files), `ErrorInfo.xaml`.
- **Rust:** `screenbox-ui::widgets::collections` (ContentUnavailableView substitute).
- **Contract:** `C-FB-ContentUnavailable` (L6).
- **Scope:** icon, title, message, action button, IsOpen entrance/exit transitions, layout caching, every empty-state
  text from resource keys.

### Tasks

1. **T-U4-B4-1** Enumerate every upstream empty state (page, text, action).
2. **T-U4-B4-2** Implement open/close transitions and cached wrapped text (P-034).
3. **T-U4-B4-3** AccessKit name/description and action.
4. **T-U4-B4-4** Wire each empty state to its page placeholder (integration in U7).

### Test matrix

T1 open/close state; T3 a11y; T4 gallery; T6 reduced motion; T8 P-034.

### Gate

Every upstream empty state accounted for; auditor sign-off.

---

## U4-B5 — Motion, transitions & theme tokens

- **Upstream:** `Screenbox/Assets/Animations/**`, `Screenbox/Themes/**`, `Screenbox.UI/Themes/**`, `contract7Present:BrushTransition` etc.
- **Rust:** `screenbox-ui::widgets::animation`, `screenbox-ui::{theme,tokens,typography}`.
- **Contract:** `C-MOTION-Tokens` (L6).
- **Scope:** every animation used by the UI (duration, easing, target) mapped to a token; theme resources light/dark/
  high contrast; typography styles; reduced motion; brush transitions; entrance/exit of every overlay.

### Tasks

1. **T-U4-B5-1** Extract every upstream animation/token with `file:line` and value.
2. **T-U4-B5-2** Build the token table (duration, easing, colour, radius, spacing, typography) in Rust.
3. **T-U4-B5-3** Map every component's transitions to tokens (no magic numbers).
4. **T-U4-B5-4** Reduced-motion policy: which animations collapse, which stay.
5. **T-U4-B5-5** Theme parity: light/dark/high-contrast values verified against upstream resources.
6. **T-U4-B5-6** Token conformance test: no hardcoded duration/colour in widget code.

### Test matrix

T1 token lookup; T2 token table completeness vs upstream; T3 theme switch; T4 reduced motion; T8 hardcoded-value regressions.

### Gate

Token table complete; no magic numbers; reduced motion verified; auditor sign-off.

---

## Phase U4 gate

U4-B1..B5 DONE; motion token table complete; theme matrix verified; user acceptance; `context/ui-design.md` § motion updated.