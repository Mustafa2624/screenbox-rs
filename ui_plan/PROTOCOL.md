# Execution protocol

Rules for anyone (agent or human) working a `ui_plan/` batch. They are deliberately procedural: the old failure was
not a lack of effort, it was a lack of bounded units.

## 1. Source of truth

1. Upstream literal code: `/home/zain/Projects/screenbox` @ `e267e222` (read-only).
2. `compare resemblance/` images (upstream visuals).
3. The contract file of the component being worked on.
4. This protocol and `TEST-STRATEGY.md`.

If these disagree, upstream code wins; if the contract disagrees with upstream, the contract is wrong and must be
reopened (with the upstream reference written next to the change).

## 2. Contract lifecycle

```
DRAFT -> LOCKED -> IN_PROGRESS -> AUDITED -> DONE
                    ^            |
                    |            v
                    +--- REOPENED (audit finding, user report, upstream discovery)
```

- **DRAFT:** the parity thread (`individual-parity-checker` role) writes it from upstream. Open questions are
  allowed here.
- **LOCKED:** the parent reviews and locks it. Scope is now fixed.
- **IN_PROGRESS:** the builder implements it. It may not edit the contract.
- **AUDITED:** the auditor thread (`p6b2-problem-auditor` role, one-shot reviewer) has independently verified it.
  Findings are appended, never erased.
- **DONE:** all boxes evidenced, all findings closed, code and test reviews done.
- Changing a LOCKED contract requires: the reason (compile/test failure, failed verification, new information from
  upstream), the upstream reference, and the approval, all written next to the change.

## 3. Per-component loop

Execution runs in River Pilot (`ui_plan/RIVER-PILOT.md`): threads in a phase warp, one thread per role.

1. Pick the next component from the phase's batch table.
2. **Parity thread** writes/updates the contract: anatomy, states, behaviours, data contract, a11y, strings, tokens.
3. The coordinating thread reviews the contract: every item must have an upstream reference and an evidence field.
   Lock it (the River Pilot `plan` skill's authorization gate: no implementation before the user authorizes).
4. **Builder thread** implements. Reuse existing code when it already matches; repair it when it doesn't. Do not
   rewrite for style. One writer per worktree.
5. The builder writes tests before ticking boxes. Run: unit, property, kittest.
6. Drive the UI where a state cannot be proven by a test alone: run the Widgets Gallery (or app scenario) and use the
   `egui` MCP tools (`ui_attach`, `ui_widget_tree`, `ui_click`, `ui_press_key`, `ui_type_text`, `ui_wait_for`, …).
   Record what was observed in the contract's evidence field.
7. **Auditor thread** (`role: reviewer`, one-shot) independently tests the component against upstream. Every finding is
   appended to the phase's `DEFECTS.md` with: severity, classification, requirement source, actual, reproduction,
   evidence, status. It must not modify code.
8. The builder fixes findings. A fix needs a regression test named after the finding.
9. **Code review thread** and **test audit thread** (`role: reviewer`) review the change.
10. Tick boxes, set the component DONE, update `ui_plan/LEDGER.md` and the batch table.

## 4. Defects

- Defect logs are append-only: `ui_plan/phases/U*/DEFECTS.md`. Never erase an earlier entry; append a resolution.
  Logs are **archived, never deleted**, when a batch or phase completes. (The P6 logs were removed from the tree on
  2026-12-23; that is exactly what this rule prevents.)
- A user defect report reopens the affected contract boxes: untick, fix, re-verify, re-tick.
- A defect without a reproduction is `SUSPECTED`; it must be reproduced or closed as `NOT-REPRODUCED` with the
  attempt recorded.
- Severity: blocker / high / medium / low. Classification: Incorrect (upstream parity), Incomplete, UX gap,
  Accessibility, Performance, Test gap.

## 5. Evidence

Every ticked box carries exactly one evidence entry, in one of these forms:

- `test: <crate>/<module>::<test_name>` (automated, preferred)
- `e2e: <scenario id> step <n>` (injected input, recorded transcript)
- `a11y: <query> -> <expected node>` (AccessKit tree)
- `perf: <benchmark> <metric>` (recorded number)
- `user: <date> <what was reviewed>` (visual acceptance by the user)

Rules: no evidence field may be empty; a test name must exist and pass; a MCP observation must say what was
observed; a user review must be explicit.

## 6. Deviations

Allowed only when upstream cannot be reproduced on Linux (platform-specific surface, missing compositor capability,
missing hardware). A deviation entry records: item, upstream behaviour, Linux substitute, reason, owning phase,
approval. Unapproved deviations are defects. The Linux deviation register in `LINUX-SPECIFIC.md` §10 is the seed;
   every new deviation is appended there and in the owning contract.

## 7. Scope and stop rules

- The contract is the ceiling and the floor. Implementing less is incomplete; implementing more is an unapproved
  deviation.
- The builder stops when the checklist is exhausted. Newly discovered upstream behaviour goes back to the parity
  checker to extend the contract, then is scheduled; it is not implemented on the spot.
- One contract at a time. No two agents edit the same contract.
- If an item is ambiguous, block the contract and ask. Do not guess.

## 8. Verification rules

- `PASS/CORRECT` requires all predefined tests **and** user verification.
- MCP inspection supplements tests; it never replaces them.
- No screenshot files or visual goldens. Visual comparison is described in chat and reviewed by the user.
- Test quality is audited: a test that still passes when the behaviour is removed is itself a defect.

## 9. Naming

- Contract: `ui_plan/contracts/<area>/<component>.md`, id `C-<AREA>-<COMPONENT>` e.g. `C-NAV-NavigationView`.
- Contract item: `<contract id>-<3 digits>` e.g. `C-NAV-NavigationView-014`.
- Test: `u<phase>_b<batch>_<component>_<behaviour>` and annotated `// contract: C-NAV-NavigationView-014`.
- Defect: `UD-<phase>-<number>` (UI defect). Legacy `P-0xx` / `DEF-0xx` ids stay valid and are cross-referenced.
- Thread: one thread per role per contract in the phase warp, titled `<Phase> <Component> <Role>` (e.g. `U1 NavigationView Builder`).

## 10. Status updates

After every batch: update the batch table in its `PHASE.md`, the component rows in `ui_plan/LEDGER.md`,
`handoff/CURRENT.md`, and the domain context files (`context/ui-design.md`, `context/batch-log.md`,
`context/testing-and-input.md`). Batch completion clears `Current batch/current_batch.md` back to its headings.

## 11. Finality and coverage

- `ui_plan/` is the **last plan** for this project. Completing U12-B4 means the port is complete.
- Every remaining batch of `plan/` phases 6-10 must have a row in `COVERAGE-MAP.md`. An unmapped batch is a blocker.
- After adoption, `plan/phase-06..10` are historical: never schedule new work from them.
- If work is discovered outside `ui_plan/` (a missing upstream behaviour, a platform dependency, a packaging task),
  it is added to the relevant `ui_plan` phase and to `COVERAGE-MAP.md` with its upstream reference. Nothing is left
  outside the folder.
- Completion is `ui_plan/ACCEPTANCE.md` signed in U12-B4; the LEDGER must show every phase DONE.
