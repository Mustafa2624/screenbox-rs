# CURRENT HANDOFF — Active Batch

**Updated:** 2026-12-16
**Project:** Screenbox → Linux (Rust) port, workspace `/home/zain/Projects/screenbox-rs`
**Reference source:** `/home/zain/Projects/screenbox` @ `e267e222` (GPL-3.0, read-only)
**Knowledge graph:** `/home/zain/Projects/screenbox/graphify-out/` (8,784 nodes, 22,318 edges, 308 communities)
**Active batch:** **P1-B3 — Service registry, lifecycle & diagnostics** (`IN_PROGRESS`)
**Plan:** `plan/phase-01-core-runtime.md#p1-b3---service-registry-lifecycle--diagnostics`
**Previous batches:** Phase 0 complete — P0-B1…P0-B5 all DONE; P1-B1 DONE; **P1-B2 DONE** (2026-12-16)

---

## 1. What is being done

Port the runtime plumbing that turns the P1-B1/P1-B2 vocabulary into a running core:

- **Registration graph** — an explicit `AppServices` builder replacing
  `ServiceHelpers.PopulateCoreServices` (no runtime reflection): the 31 ViewModel constructors (3 of them
  singletons), the 12 Contexts (singletons), 4 Coordinators + buffer manager + progress tracker (singletons), 17
  services (singletons) and 4 factories. Traits + `Arc<dyn Trait>` (or generic wiring), constructor injection
  only, **no global service locator**.
- **Lifecycle & shutdown** — startup order (DB init → settings load → playback services → contexts → coordinators
  start → background library/playlist/recent loads), graceful shutdown via the `SuspendingMessage` task
  collection (flush playback progress, recent, playlists, DB WAL checkpoint), re-entrancy-safe dispose order,
  cancellation tokens for background jobs.
- **Logging, tracing & diagnostics** — local `tracing` setup (structured logs, file/stdio sinks; telemetry
  **off by default** per upstream `PRIVACY.md`), E2E marker support (`SBX_E2E` log lines — see P0-B4 contract),
  a panic hook that logs and flushes, no silent `catch {}` swallowing.
- **Error model** — crate-level `thiserror` error enums at service boundaries, UI-friendly messages via resource
  keys (`IStringKey` equivalent in `screenbox-i18n`, English only), VLC-style critical errors mapped to Linux
  equivalents (`CriticalErrorMessage`).
- **Tests** — port `Screenbox.Core.Tests/Services/ServiceHelpersTests.cs` so the full registration graph resolves
  with fakes; probe that the app binary starts a headless "services ready" path under the E2E env and exits cleanly.

Also in this batch's scope (deferred here from P1-B2):

- Flip `cargo::unused_dependencies` from `allow` to `warn` in the workspace `Cargo.toml` (the rationale comment
  says "flip in P1-B3"; `screenbox-core`'s `tracing` dep gets its real initialization here).
- `tracing` initialization lives here; the dependency is already in `crates/screenbox-core/Cargo.toml`.

No UI, no libvlc, no SQLite I/O (the DB layer is P3-B1 — the lifecycle calls into a trait, tested with a fake).

## 2. How it is being done

### Tasks (T1.3.1 – T1.3.5, full text in the plan file)

1. **Registration graph (T1.3.1).** Mirror `ServiceHelpers.PopulateCoreServices` as an explicit builder in
   `crates/screenbox-core/src/runtime/registry.rs`. Counts from the upstream audit: 31 ViewModel constructors
   (transient except `CommonViewModel`, `PlaybackSessionViewModel`, `VolumeViewModel` singleton), 12 Contexts
   singleton, 4 Coordinators + buffer manager + progress tracker singleton, 17 services singleton, 4 factories.
   Keep interface/impl separation (`Arc<dyn Trait>` or generic wiring) and constructor injection only.
2. **Lifecycle & shutdown (T1.3.2).** `runtime/lifecycle.rs`: startup sequence and shutdown that drains the
   `SuspendingMessage` task list (P1-B2's `SuspendingMessage::add_task`), in a fixed order, re-entrancy-safe.
   Background jobs get `CancellationToken`s (`screenbox_core::helpers::CancellationToken`, already ported).
3. **Logging, tracing & diagnostics (T1.3.3).** Inspect upstream `Microsoft.Extensions.Logging` + Sentry usage
   (`Screenbox/Services/SentryTelemetryService.cs`, `ITelemetryService.cs`) and `PRIVACY.md`; record the
   observation in `context/batch-log.md`. Implement local `tracing` setup (file/stdio sinks, opt-in telemetry off
   by default), keep `SBX_E2E` markers working exactly as the P0-B4 harness expects, add a panic hook that logs and
   flushes.
4. **Error model (T1.3.4).** `runtime/errors.rs` with `thiserror` enums at service boundaries; `IStringKey`
   equivalent (resource keys, English only) in `screenbox-i18n`; map VLC-style critical errors.
5. **Port ServiceHelpersTests (T1.3.5).** Assert the full graph resolves with fakes, singletons share identity,
   transients do not.

### What already exists to build on (from P1-B2)

- `crates/screenbox-core/src/state/contexts.rs` — all 12 Contexts (singletons in this batch's graph; they are
  `Rc`-free plain structs, so the registry will hold them as `Arc<Mutex<…>>` or make the graph own them on the
  UI thread — decide and document). `SettingsStorage`/`SettingsStorageExt` are object-safe and `MemorySettingsStorage`
  is available from `screenbox_core::testing`.
- `crates/screenbox-core/src/messaging/mod.rs` — `MessageBus` (thread-confined `Rc`), `MessageSender`,
  `Subscription`, `ReplySlot`. `SuspendingMessage` (`messages/suspending.rs`) already collects
  `SuspendingTask(Box<dyn FnOnce() + Send>)`.
- `crates/screenbox-core/src/dispatch.rs` — `Dispatcher` trait + `QueueDispatcher`, `ThreadDispatcher`,
  `InlineDispatcher`, `ClosedDispatcher`, `TestDispatcher`.
- `crates/screenbox-core/src/helpers/cancellation.rs` — `CancellationToken`.
- `crates/screenbox-core/src/messages/*` — 34 messages incl. `CriticalErrorMessage`, `NotificationMessage`
  (`NotificationLevel::Error` etc.), `SuspendingMessage`.
- `crates/screenbox-core/src/testing/mod.rs` — `TestClock`, `TestDispatcher`, `MemorySettingsStorage`.
- `crates/screenbox-core/src/lib.rs` declares `coordinators`, `media_source`, `playback`, `services` (all still
  placeholder modules) but **not** `runtime` — add `pub mod runtime;` with this batch. `tracing` is already a
  dependency of `screenbox-core` and currently unused (that is why `cargo::unused_dependencies` is `allow`).
- `screenbox-app` exists (P0-B4 window + `SBX_E2E` markers in `crates/screenbox-app/src/{cli,e2e,probe}.rs`).
  See `tests/e2e/runner.py` and `tests/baselines/budgets.json` — **do not modify** them.

### Constraints & decisions already made (do not re-litigate)

- Licence GPL-3.0-only. `screenbox-core` depends on **no** workspace crate and must not use `unsafe`
  (`scripts/check-deps.sh`). Only `screenbox-app` depends on `screenbox-ui`/`screenbox-vlc`; only
  `screenbox-vlc` may use `unsafe`/`libloading`; `screenbox-i18n` depends on no workspace crate.
- **Localisation is English only**; no user-facing text in `screenbox-core` (keys live in `screenbox-i18n`).
  Keep message *keys* structured for later languages.
- CI must pass with no libvlc installed; unit tests use fakes from `screenbox-core::testing`.
- Do **not** modify the P0-B4 harness (`tests/e2e/runner.py`, `budgets.json`, `SBX_E2E` contract).
- **`cargo::unused_dependencies` flips to `warn` in P1-B3** (was `allow`; rationale comment in workspace
  `Cargo.toml`).
- No tokio/async runtime in `screenbox-core`; background work is thread + `Dispatcher` + `CancellationToken`.
- Commit signing is unavailable: write the message to a file, then `git -c commit.gpgsign=false commit -F <file>`.
  Path deps carry `version = "0.1.0"`; new deps must be in `deny.toml`'s licence allow-list.
- User's "End Note" in `plan/phase-0{1,2,3}*.md`: when phase 1 is complete, move to phase 2 **without asking**.

### Practical commands

```bash
cd /home/zain/Projects/screenbox-rs
cargo test -p screenbox-core --lib        # fast inner loop
cargo test -p screenbox-core              # lib + integration tests (collections, json_parity, state_and_messaging)
cargo clippy --workspace --all-targets --all-features -- -D warnings
RUSTDOCFLAGS='-D warnings' cargo doc -p screenbox-core --no-deps
./scripts/check-deps.sh
./scripts/ci.sh                           # full gate (fmt, clippy, deps, tests, deny, harness self-check, docs, release)
./scripts/ci.sh --quick                   # skip docs + release while iterating
```

## 3. What should be done next

1. **Audit upstream for P1-B3.** Read, in this order:
   - `Screenbox.Core/Common/ServiceHelpers.cs` — exact registration list, lifetimes, constructor deps;
   - `Screenbox.Core.Tests/Services/ServiceHelpersTests.cs` — what resolving with fakes asserts;
   - `Screenbox.Core/Helpers/{DefaultLogging,SystemInformation}.cs` — logging shape;
   - `Screenbox/Services/{ITelemetryService,SentryTelemetryService}.cs` + `PRIVACY.md` — telemetry policy;
   - `Screenbox.Core/Common/{IContentFrame,IDialog,IPropertiesDialog,IStringKey,NavigationMetadata}.cs` —
     interface shapes to mirror;
   - `crates/screenbox-app/src/{cli,e2e,probe}.rs` — current `SBX_E2E` markers and startup path.
2. **Design the registry before writing it.** Decide (and record in `context/architecture.md`) how the 12 Contexts
   (UI-thread-confined `&mut self` writers, `Rc<MessageBus>`) are held by a registry that also holds `Send + Sync`
   services. Likely: `Arc<AppServices>` of `Send + Sync` service/factory singletons + a UI-thread `Contexts`
   bundle created/destroyed on that thread; no global locator — the graph is passed by `Arc`/refs.
3. **Implement** `runtime/{mod,registry,lifecycle,errors}.rs`, the `tracing` setup module (file/stdio sink, panic
   hook, `SBX_E2E`-compatible log lines), an `app` wiring stub, and the `ServiceHelpersTests` equivalent.
4. **Flip `cargo::unused_dependencies` to `warn`** and clean up whatever it surfaces.
5. **Docs:** registry table (service → trait → impl crate), startup/shutdown sequence in
   `context/architecture.md`; `context/batch-log.md` P1-B3 entry incl. upstream Sentry/privacy observation;
   `handoff/phase-01.md` P1-B3 section; flip P1-B3 → DONE and **promote P2-B1** in `handoff/CURRENT.md` (phase 2
   begins without asking — End Note).
6. **Verify:** `cargo test -p screenbox-core`, `cargo clippy --workspace --all-targets --all-features -- -D warnings`,
   `RUSTDOCFLAGS='-D warnings' cargo doc -p screenbox-core --no-deps`, `./scripts/check-deps.sh`,
   `cargo deny check`, headless "services ready" `SBX_E2E` run, then `./scripts/ci.sh`; commit `P1-B3: …`.

## 4. Environment gotchas (all verified)

- Commits: `git -c commit.gpgsign=false commit -F <msg-file>`; avoid inline heredoc backticks in zsh.
- Headless display: `./scripts/headless_x.sh start 5 1280x720` → `DISPLAY=:5`; E2E:
  `python3 tests/e2e/runner.py run` (not in `ci.sh`; never run it while a release build is replacing the binary).
- `tests/fixtures/` and `tests/e2e/out/` are git-ignored; tracked test data goes under `crates/.../tests/fixtures/`.
- `scripts/ci.sh` runs fmt, clippy `-D warnings`, check-deps, `cargo test --workspace`, `cargo deny`, harness
  self-check, `check-generated.py`, docs (`-D warnings`) and the release build. Run the doc step (`--quick` skips
  it) — redundant explicit rustdoc links fail `-D warnings`.
- Toolchain: rustc/cargo 1.100.1, clippy 0.1.100, rustfmt 1.11.0, cargo-nextest, cargo-deny 0.22.3,
  cargo-llvm-cov. No sudo, no `xdotool`/`xwininfo`/`Xvfb`; `import`/ImageMagick capture is broken — use
  `scripts/screenshot_x11.py`.
- `cargo fmt --all` **after** any manual Python edit of `.rs` files; CI's first step is `cargo fmt --check`.
- `cargo clippy` rejects `field_reassign_with_default` in tests (use struct update syntax), `redundant_closure`
  (`Arc::ptr_eq` not `|a, b| Arc::ptr_eq(a, b)`), `items_after_test_module` (keep `impl` blocks before `mod tests`),
  and `type_complexity` (type-alias listener tuples).
