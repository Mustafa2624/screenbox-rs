> **Authority note (2026-12-23):** this file is durable reference knowledge. Active rules, contracts and
> acceptance are in `ui_plan/`. Batch references below (P6–P10) are historical; each maps through
> `ui_plan/COVERAGE-MAP.md`. Status or process claims are not instructions. Where this file conflicts with
> `ui_plan/`, `ui_plan/` wins.

# Batch Log — Append-only

One structured entry per completed batch. Each entry records: batch ID/date/plan, what was done, important verified
facts extracted (with source refs), evidence (commands/results/artifacts), and follow-ups promoted into domain context
files. New entries are appended at the bottom.

---

## P0-B1 — Graphify & source inventory

- **Date:** 2026-12-16
- **Status:** DONE
- **Plan:** `plan/phase-00-foundation-and-harness.md#p0-b1---graphify--source-inventory`
- **Objective:** build the authoritative structural map of the upstream Screenbox repository and seed port context.

### What was done

1. Cloned upstream `https://github.com/huynhsontung/Screenbox.git` to `/home/zain/Projects/screenbox` at commit
   `e267e222`.
2. Ran graphify pipeline end-to-end on the repository:
   - Python env resolved at `/home/zain/.cache/uv/archive-v0/z6e7epInQFYQHy68/bin/python`; stored in
     `graphify-out/.graphify_python`; scan root stored in `graphify-out/.graphify_root`.
   - Detection: 714 files total (538 code, 67 docs, 109 images; ~224,540 words). Full corpus run (override >500-file
     threshold).
   - AST extraction: 8,934 nodes / 23,188 edges from 538 code files (432 `.cs`, 69 `.xaml`, etc.; 7 PowerShell scripts
     yielded no symbols). Saved `.graphify_ast.json` (later merged).
   - Semantic extraction: narrowed to 20 meaningful docs (`README.md`, `AGENTS.md`, `CONTRIBUTING.md`, `PRIVACY.md`,
     `SECURITY.md`, `docs/**` incl. ADRs/instructions) via subagent; 74 nodes / 105 edges / 3 hyperedges;
     `input_tokens=0`, `output_tokens=0` (local recording); all docs fully covered (`partial []`); locale `STORE.md`,
     licenses, images skipped deliberately.
   - Merged semantic + AST → 9,008 nodes / 23,293 edges; graph built undirected (`directed=False`, `force=False`) →
     **8,784 nodes / 22,318 edges / 308 communities**. Cohesion scored; God nodes; surprising connections; suggested
     questions generated.
   - Curated labels for top 35 communities, auto-labels for remaining 273 (deduped) → `.graphify_labels.json`; report
     regenerated with labels; `graph.json` exported with labels; HTML exported aggregated (8,784 > 5,000 nodes:
     `graph.html` 308 community nodes + 1,804 cross-community edges).
   - Manifest saved (538 code, 20 document entries); `cost.json` run entry appended; temp `.graphify_*` working files
     removed (kept final `graph.json`, `GRAPH_REPORT.md`, `graph.html`, `manifest.json`, `cost.json`, `cache/`).
3. Deep source audit across Core architecture, ADRs, coordinators, services, playback, SQLite schema, settings,
   accelerators, localization, UI page/control inventory, tests, packaging manifest, and local Linux tool inventory.
4. Created port workspace `/home/zain/Projects/screenbox-rs` with `README.md`, `PLAN.md`, `BATCH_INDEX.md`,
   `plan/phase-00…10-*.md` (54 batches), `handoff/` protocol + CURRENT + phase ledgers, `context/` domain files, and
   seed scripts `scripts/input_inject.py` + `scripts/screenshot.sh`; wrote this batch log.

### Important verified facts (promoted to domain context)

- **Repo/license:** `huynhsontung/Screenbox` @ `e267e222`, license GPL-3.0 (Rust port remains GPL-3.0).
- **Stack:** UWP/.NET 10/C#, WinUI 3, CommunityToolkit.Mvvm + DI, LibVLCSharp.UWP 3.10.2 + LibVLC.UWP 3.0.24,
  Microsoft.Data.Sqlite, TagLibSharp, Sentry, ReswPlus; Native AOT; solution `Screenbox.slnx`.
- **Scale:** Core 49 VMs/8,761 lines, 43 services/6,108, 6 coordinators/2,248, 12 contexts/647, 27 models/1,004,
  18 playback/1,762, 33 messages/703, 10 media sources/492, 22 helpers/1,836, 15 enums/223, 4 factories/370; app 24
  page XAML pairs (incl. 6 search pages) 9,653 lines, 19 controls 6,535, 16 behaviors, 7 styles, 14 dialogs, 7 commands,
  2 flyouts; `Screenbox.UI` 25 files/4,362; `VideoView` 2/310; `Lively` 13/923; tests 40 classes/47 files/8,542 lines/
  **273 `[Test]`**.
- **Graph God Nodes (top 10):** `MediaViewModel` (234 edges), `Screenbox.Core.ViewModels` (157), `QueueSession` (136),
  `Screenbox.Core.Models` (125), `Screenbox.Core.Services` (121), `IMediaPlayer` (115), `$e` (112, three.js minified
  helper in Music Tunnel), `Screenbox.Core.Enums` (102), `PlaylistViewModel` (97), `QueueItemViewModel` (94).
- **Graph caveats:** diagnostics reported 1,789 dangling-endpoint edges (mostly external WinRT/Toolkit references),
  37 self-loops, 86 exact duplicate + 975 undirected same-endpoint collapsed edges; 220-node & 152/140-node communities
  are the bundled `Assets/Visualizers` three.js minified code. Graph is a navigation aid — confirm in source.
- **Architecture rules:** docs/adr 0001–0005 (cache vs durable; engine-neutral playback; callback threading = never
  synchronous libvlc call inside callbacks; canonical media + wrappers; ViewModel purity/DI); `docs/PROJECT_STRUCTURE.md`;
  route map 22 ViewModel→Page pairs at `Screenbox/App.xaml.cs:169–191`.
- **SQLite schema:** exact 6 tables/columns in `context/persistence.md` (verified `DatabaseService.Schema.cs:630–700`);
  `CurrentDurableSchemaVersion=1` (`Schema.cs:15`); WAL + foreign_keys off→on (`:76–132`); corruption suffix `.corrupt`
  (`:18,601–609`); no secondary indexes found in Schema.cs (re-confirm P3-B1).
- **Settings:** 33 keys across 4 contexts verified with file:line in `context/persistence.md`; desktop gesture defaults
  apply on Linux (`IsXbox==false`).
- **Localization:** 36 locale dirs, 7 pending removed in csproj (`Screenbox.csproj:60–66`: af-ZA, da-DK, fa-IR, no-NO,
  sr-SP, sv-SE, ta-IN) → 29 active; en-US keys 350 (`Resources.resw`), 113 (`KeyboardResources.resw`), 55
  (`ManifestResources.resw`) = 518; RTL active `ar-SA`, `he-IL`; manifest has 49 `uap:FileTypeAssociation` entries.
- **Playlist thumbnails:** constants verified `PlaylistThumbnailService.cs:23–28` (400 px, 4 artworks, scan 32, JPEG
  0.85, folder `PlaylistThumbnails`); cover-fit scaling formula at `:436–438`.
- **Environment:** rustc/cargo 1.100.1, ffmpeg, sqlite3 3.55.0, python3, gcc/cmake, `libXtst.so.6` + `libX11`,
  `wmctrl`, `grim`, ImageMagick `import`; no `xdotool`/`ydotool`/`wtype`/`Xvfb`/python-idle-xlib; Wayland `wayland-1` +
  Xwayland `DISPLAY=:0`; no system libvlc pkg-config but Cone Player VLC 4.0.0-dev libs at
  `~/.local/share/cone-player/usr/lib/` (`libvlc.so.12`, `libvlccore.so.9`), `~/.local/bin/vlc` → Cone, `mpv` installed.

### Evidence

- `ls -la /home/zain/Projects/screenbox/graphify-out/` → `graph.json`, `GRAPH_REPORT.md`, `graph.html` (525,611 bytes),
  `manifest.json`, `cost.json`, `cache/`, `.graphify_python`, `.graphify_root`, `.graphify_labels.json`.
- Build log: `Graph: 8784 nodes, 22318 edges, 308 communities`; HTML export message: "Graph has 8784 nodes (above 5000
  limit). Building aggregated community view... graph.html written (aggregated: 308 community nodes, 1804
  cross-community edges)".
- Manifest: files 538 code / 20 document. Semantic coverage check `partial []`. Diagnostics summary: 8665 nodes,
  23293 raw edges, 21504 valid candidates, 1789 dangling endpoints, 37 self loops, 86 exact duplicate edges, 975
  undirected collapsed edges, post-build 22318 edges, 308 communities.
- Source checks (grep/Python) confirming test count 273/40, resw key counts 350/113/55, 22 routes, 49 manifest file
  associations, 36 locale dirs, schema columns.
- Seed harness check: `python3 scripts/input_inject.py --help` OK; ctypes `XOpenDisplay(":0")` succeeds; `bash -n
  scripts/screenshot.sh` OK; `py_compile` OK.

### Artifacts

- Upstream graph: `/home/zain/Projects/screenbox/graphify-out/` (final files above).
- Port workspace: `/home/zain/Projects/screenbox-rs/{README.md,PLAN.md,BATCH_INDEX.md}`, `plan/phase-00…10-*.md`,
  `handoff/{PROTOCOL,CURRENT,phase-00…10}.md`, `context/{CONTEXT,architecture,playback,persistence,ui-design,
  localization,testing-and-input,performance,batch-log}.md`, `scripts/{input_inject.py,screenshot.sh}`.

### Follow-ups / next

- P0-B2 architecture decisions & spikes (active): finalize ADR-R1…R7 in `context/architecture.md`; run UI spikes
  (egui+wgpu+winit vs Slint) + libvlc load spike; record numbers in this log/perf.
- P0-B4 create remaining harness scripts (`make_fixtures.py`, `serve_fixtures.py`, `bench.py`, E2E runner).
- Owners for open verification items listed at the bottom of `context/CONTEXT.md`.

---

## P0-B2 — Architecture decisions & spikes

**Date:** 2026-12-16 · **Status:** DONE · **Plan:** `plan/phase-00-foundation-and-harness.md#p0-b2`

### What was done

Spikes were built and run outside the workspace (`/home/zain/Projects/.spikes`, **not** `/tmp` — `/tmp` is a 3.9 GB tmpfs
that cargo fills instantly). Four spikes: `spike-egui`, `spike-slint` (UI comparison), `spike-vlc3` and `spike-vlc4` (the
two libvlc ABIs). All ADR-R1…R7 decisions are now accepted in `context/architecture.md`.

Crucially, a deterministic test loop was established on this machine, because the developer session (Hyprland) is hostile
to E2E: new Xwayland windows are parked at x≈1922 off-screen, `wmctrl -e` is ignored, and ImageMagick `import` cannot
capture the root. A private Weston **headless** compositor + its own Xwayland on `:7` (1280×720, no WM) gives a stable root
that supports both XGetImage capture and XTEST injection. That loop is now packaged as `scripts/headless_x.sh` and
`scripts/spike_run.sh`, plus a new dependency-free capturer `scripts/screenshot_x11.py`.

### Measured numbers

| Spike | RSS | First frame | Steady frame time | Binary | Verdict |
|---|---|---|---|---|---|
| egui 0.38 + wgpu, X11 on headless `:7` | 132 MB | 115 ms | p50 14–16 ms, p95 18–23 ms, 60–67 fps | 18.7 MB | **chosen** |
| egui 0.38 + wgpu, Wayland native | 81 MB | 631 ms | p50 16.7 ms, p95 18–35 ms, 41–54 fps | 18.7 MB | chosen |
| Slint 1.19 femtovg, X11 | 144 MB | 173–430 ms | p50 16 ms but 27–62 fps swings, p95 up to 48 ms | 21.7 MB | rejected |
| Slint 1.19 femtovg, Wayland | 110 MB | 339 ms | p50 16.2 ms, p95 20–22 ms, 57–59 fps | 21.7 MB | rejected |
| libvlc 3.0.24, dummy vout | 58 MB, 10 thr | `Playing` at 5 ms | — | 0.4 MB probe | **primary target** |
| libvlc 4.0.0-dev, dummy vout | 58 MB, 13 thr | — | — | 0.4 MB probe | secondary (adapter) |

Full detail + caveats (wgpu does select the Intel iGPU via Vulkan on both surfaces, but the private Xwayland lacks DRI3 so
presentation likely takes a copy path; first-frame numbers are noisy; 132 MB exceeds the ≤70 MB idle budget and is now an
explicit P6-B1/P6-B2 tuning task) in `context/performance.md`.

### Key findings (promoted to domain context)

1. **UI: egui+wgpu wins on measurable grounds, not style.** Slint needed a real `ListView` before it was fair (its
   un-virtualized `ScrollView` instantiated all 10k rows → 235 MB / ~30 fps), then still showed erratic frame pacing and
   required a `FocusScope` + callback before XTEST key events reached the app. egui took `Ctrl+H`, `Ctrl+F`, typed text,
   click and scroll with no glue. → **ADR-R1 accepted.**
2. **VLC 3 and VLC 4 are not ABI-compatible, and this machine only has 4.x installed.** Same symbol names differ in arity
   (`libvlc_media_new_path`, `set_time`, `set_position`), the event manager is gone in 4.x (versioned callback struct
   instead), `stop` became `stop_async`, and track/parser/dialog APIs were renamed. → **ADR-R2: dual-backend adapter with
   a symbol probe**, not a single-ABI wrapper. 3.0.24 was downloaded as a pinned local test runtime.
3. **Preloading `libvlccore` removes the `LD_LIBRARY_PATH` requirement.** `dlopen` of the core lib by absolute path with
   `RTLD_GLOBAL`, then the versioned `libvlc.so`, makes both libvlc and its plugins resolve — verified by running the 3.x
   spike with `env -u LD_LIBRARY_PATH`. This is the shipping strategy for P4-B1.
4. **No window manager ⇒ no focus.** XTEST keyboard events were silently dropped until `focus-window` succeeded; on the
   headless display there is no WM to activate anything, so `input_inject.py` now falls back to
   `XRaiseWindow` + `XSetInputFocus`. A future E2E step that "does nothing" is almost always this.
5. Confirmed `import`/ImageMagick cannot capture here and `weston-screenshooter` hangs; the ctypes `XGetImage` capturer
   works on both `:0` and `:7`.

### Evidence

- `spikes/{egui,egui-wayland,slint,slint-wayland}/{app.log,metrics.txt,frames.txt,shot.png,shot-after.png}` — includes the
  proof markers `SPIKE_FIRST_FRAME_MS`, `SPIKE_FPS...ft_p95=`, `SPIKE_KEY=Ctrl+H injected_input_received`,
  `SPIKE_CLICK=button clicks=1`.
- `spike-vlc3` run against `~/.local/share/screenbox-rs/dev/vlc3` printed `LIBVLC_VERSION=3.0.24 Vetinari`,
  `EVENT_MANAGER_NON_NULL=true`, `ATTACHED_EVENTS=30`, `PLAY_RC=0`, a full `EVENT_SUMMARY` (Opening 0 ms, Playing 5 ms,
  LengthChanged 6000 ms, EndReached before Stopped, AudioVolume at teardown) and `CLEAN_SHUTDOWN_OK`.
- `spike-vlc4` against Cone printed `4.0.0-dev Otto Chriek`, fired `state_changed`/`length_changed`=6 000 000 callbacks and
  showed that polling `get_time()` in Buffering state returns garbage — the evidence behind "drive 4.x by callbacks".
- Headers for both versions fetched to `/tmp/vlc3-headers` (ephemeral) and `/tmp/vlc4-headers`; the durable conclusions are
  in `context/architecture.md` (ADR-R2 table) and `context/playback.md` §2.

### Artifacts

- `scripts/headless_x.sh`, `scripts/spike_run.sh`, `scripts/screenshot_x11.py` (all new, verified), hardened
  `scripts/input_inject.py` (`focus-window` without a WM; `--list-windows`).
- `context/performance.md` §3 spike table, `context/architecture.md` ADR-R1…R7, `context/playback.md` §2,
  `context/testing-and-input.md` §2.
- Pinned runtimes: `~/.local/share/screenbox-rs/dev/vlc3/root/usr/lib` (3.0.24; moved out of `/tmp`).

### Follow-ups / next

- **P0-B3** (active): create the 7-crate workspace, lints, `scripts/ci.sh`, `scripts/check-deps.sh`, CI workflow,
  licence/provenance files; CI must pass with no libvlc installed.
- Carried into P4-B1: implement `abi::v3`/`abi::v4` + probe; symbol audit table; `VLC_PLUGIN_PATH` handling; keep
  integration tests gated on `SCREENBOX_LIBVLC_DIR`.
- Carried into P6-B1/P6-B2: bring idle RSS down from the spike's 81–132 MB toward ≤70 MB (allocator, atlas/texture reuse,
  no per-frame allocation) or re-baseline the budget with data in P9-B3.
- Carried into P0-B4: build the real E2E runner on the `headless_x.sh` + `spike_run.sh` pattern.

---

## P0-B3 — Rust workspace & quality gates

**Date:** 2026-12-16 · **Status:** DONE · **Plan:** `plan/phase-00-foundation-and-harness.md#p0-b3`

### What was done

Created the real workspace: seven crates, one quality gate, and a dependency-boundary checker that actually fails on
violations. The workspace is now a git repository with the first commit (`P0-B3: create the Rust workspace and quality
gates`).

```
Cargo.toml                 workspace, edition 2024, rust 1.100, GPL-3.0-only
crates/screenbox-core      models enums messages playback media_source state services coordinators helpers testing
crates/screenbox-media     files sources metadata thumbnails subtitles search
crates/screenbox-db        schema cache playlists recent progress
crates/screenbox-vlc       abi/{v3,v4} player            (only crate allowed `unsafe` + libloading)
crates/screenbox-ui        tokens theme fonts widgets input shell video
crates/screenbox-i18n      29-locale table + resolution helpers (6 tests)
crates/screenbox-app       main.rs (binary `screenbox`), shell pages player view_models platform visualizer
```

Release profile: `opt-level=3, lto="thin", codegen-units=1, strip="symbols", panic="abort", debug=0`. Dev keeps
`debug=1`. Bench inherits release.

### How the boundaries are enforced

`scripts/check-deps.sh` parses `cargo metadata --no-deps` and asserts rules, rather than grepping `cargo tree` text:

| Rule | Meaning |
|---|---|
| core → nothing internal | `screenbox-core` is the bottom of the graph |
| ui → no core/media/db/vlc | the UI is a pure design/widget layer; the app supplies data |
| vlc → no media/db/ui | `screenbox-vlc` only implements core contracts |
| media, db → core only | |
| i18n → no workspace crate | |
| only `screenbox-app` may depend on `screenbox-ui` and `screenbox-vlc` | the binary is the only composition root |
| `unsafe` outside `screenbox-vlc` | source scan of every crate except the FFI boundary |

Also rejected at manifest level: a new workspace crate with no rule entry fails the check (so a crate cannot be added
silently). Proven in both directions — injecting `screenbox-core → screenbox-vlc` produced
`✗ screenbox-core -> screenbox-vlc (normal): forbidden edge` and exit 1; injecting an `unsafe` block into
`screenbox-core/src/helpers/mod.rs` produced `✗ …: `unsafe` outside screenbox-vlc` and exit 1; both reverted clean.

Note: the workspace lint `unsafe_code = "forbid"` makes the source-scan rule mostly redundant, but it also catches
`unsafe` reached through macros or in `#[allow]`-annotated code, and it documents intent in the checker itself.

### Gate results (all green)

```
cargo fmt --all -- --check                                   ok
cargo clippy --workspace --all-targets --all-features -D warnings   ok
scripts/check-deps.sh   7 crates, 32 forbidden edges, 3 single-owner rules   ok
cargo test --workspace                                      6 passed (screenbox-i18n)
cargo check --workspace --release                            ok
cargo doc --workspace --no-deps (RUSTDOCFLAGS=-D warnings)   ok
cargo build --workspace --release                            ok
cargo deny check            advisories ok, bans ok, licenses ok, sources ok
```

Clippy was verified to actually fail: a deliberately bad `fn f(v: &Vec<u32>)` produced
`error: writing &Vec instead of &[_] … clippy::ptr_arg` and a non-zero exit.

**Binary baseline:** `target/release/screenbox` = **318,648 bytes (311 KB)**, stripped, printing
`screenbox 0.1.0 (not yet wired up)`. This is the empty-app floor; record it as the P0-B3 baseline.

### Decisions and fixes made along the way

- **`screenbox-ui` does not depend on `screenbox-core`.** The original plan had `ui → core`; that would let widgets
  import domain types and slowly turn the UI into a second business layer. The UI is now purely tokens/widgets/input,
  and `screenbox-app` does the wiring. Recorded in `context/architecture.md` §2.
- **`screenbox-vlc` cannot inherit `[lints] workspace = true`** and override `unsafe_code`, so it declares its own lint
  table (`unsafe_code = "allow"`, `unsafe_op_in_unsafe_fn = "deny"`, plus the workspace's other lints).
- `cargo::unused_dependencies` is set to `allow` while crates are skeletons; flip it to `warn` in P1-B1 when
  `screenbox-core` has real modules.
- Workspace path dependencies carry `version = "0.1.0"` because `cargo-deny` bans version-less ("wildcard") path
  dependencies in publishable crates.
- `cargo-deny` allow-list includes `LGPL-2.1-*` (libvlc is loaded dynamically) and excludes `GPL-2.0-only`, which is
  incompatible with the project's GPL-3.0-only licence.

### Important correction to an earlier fact

The `screenbox-i18n` locale table was first written from memory and was **wrong** (it invented `zh-CN`, `sr-Latn-RS`,
`nb-NO`, and included the pending locales `fa-IR`/`da-DK`/`sv-SE`). Re-checked against
`Screenbox/Strings/` + the csproj exclusions: upstream uses **`zh-Hans`/`zh-Hant`, `sr-SP`, `si-LK`, a bare `vi`,
`no-NO`** — and 29 active locales with `af-ZA da-DK fa-IR no-NO sr-SP sv-SE ta-IN` excluded. The table in
`crates/screenbox-i18n/src/lib.rs` now matches the source and is guarded by tests that assert the count, the pending
exclusions, and that every RTL locale is active. `context/localization.md` was already correct.

### Artifacts

- Workspace: `Cargo.toml`, `Cargo.lock`, 7 crates, `rustfmt.toml`, `nextest.toml`, `deny.toml`, `_typos.toml`,
  `.gitignore`.
- Scripts: `scripts/ci.sh`, `scripts/check-deps.sh`.
- CI: `.github/workflows/rust-ci.yml` (gate, licence audit, and an opt-in libvlc integration job gated on
  `vars.RUN_VLC_TESTS`).
- Provenance: `LICENSE` (GPL-3.0, copied from upstream), `NOTICE.md`, `THIRD_PARTY.md`.
- Git: first commit `P0-B3: create the Rust workspace and quality gates`.

### Follow-ups / next

- **P0-B4** (active): fixture generator, HTTP range server, `bench.py`, E2E runner on the `headless_x.sh` +
  `spike_run.sh` pattern, `tests/e2e` skeleton, `tests/baselines/budgets.json`.
- P1-B1: turn `cargo::unused_dependencies` back to `warn`; add `clippy::pedantic` per crate as code lands.
- P4-B1: the `abi::v3`/`abi::v4` modules are declared but empty — the dual-backend loader lands there.

---

## P0-B4 — Test, input-injection & benchmark harness

**Date:** 2026-12-16 · **Status:** DONE · **Plan:** `plan/phase-00-foundation-and-harness.md#p0-b4`

### What was done

The harness is no longer a set of scripts that *should* work — it runs the real binary on a private display, injects real
XTEST input, asserts on markers the app emits, captures screenshots, samples memory and fails the build on a regression.
Everything below was executed on 2026-12-16 against `target/release/screenbox`.

```
scripts/make_fixtures.py      25 files / 9.4 MB from ffmpeg lavfi sources (no binaries in git)
scripts/serve_fixtures.py     HTTP server with real byte-range support
scripts/bench.py              /proc-based RSS/PSS/CPU/thread sampler + budget gate
tests/e2e/runner.py           declarative E2E driver, 7 cases at P0-B4 (8 after P0-B5 added print-manifest), JUnit output
tests/e2e/test_runner.py      20 harness unit tests (no display, no binary needed)
tests/baselines/budgets.json  shipping budgets + separate harness regression guards
crates/screenbox-app/src/{cli,e2e,probe}.rs   real window with SBX_E2E hooks
```

### Evidence

| Check | Result |
|---|---|
| `python3 scripts/make_fixtures.py` | 25 files, 9.4 MB; `ffprobe` confirms 2 audio + 2 subtitle tracks + 3 chapters in the MKV and 9 tags in the MP3 |
| Range server | 200 full / 206 `bytes=0-99` / 206 suffix / 206 open-ended / 416 unsatisfiable / 404 missing / 404 traversal |
| `bench.py` budget gate | 100 MB process vs 70 MB budget → `BREACH`, exit 1; CPU hog vs 1 % → `BREACH`, exit 1; bad PID → exit 2 |
| `runner.py run` | **7/7 cases pass** on `:5` (startup, input, click, scroll, idle-memory, bad-args, print-dirs) |
| `python3 -m unittest discover -s tests/e2e` | 20 passed |
| `./scripts/ci.sh` | **CI PASSED** — fmt, clippy `-D warnings`, boundary check, 19 Rust tests, 20 harness tests, release check, docs, release build |

Measured baselines (recorded in `context/performance.md` §3): release binary **15.2 MB** (up from 311 KB once
eframe/egui/wgpu/fonts are linked), first frame **137–455 ms**, probe idle RSS **127–129 MB** (PSS 87 MB, 14 threads).

### Four real bugs the harness found by being run, not just written

1. **XTEST silently drops events to an unfocused window.** The `startup` case never focused the window, so `ctrl+q` did
   nothing and the case hung for 10 s before failing. Fixed by auto-focusing inside `Runner.inject()` before the first
   injected event, so no case can forget; `focus` remains an explicit step. This is the same trap recorded in P0-B2 —
   now it is structurally impossible to hit.
2. **All markers shared one timestamp.** The runner stamped markers when it *read* the log file, so a whole batch got
   the same `t`. Every marker now carries `at=<ms since start>` emitted by the app, and the runner prefers it. Any
   latency assertion written against the old scheme would have been meaningless.
3. **Every glyph rendered as an empty box.** `eframe` was declared with `default-features = false` and without
   `default_fonts`, so there was no font atlas. Caught only by looking at a captured screenshot (24 KB → 61 KB after the
   fix). Two assertions now guard it: `assert_screenshot_not_blank` (distinct-colour count) and
   `assert_screenshot_has_text` (horizontal luminance edge count, ~11k on a real frame vs a near-zero count when text is
   missing), computed with a stdlib-only PNG decoder so CI needs no Pillow.
4. **`budgets.json` conflated shipping budgets with probe measurements.** Comparing a probe window against the 70 MB
   shipping idle budget is meaningless and would have led to either a weakened budget or a permanently red suite. Split
   into `budgets` (shipping, untouched) and `harness_budgets` (prefix `harness.`, regression guards).

### Design notes

- Markers are `SBX_E2E <event> at=<ms> k=v …`, values percent-encoded for space/`=`/`%`/newline. Emitted only with
  `--test-mode` (or `--test-fast-animations`, which implies it) so normal runs stay quiet.
- Each case gets a private XDG data/config/cache tree under `tests/e2e/out/<case>/xdg/`, so runs cannot leak state into
  each other or into the developer's real library.
- Button clicks use the app's own reported root coordinates (`button` marker with `sx`/`sy`) instead of guessed pixel
  offsets. When a backend cannot report the window origin, `click_button` fails loudly rather than clicking blind.
- `frame` markers report fps/p50/p95/max; the probe redraws continuously on purpose to exercise the video path, which is
  why its idle CPU is ~205 % of a core. That is a property of the probe, not of the shipping app, and is documented as
  such so nobody "fixes" a non-bug.
- Fixtures are generated, never committed: `make_fixtures.py` is deterministic, so CI and a fresh clone produce identical
  files. `.gitignore` excludes `tests/e2e/out/`.

### Follow-ups / next

- **P0-B5** (active): `.resw` extraction pipeline, key-parity tests, manifest extraction, asset inventory.
- P7-B1 replaces the probe window with the real shell; the `SBX_E2E` contract (markers, flags, `--print-dirs`) should be
  preserved so every E2E case keeps working.
- P9-B2/P9-B3 extend the case catalog per page and re-measure budgets on the real compositor; the probe numbers are a
  lower bound, not a target.
- `scripts/screenshot.sh` is still Wayland-`grim`-only and unused by the harness; either retire it in P9-B2 or make it
  delegate to `screenshot_x11.py`.

---

## P0-B5 — Localization & manifest extraction pipeline

**Date:** 2026-12-16 · **Status:** DONE · **Plan:** `plan/phase-00-foundation-and-harness.md#p0-b5`

**Scope decision (user, this batch):** the port ships **English only**. No other language's `.resw` is extracted,
validated or tested. The pipeline is locale-generic so a second language is a resource directory, not a code change —
but every deliverable below is en-US.

### What was done

```
crates/screenbox-i18n/resources/en-US/*.resw   3 verbatim upstream files (96,819 B)
crates/screenbox-i18n/build.rs                 .resw -> src/generated.rs (quick-xml, build-dep only)
crates/screenbox-i18n/src/generated.rs         506 keys, 2,177 lines, 62 KB, #[rustfmt::skip]
crates/screenbox-i18n/src/lib.rs               lookup/format/plural/variant/locale + 14 tests
crates/screenbox-app/resources/Package.appxmanifest   verbatim upstream manifest (30,035 B)
crates/screenbox-app/build.rs                  manifest -> resources/manifest.json + typed Rust tables
crates/screenbox-app/src/manifest.rs           typed wrapper + 12 tests; `--print-manifest`
scripts/check-generated.py                     staleness + upstream-drift gate (wired into ci.sh)
context/assets.md                              asset/licence inventory + per-batch copy plan
```

### Evidence

| Check | Result |
|---|---|
| `cargo test -p screenbox-i18n` | **14 passed** + 1 doctest |
| `cargo test -p screenbox-app` | **26 passed** (12 manifest + probe string-table/window-title tests) |
| `python3 scripts/check-generated.py` | all generated artefacts current; 4 mirrored sources identical to upstream |
| `screenbox --print-manifest` | 47 associations / 59 extensions / 42 MIME types; every display key resolves |
| `runner.py run` on `:5` | **8/8 cases** (new `print-manifest` case) |
| `./scripts/ci.sh` | **CI PASSED** (fmt, clippy `-D warnings`, boundaries, tests, harness, generated artefacts, docs, release build) |
| Build-script cost | i18n rebuild **533 ms**, app rebuild incl. i18n **2,930 ms**, no-op **158 ms** |

### Facts established (details in `context/localization.md`)

- **506 en-US keys**: `Resources.resw` 346, `KeyboardResources.resw` 109, `ManifestResources.resw` 51. The raw
  `<data name=` grep counts 350/113/55 = 518 because **4 matches are inside the `<xsd:schema>` comment block** — a
  discrepancy that had been carried as "518 keys" since P0-B1.
- 9 plural families (18 keys, 3 with a `_None` form), 5 variant families (11 keys). One `&amp;` entity in the whole
  set (`AudioAndCaption` = "Audio & captions"), no newlines/tabs/backslashes/non-ASCII, longest value 150 chars, all
  keys valid Rust identifiers.
- **Manifest: 47 associations, 59 extensions** — the raw `grep` finds 49 because **`.dvr-ms` and `.wpl` are commented
  out** in the source. 22 audio / 24 video / 1 playlist association; 26/31/2 extensions; 42 distinct MIME types.
- 4 file types have **no `ContentType` upstream** (`.ape`, `.nist`, `.vob`, `.wtv`). Windows resolves those from the
  registry; a `.desktop` file must name one, so the build supplies documented fallbacks and marks them as
  not-upstream in the code.
- `FilesHelpers` cross-check: 54 extensions in code vs 59 in the manifest → 6 manifest-only (`.3gp2 .3gpp .adts .mka
  .mpg4 .qt`, openable but not library-indexed) and 1 helpers-only (`.mpa`, indexed but not double-clickable). No
  media-kind disagreements on the 53 shared ones. Manifest is authoritative for opening/`.desktop`; `FilesHelpers`
  for scanning. Recorded rather than merged.
- **Music Tunnel is MIT, not GPL-3.0** — its own `License.txt` (© 2023 Dani John) is authoritative. `THIRD_PARTY.md`
  corrected.

### Three bugs the implementation found

1. **`<Identity/>` and `<uap:SplashScreen/>` are self-closing.** The first parser pass only handled `Event::Start`, so
   identity name/publisher/version came out empty and the splash path was dropped. Caught by reading the generated
   JSON, not by a test — the fix went into the `Event::Empty` arm and tests now pin the identity.
2. **`Box::leak` in an accessor.** The generated table first stored a slice of `GeneratedFileType` structs while the
   runtime API exposed `(extension, mime)` tuples, so `associations()` had to reshape them. The first attempt
   allocated per call; the second cached it in a `OnceLock` with `Box::leak` — still an unnecessary leak. Fixed at
   the source: the generator now emits the tuple slices directly, `associations()` is an allocation-free
   `map` over the static table, and a test asserts repeated calls hand out the same memory.
3. **`cargo fmt` fought the generator.** `rustfmt.toml`'s `ignore` is nightly-only, so the generated file was
   reformatted on every `cargo fmt` and regenerated on every build — an endless diff. `#[rustfmt::skip]` on the
   module fixes it; `check-generated.py` verifies freshness instead of formatting.

### Design notes

- Generated code is committed, not written to `OUT_DIR`: 506 keys are reviewable in a diff and greppable. It is only
  rewritten when the content changes, and CI fails if it is stale, so "committed" cannot mean "out of date".
- Key enum is sorted by name, so the discriminant is the table index (O(1) lookup) and `from_key_name` binary-searches.
- `lookup_in(locale, key)` falls back per key, which is what upstream's own build does (e.g. `ca-ES` has no
  `KeyboardResources.resw`). A partially translated locale is therefore valid by construction.
- The app actually uses the table: window title, sidebar labels and the search placeholder come from `Key`s, so
  `screenbox-i18n` is in the binary rather than only in tests. `--print-manifest` renders association names through
  `ManifestResources` keys.
- No RTL flag, no pseudo-localisation, no locale switch UI: dead code and untestable paths while one LTR language
  ships. The language picker is specified as hidden until `SUPPORTED_LOCALES` has a second entry (P7-B9).

### Licence audit failure fixed (pre-existing, surfaced here)

`cargo deny check` was **red on `main`** and nobody knew: P0-B4 made `default_fonts` mandatory (without it egui renders
empty boxes) which pulls in `epaint_default_fonts`, whose licence expression is
`(MIT OR Apache-2.0) AND OFL-1.1 AND Ubuntu-font-1.0` — two font licences absent from the allow-list. `scripts/ci.sh`
never ran `cargo deny`, only the GitHub workflow did, so the local gate stayed green. Fixed by:

- `deny.toml`: `exceptions = [{ crate = "epaint_default_fonts", allow = ["OFL-1.1", "Ubuntu-font-1.0"] }]` — scoped to
  that one crate so no ordinary dependency can use a font licence by accident.
- `scripts/ci.sh`: a `cargo deny` step (skipped with a visible notice when the binary is absent, so a bare runner
  still passes). The local gate now matches the workflow.
- `THIRD_PARTY.md`: a section listing the bundled fonts and their licences, with the P10-B1 packaging obligation to
  ship the licence texts.

### Follow-ups / next

- **P1-B1** (next): domain models & enums.
- P2-B2 uses `manifest::kind_for_extension` + the `FilesHelpers` list; P8-B2 generates `MimeType=` from
  `manifest.json`; P6-B1/P8-B2/P7-B13 copy assets per `context/assets.md`.
- Downstream plans were rewritten to drop RTL/pseudo-locale/multi-language acceptance criteria (phase 06, 07, 09 and
  their handoffs) so no later batch is scheduled work the scope does not include.

---

## P1-B1 — Domain models & enums

- **Date:** 2026-12-16
- **Status:** DONE
- **Plan:** `plan/phase-01-core-runtime.md#p1-b1---domain-models--enums`
- **Objective:** port the 16 enums (15 files) and 27 model/DTO files of `Screenbox.Core/{Enums,Models}` into
  `screenbox-core` with exact discriminants, defaults, equality and JSON semantics — the vocabulary every later batch
  shares.

### What was done

```
crates/screenbox-core/src/time/{mod,span,date_time}.rs     TimeSpan (100 ns ticks), DateTimeOffset (UTC ticks + offset)
crates/screenbox-core/src/enums/{mod,int_enum,media,notification,playback,recent,search,sort,ui}.rs
                                                           16 enums via one csharp_enum! macro
crates/screenbox-core/src/models/{mod,media,library,queue,dto,search,misc}.rs   27 upstream types
crates/screenbox-core/tests/json_parity.rs                 9 golden-JSON parity tests
crates/screenbox-core/tests/fixtures/json/*.json           4 tracked fixtures
Cargo.toml, crates/screenbox-core/Cargo.toml               + serde, serde_json, uuid (v4)
```

- **Enums:** one macro generates `#[repr(i32)]` with the C# discriminants, `ALL`/`COUNT`, `as_i32`/`from_i32`,
  `as_str`/`from_str_exact`, `Default` = first variant, `Display`, `FromStr`, and serde that writes the member name and
  reads a name **or** an integer (what `JsonStringEnumConverter` accepts). Unknown integers/names are errors, not
  `Unknown`: a row written by a newer version must surface, not silently degrade.
- **Time:** `TimeSpan` and `DateTimeOffset` are newtypes over the exact .NET tick counts, so the SQLite `*_ticks`
  columns are the wire format rather than a lossy conversion. Both serialize to the strings `System.Text.Json` writes
  and parse more leniently than they write.
- **Models:** plain structs with `#[serde(rename_all = "PascalCase")]`; every nullable upstream property is
  `Option<T>`; every default matches the C# initializer. `SqlParameterDto.Value` (`object` + `DBNull`) became a
  `SqlValue` enum so the P3 binder is an exhaustive match instead of a downcast chain.
- **View-model inversion:** models that upstream reference `MediaViewModel`/`AlbumViewModel`/`PlaylistViewModel`/
  `QueueItemViewModel` take strings as parameters (`QueueOrigin::*`), are generic over entity handles
  (`MusicLibrary<S,A,R>`, `QueueSession<S>`, `SearchResult<S,A,B,P>`, `PlaylistThumbnailItem<S>`) or use a trait
  (`MediaRecordSource`, `QueueSlot`, `Located`). P5-B3 instantiates them without touching this logic.
- **Platform inversion:** `StorageFileQueryResult` → `NeighboringFilesQuery` trait; LibVLC `RendererItem` → a plain
  `Renderer` description; `SearchSuggestion.Data`'s `object?` → `SearchSuggestionData` enum.

### Evidence

| Check | Result |
|---|---|
| `cargo test -p screenbox-core` | **79 tests** (70 lib + 9 parity), 0 failed |
| `cargo clippy --workspace --all-targets --all-features -- -D warnings` | clean |
| `./scripts/check-deps.sh` | boundaries respected (core still depends on no workspace crate, no `unsafe`) |
| `cargo deny check` | advisories/bans/licenses/sources ok (uuid is MIT OR Apache-2.0) |
| `./scripts/ci.sh` | CI PASSED |

### Facts established

- `SearchSuggestionType` has **no `History` member**; the phase plan guessed one. 8 members, `None` = 0.
- `PlayerAutoResizeOption`'s settings default is `Never` (2), not the enum's first variant — P3-B3 must pass defaults
  explicitly rather than relying on `Default`.
- `QueueOrigin` rules, all verified from source and pinned by tests: `TrackItemsIndividually` = `SingleMedia ||
  (MediaCollection && SourceId empty)`; `GetEntryId()` = `"{kind int}|{normalize(SourceId or Title)}"`;
  `NormalizeLocation` lowercases paths but leaves absolute non-`file` URIs alone; `Matches` requires the same kind,
  a container origin, and equal normalized ids. Windows drive paths (`C:\`, `C:/`, `C|/`) count as file paths.
- `QueueSession` starts with `CurrentIndex = -1` (not 0) unless a constructor selects an item; `Guid.Empty` is a real
  state the coordinator uses for "no session"; the copy constructor preserves `SessionId` and shares slot objects.
- `RawMediaRecordDto::ToMediaInfo` takes `VideoInfo.Bitrate` from `VideoBitrate` (never the music `Bitrate` column) and
  drops all tag columns for non-music/non-video types, keeping only title/year/duration on both tag sets.
- `MusicLibrary.Empty` still carries non-null `UnknownAlbum`/`UnknownArtist` placeholders because callers compare them
  by identity; the port exposes them as stable `Arc`s. Both libraries build their location index lazily and keep the
  **first** entry for a duplicate location (`TryAdd`).
- Tick encoding (now also in `context/architecture.md`): `date_added` = `UtcDateTime.Ticks`, `last_played` /
  `last_updated` = `UtcTicks`, `duration_ticks` / `position_ticks` = `TimeSpan.Ticks`.
- JSON: `System.Text.Json` writes every property (including `null` and defaults), PascalCase names, enums as names.
  `serde_json` writes `'`/`+` literally where .NET's default encoder emits `\u0027`/`\u002B` — same parsed value,
  different bytes; parity tests compare values, and the one byte-level check is on the date/span strings.

### Bugs the implementation found

1. **Civil-date conversion was off by 719 468 days.** The first `civil_from_days` reused the Unix-epoch constant, but
   day 0 here is `0001-01-01`, so the correct shift is `+306`. Caught by the boundary table test
   (`0 → 0001-01-01`, `738 944 → 2024-02-29`), not by the ISO round-trip, which was self-consistent.
2. **Offset parsing validated the wrong slice.** `parse_offset` checked `rest` (which still contains the `:`) instead of
   the hour and minute digits separately, so `+05:30` failed and `+99:99` could have passed. Fixed by splitting first.
3. **`TimeSpan::from_millis_f64(1.000_05)` rounds to `10 001` ticks** — 0.5 tick rounds away from zero, like .NET.
   Pinned by a test so a future "simplification" to `as` casting is caught.

### Design notes

- Enums serialize by name for **all** types even though only `MediaPlaybackType` has an upstream JSON contract. The
  alternative — names for one, integers for the rest — would have needed `serde_repr` in one place and a string
  converter in another, and a future DTO that gains a JSON contract would silently write the wrong form. Integer
  persistence goes through `as_i32`, which is explicit at the SQL boundary.
- `QueueSession` is generic over `QueueSlot` rather than holding `Arc<MediaViewModel>` directly. That is what lets the
  session logic (identity, origin stamping, index bookkeeping, shuffle backup) be written and tested now, and reused by
  P4-B6/P5-B3 with the real slot type.
- `QueueSession::set_origin` cannot stamp a slot that another session still holds (`Arc::get_mut` returns `None`).
  Upstream mutates the shared `QueueItemViewModel` in place. Every call site (`QueueService`, `MediaCollectionViewModel`)
  stamps a freshly built session, so the divergence is unreachable — documented at the method rather than papered over
  with interior mutability that would make slot identity ambiguous.
- Golden fixtures are committed under `crates/screenbox-core/tests/fixtures/json/` because the repository-root
  `tests/fixtures/` is regenerated and git-ignored. A JSON contract that only exists on the machine that generated it
  is not a contract.

### Follow-ups / next

- **P1-B2** (next): reactive state, collections and messaging.
- P2-B5 ports `MediaGroupingHelpers`/album-artist keys on top of `MusicLibrary`.
- P3-B2 uses the DTOs as-is; the SQL binder maps `SqlValue` → rusqlite and `*_ticks` ↔ `TimeSpan`/`DateTimeOffset`.
- P3-B5 replaces `SearchSuggestionData`'s placeholders with the real entities; P4-B2 keys the buffer by `QueueSlot`
  identity; P4-B4 fills `Renderer` from the libvlc discoverer; P5-B3 instantiates the generic models.

---

## P1-B2 — Reactive state, collections & messaging

- **Date:** 2026-12-16
- **Status:** DONE
- **Plan:** `plan/phase-01-core-runtime.md#p1-b2---reactive-state-collections--messaging`
- **Objective:** port the reactive runtime every later batch is written against — observable state primitives, the
  12 Contexts with exact properties and defaults, clock-driven timers, `BulkObservableCollection<T>` semantics and
  range change events, a typed message broker with all message types, a sync-only `Dispatcher`, deterministic test
  doubles, and the ported upstream tests.

### What was done

```
crates/screenbox-core/src/state/{mod,property,contexts,timer}.rs
                                                    Property<T>, ContextNotifier, 12 contexts, settings storage/cache/
                                                    settings_context! macro, Clock/SystemClock/TimerQueue/Timer
crates/screenbox-core/src/collections.rs            ObservableCollection, BulkObservableCollection, CollectionChange,
                                                    DeferredScope, sync_items{,_by}, clear_items, ObservableList
crates/screenbox-core/src/messaging/mod.rs          MessageBus, Subscription, MessageSender, ReplySlot<T>,
                                                    PropertyChangedMessage<T>, AsyncRequestMessage trait
crates/screenbox-core/src/messages/{mod,value,request,dialog,notification,plain,suspending}.rs
                                                    34 message types (33 source files) + SettingChangedMessage<C,T>
crates/screenbox-core/src/dispatch.rs               Dispatcher trait + Queue/Thread/Inline/Closed dispatchers
crates/screenbox-core/src/helpers/cancellation.rs   CancellationToken
crates/screenbox-core/src/testing/mod.rs            TestClock, TestDispatcher, MemorySettingsStorage
crates/screenbox-core/tests/collections.rs          32 tests (13 BulkObservableCollection + 17 CollectionExtensions
                                                    + 2 change-event)
crates/screenbox-core/tests/state_and_messaging.rs  19 tests (SettingsContextTests, RecentContextTests, contexts,
                                                    broker lifetime, P1-B2 stress check)
```

- **Observable state:** `Property<T>` owns value + local `(SubscriptionId, FnMut(&old, &new))` listeners; `set`
  checks equality first and returns `false` without notifying. Contexts are plain structs where writes take
  `&mut self` (single writer, ADR-R4), reads return `&T`/`T`, and every property has an `on_x_changed` listener slot.
  `ContextNotifier` carries a monotonic `ContextId` and an optional `Rc<MessageBus>`; a context with no bus still
  notifies local listeners, and a context outliving its bus is a no-op on the dead bus (tested).
- **12 contexts**, exact upstream property/default tables (incl. 5/4/6/21 settings properties): `PlayerContext<P>`,
  `LibraryContext<S,A,R,V>`, `PlaylistsContext<P>`, `PlayQueueContext<S>`, `RecentContext<I>` (`MAX_RECENT_ITEMS =
  100`), `CastContext<W>`, `WindowContext`, and `General/Library/Playback/PlayerSettingsContext`.
  `PlayQueueContext.items` and `PlaylistsContext.playlists` expose the collections for in-place mutation
  (`items_mut()`, `items()`, `replace_items`).
- **Settings:** object-safe `SettingsStorage` (`Box<dyn Any + Send + Sync>` store) + blanket `SettingsStorageExt`
  with typed `get_value`/`set_value` returning the default on a missing **or mistyped** key. `SettingsCache` caches
  by key with the enum cached as the enum, storage written as `i32`; an invalid stored enum integer reads as the
  default. Write order: cache-hit-and-equal → `false` (no write, no notification); otherwise cache, storage,
  local listener, `PropertyChangedMessage<T>`, `SettingChangedMessage<Self,T>`. First write reads the previous
  value from storage (`T::default()` when absent) and always writes and notifies. `settings_context!` generates the
  typed accessors from one `Field: Type => { key, default, get, set }` table per context (dispatch through the
  `SettingKind` trait, not `as`).
- **Timers:** `TimerQueue::with_now(Box<dyn Fn() -> u128>)` owns all timers; `poll`/`poll_until` fire due timers in
  `(deadline, creation order)`; repeating re-arms at `deadline + interval`; `INFINITE`/zero/negative never arm;
  callback may arm/stop/debounce others; dropping the last `Timer` handle unregisters (weak registry); `clone_handle()`
  for self-referential callbacks; `debounce(cb, delay, restart)`.
- **Collections:** `ObservableCollection<T>` (one event per mutation; `Insert`/`Remove`/`Replace`/`Move`/`Reset`;
  `Reset` raises `Count`, `Item[]`, then `Reset`); `BulkObservableCollection<T>` derefs to it and adds
  `add_range`/`remove_range`/`remove_range_by`/`replace_all` with upstream's single-Reset rules and nested
  `defer_notifications` (outermost drop emits one `Reset` only if something changed). `sync_items`/`sync_items_by`
  reproduce `CollectionExtensions.SyncItems` event-for-event (never `Move`; comparer variants exist because
  `Arc<S>` compares by value while upstream's `IndexOf` compares references).
- **Messaging:** thread-confined `MessageBus` (`Rc<RefCell<Registry>>`), `subscribe::<T>(FnMut(&mut T))` returns a
  RAII `Subscription`; `broadcast` calls handlers of the exact type in registration order and returns the count.
  Handlers may subscribe/unsubscribe; same-registration re-entry panics (documented + tested); a panicking handler
  propagates but leaves the bus usable; `MessageSender` holds a `Weak` and no-ops on a dropped bus. `ReplySlot<T>`
  is the only `Send` piece (`Arc<Mutex>` + `Condvar`) — request messages carry it; `claim` then `reply` from another
  thread; `AsyncRequestMessage` trait exposes `claim`/`reply`/`slot`. `SuspendingMessage` collects
  `SuspendingTask(Box<dyn FnOnce() + Send>)`.
- **Dispatcher:** `Dispatcher` trait (`try_enqueue`, `has_thread_access`, `try_execute_or_enqueue`) with
  `QueueDispatcher` (FIFO drain), `ThreadDispatcher::new(ui_thread_id, post)` + `DispatcherGuard`,
  `InlineDispatcher`, `ClosedDispatcher`, `TestDispatcher`. Sync closures only — no `Future`/async entry point
  anywhere in the API (the API-level form of upstream ADR-0003).
- **Testing doubles:** `TestClock` (advanceable `Rc<Cell<u128>>`, `queue()`, `advance_and_poll`), `TestDispatcher`
  (`run_pending` runs nested FIFO, `run_next`, `clear`, `detached()` for background-thread modelling),
  `MemorySettingsStorage` (clone-shared, typed reads, mistyped key → default).
- **Enums:** three WinRT enums added in `enums/system.rs` (`ElementTheme`, `MediaPlaybackAutoRepeatMode`,
  `NavigationViewDisplayMode`, registered in the contiguity test); `PersistedEnum` trait in `enums/mod.rs`;
  `TimeSpan::INFINITE` + `is_infinite()`; `QueueSession<S>: Clone` (shares slot handles); `Size` in `models/misc.rs`.

### Evidence

| Check | Result |
|---|---|
| `cargo test -p screenbox-core` | **221 tests** (161 lib + 32 collections + 9 JSON + 19 state/messaging) + 3 doc tests, 0 failed |
| `cargo clippy --workspace --all-targets --all-features -- -D warnings` | clean |
| `RUSTDOCFLAGS='-D warnings' cargo doc -p screenbox-core --no-deps` | clean |
| `./scripts/check-deps.sh` | boundaries respected (`screenbox-core` still depends on no workspace crate and has no `unsafe`) |
| `cargo deny check` | ok |
| Stress check (`--test state_and_messaging stress -- --nocapture`) | **100 000 collection events + 10 000 broadcasts in 18.4 ms (167 ns/event)** — gate ≤ 100 ms, logged not asserted in CI |
| `./scripts/ci.sh` | CI PASSED |

Ported upstream tests: all **13** `BulkObservableCollectionTests`, the **17** non-group `CollectionExtensionsTests`
(`SyncObservableGroups` stays in P2-B5 with the grouping types), **6** `SettingsContextTests` equivalents, **2**
`RecentContextTests` equivalents. Three upstream tests are structurally unportable (they pass the collection itself
or a read-only wrapper over it as the `ReplaceAll`/`AddRange` argument, which Rust's borrow rules reject); a
filtered-copy test pins the same collect-before-mutate behaviour. `DispatcherQueueTests` has no upstream file (only
`DispatcherQueueTestHelper.cs`, a WinRT queue bootstrap); ordering/nesting tests live in `testing` and
`dispatch.rs` instead.

### Plan-vs-source corrections

1. **Message count: 33 files, 34 message types.** `QueuePlaybackStateChangedMessage.cs` declares
   `QueuePlaybackStateChangedMessage`, `QueuePlaybackStateRequestMessage` and the `QueuePlaybackState` record.
   `SettingChangedMessage<TContext, TValue>` is upstream's own file/type (the plan did not list it); no extra
   message was invented.
2. **The plan said "timers … (tokio time in tests)".** No tokio: an `Rc<Cell<u128>>` clock in `testing/` is
   deterministic, and `screenbox-core` still has no async runtime.
3. **`PlayerContext`/window/cast property discovery** matched the plan; `PlayQueueContext`'s collections are mutated
   in place rather than replaced, so they are exposed by `&mut` rather than a cloned snapshot.
4. **Library context is generic** (`LibraryContext<S,A,R,V>`) because `MusicLibrary`/`VideosLibrary` are (P1-B1);
   P5-B3 instantiates with its real handles.

### Facts established

- Message inventory table (all 34 types, files/kinds/payloads/reply types) and API summary are in
  `context/architecture.md` under "State, collections, messaging, dispatcher & timers".
- Settings write order and the `GetCore`/`SetCore` first-write semantics are pinned by
  `tests/state_and_messaging.rs` (including: a mistyped stored value reads as default and an equal write leaves the
## P5-B3 — Collection ViewModels, factories & grouping

### What was done

Ported the canonical entity and container layer into `crates/screenbox-core/src/view_models/` (20 modules:
`media`, `media_collection`, `playlist`, `playlist_item`, `recent_media_item`, `storage_item`, `album`,
`artist`, `selection`, `property`, `home_page`, `albums_page`, `songs_page`, `music_page`,
`base_music_content`, `page_grouping`, `common`, `playlist_details_page`, `queue_item`), the four factories in
`src/factories/` (`media`, `album`, `artist`, `storage_item`), and `helpers/{stable_text,messenger_extensions}.rs`
plus `KeyedGroup`/`sync_keyed_groups` and the group aliases in `helpers/grouping.rs`. The `RecentItem` trait
gained default card operations so the home page never downcasts. Added ten integration test files (92 tests) with a
shared `tests/support` double module. Tasks T5.3.1–T5.3.4 complete.

### Facts established

- `MediaViewModel` is the one shared entity: `Arc`-shared, not `Clone`, `Send + Sync`, interior mutability,
  stable `&str`/`&MediaInfo` returns via `StableText` and leaked overrides. It implements `Located`, `Named`,
  `QueueMedia`, `LibraryMediaEntity` and `MediaRecordSource`. Container and library handles share the pointer;
  identity is `Arc::ptr_eq`.
- `QueueItemViewModel<M>` owns per-slot badge atomics and a container-only origin: two slots wrapping the same
  media never share `IsMediaActive`/`IsPlaying`, and an individually tracked origin is dropped.
- `RecentMediaItemViewModel` badges are independent of queue slots and become active only when the queue tracks
  items individually; `bind_playback` subscribes and syncs the initial request in one call.
- `PlaylistViewModel` drives the collage state machine (`ReadCache → Build → ApplyBytes`) with a version + token
  per job: concurrent loads join the in-flight job, refresh supersedes and cancels, a superseded load never deletes
  the cache, and a load during a refresh neither reads nor cancels it. Entries are distinct wrappers over canonical
  media; a thumbnail is a handle over encoded bytes (core does not decode images).
- `AlbumsPageViewModel`/`SongsPageViewModel`: groups sync in place below `SYNC_LIMIT = 5000` and are replaced
  above; genre validation clears a missing genre only once loading has finished; `SelectedGenre` setter is
  `OnSelectedGenreChanged` (re-filter/re-group only).
- `PlaylistState::on_items_changed` runs inside the collection's mutation borrow, so it cannot read its own item
  list; `should_refresh_thumbnail` uses `try_borrow`.
- `QueueService::media_for_file` creates a `FileMediaSource` directly, so a playlist file reached through a
  folder/collection is not expanded (upstream routes it through the media factory's source factory).
- Each `TestClock::queue()` call creates a separate `TimerQueue` scheduler sharing only the clock; a debounce test
  must pass the same queue to the view model and to `advance_and_poll`.
- `QueuePlaybackState<M>` has a manual `Clone` (the derive added an unnecessary `M: Clone` bound over `Arc<M>`).

### Decisions and deviations

- **Synchronous state machines instead of `async`:** parked thumbnail service calls are resumed explicitly
  (`resume_thumbnail`), and timers run on `TimerQueue`/`TestClock`; tests use gated backends instead of threads or
  sleeps.
- **External playback binding:** `bind_playback(bus, &Arc<vm>)` returns an RAII subscription; view models do not
  store the bus, keeping entities `Send + Sync`.
- **Deferred to P7 as UI-bound with no upstream unit tests:** `NotificationViewModel`,
  `VolumeViewModel`, `PlaybackSessionViewModel`.
- **WinRT-specific test cases adapted:** the content-type case uses an image extension (the port carries only the
  image MIME subset); StorageFile-based pickers and dispatcher gating are replaced by scripted doubles.
- `#[allow(clippy::arc_with_non_send_sync)]` only in tests where the upstream API is `Arc`-shaped but the
  UI-thread-confined type is not `Send`.

### Evidence

- `cargo fmt --all -- --check` — clean.
- `cargo clippy --offline --workspace --all-targets --all-features -- -D warnings` — clean.
- `cargo test --offline` (workspace) — **1223 passed, 0 failed, 3 ignored** (up from 1128); the ten new view-model
  suites are 92 tests, `screenbox-core` lib tests 423.
- `RUSTDOCFLAGS="-D warnings" cargo doc --offline --no-deps --workspace` — clean.
- `scripts/check-deps.sh` — OK (7 crates, 32 forbidden edges, 3 single-owner rules).
- `cargo deny --offline check` — advisories, bans, licenses, sources ok.
- `./scripts/ci.sh` — PASSED.

### Follow-ups

- **P6-B1:** design tokens, typography, icons & theme (next batch; stop here per the phase end note).
- **P7:** wire the playback bindings at startup, expose the page commands to the Fluent UI, and port the deferred
  player/notification view models with their pages.
Reopened and fixed **2026-12-20**: `QueueService::media_for_file` bypassed `MediaSourceFactory`/`MediaViewModelFactory`, so playlist files did not expand and expanded entries lost metadata (see next section).

### P5-B3 fix — QueueService playlist resolution (2026-12-20)

Reopened P5-B3 because `QueueService::media_for_file` bypassed `MediaSourceFactory`/`MediaViewModelFactory`, so
M3U/M3U8 playlists reached through files, folders, file URIs, collection resolution or neighbor lists never expanded,
expanded entries lost playlist title/durations, and malformed URIs silently fell back to `FileMediaSource`.

- **What changed:** `QueueMediaFactory` gained `create_expanded`, `get_or_create_file` and `get_or_create_uri`.
  `MediaViewModelFactory` implements the lookups against the canonical library snapshot (file URIs normalize to
  local paths; remote URIs match original strings) and `create_expanded` always returns a fresh handle with the
  entry's title and both durations so library entities are not mutated. `QueueService::parse_file`/`parse_uri`
  return `Result<_, MediaSourceError>` and route through the factory; `append_storage_file` propagates errors, with
  `try_parse_queue`, `try_resolve_collection_queue`, `create_single_file_queue` and neighbor parsing mapping failure
  to `None` (no silent file fallback). `QueueCoordinator::items_for_expanded` uses `create_expanded`.
- **Tests:** new `crates/screenbox-core/tests/queue_service_playlist.rs` covers ordinary folder files, folder
  M3U/M3U8 expansion with ordering/titles/both durations, empty playlist fallback, direct file/collection
  resolution, `file:` URI playlists, remote URI single-item semantics, invalid/empty/missing locations,
  `expand_playlists=false` neighbors, and canonical identity vs fresh expanded entries via the real
  `MediaViewModelFactory`/`DefaultMediaSourceFactory`. Restored a real-factory playlist-based
  `MediaCollectionViewModel` scenario (entries + collection origin + active-toggle) and added
  `get_or_create_uri` factory tests.
- **Evidence (2026-12-20):** workspace **1237 passed / 0 failed / 3 ignored**; `cargo fmt --all -- --check`,
  `cargo clippy --workspace --all-targets --all-features -- -D warnings`, `RUSTDOCFLAGS="-D warnings" cargo doc
  --workspace --no-deps`, `scripts/check-deps.sh`, `cargo deny check` and `./scripts/ci.sh` all clean (offline).

## P6-B1 — Design tokens, typography, icons & theme

- **Date:** 2026-12-20
- **Status:** DONE
- **Plan:** `plan/phase-06-ui-foundation.md#p6-b1---design-tokens-typography-icons--theme`
- **Objective:** build the Fluent design foundation of `screenbox-ui`: tokens, type ramp, bundled fonts, the 117-icon
  set, the light/dark/system theme engine with portal appearance, DPI primitives, and a visual gallery.

### What was done

1. **Tokens (`crates/screenbox-ui/src/tokens.rs`).** `Rgba` (straight alpha, `#RRGGBBAA` serde, WCAG
   luminance/contrast helpers), `PaletteTokens` (light/dark/high-contrast, 23 fields each, `with_accent` derives the
   accent family), `RadiusTokens`, `ElevationTokens`, `LayoutTokens` (27 fields), `FocusTokens`, `MotionTokens` +
   `Easing` + `MotionPreferences`, `BreakpointTokens` with `MainPaneMode`/`PropertiesLayout` classifiers, and the
   `DesignTokens`/`DESIGN_TOKENS` bundle.
2. **Typography (`typography.rs`).** `TextRole`/`TextStyle`/`TYPE_RAMP` for the seven Fluent roles, `FontId`/`RichText`/
   `TextFormat` helpers carrying the ramp line height, and `apply_text_styles` mapping egui's built-ins plus four named
   styles onto the ramp.
3. **Fonts (`fonts.rs`).** Four embedded faces: Inter variable at `wght` 400/500/600/700 as four named families
   (`Inter Regular/Medium/SemiBold/Bold`, regular also prepended to egui's proportional family) and the three icon
   fonts as separate families so PUA codepoints cannot collide; `install(ctx)` plus `OnceLock`-cached family lookups.
4. **Icons (`icons.rs`).** `Icon` enum with 117 variants generated from the active upstream glyph extraction, each with
   `font()`, `glyph()`, `upstream()` and `family()`; `Icon::ALL`/`COUNT`.
5. **Theme (`theme.rs`).** `Theme` ↔ `ElementTheme` integer mapping, `ColorScheme`/`Contrast`/`SystemAppearance`,
   `ThemeTokens::resolve` (Copy, allocation-free, high-contrast and accent aware, motion zeroed when reduced/disabled),
   `read_portal_appearance()` over `zbus` (never panics; missing bus/key → defaults) and a `PortalAppearanceWatcher`
   polling thread with a drained channel.
6. **Scaling (`scale.rs`).** `Scale` (sanitising, DPI ↔ factor), logical/physical point/size/rect conversions,
   `ScaleChange` and `ScaleTracker::observe`.
7. **Gallery (`examples/tokens_gallery.rs`) and snapshot tool (`examples/tokens_json.rs`).** Swatches, type ramp and all
   117 icons with theme/contrast/motion/page switching by key or button, `P6B1_GALLERY`/`P6B1_GALLERY_SCALE` markers,
   and a JSON dump used to generate the doc snapshot.
8. **Assets.** `assets/fonts/{ScreenboxFluentIcons,ScreenboxMDL2Assets,InterVariable,FluentSystemIcons-Regular}.ttf`
   plus both open-font licences; provenance, licences and SHA-256s recorded in `THIRD_PARTY.md`.
9. **Tests.** `tokens::tests` (serde, WCAG AA/AAA, accent, motion, easing, breakpoints), `typography::tests`,
   `scale::tests`, `theme::tests` (mapping, portal parsing/fallbacks, resolution, high contrast, watcher),
   `tests/icons_fonts.rs` (pure-Rust `cmap` parser over the embedded fonts: every glyph present, counts 55/1/61,
   unique upstream codepoints, no needless fallback, distinct families), `tests/tokens_snapshot.rs` (doc JSON equals
   `DESIGN_TOKENS`), and app-side `crates/screenbox-app/tests/p6_b1_theme.rs` bridging `General/Theme`.
10. **Docs.** `context/ui-design.md` §1 rewritten with the token JSON snapshot, palette/radius/layout/motion tables,
    the type ramp, the icon coverage table, portal keys, scaling/high-contrast parity and the exact verification
    commands; `context/assets.md`, `THIRD_PARTY.md`, `handoff/*`, `BATCH_INDEX.md` updated.

### Facts established

- Upstream style sources are only 7 files under `Screenbox/Styles` (2,455 lines); `Screenbox.UI/Themes` holds just
  `Generic.xaml`. The upstream app consumes WinUI resource dictionaries from the Windows App SDK and overrides a few
  keys, so non-overridden values are the standard Fluent 2/WinUI 3 reference values for the same resource key.
- Active glyph set is **117** codepoints (not 118): `E714` sits inside a commented-out `MenuFlyoutSubItem`
  (`PlayerControls.xaml:258-263`); `E622`, `E623`, `EE95`, `F353`, `E8B9` are likewise inactive. `E7F4`/`E7F5` are
  active via `RendererGlyphConverter.cs:13`.
- Coverage: 55 glyphs in `ScreenboxFluentIcons` (52 shared with MDL2 plus `F003F`, `F00B8`, `F00BA`), 1 MDL2-only
  (`F00AB`), 61 from Fluent System Icons (54 unique fallback codepoints because rewind/fast-forward/add/chevron-down/
  speaker-2 are shared). Font cmaps: Fluent 59 codepoints, MDL2 53, Fluent System Icons 10,426.
- Portal on this machine (Hyprland, 2026-12-20): `color-scheme = 1` (→ Dark under `System`), `contrast = 0`,
  `accent-color` → `Requested setting not found`. `System` therefore resolves dark here, and the Fluent accent is used.
- There is no freedesktop portal key for reduced motion; `MotionPreferences` is passed in by the shell and can be
  overridden with `SCREENBOX_REDUCE_MOTION` / `SCREENBOX_DISABLE_ANIMATIONS`.
- egui 0.38 font API: `FontDefinitions { font_data: BTreeMap<String, Arc<FontData>>, families: BTreeMap<FontFamily,
  Vec<String>> }`, `FontData::from_static(..).tweak(FontTweak { coords: VariationCoords::new([(b"wght", 400.0)]),
  .. })`, `FontFamily::Name(Arc<str>)`; `zbus` 5 blocking `Connection::call_method(..).body().deserialize::<OwnedValue>()`
  with nested variants unwrapped by hand.
- One icon font per egui family is mandatory: the three faces share PUA ranges, so a single family would silently draw
  the wrong glyph.

### Evidence

- Goldens in `tests/golden/p6-b1/`: `light-100.png`, `dark-100.png`, `icons-light-100.png`, `icons-dark-100.png`,
  `high-contrast-100.png` and the same five at `-200`, captured on headless Xwayland displays `:7` (1280x720,
  `WINIT_X11_SCALE_FACTOR=1`) and `:8` (2560x1440, `WINIT_X11_SCALE_FACTOR=2`); the 200 % run logs `scale=2.000`.
  Visual check: palette swatches show the documented hex values, all seven type roles render in Inter at the right
  weights, all 117 icons render as glyphs (no `.notdef` boxes), light/dark/high-contrast are visually distinct.
- Injected input on Xwayland: `1`/`2`/`h`/`i` and the on-screen theme/contrast/motion/page buttons each produced the
  expected `P6B1_GALLERY` marker and screenshot. Native Wayland starts and logs the same markers but the headless
  Weston has no screen-capture protocol (`grim` refuses), so native Wayland is verified from markers only.
- Workspace: **1275 passed / 0 failed / 3 ignored**; `cargo fmt --all -- --check`,
  `cargo clippy --offline --workspace --all-targets --all-features -- -D warnings`, `scripts/check-deps.sh`
  (7 crates, 32 forbidden edges, 3 single-owner rules) all clean.

### Decisions and deviations

- `screenbox-ui` cannot depend on `screenbox-core`, so the theme controller is a pure UI type and the
  `General/Theme` ↔ `Theme` bridge is tested app-side instead of inside the UI crate.
- The UI face is Inter (OFL) rather than a Segoe UI Variable clone: closest open metric match; parity is documented
  rather than pixel-identical, and line heights come from the ramp.
- The 61 uncovered glyphs use Fluent System Icons semantics (`ic_fluent_*_24_regular`, nearest size when 24 is
  absent), validated against both `icons.json` and the font's `cmap`.
- High contrast is a dedicated fixed dark palette (opaque, white strokes/text, yellow accent/focus, cyan link) that
  ignores the user accent and the light scheme; divergences from the Windows HC themes are documented in
  `context/ui-design.md` §1.8.
- Reduced motion is an explicit `MotionPreferences` input, not a portal read, because no portal key exists.

### Follow-ups

- **P6-B2:** consume `ThemeTokens` in the widget library (buttons, inputs, NavigationView, dialogs, collections) and
  extend the gallery into the component gallery; keep `ThemeTokens::resolve` per-frame and allocation-free.
- **P6-B3/B4:** the shell should feed `GeneralSettingsContext::theme()` and `PortalAppearanceWatcher` into `ThemeState`
  once, then call `ThemeTokens::resolve` per frame; wire `ScaleTracker` to winit scale-factor events.
- **P7-B9 (settings page):** expose the Light/Dark/System control writing `ElementTheme` through
  `GeneralSettingsContext::set_theme`.
- Consider a `cargo deny` entry for the four bundled font files (all MIT/OFL-1.1, already allowed for
  `epaint_default_fonts`; the assets themselves are not crates).

## P6-B2 — Fluent component library (egui/wgpu)

- **Date:** 2026-12-20
- **Status:** DONE
- **Plan:** `plan/phase-06-ui-foundation.md#p6-b2---fluent-component-library-eguiwgpu`
- **Objective:** build the Fluent widget library on top of the P6-B1 tokens — buttons, text input, selection controls,
  menus/flyouts/tooltips, ContentDialog, NavigationView, virtualized collections, scroll, progress/InfoBar/notification
  feedback, image/PersonPicture and the animation layer — with AccessKit coverage, a component gallery, and a
  virtualization/allocation/frame-rate gate.

### What was done

1. **Shared style layer (`widgets/style.rs`, 754 lines).** Every colour, radius, height, padding and duration is derived
   from `ThemeTokens` (no new palette fields, so the §1.1 JSON snapshot stays diff-clean). `allocate_control` (height +
   padding + disabled sense), `focus_on_click` (WinUI moves focus on press; egui does not), `lock_focus_arrows`,
   `cached_galley`/`text_in`/`icon_in` (per-id `Arc<Galley>` cache), `cached_label` (numeric labels only re-`format!`
   when the number changes), `text_size` (cached layout), `AtlasEpoch`, `lerp_color`, `with_alpha`, `disabled_fill`,
   `tertiary_fill`, `stroke_focus`, `card_shadow`.
2. **Buttons (`widgets/button.rs`, 936 lines).** `Button` (Accent/Standard/Subtle/Outline variants, three control sizes,
   icon, loading, full-width), `IconButton`, `ToggleButton`, `SplitButton` + `SplitOutcome`, `RepeatButton`, and
   `HyperlinkButton`; `ButtonContent`/`content_width`/`button_text_style` keep label metrics identical across variants.
3. **Input (`widgets/input.rs`, 805 lines).** `TextBox` (header, placeholder, `InputStatus` Normal/Error/Success,
   character counter, multiline, fill painted *before* the child `TextEdit` so text stays crisp), `PasswordBox`,
   `SearchBox`, `AutoSuggestBox` with `Suggestion`/`AutoSuggestOutcome` (arrow/Enter/Escape contract), `input_border`,
   `associate_label` (label response linked to the control's AccessKit node), `default_width`, `input_height`.
4. **Selection (`widgets/selection.rs`, 1066 lines).** `CheckBox`, `RadioButton`, `ToggleSwitch` (description included in
   the measured row height), `Slider` (WinUI step/page keyboard contract, cached percentage label), `ComboBox` with
   `ComboBoxOutcome` and `combo_open`; `draw_check`, `slider_fraction`.
5. **Menus (`widgets/menu.rs`, 957 lines).** `MenuItem`/`Submenu`/`MenuEntry`/`MenuOutcome`, `show_menu`, `menu_button`
   (click, Enter/Space or ArrowDown toggles; closes popup + state on select), `context_menu`, `close_menu`,
   `tooltip_bubble`/`tooltip`/`ToolTip` (`for_enabled` so disabled widgets show no tooltip), `tooltip_fill`.
6. **Dialogs (`widgets/dialog.rs`, 451 lines).** `ContentDialog` with `DialogAction`/`DialogOutcome` (default/close
   buttons, Enter/Escape, focus trap, `WidgetType::Dialog` node), `Flyout` + `FlyoutPlacement` + `FlyoutResult`, `scrim`,
   `dialog_border`/`dialog_backdrop`/`dialog_width`/`centered_rect`.
7. **Navigation (`widgets/navigation.rs`, 519 lines).** `NavigationView` (expanded/compact pane, items, footer items,
   selection indicator, badge, accelerator hints via `accelerator_hint`), `NavItem`, `NavigationOutcome`, `pane_fill`,
   `item_text`.
8. **Collections (`widgets/collections.rs`, 1225 lines).** `ListView`, `GridView` (`GridLayout::Standard`/`Wide`),
   `GroupedListView` (sticky headers, flat-index ↔ group mapping), `SelectionBar`; `ListRow`/`GridItem`/`SelectionMode`/
   `CollectionOutcome`/`item_fill`/`card_caption_style`. Rows and cards are placed at computed rects with `ui.interact`
   instead of `ui.horizontal`/`ui.new_child` per row.
9. **Scroll & feedback (`widgets/scroll.rs`, 371 lines; `widgets/feedback.rs`, 894 lines).** `ScrollView` +
   `ScrollAxis` + `scrollbar_thumb` + `edge_fade_color` + `sticky_section_header`; `ProgressBar`, `ProgressRing`,
   `InfoBar` (`InfoBarSeverity`, alert role for errors), `TeachingTip`, `PersonPicture` (+`initials_of`), `Image`
   (`ImageFit`), and the transition helpers `page_transition`/`flyout_transition`/`item_reveal`/`entrance_rect`.
10. **Animation (`widgets/animation.rs`, 290 lines).** `Transition`, `progress`, `value`, `lerp`, `eased`, `Eased`,
    `SlideIn`, `ambient_phase`/`drive_ambient` (repaint-driven ambient motion), `stagger_delay_ms`/`stagger_progress`.
    All durations and easings come from `MotionTokens`, so reduced motion collapses every transition to its end state.
11. **Gallery (`examples/widgets_gallery.rs`) and goldens.** Seven pages (`buttons`, `inputs`, `selection`, `navigation`,
    `overlays`, `collections`, `feedback`) with theme/contrast/motion/scale switching by key or button and `P6B2_GALLERY`
    markers; `scripts/capture_widget_goldens.sh` writes 7 pages x light/dark x 100 %/200 % = **28 PNGs** into
    `tests/golden/p6-b2/`, all visually reviewed.
12. **Bench and gates (`examples/widgets_bench.rs`, `scripts/widgets_bench.py`, `scripts/alloc_probe.c`).** `--headless`
    (`Context::run_ui`), `--novsync`, `--tessellate`, diagnostic pages (`empty`/`raw`/`boxes`/`textonly`/`anim`/
    `textbox`/`rawedit`/`widgets`/`scroll`/`list`/`grid`/`grouped`/`controls`), `cpu_p95_ms`, tessellation timings,
    best-of-3 fps, per-page allocation attribution through an LD_PRELOAD counting probe, and a scaling gate comparing
    100 vs 10,000 rows.
13. **Tests.** 29 integration tests in `tests/widgets.rs` (AccessKit roles/labels for every interactive widget, menu
    roles/toggle state, InfoBar alert role, dialog buttons + focus trap, click-focuses/Enter-activates, checkbox
    Space, slider keyboard steps, combo keyboard + Escape, dialog Enter/Escape, menu keyboard walk, TextBox typing/IME
    and AccessKit value, password masking, auto-suggest, list/grid/grouped virtualization and column maths, selection
    outcomes, role stability across themes, menu/combo popup persistence across frames + outside-click close,
    input control-height alignment, static indeterminate progress under reduced motion, sweep loop
    seamlessness + off-track entry/exit, flyout dismissal on outside click but not on its target/inside)
    plus 3 in
    `tests/widget_text_cache.rs` (first-frame `TextOptions` change,
    theme change, and no allocation when unchanged).
14. **Docs.** `context/ui-design.md` §1.10 (control → widget map, keyboard, animation, accessibility, visual
    verification, the text-cache bug, paint-path allocation table, nested-scroll-area constraint);
    `context/performance.md` "P6-B2 widget library" section; this entry; `handoff/CURRENT.md`, `handoff/phase-06.md`,
    `BATCH_INDEX.md`.

### Facts established

- **egui 0.38 `eframe::App`** for a pure-egui app implements `fn ui(&mut self, ui: &mut egui::Ui, frame: &mut Frame)`
  — there is no `update(ctx, frame)` requirement; `ui` is already inside a root `CentralPanel`.
- **A `ScrollArea`'s content ui is capped at the viewport height** (`available_rect_before_wrap().size().at_most(max_size)`),
  not infinity. A nested `ScrollArea` (`GridView`, `GroupedListView`) inside an outer one is therefore squeezed into the
  space left at the current offset — the gallery grid drew a 68 pt band. `ui.set_max_height(100_000.0)` lifts it and the
  outer area still measures the true content height. Callers must do the same or not nest.
- **epaint invalidates the font atlas when `TextOptions` changes**, and a `Galley` cached across that change keeps stale
  UVs — text then renders as garbage. The cache key is `AtlasEpoch = Option<TextOptions>` plus an 80 %-fill flag; the
  symptom was frame-2 corruption after `max_texture_side` settled. `tests/widget_text_cache.rs` pins it.
- **`ui.horizontal` + `ui.spacing_mut` per grid row and `ui.new_child` per grouped row** cost a boxed closure, a
  deep-cloned `Style` and an `Arc::new` `Ui` stack per row: ~28-31 allocs/frame. Explicit rects + `ui.interact` bring
  the collections to the `ScrollArea` floor of ~9.5 allocs/frame.
- **egui's `ScrollArea::show_rows` allocates ~8.5/frame and `TextEdit` ~8.5/frame by itself** (boxed `show_viewport`
  closure, `ClippedShape` `Vec` growth, context lock churn), so a "zero allocations per frame" gate can only apply to
  the library's own paint path, not to pages containing those containers.
- **WinUI moves focus on press.** egui's `interact` does not, so every widget calls `style::focus_on_click` (also
  enables Enter/Space activation and makes the focus ring appear on click).
- **AccessKit mapping used:** `WidgetType::Button` / `Checkbox` (`toggled`) / `RadioButton` / `ComboBox` /
  `ListBox`/`List` / `MenuItem` (`selected`) / `Dialog` / `Alert` (error `InfoBar`) / `ProgressIndicator`; labels come
  from `WidgetInfo::labeled`, `Response::labelled_by` for the header/label association.
- **Disabled widgets must not hover:** `style::allocate_control` uses `Sense::hover` when disabled, so a disabled
  button shows neither hover tint nor tooltip (`Tooltip::for_enabled`).
- **`egui::Popup::close_id(ctx, popup_id)`** is the only reliable way to close a flyout/menu popup; menu state lives in
  `ctx.data_mut` under `id.with("state")` and is removed by `close_menu`.
- **Arrow keys inside a focused control must not move widget focus**: `style::lock_focus_arrows` clears
  `EventFilter::focus_direction`-style handling for the frame while a slider/combo/menu has focus.
- **`Area`/`Modal` content joins the AccessKit tree from its second frame** (egui builds the node on first show, when
  the child rects are not yet known). Documented in §1.10, not a bug.
- **`TextEdit::min_size` does not centre text.** egui 0.38's `TextEdit` takes its alignment from the widget style
  (`LEFT_TOP`) before the singleline `LEFT_CENTER` default, so `min_size(control_height)` grew the response rect
  but left the galley at the top. The widget needs `.align(Align2::LEFT_CENTER)` explicitly; the test asserts the
  painted galley's top offset (0.0 without the call, 6-8 pt with it).
- **Grouped-list sticky header needs a full-past test.** Pinning when the group's header *top* crossed the
  viewport top left the pinned copy overlapping the clipped real header (two "B"s, reading as a blank band with a
  stray glyph). The pin condition is `group_top + header_height <= viewport.min.y` plus a slide-up as the next
  group's header reaches the top edge.
- **Ambient loop seams:** an indeterminate bar pill must travel the full track plus its own width (entering and
  leaving off-track, clipped to the track) and sweep an integer number of times per `long_ms` period. Clamping
  the pill inside the track parks it at the leading edge for part of every pass, and a fractional sweep count
  (the first draft's `1.35`) wraps the fast pill mid-track — both read as a glitch after a clean first pass.
  The reduced-motion phase `AMBIENT_STILL_PHASE = 0.45` keeps both pills inside the track.
- **A flyout/surface cannot treat its own target's click as an outside click.** `FlyoutResult::dismissed` checks
  the click position against both the surface and the target rect; callers close when `dismissed || inner`, so
  choosing an in-flyout command closes it.
- **A grid of 35 large rounded cards is presentation-bound on this host**: 44.7 fps through headless Xwayland (Intel
  HD 520 via Vulkan, no DRI3) with 0.13 ms p95 of `ui()` and 0.10 ms of tessellation. The plan's ≥ 58 fps gate is on
  the virtualized list, which reaches 60.2 fps.

### Evidence

- **Tests:** `cargo test --offline -p screenbox-ui` → **97 passed / 0 failed / 1 ignored** (58 lib + 4 `icons_fonts` +
  3 `tokens_snapshot` + 3 `widget_text_cache` + 29 `widgets`). Workspace: **1322 passed / 0 failed / 4 ignored** on the final tree with `screenbox-vlc`'s `create_playback_item_plays_and_disposes` skipped (that real-libvlc test hung in a futex wait on this host; the full run before the clippy cleanups was 1323 passed / 0 failed / 4 ignored).
- **Goldens:** 28 files in `tests/golden/p6-b2/`, captured on headless Xwayland (`:7` 1280x720 scale 1, `:8`
  2560x1440 scale 2) with `WINIT_X11_SCALE_FACTOR` 1/2; every file logs `P6B2_GALLERY page=... theme=... scale=1.000|2.000`.
  Visual review found three real defects, all fixed: checkbox/toggle description overlapped the control, a tooltip
  leaked onto a disabled button, and the TextBox fill was painted over its text (washed out). The `collections` page
  also exposed the nested-scroll-area squeeze and an empty badge string painting a stray dot.
- **Frame rate** (`scripts/widgets_bench.py`, best of 3, headless Xwayland, no probe): `list` **60.2** fps (0.092 ms p95
  `ui()`), `grouped` **61.3** (0.087 ms), `controls` **77.9** (0.080 ms), `grid` 44.7 (0.126 ms; presentation-bound,
  reported not gated).
- **Virtualization:** `ListView` builds 15 of 10,000 rows, `GridView` 35 cards, `GroupedListView` 15 rows; allocation
  count flat across row counts — `list` 9.54 at 100 rows vs 9.58 at 10,000 (Δ 0.04, gate ≤ 0.5), `grid` Δ 0.02,
  `grouped` Δ 0.06.
- **Own paint path:** `raw` 0.00, `boxes` 0.00, `textonly` 0.00, `anim` 0.00, `widgets` 0.00 allocs/frame above the
  empty-page baseline (gate ≤ 0.5); `textbox` 11.62 and `scroll` 8.47 are egui's own containers (attributed by
  call-site profiling with `scripts/alloc_probe.c`).
- **Gates:** `cargo fmt --all -- --check`, `cargo clippy --offline --workspace --all-targets --all-features -- -D
  warnings`, `scripts/check-deps.sh`, `RUSTDOCFLAGS="-D warnings" cargo doc --offline --workspace --no-deps`,
  `scripts/check-generated.py`, `CARGO_NET_OFFLINE=true ./scripts/ci.sh` — all clean (two broken intra-doc links in
  `style.rs`/`menu.rs` fixed on the way; the defect pass also cleared five new clippy findings in the widgets, the
  gallery and the bench).
- **Environment note:** `screenbox-vlc`'s `create_playback_item_plays_and_disposes` (a real libvlc playback test)
  hung for 30+ min in a futex wait on this host during the final gate; it passed in the earlier full workspace run.
  It is unrelated to the UI batch, so the final workspace count was taken with `-- --skip
  create_playback_item_plays_and_disposes`.

### Decisions and deviations

- **Builders take `&ThemeTokens` explicitly.** No thread-local or global token state, so two themes can coexist in one
  process (the gallery renders light and dark side by side in its tests) and widgets stay pure functions of their input.
- **Widget-only colours are derived, not added to the palette.** The token JSON snapshot in `context/ui-design.md` §1.1
  is diff-tested against `DESIGN_TOKENS`; pressed/hover/disabled fills are computed from existing fields in `style.rs`.
  High contrast overrides every variant through the same derivation.
- **The allocation gate is split.** Pure pages (`raw`, `boxes`, `textonly`, `anim`, `widgets`, `empty`) must stay
  ≤ 0.5 allocs/frame above baseline; collection pages must be *flat* across row counts (Δ ≤ 0.5) rather than zero,
  because egui's `ScrollArea`/`TextEdit` allocate ~8-11/frame internally. The runner enforces this per page.
- **fps is measured without the LD_PRELOAD probe** (the probe's clock check costs ~25 fps) and reported as best of 3,
  with `cpu_p95_ms` alongside so host load can be separated from widget cost.
- **`grid` is not frame-rate gated.** 35 large rounded cards are rasterisation/presentation-bound on this host while
  `ui()` is 0.13 ms; gating it would measure the display path, not the library. Recorded in `performance.md` and in
  the bench script's `FPS_GATED_PAGES`.
- **Nested collection views inside a scroll area require `ui.set_max_height`** (egui 0.38 caps content height). The
  gallery does it; the constraint is documented in §1.10 rather than worked around inside the widgets, because a
  widget cannot know whether its parent is a scroll area.
- **Gallery goldens are reviewed by hand, not diffed pixel-by-pixel.** Font rasterisation differs between the software
  and Vulkan paths, so a pixel diff would be noise; the capture script stores theme/scale/contrast in the log and the
  review checks layout, contrast and glyphs.

### Follow-ups

- **P6-B3 (input system, accelerators & gestures):** the widgets already expose the WinUI keyboard contracts
  (Enter/Space activation, slider step/page, combo/menu arrows, dialog default/close, Escape dismissal) and
  `NavigationView` accepts accelerator hints; P6-B3 should own the global shortcut table and route accelerators to
  focused widgets rather than re-implementing per-widget keys.
- **P6-B4 (navigation shell):** compose `NavigationView` + `ContentDialog` + `Flyout` into the page stack; the shell
  must feed `ThemeTokens::resolve` once per frame (P6-B1 follow-up) and call `ui.set_max_height` if it nests
  collections inside a page scroll area.
- **P6-B4/B5:** `SelectionBar` and `InfoBar` are ready for the collection and playback pages; `PersonPicture`/`Image`
  still need real thumbnail loading (out of scope here — `Image` takes a `TextureHandle`).
- **P7 (settings):** slider/combo/toggle widgets are the settings controls; the Light/Dark/System control from the
  P6-B1 follow-up should use `ComboBox` or a segmented `Button` group.
- **Possible later work:** a `cargo test` golden-diff job is not worth it (see decisions); `grid` performance would
  need smaller cards or a texture atlas if the real library page shows the same presentation cost.

## P6-B2-followup — component parity audit (2026-12-22, continued)

Plan: `plan/phase-06-ui-foundation.md` § P6-B2 (authoritative; `Current batch/ui_components.md` is obsolete for this pass and was
not modified).

### What changed
- **Icons:** added the contract's required UI glyphs to `Icon::ALL` (125 total; 55 FluentIcons / 1 MDL2 /
  69 FluentSystemIcons): `Check` E73E (bundled `checkmark_24_regular` F296), `Indeterminate` E738 (`subtract_16`
  EBD0), `PasswordReveal` E7B3 (`eye_20` E5F3), `Cancel` E711 (`dismiss_16` F369), `Home` E80F (`home_20` F481),
  `MapDrive` E8CE (`map_20` F52E), `ChevronRight` E76C (`chevron_right_16` F2B0 — the bundled font's own E76C slot
  is an unrelated dashed glyph). `icons_fonts.rs` inventory gate updated. Gallery nav icons now match
  `MainPage.xaml:105-197`.
- **CheckBox** is tri-state (`CheckState` + `show_three_state`, upstream `IsThreeState`): checked tick is the
  `E73E` glyph, indeterminate is the accent box + `E738` dash, AccessKit `Toggled::Mixed` on the node.
- **PasswordBox** implements WinUI's default `PasswordRevealMode=Peek`: the `E7B3` eye appears while focused, the
  value is revealed only while the eye is pressed, released or focus-lost masks again; `Hidden`/`Visible` modes too.
  AccessKit never carries the password.
- **SearchBox** clear is the `E711` Cancel glyph; **AutoSuggestBox** rows paint a 16 pt icon + 8 pt gap, support the
  `SearchNoResults` empty template (`No results for "{0}"`), and Escape closes the list and keeps focus.
- **BreadcrumbBar** is now a real widget (`navigation::BreadcrumbBar`): 32 pt row, Body 14 crumbs, 12 pt `E76C`
  chevrons, link-coloured clickable crumbs, bold non-clickable current crumb (`Role::Link` + `aria-current=page`),
  click/Enter raises `clicked(index)`, narrow width collapses leading crumbs into a `…` (`E712`) overflow button
  with a menu flyout, empty path paints nothing.
- **Collections:** `SelectionMode::Extended` (click / Ctrl+click / Shift+click / Shift+arrow ranges / Space / Ctrl+A),
  `CollectionOutcome::{selection, select_all, focused}`, keyboard cursor in widget state (Up/Down/Home/End/PageUp/
  PageDown + scroll-into-view), disabled rows inert (`ListRow::enabled`). `SelectionBar` select-all is the tri-state
  check box (E738 dash, `Toggled::Mixed`), Escape clears, `id_salt` for two bars on a page. `ContentUnavailableView`
  primitive (680 pt max, 128/96 icon, 28 pt title, body, action).
- **New widgets:** `DropDownButton` (`Label: <accent value>`, transparent, `has_popup=menu` + `expanded`),
  `command_bar::{CommandBar, Command, TitleBar, TitleBarHeight, CaptionButton}` (68 pt AppBarButton cells, 64 pt
  row, overflow `E712` flyout, compact mode; TitleBar 32/48 pt, 46 pt caption buttons, double-click maximize,
  drag region), `Image::avatar` circular-clip helper; `PersonPicture` removed as a standalone widget.
- **Slider:** vertical orientation, 4 pt track both ways, `tick_frequency` snap while dragging, thumb value bubble,
  scrub on press. **ComboBox:** type-ahead matching, Left/Right move the highlight, popup height capped + scroll.
- **ContentDialog:** a scrim click no longer closes (WinUI `IsLightDismissEnabled=false`); `.light_dismiss(true)`
  opts in. Escape still closes.
- **Gallery:** new sections for the icon register (name + `U+XXXX`), DropDownButton (sort + genre, both wired to real
  menus), CommandBar/TitleBar, BreadcrumbBar (incl. overflow), ContentUnavailableView, extended selection list and
  vertical/tick sliders.

### Verification
- `cargo test --offline -p screenbox-ui`: 58 + 4 + 3 + 3 + 112 + 1 ignored, all green.
- `cargo clippy --offline -p screenbox-ui --all-targets -- -D warnings`: clean. `cargo fmt --check`: clean.
- `./scripts/check-deps.sh`: OK; `python3 scripts/check-generated.py`: all current; `cargo check --offline
  --workspace --all-targets`: clean.
- Gallery driven on headless Xwayland (:7) by hand: buttons page (command bar, command bar overflow, compact bar,
  title bar, sort/genre drop-downs, icon register), navigation page (BreadcrumbBar click cycling trails, `…`
  overflow flyout), collections page (ContentUnavailableView, extended selection keyboard + Shift+Down, SelectionBar
  tri-state select-all). MCP inspection endpoint verified listening on 127.0.0.1:5719 with
  `--features eframe/inspection` + `EGUI_INSPECTION=1`.
- Independent auditor (`p6b2-problem-auditor`) was launched via MCP; its configured model id needed fixing
  (`subq/subq-savant-1.4` → `opencode/subq-savant-1.4-free`), then run from another session; findings append to
  `Current batch/P6-B2_Problems.md`.

### Defects found and fixed in this pass
- DEF-041 gallery genre drop-down never opened a menu (only set a status string). Fixed with a real flyout.
- DEF-042 `SelectionBar` used `Icon::SingleSelect` for select-all and non-deterministic `Id::unique` ids; fixed.
- DEF-043 two `SelectionBar`s on one page shared widget ids (gallery ID-clash overlay); fixed with `id_salt`.
- DEF-044 `ListView` shifted focus but Shift+arrow did not extend: `consume_key` needs the exact modifier set.
- DEF-045 ContentDialog closed on a scrim click by default (contradicted the plan/WinUI); fixed.
- DEF-046 SearchBox clear painted `E894` instead of the contract `E711`.
- DEF-047 `drop-down` labels overlapped their icons at 48 pt; command bar is 64 pt with a clipped ellipsis label.
### P6-B2 auditor findings (independent `p6b2-problem-auditor`, MCP-first, 2026-12-22)

`Current batch/P6-B2_Problems.md` (repo root, append-only) reports **34 findings: 11 CONFIRMED (P-001..P-011), 23 SUSPECTED
(P-012..P-034)**, plus untested areas (Wayland / 58 fps / clipboard / IME / press-and-hold / goldens diff).

Confirmed findings fixed in this pass (each with a regression test in `tests/widgets.rs`):
- P-001 SplitButton two AccessKit nodes + Left/Right segment focus + Enter per segment + disabled both segments
  (`split_button_two_nodes_keyboard_segments_and_disabled`).
- P-002 focus restoration to the invoker for menu / context menu / ComboBox / ContentDialog / Flyout
  (`menu_escape_restores_focus_to_the_button`, `flyout_moves_focus_in_and_restores_it_on_dismiss`).
- P-003 ComboBox AccessKit value = selected text, `expanded`, `has_popup=Listbox` (asserted in
  `every_interactive_widget_registers_a_named_accesskit_node`).
- P-004 CheckBox / ToggleSwitch activate on Space and pointer, not Enter
  (`check_box_and_switch_activate_on_space_not_enter`).
- P-005 NavigationView compact open pane is a foreground overlay with scrim light-dismiss and keeps the 48 pt
  layout width (`navigation_compact_open_pane_is_an_overlay_with_light_dismiss`).
- P-006 context menu from Shift+F10 / Menu key (`context_menu_opens_from_the_keyboard_and_restores_focus`).
- P-007 ListView focus follows the keyboard cursor; Enter activates the cursor row
  (`list_view_enter_activates_the_cursor_row`).
- P-008 Slider Up/Down move by `step`, PageUp/PageDown by 5 % (`slider_keyboard_steps_follow_the_winui_contract`).
- P-009 SelectionBar count is a `Role::Label` node (`selection_bar_count_is_an_accessible_label`).
- P-010 Tab closes an open menu.
- P-011 Flyout focus moves into the first focusable child (second frame — egui's first popup frame is a sizing
  pass) and restores on dismiss (`flyout_moves_focus_in_and_restores_it_on_dismiss`).

Suspected findings addressed: P-014 `Image::fit` Cover/Contain/Fill UV math (`texture_size`) + `name`; P-015
TextBox `set_invalid` on error, `multiline(bool)`, `read_only(bool)` (immutable `&str` buffer); P-023 SelectionBar
167 ms Flyout token; P-024 tooltip 400 ms / 100 ms via `apply_text_styles`; P-027 CheckBox tri-state test + gallery
demo (`check_box_three_state_cycles_and_reports_mixed`); P-031 TitleBar caption buttons are pointer-operable but
not Tab stops; P-033 ProgressBar reports no value when indeterminate. Remaining suspected items (P-012 step snap,
P-013 InfoBar wrap, P-016 nav back/Ctrl+E/Ctrl+F, P-017 GridView keys, P-018 grouped headers, P-019 RepeatButton
initial delay, P-020 label-keyed ids, P-021 RadioButton group, P-022 golden diff tool, P-025 i18n labels, P-026
submenu hover delay, P-028 AutoSuggest a11y extras, P-029 SearchBox query icon, P-030 CommandBar overflow
focus/order, P-032 paint allocations, P-034 ContentUnavailableView transition) are recorded as open follow-ups.
### User-reported defects, second pass (2026-12-22)

1. **"Icons" Play/Pause & Shuffle backgrounds** — upstream proof (`PlayerControls.xaml:359-371,520-550`;
   `Button.xaml:188-194,204,290-350`; `GlyphConverter.ToPlayPauseGlyph/ToShuffleGlyph`): Play/Pause is a subtle
   transport button (`PlayerButtonStyle` → `SubtleButtonStyle`) that never turns accent, changing only glyph +
   name; Shuffle/Repeat are `ToggleButton`s with `PlayerToggleButtonStyle` → `SubtleToggleButtonStyle` whose
   Checked states use the subtle resources (transparent at rest), so checked changes the glyph/name and AccessKit
   `toggled`, never an accent fill. Fixed: `style::control_colors` turns accent for `selected` only on
   `Variant::Standard` (both normal and high-contrast branches); `ToggleButton::subtle()` checked keeps the
   subtle fill; subtle/appbar/danger hover/pressed now use the subtle fill tokens; gallery Play/Pause is a 40 pt
   icon-only subtle `IconButton` and Shuffle an icon-only subtle `ToggleButton` (new `label`/`tooltip` builders)
   with upstream copy "Shuffle: On/Off"; standard `ToggleButton` checked stays accent (PlaybackSpeedControl
   default); `ToggleButton::show_three_state` added (indeterminate → `Toggled::Mixed`) and the gallery shows the
   three-state Repeat toggle (RepeatOff/RepeatOne/RepeatAll). Full "what changes on activation" table added to
   `context/ui-design.md` §1.10. Researcher report: `Subagent findings/UPSTREAM_PARITY_FINDINGS.md`.
2. **SplitButton id clash** — `SplitButton::show` took `ui.next_auto_id()` without advancing the counter, so the
   next widget (RepeatButton "Scroll") reused the id. Fixed with `ui.skip_ahead_auto_ids(1)` + regression test.
3. **Breadcrumb root "This PC"** — gallery trails now start at the Linux home (`$USER`, fallback "Home"); upstream
   uses `StorageFolder.DisplayName`, no "This PC" literal.
4. **Menus closing on multi-select toggles** — per user request, `MenuItem::toggle` items (Shuffle/Repeat) keep the
   menu open on activation (pointer, keyboard Enter and submenu toggles); commands and radio rows (`radio_rows`
   marked `.radio()`) still close. Gallery menus update their Shuffle/Repeat state; the Sort/Genre dropdowns now
   use `.radio()` rows and the Playback speed submenu is a radio group. Recorded as a deliberate deviation from
   WinUI's default close-on-click. Unchecked toggle rows no longer paint an empty checkbox outline (WinUI shows
   the check glyph only when checked).
### P6-B2 follow-up completion + user defect rounds (2026-12-23)

**Contract gaps closed (P6-B2 plan + auditor SUSPECTED):** P-012/P-007 Slider drag and keyboard snap to
`step` (or `tick_frequency` when set); P-013 InfoBar wraps title/message with cached wrapped galleys, variable
height, label-sized action button and `open(bool)` Flyout fade; P-014 Image fit/name plus `AsyncImage` worker-thread
decoder, source-keyed texture cache, placeholder/dominant-colour card, 167 ms fade-in and broken fallback
(`async_image_decodes_off_thread_and_falls_back`, gallery demo); P-015 TextBox multiline/read-only/invalid;
P-016 NavigationView back button, Ctrl+E, Ctrl+F, `focus_search`, search empty template (compact search icon
removed per user); P-017 GridView 2-D keyboard cursor, Extended/Multiple selection, checkbox overlay;
P-018 GroupedListView headers as focusable `Role::Heading`; P-019 RepeatButton initial delay + stop on
leave/disable; P-020 position-unique ids for CheckBox/RadioButton/ToggleSwitch/Slider/ComboBox;
P-021 documented out of scope (RadioButton is in the plan's explicit out-of-scope list); P-022
`scripts/compare_widget_goldens.py` tolerance comparator; P-023 SelectionBar 167 ms, Delete accelerator,
command tooltips; P-024 tooltip 400/100 ms; P-025 i18n strings via `screenbox-i18n` dependency in screenbox-ui
(SelectionBar count/Clear/Select all, SearchBox/AutoSuggestBox defaults, NavigationView Back/Search/No results,
InfoBar Close); P-026 submenu 300 ms hover dwell; P-027 CheckBox tri-state; P-028 AutoSuggest row
`position_in_set`/`size_of_set`, icon description, outside-click focus restore, Escape only captured while open;
P-029 SearchBox query icon decorative; P-030 CommandBar overflow focus return; P-031 TitleBar captions not Tab
stops; P-032 allocations (arc no Vec, Avatar cached `Arc<Mesh>`, menu width cache, `clipped_galley` for
CommandBar/TitleBar labels, cached wrapped text); P-033 indeterminate ProgressBar has no value; P-034
ContentUnavailableView entrance/exit transition + cached wrap.

**User defect round 2 (7 items):**
1. Submenu hover now closes when the pointer leaves; only an explicit click (or keyboard Right/Enter) pins it,
   and clicking again hides it. `submenu_hover_pin_and_click_toggle` covers hover-open/leave/click-pin/click-close/
   keyboard. Proof in gallery screenshots (`m_hover`, `m_leave`, `m_pin`, `m_unpin`).
2. List/GridView hover fill uses 83 ms Brush (not 333 ms Item), focus moves immediately on the key frame, and
   `lock_focus_arrows_for` cancels egui's queued directional focus move (root cause of the "two combined" flash:
   egui evaluated arrows at `begin_pass` against the previous focused row's filter and overrode the new row).
   Tests: `list_hover_fill_uses_the_fast_brush_transition`, `list_keyboard_cursor_moves_focus_immediately`.
3. Extended-selection checkboxes toggle membership (ListView and GridView) instead of replacing selection;
   tests `extended_list_checkbox_click_toggles_membership`, `extended_grid_checkbox_click_toggles_membership`;
   gallery shows "2 items selected" with both boxes ticked.
4. Keyboard navigation past the viewport scrolls instead of jumping out: ListView/GridView scroll math uses the
   `show_rows` stride (`row_height + item_spacing`), pending offsets are consumed once, and `GroupedListView` has
   a full keyboard cursor with scroll-into-view + Enter activation and consistent flat indices. Tests
   `list_keyboard_navigation_scrolls_past_the_viewport`, `grid_keyboard_navigation_scrolls_past_the_viewport`,
   `grouped_list_keyboard_navigation_scrolls_and_activates`; gallery verified (`/tmp/kb.png`).
5. AutoSuggest suggestions are filtered by the caller via `input::matching_suggestions` (case-insensitive
   substring, upstream `SearchService.SearchLocalLibrary`); gallery Auto suggest and Navigation pane search use
   it and show `SearchNoResults` (`No results for "{0}"`). Tests `matching_suggestions_filters_by_case_insensitive_substring`,
   `navigation_search_focuses_and_shows_empty_template`; gallery verified (`/tmp/as1.png`, `/tmp/as2.png`).
6. TitleBar uses `TitleBar::app_logo()` (blue rounded square + white play triangle, upstream
   `Square44x44Logo.png`) instead of the navigation `Movies` glyph; test `title_bar_app_logo_is_the_brand_mark_not_the_movies_glyph`;
   gallery verified (`/tmp/tb.png`).
7. Slider snapping makes the Volume slider integer (gallery verified `/tmp/sl2.png`: 46 and bubble 46); test
   `slider_snaps_drag_and_keyboard_to_its_step`.
8. Finger/drag scroll: all collection scroll areas use `DragScroll::Always`; gallery drag scroll verified
   (`/tmp/ds.png`); test `list_drag_scrolling_moves_the_view` also proves wheel scroll still works after a
   keyboard move.

**User defect round 3 (4 items):**
1. Compacted Navigation pane search icon removed per user direction (no `PaneSearchButton` beside the rail);
   Ctrl+F still opens the pane and `focus_search` focuses the box; `navigation_back_accelerators_and_search_button`
   updated to assert no search node/click target beside the collapsed rail.
2. Gallery "Compact pane" demo section removed (main Navigation pane is shrinkable).
3. Gallery Extended-selection SelectionBar commands now mutate the demo: Play marks the first selected row
   playing and clears, Add to queue increments the queue counter and clears, Remove deletes selected rows;
   Clear/Select-all as labelled. The component stays pure (reports `command`/`cleared`/`select_all`).
4. Motion modes: `ThemeTokens.motion_preferences`; `is_static()` = animations disabled; reduced motion zeroes
   transitions but keeps essential progress animation at half speed (2 s cycle, one pill, ~30 Hz repaint);
   disabled freezes at `AMBIENT_STILL_PHASE` with no repaint. Test `indeterminate_progress_motion_modes` covers all
   three; theme test updated. Goldens now captured with `--motion disabled` so still frames are deterministic.

**Gate (2026-12-23):** `cargo fmt --all` clean; `cargo clippy --offline -p screenbox-ui --all-targets -- -D warnings`
clean; `cargo test --offline -p screenbox-ui` 58 + 4 + 3 + 3 + 150 tests pass (+1 ignored doctest); check-deps,
check-generated and workspace check pending in the final gate run; 42 goldens recaptured and compared with
`scripts/compare_widget_goldens.py`; bench + alloc probe results in `context/performance.md`.

**Menu check glyphs in dark mode (final user report):** checked rows in menus/submenus used a shrunk accent tick
(thin cyan on dark). They now draw the full 16 pt `Icon::Check` in the item foreground (`text_primary` = white in
dark, black in light), matching WinUI's monochrome menu check; the ComboBox selected-row check keeps accent but
uses the full 16 pt glyph. Verified in dark and light gallery screenshots (`/tmp/menu_dark2.png`, `/tmp/menu_light2.png`).

**Bench regression fixed (grouped 48.8 -> 63.3 fps):** the first bench run after the keyboard-scroll work showed
`grouped` at 48.8 fps (gate 58) with 90 KB/frame allocated: `GroupedListView` built an `item_flats` vector over all
10,000 items every frame. Replaced with `item_flat_at`/`item_position` walking only the group list (O(groups)), and
all three collections now check keyboard focus with `focused_id == row_id(state.active)` instead of scanning every
row per frame. Re-run: `grouped` 63.3 fps (runs 62.2/63.3/59.7), 11.70 allocs/frame (6084 B, was 90030 B),
rows 100 vs 10,000 delta 0.097.

**Wayland gate re-run (2026-12-23):** final release gallery started natively on the headless Weston Wayland socket (`env -u DISPLAY WAYLAND_DISPLAY=screenbox-hl-wl WINIT_UNIX_BACKEND=wayland`) for all 7 pages with dark/normal/disabled motion; all 7/7 logged `P6B2_GALLERY page=... resolved=dark` and stayed alive. X11 coverage: full input-injected gallery runs, 42 goldens and `compare_widget_goldens.py` (42/42 PASS).


### Independent quality & performance reviews (2026-12-23)

Two subagents reviewed the uncommitted B2 work against explicit criteria:
- `rust-code-reviewer` → `Subagent findings/RUST_CODE_REVIEW_FINDINGS.md` (18 findings: 3 high, 12 medium, 3 low/scripts). All were
  verified; 17 fixed with targeted regression tests (13 new widget tests) and 1 verified false positive
  (`stagger_progress` is already instant under static motion because `motion.normal_ms` is zeroed). Fixes:
  AsyncImage disconnected/poisoned/no-decoder retry/bounded global cache; menu root-only submenu keyboard ownership;
  SelectionBar keys gated by text-input/popup/modal state and focused-field Escape tracking; focus-lock no longer
  cancels Tab/Escape; dialog wrap-edge Tab interception; slider direction-aware page snapping; CommandBar all-fit;
  context-menu inside-click; ContentUnavailableView action height; cached-label content hashes; pending-focus clamp;
  Avatar wedges/bounded cache; Breadcrumb overflow via `menu_button`; ComboBox focus restore; golden comparator
  mean/tolerance/capture failure handling; capture script status/cleanup.
- `performance-specialist` → `Subagent findings/PERFORMANCE_FINDINGS.md`: gates verified (grouped 61.5, controls 75.4, list 57.8
  under host load; allocs flat; pure pages <= 0.012 above baseline). Hot-path fixes applied: grouped visible-range
  arithmetic (O(visible) instead of O(items)), bounded avatar mesh cache, cached initials, bounded AsyncImage cache.
  Targeted rerun after fixes: grouped 62.5 fps, list 60.0 fps (best of 3; runs 58.7/41.9/60.0), allocs 11.7/frame,
  scaling deltas 0.140/0.051. Residual minor non-gated allocations documented in `Subagent findings/PERFORMANCE_FINDINGS.md`.
- Per user instruction, after these fixes only the affected parts were tested (targeted test filters + grouped/list
  bench), not the whole suite.
- Durable lessons extracted to `context/lessons-learned.md`.

### P6-B3 — Input system, accelerators & gestures (started 2026-12-23, IN_PROGRESS)

- Opened after P6-B2 completion (handoff/CURRENT.md rewritten for P6-B3; Current batch/current_batch.md reset). Upstream sources read:
  `KeyboardAcceleratorHelper.cs`, `AcceleratorService.cs`, `GlyphConverter.ToOsdBadgeGlyph`, `TouchpadHelper.cs`,
  `PlayerElementViewModel` gesture/wheel/hold handlers, `PlayerPageViewModel.OnPlayerClick`, `SeekBarViewModel`,
  `VolumeControl.xaml.cs`, `PlayerPage`/`PlayerControls`/`MainPage`/`SelectionBarControl` XAML accelerators.
- Added `scripts/extract-accelerators.py` + fixture `crates/screenbox-ui/tests/fixtures/accelerators.json`: 80 active
  XML declarations + 1 commented-out Space in PlayerControls.xaml:371 (handled by PlayerPage preview hold) = 81 grep
  matches, plus 16 curated code-behind keys (Alt+Left, XButton1, shell/player gamepad, Space hold). All rows carry
  typed id/scope/action/enabled/repeat/label_key/display_override mapping.
- Added `screenbox-ui::input` modules: `actions.rs` (typed `InputAction`, `InputScope`, `RepeatPolicy`,
  `EnabledCondition`, `InputContext`, `InputEvent`, 12-value UI `PlaybackActionKind`, `OsdKind`/`OsdMessage` with
  `GlyphConverter` mapping), `keyboard.rs` (physical `KeyCode`, evdev mapping for OEM 0xBB..0xBE/numpad/F-keys/arrows,
  egui mapping, `format_chord`/`format_tooltip` using KeyboardResources), `accelerators.rs` (96-entry typed
  `REGISTRY`, scope/focus/IME/repeat/enabled dispatcher, `PlayPauseHold` 500 ms state machine),
  `gestures.rs` (TouchpadHelper heuristic, wheel math, PlayerGestures tap/swipe/slide/hold/action effects),
  `pointer.rs` (click/double-click/back/cursor/pointer-move, wheel surfaces + 1 s seek baseline, DnD target matrix).
- Added `crates/screenbox-app/src/lib.rs` + `input_bindings.rs` mapping UI gesture `PlaybackActionKind` ↔ core
  `PlaybackActionKind`, `OsdKind` → core `PlaybackCommandKind`, registry dispatch into a deterministic `InputTarget`,
  hold/gesture helpers; tests in `crates/screenbox-app/tests/input_bindings.rs`.
- Tests added: `crates/screenbox-ui/tests/input_registry.rs` (7 tests: fixture diff, all 96 entries dispatch, precedence,
  disabled conditions, repeat, mirrored/dedupe + hold, OSD glyphs), 18 unit tests in `input::{keyboard,gestures,pointer}`,
  4 app binding tests. All targeted tests and clippy `-D warnings` pass; check-deps/check-generated/workspace check OK.
- Docs: `context/ui-design.md` §8 adds hotkey/Linux-key/OSD mapping, full 96-row registry table, gesture/wheel table,
  pointer/DnD contract and verification status; `scripts/README.md` lists the extractor.
- Boundary clarified 2026-12-23 (user request): winit backend hook-up + full shell/player injected E2E **promoted to
  P6-B4 T6.4.6** (`plan/phase-06-ui-foundation.md`); P6-B3 stays pure input layer + app bindings + probe routed
  through the registry. No faked targets.
- Probe route: `crates/screenbox-app/src/probe.rs` `handle_input` now converts egui key events to `InputEvent`
  (`KeyCode::from_egui` on physical key, Ctrl/Alt/Shift, repeat), dispatches via `InputBindings::handle_key` and
  applies typed `InputAction` (`TogglePane`/`FocusSearch`/`Navigate*`/`Back`); text-input focus and IME preedit feed
  `InputContext`. Removed ad-hoc Ctrl+H/F10/Ctrl+Q handlers (Ctrl+Q is NavigateQueue upstream; no app quit shortcut).
- E2E harness: `close-window` added to `scripts/input_inject.py` (WM_PROTOCOLS WM_DELETE_WINDOW client
  message via ctypes XEvent union, works with no WM); `tests/e2e/runner.py` `quit` `"close"` mode replaces ctrl+q,
  `input` case now proves Ctrl+E pane toggle (0→1), Ctrl+F focus, typed text with no bare-key navigate, Ctrl+H/Home,
  Ctrl+U/Music, Alt+Left back.
- Evidence (2026-12-23): headless `:9` Xwayland `python3 tests/e2e/runner.py run --display :9` → 8/8 passed
  (`startup`, `input`, `click`, `scroll`, `idle-memory`, `bad-args`, `print-dirs`, `print-manifest`); native Wayland
  marker smoke (`WINIT_UNIX_BACKEND=wayland`, `WAYLAND_DISPLAY=screenbox-hl-wl`, `--exit-after 1500`) exit 0 with
  `first_frame` 94.6 ms, `texture`, `frame` n=57, `quit`/`shutdown reason=clean`. Gate: fmt, clippy -D warnings (ui+app),
  cargo test ui (76+4+7+3+3+163) + app (31+4+4), check-deps, check-generated, workspace check, harness unit tests, dry-run.
- Final P6-B3 gate 2026-12-23 (after clippy fixes `std::mem::take` + collapsed `Back` match, rebuilt release):
  fmt OK, clippy ui+app `-D warnings` OK, app tests 31+4+4 OK, ui tests 76+4+7+3+3+163 OK, check-deps OK,
  check-generated OK, workspace check OK, harness 20 tests OK, full E2E 8/8 on `:9` OK.

## P6-B4 — Navigation shell, page stack & window modes (2026-12-23; includes promoted P6-B3 T6.4.6)

- Delivered `screenbox-ui::shell`: `ShellState`/`shell_state`/breakpoints, `navigation.rs` (item table with i18n
  labels, icons, accelerators, tooltips, access keys, cached `ShellNavModel`, `button_access_keys`), `titlebar.rs`
  (`ShellTitleBar`, margins/heights/captions/inactive tint), `transitions.rs` (24/−272/200 ms constants +
  reduced-motion zeroing), `page_stack.rs` (`PageStack`, `StackSnapshot`, `NestedStateStore`). `screenbox-ui`
  `widgets/navigation.rs`: `.pane_keys(bool)`, `.minimal_full_overlay(bool)`, `NavItem::tooltip/access_key`,
  separator rows, key tips, `ControlRect` rects in `NavigationOutcome`, back button on its own leading titlebar slot
  with the toggle on the row below (defect #1). `widgets/input.rs`: `Suggestion::accessible_name`, outcome
  `highlighted`. `widgets/command_bar.rs`: `TitleBar::active(bool)` inactive caption tint. `app_icon.rs` embeds the
  upstream `Square44x44Logo.png` (defect #2).
- Delivered `screenbox-app` lib modules `window.rs` (`WindowModeController`, exact GetMaxWindowSize/ResizeWindow/
  compact-size formulas, cursor, mode transitions, tests), `routes.rs` (24 routes, params, selection resolution,
  nested tabs, unknown-route safety, tests), `page_stack.rs` (`Page` trait, `PlaceholderPage`, `ContentFrame` with
  nested snapshot/restore, tests), `search_binding.rs` (glyph/accessible-name/selection/submit decisions, tests),
  input bindings unchanged. Binary modules `shell.rs` (real shell UI/state/markers/test hooks, critical error, player
  placeholder states, mini bar restore) and `winit_host.rs` (custom winit 0.30 + egui-winit 0.38 + egui-wgpu 0.38
  host with AccessKit, raw event→registry dispatch, repaint scheduling, wgpu display handle, window ops). Retired
  `probe.rs`; moved `cli`/`e2e`/`manifest` into lib; `eframe` dev-only; added `winit`, `egui-winit` (no clipboard
  feature → fixes native Wayland teardown segfault, defect #3), `pollster`, `egui-wgpu/winit`, `image` (ui icon
  decode). check-deps R2/R7 pass.
- Defect log: `Current batch/P6-B4_Problems.md` (user-reported #1 back vs toggle layout, #2 placeholder icon → real upstream
  asset, #3 Wayland exit segfault in smithay-clipboard thread; all confirmed/fixed with evidence).
- Harness: `tests/e2e/runner.py` rewritten cases (17 builtin: `startup`, `input`, `click`, `scroll`, `idle-memory`,
  `shell_navigation`, `shell_compact`, `shell_minimal`, `shell_search`, `shell_search_details`, `window_modes`,
  `input_matrix`, `critical_error`, `dnd_drop`, CLI) with `click_control`, `keydown`, `keyup`, `drag`, `control`
  marker lookup; `scripts/input_inject.py` `keydown`/`keyup`; `test_runner.py` updated; `scripts/capture_shell_goldens.sh`
  added (`tests/golden/p6-b4/`). Marker table/test hooks in `context/ui-design.md` §9.7.
- Debug-binary E2E on headless Xwayland `:9`: 17/17 cases passed across subsets (`startup`, `input`, `click`,
  `critical_error`; `input`, `shell_search`, `shell_search_details`, `shell_compact`, `shell_minimal`;
  `scroll`, `shell_navigation`, `window_modes`, `dnd_drop`; `idle-memory`, `input_matrix`, `bad-args`, `print-dirs`,
  `print-manifest`). Native Wayland marker smoke after clipboard fix: `--test-mode --exit-after 1200` exit 0,
  `quit reason=exit_after`, `shutdown reason=clean` (previously rc=139 in `smithay_clipboard::Clipboard::drop`).
- Release gate (post-defect-fix rebuild): 2026-12-23 review-fix gate: `cargo fmt --all`, `cargo clippy -p screenbox-app -p screenbox-ui --all-targets -- -D warnings`, `cargo test -p screenbox-app` (63+26+4+4), `cargo test -p screenbox-ui` (100+4+7+3+3+167), Python harness tests (23), debug E2E 17/17 on headless Xwayland `:9`, native Wayland marker smoke (`scripts/wayland_smoke.sh`, exit 0, clean shutdown).
- Docs: `context/ui-design.md` §9, `context/architecture.md` P6-B4 section, `context/testing-and-input.md` P6-B4
  section, `scripts/README.md`, `Current batch/P6-B4_Problems.md`, `handoff/phase-06.md` phase complete, `handoff/CURRENT.md`
  P7-B1 active, `BATCH_INDEX.md`, `plan/phase-06-ui-foundation.md` status table.

### P6-B4 subagent findings resolution (2026-12-23)

- Resolved the three P6-B4 subagent reviews (`RUST_CODE_REVIEW_FINDINGS.md` B4-1..B4-22,
  `UPSTREAM_PARITY_FINDINGS.md` P6-B2 B1-B7 + P6-B4 A-H, `TEST_QUALITY_FINDINGS.md` P0-1..P2-20). Details and
  approved deviations in `Current batch/P6-B4_Problems.md` §9.
- Key code changes: AccessKit enable/initial-tree in `winit_host.rs`; parameter-preserving `ContentFrame`
  back stack + `ContentSnapshot`; separate duplicate suppression for nav items; back precedence fallthrough;
  window-mode-aware player GoBack/Escape-hides-controls/minimize; adaptive pane open/close; upstream
  NavigationView geometry/margins/back-arrow/compact-search/minimal-overlay/colors/separators; access-key
  keytips + two-stage invocation; search preview/query button/empty-row/selectable/no-flash/in-place update;
  rebuilt ErrorInfo critical-error layout; 128 pt mini-player overlay; Minimal default for search/DnD playback;
  titlebar drag threshold + active/inactive title color; transitions wired for titlebar margin.
- Harness/tests: E2E runner step marker cursor, clean-exit assertions, X-button/repeat spec support,
  `test_runner.py` cursor tests, `scripts/wayland_smoke.sh`; added route/page-stack/shell/navigation/titlebar/
  app-icon/transition tests. Per user rule (2026-12-23) no screenshot files/goldens are created; the user
  reviews visuals in chat (AGENTS/CLAUDE/PROTOCOL/plan updated).
