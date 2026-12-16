# CURRENT HANDOFF — Active Batch

**Updated:** 2026-12-16
**Project:** Screenbox → Linux (Rust) port, workspace `/home/zain/Projects/screenbox-rs`
**Reference source:** `/home/zain/Projects/screenbox` @ `e267e222` (GPL-3.0, read-only)
**Knowledge graph:** `/home/zain/Projects/screenbox/graphify-out/` (8,784 nodes, 22,318 edges, 308 communities)
**Active batch:** **P1-B2 — Reactive state, collections & messaging** (`IN_PROGRESS`)
**Plan:** `plan/phase-01-core-runtime.md#p1-b2---reactive-state-collections--messaging`
**Previous batches:** Phase 0 complete — P0-B1…P0-B5 all DONE; **P1-B1 DONE** (2026-12-16)

---

## 1. What is being done

Port the reactive runtime that everything above the domain layer is written against:

- an observable state primitive matching CommunityToolkit.Mvvm `ObservableRecipient` + `[ObservableProperty]` +
  `[NotifyPropertyChangedFor]` + `[NotifyPropertyChangedRecipients]` (setter returns whether it changed, no-op sets
  do not notify, property-changed listeners, optional broadcast onto the message bus);
- the 12 Contexts (`Player`, `PlayQueue`, `Library`, `Playlists`, `Recent`, `Cast`, `Window`, plus 4 settings
  contexts) with **exact upstream property lists and defaults** — state containers only, no coordinator logic;
- a cancellable timer primitive (`DispatcherTimer` equivalent: one-shot, repeating, pause/resume/cancel) driven by a
  clock so tests are deterministic;
- `BulkObservableCollection<T>` semantics: batch add/remove/reset with one reset notification, plus the range change
  events (insert / remove / move / replace / reset) a virtualized UI needs;
- a typed message broker (broadcast, value-changed old/new, request→oneshot reply, async request, "suspending"
  collection of tasks to await on shutdown, recipient registration with automatic cleanup) and **all** message types
  under `Screenbox.Core/Messages/` with exact payloads;
- the `Dispatcher` abstraction: **synchronous closures only** (ADR-0003 equivalent), a `TestDispatcher` for tests, and
  the winit proxy later in P7-B1.

No coordinator behaviour, no UI, no I/O. The Contexts are written by coordinators in P4-B6/P5-B1/P5-B2; this batch
only makes the containers and the plumbing they write through.

## 2. How it is being done

### Tasks (T1.2.1 – T1.2.5, full text in the plan file)

1. **State primitives (`screenbox-core::state`).** `Observable<T>` / notification model; Context structs; timers.
   Port the property/default tables from `Screenbox.Core/Contexts/**` including `Contexts/Settings/*.cs` — the
   defaults are already inventoried in `context/persistence.md` §2 (e.g. `PlayerAutoResizeOption` default is
   `Never`, volume 100, desktop gesture defaults).
2. **Collections.** `BulkObservableCollection<T>` + range change events. Read
   `Screenbox.Core/Helpers/BulkObservableCollection.cs` and `Screenbox.Core.Tests/Helpers/BulkObservableCollectionTests.cs`
   first; behavior must match the tests, not just the class. Groups (`ObservableAlbumGroup` etc.) stay in P2-B5.
3. **Messaging (`screenbox-core::messaging` + `messages/`).** Broker + every message type. The plan lists 33 names
   from memory; **audit `Screenbox.Core/Messages/` yourself** — there are exactly **33 files** on disk (see list
   below), and P1-B1 already found that plan guesses can be wrong (`SearchSuggestionType` has no `History`).
   Record the final inventory table (message, payload fields, broadcast vs request, reply type) in
   `context/architecture.md`.
4. **Dispatcher.** Sync-only closure queue; `TestDispatcher` with deterministic ordering (including nested
   invokes); never an async closure in the API.
5. **Tests.** Port `BulkObservableCollectionTests`, `DispatcherQueueTests`, `RecentContextTests` basics and the
   settings-context tests that need no storage backend; add broker tests (request/reply, collection responses,
   unsubscribe/cleanup) and a non-brittle stress check (event/dispatch throughput logged, not asserted on wall time
   in CI).

### What already exists to build on (from P1-B1)

- `crates/screenbox-core/src/enums/` — 16 enums with `as_i32`/`from_i32` (`RecentItemKind`, `NotificationKind`,
  `NotificationLevel`, `SearchSuggestionType`, `PlaybackActionKind`, `TrackNavigationDirection`, …). Messages that
  carry an enum use these.
- `crates/screenbox-core/src/time/` — `TimeSpan` (see `time/span.rs` and `time/date_time.rs`); `DateTimeOffset`.
- `crates/screenbox-core/src/models/` — `MediaInfo`/`MusicInfo`/`VideoInfo`/`MediaMetadata`/`ChapterInfo`/
  `LanguageInfo` (media.rs), `MusicLibrary`/`VideosLibrary` (library.rs), `QueueOrigin`/`QueueSession`/`QueueSlot`/
  `MediaSlot`/`ShuffleBackup`/`PlaybackNavigationResult`/`SessionId` (queue.rs), all persistence DTOs (`dto.rs`),
  `SearchResult`/`SearchSuggestion`/`SearchSuggestionData` (search.rs), `PositionChangedResult`/`Renderer`/
  `PlaylistThumbnailItem` (misc.rs).
- `crates/screenbox-core/src/state/mod.rs`, `messages/mod.rs`, `testing/mod.rs` are still **placeholder modules**;
  `lib.rs` already declares `state`, `messages`, `testing`, `helpers`, `services`, `coordinators`, … so no new
  `pub mod` lines are needed unless you add a module (`messaging`, `collections`, `dispatch` inside existing dirs or
  new ones — keep `lib.rs` tidy).
- `crates/screenbox-core/Cargo.toml` deps: `serde`, `thiserror`, `tracing`, `uuid`; dev: `serde_json`. No tokio or
  async runtime yet — do not add one for this batch unless a task truly needs it; timers can be a `Clock` trait
  plus a deterministic fake in tests.

### Constraints & decisions already made (do not re-litigate)

- Licence GPL-3.0-only. `screenbox-core` depends on **no** workspace crate and must not use `unsafe`
  (`scripts/check-deps.sh`). Std + external crates only.
- **Localisation is English only**; no user-facing text in `screenbox-core` (keys live in `screenbox-i18n`). Context
  defaults that are strings are raw values (e.g. empty language `""`), not localized labels.
- CI must pass with no libvlc installed; unit tests use fakes from `screenbox-core::testing`.
- Do **not** modify the P0-B4 harness (`tests/e2e/runner.py`, `budgets.json`, `SBX_E2E` contract).
- `cargo::unused_dependencies` is still `allow` **on purpose** — flipping it to `warn` in P1-B1 produced 5
  premature warnings (`screenbox-core`'s `tracing` is unused until P1-B3; `screenbox-app` does not reference
  db/media/ui/vlc yet). Flip it in **P1-B3**, not here (comment in workspace `Cargo.toml`).
- Commit signing is unavailable: write the message to a file, then `git -c commit.gpgsign=false commit -F <file>`.
  Path deps carry `version = "0.1.0"`; new deps must be in `deny.toml`'s licence allow-list.

### Practical commands

```bash
cd /home/zain/Projects/screenbox-rs
cargo test -p screenbox-core --lib        # fast inner loop
cargo clippy -p screenbox-core --all-targets --all-features -- -D warnings
RUSTDOCFLAGS='-D warnings' cargo doc -p screenbox-core --no-deps
./scripts/check-deps.sh
./scripts/ci.sh                           # full gate (fmt, clippy, deps, tests, deny, docs, release)
./scripts/ci.sh --quick                   # skip docs + release while iterating
```

## 3. What should be done next

1. **Audit upstream state & messaging surface.** Read, in this order:
   - `Screenbox.Core/Contexts/*.cs` (7 files) + `Contexts/Settings/*.cs` (5 files) — list every property, its type,
     default, and whether it is `[ObservableProperty]`; note any property whose setter has side effects.
   - `Screenbox.Core/Helpers/BulkObservableCollection.cs` (and its tests), `CollectionExtensions.cs`,
     `DispatcherQueueExtensions.cs`, `MessengerExtensions.cs` (messenger semantics in use: what is broadcast, what
     is a request, what is awaited).
   - `Screenbox.Core/Messages/*.cs` — all 33 files. For each: payload fields (nullable?), whether it is a
     `RequestMessage<T>` / `ValueChangedMessage<T>`, and the reply type.
   - `Screenbox.Core.Tests/Helpers/{BulkObservableCollectionTests,DispatcherQueueTests}.cs`,
     `Screenbox.Core.Tests/Contexts/*Tests.cs` (find them: `find Screenbox.Core.Tests -name '*Context*Tests.cs'`).
2. **Design the primitives before writing them.** Suggested layout (adjust if discovery says otherwise):
   - `state/observable.rs` — `Observable<T>` with change listeners and a change-event struct; or a small
     `ObservableProperty<T>` type with `get`/`set`; decide whether Contexts are plain structs with explicit
     `set_*` methods (single-writer, no hidden interior mutability) or hold `Observable<T>` fields. ADR-R4 says
     "single-writer Contexts"; keep the write API visible.
   - `state/contexts/` — one file per context or grouped by phase; **all 12** upstream contexts exist as types even
     if their storage wiring waits for P3-B3 (settings contexts: typed accessors + defaults only).
   - `state/timer.rs` — `Timer`/`TimerHandle` + `Clock` trait; `TestClock` in `testing/`.
   - `collections.rs` — `BulkObservableCollection<T>` + `CollectionChange` enum (range insert/remove/move/replace/
     reset). Keep the change type UI-agnostic; the UI layer maps it to egui in P6.
   - `messaging.rs` — `MessageBus` with typed registration; decide recipient lifetime handling (upstream uses
     `WeakReferenceMessenger`; Rust has no weak refs to closures — use registration tokens/handles and document the
     cleanup rule, with tests for drop/unsubscribe).
   - `messages/` — the 33 message types; keep names 1:1 (drop the `Message` suffix? no — keep upstream names
     mapped 1:1, e.g. `PlayMediaMessage`, so the port is greppable against upstream).
3. **Port tests as you go**, not at the end. `cargo test -p screenbox-core` after each module; record discoveries
   (message inventory table, exact default values, collection edge cases) in `context/architecture.md` and the
   P1-B2 entry in `context/batch-log.md`.
4. **Resolve any plan-vs-source mismatch in favour of source** and write the correction into the batch log (P1-B1
   set the precedent for `SearchSuggestionType`).
5. `cargo test -p screenbox-core`, `./scripts/check-deps.sh`, `RUSTDOCFLAGS='-D warnings' cargo doc -p
   screenbox-core --no-deps`, `cargo deny check`, then `./scripts/ci.sh` to green.
6. Flip P1-B2 → DONE in `BATCH_INDEX.md`, `plan/phase-01-core-runtime.md`, `handoff/phase-01.md`; fill the P1-B2
   section in `handoff/phase-01.md`; promote **P1-B3** in `handoff/CURRENT.md`; append the P1-B2 entry to
   `context/batch-log.md`; commit with a `P1-B2: …` message via message file.

## 4. Environment gotchas (all verified)

- Commits: `git -c commit.gpgsign=false commit -F <msg-file>`; avoid inline heredoc backticks in zsh.
- Headless display: `./scripts/headless_x.sh start 5 1280x720` → `DISPLAY=:5`; E2E:
  `python3 tests/e2e/runner.py run` (not in `ci.sh`; never run it while a release build is replacing the binary).
  P1-B2 has **no** E2E/UI work — the harness contract must stay untouched.
- `tests/fixtures/` and `tests/e2e/out/` are git-ignored; P1-B1 put its golden JSON fixtures under
  `crates/screenbox-core/tests/fixtures/json/` (tracked) — do the same for any new test data.
- `scripts/ci.sh` runs fmt, clippy `-D warnings`, check-deps, `cargo test --workspace`, `cargo deny`, harness
  self-check, `check-generated.py`, docs (`-D warnings`) and the release build. Rustdoc `-D warnings` caught two
  redundant explicit links at the end of P1-B1 — run the doc step before declaring green, don't rely on
  `--quick`.
- Toolchain: rustc/cargo 1.100.1, clippy 0.1.100, rustfmt 1.11.0, cargo-nextest, cargo-deny 0.22.3,
  cargo-llvm-cov. No sudo, no `xdotool`/`xwininfo`/`Xvfb`; `import`/ImageMagick capture is broken — use
  `scripts/screenshot_x11.py`.
- `cargo fmt --all` **after** any manual Python edit of `.rs` files; CI's first step is `cargo fmt --check`.
