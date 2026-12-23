# Coverage map — old plan -> ui_plan

This map proves that `ui_plan/` is exhaustive: every batch of the old plan that is not already DONE has a destination
here. If a batch appears in `plan/` but not in this table, that is a blocker to fix before `ui_plan/` is adopted.

Rule: `plan/phase-06..10` are historical after adoption. New work is scheduled in `ui_plan/` only (PROTOCOL §11).

## Phase 6 — UI foundation

| Old batch | Old status | Destination | Notes |
|---|---|---|---|
| P6-B1 Design tokens, typography, icons & theme | DONE | U4-B5 (re-verify) | tokens re-derived from upstream during U4-B5 |
| P6-B2 Fluent component library | NOT ACCEPTED | U0-B3 triage -> U1..U4 contracts | 34 findings + 289 unticked boxes are triaged in U0-B3 |
| P6-B3 Input system, accelerators & gestures | DONE | U1-B5, U3-B* (re-verify), U9-B2 | input registry re-verified against upstream |
| P6-B4 Navigation shell, page stack & window modes | DONE | U1-B1..B4, U6-B2 (re-verify) | shell behaviour re-verified |

## Phase 7 — Pages and features

| Old batch | Destination |
|---|---|
| P7-B1 Startup wiring, shell & notifications (frozen) | U6 (all batches) |
| P7-B2 Home page & recent cards | U7-B1 |
| P7-B3 Video library pages | U7-B2 |
| P7-B4 Music library pages | U7-B3 |
| P7-B5 Playlists pages & dialogs | U7-B4 |
| P7-B6 Search experience | U7-B5 |
| P7-B7 Network page & streaming | U7-B6 + U10-B3 |
| P7-B8 Play queue UI | U7-B7 |
| P7-B9 Settings page | U8-B1 |
| P7-B10 Player page & playback surface | U8-B2 |
| P7-B11 Player controls, pickers & OSD | U8-B3 |
| P7-B12 Player menus, dialogs & actions | U8-B4 |
| P7-B13 Visualizer & Lively-equivalent backgrounds | U5-B6 (visualizer) + U8-B5 (Lively/Xbox extras: not ported) |

## Phase 8 — Platform integration

| Old batch | Destination |
|---|---|
| P8-B1 MPRIS2 & media transport | U10-B1 |
| P8-B2 Desktop integration & file associations | U10-B2 |
| P8-B3 Network shares & remote browsing | U10-B3 |
| P8-B4 Casting & renderer discovery | U10-B4 |

## Phase 9 — Verification and hardening

| Old batch | Destination | Notes |
|---|---|---|
| P9-B1 Full test-suite port & coverage gate | U11-B1 | |
| P9-B2 Manual-input E2E suite & visual goldens | U11-B2 | visual goldens are NOT produced (user rule); no-screenshot policy recorded |
| P9-B3 Performance & memory verification | U11-B4 | |
| P9-B4 Stability, fuzzing, accessibility & i18n audit | U11-B3 + U10-B5 | a11y/i18n in U11-B3; stability/soak in U11-B4 |

## Phase 10 — Packaging and release

| Old batch | Destination |
|---|---|
| P10-B1 Release builds, packaging & distribution | U12-B1 + U12-B2 |
| P10-B2 Documentation, migration notes & closeout | U12-B3 + U12-B4 |

## Additions that were not in the old plan

- U0-B1/B2 inventory of both sides, U0-B4 contract system, U0-B5 traceability harness.
- U9-B1 DnD, U9-B3 mini-player/PiP, U9-B5 cross-page flows.
- U10-B5 display inhibitor (was a P4-B5 stub).
- U11-B6 acceptance dossier; U12-B4 final acceptance.

## Counts

Old batches in phases 6-10: 4 + 13 + 4 + 4 + 2 = 27. Mapped: 27. Unmapped: 0.