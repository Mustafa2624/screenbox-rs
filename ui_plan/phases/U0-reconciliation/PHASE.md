# Phase U0 — Reconciliation, contracts & parity harness

**Part:** I (compare & fix) · **Status:** PENDING · **Depends on:** nothing (first UI phase)
**Upstream spec:** `/home/zain/Projects/screenbox` @ `e267e222`

**Goal:** establish the ground truth and the machinery. This phase changes no UI behaviour: it inventories both
sides, triages the existing mess into contracts, assigns required levels, and builds the test/traceability harness
every later phase depends on.

**Exit criteria:** every upstream control mapped to a Rust owner or approved substitute; every legacy finding and
ledger box classified; every component has a contract with a required level; traceability tooling self-tested and
wired into CI; the user approves the level matrix.

| Batch | Name | Depends on | Status |
|---|---|---|---|
| U0-B1 | Upstream UI inventory & usage graph | — | PENDING |
| U0-B2 | Built UI inventory & API map | — | PENDING |
| U0-B3 | Component diff & defect triage | U0-B1, U0-B2 | PENDING |
| U0-B4 | Contract authoring & required-level matrix | U0-B3 | PENDING |
| U0-B5 | Test harness & traceability gate | U0-B1..B4 | PENDING |

---

## U0-B1 — Upstream UI inventory & usage graph

- **Depends on:** none
- **Upstream source map:** `Screenbox/Pages/**/*.xaml(.cs)`, `Screenbox/Controls/**`, `Screenbox.UI/Controls/**`,
  `Screenbox/Styles/**`, `Screenbox/Templates/**`, `Screenbox/Flyouts/**`, `Screenbox/Dialogs/**`,
  `Screenbox/Behaviors/**`, `Screenbox/Strings/en-US/**`, `Screenbox/Assets/{Icons,Fonts,Animations}/**`,
  `Screenbox.Core/ViewModels/**`.
- **Outputs:** `ui_plan/generated/upstream-usage.md` (machine-generated), `ui_plan/generated/upstream-controls.md`,
  `ui_plan/generated/upstream-strings.md`, `ui_plan/generated/upstream-icons.md`,
  `ui_plan/generated/upstream-windows-surfaces.md`.

### Tasks

1. **T-U0-B1-1 XAML element scan.** Parse every upstream XAML file and record, per file: element tree with
   `file:line`, custom tags, `VisualStateManager` groups/states, resources referenced, bindings, `AutomationProperties`,
   `x:Name`s. No hand transcription.
2. **T-U0-B1-2 Page placement map.** For each of the 25 pages + MainPage: layout regions (nav, titlebar, content,
   command bar, flyouts/dialogs), which controls appear, and in which container. Record `file:line`.
3. **T-U0-B1-3 Control dossiers (upstream side).** For each `Screenbox/Controls` and `Screenbox.UI/Controls` entry:
   instances, templates, code-behind handlers, dependency properties, automation peer, resources.
4. **T-U0-B1-4 String inventory.** Every `x:Uid`/resource key used by the UI, with en-US text and `file:line`.
5. **T-U0-B1-5 Icon and asset inventory.** Every icon/font/animation referenced by a control or page, with source.
6. **T-U0-B1-6 Behaviour inventory.** Every `Behaviors/**` class: attached target, event, effect, where used.
7. **T-U0-B1-7 Unmapped-tag blocker list.** Every custom tag with no owner in `UPSTREAM-MAP.md`.
8. **T-U0-B1-8 Windows-surface audit.** Enumerate every Windows-only chrome element, API, service and asset in
   upstream UI (caption buttons, snap layouts, WinRT, KnownFolders, SMTC, Xbox paths, Segoe UI) and classify each as
   `CORE` (needs a Linux implementation/substitute) or `EXTRA` (Windows-only, not ported). Extras get an out-of-scope
   deviation and no substitute. Every row is `substitute`, `not ported` or `approved deviation`; unmapped rows block.

### Verification (this batch is analysis)

- Cross-check the script output with an independent method (raw grep counts) and record both numbers; resolve every
  mismatch.
- Spot-check 10 random tags by hand against upstream source and record the check.
- `individual-parity-checker` reviews the generated inventory against upstream and signs off.
- Zero unmapped tags, or each is listed as a blocker with a decision needed from the user.

### Gate

Inventory files generated, verified, signed off; counts reconciled; blockers listed.

---

## U0-B2 — Built UI inventory & API map

- **Depends on:** none (may run in parallel with U0-B1)
- **Source map:** `crates/screenbox-ui/src/**`, `crates/screenbox-app/src/**`, `crates/screenbox-app/src/pages/**`,
  the Widgets Gallery entry point, `tests/golden/**` (historical only), `context/ui-design.md`.
- **Outputs:** `ui_plan/generated/built-ui-inventory.md`.

### Tasks

1. **T-U0-B2-1 Widget registry.** Enumerate every public widget/type: module, function, role, upstream counterpart
   (from UPSTREAM-MAP), and whether it is production code or a substitute.
2. **T-U0-B2-2 Shell and page map.** `screenbox-ui::shell` modules, `screenbox-app::{routes,page_stack,shell,
   window,search_binding,winit_host}`, `pages/mod.rs` placeholder table: what is real and what is a placeholder.
3. **T-U0-B2-3 Test inventory.** Every existing UI test: name, module, what it asserts, which upstream behaviour it
   covers, and whether it is a rendering-only test.
4. **T-U0-B2-4 Gallery inventory.** Every gallery page and control demo, with the widget it exercises.
5. **T-U0-B2-5 API consumers.** Which downstream P7 pages/ViewModels call which widget APIs; list the merge points.
6. **T-U0-B2-6 Orphans and duplications.** Rust widgets with no upstream owner; upstream controls with two Rust
   implementations; dead code.

### Verification

- `rust-code-reviewer` reviews the generated map against the source; every mismatch resolved.
- Every entry has a file path; no entry from memory.

### Gate

Built inventory complete; orphan/duplicate list reviewed; merge points listed.

---

## U0-B3 — Component diff & defect triage

- **Depends on:** U0-B1, U0-B2
- **Inputs (the mess):** the P6 acceptance material, **removed from the tree on 2026-12-23**: `P6-B2_Problems.md`
  (34 findings: P-001..P-034; 11 CONFIRMED, 23 SUSPECTED), `P6-B4_Problems.md`, `ui_components.md` (273 ticked /
  289 unticked boxes; DEF-001..040, DEF-022 open). Recover it from the context-mode index/history if available;
  otherwise re-audit from the code and record the loss. `Subagent findings/` is currently empty.
- **Output:** `Current batch/parity-triage.md` + a row per item in the owning contract.

### Tasks

1. **T-U0-B3-1 Import legacy items.** Normalize every P-0xx, DEF-0xx and unticked box into an item record: id, text,
   component, severity, classification, status claimed, evidence claimed.
2. **T-U0-B3-2 Verify each item against the current code.** For each: reproduce (test or gallery), or mark
   `NOT-REPRODUCED` with the attempt recorded. No item is closed by assumption.
3. **T-U0-B3-3 Classify.** FIXED (has a regression test), OPEN (goes into a contract), MOOT (component removed or
   replaced), DEVIATION (approved), DUPLICATE (merge into another id).
4. **T-U0-B3-4 Reconcile the ledger.** For every ticked box: is its evidence real and still passing? For every
   unticked box: does it map to a contract item? Record the mapping.
5. **T-U0-B3-5 Reconcile P6-B4 and the handoff status.** The handoff claims P6-B3/B4 DONE and P7-B1 IN_PROGRESS;
   record which claims are backed by evidence and which are not.

### Verification

- If the legacy material was recovered, counts must balance: `34 = fixed + open + moot + deviation + duplicate`
  and `562 boxes = mapped + moot + deviation`. If it was lost, the re-audit findings become the new baseline and the
  loss is recorded.
- Every FIXED item names its regression test; every OPEN item names its contract.
- The triage is reviewed by `p6b2-problem-auditor` and the user.

### Gate

Zero unclassified items; the true open count is known and written down; the user has seen it.

---

## U0-B4 — Contract authoring & required-level matrix

- **Depends on:** U0-B3
- **Format:** `ui_plan/contracts/TEMPLATE.md`
- **Output:** one contract per upstream control (or substitute) under `ui_plan/contracts/<area>/`, plus
  `ui_plan/LEVEL-MATRIX.md`.

### Tasks

1. **T-U0-B4-1 Contract stubs.** Create a contract for every component in the upstream map: identity, upstream refs,
   instances, required level, owning phase/wave.
2. **T-U0-B4-2 Assign required levels.** Apply the MASTER-PLAN formula: L6 if a later phase consumes it, L3 if
   foundation-visible, L1 for placeholders. Record the consuming phase for every component.
3. **T-U0-B4-3 Seed from triage.** Every OPEN legacy item becomes a checklist item with its legacy id.
4. **T-U0-B4-4 Dependency ordering.** Order contracts by upstream dependency (shell -> collections -> inputs/dialogs
   -> feedback -> player) and by P7 consumption.
5. **T-U0-B4-5 Lock.** `individual-parity-checker` reviews the stubs for upstream completeness; the user approves the
   level matrix.
6. **T-U0-B4-6 Seed the Linux deviation register.** Every platform substitute found in U0-B1 gets a row in
   `LINUX-SPECIFIC.md` §10 and in its contract, including the approved close-only titlebar.

### Verification

- Every component has exactly one contract; every contract has a level and a phase; no level is assigned without the
  formula and its consuming phase written next to it.
- Legacy OPEN items all appear in exactly one contract.

### Gate

Level matrix approved by the user; contracts locked.

---

## U0-B5 — Test harness & traceability gate

- **Depends on:** U0-B1..B4
- **Outputs:** `scripts/check_ui_traceability` (implementation language already used in repo scripts), kittest/AccessKit
  helpers, MCP runbook in `ui_plan/TEST-STRATEGY.md` or `context/testing-and-input.md`, CI wiring.

### Tasks

1. **T-U0-B5-1 Traceability checker.** Parse contract item ids and test annotations (`// contract: <ID>`); fail on
   missing tests, orphan tests, ticks without passing tests. Self-test with fixtures covering each failure mode.
2. **T-U0-B5-2 AccessKit helpers.** Shared query helpers for role/name/value/state assertions in `egui_kittest`.
3. **T-U0-B5-3 Injected-input harness.** Deterministic gallery scenarios for pointer, keyboard, gamepad, hold, drag,
   timer cases; fast clock; isolated state.
4. **T-U0-B5-4 MCP runbook.** Exact procedure to attach to the gallery, query the tree, act, wait, and record evidence
   for a contract item.
5. **T-U0-B5-5 Mutation-check procedure.** How to disable a behaviour and prove its test fails; recorded template.
6. **T-U0-B5-6 CI wiring.** Traceability + UI tests run in the project's CI; failures block.

### Verification

- The checker has a red test for each failure mode and a green test on the initial contract set.
- Helpers are themselves tested.
- `test-quality-auditor` reviews the harness.

### Gate

Harness merged; traceability green; documented runbook; CI wired.

---

## Phase U0 gate

- U0-B1..B5 DONE.
- Upstream inventory and built inventory verified and reviewed.
- Triage balanced; true open count recorded; user informed.
- Contracts locked with levels; level matrix approved.
- Traceability tooling self-tested and in CI.
- `handoff/CURRENT.md` and `ui_plan/README.md` updated with the U0 outcome.