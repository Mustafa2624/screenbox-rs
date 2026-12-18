# Agent instructions — Screenbox → Linux (Rust) port

Read these in order before touching code:

1. `current_batch.md` — the active batch's scratchpad (facts, per-file notes, design, read counters).
2. `handoff/CURRENT.md` — what is being done / how / next for the active batch.
3. `context/CONTEXT.md` — verified facts index and domain files.
4. `plan/phase-XX-*.md` — the active batch's tasks and verification gate.
5. `handoff/PROTOCOL.md` — the authoritative handoff, context and scratchpad protocol.

## Hard rules

- **`current_batch.md` is the batch's external memory** and follows the four-section rule in `handoff/PROTOCOL.md`
  § "current_batch.md rule". Write facts into it as you collect them, write design decisions into it before coding,
  and increment the read counter for every file you open. **Never re-read a file whose counter is >= 2** — read the
  recorded notes instead. A third read requires the user's permission.
- **Reconnaissance is one pass.** Once the facts and design are in `current_batch.md`, implement. The compiler and
  tests are the source of truth from the first error onward; only then read the one file a failing test covers.
- **Never re-derive a design** already recorded in `current_batch.md` § iii. Revising it requires a stated reason
  (a compile/test failure or new information), written next to the old decision.
- **Stop after each batch** when the batch's plan says so (see the End Note in `plan/phase-04-playback-engine.md`).
- Batch completion clears `current_batch.md` back to its four headings; durable facts go to `context/batch-log.md`
  and the domain context files.
