# Screenbox for Linux — Rust Port Workspace

This directory is the **working workspace for porting Screenbox (UWP/C#/.NET) to Linux in Rust**.
The upstream reference clone is at `/home/zain/Projects/screenbox` (read-only reference; do not edit it
except the generated `graphify-out/`).

## Read order (every session)

1. `handoff/CURRENT.md` — what is being done now, how, and what is next. **Always start here.**
2. `context/CONTEXT.md` — accumulated verified facts from every completed batch (and linked area files).
3. The phase plan for the current batch: `plan/phase-XX-*.md` (find the batch in `BATCH_INDEX.md`).
4. `handoff/phase-XX.md` — the per-phase handoff ledger for the batch you are continuing.

## End-of-batch order

1. Run the batch verification gate from the phase plan; record exact commands + results.
2. Append a batch entry to `context/batch-log.md` and update the affected `context/*.md` files with
   **important, verified facts only** (cite source file paths and line numbers).
3. Update `handoff/phase-XX.md` (What is being done / How is being done / What should be done next).
4. Overwrite `handoff/CURRENT.md` with the **next** batch's handoff (same three sections).
5. Flip the batch status in `BATCH_INDEX.md` (`PENDING` → `IN_PROGRESS` → `DONE`, or `BLOCKED`).

## File map

| Path | Purpose |
|---|---|
| `PLAN.md` | Master plan: goals, constraints, target architecture, parity matrix, budgets, recursive phase index, execution protocol |
| `BATCH_INDEX.md` | All 54 batches with IDs, dependencies, crate outputs, status |
| `plan/phase-00-*.md` … `plan/phase-10-*.md` | Recursive phase → batch → task → step plans with gates |
| `handoff/CURRENT.md` | Live handoff for the active batch (3 required sections) |
| `handoff/PROTOCOL.md` | Handoff file schema, update rules, templates |
| `handoff/phase-00.md` … `handoff/phase-10.md` | Per-phase handoff ledgers |
| `context/CONTEXT.md` | Master context index + cross-cutting facts |
| `context/architecture.md` | Target Rust architecture, crate graph, threading, ADR-equivalent decisions |
| `context/playback.md` | libvlc / playback engine facts and source map |
| `context/persistence.md` | SQLite schema, settings keys, recovery rules |
| `context/ui-design.md` | Fluent design token map, pages, controls, hotkey/accelerator table |
| `context/localization.md` | `.resw` inventory, locale status, RTL languages, manifest strings |
| `context/testing-and-input.md` | Input-injection harness, screenshots, fixtures, environment tool inventory |
| `context/performance.md` | Performance/memory budgets, measurement commands, baselines |
| `context/batch-log.md` | Append-only log of completed batches and important facts extracted per batch |
| `scripts/input_inject.py` | Dependency-free X11/XTest input injector (keyboard/mouse/text) using ctypes |
| `scripts/screenshot.sh` | Screenshot helper (Wayland `grim` / X11 `import`) |

## Source reference

- Clone: `/home/zain/Projects/screenbox` — commit `e267e222` (`huynhsontung/Screenbox`)
- Knowledge graph: `/home/zain/Projects/screenbox/graphify-out/`
  - `GRAPH_REPORT.md`, `graph.html`, `graph.json`
  - 8,784 nodes · 22,318 edges · 308 communities · 538 code files (432 C#, 69 XAML), 20 extracted docs
- Upstream license: **GPL-3.0** → the Rust port is a derivative work and **must remain GPL-3.0**.

## Hard rules

- The upstream reference is **read-only**. Never modify `/home/zain/Projects/screenbox` source files.
- Preserve the architecture rules from `docs/PROJECT_STRUCTURE.md` and ADR-0001…0005 (see `context/architecture.md`):
  Views → ViewModels → Contexts/Coordinators → Services; no LibVLC types above the engine boundary;
  no WinRT-equivalent I/O in ViewModels; canonical media entities with thin container wrappers.
- Every batch ends with its **verification gate** passing or the batch is marked `BLOCKED` with reasons.
- No feature is "ported" until it has: automated test(s), a manual-input scenario (when UI-facing), and
  measured memory/FPS within the budgets in `context/performance.md`.
- Update `handoff/` and `context/` in the same change as the code. A batch with stale handoff/context is not done.


## Component rules (mandatory — see `Current batch/component_rules.md`)
- **Why:** UI components are not byte-equal to upstream and are already built so they can be reliable.
- **Rule 1:** Every component integrated from now on or built for the first time must be exactly like the image of
  it in `compare resemblance/` (images of the original upstream UI).
- **Rule 2:** First parity-check the feature, its number of components and each component's place in the UI in
  upstream (`/home/zain/Projects/screenbox` @ `e267e222`).
- **Rule 3:** Then build it.
- **Mandatory checker:** Point the `individual-parity-checker` subagent at every feature before building/integrating.
  For each component it writes in its parity file (`Current batch/parity/<feature>.md`): 1. Its structure 2. Its place in UI
  3. Its components 4. Its behaviours — first from the feature/current code, then verified from upstream literal code
  (`file:line`, XAML/resources/assets) and `compare resemblance/` images, with a gap list.
- **Tool rule:** Builds run in the shell tool; everything else can be done in context-mode.
