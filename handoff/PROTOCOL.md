# Handoff Protocol

Handoff files are the resume-anywhere contract for this port. Every work session starts by reading
`handoff/CURRENT.md`, then `context/CONTEXT.md`, then the active batch in `plan/phase-XX-*.md`. A batch is not
DONE until its handoff and context updates are written.

## Files

| File | Role |
|---|---|
| `handoff/CURRENT.md` | **Single live handoff for the active batch.** Overwritten every time a batch completes or is blocked. |
| `handoff/phase-00.md` … `handoff/phase-10.md` | Per-phase ledger: status of each batch in that phase, key decisions/evidence, and condensed handoff entries for completed batches. |
| `handoff/PROTOCOL.md` | This schema and update procedure. |

## Required sections in `handoff/CURRENT.md`

Every `CURRENT.md` and every batch section in a phase ledger MUST answer these three questions explicitly:

1. **What is being done** — batch ID, name, objective, scope, plan link (`plan/phase-XX-*.md#pX-bY`), status,
   dependencies already satisfied.
2. **How is it being done** — ordered implementation tasks/steps in progress or completed so far, exact source
   files being consulted (paths + commit reference), tools/commands, decisions taken, blockers/risks, files
   already changed in the workspace, and how the batch will be verified (the Verification Gate).
3. **What should be done next** — concrete next actions in order (starting with the immediate next step if the
   batch is still active, or the first step of the next batch if done), the next batch ID + plan link, the
   gate command(s) to run, and what must be written to context/handoff before marking done.

## Per-batch entry template (phase ledger)

```markdown
## <Batch ID> — <Name>

- **Status:** PENDING | IN_PROGRESS | DONE | BLOCKED
- **Completed:** <date or —>
- **Plan:** ../plan/phase-XX-<slug>.md#pX-bY

### What is being done
<one paragraph: objective, scope boundaries, upstream sources>

### How it is being done
- Steps completed: ...
- Key decisions/evidence: ...
- Commands run / results: ...
- Artifacts created: ...

### What should be done next
<next batch + first actions, or if active: immediate next steps>
```

## Anti-thought-loop rule

Reading is not progress. If the same file, symbol or doc has been consulted twice for the same question, or the
current batch has spent more than two tool calls on reconnaissance without writing code, stop:

1. **Stop reading.** Treat `handoff/CURRENT.md` plus the batch's plan section as the complete spec. If they disagree
   with the source, the handoff wins for scope and the source wins for behaviour — pick one, note it in the batch log.
2. **Resolve open questions with an explicit decision**, written into the module doc comment that owns it (e.g. "the
   trait stays dyn-compatible; thread affinity is documented, not encoded in `Send + Sync`"), rather than re-reading
   to look for an answer that is not there.
3. **Write code in dependency order** (leaf types → traits → services → doubles → tests), compiling as you go.
4. **Use the compiler and tests as the source of truth** from the first error onward. Do not return to the C# tree
   until a test fails for a behavioural reason, and then read only the file that test covers.

## Update rules

1. **Start of batch** — set batch `IN_PROGRESS` in `BATCH_INDEX.md` and the phase ledger; rewrite
   `handoff/CURRENT.md` using the template above for that batch.
2. **During a batch** — keep `CURRENT.md` truthful if work pauses mid-batch (record which tasks/steps are done and
   the immediate next step). Never leave a stale "next" instruction.
3. **End of batch** — only after the batch Verification Gate passes:
   - append a structured entry to `context/batch-log.md` (ID, date, plan link, facts with source refs, evidence
     commands/results, artifacts, follow-ups);
   - promote durable facts into the relevant domain context file(s) (`context/architecture.md`,
     `context/playback.md`, `context/persistence.md`, `context/ui-design.md`, `context/localization.md`,
     `context/testing-and-input.md`, `context/performance.md`);
   - write the completed batch's What/How/Next summary into `handoff/phase-XX.md`;
   - overwrite `handoff/CURRENT.md` with the next batch's handoff (What/How/Next), including a reminder of the
     next batch's dependencies and gate;
   - flip statuses in `BATCH_INDEX.md` and the phase plan header table.
4. **Blocked** — mark `BLOCKED` in index + ledger + `CURRENT.md`; state the exact blocker, evidence of attempts,
   what was tried, and what unblocks it (decision needed, missing tool, external dependency). Do not silently
   skip steps.
5. **Scope split** — if a batch is split across multiple sessions/commits, keep the same batch ID with tasks
   checked off and update step counts in the plan file; gate stays the same.
6. **Facts only in context** — context files contain verified facts with source references (`path:line` in
   `/home/zain/Projects/screenbox` or workspace paths) and measured numbers. Guesses go in "Open questions" in
   handoff, not context.
7. **Read-only reference** — `/home/zain/Projects/screenbox` source files are never modified (only its
   `graphify-out/` was generated). All port work lives in `/home/zain/Projects/screenbox-rs`.
8. **Stale detection** — if `CURRENT.md` references a file/command that no longer exists, fix the handoff before
   proceeding.

## Quick resume checklist

```
cd ~/Projects/screenbox-rs
cat handoff/CURRENT.md
cat context/CONTEXT.md
cat plan/phase-<current>.md        # active batch section
# optional: query source graph
cd ~/Projects/screenbox && graphify query "<question>"
```
