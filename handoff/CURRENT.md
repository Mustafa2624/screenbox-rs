# CURRENT HANDOFF — Active Batch

**Updated:** 2026-12-16
**Project:** Screenbox → Linux (Rust) port, workspace `/home/zain/Projects/screenbox-rs`
**Reference source:** `/home/zain/Projects/screenbox` @ `e267e222` (GPL-3.0, read-only)
**Knowledge graph:** `/home/zain/Projects/screenbox/graphify-out/` (8,784 nodes, 22,318 edges, 308 communities)
**Active batch:** **P0-B3 — Rust workspace & quality gates** (`IN_PROGRESS`)
**Plan:** `plan/phase-00-foundation-and-harness.md#p0-b3---rust-workspace--quality-gates`
**Previous batch:** P0-B2 — DONE (ADRs accepted + spikes measured)

---

## 1. What is being done

Create the actual Rust workspace: seven crates with enforced dependency boundaries, workspace lints, formatting, a CI
script and a dependency-edge checker, plus licence/provenance files. Nothing from upstream is ported yet — this batch
exists so that every later batch can be checked by one command (`scripts/ci.sh`) and so that an illegal dependency edge
(e.g. `screenbox-core` reaching into libvlc or SQLite) fails the build instead of rotting the architecture.

State at start of batch: `screenbox-rs` contains only plan/handoff/context docs and `scripts/`. It is **not** a git repo
yet. No Rust code exists.

## 2. How is it being done

### Decisions carried in from P0-B2 (do not re-litigate)

- **UI stack:** `egui` 0.38 + `wgpu` + `winit`, custom Fluent layer, AccessKit. Slint rejected (see ADR-R1).
- **libvlc:** dynamic `libloading` with **two ABI modules** (`abi::v3`, `abi::v4`) chosen by probing
  `libvlc_media_player_event_manager`; preload `libvlccore` by absolute path with `RTLD_GLOBAL` before loading
  `libvlc.so` (this removes any `LD_LIBRARY_PATH` requirement — verified). 3.0.24 test runtime lives at
  `~/.local/share/screenbox-rs/dev/vlc3/root/usr/lib`; 4.0.0-dev at `~/.local/share/cone-player/usr/lib`.
- **Persistence:** `rusqlite` with `bundled` SQLite, WAL, XDG directories.
- **Licence:** GPL-3.0-only.
- **CI must pass with no libvlc installed.** Any playback integration test is gated on `SCREENBOX_LIBVLC_DIR`.

### Concrete steps

1. `Cargo.toml` workspace: members `screenbox-{core,media,db,vlc,ui,i18n,app}`, `resolver = "3"`, edition 2024,
   `rust-version = "1.100"`, `license = "GPL-3.0-only"`. Release profile `opt-level=3, lto="thin",
   codegen-units=1, strip="symbols", panic="abort", debug=0`; dev `debug=1`; bench inherits release.
2. Crate skeletons with the module layout from the plan, `#![forbid(unsafe_code)]` everywhere except `screenbox-vlc`
   (which gets a tightly scoped `#![deny(unsafe_op_in_unsafe_fn)]` + documented `unsafe` blocks).
3. Workspace lints in `[workspace.lints]`: `unsafe_code = "forbid"`, clippy all + a curated pedantic allow-list,
   `unused_must_use`, `rust_2018_idioms`.
4. `scripts/ci.sh` — `fmt --check`, `clippy --workspace --all-targets -D warnings`, `check-deps.sh`, `test`, `doc`.
5. `scripts/check-deps.sh` — assert the crate dependency graph by parsing `cargo metadata` (not `cargo tree` text) and
   fail on forbidden edges; must be **self-tested** with an intentional violation.
6. `.github/workflows/rust-ci.yml`, `LICENSE`, `NOTICE.md`, `THIRD_PARTY.md`, `rustfmt.toml`, `deny.toml`,
   `nextest.toml`, `_typos.toml`.

### Barriers / notes

- **`/tmp` is a 3.9 GB tmpfs** — keep `CARGO_TARGET_DIR` inside the workspace (default `target/` is fine here).
- `cargo` 1.100.1, `clippy` 0.1.100, `rustfmt` 1.11.0, `cargo-nextest`, `cargo-deny`, `cargo-llvm-cov` are installed.
- The workspace has no git history; initialise a repo and make the first commit at the end of this batch (GPL-3.0
  headers/provenance already drafted).
- Do not edit `/home/zain/Projects/screenbox`.

## 3. What should be done next

1. Finish the workspace + skeletons, then run the gate:
   `cd ~/Projects/screenbox-rs && ./scripts/ci.sh`.
2. Prove the dependency checker actually fails: temporarily add a forbidden `screenbox-core → screenbox-vlc` edge, run
   `scripts/check-deps.sh`, confirm non-zero exit, revert.
3. Record `cargo build --release` binary size (empty app) as the baseline in `context/performance.md`.
4. Append the P0-B3 entry to `context/batch-log.md`, update `context/architecture.md` (final crate list + checker path),
   flip `BATCH_INDEX.md` / `handoff/phase-00.md`, then promote **P0-B4 — Test, input-injection & benchmark harness**.
5. After P0-B4 → P0-B5 (localization/manifest) → P1-B1 (domain models).

---

## Quick reference

- Batch index/status: `BATCH_INDEX.md`
- Plan files: `plan/phase-00-foundation-and-harness.md` … `plan/phase-10-packaging-release.md`
- Context index: `context/CONTEXT.md`; batch facts: `context/batch-log.md`
- ADRs: `context/architecture.md` (ADR-R1…R7, all accepted)
- Test/E2E harness: `context/testing-and-input.md`, `scripts/README.md`
- Spike evidence: `spikes/{egui,egui-wayland,slint,slint-wayland}/`
- Source graph queries: `cd /home/zain/Projects/screenbox && graphify query "<question>"`
