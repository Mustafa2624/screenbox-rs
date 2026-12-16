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
tests/e2e/runner.py           declarative E2E driver, 7 cases, JUnit output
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
