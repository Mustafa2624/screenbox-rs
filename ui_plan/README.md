# ui_plan/ — the final plan for completing the Screenbox → Linux port

This folder is the **last plan**. When the AI finishes it, the project is complete: every UI surface is at parity
with upstream, the UI is integrated with the real backend, the platform services are implemented, everything is
verified, and the app is packaged, installed and accepted.

It supersedes the remaining work of `plan/phase-06-ui-foundation.md`, `plan/phase-07-pages-and-features.md`,
`plan/phase-08-platform-integration.md`, `plan/phase-09-verification-hardening.md` and
`plan/phase-10-packaging-release.md`. Those files become historical; `ui_plan/COVERAGE-MAP.md` proves every one of
their batches is either already DONE or absorbed by a phase here.

## Why a new plan

The original phase 6 was an outcome ("build the UI foundation"), not a unit of work. An agent could always stop at
"it renders and looks close". This plan decomposes work into **component contracts**: every sub-component, state and
behaviour is enumerated from upstream before code is written, and nothing is "done" without evidence.

## Structure

```
ui_plan/
  README.md              this file
  MASTER-PLAN.md         strategy, principles, completion ladder, scope matrix, gates
  PROTOCOL.md            how to execute: contract lifecycle, evidence, defects, deviations, finality
  TEST-STRATEGY.md       the test taxonomy and what must be tested at every level
  UPSTREAM-MAP.md        upstream UI inventory and component -> phase assignment
  LINUX-SPECIFIC.md      Linux target requirements: compositors, portals, IME, a11y, deviations register
  COVERAGE-MAP.md        old plan batch -> ui_plan destination (proves nothing is left outside)
  RIVER-PILOT.md         how the plan executes in River Pilot: threads, warps, roles, starting command
  LEDGER.md              live status of every phase/batch and component
  LEVEL-MATRIX.md        component -> required level -> consuming phase (filled by U0-B4)
  generated/             machine-generated inventories (U0-B1/B2); never hand-edited
  contracts/
    TEMPLATE.md          the mandatory component contract (dossier) format
  phases/
    U0-reconciliation/PHASE.md
    U1-shell-navigation/PHASE.md
    U2-collections-items/PHASE.md
    U3-inputs-menus-dialogs/PHASE.md
    U4-feedback-media-motion/PHASE.md
    U5-player-surface/PHASE.md
    U6-shell-startup-integration/PHASE.md
    U7-library-discovery-pages/PHASE.md
    U8-player-settings-pages/PHASE.md
    U9-cross-surface-integration/PHASE.md
    U10-platform-services/PHASE.md
    U11-verification-hardening/PHASE.md
    U12-release-acceptance/PHASE.md
```

## Three parts

- **Part I — Compare & fix (U0–U5):** compare the built UI against upstream, component by component, repair or
  complete it to its required level. No new feature work.
- **Part II — Integration (U6–U10):** wire the repaired components into real pages, ViewModels and services, then
  complete the Linux platform services behind them.
- **Part III — Verification & release (U11–U12):** prove the whole app, then package, document and accept it.

## How to use it

The plan runs in River Pilot (see `RIVER-PILOT.md` for the starting command and the thread/warp model).

1. Read `MASTER-PLAN.md` and `PROTOCOL.md`.
2. Start it as a River Pilot thread in that phase's warp (see `RIVER-PILOT.md`). Take the first batch in the first
   phase whose status is not `DONE`, in order.
3. Follow the batch's contract and test requirements exactly; update its status file.
4. Stop at the batch gate, record the evidence, then continue only if the gate passes.
5. Finished `ui_plan/` = finished project.

Status legend: `PENDING` · `IN_PROGRESS` · `BLOCKED` · `DONE` (every contract box at the required level is evidenced
and reviewed).

## Non-negotiables

- Upstream `/home/zain/Projects/screenbox` @ `e267e222` is the only spec for behaviour.
- No behaviour from memory; every requirement cites upstream `file:line` or a `compare resemblance/` image.
- No screenshot files or visual goldens: visual observations are described in chat and reviewed by the user.
- Automated tests are mandatory; MCP gallery runs supplement them, never replace them.
- A component is never marked done from compilation, rendering or code reading.
- Nothing is left outside this folder: new work is added here and to `COVERAGE-MAP.md`.
- Windows-only extras that do not contribute to the app are not ported (Lively wallpaper, Xbox shell paths,
  taskbar/jump-list integration); they are recorded as out-of-scope deviations.