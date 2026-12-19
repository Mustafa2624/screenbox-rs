# current_batch.md — batch scratchpad (CLEARED ON BATCH COMPLETION)

**Active batch:** none — P4-B5 is complete and committed; P4-B6 not started.
**Plan:** `plan/phase-04-playback-engine.md`
**Status:** cleared. The next batch starts by filling sections i–iii before reading or writing anything.

> **Rules (see `handoff/PROTOCOL.md` § "current_batch.md rule"):**
> 1. Every valid fact goes into **i** or **ii** immediately, with `path:line` refs.
> 2. Every design decision goes into **iii** immediately.
> 3. Every file read increments **iv**.
> 4. Before reading a file, check **iv**. Counter **>= 2** ⇒ do not re-read; use i–iii. A third read needs the
>    user's permission.
> 5. Every dead design goes into `dead_design.md`, concisely, so a scrapped approach is never re-implemented.
> 6. On batch completion, clear sections i–iv, keep the headings.

---

## i. Total Information

## ii. Information about specific file

## iii. Design/Approach

## iv. Read counter
