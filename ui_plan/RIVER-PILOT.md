# Executing `ui_plan/` with River Pilot

River Pilot (Apache-2.0, `riverai-org/river-pilot`) is the harness that runs this plan. Each piece of work is a
**thread**: an agent with its own conversation, folder/git worktree, scratchpad, plans and pull requests. Threads
run in the daemon, outlive the window, and resume after a restart. A **warp** groups the threads of one effort;
threads delegate to each other, and a `role: "reviewer"` thread is a one-shot independent reviewer.

## Model of this project in River Pilot

| River Pilot concept | Use here |
|---|---|
| Workspace / working folder | `/home/zain/Projects/screenbox-rs` (the port repo) |
| Thread | One contract (or one page batch). Own conversation, own worktree/branch, own PR. |
| Warp | One `ui_plan` phase: `U0-Reconciliation`, `U1-Shell`, `U2-Collections`, … Each phase is a warp. |
| Contract thread | The builder for one component: implements its checklist, writes tests, records evidence. |
| Parity thread | `individual-parity-checker` role: writes/extends the contract dossier from upstream before code. |
| Auditor thread | `role: "reviewer"` (one-shot): independently tests the UI against upstream; must not edit code; findings to `DEFECTS.md`. |
| Code review thread | `role: "reviewer"`: reviews the Rust diff. |
| Test audit thread | `role: "reviewer"`: audits tests (mutation checks). |
| Chief of Staff | Optional coordinator thread that reads watch digests, delegates, tracks PRs, brings `needs` to you. |
| `/ship` | Worker path from finished branch to merge-ready PR: spawn reviewer, fold findings, open PR, follow CI. |
| Plans / Build | The `plan` skill: an agent writes a plan and stays in plan mode until you authorize implementation (`Build`). |
| Needs you | Decisions/questions/approvals waiting for you — that is the batch gate for user sign-off. |

## How a contract runs

```
warp (phase) owns threads
  ├─ parity thread      -> writes/extends ui_plan/contracts/<area>/<component>.md (L0-L5 extraction)
  ├─ builder thread     -> implements the contract checklist, tests, evidence; updates LEDGER.md
  ├─ auditor thread     -> role: reviewer, independent UI test, appends ui_plan/phases/U*/DEFECTS.md
  ├─ code review thread -> role: reviewer, rust-code-review
  └─ test audit thread  -> role: reviewer, test-quality-audit
```

Rules that carry over from `ui_plan/PROTOCOL.md`:

- Contract first: the parity thread runs before the builder, never after.
- Auditor after: the auditor runs after the builder, never skipped; must not modify code.
- One writer per worktree: parallel workers own disjoint files (`ui_plan/LEDGER.md`, their contract, their crate
  modules); the warp captain gives each worker its own worktree and branch.
- Findings are append-only; a user defect reopens the contract (untick, fix, re-verify, re-tick).
- Builds/tests/CI still run in the shell tool inside the thread; MCP gallery runs supplement, never replace.
- User sign-off happens through **Needs you**: a thread asks for approval when its gate is complete; PASS/CORRECT
  requires tests **and** your approval.

## Starting the plan (one-time)

The daemon is already running on this machine and `~/.local/bin/river-pilot` is the window app. The CLI is the
daemon's `cli` mode:

```sh
RP="~/.local/lib/river-pilot/River Pilot/daemon/linux-x86_64/river-pilot-daemon"
```

1. **Open the app or TUI** (either works; the window and `river-pilot chat` share the same daemon):

   ```sh
   river-pilot        # the window
   # or
   "$RP" cli chat --cwd /home/zain/Projects/screenbox-rs   # terminal TUI in the project
   ```

2. **Start the U0 coordinator thread** (adoption + first batches):

   ```sh
   "$RP" cli thread new "Adopt ui_plan/: read AGENTS.md, ui_plan/README.md, ui_plan/MASTER-PLAN.md,
   ui_plan/PROTOCOL.md, ui_plan/LINUX-SPECIFIC.md and handoff/CURRENT.md. Create the U0 warp, then run
   U0-B1 (upstream inventory) and U0-B2 (built-UI inventory) as workers. Report results." \
     --cwd /home/zain/Projects/screenbox-rs --title "U0 coordinator" --wait
   ```

3. **Follow it** from the window, `river-pilot chat`, or:

   ```sh
   "$RP" cli board --json          # Status Board across hosts
   "$RP" cli needs --json          # decisions/questions/approvals waiting for you
   "$RP" cli chief --json          # Chief of Staff latest messages (once set up)
   "$RP" cli thread list --json    # all threads
   ```

4. **Answer gates as they arrive**: `"$RP" cli answer <thread> --choose "Option"` or `--text "…"`, and
   `"$RP" cli approve <thread> --approval <id>` for approvals. A thread that idles with an open task is nudged
   back to work; it never silently stops.

## Quick commands

```sh
RP="~/.local/lib/river-pilot/River Pilot/daemon/linux-x86_64/river-pilot-daemon"
"$RP" cli thread new "…" --cwd /home/zain/Projects/screenbox-rs --worktree --wait   # new worker in its own worktree
"$RP" cli thread send <thread> "…" --wait --key stable-key                         # steer or request; retry-safe
"$RP" cli thread show <thread> --json                                              # state + latest messages
"$RP" cli thread wait <thread> <request> --timeout 1800                            # resume a wait that timed out
"$RP" cli thread stop <thread>                                                     # stop the running turn
"$RP" cli search "navigation compact" --json                                       # search every transcript
```

Exit codes: 0 done, 1 failed/stopped, 2 the thread needs you, 3 still running at `--timeout`, 64 usage, 69
unreachable/too old, 70 refused. On exit 2, answer what the thread asks.

## Notes

- **Plans are authorization gates.** Tell a thread to `create_plan` for a phase; it researches, saves the plan and
  asks you; it does not implement until you authorize (`Build` or an explicit "go ahead"). This is the River Pilot
  equivalent of "contract locked before code".
- **Reviewer model** (used by `/ship` and `role: reviewer` threads) is set in Settings → Agent → Model, or
  `config.toml` `[review] model`. It can be a different model family from the builders — a feature of this harness.
- **One-shot reviewers auto-retire** after delivering; re-send a request to re-open them for a re-review.
- The OpenCode-style subagent names (`individual-parity-checker`, `p6b2-problem-auditor`, `rust-code-reviewer`,
  `test-quality-auditor`, `upstream-parity-researcher`) map to thread roles above; where a name is used in the
  plan text it means "a thread with that role", not a specific process.