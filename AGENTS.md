# Agent instructions — Screenbox → Linux (Rust) port

Workspace: `/home/zain/Projects/screenbox-rs` · Upstream reference: `/home/zain/Projects/screenbox` @ `e267e222`
(read-only, GPL-3.0) · Target: Linux, Wayland first-class, X11 fallback.

## Start here: the guidance tree

Read in this order. Each file says when to go deeper; do not skip, and when two files conflict, the higher one wins.

1. **`AGENTS.md`** (this file) — the non-negotiable rules.
2. **`context/CONTEXT.md`** — verified-facts index. Open only the domain file the current work needs.
3. **`handoff/PROTOCOL.md`** — how work, handoff and context updates are executed.
4. **`handoff/CURRENT.md`** — what is happening right now.
5. **`ui_plan/README.md` → `ui_plan/MASTER-PLAN.md` → the active phase's `PHASE.md` → the component contract →
   `Current batch/current_batch.md`** — the work itself.

`ui_plan/` is the final plan for all remaining work. `plan/phase-06..10` are historical: never schedule work from
them. `plan/phase-00..05` describe already-delivered backend batches.

## Hard rules

1. **Upstream is the spec.** Every requirement cites upstream `file:line` or a `compare resemblance/` image. Never
   invent behaviour and call it parity. Platform differences are recorded deviations (`ui_plan/LINUX-SPECIFIC.md`).
2. **`ui_plan/` governs.** Work one component contract at a time. Contract first, code second. Implement its
   checklist exactly: less is incomplete, more is an unapproved deviation. Stop when the checklist ends.
3. **Done is evidenced.** Never tick a box from compilation, rendering or code reading. Evidence types are defined in
   `ui_plan/PROTOCOL.md`; a batch gate requires 100 % traceability.
4. **Verify by running.** Automated tests are mandatory; MCP-driven gallery runs supplement them, never replace them.
   Do **not** create screenshot files or visual goldens: describe visual observations in chat for the user to review.
5. **PASS/CORRECT requires tests *and* user verification.** Passing tests alone is not acceptance.
6. **Roles are separated.** The plan runs in River Pilot (`ui_plan/RIVER-PILOT.md`): one thread per contract in
   a phase warp. A parity thread writes contracts before building; a builder thread implements them; an auditor
   thread (`role: reviewer`) independently tests the UI after building and must not modify code; code-review and
   test-audit threads review changes. Interactive UI testing requested by the user is delegated to the auditor
   thread. OpenCode-style subagent names in the plan mean "a thread with that role".
7. **Linux is the target, not an emulation of Windows.** No Windows-only extras (Lively wallpaper, Xbox shell,
   taskbar integration). Use freedesktop interfaces: XDG dirs/portals, D-Bus, MPRIS, Wayland/X11.
8. **`Current batch/current_batch.md` is the batch's working memory** (four sections: Total Information /
   Information about specific files / Design-Approach / Read counter). Fill it as you work; clear it to its headings
   at batch completion. Durable facts go to `context/batch-log.md` and the domain files.
9. **Never re-derive a recorded design** without a stated reason written next to the old decision (compile/test
   failure, failed verification, or new information).
10. **Stop at the batch gate**, update `ui_plan/LEDGER.md`, `handoff/CURRENT.md` and the context files, then continue
    only if the gate passes.

## Where things live

| Path | Role |
|---|---|
| `AGENTS.md` | Entry point and hard rules (this file). |
| `context/CONTEXT.md` | Facts index; domain files hold durable reference knowledge. |
| `handoff/PROTOCOL.md` | Detailed execution, handoff and context protocol. |
| `handoff/CURRENT.md` | Current state: what is being done, how, next. |
| `ui_plan/` | The final work plan: master plan, protocol, test strategy, Linux requirements, contracts, phases, ledger, and `RIVER-PILOT.md` (how the plan executes in River Pilot). |
| `Current batch/current_batch.md` | Working notes for the active batch. |
| `Current batch/` | `current_batch.md` is the active working memory. Legacy P6 ledgers were removed from the tree on 2026-12-23; their recorded content lives in the context-mode history and is used by U0-B3 where recoverable. |
| `Subagent findings/` | Reports written by River Pilot reviewer threads. |
| `plan/phase-00..05` | Delivered backend plan (history). |
| `plan/phase-06..10` | Historical; superseded by `ui_plan/COVERAGE-MAP.md`. |

## Knowledge from the past: keep vs quarantine

The context domain files are the project's long-term memory and contain two kinds of knowledge. Treat them
differently:

- **Keep and trust (facts):** upstream architecture and ADRs, playback contracts, database schema, settings keys,
  Fluent tokens, localization counts, measured performance, environment/tooling facts, and lessons that were
  verified by running the code.
- **Quarantine (historical process claims):** statements about which batch was active, which ledger was the bar,
  what was "done", or how the old UI phase was run. They describe the past, not instructions. Never repeat old
  behaviour because an old file says so.
- **Conflict rule:** `ui_plan/` wins over any old status or UI process claim. Correct the stale context file in the
  same change instead of following it.

## Tool rule

Builds run in the shell tool; everything else can be done in context-mode. Use the UI skills (`egui`, `egui-review`,
`egui-kittest`, `egui-ui-design`, `eframe-project`, `egui-profiler`, `rustport`) for UI work.