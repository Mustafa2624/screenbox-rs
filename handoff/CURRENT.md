# Current handoff

**Updated:** 2026-12-23
**Project:** Screenbox → Linux (Rust) port, workspace `/home/zain/Projects/screenbox-rs`
**Reference:** `/home/zain/Projects/screenbox` @ `e267e222` (GPL-3.0, read-only)
**Active plan:** `ui_plan/` (the final plan for all remaining work)
**Executor:** River Pilot (`ui_plan/RIVER-PILOT.md`) — threads in phase warps, reviewer threads, gates via **Needs you**
**Active phase:** `U0` — Reconciliation, contracts & parity harness (`PENDING`)
**Previous work:** P6 UI foundation delivered (finished 2026-12-23). Its acceptance is **not trusted**: U0-B3
re-verifies the legacy findings and ledger against the code before anything is declared done. The legacy P6
acceptance files were removed from the tree on 2026-12-23; U0-B3 recovers what it can and records the loss.
**Frozen:** P7+ implementation (do not resume until the `ui_plan` gate for the components it consumes).

## What is being done

Adopting `ui_plan/` and starting U0. U0 changes no UI behaviour: it inventories upstream and the built UI, triages the
legacy P6 findings and ledger boxes into contracts, assigns required levels, and builds the traceability/test harness
every later phase depends on.

## How it is being done

- The guidance files were realigned on 2026-12-23: `AGENTS.md` is the entry point, `context/CONTEXT.md` the facts
  index, `handoff/PROTOCOL.md` the execution protocol, this file the live state, and `ui_plan/` the work plan.
- `plan/phase-06..10` are historical; `ui_plan/COVERAGE-MAP.md` proves every old batch is DONE or absorbed.
- U0 batches: U0-B1 upstream inventory, U0-B2 built-UI inventory, U0-B3 diff & defect triage, U0-B4 contracts &
  level matrix, U0-B5 test harness & traceability gate.

## What should be done next

1. User approves adopting `ui_plan/`.
2. Start U0-B1 and U0-B2 (independent, can run in parallel).
3. Then U0-B3 (triage), U0-B4 (contracts), U0-B5 (harness).
4. Gate: U0 gate in `ui_plan/phases/U0-reconciliation/PHASE.md`.

No batch is active until step 2 starts; update this file and `ui_plan/LEDGER.md` when it does.