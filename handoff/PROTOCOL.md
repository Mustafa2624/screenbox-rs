# Handoff protocol

This is the resume-anywhere contract. Reading order: `AGENTS.md` → `context/CONTEXT.md` → this file →
`handoff/CURRENT.md` → `ui_plan/README.md`. A batch is not DONE until its handoff and context updates are written and
its `ui_plan` gate passes.

## 1. Files

| File | Role |
|---|---|
| `ui_plan/` | **The final work plan.** Master plan, protocol, test strategy, Linux requirements, contracts, phases, ledger. Governs all remaining work. |
| `handoff/CURRENT.md` | **Single live handoff.** What is being done / how / next. Overwritten when a batch completes or is blocked. |
| `handoff/phase-00.md` … `phase-10.md` | Historical per-phase ledger (P0–P5 delivered; P6 delivered, acceptance re-verified by `ui_plan`; P7–P10 frozen, superseded by `ui_plan` `COVERAGE-MAP.md`). `CURRENT.md` is live. |
| `handoff/PROTOCOL.md` | This schema and update procedure. |
| `Current batch/current_batch.md` | Working notes for the active batch (four sections). Cleared on completion. |
| `context/CONTEXT.md` + domain files | Durable verified facts. Index first, then only the domain files you need. |
| `Current batch/` legacy P6 records | Removed from the tree on 2026-12-23. Content is preserved in context-mode history; `ui_plan` U0-B3 recovers it or records the loss. |
| `Subagent findings/` | Independent thread reports (River Pilot reviewer threads write here or to the phase `DEFECTS.md`). |

## 2. Required sections in `handoff/CURRENT.md`

Every live handoff answers three questions explicitly:

1. **What is being done** — phase/batch/contract ID, objective, scope, plan link, status, dependencies.
2. **How it is being done** — ordered steps completed/in progress, source files consulted (with refs), commands,
   decisions, blockers, files changed, and the verification gate.
3. **What should be done next** — concrete next actions, the next contract/batch, gate commands, and what must be
   written before marking done.

Template:

```markdown
## <Phase/Batch/Contract ID> — <Name>

- **Status:** PENDING | IN_PROGRESS | DONE | BLOCKED
- **Completed:** <date or —>
- **Plan:** ui_plan/phases/<phase>/PHASE.md

### What is being done
### How it is being done
### What should be done next
```

## 3. `Current batch/current_batch.md` rule (mandatory working file)

Four sections, filled as work happens:

| Section | Contents |
|---|---|
| **i. Total Information** | Verified batch-level facts with `path:line` refs. |
| **ii. Information about specific file** | Per-file facts already extracted, keyed by path. |
| **iii. Design/Approach** | Every decision, written before coding and updated when it changes. |
| **iv. Read counter** | `path — count`, orientation only. |

Rules: write facts and decisions promptly; there is **no read limit** (the counter never gates a read); re-read when
notes are incomplete or wrong; never restart a design without a stated reason next to the old one; **clear the file
to its headings on batch completion** (durable facts move to `context/batch-log.md` and domain files).

## 4. Verification-first rule

Reading and compiling are not verification. A behaviour is verified only when it was exercised through the real code
path (unit test, `egui_kittest`/AccessKit test, or MCP-driven/injected input) **and** the result was observed and
recorded. The full evidence taxonomy and matrix are `ui_plan/TEST-STRATEGY.md`.

For UI: drive the running gallery through the `egui` MCP tools (`ui_attach` once, then `ui_widget_tree`, `ui_click`,
`ui_press_key`, `ui_type_text`, `ui_wait_for`, …). Do **not** create screenshot files or visual goldens (user rule):
report visual observations in chat.

## 5. UI inspection policy (MCP-first)

1. Use MCP for functional interaction: widget/accessibility tree, clicks, typing, keyboard navigation, focus,
   scrolling, menus/popups, resizing, state after interaction.
2. Start the gallery once, attach once, reuse it; reconnect only after a crash/restart/rebuild.
3. No screenshot files or visual goldens; the user reviews visuals.
4. MCP never replaces automated tests: unit, component, regression, integration, accessibility and scripted E2E all
   continue.
5. Controls must expose a meaningful AccessKit name, role, state and id. Fix missing accessibility information
   rather than using coordinates; never distort the architecture to make MCP testing easier.
6. Diagnose the exact blocker if MCP is unavailable; document it and fall back to automated tests plus a limited
   visual report. Never claim MCP verification without performing it.
7. Record per task: connected or not, pages/components inspected, interactions, observable results, limitations,
   automated tests run. Report functional and visual verification separately.

Environment setup lives in `context/testing-and-input.md` § "egui MCP inspection".

## 6. UI testing delegation (mandatory)

When the user asks to test, inspect or verify UI components or the Widgets Gallery, the responsible thread delegates
the **interactive** testing to an auditor thread in the phase warp (the `p6b2-problem-auditor` role; one-shot
`role: "reviewer"`, see `ui_plan/RIVER-PILOT.md`):

- spawn it for the requested scope, keep doing independent work, do not modify the components under inspection, and
  review its findings before declaring testing complete;
- delegate regression testing of fixes to the same thread (re-request reopens it);
- never claim a UI interaction passed from a build or unit test alone.

The auditor drives the running app via `egui` MCP, probes mouse/keyboard/focus/scroll/menus/popups and state
changes, reasons about implicit UX requirements, reports **confirmed / suspected / untested** separately, and must
not modify code. New findings go to the owning phase's `DEFECTS.md` and are append-only. Builds, tests and CI remain the main agent's job.

## 7. UI production-ready bar

A UI component is DONE only at its required level in `ui_plan/LEVEL-MATRIX.md`, meaning every mandatory contract box
(L0–L6) is evidenced, with zero open audit findings and completed code/test reviews. "Compiles and renders" is not
done. A user defect report reopens the contract: untick, fix, re-verify, re-tick.

## 8. Anti-thought-loop rule

1. Prefer upstream source and a quick experiment (test, probe) over re-reading everything.
2. Resolve open questions with an explicit decision written into `current_batch.md` § iii and the owning module doc.
3. Write code in dependency order (leaf types → traits → services → doubles → tests), compiling as you go.
4. From the first error on, the compiler and tests are the source of truth.
5. Never restart a design without a stated reason next to the old decision.

## 9. Update rules

1. **Start of batch/contract** — set it `IN_PROGRESS` in `ui_plan/LEDGER.md` and the phase file; rewrite
   `handoff/CURRENT.md` from the template; clear `current_batch.md` to its headings.
2. **During** — keep `CURRENT.md` truthful when work pauses (tasks done, immediate next step). Keep
   `current_batch.md` current: facts in i/ii, decisions in iii, reads in iv.
3. **End of batch** (only after the gate passes):
   - append a structured entry to `context/batch-log.md` (ID, date, plan link, facts with refs, evidence, artifacts,
     follow-ups);
   - promote durable facts to the relevant domain context file;
   - complete the contract evidence and the auditor/reviewer sign-offs;
   - update `ui_plan/LEDGER.md` and the phase file status;
   - write the completed summary into `handoff/phase-XX.md` if the phase belongs to the old ledger, and overwrite
     `handoff/CURRENT.md` with the next unit's handoff;
   - clear `current_batch.md` to its headings.
4. **Blocked** — mark `BLOCKED` in the ledger and `CURRENT.md`; state the exact blocker, attempts and what unblocks it.
5. **Facts only in context** — verified facts with source refs and measured numbers; guesses stay in handoff open
   questions.
6. **Read-only reference** — never modify `/home/zain/Projects/screenbox`; all work is in this workspace.
7. **Stale detection** — a reference to a missing file/command is fixed before proceeding.

## 10. Quick resume checklist

```sh
cd ~/Projects/screenbox-rs
cat AGENTS.md
cat context/CONTEXT.md
cat handoff/PROTOCOL.md
cat handoff/CURRENT.md
cat Current batch/current_batch.md
cat ui_plan/README.md              # then the active phase and contract
# optional: upstream source graph
cd ~/Projects/screenbox && graphify query "<question>"
```

## 11. Linux-specific rules

The target is Linux (Wayland first-class, X11 fallback), not a Windows emulation. The cross-cutting checklist, the
Windows-surface disposition table and the deviation register are `ui_plan/LINUX-SPECIFIC.md`. No Windows-only
extras are ported. Platform deviations need written approval.

## 12. Component resemblance rules

The active rules are the contracts under `ui_plan/contracts/` and the parity workflow in `ui_plan/PROTOCOL.md`.
Resemblance comparisons use the `compare resemblance/` images directly. Execution runs in River Pilot
(`ui_plan/RIVER-PILOT.md`): contracts, builders, auditors and reviewers are threads in phase warps.