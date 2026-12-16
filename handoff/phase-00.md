# Handoff Ledger — Phase 0: Foundation, Decisions, Harness & Assets

Plan: `../plan/phase-00-foundation-and-harness.md`
Active batch handoff: `CURRENT.md`

| Batch | Name | Status | Completed |
|---|---|---|---|
| P0-B1 | Graphify & source inventory | DONE | 2026-12-16 |
| P0-B2 | Architecture decisions & spikes | DONE | 2026-12-16 |
| P0-B3 | Rust workspace & quality gates | DONE | 2026-12-16 |
| P0-B4 | Test, input-injection & benchmark harness | DONE | 2026-12-16 |
| P0-B5 | Localization & manifest extraction pipeline (English only) | DONE | 2026-12-16 |

---

## P0-B1 — Graphify & source inventory

- **Status:** DONE (2026-12-16)
- **Plan:** ../plan/phase-00-foundation-and-harness.md#p0-b1---graphify--source-inventory

### What is being done
Produce a verified structural map of the upstream Screenbox repository and seed the port's context files with
inventory facts (scale, architecture, playback, UI, localization, tests, environment).

### How it is being done
- Installed/located graphify Python env (`/home/zain/.cache/uv/archive-v0/z6e7epInQFYQHy68/bin/python`, recorded in
  `graphify-out/.graphify_python`), root `/home/zain/Projects/screenbox` in `.graphify_root`.
- Detection: 714 files (538 code: 432 `.cs`, 69 `.xaml`, etc.; 67 docs; 109 images). AST extraction: 8,934 nodes,
  23,188 edges across 538 code files (7 PowerShell scripts yielded no symbols). Semantic extraction limited to 20
  meaningful docs (README/AGENTS/CONTRIBUTING/docs/ADRs/instructions): 74 nodes, 105 edges, 3 hyperedges; images and
  locale `STORE.md` excluded deliberately.
- Merged graph built undirected/non-force: **8,784 nodes, 22,318 edges, 308 communities**; diagnosed
  1,789 dangling external-reference edges, 37 self-loops, 975 collapsed same-endpoint undirected edges (use graph as
  nav aid, confirm in source).
- Curated labels for top 35 communities + auto-labels for the rest; regenerated report/export; exported aggregated
  `graph.html` (308 community nodes, 1,804 cross-community edges); wrote manifest (538 code, 20 docs), cost.json
  (0 tokens recorded — local run), removed `.graphify_*` temp files.
- Deep source audit facts recorded into `context/` files and `context/batch-log.md`.

**Outputs:** `/home/zain/Projects/screenbox/graphify-out/{graph.json,GRAPH_REPORT.md,graph.html,manifest.json,cost.json,cache/}`.

### What should be done next
P0-B2 (architecture decisions & spikes) — see `CURRENT.md`.

---

## P0-B2 — Architecture decisions & spikes

- **Status:** DONE (2026-12-16)
- **Plan:** ../plan/phase-00-foundation-and-harness.md#p0-b2---architecture-decisions--spikes

### What is being done
Decided and recorded ADR-R1…R7: UI stack, libvlc loading + dual-ABI strategy, video output bridge candidates,
audio/screen-saver model, crate mapping of upstream ADRs 0001–0005, state/messaging/persistence/metadata choices, and
Linux substitutes for Windows-only features.

### How it is being done
- Four spikes built and run outside the workspace (`/home/zain/Projects/.spikes`, not `/tmp`): `spike-egui`,
  `spike-slint` (same screen: Fluent-ish surface, 60 fps CPU-buffer texture, virtualized 10k-row list, text field,
  button, frame instrumentation, input markers) and `spike-vlc3` / `spike-vlc4` (the two libvlc ABIs).
- Established a deterministic E2E display because the Hyprland session parks Xwayland windows off-screen and cannot be
  captured: `scripts/headless_x.sh` (Weston headless + private `Xwayland :7`, 1280×720, no WM),
  `scripts/screenshot_x11.py` (ctypes `XGetImage` capturer), `scripts/spike_run.sh` (full launch→inject→capture→metrics
  loop), and `input_inject.py focus-window` hardened to work with no WM.
- Measured (see `context/performance.md` §3): egui 132 MB / 115 ms first frame / p50 14–16 ms / 18.7 MB binary (X11) and
  81 MB / 631 ms / p50 16.7 ms (Wayland); Slint 144 MB / 21.7 MB binary / erratic 27–62 fps and needed `FocusScope`
  wiring for keys. libvlc 3.0.24 and 4.0.0-dev both 58 MB RSS; 3.x clean event stream, 4.x callback-only with µs times.
- Wrote the ADR records (including the full VLC 3 vs 4 ABI diff table and the `libvlccore` preload finding) into
  `context/architecture.md`, `context/playback.md` §2, `context/testing-and-input.md` §2, `context/batch-log.md`.

### What should be done next
P0-B3 — see `CURRENT.md`. Carried forward: P4-B1 implements `abi::v3`/`abi::v4` + symbol probe; P6-B1/B2 reduces idle
RSS toward the ≤70 MB budget; P0-B4 builds the real E2E runner on the `headless_x.sh`/`spike_run.sh` pattern.

---

## P0-B3 — Rust workspace & quality gates

- **Status:** DONE (2026-12-16)
- **Plan:** ../plan/phase-00-foundation-and-harness.md#p0-b3---rust-workspace--quality-gates

### What is being done
Created the 7-crate Rust workspace (`screenbox-core`, `screenbox-media`, `screenbox-db`, `screenbox-vlc`,
`screenbox-ui`, `screenbox-i18n`, `screenbox-app`) with release profile, lints, format config, dependency checker,
CI workflow, and licence/provenance files.

### How it is being done
Workspace manifest (edition 2024, rust 1.100, GPL-3.0-only, thin LTO, `codegen-units=1`, strip, panic=abort); crate
skeletons with the module layout from the plan; `scripts/ci.sh` (fmt, clippy `-D warnings`, boundary check, tests,
release check, docs, release build); `scripts/check-deps.sh` driven by `cargo metadata` with 32 forbidden edges and 3
single-owner rules; `.github/workflows/rust-ci.yml`; `deny.toml`; LICENSE/NOTICE/THIRD_PARTY.

### Verification evidence
`./scripts/ci.sh` → CI PASSED (6 tests). `cargo deny check` → advisories/bans/licenses/sources all ok. Boundary checker
proven in both directions: a temporary `screenbox-core → screenbox-vlc` edge and a stray `unsafe` block each produced a
named violation and exit 1, then were reverted. Clippy proven to fail on a deliberate `&Vec<u32>` (`clippy::ptr_arg`).
Release binary baseline: **311 KB** (318,648 bytes).

### What should be done next
P0-B4 — see `CURRENT.md`. Note the `ui → core` dependency was removed during this batch (UI is a pure widget layer);
`cargo::unused_dependencies` stays `allow` until P1-B3 (P1-B1 tried `warn` and got only premature hits).

---

## P0-B4 — Test, input-injection & benchmark harness

- **Status:** DONE (2026-12-16)
- **Plan:** ../plan/phase-00-foundation-and-harness.md#p0-b4---test-input-injection--benchmark-harness

### What is being done
Completed the verification harness: deterministic ffmpeg fixtures, a local HTTP range server, a `/proc`-based perf
sampler that enforces budgets, an E2E runner with declarative cases and JUnit output, and a probe window in
`screenbox-app` that emits `SBX_E2E` markers.

### How it is being done
`scripts/make_fixtures.py`, `scripts/serve_fixtures.py`, `scripts/bench.py`, `tests/e2e/runner.py`,
`tests/e2e/test_runner.py`, `tests/baselines/budgets.json`; `crates/screenbox-app/src/{cli,e2e,probe}.rs` replace the
placeholder `main.rs`. `scripts/ci.sh` gained `harness self-check` and `harness unit tests` steps (both green with no
display). The input injector / screenshot tool / headless display / spike template from P0-B2 are reused unchanged.

### Verification evidence
7/7 E2E cases pass on the private headless display `:5` against `target/release/screenbox` (8/8 after P0-B5); `bench.py` budget checks proven
to fail on a real 100 MB / 70 MB breach and a CPU breach; range server verified for 200/206/suffix/416/404/traversal;
20 harness unit tests pass; `./scripts/ci.sh` → CI PASSED.

### What should be done next
P0-B5 — see `CURRENT.md`. Carry-forward: P7-B1 must keep the `SBX_E2E` contract; P6-B1/P9-B3 own the RSS gap (probe
measured 127–129 MB against a 70 MB shipping budget — the probe enforces only a 150 MB regression guard).

## P0-B5 — Localization & manifest extraction pipeline

- **Status:** DONE (2026-12-16) · **Plan:** ../plan/phase-00-foundation-and-harness.md#p0-b5

### What is being done
`screenbox-i18n` is a real crate: the upstream `en-US` `.resw` files are parsed at build time into a typed `Key` enum
(506 keys) plus plural/variant families and a lookup/format runtime. The upstream `Package.appxmanifest` is extracted
into a committed `manifest.json` and typed Rust tables (47 file associations, 59 extensions, 42 MIME types).
**Scope: English only** (user decision this batch) — the pipeline is locale-generic so another language is a resource
directory, but nothing else is extracted or validated.

### How it is being done
`crates/screenbox-i18n/build.rs` (quick-xml 0.41, build-dependency only) → committed `src/generated.rs`, rewritten
only on change and `#[rustfmt::skip]`-ed. `crates/screenbox-app/build.rs` → `resources/manifest.json` +
`$OUT_DIR/manifest_generated.rs`, wrapped by `src/manifest.rs`. `scripts/check-generated.py` (new CI step) fails on
stale output and diffs the 4 snapshotted files against upstream when a checkout is present. The probe window now takes
its title, sidebar labels and search placeholder from `Key`s; `--print-manifest` prints the extracted table and the
`MimeType=` line.

### Verification evidence
`cargo test -p screenbox-i18n` 14 passed (+doctest); `cargo test -p screenbox-app` 26 passed; `check-generated.py`
green (artefacts current, mirrors identical); E2E **8/8** on `:5` including the new `print-manifest` case; startup
screenshot reviewed; `./scripts/ci.sh` → **CI PASSED** with the new `generated artefacts` and `cargo deny` steps.
`cargo deny check` had been red since P0-B4 (`epaint_default_fonts`'s OFL-1.1/Ubuntu-font-1.0) because `ci.sh` never
ran it — fixed with a crate-scoped `deny.toml` exception and a deny step in `ci.sh`. Build-script cost measured: 533 ms i18n, 2,930 ms app, 158 ms
no-op.

Facts (full detail in `context/localization.md`): 506 keys = 346 + 109 + 51 (the 518 figure carried since P0-B1 came
from 4 `<data name=` matches inside the schema comment); 9 plural families / 5 variant families; 47 associations not
49 (`.dvr-ms` and `.wpl` are commented out upstream); 4 file types lack `ContentType` upstream and get documented port
fallbacks; `FilesHelpers` has 54 extensions vs the manifest's 59 (6 manifest-only, 1 helpers-only) — manifest governs
opening/`.desktop`, `FilesHelpers` governs scanning. Music Tunnel is MIT, not GPL-3.0 (`THIRD_PARTY.md` corrected).
Assets inventoried in `context/assets.md`; nothing copied into the workspace yet.

### What should be done next
**Phase 0 is complete.** P1-B1 (domain models & enums) is done; P1-B2 (reactive state, collections & messaging) is active — see `CURRENT.md`. Carry-forward: P2-B2 uses
`manifest::kind_for_extension` + the `FilesHelpers` list; P8-B2 generates `MimeType=` from `manifest.json`; P6-B1,
P7-B13 and P8-B2 copy assets per `context/assets.md`; downstream RTL/pseudo-locale criteria were removed from phases
06/07/09 to match the English-only scope.
