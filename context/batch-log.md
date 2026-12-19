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
  mistyped value in place; an enum setting caches as the enum, so an int read of the same key misses the cache).
- The first write's previous value is read from storage (`T::default()` when absent) and the first write always
  notifies even when equal to the default — unlike a warm-cache equal write which is a no-op.
- Collection event expectations pinned: SyncItems removes non-contiguous items from the back in order
  `[4, 2, 1]`, inserts at the middle with one `Insert`, replaces as `Remove@i` + `Insert@i`, moves to front as
  `Remove@last` + `Insert@0` (never `Move`), a `None` item removes at its index, an empty reference on a bulk
  collection emits one `Reset`, and clearing emits one `Reset` with `Count`/`Item[]`.
- `BulkObservableCollection::remove_range` removes **all** occurrences; `add_range` with one item outside a defer
  emits `Insert`; `replace_all` always emits `Reset`; an empty `clear` emits nothing.
- `ObservableCollection::move_item(from, to)` returns `false` on out-of-range or `from == to`; `remove_at` /
  `replace` return `None` out of range rather than panicking.

### Design notes

- **Message bus is thread-confined by design.** Payloads are view-model types that are not `Send`; making the bus
  `Send` would have forced every message payload to be thread-safe for no benefit. Background threads never touch
  the bus directly: they enqueue a sync closure on the `Dispatcher`, which runs on the UI thread and broadcasts.
  `ReplySlot<T>` is separate and is `Send` when the reply is, so a background requester can block on a UI answer.
- **`Property<T>` is a cell, not a hidden global observer.** Contexts own their state as plain fields and call the
  notifier only on actual changes, so the broadcast site is greppable. The generated `[ObservableProperty]` pattern
  maps to an explicit setter; `settings_context!` keeps the 36 settings one-liners in tables.
- **`sync_items_by` comparer variants** were needed because the queue stores `Arc<S>` handles and upstream compares
  slot identity; `Arc::eq` compares values, so the port exposes a predicate-taking variant for the queue and keeps
  the plain `PartialEq` variant for the rest.
- **`BulkObservableCollection` derefs rather than reimplementing** the single-item API; `DeferredScope` is generic
  over an `EndDefer` trait so nested scopes over a `&mut` parent compile with `?Sized` targets.
- **Timer registry holds `Weak<RefCell<TimerShared>>`** so a dropped `Timer` handle disarms immediately even
  without a `stop()`; the queue only ever holds the callback while firing, which is what allows a callback to
  arm/stop/debounce other timers.

### Follow-ups / next

- **P1-B3** (next): service registry, lifecycle & diagnostics; flip `cargo::unused_dependencies` to `warn`; the
  `tracing` initialization that `screenbox-core` already depends on lands there.
- P2-B5: `ObservableGroup`/`ObservableAlbumGroup`/`ObservableArtistGroup`/`ObservableMediaGroup` +
  `SyncObservableGroups` (the change-event interface is ready).
- P3-B3: JSON/backing settings store implementing `SettingsStorage`; P4/P5 coordinators write through these
  contexts; P6 maps `CollectionChange<T>` to egui.

## P1-B3 — Service registry, lifecycle & diagnostics

- **Status:** DONE (2026-12-17)
- **Plan:** `../plan/phase-01-core-runtime.md#p1-b3---service-registry-lifecycle--diagnostics`
- **Source map:** `Screenbox.Core/Common/ServiceHelpers.cs`, `Screenbox.Core.Tests/Services/ServiceHelpersTests.cs`,
  `Screenbox.Core/Services/IDatabaseService.cs`, `Screenbox.Core/Helpers/{DefaultLogging,SystemInformation}.cs`,
  `Screenbox.Core/Common/{IContentFrame,IDialog,IPropertiesDialog,IStringKey,NavigationMetadata}.cs`,
  `Screenbox/Services/{ITelemetryService,SentryTelemetryService}.cs`, `PRIVACY.md`, `Screenbox/App.xaml.cs`.

### What was done

```
src/runtime/{mod,registry,lifecycle,errors,diagnostics}.rs  AppServices + 71-slot graph ledger, Lifecycle +
                                                            SettingsContexts, tracing/file logging/panic hook,
                                                            TelemetryService, thiserror boundary errors
src/services/database.rs, services/mod.rs                   full synchronous DatabaseService contract (15 methods)
src/helpers/string_key.rs                                   StringKey (IStringKey) trait
src/testing/mod.rs                                          + MemoryDatabase (full DatabaseService fake)
src/state/contexts.rs                                       + SettingsStorage for Arc<T>
src/dispatch.rs                                             Dispatcher object-safe; DispatcherExt::try_execute_or_enqueue
crates/screenbox-app/src/{services,main,e2e,cli}.rs         --services-check, LoggingOptions wiring, panic hook
crates/screenbox-core/tests/runtime.rs                      14 tests (ServiceHelpersTests equivalents + lifecycle)
```

### Key facts & corrections (source is authoritative)

- **`PopulateCoreServices` has 71 registrations, not the plan's guessed counts**: **33** ViewModels (30 transient +
  `CommonViewModel`, `PlaybackSessionViewModel`, `VolumeViewModel` singleton; plan said 31), **5** factories
  (plan said 4; `IMediaSourceFactory`→`MediaSourceFactory`, `MediaViewModelFactory`, `StorageItemViewModelFactory`
  singleton; `ArtistViewModelFactory`, `AlbumViewModelFactory` transient), **11** contexts (plan said 12; 7 app + 4
  settings, all singleton; `Contexts/**` has 12 files including `SettingsContextBase.cs`), **5** coordinators
  (plan said 6; `LibraryCoordinator`, `PlayQueueCoordinator`, `PlayQueueBufferManager`, `PlaybackProgressTracker`,
  `RecentMediaCoordinator`), **17** services (unchanged). `CORE_REGISTRATIONS` stores all 71 in source order with
  upfront lifetime and owner crate; validation enforces per-category counts, unique non-empty names, mapped
  interface→implementation for coordinators/services, concrete names for VMs/factories, singleton contexts.
- **Upstream DI is a global locator; the port has none.** `AppServices` is a typed `Send + Sync` container of the
  five live runtime contracts (clock, dispatcher, settings, database, telemetry); builder requires dispatcher,
  settings and database, defaults `SystemClock` and `NoopTelemetry` (`MissingServices` lists all missing at once).
  The `Rc<MessageBus>`-owning UI contexts are deliberately not in `AppServices`: `SettingsContexts` carries the four
  settings contexts over one shared `Arc<dyn SettingsStorage>` and is constructed by `Lifecycle::new` on the UI
  thread. Application contexts stay UI-thread-owned (P7-B1).
- **Lifecycle mirrors `App.xaml.cs`**: startup = database initialize (failure logged/recorded, startup continues
  degraded, like `StartupInitAsync`) → settings warm (reads all 36 getters across 5/4/6/21 settings; never persists
  defaults) → composition-root startup steps in order (`add_startup_step`, receiving `&AppServices` and the root
  `CancellationToken`, failures logged/recorded, later steps continue). Suspend = cancel token → suspend steps
  (`catch_unwind`) → `SuspendingMessage` drain (each task `catch_unwind`, panics recorded and remaining tasks still
  run; `suspended_tasks` count) → telemetry flush when enabled (2 s budget) → `DatabaseService::checkpoint`.
  `suspend` before start is `LifecycleError::WrongPhase`; repeated `suspend` returns the stored `ShutdownReport`
  without re-running; repeated `start` is `WrongPhase`.
- **Logging/telemetry upstream observation:** `DefaultLogging.CreateLogger<T>()` is a static
  `Microsoft.Extensions.Logging` logger; `SentryTelemetryService` enables itself only when `Secrets.SentryDsn` is
  non-empty, reports exceptions/diagnostics (no usage tracking per `PRIVACY.md`), and flushes with a 2 s timeout for
  `sentry.io` (0.5 s otherwise). The port has no Sentry dependency or DSN: `TelemetryService` +
  `NoopTelemetry` (disabled, default); only an explicitly enabled backend is flushed on suspend/panic.
  `init_logging` tees stderr + `<cache>/logs/screenbox.log` (plain file, ANSI only on a terminal), filters from
  `RUST_LOG` else `warn` in `--test-mode` / `info` otherwise, rotates the existing file to `.1` at 4 MiB, returns
  `LoggingError::AlreadyInitialized` instead of panicking; panic hook logs payload/location/backtrace, flushes file
  and enabled telemetry, then chains the previous hook. `SBX_E2E` markers remain stdout-only in `app::e2e`.
- **`IDatabaseService` is 15 synchronous methods** (`initialize`, load library cache, save music/video cache,
  replace/load playback progress, save/load/list/delete playlist, load/upsert/delete/clear recent, checkpoint) with
  `Result<_, DatabaseError>`. `testing::MemoryDatabase` implements the full trait in memory (caches replaced
  wholesale, playlists newest-first, recents sorted by `last_played` and pruned, checkpoint counter).
- **Error model:** `ResourceKey`/`UserMessage` map to existing upstream `.resw` names only — no new keys because the
  mirrored string tables are checked for equality with upstream (`scripts/check-generated.py`). Linux critical
  errors: `NoRenderer` → `CriticalError`, `LibVlcUnavailable` → `FailedToInitializeNotificationTitle`, `Other` →
  `CriticalError` (no Windows Direct3D text). `IContentFrame`, `IDialog`, `IPropertiesDialog`, `NavigationMetadata`
  need the UI toolkit and are deferred to P7; `StringKey` (`IStringKey`) is landed in `helpers`.
- **`cargo::unused_dependencies` is now `warn`.** Skeleton crates' speculative deps were dropped (app no longer
  depends on db/media/ui/vlc until wired; db/media/ui have no deps yet; unused workspace path deps for those four
  were removed from the root table and must be re-added with the batches that first need them; `screenbox-vlc`
  keeps its manual-lints override). `cargo check --workspace --all-targets` is warning-free.
- `screenbox-app::--services-check` builds `AppServices` over `MemoryDatabase` + `MemorySettingsStorage` +
  `InlineDispatcher`, runs `Lifecycle::start()`/`suspend()`, emits `SBX_E2E ready` between them, and lets `main`
  emit the existing closing `shutdown reason=clean|error`. `e2e::init_logging` was replaced by the core `init_logging`.

### Evidence

| Check | Result |
|---|---|
| `cargo test -p screenbox-core` | **243 tests** (169 lib + 32 collections + 9 json_parity + 14 runtime + 19 state/messaging), 0 failed; 3 doc tests ignored (`no_run`) |
| `cargo test -p screenbox-app` | 27 tests, 0 failed |
| `cargo clippy --workspace --all-targets --all-features -- -D warnings` | clean |
| `RUSTDOCFLAGS='-D warnings' cargo doc --workspace --no-deps` | clean |
| `./scripts/check-deps.sh` | 7 crates, boundaries respected |
| `cargo deny check` | advisories/bans/licenses/sources ok |
| `./scripts/ci.sh` | **CI PASSED** (fmt, clippy, deps, tests, release check, harness self-check + unit tests, generated artefacts, deny, docs, release build) |
| Headless check | `screenbox --services-check --test-mode --data-dir …` printed `SBX_E2E startup`, `SBX_E2E ready at=0.5 steps=2`, `SBX_E2E shutdown reason=clean`; exit 0 |

Follow-ups: P3-B1 implements `DatabaseService` in `screenbox-db`; P2-B2/P3 add `FilesService` etc. to `AppServices`
as their contracts land; P7-B1 wires real composition root/application contexts and the deferred UI contracts;
add workspace path deps back (db/media/ui/vlc) when first used.

## P2-B1 — Media source contracts & implementations

- **Date:** 2026-12-17
- **Status:** DONE
- **Plan:** `plan/phase-02-media-sources-files-metadata.md#p2-b1---media-source-contracts--implementations`
- **Source map:** `Screenbox.Core/MediaSources/{IMediaSource,IFileMediaSource,IUriMediaSource,IExpandableMediaSource,IMediaSourceFactory,FileMediaSource,UriMediaSource,M3uPlaylistMediaSource,ExpandedMediaItem,MediaSourceFactory}.cs`,
  `Screenbox.Core.Tests/MediaSources/MediaSourceTests.cs` (13 tests), `Screenbox.Core/Helpers/FilesHelpers.cs`.

### What was done

```
crates/screenbox-core/src/media_source/{mod,file,uri,m3u,factory,expanded,path}.rs  traits, source types, M3U parser,
                                                                                   factory, path/URI helpers
crates/screenbox-core/src/helpers/files.rs                                         FilesHelpers tables + classification
crates/screenbox-core/src/testing/mod.rs                                           + MemoryPlaylistReader
crates/screenbox-core/tests/media_sources.rs                                       22 tests (8 upstream ports + 14 edge cases)
crates/screenbox-core/tests/fixtures/media/{playlist.m3u,hls.m3u8}                 tracked playlist fixtures
crates/screenbox-media/src/sources/mod.rs                                          FsPlaylistReader (std::fs::read)
crates/screenbox-media/tests/sources.rs                                            5 end-to-end filesystem tests
Cargo.lock                                                                         screenbox-media -> screenbox-core edge
```

### Key facts & decisions

- **Upstream test count is 13, not ~11:** 8 behavioural tests (`FileMediaSource_FromPath_PopulatesProperties`,
  `VideoFormats_IncludingTsAndM2ts_ClassifiedAsVideo`, `M3uFiles_CreatedAsExpandableMediaSource`,
  `UriMediaSource_FromNetworkUri_PopulatesProperties`, `FileUri_NormalizedToFileMediaSource`,
  `FilesHelpers_ExtensionMethods_MatchCorrectly`, `M3uPlaylistMediaSource_ExpandAsync_ParsesExtInfAndResolvesRelativePaths`,
  `M3uPlaylistMediaSource_ExpandAsync_HlsStreamManifest_ReturnsEmptyForDirectPlayback`) are ported; the remaining 5
  (`FileMediaSource_FromStorageFile_StaysPinnedAcrossGC`, `FileMediaSource_ReleaseStorageFile_AllowsGarbageCollection`,
  `FileMediaSource_FromPath_UpdateStorageFile_UsesWeakReference`,
  `FileMediaSource_WithToken_UpdateStorageFile_AndRelease_StaysPinned`,
  `FileMediaSource_SettingTokenPromotesWeakStorageFileToPinned`) test the WinRT `StorageFile` weak/pinned GC cache and
  are intentionally omitted (no COM proxy on Linux; path is always available). `Token` stays as an opaque
  `Option<String>` via `Mutex` (`token()`/`set_token()`); WinRT `TryGetStorageFile`/`UpdateStorageFile`/
  `ReleaseStorageFile` and `Create(StorageFile)` are not ported.
- **Synchronous expansion with injected `PlaylistReader`:** `ExpandableMediaSource::expand(&self, &CancellationToken)`
  avoids async/ambient I/O in core; `DefaultMediaSourceFactory::new(Arc<dyn PlaylistReader>)` passes the reader to
  playlist children (no factory reference cycle). Cancellation returns `MediaSourceError::Cancelled`; unreadable
  playlists/HLS/skipped entries return empty. `screenbox-media::sources::FsPlaylistReader` is `std::fs::read(path).ok()`;
  `testing::MemoryPlaylistReader` backs I/O-free tests.
- **Traits/API:** `MediaSource: Debug + Display + Send + Sync` exposes `location()`/`name()`/`media_type()` plus
  downcast accessors `as_file()`/`as_uri()`/`as_expandable()` (default `None`; m3u source answers `as_file()` for its
  wrapped `FileMediaSource` and `as_expandable()` for itself). `ExpandedMediaItem` compares source by `Arc::ptr_eq`
  and metadata by value (`PartialEq`/`Eq`); no value equality on source types. `MediaSourceError::{EmptyLocation,
  InvalidUri, Cancelled}`.
- **No `url` crate added:** scheme detection, percent-decoding, `file:` → local path (`/C:/...` → `C:\...`,
  localhost local, other authority UNC, percent escapes decoded) and last-URI-segment name extraction are implemented
  directly in `media_source/uri.rs`, avoiding ICU/idna transitive dependencies. `UriMediaSource.name()` matches
  `Uri.Segments.Last()` including trailing `/` (`/` for root, empty for opaque URIs); `media_type` is `Unknown`.
- **Cross-platform lexical path helpers** (`media_source/path.rs`): both `/` and `\` separators on every host;
  `extension` matches .NET `Path.GetExtension` (`.bashrc` → `.bashrc`, `file.`/`noext` → empty, last dot);
  drive paths (`C:`/`C|`) are file paths, not URIs; `file:///C:/Media/Track01.flac` normalizes to
  `C:\Media\Track01.flac`; drive/POSIX paths resolve relative m3u entries in the playlist path's separator style
  with `.`/`..` normalization, percent-decoding and query/fragment stripping; relative playlists skip relative
  entries. The public path helpers are available to P2-B2.
- **`FilesHelpers` table is now shared core code** (`helpers/files.rs`): exact upstream lists/order (27 video, 25
  audio, 2 playlist, 5 subtitle; combined video++audio++playlist), case-insensitive `.ext`/`ext`; precedence
  Video → Music → Playlist → Unknown; `media_type_for_file(extension, content_type)` adds the `image*` content-type
  check between audio and playlist, matching `GetMediaTypeForFile` up to the WinRT file adapter (P2-B2 supplies the
  extension/content type from the Linux file model).
- **M3U rules verified from `M3uPlaylistMediaSource.cs`:** default UTF-8 (modern .NET `Encoding.Default` is UTF-8;
  `.m3u8` explicit UTF-8) plus UTF-8/UTF-16/UTF-32 BOM detection; HLS markers `#EXT-X-TARGETDURATION`/
  `#EXT-X-STREAM-INF` (case-insensitive) → empty; split `\n`, drop empty, trim, skip blank/`#` comments; `#EXTINF:`
  case-insensitive with title trimmed after first comma, duration before first space parsed as invariant finite
  `f64 >= 0` seconds (only `> 0` kept); pending title/duration reset after every non-comment entry (even failures),
  comments do not reset; nested playlists reuse the reader; cancellation checked per raw line before trim.
- **`screenbox-media` now depends on `screenbox-core`** (R4-compliant; Cargo.lock updated). No other workspace
  dependency edges changed; core remains free of OS/VLC/workspace deps and `unsafe`.

### Evidence

| Check | Result |
|---|---|
| `cargo test -p screenbox-core` | **278 tests** (182 lib + 32 collections + 9 json_parity + 22 media_sources + 14 runtime + 19 state/messaging), 0 failed; doc tests: 3 ignored (`no_run`) |
| `cargo test -p screenbox-media` | **6 tests** (1 lib + 5 `tests/sources.rs`), 0 failed |
| `cargo test --workspace` | app 27, core 278, i18n 14, media 6; 0 failures |
| `cargo clippy --workspace --all-targets --all-features -- -D warnings` | clean |
| `RUSTDOCFLAGS='-D warnings' cargo doc --workspace --no-deps` | clean |
| `./scripts/check-deps.sh` | 7 workspace crates, 32 forbidden edges, 3 single-owner rules — OK |
| `cargo deny check` | advisories/bans/licenses/sources ok |
| `./scripts/ci.sh` | **CI PASSED** (fmt, clippy, deps, workspace tests, release check, harness self-check + unit tests, generated artefacts, deny, docs, release build) |

Follow-ups: P2-B2 ports `FilesService`/`IFilesService` using `helpers::files` and `media_source::path`, decides the
Linux storage/path model and token→path mapping, and wires `DefaultMediaSourceFactory`/`FsPlaylistReader` into the
files layer; P2-B5 reuses extension/classification helpers where needed.


---

## P2-B2 — FilesService & Linux filesystem integration

- **Date:** 2026-12-17
- **Status:** DONE
- **Plan:** `plan/phase-02-media-sources-files-metadata.md#p2-b2---filesservice--linux-filesystem-integration`
- **Source map:** `Screenbox.Core/Services/{IFilesService,FilesService}.cs` (136 + 365 lines),
  `Screenbox.Core/Helpers/FilesHelpers.cs`, `Screenbox.Core.Tests/Services/FilesServiceTests.cs` (2 tests),
  `Screenbox/Commands/{OpenInFileExplorerCommand,OpenWithCommand}.cs`, `Screenbox.Core/Services/DatabaseService.cs`
  (`DbFileName = "screenbox.db"`).

### What was done

```
crates/screenbox-core/src/models/storage.rs                    MediaFile / MediaFolder / StorageItem (path-based)
crates/screenbox-core/src/services/files.rs                    FilesService trait, QueryOptions, PickerLocationId,
                                                               SnapshotSource, FileServiceError, glob matcher
crates/screenbox-core/src/services/mod.rs                      re-exports the new contract
crates/screenbox-core/src/models/{mod,queue}.rs                StorageItem re-export; NeighboringFilesQuery operations
crates/screenbox-core/src/helpers/files.rs                     + IMAGE_CONTENT_TYPES / content_type_for_extension
crates/screenbox-core/src/media_source/mod.rs                  + local_path_for(file: URI -> local path)
crates/screenbox-media/src/files/{mod,paths,query,shell,picker,service}.rs   XDG layout, query, shell, picker, service
crates/screenbox-media/tests/files.rs                          39 integration tests (2 ported upstream + 37 new)
crates/screenbox-app/src/{e2e,main,probe}.rs                    app dirs now come from XdgDirs (DB name fixed)
crates/screenbox-app/Cargo.toml, Cargo.toml, Cargo.lock         app -> media edge, workspace rfd dependency
```

### Key facts & decisions

- **Upstream test count is 2, and one assertion has no Linux analogue.** `ResolveFileAsync_NonExistentFileSource_ReturnsNull`
  and `ResolveFileAsync_ExistingPath_ResolvesAndCachesStorageFile` are both ported. The second asserted that the
  resolved `StorageFile` was cached *on the source* and returned by `TryGetStorageFile`; the port has no handle cache
  (paths are the handle, P2-B1 decision), so the test asserts the returned `MediaFile` names the path and that a second
  `resolve_file` returns the same value. Added cases: token beats path, opaque Windows token falls back to path,
  `file:` URI sources, symlinks.
- **`screenbox-core` owns the contract, `screenbox-media` owns the OS.** `FilesService` is synchronous (core has no
  async runtime) and `Send + Sync`; `FsFilesService` runs blocking `std::fs` on the caller's thread (the app's
  blocking pool). The contract uses `MediaFile`/`MediaFolder`/`StorageItem`; no WinRT type appears.
- **`NeighboringFilesQuery` was extended in place** (`index_of`/`len`/`files_in_range`/`is_empty`) rather than
  introducing a second trait; `QueueSession` already stored `Option<Arc<dyn NeighboringFilesQuery>>` and the doc said
  P2-B2 would add the operations. `index_of` returns `Option<usize>`, upstream's `uint.MaxValue` sentinel is `None`.
- **`PickerLocationId` is hand-written, not `csharp_enum!`.** It is a WinRT picker hint, never persisted in SQLite or
  settings, so it carries no serde/`PersistedEnum` surface; it keeps the WinRT discriminants and adds `ALL`,
  `as_i32`/`from_i32`, and `xdg_user_dir_variable`.
- **`QueryOptions` replaces `QueryOptions(CommonFileQuery.DefaultQuery, formats)` + `ApplicationSearchFilter`.** The
  AQS filter the app actually uses is `System.FileName:~"Iron*Man*2008*"`, so the port models it as an optional `*`
  glob matched ASCII case-insensitively by `name_pattern_matches` (single backtrack point, so no exponential blowup on
  hostile patterns). `QueryOptions::supported_formats()` is the upstream default; `matches` checks the extension list
  (empty = every playable format) and the name pattern.
- **Extension tables verified against upstream, not just reused.** `SUPPORTED_FORMATS` is 27 video + 25 audio + 2
  playlist; the new integration test `the_media_type_tables_are_disjoint_and_cover_every_extension` walks the three
  tables, asserts disjointness, asserts the union has `SUPPORTED_FORMATS.len()` entries, and asserts each extension
  classifies to its expected `MediaPlaybackType`; `every_supported_extension_classifies_as_a_playable_media_type`
  re-checks every extension in upper case. `subtitles_and_images_are_not_playable` covers the other two tables.
- **`ContentType` is an image-only table.** `MediaFile::content_type` answers only for image extensions
  (`IMAGE_CONTENT_TYPES`, 15 entries) because `GetMediaTypeForFile` only branches on `image*`; the full manifest MIME
  table stays in `screenbox-app` for display. This keeps `screenbox-core` free of a MIME database.
- **XDG resolution moved into one place and the app's `library.db` was a skeleton bug.** Upstream's
  `DatabaseService.DbFileName` is `screenbox.db`; the app skeleton's `Dirs::database()` returned `library.db`, which
  contradicted `context/persistence.md`, `context/architecture.md` (R5) and the plan. `screenbox_media::files::XdgDirs`
  is now the single resolver; `screenbox-app::resolve_dirs` applies `--data-dir`/`--config-dir`/`--cache-dir` on top of
  it and the old `Dirs` struct is gone. The P0-B4 harness only asserts the `data=/tmp/sbx-e2e/data` prefix and does not
  name the database file, so nothing in `tests/e2e/runner.py` changed. `--print-dirs` output is unchanged in shape
  (`data=… config=… cache=…`) because `XdgDirs` implements `Display`.
- **XDG user directories are resolved with the environment, not read later.** An early version of
  `picker_start_directory` re-read `std::env` at call time, which broke the injected-lookup tests and made picker
  starts untestable; `XdgDirs` now carries `documents`/`downloads`/`music`/`pictures`/`videos`/`desktop` and exposes
  `user_directory(PickerLocationId)`. Relative user-directory values are ignored like relative base values.
- **Picker backend: `rfd 0.18` with `default-features = false, features = ["xdg-portal"]`.** Researched against the
  vendored source: the portal backend speaks `org.freedesktop.portal.FileChooser` (portal answers here: `FileChooser`
  version 4) and dynamically loads `libdbus-1.so.3` through a `OnceLock`, so there is no link-time dependency; the
  GTK backends need headers at build time and the `wayland` feature only attaches a parent surface the app cannot pass
  until P7-B1, so both are off. `rfd` falls back to `zenity` internally when the portal is unavailable, and to `None`
  (a cancelled dialog) when neither exists. Adding it pulls `pollster`, `percent-encoding`, `libc`,
  `raw-window-handle` and `log`, all already in the lock file or licence-allowed. `Cargo.toml` documents why.
- **The picker trait is separate from the service so filters are testable.** `FilePicker` takes a `PickerRequest`
  (`filters` as `(label, bare extensions)`, `start_directory`, `title`) or `SaveRequest`; `FakePicker` records calls,
  so the tests assert exactly what the dialog would have shown — the "Media" filter over all 62 supported extensions,
  the explicit `.m3u8`/`.m3u` filter, the save `FileTypeChoices` label, and the music-directory start for playlist
  export. `RfdPicker::save_file` appends the first choice's extension when the dialog returns a name without one
  (GTK does not; the WinRT picker did), and never double-appends.
- **Shell: `org.freedesktop.FileManager1.ShowItems` via `gdbus`, `xdg-open` fallback, no D-Bus crate.** The port
  shells out instead of adding `zbus`, which keeps `screenbox-media` free of an async runtime and of FFI (rule R6).
  `DesktopShell::show_items` builds the `gdbus call --session --dest org.freedesktop.FileManager1 … ShowItems
  ['file:///…'] <startup-id>` line (URIs percent-encoded by `file_uri`, GVariant-quoted by `quote_list`) and falls back
  to opening the folder when the call is rejected; a missing program is `ShellError::Unavailable`, a non-zero exit
  `ShellError::Failed`. `open_with` uses `xdg-open`: there is no portable "open with chooser", and the desktop's
  default association is the closest equivalent (documented as a platform difference).
- **Snapshot policy is in the service, not the player.** `SnapshotSource::try_take_snapshot(&self, folder) -> bool`
  is the one capability `screenbox-media` needs; `screenbox-vlc` implements it in P4-B2 by delegating to
  `libvlc_video_take_snapshot`. The service creates `<cache>/snapshots/snapshot_<ticks>` (retry loop for
  `FailIfExists`), copies the first produced file as `Screenbox_yyyyMMdd_HHmmss<ext>` with ` (n)` until free, and
  removes the scratch folder in every path. Tests cover success, a second snapshot in the same second, a failing
  player, and cancellation, and assert no scratch folder survives.
- **Frame-capture fallback chain and token release.** `get_frame_capture_folder(token)` tries token path → existing
  directory, then `<pictures>/Screenbox` (created on demand; failure falls through rather than erroring, like
  upstream's `UnauthorizedAccessException` catch), then `<data>/Captures`. `set_frame_capture_folder` returns the path
  and only logs the previous token's release: `FutureAccessList.Remove` drops a permission entry, and there is nothing
  to delete.
- **`local_path_for` was promoted to `screenbox-core::media_source`.** `resolve_file` needs `file:` → path conversion,
  and the `uri` module helpers are `pub(crate)`; rather than duplicating URI logic in `screenbox-media`, a public
  `local_path_for` wraps them (drive paths and non-file strings pass through unchanged).
- **No `unsafe`, no new crate in core.** `check-deps.sh` still reports 7 crates / 32 forbidden edges / 3 single-owner
  rules; `screenbox-media` depends on `screenbox-core` + `rfd` + `thiserror` + `tracing` only.

### Evidence

| Check | Result |
|---|---|
| `cargo test -p screenbox-core` | **288 tests** (192 lib + 32 collections + 9 json_parity + 22 media_sources + 14 runtime + 19 state/messaging), 0 failed |
| `cargo test -p screenbox-media` | **81 tests** (37 lib + 39 `tests/files.rs` + 5 `tests/sources.rs`), 0 failed |
| `cargo test -p screenbox-app` | 27 tests, 0 failed |
| `cargo test --workspace --all-targets` | **410 tests**: app 27, core 288, i18n 14, media 81, db/ui/vlc 0; 0 failures |
| `cargo clippy --workspace --all-targets -- -D warnings` | clean |
| `RUSTDOCFLAGS='-D warnings' cargo doc --workspace --no-deps --all-features` | clean |
| `./scripts/check-deps.sh` | 7 workspace crates, 32 forbidden edges, 3 single-owner rules — OK |
| `cargo deny check` | advisories/bans/licenses/sources ok |
| `./scripts/ci.sh` | **CI PASSED** |

Note: the lib test count in `screenbox-media` grew from 1 to 37 (paths 7, picker 9, query 8, service 4, shell 8,
sources 1); `tests/sources.rs` keeps its 5 and `tests/files.rs` adds 39.

Follow-ups: P2-B3 (`StorageMetadataService`) uses `MediaFile::media_type`/`content_type` and `XdgDirs` for its cache;
P2-B4 writes collages to `XdgDirs::playlist_thumbnails`; P3-B2 stores the path token in `recent_entries.token`;
P4-B2 implements `SnapshotSource` in `screenbox-vlc`; P7-B1 passes a real parent window to `RfdPicker` when the window
exists (the portal `parent_window` handle), and the app registers `FsFilesService` in the composition root.

---

## P2-B3 — Metadata probing & thumbnail extraction

- **Date:** 2026-12-17
- **Status:** DONE
- **Plan:** `plan/phase-02-media-sources-files-metadata.md#p2-b3---metadata-probing--thumbnail-extraction`
- **Source map:** `Screenbox.Core/Services/{ISourceMetadataService,StorageMetadataService}.cs` (207 lines),
  `Screenbox.Core/Services/{IPlaybackMetadataService,VlcMetadataService}.cs`,
  `Screenbox.Core/Services/{IMediaThumbnailService,MediaThumbnailService}.cs`,
  `Screenbox.Core/Models/{MediaInfo,MusicInfo,VideoInfo}.cs`, `Screenbox.Core/Helpers/MediaInfoExtensions.cs`,
  `Screenbox.Core.Tests/Services/{StorageMetadataServiceTests,VlcMetadataServiceTests,MediaThumbnailServiceTests}.cs`.

### What was done

```
crates/screenbox-core/src/services/metadata.rs        SourceMetadataService, MediaSummary, summary_from_media_info,
                                                      PlaybackMetadataItem, PlaybackMetadataService (contract only)
crates/screenbox-core/src/services/thumbnails.rs      MediaThumbnailService, Thumbnail, ThumbnailFormat,
                                                      DEFAULT_THUMBNAIL_SIZE = 1280
crates/screenbox-core/src/services/mod.rs             re-exports both contracts

crates/screenbox-media/src/metadata/mod.rs            module wiring + re-exports
crates/screenbox-media/src/metadata/tags.rs           Tags::read (lofty tags + audio properties)
crates/screenbox-media/src/metadata/video_props.rs    VideoProperties, ContainerKind, read_video_properties (mp4parse)
crates/screenbox-media/src/metadata/ebml.rs           panic-free EBML scanner for mkv/webm (replaces `matroska`)
crates/screenbox-media/src/metadata/source.rs         StorageMetadataService + probe_file

crates/screenbox-media/src/thumbnails/mod.rs          FileThumbnailService (artwork → frame → image itself)
crates/screenbox-media/src/thumbnails/embedded.rs     read_embedded_picture, select_picture, fit_image
crates/screenbox-media/src/thumbnails/video_frame.rs  VideoFrameExtractor, FfmpegFrameExtractor, FixedFrameExtractor
crates/screenbox-media/src/thumbnails/cache.rs        ThumbnailCache (FNV-1a key, atomic writes, budget trim)

crates/screenbox-media/src/test_support.rs            fixture() helper (cfg(test))
crates/screenbox-media/tests/metadata.rs              14 fixture-matrix integration tests
crates/screenbox-media/examples/probe_bench.rs        1k-file probe throughput + peak RSS
scripts/make_media_fixtures.py                        tracked-fixture generator
crates/screenbox-media/tests/fixtures/                16 files, 344 KB (music/video/broken matrix)
```

### Important verified facts

- **`lofty 0.26` covers tags *and* properties for every fixture format.** Duration, sample rate, channels, bit depth
  and bit rate come from `lofty`'s `AudioProperties` for mp3/flac/ogg/m4a. `symphonia` — named in ADR-R6 — is
  therefore not a dependency; it would have added nothing the port reads.
- **`lofty` exposes no video dimensions.** `mp4parse 0.17` supplies them from `tkhd` (16.16 fixed point) and the
  `stsd` sample entry for ISO BMFF. `lofty` also refuses MKV outright and fails on some mp4s, so the video path must
  tolerate a probe failure and still return `stat`-derived information.
- **`matroska 0.30` is unsafe under `panic = "abort"`.** Its seektable path runs `assert_eq!(id, ids::INFO)` on
  element IDs read *from the file*; a crafted MKV whose seektable points elsewhere aborts the process. Replaced with
  `metadata/ebml.rs` (~200 lines: `Info/TimecodeScale`, `Info/Duration`, first video `TrackEntry`'s
  pixel/display size), which is length-checked, bounded to 8 MiB, stops at the first `Cluster`, and drops the
  `matroska` → `phf`/`bitstream-io` dependency tree.
- **`mp4parse` reports rotation only through the `tkhd` matrix.** `a == 0 && b != 0` means 90° or 270°, so the stored
  width/height are swapped for display; the fixture `video/portrait.mp4` stores 96×64 with a 90° matrix and reports
  64×96. Matroska has no equivalent in the scanner: a rotated MKV keeps its stored orientation (documented limit).
- **`mp4parse`'s `MediaContext` exposes no `mvhd` duration**, so movie duration is the longest track's
  `TrackScaledTime / TrackTimeScale`.
- **Container duration is authoritative for video.** `lofty`'s audio-track length can be tens of milliseconds longer
  (codec padding), and `ffprobe format.duration` agrees with the container. Video metadata duration therefore takes
  the container value with a `lofty` fallback; `get_summary_properties` does the same.
- **`lofty` bit rates are kbit/s.** Converted once in `Tags::read` so `MediaInfo`/`MusicInfo` carry bits/s like
  upstream's `System.Audio.Bitrate`.
- **`ItemKey::Year` has no ID3v2 mapping.** MP3 years are read from `RecordingDate` with `OriginalReleaseDate` as the
  fallback; the fixture matrix asserts 2026 for all four audio containers.
- **`Tag::insert_text` replaces repeated keys; `Tag::push` keeps them.** Multi-value fields (artists, composers,
  genres) use `push` and are joined with `", "` on read, matching the string upstream gets from the property handler.
- **ffmpeg option order matters.** `-ss` is an *input* option (before `-i`, keyframe seek) and `-vf` is an *output*
  option (after `-i`). The first implementation emitted `-vf` before `-i`; ffmpeg refuses that with "Option vf …
  cannot be applied to input url", and every video thumbnail came back empty.
- **A one-second clip has no frame at `-ss 1.000`.** Seeking to exactly the end produces no output at all (the mjpeg
  encoder receives no frames). The extractor retries at 0 s when the seeked attempt yields nothing.
- **`image::ImageReader::into_dimensions` parses only the header**, so a cache hit costs a few hundred bytes of
  decoding rather than a full pixel decode.
- **`matroska`'s 8-byte size field needs a 16-bit mask.** `0xFF >> 8` on a `u8` is a panic in debug and a wrong value
  in release; the size-marker mask is computed in `u16` and narrowed.

### Evidence

| Check | Result |
|---|---|
| `cargo test -p screenbox-media` | **160 tests** (102 lib + 39 `tests/files.rs` + 14 `tests/metadata.rs` + 5 `tests/sources.rs`), 0 failed |
| `cargo test --workspace` | **497 tests**: app 27, core 295, i18n 14, media 160, db/ui/vlc 0, 1 doc-test; 0 failures |
| `cargo clippy --workspace --all-targets --all-features -- -D warnings` | clean |
| `RUSTDOCFLAGS='-D warnings' cargo doc --workspace --no-deps` | clean |
| `./scripts/check-deps.sh` | 7 workspace crates, 32 forbidden edges, 3 single-owner rules — OK |
| `cargo deny check` | advisories/bans/licenses/sources ok (`lofty`, `mp4parse`, `image` all licence-allowed) |
| `cargo run --release -p screenbox-media --example probe_bench -- /tmp/probe-bench` | 1,000 files: **4,746 / 4,974 files/s**, 0.20–0.21 ms/file, **peak RSS 3.8–3.9 MB** |
| `./scripts/ci.sh` | **CI PASSED** |

Fixture matrix, all green: `music/track.{mp3,flac,ogg,m4a}` (title "Fixture Song", artist "Screenbox Test Artist",
album "Test Album", composer "Test Composer", genre "Test", track 3, year 2026, 5 s),
`music/untagged.mp3` (1 s, no tags), `music/art.{mp3,flac,m4a}` + `cover.png`,
`video/clip.{mp4,mkv,webm}` (96×64, 1 s), `video/portrait.mp4` (90° matrix → 64×96),
`broken/{not-media.mp4,truncated.mp4,empty.mkv}`.

### Follow-ups

- P4-B2: implement `VideoFrameExtractor` over `libvlc_video_take_snapshot` so video thumbnails stop spawning ffmpeg.
- P4-B4: implement `PlaybackMetadataService` (`VlcMetadataService` port) against the live player item.
- P4/later: register `StorageMetadataService`/`FileThumbnailService` in `AppServices` (composition root wiring was
  out of scope here, like P2-B2's `FilesService`).
- P5-B1: the 10k-file library scan should reuse `probe_file` and measure end-to-end throughput against the 500 files/s
  budget; the probe itself is ~9.5× over it.

---

## P2-B4 — Playlist thumbnails & subtitle services

- **Date:** 2026-12-17
- **Status:** DONE
- **Plan:** `plan/phase-02-media-sources-files-metadata.md#p2-b4---playlist-thumbnails--subtitle-services`
- **Source map:** `Screenbox.Core/Services/{PlaylistThumbnailService.cs (519 lines), IPlaylistThumbnailService.cs,
  SubtitleService.cs (191 lines), ISubtitleService.cs}`, `Screenbox.Core/Models/PlaylistThumbnailItem.cs`,
  `Screenbox.Core/Helpers/{LanguageHelper.cs, LanguageCodes.resw}`,
  `Screenbox.Core/Playback/{MediaTrack,SubtitleTrack}.cs`,
  tests: `Screenbox.Core.Tests/Services/{PlaylistThumbnailServiceTests,SubtitleServiceTests}.cs`.

### What was done

```
crates/screenbox-core/src/services/playlist_thumbnails.rs   PlaylistThumbnailService (read/build/delete),
                                                            COLLAGE_SIZE, MAX_ARTWORK_COUNT, MAX_SCAN_COUNT,
                                                            COLLAGE_JPEG_QUALITY, COLLAGE_CACHE_FOLDER, ThumbnailSource
crates/screenbox-core/src/services/subtitles.rs             SubtitleService (find_subtitles_for_file,
                                                            find_preferred_subtitle_index), SubtitleLanguage,
                                                            tokenize_file_name, subtitle_name_pattern, fallback_tokens,
                                                            match_subtitle_file_names, match_subtitle_files,
                                                            MAX_NEIGHBORING_FILES
crates/screenbox-core/src/helpers/language.rs               ISO_639_2_TO_1 (183), LANGUAGE_NAMES (183),
                                                            try_convert_iso6392_to_iso6391, language_display_name,
                                                            is_well_formed_tag, track_language, preferred_language,
                                                            posix_locale_to_bcp47
crates/screenbox-core/src/models/misc.rs                    PlaylistThumbnailItem is now non-generic and holds
                                                            Arc<dyn MediaSource> (was Arc<S: Located>); PartialEq =
                                                            Arc::ptr_eq + group_key
crates/screenbox-core/src/services/mod.rs                   re-exports both contracts

crates/screenbox-media/src/playlist_thumbnails.rs           FilePlaylistThumbnailService, CollageSlot, collage_layout,
                                                            decode_slot, fit_to_slot, composite_collage, encode_jpeg
crates/screenbox-media/src/subtitles/mod.rs                 FileSubtitleService, subtitle_query, read_subtitle_folder
crates/screenbox-media/src/lib.rs                           module wiring

crates/screenbox-media/tests/playlist_thumbnails.rs         9 tests (4 upstream + 5 port-specific)
crates/screenbox-media/tests/subtitles.rs                   9 tests (5 upstream + 4 port-specific)
```

### Upstream facts verified against the source

- **Exact slot geometry.** `GetCollageLayout` with `half = size/2` and `remainder = size - half`: 1 = full bleed;
  2 = `(0,0,half,size)`,`(half,0,remainder,size)`; 3 = tall left half + two right squares; 4 = 2×2 quadrants. At 400
  both halves are 200, but the remainder arithmetic is kept so an odd canvas still matches.
- **`UniformToFill`.** `scale = max(slot_w/pw, slot_h/ph)`, scaled size `Math.Max(slot, Round(pixel*scale))`, crop
  origin `(scaled - slot) / 2`, `BitmapInterpolationMode.Fant`, `Bgra8` + `BitmapAlphaMode.Ignore` +
  `RespectExifOrientation`. The port reproduces the arithmetic and uses `image`'s `Triangle` filter.
- **Dedupe ordering matters.** `selectedKeys` is updated only *after* `tryOpenArtworkAsync` succeeds, and failed
  locations are remembered separately. A naive "add key before probing" implementation drops an entire album when its
  first track has no art; the ported test asserts exactly three probes for `a1(fail), a1dup, a2, a3, v1, v1dup`.
- **Scan window.** `scanLimit = min(items.Count, 32)`; the ported test puts the only artwork at index 32 of 35 and
  asserts 32 probes and a `None` result.
- **Atomic write.** `{safeFileName}.{Guid:N}.tmp` in the cache folder, then `File.Move(..., overwrite: true)`, temp
  removed on failure. `GetThumbnailPath` uses `Path.GetFileName(playlistId)`, so an id with a separator is contained.
- **Self-heal.** Empty items, zero artworks, zero decoded cells, a failed re-layout and cancellation-before-write all
  delete the entry. A *corrupt cache file* is returned as bytes by the service and discarded by the view model, which
  then deletes and regenerates (`PlaylistViewModel.TryApplyThumbnailBytesAsync` → `Failed`); the port keeps that split.
- **`MaxScanCount` is read by `PlaylistViewModel`** (`ShouldRefreshThumbnail`, `AddItemsAsync`,
  `AddItemsAtIndexAsync`, `GenerateThumbnailCoreAsync`), so the constant is public.
- **Subtitle token separators.** Space `. _ - [ ] ( ) { } , ; " '`. `+ & #` are *not* separators, so
  `Iron.Man.2008.Director's.Cut` → `Iron Man 2008 Directors Cut`.
- **Two matching strategies.** Strict `^tok.*tok.*$` over subtitle-extension candidates; fallback only when strict
  found nothing *and* `tokens.Length > 1`, using `Take(min(len-1, 3))`. Order preserved, `IgnoreCase`.
- **`FindPreferredSubtitleIndex`.** `-1` for no tracks or empty prefs; `0` for exactly one track regardless of
  language; otherwise the first track per comma-separated preference, tag compared exactly then name with
  `CurrentCultureIgnoreCase`.
- **`LanguageCodes.resw` holds 183 entries**, not 186: the file has three `<data>` rows inside the XML schema comment
  block (`Name1`, `Bitmap1`, `Icon1`) that a naive `<data name=…>` scan picks up. Twenty of the entries are the
  **bibliographic** ISO 639-2 codes (`fre`, `ger`, `chi`, `alb`, …), so the terminology forms (`fra`, `deu`, `zho`)
  do **not** convert — reproduced verbatim, and asserted.
- **`MediaTrack` converts a 3-letter language only when `Length == 3`** and `Language.IsWellFormed`; otherwise the raw
  string is the display name and the tag is empty.
- **Upstream bug: external subtitles are never discovered for a folder-opened video.** `FindSubtitlesForFileAsync`
  returns the neighbouring query's filtered result with no fallback, but the queue's query is built over
  `FilesHelpers.SupportedFormats`, which has no subtitle extension, so `MatchSubtitleCandidates` always rejects
  everything. Verified in `QueueService.CreateSingleFileQueueAsync` → `GetNeighboringFilesQueryAsync(file)` (no
  options) and `CompositeTrackPickerViewModel.Receive` (passes `message.NeighboringFilesQuery`). The port keeps the
  parameter and falls through to its own subtitle query on a miss; two tests cover both branches.

### Important verified facts / decisions

- **`PlaylistThumbnailItem` is no longer generic.** P1-B1 made it generic over `S: Located` because
  `IMediaSource` did not exist yet; P2-B1 introduced `MediaSource`, so the model now holds
  `Arc<dyn MediaSource>` exactly as upstream holds `IMediaSource`. `PartialEq` is `Arc::ptr_eq` + group key to match
  C# record equality (upstream's `FakeMediaThumbnailService` keys on source *identity*).
- **No new dependency for matching.** `Regex` was avoided: `skeleton_matches` is a forward scan (each token starts
  after the previous match), which is exactly `.*`-between-literals for an existence test and cannot backtrack
  exponentially. `QueryOptions::name_pattern` (P2-B2) already implements the `*` glob for the filesystem path.
- **`SubtitleTrack` placement.** `screenbox-core::playback` is still a placeholder until P4-B2, so
  `find_preferred_subtitle_index` takes `&[SubtitleLanguage<'_>]` — a borrowed `(language_tag, language)` pair.
  P4-B2's real `SubtitleTrack` maps onto it with two field borrows, and the decision logic stays testable now.
- **Locale instead of `GlobalizationPreferences`.** `preferred_language` reads `LC_ALL` → `LC_MESSAGES` → `LANG`
  (setlocale precedence), normalizes POSIX to BCP-47, and falls back to `en-US` for `C`/`POSIX`/unset. The function
  takes an injected lookup so it is pure.
- **`is_well_formed_tag` accepts a bare word.** `Forced` is a syntactically valid primary subtag, so it becomes the
  tag (Windows does the same); only values with spaces/punctuation become name-only. The test uses
  `Director commentary` for the name-only path.
- **A 0-byte cache file is a miss** (`read_thumbnail` returns `None`), while a non-empty corrupt file is returned —
  matching upstream's `File.Exists` + `ReadAllBytesAsync`, which never validates the image.
- **Temp names use pid + atomic counter**, not a GUID: `uuid` is a `screenbox-core` dependency, not a
  `screenbox-media` one, and a per-process counter is enough to keep two builds from colliding.
- **A cache write failure does not fail the build.** The collage bytes are returned (the UI can still show them) and
  a warning is logged; upstream lets the exception escape into the view model's catch, which logs it.
- **`image`'s `Triangle` filter** is the closest kernel to WIC's Fant; the ported pixel probes use ±15 per channel,
  the same tolerance as upstream's `AssertColorNearAsync`.

### Evidence

| Check | Result |
|---|---|
| `cargo test -p screenbox-core` | **295 tests** (221 lib + 32 collections + 9 json + 22 media sources + 14 runtime + 19 state/messaging), 0 failed |
| `cargo test -p screenbox-media` | **194 tests** (118 lib + 39 files + 14 metadata + 9 playlist_thumbnails + 9 subtitles + 5 sources), 0 failed |
| `cargo test --workspace` | **555 tests** (app 27, core 295, i18n 14, media 194, db/ui/vlc 0, 3 doc), 0 failures |
| `cargo clippy --workspace --all-targets --all-features -- -D warnings` | clean |
| `RUSTDOCFLAGS='-D warnings' cargo doc --workspace --no-deps` | clean |
| `./scripts/check-deps.sh` | 7 workspace crates, 32 forbidden edges, 3 single-owner rules — OK |
| `cargo deny check` | advisories/bans/licenses/sources ok (no new dependencies) |
| `./scripts/ci.sh` | **CI PASSED** |

Ported upstream tests, all green: the four `PlaylistThumbnailServiceTests` (1–4 artwork layouts probed at slot
centres, unreadable-first-item dedupe, max-scan-count, cache read/write/overwrite/empty/delete with no `.tmp` leak)
and the five `SubtitleServiceTests` (strict match, partial fallback, empty prefs/tracks, single track, multi-track
priority).

### Follow-ups

- P4-B2: build `SubtitleTrack`/`MediaTrack` from `track_language` and pass `&[SubtitleLanguage]` into
  `find_preferred_subtitle_index`; `GetFullLabel` (`"{label} ({language})"`) belongs there.
- P4-B3: `VlcSubtitleTrackList` should call `FileSubtitleService::find_subtitles_for_file` with the session's query.
- P5-B3: `PlaylistViewModel` reads `MAX_SCAN_COUNT` for its skip-window rule; the collage service is otherwise
  complete.
- P5-B1/later: `FilePlaylistThumbnailService` and `FileSubtitleService` are not registered in `AppServices` yet
  (composition-root wiring deferred with `FilesService`/`FileThumbnailService`).
- P7: the UI must treat a returned-but-undecodable collage as `Failed` → delete → regenerate, as upstream's view
  model does.

---

## P2-B5 — Helpers, grouping & gesture math

- **Date:** 2026-12-17
- **Status:** DONE
- **Plan:** `plan/phase-02-media-sources-files-metadata.md#p2-b5---helpers-grouping--gesture-math`
- **Source map:** `Screenbox.Core/Common/Humanizer.cs`, `Screenbox.Core/Helpers/{ChapterHelper.cs, GenreHelpers.cs,
  MediaInfoExtensions.cs, VlcArgumentHelper.cs, TouchpadHelper.cs, ListGrouping.cs, AlbumMediaGroup.cs,
  ObservableAlbumGroup.cs, ObservableArtistGroup.cs, ObservableMediaGroup.cs, MediaGroupingHelpers.cs,
  SystemInformation.cs, DefaultLogging.cs}`, tests `Screenbox.Core.Tests/Helpers/{ChapterHelperTests,
  GenreHelpersTests, MediaInfoExtensionsTests, TouchpadHelperTests, VlcArgumentHelperTests, CollectionExtensionsTests}.cs`.
  `LanguageHelper` was already done in P2-B4 (`helpers::language`); `DisplayRequestTracker` is P8,
  `VlcMediaExtensions` is P4-B3, `RendererWatcher` is P8, and `Observable*Group` view-model types are P5-B3 aliases.

### What was done

```
crates/screenbox-core/src/helpers/humanizer.rs      to_duration(TimeSpan), to_duration_millis(f64)
crates/screenbox-core/src/helpers/chapter.rs        MAX_SUPPORTED_MILLISECONDS, from_vlc_descriptions,
                                                    sanitize, sanitize_cues
crates/screenbox-core/src/helpers/genre.rs          GENRE_DELIMITERS, split_genres, matches_genre
crates/screenbox-core/src/helpers/media_info_ext.rs merge_selective (plus MediaInfo::merge_selective)
crates/screenbox-core/src/helpers/args.rs           tokenize_keep_quotes, parse_arguments, sanitize_arguments,
                                                    format_arguments
crates/screenbox-core/src/helpers/touchpad.rs       WHEEL_DELTA, GESTURE_TIMEOUT_MS, is_touchpad_delta,
                                                    is_touchpad_delta_f64, is_touchpad_delta_at, reset
crates/screenbox-core/src/helpers/grouping.rs       ListGrouping<K,V>, ObservableGroup<K,V>,
                                                    sync_observable_groups
crates/screenbox-core/src/helpers/media_grouping.rs OTHER_GROUP_SYMBOL, DIGIT_GROUP_LABEL,
                                                    character_group_labels, max_group_label_length,
                                                    character_group_label
crates/screenbox-core/src/helpers/system_info.rs    DEVICE_FAMILY, is_desktop, is_xbox, three contract probes
crates/screenbox-core/src/models/media.rs           ChapterCue, ChapterDescription (+ merge_selective)
```

70 new tests (core lib 221 → 291): 7 Humanizer, 14 ChapterHelper (all 11 upstream cases + VLC conversion, cue
overload, missing title), 6 GenreHelpers (5 upstream + non-ASCII), 10 VlcArgumentHelper (5 upstream + empty quotes,
unterminated quote, lone dash, sanitize→parse, 500-case generated round-trip), 8 TouchpadHelper (6 upstream vectors
+ timeout expiry + production clock), 3 MediaInfoExtensions (2 upstream + idempotence), 13 grouping (upstream
`SyncObservableGroups` event shape + identity, reorder, empty groups, duplicates, `StringKey`, `ObservableCollection`
target), 7 MediaGroupingHelpers, 3 SystemInformation.

### Upstream facts verified against the source

- **Humanizer format:** `hours != 0 ? "{h}:{mm}:{ss}" : "{m}:{ss}"` with `Math.Abs((long)TotalHours)` and a `-`
  prefix for negatives; minutes are unpadded under an hour and padded from one hour. Sub-second ticks truncate.
  Upstream lives in `Screenbox.Core/Common/`, namespace `Screenbox.Core`, not `Helpers/`.
- **ChapterHelper rules:** filter `StartTime >= 0 && (natural <= 0 || StartTime < natural)`; `OrderBy` is stable;
  `maxAllowed` = next start − start, else `natural − start` when `natural > 0`, else none; a duration `<= 0` becomes
  `maxAllowed ?? 0`, a larger one is clamped; `Title ?? ""`. `MaxSupportedMilliseconds = long.MaxValue /
  TimeSpan.TicksPerMillisecond` (= `i64::MAX / 10_000`); `FromVlcDescriptions` drops offsets outside
  `0..=MaxSupportedMilliseconds` and maps a non-positive/oversized duration to zero. Issue #992 case: a chapter at
  01:54:39 in a 56:28 video is filtered out.
- **GenreHelpers:** delimiters are `,` and `;` only; `SplitGenres` trims and drops empty entries; `MatchesGenre`
  compares the whole trimmed value when there is no delimiter, otherwise any part; comparison is
  `CurrentCultureIgnoreCase` (target is not trimmed). Null/whitespace → empty/false.
- **MediaInfoExtensions.MergeSelective:** target wins per field when populated; "populated" = `MediaType != Unknown`,
  `Size > 0`, `DateModified != default`, `ArtworkUri != null`, non-empty string, numeric `> 0`, `Duration >
  TimeSpan.Zero`. Both tag sets merge regardless of the resulting type.
- **VlcArgumentHelper:** `Tokenize` toggles on `"`, counts a quote as a token start, keeps or drops the quote
  characters, no escape; `SanitizeArguments` keeps `StartsWith('-') && s != "--"` (a lone `-` survives, contrary to
  the doc comment); `FormatArguments` quotes any argument with whitespace.
- **TouchpadHelper:** `WheelDelta = 120`, `GestureTimeoutMs = 300`, `[ThreadStatic]` last timestamp;
  granular = `|delta| < 120 || delta % 120 != 0`; a multiple of 120 is touchpad only within 300 ms of the last
  granular delta, and refreshes the timestamp when it is; `double` overload rounds (`Math.Round`).
- **CollectionExtensions.SyncObservableGroups:** `refDict = reference.ToDictionary(key → items)`,
  `targetDict = target.ToDictionary(key → group)`, `keysToSync = target keys in refDict`; unified list reuses the
  target group when the key matches, else `groupFactory(key, items)`; `SyncItems(unified)` on the group list; then
  `targetDict[key].SyncItems(refDict[key])` for each surviving key. Upstream's `SyncItems` equality is reference
  equality for these classes.
- **MediaGroupingHelpers:** `OtherGroupSymbol = "\u2026"`; `CharacterGroupLabels` maps empty CLDR labels to the
  ellipsis and distincts; `MaxGroupLabelLength` is the longest label; `GetCharacterGroupLabel` returns the ellipsis
  when the lookup is empty or not in the label set.
- **SystemInformation:** `DeviceFamily` is `Windows.Desktop` or `Windows.Xbox`; the three capability guards probe
  `UniversalApiContract` v10/v11 and `StorageLibraryChangeReader.GetLastChangeId`. `DefaultLogging` is a
  `Microsoft.Extensions.Logging` debug provider initialiser.

### Important verified facts / decisions

- **Humanizer deviation:** a negative duration carries one `-`; upstream's `TimeSpan.ToString` custom format adds a
  second one (`"--1:30"`). Positive values are identical.
- **Touchpad deviation:** the clock is injectable (`is_touchpad_delta_at`) so the timeout is testable without
  sleeping; "no previous delta" is `Option::None` instead of `0`, because upstream's `now - 0 < 300` misclassifies
  the first wheel notch as touchpad during the first 300 ms of process uptime. `double` uses `round_ties_even`.
- **Grouping identity:** `ObservableGroup` holds its `BulkObservableCollection` in `Rc<RefCell<…>>`; `Clone` aliases
  and `PartialEq` is `Rc::ptr_eq`, reproducing C# class reference equality. `sync_observable_groups` takes
  `&[ListGrouping<K, V>]` (no `IGrouping` trait needed); duplicate target keys collapse to the first group instead
  of throwing; the upstream `groupFactory` overload is unnecessary — P5-B3 aliases
  `ObservableGroup<String, AlbumViewModel>` etc.
- **Alphabet groups deviation:** WinRT `CharacterGroupings` (CLDR, locale-dependent) is approximated by a hard-coded
  en-US set (`0-9`, `A`–`Z`, `…`) with a hand-written fold for ASCII, Latin-1 Supplement and Latin Extended-A.
  Other scripts and symbols land in `…`. No ICU dependency was added.
- **Genre case folding deviation:** Unicode lowercase folding instead of `CurrentCultureIgnoreCase` (identical for
  English tags; Turkish `i` differs).
- **`DefaultLogging` not ported:** `runtime::diagnostics::init_logging` (P1-B3) already initialises logging; there is
  no second initialiser.
- **`SystemInformation` Linux answers:** `DEVICE_FAMILY = "Linux"`, `is_desktop() = true`, `is_xbox() = false`, all
  three Windows API-contract probes `false` (callers take their existing fallback path).
- **`MediaInfo::merge_selective`** is a method on `MediaInfo` delegating to `helpers::media_info_ext::merge_selective`.

### Evidence

| Check | Result |
|---|---|
| `cargo test --workspace` | **625 tests** (app 27, core 387: 291 lib + 32 collections + 9 json + 22 media sources + 14 runtime + 19 state/messaging; i18n 14, media 194, doc 3), 0 failures |
| `cargo test -p screenbox-core` | 291 lib + 96 integration = 387, 0 failed |
| `cargo clippy --workspace --all-targets --all-features -- -D warnings` | clean |
| `RUSTDOCFLAGS='-D warnings' cargo doc --workspace --no-deps` | clean |
| `./scripts/check-deps.sh` | OK (no new dependencies) |
| `cargo deny check` | advisories/bans/licenses/sources ok |
| `./scripts/ci.sh` | **CI PASSED** |

All 11 `ChapterHelperTests`, 5 `GenreHelpersTests`, 2 `MediaInfoExtensionsTests`, 6 `TouchpadHelperTests`, 5
`VlcArgumentHelperTests` and the `SyncObservableGroups_WhenGroupAndItemRemoved_ShouldEmitMinimalEvents` case are
ported and green, with the `VlcArgumentHelper` round-trip corpus and touchpad timeout expiry added.

### Follow-ups

- P4-B3: `VlcChapterList`/`VlcPlaybackItem` build `ChapterDescription`s from libvlc and call
  `helpers::chapter::from_vlc_descriptions`; `VlcPlaybackItem` calls `helpers::args::parse_arguments` for per-media
  options.
- P4-B4: `PlayerService` calls `helpers::args::sanitize_arguments` on `Values/GlobalArguments` and
  `parse_arguments` on the result.
- P4-B5/P7: the player's pointer-wheel handler uses `helpers::touchpad::is_touchpad_delta` to pick the touchpad step.
- P5-B3: `ObservableAlbumGroup`/`ObservableArtistGroup`/`ObservableMediaGroup` are type aliases over
  `ObservableGroup<String, _>`; `AlbumsPageViewModel`/`ArtistsPageViewModel`/`SongsPageViewModel` use
  `character_group_labels`/`character_group_label`/`OTHER_GROUP_SYMBOL` and `sync_observable_groups`; the
  `AlbumSortOrder`/`SongSortOrder` comparers live in those view models, not in `MediaGroupingHelpers`.
- P6-B3: accelerator/gesture handling may reuse `helpers::touchpad`.
- Later: if ICU collation is added, replace `character_group_labels`/`character_group_label`.

## P3-B1 — SQLite database layer & recovery

- **Date:** 2026-12-17
- **Status:** DONE
- **Plan:** `plan/phase-03-persistence-settings-search.md#p3-b1---sqlite-database-layer--recovery`
- **Source map:** `Screenbox.Core/Services/{DatabaseService.cs, DatabaseService.Schema.cs, DatabaseService.LibraryCache.cs,
  DatabaseService.PlaybackProgress.cs, DatabaseService.Playlists.cs, DatabaseService.Recent.cs, IDatabaseService.cs}`,
  tests `Screenbox.Core.Tests/Database/{DatabaseServiceTests.cs, LegacyMigrationTests.cs}`.

### What was done

```
Cargo.toml                                  rusqlite 0.41 (bundled), workspace-pinned
crates/screenbox-db/Cargo.toml              screenbox-core, rusqlite, serde_json, tracing
crates/screenbox-db/src/lib.rs              SqliteDatabase + DatabaseService impl (15 methods)
crates/screenbox-db/src/schema.rs           6 CREATE TABLE constants, REPLACEABLE_TABLES,
                                            ensure_replaceable_table, ensure_durable_schema, create_all_tables
crates/screenbox-db/src/init.rs             connect (5 s busy timeout, foreign_keys=ON), single-flight retryable
                                            initialize, ensure_schema, legacy artifact cleanup
crates/screenbox-db/src/recovery.rs         try_salvage_playlists, quarantine_corrupt_database, create_and_restore,
                                            restore_playlists
crates/screenbox-db/src/migrate_legacy.rs   import_legacy_playlists (Playlists/*.json) + 1 unit test
crates/screenbox-db/src/cache.rs            load_library_cache, save_music_cache, save_video_cache, row readers
crates/screenbox-db/src/playlists.rs        save/load/list/delete playlist (+ item JOIN reader)
crates/screenbox-db/src/progress.rs         replace_playback_progress, load_playback_progress
crates/screenbox-db/src/recent.rs           load/upsert/delete/clear recent entries (prune)
crates/screenbox-db/src/error.rs            corruption code classification + DatabaseError mapping
crates/screenbox-db/tests/database.rs       24 tests: 17 ported upstream + 7 Linux/extra cases
```

25 new tests (1 unit + 24 integration): all 16 `DatabaseServiceTests` and 2 `LegacyMigrationTests`, plus a schema
golden diff against the six SQL constants, WAL mode + `wal_checkpoint(TRUNCATE)`, a mid-transaction rollback via an
`ABORT` trigger, 8-thread concurrent initialization, and the `System.Text.Json` legacy fixture contract.

### Upstream facts verified against the source

- **Connection:** `Data Source=<db>;Mode=ReadWriteCreate;DefaultTimeout=5`; `foreign_keys=ON` on every connection.
  Port opens one connection per operation (`OpenFlags::SQLITE_OPEN_READ_WRITE | CREATE | NO_MUTEX`), 5 s busy
  timeout, `PRAGMA foreign_keys=ON`.
- **Initialization:** single-flight latch is cleared on failure so the next call retries (`EnsureInitializedAsync`);
  every trait method initializes first. Schema pass: `journal_mode=WAL` → `foreign_keys=OFF` → one `IMMEDIATE`
  transaction: 4 cache tables → durable tables + `user_version` → legacy import → commit → `foreign_keys=ON` →
  cleanup legacy artifacts if the import completed.
- **Schema:** exactly six tables, no indexes or triggers. `sqlite_master.sql` drops `IF NOT EXISTS` and the trailing
  `;`, which the golden test normalises before a verbatim comparison. `user_version < 1` → 1; `> 1` → warn only.
- **Drift:** `PRAGMA table_info` lowercased column **set** comparison; empty set → create; mismatch → `DROP TABLE IF
  EXISTS` + create. Durable tables are only `CREATE TABLE IF NOT EXISTS` — an extra column on `playlists` survives
  for both `user_version` 0 and 2.
- **Corruption:** only `SQLITE_CORRUPT` (11) / `SQLITE_NOTADB` (26) enter recovery, checked around the whole schema
  pass. Salvage is read-only and per-row defensive (NULL/non-text/blank/duplicate ids skipped, blank name → id,
  out-of-range `last_updated` → now, `sort_order`/row id default `i64::MAX`, partial reads kept). Quarantine:
  `screenbox.db.corrupt` (overwrite) then `screenbox.db.corrupt.<UtcTicks>` (no overwrite); if both fail the
  original stays and the error propagates. Then `-wal`/`-shm` removed (errors logged only).
- **Legacy import:** skipped (`Ok(true)`) when `playlists` has rows or `Playlists/` is missing/empty; files matched
  case-insensitively on `.json` and sorted for determinism; bad JSON / blank id sets `hasImportFailure`; blank
  display name → id; `LastUpdated == default` → now; blank item paths skipped keeping the original index as
  `sort_order`. Cleanup deletes `songs.bin`, `videos.bin`, `Playlists/` recursively.
- **Query semantics:** as recorded in `context/persistence.md` §1 (music writes 13 columns / video 12 with the other
  half NULL; recent JOIN only for `SingleMedia`; `max_entries == 0` disables pruning; playlist items fall back to
  the file name). Date units: `date_added` and all persisted instants store `UtcTicks` (offset dropped, instant kept).

### Decisions and deviations

- **`rusqlite 0.41` not `0.39`:** `cargo deny` flagged RUSTSEC-2026-0459 (bundled SQLite < 3.54.0); `0.41`/`libsqlite3-sys
  0.39.1` bundles SQLite 3.54.x and has no index/statement-cache default needed here (`default-features = false`).
- **No connection pool:** rusqlite has none without another dependency; every operation opens its own connection
  like upstream opens a pooled one. `SQLITE_OPEN_NO_MUTEX` is sound because each connection is used by one thread.
- **Two Linux test adaptations (user-approved):** the transient-lock test holds `BEGIN EXCLUSIVE` from another
  connection instead of a Windows sharing violation (`flock` is advisory and SQLite does not wait on it); the
  read-only-backup test places a directory at `screenbox.db.corrupt` instead of a read-only file (POSIX `rename`
  replaces read-only files). The quarantine-failure test clears the folder's write permission and skips itself when
  running as root.
- **Legacy skip still cleans up:** the upstream `TryImportLegacyPlaylistsAsync` returns `true` when `playlists`
  already has rows, so `Playlists/` is deleted even though nothing was imported — recorded in the ported test.
- **Non-snake-case test names** keep the upstream C# names (auditable coverage), each with a scoped
  `#[allow(non_snake_case, reason = ...)]`.

### Evidence

| Check | Result |
|---|---|
| `cargo test -p screenbox-db` | 1 unit + 24 integration, 0 failed |
| `cargo test --workspace` | **650 tests**, 0 failed (was 625) |
| `cargo clippy --workspace --all-targets --all-features -- -D warnings` | clean |
| `RUSTDOCFLAGS='-D warnings' cargo doc --workspace --no-deps` | clean |
| `./scripts/check-deps.sh` | OK (7 workspace crates; `screenbox-db` → `screenbox-core` only) |
| `cargo deny check` | advisories/bans/licenses/sources ok after the `0.41` bump |
| `./scripts/ci.sh` | **CI PASSED** (release build with bundled SQLite also green) |

### Follow-ups

- `screenbox-app` still constructs `MemoryDatabase` in `services.rs`; wiring `SqliteDatabase` at
  `$XDG_DATA_HOME/screenbox/screenbox.db` (`paths::XdgDirs::database()`) plus the services that call
  `DatabaseService` is **P3-B4/P5-B1** work (P3-B2 only adds conversions).
- P3-B2: `RawCacheLoadResultDto` fresh/stale semantics and JSON golden fixtures on top of `cache.rs`.
- Any future schema migration must be sequential inside `schema::ensure_durable_schema` using `ALTER TABLE` or a
  temp-table copy-and-rename, never `DROP TABLE` on the durable pair.

## P3-B2 — DTOs & library cache queries

- **Date:** 2026-12-17
- **Status:** DONE
- **Plan:** `plan/phase-03-persistence-settings-search.md#p3-b2---dtos--library-cache-queries`
- **Source map:** `Screenbox.Core/Services/DatabaseService.LibraryCache.cs`, `Screenbox.Core/Models/{MusicCacheRecordDto,
  VideoCacheRecordDto,RawCacheLoadResultDto,SqlParameterDto,MediaPlaybackProgress}.cs`,
  `Screenbox.Core/Services/DatabaseService.Schema.cs:583` (`ExecuteNonQuery`), `LibraryService.cs` (`CacheSongsAsync`,
  `CacheVideosAsync`, `LoadRawMusicCacheAsync`, `AreLibraryPathsChanged`), `Screenbox.Core.Tests/Serialization/
  JsonSerializationTests.cs`.

### What was done

- **`crates/screenbox-db/src/bind.rs` (new):** the other half of `SqlParameterDto`. `screenbox-core` cannot name
  `rusqlite`, so `SqlValue`/`SqlParameter` stay pure data and this module maps them onto SQLite:
  `to_sqlite_value`/`from_sqlite_value` over the five kinds, `bind_parameters` (resolves each `@name` through
  `Statement::raw_bind_parameter`, i.e. SQLite's own parameter index, like `cmd.Parameters.AddWithValue`), and
  `execute_with_parameters` = upstream's `ExecuteNonQuery(connection, sql, params)`. 5 unit tests.
- **`RawCacheLoadResultDto::folder_paths_changed(&[String])` + `is_empty()`** (`screenbox-core::models::dto`):
  upstream `AreLibraryPathsChanged` + the caller's empty-record check, so P5-B1 does not re-derive them. Count
  check, then membership with `to_lowercase` folding; unit-tested for order, case, count, replacement and the
  empty-cache/empty-folder corner.
- **8 new integration tests** in `crates/screenbox-db/tests/database.rs`: full-field music round-trip, full-field
  video round-trip (each asserting the other media type's columns read back as defaults), repeated-save
  idempotence with row counts, duplicate path in one snapshot (last wins), music/video isolation, stale-folder
  detection through the real DB, out-of-range tick + NULL text degradation, unknown `media_type` isolation, and a
  legacy-fixture import through the real `initialize()` path using the tracked
  `crates/screenbox-core/tests/fixtures/json/legacy-playlist.json`.
- **`crates/screenbox-db/examples/cache_bench.rs` (new):** 10k/50k row save + cold/warm load benchmark with
  `VmHWM` peak RSS, self-cleaning temp database, optional folder argument. Numbers in
  `context/performance.md` § "P3-B2 library cache load".
- **Docs:** `context/persistence.md` gained "Cache freshness and the DTO boundary (P3-B2)" (freshness rule,
  binder contract, parameter styles) and a pointer to the benchmark.

### Facts established

- **T3.2.1 was already delivered by P3-B1's `cache.rs`** — the SQL constants, whole-snapshot replacement,
  `INSERT OR REPLACE` last-wins behaviour and the fixed 19-column reader were written and tested there. P3-B2
  therefore added the DTO/binding boundary and the coverage the plan asked for, not a second cache implementation.
- **T3.2.3 needed no new JSON cases.** Upstream's `CoreJsonContext` registers exactly two types
  (`PlaylistRecordDto`, `RawMediaRecordDto`); `MusicCacheRecordDto`/`VideoCacheRecordDto`/`RawCacheLoadResultDto`
  never cross a JSON boundary in the C# (they go through SQL columns), and `JsonSerializationTests` has only those
  two tests. `crates/screenbox-core/tests/json_parity.rs` already covers both plus defaults, integer enums,
  fractional seconds, non-UTC offsets, NULL subtitle/token and the legacy fixture. Adding JSON fixtures for the
  cache DTOs would have asserted a contract upstream does not have.
- **`rusqlite` raw binding is all-or-nothing:** once any parameter is bound with `raw_bind_parameter`, the query
  must run through `raw_query`/`raw_execute`; mixing in `query_row([], …)` fails with
  `InvalidParameterCount(0, 1)` because the positional API validates the count. Two bind tests caught this.
- **`media_records.media_type` is the discriminator**, not the row's column shape: a row inserted with
  `media_type = 99` is invisible to both `Music` and `Video` loads and is not an error.
- **The benchmark is allocation-bound, not IO-bound:** warm loads are not reliably faster than cold ones because
  filling `Vec<RawMediaRecordDto>` (eight heap strings per row) dominates. 10k rows: ~25 ms cold, ~20.6 MB peak RSS
  for the whole process; 50k rows: ~98 ms, 77.4 MB.

### Decisions and deviations

- **`SqlParameter`/`SqlValue` are not used by the DB layer's own queries.** They are positional `?1` there, because
  the statements are written once and the indices are checked at compile time by the call site. The binder exists
  for the upstream-shaped API and for P3-B4/P3-B5 code that port SQL with `@name` placeholders; mixing styles in one
  statement is avoided deliberately (see the `rusqlite` note above).
- **`folder_paths_changed` is a method on the DTO, not on the service.** The trait already returns the DTO and
  upstream compares in `LibraryService` (a coordinator), which lands in P5-B1; putting the predicate on the DTO keeps
  the rule testable in `screenbox-core` without a database.
- **Case folding deviates for a handful of non-ASCII characters** (`ß` etc.) exactly as `LocationIndex` already
  documents — a full Unicode case-folding table is not worth it for a folder list.
- **Benchmark lives as an `examples/` binary, not a `#[bench]`/criterion test**, matching
  `screenbox-media/examples/probe_bench.rs`: stable toolchain, no new dev-dependency, and it prints the numbers the
  context file records.

### Evidence

| Check | Result |
|---|---|
| `cargo test -p screenbox-db` | 6 unit + 33 integration, 0 failed |
| `cargo test --workspace` | **666 tests**, 0 failed (was 650) |
| `cargo clippy --workspace --all-targets --all-features -- -D warnings` | clean |
| `RUSTDOCFLAGS='-D warnings' cargo doc --workspace --no-deps` | clean |
| `./scripts/check-deps.sh` | OK (7 crates; `screenbox-db` → `screenbox-core` only, no `unsafe`) |
| `cargo deny check` | advisories/bans/licenses/sources ok |
| `./scripts/ci.sh` | **CI PASSED** |
| `cache_bench 10000` | save 23.4–27.9 ms, cold load 24.0–25.0 ms, warm 18.3–20.6 ms, peak RSS 20.4 MB |

### Follow-ups

- P5-B1 calls `folder_paths_changed`/`is_empty` before trusting a snapshot, and uses the binder if it ports
  upstream SQL verbatim.
- P3-B4 (playlists/recent/progress services) and P3-B5 (search) may adopt `SqlParameter` for multi-value statements;
  keep one style per statement.
- `MusicCacheRecordDto`/`VideoCacheRecordDto` still have no JSON golden by design (see facts above); if a future
  feature serializes them, add the fixture then.

## P3-B3 — Settings storage & contexts

- **Date:** 2026-12-18
- **Status:** DONE
- **Plan:** `plan/phase-03-persistence-settings-search.md#p3-b3---settings-storage--contexts`
- **Source map:** `Screenbox.Core/Services/{ISettingsStorage.cs, SettingsStorage.cs}`,
  `Screenbox.Core/Contexts/Settings/{SettingsContextBase,GeneralSettingsContext,LibrarySettingsContext,
  PlaybackSettingsContext,PlayerSettingsContext}.cs`, `Messages/SettingChangedMessage.cs`,
  `ViewModels/SettingsPageViewModel.cs` (`CheckForRelaunch`), `Screenbox/Program.cs` (instance decision),
  `Screenbox/Pages/SettingsPage.xaml`, `Screenbox.Core.Tests/Contexts/SettingsContextTests.cs`,
  `Tests/Helpers/MemorySettingsStorage.cs`.

### What was done

- **`crates/screenbox-core/src/settings/store.rs` — `SettingsFile`:** `SettingsStorage` over
  `$XDG_CONFIG_HOME/screenbox/settings.json`. Flat JSON object with the verbatim upstream keys; `bool`/`i32`/`f64`/
  `String`/enums-as-`i32`. Atomic whole-map write (same-directory temp file → `fsync` → `rename` → best-effort
  directory `fsync`), missing file = empty store (and opening does not create it), corrupt or non-object file
  quarantined to `settings.json.corrupt` then `.corrupt.<UtcTicks>`, per-entry type tolerance so one bad value does
  not discard the rest. The path is injected, not resolved: `screenbox-core` cannot depend on `XdgDirs`
  (`screenbox-media`).
- **`crates/screenbox-core/src/settings/descriptors.rs`:** `ALL_SETTINGS` — the single enumerable table of all **35**
  settings (key, C# property, storage kind, default, context, source file:line, relaunch participation), plus
  `relaunch_keys()`.
- **`crates/screenbox-core/src/settings/relaunch.rs`:** `RelaunchSnapshot` and the literal port of
  `SettingsPageViewModel.CheckForRelaunch`, including its value-dependent asymmetry.
- **`crates/screenbox-core/tests/settings.rs` (25 tests):** store round-trips per type, exact `f64`, flat-object
  shape, no leftover temp file, corrupt/array quarantine, blocked-backup timestamped fallback, unreadable file,
  wrong-typed entry, out-of-range integer, shared handles, full context write→reload, invalid enum integer,
  descriptor count/uniqueness/per-context counts, descriptor↔accessor key parity (drives all four contexts through
  every accessor and compares the file's keys), property-name and kind spot checks, and 6 relaunch-rule cases.
- **Docs:** `context/persistence.md` §2 rewritten (storage semantics, JSON shape/load/write rules, the 35-row table
  with enum integers, the relaunch formula and the `MultipleInstances` note).

### Facts established

- **Enum storage is `int`** (`Set<TEnum>` casts to `int`), so an existing Windows settings export can be read by
  writing the integer; the port decodes with `from_i32` and falls back to the property default for a non-member
  integer (upstream's blind `(TEnum)(object)raw` is undefined for those).
- **`PlayerAutoResizeOption`'s default is `Never` = 2**, not the enum's first variant — already noted in P1-B2 and
  now asserted through the descriptor table and the reload test.
- **`General/EnqueueAllInFolder` maps to the property `EnqueueAllFilesInFolder`**, `Advanced/MultipleInstances` to
  `UseMultipleInstances`, `Advanced/IsEnabled` to `AdvancedMode`, `Player/Lively/Path` to `LivelyActivePath` — the
  key and the property name disagree in four places and the descriptor table carries both.
- **The relaunch rule is value-dependent.** `whenOff` is true when advanced mode is turned off and arguments were
  removed *or* are still set; `whenOn` needs arguments to be set. An "is relaunch-required" boolean on the key would
  have been wrong, so the rule is code with 6 tests.
- **`Advanced/MultipleInstances` never prompts.** `Program.Main` reads it once via `AppInstance` before the UI
  starts, so the change simply applies on the next ordinary launch. The plan guessed it might be a relaunch flag.
- **A corrupt settings file is not fatal:** the store quarantines and starts empty, and because the settings
  contexts read lazily every value becomes its default — no startup failure path is needed.

### Decisions and deviations

- **`serde_json` promoted from a dev-dependency to a dependency of `screenbox-core`** (it is the store's format);
  `cargo::unused_dependencies` would otherwise flag it, and it is already in the workspace.
- **The store is write-through, not debounced.** Upstream's `IPropertySet` is write-through and settings writes are
  rare (a user moving a slider); a debounce would add a flush-on-exit path that can lose the last change. Every write
  is one small `rename`, so the cost is bounded.
- **Quarantine overwrites the previous backup** (POSIX `rename` replaces), matching the database quarantine; the
  timestamped name is only used when the plain rename fails. A test covers both branches.
- **No Windows settings migration:** there is no practical mapping from UWP's binary `settings.dat`, so the
  descriptor table doubles as the documented hand-migration reference (`context/persistence.md` §2). The database
  side needs no work — the schema is already upstream-compatible (P3-B1).
- **`ALL_SETTINGS` duplicates the key literals** rather than being generated from the macro: the macro's keys are
  per-context and private, and a table built from `stringify!` would be unable to carry the source line, the default
  and the relaunch flag. The parity test is what keeps the two honest.
- **`RelaunchSnapshot` is a value type in `screenbox-core`**, not a view-model: the rule is domain logic
  (`SettingsPageViewModel` only wires property changes to it) and belongs where it can be tested without a UI.

### Evidence

| Check | Result |
|---|---|
| `cargo test -p screenbox-core` | 292 lib + 25 settings + … , 0 failed |
| `cargo test --workspace` | **692 tests**, 0 failed (was 666) |
| `cargo clippy --workspace --all-targets --all-features -- -D warnings` | clean |
| `RUSTDOCFLAGS='-D warnings' cargo doc --workspace --no-deps` | clean |
| `./scripts/check-deps.sh` | OK (7 crates; core still depends on no workspace crate) |
| `cargo deny check` | advisories/bans/licenses/sources ok |
| `./scripts/ci.sh` | **CI PASSED** |

### Follow-ups

- `screenbox-app` still builds `MemorySettingsStorage` for `--services-check`; the real app wiring
  (`SettingsFile::open(dirs.settings())`) belongs with the composition root in P7-B1, alongside `SqliteDatabase`.
- P7-B9 (settings page) binds the four contexts and calls `RelaunchSnapshot::relaunch_required` for the banner; the
  baseline must be captured once per process, not per page visit.
- P4-B4 sanitizes `Values/GlobalArguments` at the UI boundary (`VlcArgumentHelper.SanitizeArguments`, ported in
  P2-B5 as `helpers::args`), not in the store.

---

## P3-B4 — Playlists, recent & playback progress services

- **Date:** 2026-12-18
- **Status:** DONE
- **Plan:** `plan/phase-03-persistence-settings-search.md#p3-b4---playlists-recent--playback-progress-services`
- **Source map:** `Screenbox.Core/Services/{IPlaylistService.cs, PlaylistService.cs, IPlaybackProgressTracker.cs,
  PlaybackProgressTracker.cs}`, `DatabaseService.{Playlists,Recent,PlaybackProgress}.cs`,
  `Models/{PlaylistRecordDto, RecentEntryDto, MediaPlaybackProgress}.cs`,
  `Screenbox.Core.Tests/Services/PlaylistServiceTests.cs`,
  `ViewModels/{SeekBarViewModel.cs, SettingsPageViewModel.cs}` (the setting gates), `Messages/SuspendingMessage.cs`.

### What was done

- **DB layer verified, not rewritten.** P3-B1 already ported `crates/screenbox-db/src/{playlists,recent,progress}.rs`
  and wired all five trait methods; this batch diffed them against the C# line by line (playlist save transaction,
  the `sort_order, id` JOIN with its `bitrate`-after-video-tags column order and `GetFileName` fallback, the
  `kind = @singleKind` recent JOIN, the replace-id guard, the `maxEntries > 0` prune, the progress full replacement)
  and found no divergence. Fourteen new tests in `crates/screenbox-db/tests/database.rs` cover what the ported
  upstream tests do not: a failed recent upsert rolling back its replace-id delete **and** its prune, self-replace
  being ignored, `max_entries = 0` meaning "no prune", prune order under shuffled timestamps, 8×25 concurrent recent
  upserts, two threads replacing one playlist 20× each converging to exactly one whole save with gap-free
  `sort_order`, a failed progress replacement keeping every old row, playlist-delete scoping, replace-not-duplicate
  saves, the `LIMIT` page size, the `LEFT JOIN` miss keeping NULL columns, and a collection entry never joining.
- **`crates/screenbox-core/src/services/playlist.rs`** — `PlaylistService` trait + `DefaultPlaylistService` +
  `PlaylistServiceError` + pure `format_m3u8`/`export_location`. `delete_playlist` deletes the DB row first and the
  collage second. `add_to_playlist` reproduces upstream's order exactly: blank id rejected, empty list returns
  `Ok(())` *before* the load, missing playlist is `PlaylistNotFound` (the message is upstream's
  `Playlist '{id}' was not found.`), then `from_media` rows are appended and `last_updated = now`.
- **`crates/screenbox-core/src/services/progress_tracker.rs`** — `PlaybackProgressTracker` with an injected clock,
  a `Mutex<State>` (`Send + Sync`), the 64-entry capacity, the `_updateCache`/`_removeCache` pair, whole-table
  `save_to_disk`/`load_from_disk` with swallowed-and-logged errors, `is_loaded`/`last_updated`, and
  `register_suspend_handler` returning a `Subscription` the composition root keeps alive.
- **Tests:** `crates/screenbox-core/tests/playlist_service.rs` (17) and `tests/progress_tracker.rs` (27), including
  the 3 upstream `PlaylistServiceTests` names verbatim and a golden M3U8 string.
- **Docs:** `context/persistence.md` §4 rewritten (playlist/recent/progress SQL + semantics, export format, the
  tracker's throttle/near-end rules and their owner, the suspend flush); `context/architecture.md` gained the
  "Playlists, recent & progress services (P3-B4)" section.

### Facts established

- **`AddToPlaylistAsync` returns before loading when the list is empty.** Appending nothing to a playlist that does
  not exist is `Ok(())`, not `InvalidOperationException` — the order of the three guards matters and a test pins it.
- **The tracker does not read any setting.** `PersistPlaybackPosition`/`RestorePlaybackPosition`, the 3 s throttle,
  the `NaturalDuration <= 1 min` skip and the `> 30 s && +10 s < duration` / `> 5 s → RemovePosition` window all live
  in `SeekBarViewModel` (P4/P7). Only `ClearPlaybackHistory` (`ClearAll` then `SaveToDiskAsync`) touches the tracker
  from the settings page. Documented so P4 does not put the gate in the wrong layer.
- **`RemovePosition` clears `_removeCache`, not `_updateCache`.** A position update immediately after a removal
  therefore takes the cached branch with a location that is no longer in the list: `IndexOf` misses, nothing is
  removed, and the entry is re-inserted. That is upstream's behaviour; a test reproduces it.
- **Only a cache hit reorders.** An update found by linear search changes the position in place, so the list is not a
  strict LRU and the eviction victim is "the 65th newest", not "least recently used". Both are pinned.
- **`loaded.Capacity = Capacity` throws above 64 rows** and the throw is caught, leaving the tracker unloaded. The port
  truncates instead, because only a foreign writer can exceed 64 rows.
- **Export details:** `(int)Math.Round` is banker's rounding (2.5 s → 2); `about:blank` and blank/whitespace
  locations are skipped; the title is unescaped even with a comma; `AppendLine` on Linux is `\n` and the output ends
  with exactly one; `Encoding.UTF8.GetBytes` writes no BOM.
- **`Uri.TryCreate(..., Absolute)`** rewrites a rooted drive path (`file:///C:/...`) and a UNC path
  (`file://server/share/...`) with RFC 3986 escaping, and leaves a POSIX path and an already-absolute URI alone. A
  POSIX path is not an absolute URI to .NET, so writing it verbatim is what upstream's `else` branch does.

### Decisions and deviations

- **Import is not ported here.** `ImportPlaylistItemsAsync` is a three-line delegate to `IQueueService.ParseQueueAsync`,
  and neither `QueueService` (P4-B6) nor `MediaViewModel` (P5-B3) exists. Inventing a seam would give this service a
  dependency upstream does not have; `MediaSourceFactory::create` + `M3uPlaylistMediaSource::expand` already produce
  the same `ExpandedMediaItem` list, so P7-B5 can build the import without touching this file.
- **`&[Arc<dyn MediaRecordSource>]` instead of `IReadOnlyList<MediaViewModel>`.** `MediaViewModel` is P5-B3; the
  `MediaRecordSource` trait (P1-B1) is the existing inversion and `from_media` was relaxed to `?Sized` so a trait
  object works. Upstream's `null`-item skip and `ArgumentNullException` for a null list are vacuous for a slice.
- **The tracker is not a `Subscription` owner.** `MessageBus` is thread-confined and `Subscription` is `!Send`, so
  `register_suspend_handler` is an associated function taking the bus; the UI thread calls it (P7-B1) and the task
  captures an `Arc`. This keeps the tracker in `AppServices` without weakening the `Send + Sync` bound.
- **No debounce.** Upstream has none either: progress reaches disk on suspend and on an explicit
  `ClearPlaybackPositionHistoryAsync`. A debounce would add a timer and a flush-on-exit path for no fidelity gain.
- **`with_clock` instead of `DateTimeOffset::now` inside.** `IsLoaded` is `LastUpdated != default`, so the clock has
  to be controllable to test the flag without sleeping; the default constructor uses `now`.
- **`from_media` takes `&(impl MediaRecordSource + ?Sized)`** — the only change to an existing signature in this
  batch, needed for `&dyn MediaRecordSource`; every existing call site still compiles unchanged.

### Evidence

| Check | Result |
|---|---|
| `cargo test -p screenbox-core` | 296 lib + 17 playlist + 27 tracker + … , 0 failed |
| `cargo test -p screenbox-db` | 46 database tests, 0 failed (was 32) |
| `cargo test --workspace` | **753 tests**, 0 failed (was 692) |
| `cargo clippy --workspace --all-targets --all-features -- -D warnings` | clean |
| `RUSTDOCFLAGS='-D warnings' cargo doc --workspace --no-deps` | clean |
| `./scripts/check-deps.sh` | OK (7 crates; core still depends on no workspace crate) |
| `cargo deny check` | advisories ok, bans ok, licenses ok, sources ok |
| `./scripts/ci.sh` | **CI PASSED** |

### Follow-ups

- **P7-B1** constructs `DefaultPlaylistService` (database + `FilePlaylistThumbnailService`) and the tracker, registers
  the suspend handler on the UI thread, and keeps the `Subscription` alive for the process lifetime.
- **P5-B3** makes `MediaViewModel` implement `MediaRecordSource`, so `add_to_playlist`/`export_playlist_items` take the
  real items without a wrapper.
- **P5-B2** passes `RecentContext::MAX_RECENT_ITEMS` (100) to `upsert_recent_entry`/`load_recent_entries`; the DB layer
  has no default of its own (the trait method takes the cap).
- **P4-B6** adds `QueueService::parse_queue`; **P7-B5** wires `ImportPlaylistItemsAsync` over it (or over
  `M3uPlaylistMediaSource::expand` directly).
- **P4/P7** owns the position-validity policy in `SeekBarViewModel`: throttle (3 s), minimum duration (1 min),
  near-end removal (> 5 s → `remove_position` unless `> 30 s` and `+10 s < duration`), and both settings gates.

---

## P3-B5 — Search service & index

- **Date:** 2026-12-18
- **Status:** DONE — **phase 3 complete**
- **Plan:** `plan/phase-03-persistence-settings-search.md#p3-b5---search-service--index`
- **Source map:** `Screenbox.Core/Services/{ISearchService.cs, SearchService.cs}`,
  `Models/{SearchResult.cs, SearchSuggestion.cs}`, `Enums/SearchSuggestionType.cs`,
  `ViewModels/{MainPageViewModel.cs:177–245, SearchResultPageViewModel.cs:52+}`,
  `Models/{MusicLibrary.cs, VideosLibrary.cs}`. There is **no** `SearchServiceTests.cs` upstream.

### What was done

- **`screenbox-core/src/models/library.rs`** — added the `Named` trait (`fn name(&self) -> &str`) next to `Located`
  and re-exported it from `models`. It is the same inversion: the concrete view models implement it in P5-B3, so the
  algorithm can live outside `screenbox-core` without depending on UI types.
- **`crates/screenbox-media/src/search/mod.rs`** — the algorithm as pure functions over borrowed snapshots:
  `search_local_library` (explicit slices/maps), `search_library` (the `MusicLibrary`/`VideosLibrary` shape),
  `get_suggestions`, `suggestions_for_library`, `find_ignore_case`, `get_ranking`, `rank_with_query`, and the
  prepared-query type `Query`. Constants `MAX_SUGGESTIONS_PER_CATEGORY = 6`, `MAX_TOTAL_SUGGESTIONS = 10`,
  `INDEX_WEIGHT_FACTOR = 0.1`.
- **`crates/screenbox-media/tests/search.rs`** — 30 tests derived from the branches (no upstream names exist).
- **`crates/screenbox-media/examples/search_bench.rs`** — 50k-song benchmark, ASCII and non-ASCII paths.
- **Docs:** `context/performance.md` new "P3-B5 search" subsection; `context/architecture.md` new
  "Local-library search (P3-B5) — phase 3 complete" section.

### Facts established

- **Only `Name` is searched**, for all five categories — not artist/album/genre tags and not paths.
- **`SearchLocalLibrary` has no result cap and no empty-query guard.** `search_local_library("")` matches every item
  at index 0; `MainPageViewModel.SubmitSearch` trims and checks length, and the results page does `Take(5)` per
  section itself.
- **`GetSuggestions` caps at 6 per category and 10 total**, in category order songs → videos → artists → albums →
  playlists, ranked by `index * 0.1 + average(word index)`, with a stable sort so equal ranks keep that order. No
  match produces one `None` row carrying the trimmed query; a blank query produces an empty list.
- **`GetRanking`'s `index < 0` branch returns `-1`.** Upstream returns `IndexOf`'s `-1`, `-2`, …; the port has no
  index for absence and returns `-1`. The branch is unreachable from `get_suggestions` because every candidate
  already matched, so the difference is unobservable.
- **The query-contains-space branch is exact:** when the query has a space the word-rank average is skipped and the
  plain match index is the rank.
- **`SearchSuggestionType` has no `History` member**; `Composer` and `Genre` exist but are never produced by
  `GetSuggestions`. Already pinned by a P1-B1 test.

### Decisions and deviations

- **No trait, no `DefaultSearchService`.** The functions are stateless and generic; nothing needs `dyn
  SearchService`, and `CORE_REGISTRATIONS` is a data-only checklist (`validate_core_registrations` checks names and
  categories, never that a trait exists). Adding a trait would force a non-generic signature and a wrapper.
- **`SearchResult<S, A, B, P>` kept unchanged.** Songs and videos share `S`, matching upstream's single
  `MediaViewModel`; `search_library`/`suggestions_for_library` take `MusicLibrary<S, …>` and `VideosLibrary<S>`, so
  P5-B3 passes both libraries once the entity type is one. A fifth type parameter would have touched a model P1-B1
  settled.
- **No prebuilt index.** A linear scan meets the budget (p95 7.8 ms ASCII, 10.0 ms non-ASCII at 50k songs), so
  there is no `OnceLock` index to build, invalidate on a library refresh or count against RSS. The plan allowed an
  index only with a measured before/after; the measurement says it is unnecessary.
- **`Query` folds once and prefilters.** The first implementation folded every name on a non-ASCII query and
  measured **20.5 ms p50** — over the 16 ms budget. The fix: reject all-ASCII names outright (a non-ASCII query has
  a non-ASCII char), then require the query's first character in either case spelling to occur in the name before
  collecting chars. Result: **6.7 ms p50 / 10.0 ms p95**.
- **ASCII query vs non-ASCII name still uses the byte path.** Sound because a non-ASCII byte cannot equal an ASCII
  byte, so a match can only start on a char boundary; only the byte offset is converted to a char index.
- **Case folding is Unicode lowercase, not `CurrentCultureIgnoreCase`.** Turkish dotless `ı` and `ß`/`SS` differ
  from .NET; English is identical. Same deviation as `LocationIndex` and `helpers::genre`.
- **Rank index is a char index, not a byte index.** .NET's is a UTF-16 code-unit index; both are monotone over the
  same prefix, so the *ordering* agrees, and a char index keeps "same starting character ties" true for non-ASCII
  names, which a byte index would break.
- **Album/artist tie order is `BTreeMap` key order**, not `Dictionary.Values` insertion order. Stable sort means
  only equal-rank entries can move. Documented, not "fixed" by switching to `HashMap` to imitate an unspecified
  order.

### Evidence

| Check | Result |
|---|---|
| `cargo test -p screenbox-media --test search` | **30 passed**, 0 failed |
| `cargo test --workspace` | **784 tests**, 0 failed (was 753) |
| `cargo clippy --workspace --all-targets --all-features -- -D warnings` | clean |
| `RUSTDOCFLAGS='-D warnings' cargo doc --workspace --no-deps` | clean |
| `./scripts/check-deps.sh` | OK (7 crates; media still depends only on core) |
| `cargo deny check` | advisories/bans/licenses/sources ok |
| `./scripts/ci.sh` | **CI PASSED** |
| `cargo run --release -p screenbox-media --example search_bench` | ASCII p50 5.4 ms / p95 7.8 ms; non-ASCII p50 6.7 ms / p95 10.0 ms; peak RSS 12.9 MB |

### Follow-ups

- **P5-B3** implements `Named` on `MediaViewModel`, `AlbumViewModel`, `ArtistViewModel`, `PlaylistViewModel`, and
  calls `search_library`/`suggestions_for_library` with the context snapshots.
- **P7-B6** builds the `AutoSuggestBox` + results page: trim/empty check before `search_local_library`, `Take(5)` and
  `HasMore*` per section, and the `SearchSuggestionData` type switch that replaces upstream's `object?` downcast.
- **P7-B1** wires `ISearchService` — nothing to construct, since the functions are free.

---

## P4-B1 — libvlc FFI & safe bindings

- **Date:** 2026-12-18
- **Status:** DONE — first batch of phase 4
- **Plan:** `plan/phase-04-playback-engine.md#p4-b1---libvlc-ffi--safe-bindings`
- **Source map:** `Screenbox.Core/Playback/{VlcMediaPlayer.cs, VlcPlaybackItem.cs, Vlc*TrackList.cs,
  VlcChapterList.cs, VlcDialogHandler.cs}`, `Helpers/{VlcMediaExtensions.cs, VlcArgumentHelper.cs}`,
  `Services/{PlayerService.cs, CastService.cs}`, `Helpers/RendererWatcher.cs`, `Directory.Packages.props`
  (`LibVLCSharp.UWP 3.10.2`, `LibVLC.UWP 3.0.24`). Upstream has no FFI crate: this replaces a managed binding
  library with hand-written `unsafe`.

### What was done

- **`src/abi/types.rs`** (1077 lines) — every `#[repr(C)]` type the two ABIs exchange: opaque handles, track
  descriptions (`AudioTrackInfo`, `VideoTrackInfo`, `VideoTrackInfoV4`, `SubtitleTrackInfo`, `MediaTrackData`,
  `MediaTrackV3`, `MediaTrackV4`, `ChapterDescription`, `TitleDescription`, `TrackDescription`), audio
  output/device nodes, all v3 event payload structs + `LibvlcEventUnion` + `LibvlcEvent`, `DialogCbsV3`,
  `DialogCbsV4`, `MediaPlayerCbsV4`, `RendererDiscovererCbsV4`, and the const modules `track_type`, `meta`,
  `state` (`V3_*`/`V4_*`), `parsed_status`, `slave_type`, `parse_flag`, `dialog_question`, `event`.
- **`src/abi/macros.rs`** — the `api_table!` macro: one declaration list produces the struct of plain fn pointers,
  `SYMBOLS`, and a `load()` that reports **every** missing symbol at once (a symbol's field name *is* its C name,
  so there is no second place to keep in sync).
- **`src/abi/v3.rs`** (127 symbols) / **`src/abi/v4.rs`** (115 symbols) — the two tables, each field documented
  with its C prototype and time unit. `V3_ONLY` / `V4_ONLY` constants list the symbols exclusive to each ABI.
- **`src/abi/mod.rs`** — `Backend` (`Vlc3`/`Vlc4`, with `soversion`, `label`, `time_unit`), `TimeUnit`
  (`to_micros`, `from_micros`, `to_micros_opt`), the typed `LoadError`, and the `resolve`/`missing_symbols`
  helpers the macro uses.
- **`src/loader.rs`** (587 lines) — resolution order, `libvlccore` preload, ABI probe, `VLC_PLUGIN_PATH` output, typed errors,
  `Argv` for `libvlc_new`, and the process-wide `OnceLock`.
- **`src/handle.rs`** (2128 lines) — RAII `Instance`, `Media`, `MediaPlayer`; the `PlayerEvent` enum and
  `EventHandler`; the 3.x event bridge (24 events, one `Box<EventSink>` userdata, detach-then-release in `Drop`);
  the 4.x callback table (struct + sink in a `Box<V4State>`); typed accessors for every player/audio/video/chapter
  call upstream uses; `!Send`/`!Sync` by construction (no `unsafe impl`).
- **`examples/probe.rs`** — loads a runtime, prints backend/version/paths, plays the fixture with
  `--vout=dummy --aout=dummy`, logs every event with a timestamp, requires `Opening` → `Playing` → `EndReached`,
  and supports `--cycles N` with an RSS line every ten cycles.
- **`tests/loader.rs`** — 7 tests: load + backend/table consistency, time units, symbol-count floor, `V3_ONLY` /
  `V4_ONLY` disjointness (also asserted offline), missing directory, empty directory, and probe-vs-version-string
  agreement. Each skips with a message when no runtime is present.
- **Docs:** `context/playback.md` §2a (loader protocol, full symbol availability matrix, event bridge, the two
  empirical normalisations, the deliberate gaps).

### Facts established

- **Both runtimes work end to end.** 3.0.24 and 4.0.0-dev each load, probe, resolve their full table and play the
  fixture to `EndReached`.
- **Buffering units differ: 3.x is 0–100, 4.x is 0–1.** The 3.x event is divided by 100 so `PlayerEvent::Buffering`
  is always 0.0–1.0. Upstream divides by 100 for exactly this reason (`VlcPlayer_Buffering`), which confirms the
  reading.
- **3.x has two events where 4.x has one.** `TimeChanged` and `PositionChanged` are separate in 3.x; 4.x's
  `on_position_changed(us, pos)` carries both. The 4.x callback re-emits them as the two events so consumers see one
  shape. Conflating them (my first attempt, using `time_us: -1` as a marker) would have silently changed what
  `TimeChanged` means.
- **The negative time sentinel must survive conversion.** `-1 ms` naively becomes `-1000 µs`; `to_micros_opt` maps
  any negative to `None` and the read paths preserve the raw value.
- **All 127/115 symbols verified present** against the actual exports of `libvlc.so.5.6.1` and `libvlc.so.12`, not
  just the headers.

### Decisions and deviations

- **`VideoTrackInfo` and `VideoTrackInfoV4` are separate structs.** 4.x appends `int i_multiview` after `pose`, so a
  shared struct would have misaligned every field after it. `MediaTrackData::video` in the v4 struct is documented
  as a prefix of the v4 layout.
- **The ABI probe is a symbol, never the version string.** `libvlc_media_player_event_manager` present ⇒ 3.x. A test
  cross-checks the decision against the version string as an independent signal, so a probe that matched the wrong
  runtime fails there.
- **`dlopen` the core `RTLD_NOW|RTLD_GLOBAL` and leak the handle.** Not an optimisation: `libvlc.so.5` will not
  load otherwise, and unloading libvlc while objects it created are alive is undefined. `finish()` also
  `mem::forget`s the `libvlc` handle for the same reason.
- **`VLC_PLUGIN_PATH` is never overwritten.** If the caller set it, it is reported back and left alone; only an
  unset/empty value is filled from `<dir>/vlc/plugins`.
- **`LoadError::NoRuntime { detail }`** carries every candidate's reason joined, instead of stuffing a sentence into
  a `path` field (my first version did that; it made the error message read as a fake path).
- **The libvlc log callback is deliberately not bound.** `libvlc_log_cb` takes a C `va_list`, which cannot be
  consumed soundly from Rust without `vsnprintf`; `libvlc_log_set/unset` are in the tables so P4-B4 can add it when
  the instance arguments (`--verbose`) are configured. Documented in `context/playback.md` §2a.
- **Renderer discoverer / `RendererItem` is P4-B4, not P4-B1.** The 4.x constructor needs a callback struct and the
  item needs a retain/release owner; both belong with `RendererWatcher`. The symbols are already in the tables.
- **`MediaPlayer::set_time_us` has no overflow check.** µs → ms is a division, so it cannot overflow; the checked
  helper I first added was removed as dead weight.

### Evidence

| Check | Result |
|---|---|
| `cargo test -p screenbox-vlc` (no libvlc on `PATH`) | 7 passed (skips with a message) |
| `cargo test -p screenbox-vlc` @ 3.0.24 | **7 passed** |
| `cargo test -p screenbox-vlc` @ 4.0.0-dev | **7 passed** |
| `cargo clippy -p screenbox-vlc --all-targets -- -D warnings` | clean |
| `cargo run --release --example probe` @ 3.0.24 | backend `libvlc 3.x`, version `3.0.24 Vetinari`, Opening→Playing→EndReached, exit 0 |
| `cargo run --release --example probe` @ 4.0.0-dev | backend `libvlc 4.x`, version `4.0.0-dev Otto Chriek`, Opening→Playing→EndReached, exit 0 |
| Symbol audit | 127/127 v3 symbols and 115/115 v4 symbols found in the loaded libraries |
| `probe --cycles 100 --seconds 2` @ 3.0.24 | **exit 0**, RSS 60.7 → 73.1 MB, flat from cycle 50 (+0.4 MB over cycles 50→100) |
| `probe --cycles 100 --seconds 2` @ 4.0.0-dev | **exit 0**, RSS 33.0 → 37.2 MB, flat from cycle 40 (−0.4 MB over cycles 40→100) |
| `probe --cycles 100` (full playback, first pass) @ 3.0.24 / 4.0.0-dev | cut off at 40 / 70 cycles; RSS plateaued at 72.5 / 43.3 MB — see note |

**RSS note:** the 12 s fixture makes a full playback cycle 12 s, so a 100-cycle run to `EndReached` is ~20 min per
runtime; the first pass was timed out at 40 cycles (3.x) and 70 cycles (4.x) and still flattened (3.x 62.2 → 72.5 by
cycle 40; 4.x 35.3 → 43.9 by cycle 60 then 43.3 by cycle 70). To run the gate in ~3.5 min, `--seconds 2` stops each
cycle explicitly after 2 s (exercising `stop()` as well as the drop path); both runtimes then reached 100 cycles with
exit 0 and a flat tail: 3.x is 72.7 at cycle 40 and 73.1 at cycle 100 (0.4 MB spread, growing ~0.08 MB/cycle early
then flat), 4.x is 37.6 at cycle 40 and 37.2 at cycle 100 (it actually drops). Nothing scales with cycle count after
the warm-up, which is the property the ±5 MB gate is checking. The early 3.x +12 MB is libvlc's own plugin/decoder
caches settling, not per-cycle growth.

### Follow-ups

- **P4-B2** defines the engine-neutral contracts (`MediaPlayer` trait, `PlaybackItem`, track models, buffer manager)
  in `screenbox-core`; `PlayerEvent` here is the raw libvlc-shaped event stream it maps from.
- **P4-B3** builds `VlcMediaPlayer` on top: event mapping table, volume 0–200 % scaling, delay/rate units, track and
  chapter ids, dialog protocol, and the deadlock-safe replay path (never call `stop`/`play` from a callback).
- **P4-B4** adds the libvlc log callback (needs `vsnprintf`), the instance argument table, and the renderer
  discoverer + `RendererItem` owner whose symbols are already loaded.

## P4-B2 — Engine-neutral contracts & buffer manager

**Completed:** 2026-12-18 · **Plan:** `plan/phase-04-playback-engine.md#p4-b2---engine-neutral-contracts--buffer-manager`
**Commit:** this batch's commit (see `git log`).

### What was done

Ported everything above `VlcMediaPlayer` into `screenbox-core::playback`, engine-free
(`scripts/check-deps.sh` still reports "dependency boundaries respected"; no libvlc type in the crate):

| File | Content |
|---|---|
| `crates/screenbox-core/src/playback/traits.rs` | `MediaPlayer` (`IMediaPlayer`), `PlaybackItem` (`IPlaybackItem`), `PlayerService` (`IPlayerService`), `PlaybackItemError` |
| `crates/screenbox-core/src/playback/events.rs` | `MediaPlayerEvent` (18 upstream events), `EventListenerStore`, `MediaPlayerSubscription`, `PlayerEventHandler` |
| `crates/screenbox-core/src/playback/tracks.rs` | `MediaTrackKind`, `MediaTrack`, `AudioTrack`, `VideoTrack`, `SubtitleTrack`, `full_label` (`GetFullLabel`), `SingleSelectTrackList<T>` (`SingleSelectTrackList`), `SubtitleTrackList` (`ISubtitleTrackList`), `DefaultSubtitleTrackList`, `PendingSubtitle` |
| `crates/screenbox-core/src/playback/state.rs` | `Rect` (`Windows.Foundation.Rect`, default `(0,0,1,1)`), `AudioDevice` (id/name for `DeviceInformation`) |
| `crates/screenbox-core/src/playback/buffer.rs` | `PlayQueueBufferManager<S>`, `QueueMedia`, `BufferQueueSlot`, `media_buffer_indices` (`GetMediaBufferIndices`), `DEFAULT_BUFFER_SIZE = 5` |
| `crates/screenbox-core/src/playback/dialog.rs` | `handle_error`, `handle_login_async`, `handle_question_async`, `send_dialog_request`, `DialogReply<T>`, `LoginPrompt`, `QuestionPrompt` |
| `crates/screenbox-core/src/playback/mod.rs` | module docs + re-exports (replaced the placeholder) |
| `crates/screenbox-core/src/enums/playback.rs` | `MediaPlaybackState` (5 members, `keeps_display_awake`, `is_playing_or_opening`) + re-export in `enums/mod.rs` |
| `crates/screenbox-core/src/testing/player.rs` | `TestMediaPlayer`, `TestPlaybackItem`, `TestPlayerService`, `TestMedia`, exported from `testing` |
| `crates/screenbox-core/tests/playback.rs` | 19 integration tests (see Evidence) |
| `handoff/PROTOCOL.md` | added the anti-thought-loop rule |

### Facts (with source refs)

- `IMediaPlayer.cs` declares **18** events (the handoff had said 16; the count was re-read verbatim). Every event is
  a `MediaPlayerEvent` variant; `PlaybackItemChanged` carries both handles, the other `ValueChangedEventArgs<T>` keep
  only the new value because no handler upstream reads the old one (`VlcMediaPlayer.cs:250` is the one reader).
- `IMediaPlayer.AudioDevice` getter is `get => null; // TODO` (`VlcMediaPlayer.cs:203`). Kept as `None`; setter
  `value?.Id ?? OutputDevice` then early return, then `SetOutputDevice` (`VlcMediaPlayer.cs:204-210`).
- `MediaTrack.GetFullLabel` (`MediaTrack.cs:49-62`): empty label → language; both non-empty and different →
  `"{label} ({language})"`; else label. Language normalized via `helpers::language::track_language` first.
- `VlcAudio/VlcVideoTrackList` constructor sets `SelectedIndex = 0` after loading (`VlcAudioTrackList.cs:26`,
  `VlcVideoTrackList.cs:26`); subtitles stay `-1`; `SelectedIndex` setter only raises on real change
  (`SingleSelectTrackList.cs:18-27`).
- `GetMediaBufferIndices` (`QueueService.cs:451-478`): window `[max(i-2,0), min(i+2,n-1)]`, List wrap appends
  `n-1` at the start and inserts `0` at the end, only while `indices.Count < bufferSize` (5).
- `PlayQueueBufferManager` ctor params `(playerService, queueService, logger, messenger)`. The core port needs only
  `PlayerService` + optional `MessageSender` (the queue service's one used member is the pure window function).
- Buffer failure notification (`PlayQueueBufferManager.cs:102-108`): `NotificationLevel.Error`,
  `NotificationKind.MediaLoadFailed`, **message only** = `$"{media.Location}{Environment.NewLine}{e.Message}"`, no
  title. `
` is the port's line separator.
- `PlayQueueBufferManager.Dispose` sets `_isDisposed` then `Clear`; `Clear()` itself does not check `_isDisposed`.
- `VlcDialogHandler.SendDialogRequestAsync`: token check (1) before send; (2) `!HasReceivedResponse` → dismiss;
  (3) `catch (OperationCanceledException) { return; }`; (4) any other exception → log warning, dismiss only if token
  live; (5) token check after the reply before `onResponse`. Login `Some` → `PostLogin(username, password, store)`,
  `None` → dismiss. Question `Primary` → `PostAction(1)`, `Secondary` → `PostAction(2)`, default → dismiss.
- `VlcDialogHandlerTests` are 6: `HandleError_SendsErrorNotificationMessage`,
  `HandleLoginAsync_PostsCredentials_WhenRecipientRepliesWithCredentials`,
  `HandleLoginAsync_DismissesDialog_WhenNoRecipientRegistered`,
  `HandleLoginAsync_DismissesDialog_WhenRecipientThrows`,
  `HandleQuestionAsync_PostsPrimaryAndSecondaryActions`,
  `HandleQuestionAsync_DoesNotDismiss_WhenCancelled`.
- `TestMediaPlayer` defaults: `CanPause`/`CanSeek` true, state `None`, rate `1.0`, volume `1.0`, `Play()`→Playing,
  `Pause()`→Paused; `TestPlayerService` throws `NotImplementedException` for `Initialize`/`CreatePlaybackItem`.

### Deviations / decisions

- **`MediaPlayer` is `!Send`/`!Sync`.** The libvlc handle is thread-affine; requiring `Send + Sync` would force the
  test double to be thread-safe for no caller. `PlaybackItem` is `Send + Sync` because the buffer manager caches
  items and the UI reads them from another thread. Documented in `playback::traits` and `context/playback.md` §2b.
- **`PlaybackItem` and `MediaPlayer` methods take `&self`.** Interior mutability is the backend's job; the trait
  stays object-safe (`Arc<dyn PlaybackItem>`, `&dyn MediaPlayer`), and `TestMediaPlayer` guards its state with a
  `Mutex`.
- **`DeviceInformation` → `AudioDevice { id, name }`; `Rect` → `Rect { x, y, width, height }`.**
- **Dialog failures are modelled explicitly.** `ReplySlot` carries only a value; the wait failure/cancel outcomes are
  supplied by the `wait` closure as `DialogReply<T> { Answered(T), Unclaimed, Failed, Cancelled }`.
  `handle_login_async`/`handle_question_async` take `LoginPrompt`/`QuestionPrompt` structs to stay under clippy's
  7-argument limit. `TryDismiss` disappears because Rust callbacks cannot throw.
- **`DisplayProgress`/`UpdateProgress` are not ported** (intentional no-ops upstream); `Attach(LibVLC)` is P4-B3.
- **`PlayQueueBufferManager` needs no `IQueueService`**: its only used method is the pure window function, which is
  the `media_buffer_indices` free function instead of being injected; `P4-B6`'s queue service must call it.
- **`TestPlayerService` fails by default** (upstream throws) and can be given a factory via `with_factory` /
  `creating_test_items`; it counts creations and records options, covering the `MockPlayerService` of the buffer
  tests.
- **Sharing `SingleSelectTrackList`**: `&self` with a `Mutex`, listeners run after the lock is released. The base
  `refresh()` is a no-op (`SingleSelectTrackList.cs:37`).
- **`MediaPlaybackState`** added with `csharp_enum!`: `None=0, Opening=1, Buffering=2, Playing=3, Paused=4`.
- Anti-thought-loop rule added to `handoff/PROTOCOL.md` (stop reading after two passes; resolve open questions as
  written decisions; code in dependency order; compiler/tests from the first error).

### Evidence

| Check | Result |
|---|---|
| `cargo test -p screenbox-core --lib` | **336 passed** (incl. 26 new playback/events/tracks/state/dialog/testing unit tests) |
| `cargo test -p screenbox-core --test playback` | **19 passed, 0 failed** |
| `cargo test --workspace` | **849 passed, 0 failed** |
| `cargo clippy --workspace --all-targets --all-features -- -D warnings` | clean |
| `RUSTDOCFLAGS='-D warnings' cargo doc --workspace --no-deps` | clean |
| `./scripts/check-deps.sh` | OK — 7 crates, 32 forbidden edges, 3 single-owner rules |
| `cargo deny check` | advisories ok, bans ok, licenses ok, sources ok |
| `./scripts/ci.sh` | **CI PASSED** |

### Follow-ups

- **P4-B3** implements `MediaPlayer`/`PlaybackItem`/`PlayerService`/`SubtitleTrackList` in `screenbox-vlc`
  (`VlcMediaPlayer`, items, track lists, chapters) and maps `PlayerEvent` → `MediaPlayerEvent`; calls the dialog
  helpers from its libvlc callbacks (on the player's owning thread); adds `Attach`/dialog callbacks.
- **P4-B6** must call `playback::media_buffer_indices` instead of re-deriving the window rule.
- **P4-B4** implements `PlaybackMetadataService`/`PlaybackMetadataItem` over the blanket impl and adds the libvlc
  log callback deferred from P4-B1.

---

## P4-B3 — VlcMediaPlayer, items, tracks & dialogs

**Completed:** 2026-12-18 · **Plan:** `plan/phase-04-playback-engine.md#p4-b3---vlcmediaplayer-items-tracks--dialogs`
**Commit:** this batch's commit (see `git log`).

### What was done

The libvlc side of the playback surface: `screenbox-vlc` now implements every engine-neutral trait P4-B2 defined, and
`handle.rs` grew the wrappers those need. No libvlc type left the crate.

| File | Lines | Content |
|---|---|---|
| `crates/screenbox-vlc/src/player/vlc_player.rs` | 1059 | `VlcMediaPlayer` (`MediaPlayer`), event bridge, item handlers, dialog attach |
| `crates/screenbox-vlc/src/player/item.rs` | 249 | `VlcPlaybackItem` (`PlaybackItem`), `from_any`, `refresh_tracks`, `expand_sub_items` |
| `crates/screenbox-vlc/src/player/tracks.rs` | 389 | `audio_tracks`/`video_tracks`/`subtitle_tracks` mappers, `VlcSubtitleTrackList` |
| `crates/screenbox-vlc/src/player/chapters.rs` | 217 | `ChapterList` (leaked `'static` slices), `load_into`, unit normalisation |
| `crates/screenbox-vlc/src/player/dialogs.rs` | 574 | `DialogRequest`/`DialogResponder`/`DialogSink`/`DialogRegistration` |
| `crates/screenbox-vlc/src/player/vlc_media.rs` | 134 | parse/poll helpers, `file_mrl`, `is_parsed` |
| `crates/screenbox-vlc/src/player/mod.rs` | 30 | module docs + re-exports |
| `crates/screenbox-vlc/src/handle.rs` | 2935 | +807: chapter/title descriptions, media & player track lists, audio devices, dialogs, `wait_for_stopped`, 4.x callbacks |
| `crates/screenbox-vlc/tests/player.rs` | 783 | 21 gated integration tests, run against both runtimes |

### Facts established (verified on both runtimes)

**Track ids are numeric in 3.x and opaque strings in 4.x.** 3.x `libvlc_media_track_t.i_id` is an `int` and
`set_track`/`set_spu` take it; 4.x `libvlc_media_track_t.psz_id` is `"video/1"`, `"audio/2"`, `"spu/4"` and selection
goes through `libvlc_media_player_select_track(mp, type, id)` with that string. The port therefore carries track ids as
`String` end to end — `PlayerEvent::{EsAdded,EsDeleted,EsSelected}.id`, `SubtitleTrackList::notify_track_added`,
`VlcSubtitleTrackList::{select_vlc_spu,delay_spu}` and `handle::MediaPlayer::{set_audio_track,set_video_track,set_spu}`
— and `parse_v3_track_id` converts back to `i32` (`-1` for "off"/unparseable) on the 3.x path only.

**4.x reports capability changes, not seekable/pausable events.** `on_capabilities_changed(opaque, old, new)` carries a
bitmask (`seek = 0x01`, `pause = 0x02`, `change_rate = 0x04`, `rewind = 0x08`); the callback re-emits `SeekableChanged`
and `PausableChanged` from the changed bits so the shared event table keeps one shape. Track additions/removals come
from `on_track_list_changed(opaque, action, type, id)` (`libvlc_list_action_added = 0`, `removed = 1`, `updated = 2`;
`updated` is ignored — the description changed, not the set), selections from
`on_track_selection_changed(opaque, type, unselected_id, selected_id)` (a NULL selection becomes `"-1"`), and chapters
from `on_chapter_selection_changed(opaque, title, title_idx, chapter, chapter_idx)`. Without these four the 4.x bridge
was silently event-blind: `ChapterChanged` never fired and `ESAdded` never arrived for an external subtitle.

**4.x `stop` is asynchronous and teardown must wait for it.** `libvlc_media_player_stop_async` only schedules the stop;
libvlc's own header says to wait for the `libvlc_Stopped` state. Releasing the player before that tears libvlc's
decoder threads down underneath themselves — observed as an intermittent `SIGSEGV` in `vlc_mutex_lock` inside
`libfaad`/`libsoxr` *after* the test had already passed, roughly one run in eight. `handle::MediaPlayer::wait_for_stopped`
polls the state for up to 5 s (no-op on 3.x, whose `stop` is synchronous) and `VlcMediaPlayer::{close,set_playback_item}`
call it. After the fix: **0 crashes in 30 runs**, previously 1 in 8.

**A selection reported by libvlc must not be echoed back to libvlc.** `EsSelected` updates the track list, whose
selection listener calls `set_spu`/`set_audio_track`, which would run a libvlc call on libvlc's own callback thread —
ADR-0003's hazard, and the other candidate for the crash. `VlcMediaPlayer` records the index libvlc just reported in
`engine_selected: Mutex<Option<i32>>` (cleared by an RAII guard, so an unwind cannot leave it set) and the subtitle
listener skips exactly that index. It stores the *index*, not a flag, so a user selection racing the callback still
reaches libvlc.

**Delay units are milliseconds on the public API.** `µs/1000.0` on the getter, `(ms * 1000.0)` rounded on the setter,
`EPSILON = 0.0001` so a no-op set raises nothing. Upstream's `double` properties are seconds; milliseconds are what
libvlc actually stores, so a round trip cannot drift. The P4-B2 docs said seconds and are corrected.

**Runtime differences the tests now accept rather than fight:**

| Behaviour | 3.0.24 | 4.0.0-dev |
|---|---|---|
| matroska demuxer | absent → `libavformat` plays the file | present |
| chapter names | `psz_name` is `None` | `" Chapter One"` (leading space kept, as upstream does) |
| `next_chapter` on the mkv | seeks, then the stream drops to `Stopped` | works |
| `--aout=dummy` | volume stays 0, `set_volume`/`set_muted` swallowed | volume `-1` |
| `SeekableChanged` | never delivered for the fixture | capability bit, not the event |
| external subtitle via `add_subtitle` | `ESAdded` arrives, id rewritten from `"-1"` | no `ESAdded`; stays pending |
| audio track labels | `["eng (English)", "fra"]` | `["English stereo (English)", "French stereo (fra)"]` |
| video track id | `"0"` | `"video/1"` |
| subtitle selection after load | `-1` | `0` (libvlc picks the first) |

The tests assert the *contract* in each case (label names the language one way or the other, selection is in range,
id is non-empty) instead of pinning one runtime's spelling.

**`fre` is not mapped to French by the core's language table** (`helpers::language` maps `fre`, `spa` → "Spanish;
Castilian", not `fra`), matching the .NET culture table upstream uses. The label therefore keeps the raw `fra` tag;
that is upstream behaviour, not a port bug.

### Decisions and deviations

- **Handles are `Send + Sync`** via documented `unsafe impl` on `Instance`/`Media`/`MediaPlayer`, and `Instance::new`
  returns `Arc<Instance>`. libvlc documents its objects as refcounted and callable from any thread; the only rule that
  matters stays a documented one ("never Stop/Play from a callback", ADR-0003). This supersedes P4-B1's `!Send` contract.
- **`ChapterList` leaks one `Box<[ChapterCue]>` per load.** The committed core trait returns `&[ChapterCue]`, which
  cannot come out of a lock; a load leaks a box and swaps the pointer, so `chapters()` hands out a `'static` slice. It
  is bounded (a handful of loads per item) and documented at the leak site. The alternative — `unsafe` slice borrows
  behind a lock — is unsound, and changing the committed trait is out of scope.
- **Track lists are plain `SingleSelectTrackList<T>` fields** refreshed on parse and on `Playing`, replacing upstream's
  `ParsedChanged` subscription. Audio/video start at index 0, subtitles at whatever libvlc reports.
- **`VlcSubtitleTrackList` wraps the core `DefaultSubtitleTrackList`** and adds only what libvlc needs: a `delay_spu`
  slot (now `Option<String>`) and a `Weak<VlcMediaPlayer>` for `spu_count`.
- **Dialogs are non-blocking by construction.** The C callback builds a `DialogRequest` (owned, `Send`), hands it to a
  `DialogSink`, and returns; the sink's thread runs the core `handle_login_async`/`handle_question_async` and replies
  through `DialogResponder` (idempotent via `AtomicBool`). `DialogRegistration` owns the callback struct and unregisters
  on drop.
- **`player.rs` → `vlc_player.rs`** to satisfy clippy's `module_inception` under `player/mod.rs`.
- **`AddSubtitle` uses a `file://` MRL**, not `winrt://` (no FutureAccessList on Linux).

### Evidence

| Check | Result |
|---|---|
| `cargo test -p screenbox-vlc --lib` | **31 passed, 0 failed** |
| `cargo test -p screenbox-core --lib` | 336 passed, 0 failed |
| `SCREENBOX_LIBVLC_DIR=…/vlc3 … --test player --test-threads=1` | **21 passed, 0 failed** (14.9 s) |
| `SCREENBOX_LIBVLC_DIR=…/cone-player … --test player --test-threads=1` | **21 passed, 0 failed** (24.5 s) |
| teardown crash loop, 4.x | **0/30** (was 1/8 before `wait_for_stopped`) |
| `cargo clippy --workspace --all-targets --all-features -- -D warnings` | clean |
| `RUSTDOCFLAGS='-D warnings' cargo doc --workspace --no-deps` | clean |
| `./scripts/check-deps.sh` | dependency boundaries respected |
| `cargo deny check` | advisories ok, bans ok, licenses ok, sources ok |
| `./scripts/ci.sh` | **CI PASSED** |

### Follow-ups

- **P4-B4** implements `PlayerService::initialize` (instance args, `--verbose`), `PlaybackMetadataService` over the
  blanket `PlaybackMetadataItem` impl, the libvlc log callback deferred from P4-B1, and the renderer discoverer.
- **P4-B5** owns frame stepping and snapshots with a real vout; `--vout=dummy` is what the gated tests run under.
- **P4-B6** calls `playback::media_buffer_indices`; the player's `EndReached` → replay path already spawns a thread
  (ADR-0003) rather than stopping/playing from the callback.
- **P7** wires the real `DialogSink` to the UI thread; `InlineDialogSink`-style doubles live in the tests today.
- The 3.x bundle has **no matroska demuxer**; chapter navigation and chapter names behave differently there. Recorded
  above so the next batch does not mistake it for a port bug.


---

## P4-B4 — PlayerService, metadata, renderer discovery & controls

**Completed:** 2026-12-18 · **Plan:** `plan/phase-04-playback-engine.md#p4-b4---playerservice-metadata-renderer-discovery--controls`
**Commit:** this batch's commit (see `git log`).

### What was done

The libvlc service layer above the P4-B3 bridge: `PlayerService` (instance arguments, player/item creation and
teardown), `VlcMetadataService` (parse flow + `GetMediaInfo` mapping), `PlaybackControlService` (next/previous
decisions over queue sessions), renderer discovery (`RendererWatcher`/`CastService`) and audio-device helpers.

| File | Lines | Content |
|---|---|---|
| `crates/screenbox-core/src/playback_control.rs` | 553 | `PlaybackControlService` (`can_next`/`can_previous`/`get_next`/`get_previous`/`handle_media_ended`), `NeighboringQueueParser`, 11 unit tests |
| `crates/screenbox-core/src/playback/traits.rs` | 321 | `MediaPlayer::as_any`; `PlayerService::initialize -> Option<Arc<dyn MediaPlayer>>`; `dispose_player(Arc<dyn MediaPlayer>)` |
| `crates/screenbox-core/src/services/files.rs` | — | extracted `next_supported_file`/`previous_supported_file` used by the control service |
| `crates/screenbox-core/src/testing/player.rs` | — | `TestMediaPlayer::as_any`, `TestPlayerService` signature updates |
| `crates/screenbox-vlc/src/services/player.rs` | 205 | `PlayerService`, `instance_arguments`; 3 unit tests |
| `crates/screenbox-vlc/src/services/metadata.rs` | ~740 | `VlcMetadataService`, `MetaSource` + `Media` impl, `build_media_info`, title/track/year parsers; 9 unit tests |
| `crates/screenbox-vlc/src/services/renderer.rs` | 440 | `Renderer` + `snapshot()`, `RendererWatcher`, `RendererSubscription`, `CastService`; 1 unit test |
| `crates/screenbox-vlc/src/services/audio_device.rs` | 102 | `output_devices`, `output_device`, `set_output_device` |
| `crates/screenbox-vlc/src/services/mod.rs` | 23 | module docs + re-exports |
| `crates/screenbox-vlc/src/handle.rs` | 3640 | `VlcTrackInfo::{bitrate,width,height}`, `MediaPlayer::set_renderer`, renderer item/discoverer wrappers, discoverer descriptions + v4 cbs, 3 unit tests |
| `crates/screenbox-vlc/src/abi/{types,v3,v4}.rs` | — | `LibvlcRdDescription`; `libvlc_renderer_discoverer_list_get`/`_list_release` in both tables |
| `crates/screenbox-vlc/src/player/{vlc_player,tracks}.rs` | — | `MediaPlayer::as_any`; `VlcTrackInfo` literals use `..Default::default()` |
| `crates/screenbox-vlc/tests/services.rs` | 262 | 6 gated service tests (run on both runtimes) |

`context/playback.md` §2d carries the durable reference: the libvlc arguments table, metadata source/mapping rules,
renderer discoverer status, and the audio-device API.

### Facts established (verified on both runtimes)

**LibVLC arguments.** Upstream `PlayerService.InitializeLibVlc` passes `--verbose=3` (DEBUG) / `--verbose=0`
(Release), `--aout=winstore`, `--no-osd`, optional WinUI `--d3d11-upscale-mode`, then `swapChainOptions`;
`--sout-chromecast-conversion-quality=0` is commented out and `--no-video-title-show` is **not** passed. The port
keeps `--verbose` (`cfg!(debug_assertions)`) and `--no-osd`, drops `--aout=winstore` (WinRT-only; libvlc
auto-selects PulseAudio/PipeWire/ALSA) and `--d3d11-upscale-mode` (D3D11-only; P4-B5 passes Linux vout options
through `swap_chain_options`), and appends `swap_chain_options` verbatim. No `libvlc_log_set` bridge is installed:
the callback receives a `va_list` and stable Rust cannot format one (`vsnprintf`); libvlc prints to stderr at the
configured level. Failure to load libvlc/create the instance/player logs via `tracing::error!` and returns `None`.

**Metadata mapping** (`VlcMediaExtensions.GetMediaInfo`): video track present → `Video`, else parsed/playing/with
tracks → `Music`, else `Unknown`; width/height from the first video track with width > 0; first non-zero bitrate
per kind; duration in µs when positive. `MusicInfo` = title/artist/album/album artist/genre/track number/year/
duration/audio bitrate (composers empty); `VideoInfo` = title/`Description` subtitle/year/duration/width/height/
video bitrate/show name/season/episode (producers/writers empty). Artwork kept only for absolute non-`file:` URIs.
`NormalizeTitle` empty result for blank/whitespace, GUID-shaped (`SessionId::from_str`), or equal to the
percent-decoded last MRL segment. `ParseTrackNumber` takes the part before `/`; `ParseYear` is integer, then
4-char prefix, then `DateTimeOffset::from_str` (offset-required; naive dates keep the 4-char value upstream's
`TryParse` would use). `VlcMetadataService` parses only when needed with a 10 s cancellation-aware wait; cancelled →
`None`; unparsed + not playing + no tracks → `None`; non-VLC item → `None`.

**Renderer discovery on Linux.** VLC 3.0.24 lists **0** discoverer modules (`start()` → `false`, no renderers);
VLC 4.0.0-dev lists **4** (`upnp_renderer` ×2, `avahi_renderer` ×2; `start()` → `true`, async UPnP/Avahi discovery).
3.x uses the event manager (`ITEM_ADDED 0x502`, `ITEM_DELETED 0x503`), 4.x `RendererDiscovererCbsV4`; items are
retained via `libvlc_renderer_item_hold` (3.x)/`_retain` (4.x) and released on drop; capability flags `CAN_AUDIO
0x0001`, `CAN_VIDEO 0x0002`; `libvlc_media_player_set_renderer` returns 0 on success. `RendererWatcher::stop` clears
the list and marks renderers unavailable without lost events.

**Audio devices on both runtimes.** `libvlc_audio_output_device_enum` + `_list_release` work on both. 3.0.24 lists
ALSA/PipeWire devices (`null`, `pipewire`, `default`, `sysdefault:CARD=PCH`, …); 4.0.0-dev lists 2 (`"52"`
"Built-in Audio Analog Stereo", `"6798"` "Serpantinum"). The core `MediaPlayer::audio_device()` getter stays `None`
(upstream TODO); `set_output_device(None)` resolves the current id and is a no-op when none is known.

### Decisions and deviations

- **`Arc<dyn MediaPlayer>`** replaces `Box` for `PlayerService::initialize`/`dispose_player`; `MediaPlayer::as_any`
  added for upstream's `player is VlcMediaPlayer` checks (`create_playback_item`, `CastService`).
- **No libvlc log bridge** (D4) and **no dialog attach in `PlayerService::initialize`** (D6/P7 ownership): dialogs
  need the app's `DialogSink` (UI-thread marshal, P7); `DialogRegistration` is the bridge the app calls.
- **`UpdateMediaOptionsMessage` is P4-B6's** (`PlayQueueCoordinator` upstream): options are applied at
  `create_playback_item` time with `media.add_option`; changing options replaces the media descriptor without
  stopping playback. Publishing the player into `PlayerContext` is likewise P4-B6.
- **`VlcPlaybackItem` gets `None` as its `MediaSourceFactory`** (playlist expansion returns empty until P4-B6
  wires `QueueService`); upstream passes `_mediaSourceFactory`.
- **`RendererWatcher` keeps the first discoverer that starts** (from `renderer_discoverer_list_get`), rather than
  LibVLCSharp's implicit single discoverer; a started watcher's `start()` returns `true` without a second discoverer.
- **`services::renderer::Renderer`** wraps the held item with cached fields + `AtomicBool` availability and
  `snapshot()` to the core model; `CastService::set_active_renderer` clears when the renderer is unavailable/disposed.
- **`VlcMetadataService` unsupported item → `None`** (upstream throws `NotSupportedException`; documented on the
  core trait), **naive dates keep the 4-char year**, and **GUID/percent-decode checks are local** (core helpers are
  crate-private). `VlcTrackInfo` gained `bitrate`/`width`/`height`.
- **`PlaybackControlService` neighbor path** takes a `NeighboringQueueParser<S>` trait (the caller/file resolver
  supplies the `MediaFile` because `QueueSlot` has no source accessor and `QueueService` is P4-B6).

### Evidence

| Check | Result |
|---|---|
| `cargo test -p screenbox-core --lib` | **347 passed, 0 failed** (+11 playback control tests) |
| `cargo test -p screenbox-vlc --lib` | **48 passed, 0 failed** (+17 service/handle tests) |
| `cargo test --workspace` | **935 passed, 0 failed** (3 ignored doc tests) |
| VLC 3.0.24 gated (`--features libvlc-tests -- --test-threads=1`) | **48 unit + 7 loader + 21 player + 6 services**, 0 failed |
| VLC 4.0.0-dev gated (`--features libvlc-tests -- --test-threads=1`) | **48 unit + 7 loader + 21 player + 6 services**, 0 failed |
| `cargo clippy --workspace --all-targets --all-features -- -D warnings` | clean |
| `RUSTDOCFLAGS='-D warnings' cargo doc --workspace --no-deps` | clean |
| `./scripts/check-deps.sh` | dependency boundaries respected |
| `cargo deny check` | advisories ok, bans ok, licenses ok, sources ok |
| `./scripts/ci.sh` | **CI PASSED** |

### Follow-ups

- **P4-B5**: video/audio output bridge selection & benchmark (vmem vs native window), wgpu video widget, audio
  integration/display inhibitor. `--vout=dummy` is what the gated tests run under; snapshot/frame stepping need the
  real vout.
- **P4-B6**: `PlayQueueCoordinator` (receives `UpdateMediaOptionsMessage`, publishes the player into
  `PlayerContext`, wires `MediaSourceFactory` for playlist expansion, uses `PlaybackControlService` + buffer
  indices).
- **P7**: attach the real `DialogSink` to the UI thread; **P8-B4**: full network cast verification.
- VLC 3.0.24 has no renderer discovery modules and no matroska demuxer; those are runtime packaging facts recorded
  in `context/playback.md`, not port bugs.
## P4-B5 — Video/audio output bridge & display integration

**Completed:** 2026-12-19 · **Plan:** `plan/phase-04-playback-engine.md#p4-b5---videoaudio-output-bridge--display-integration`
**Commit:** this batch's commit (see `git log`).

### What was done

The video output bridge, UI video surface, audio integration and screen-saver inhibitor: `vmem` (libvlc
write-back callbacks into a reusable three-slot picture ring → wgpu texture → egui image) is the primary bridge;
native `xwindow` output is implemented as the X11 fallback/benchmark baseline. `render_bench` measures both
bridges and captures screenshots.

| File | Lines | Content |
|---|---|---|
| `crates/screenbox-vlc/src/output/mod.rs` | 19 | module contract + re-exports |
| `crates/screenbox-vlc/src/output/vmem.rs` | 890 | `VmemOutput`/`VmemFormat`/`VmemStats`, 3-slot ring, format negotiation (`BGRA`), zero-allocation path; 9 unit tests |
| `crates/screenbox-vlc/src/output/xwindow.rs` | 85 | `XWindowOutput::attach/current/detach`, `detach_xwindow`, validation; 1 unit test |
| `crates/screenbox-vlc/src/handle.rs` | +126 | vmem keepalive + callback setters, `set_xwindow`/`xwindow`, `video_size()`, track-info updates |
| `crates/screenbox-vlc/src/abi/{types,v3,v4}.rs` | +79 | shared video callback typedefs; `libvlc_video_set_callbacks`, `libvlc_video_set_format_callbacks`, `libvlc_media_player_set_xwindow`/`_get_xwindow` in both tables |
| `crates/screenbox-vlc/src/lib.rs` | +62 | thread-local counting allocator for the zero-allocation unit test |
| `crates/screenbox-ui/src/video.rs` | 1057 | `VideoFit`/`VideoRotation`/`VideoCrop`/`VideoLayout`, layout + extent/scale math, `VideoPixelFormat`, `VideoTexture`, `VideoSurface`; 15 unit tests |
| `crates/screenbox-vlc/src/player/vlc_player.rs` | +33 | normalized volume (1.0 = 100%, boost 2.0 = 200%) ↔ libvlc integer gain; video size from track info; unit tests |
| `crates/screenbox-vlc/src/services/audio_device.rs` | +195 | `AudioDeviceSnapshot`, `AudioDeviceDelta`, `AudioDeviceWatcher`, `resolve_current_device`; 4 unit tests |
| `crates/screenbox-app/src/platform/screen_saver.rs` | 537 | `DisplayRequestTracker` D-Bus inhibitor (freedesktop → GNOME fallback, refcounted, error-swallowing); 4 mock-D-Bus tests |
| `crates/screenbox-app/examples/render_bench.rs` | 994 | vmem + xwindow benchmark/screenshot harness; JSON + `SBX_E2E bench` marker |
| `crates/screenbox-vlc/tests/output.rs` | 701 | 5 gated bridge/audio/lifecycle/xwindow tests |

`context/playback.md` §2e carries the durable reference: bridge choice, `BGRA` format + padded-buffer crop, pause
redraw semantics, ring protocol, audio mapping/watcher and inhibitor backend probe order.

### Facts established (verified on both runtimes)

- **Chroma:** VLC 3 maps `RV32` to packed `B,G,R,X`, but VLC 4 aliases `RV32` to its `XRGB` codec
  (`X,R,G,B`, solid-red probe read `[255,252,0,0]`). Negotiating `BGRA` yields `B,G,R,X` on both VLC 3.0.24
  and 4.0.0-dev (solid-red gated test passes on both), matching wgpu `Bgra8Unorm`. `CHROMA_BGRA`,
  `VmemFormat::is_bgra()` and `VideoPixelFormat::from_chroma(BGRA)` are canonical.
- **Padding:** libvlc passes decoder-aligned buffer dimensions to the format callback (VLC 3.0.24: 320x240 →
  320x258, 64x64 → 64x66, 1280x720 → 1280x738, 1920x1080 → 1920x1090). The visible picture stays 1:1 in the
  top-left; padding is at bottom/right. `VmemFormat` records buffer geometry and the UI derives the visible crop
  from track info (`natural_video_width/height`); `render_bench` performs the same crop.
- **Pause (VLC 3):** vmem lock/unlock/display callbacks continue during pause (libvlc periodically redraws the
  held picture); counters/sequence may advance while state is `Paused`. Test asserts paused state + format, not
  frozen counters.
- **Snapshot:** `video_take_snapshot` works with vmem active on both runtimes (PNG produced).
- **xwindow runtime:** VLC 3.0.24 dev bundle lacks XCB/X11 video-output plugins (`fb/dummy/vmem/yuv` only;
  xwindow playback logs `video output creation failed`), while VLC 4.0.0-dev creates the native output in the X11
  window and logs window close on detach. The API attach/detach test passes on both.
- **Lifecycle:** 100 open/close cycles leak check (`tests/output.rs`) passes; descriptor and RSS growth stay
  within guard bounds on both runtimes.
- **Volume/audio:** normalized volume up to 2.0 maps to libvlc gain 200; negative gain (no audio output) is left
  alone; `AudioDeviceWatcher` polls snapshot/delta (no per-frame cost); device selection verified on both
  runtimes.
- **Inhibitor:** mock `dbus-daemon` tests verify refcount 0→1 Inhibit / 1→0 UnInhibit, cookie reuse, GNOME
  fallback, freedesktop preference and no-bus behaviour.

### Decisions and deviations

- **Option A (`vmem`) chosen as primary**, Option B (`xwindow`) kept as X11 fallback/benchmark baseline: only a
  wgpu texture composites inside the egui shell under Wayland and X11 with fit/rotation/crop/fullscreen in one
  path; xwindow cannot embed into egui/Wayland and needs an X11 vout plugin in the libvlc runtime.
- **Negotiate `BGRA`, not `RV32`** (reason: new VLC 4 runtime evidence; `RV32` is XRGB there). Same packed
  32-bit cost on VLC 3.
- **Crop padded buffers via track info** rather than forcing buffer dimensions in the format callback: the
  callback cannot know the visible size, and libvlc offers aligned storage; UI crops top-left visible region.
- **Pause redraw is allowed**: do not freeze the UI texture on pause state; keep displaying the held texture and
  consume refreshed frames if published.
- **`VideoPixelFormat` uses `Bgra8Unorm`/`Rgba8Unorm` (non-sRGB)** because egui's renderer samples user
  textures as gamma-space colours.
- **`DisplayRequestTracker` is delivered with tests but not yet wired to the player page** (P7-B10 owns the
  play/pause/stop/drop lifecycle in the UI; P4-B5 plan lists it as `screenbox-app::platform::screen_saver`). Calls
  are synchronous `zbus` blocking calls on the control path; errors are logged/swallowed.
- **`AudioDeviceWatcher` is polling-based** (Linux/libvlc has no `DefaultAudioRenderDeviceChanged` equivalent);
  libvlc's `MediaPlayerAudioDevice` event remains mapped to `PlayerEvent::AudioDeviceChanged`.
- **`--aout=dummy` in bench/tests**: libvlc 3.0.24's dummy audio pins volume at 0 (known runtime quirk); volume
  mapping unit tests cover the arithmetic and runtime tests cover selection/watcher.

### Evidence

- `cargo fmt --all -- --check` — clean.
- `cargo clippy --workspace --all-targets --all-features -- -D warnings` — clean (33 lint classes fixed during the
  batch: `manual_saturating_arithmetic`, `collapsible_if`/`collapsible_match` in the ring, bench and inhibitor,
  `bool_assert_comparison`, plus `dead_code` for the not-yet-wired `DisplayRequestTracker` and the
  `unused_dependencies` note for `screenbox-app`'s `screenbox-ui`/`screenbox-vlc` edges, which only the
  `render_bench` example and the future shell use).
- `cargo test --offline --workspace` — **974 passed, 0 failed, 3 ignored** across 33 test binaries. Includes the new
  `screenbox-ui::video` (15), `screenbox-vlc::output` (10), `screenbox-vlc::services::audio_device` (4),
  `screenbox-app::platform::screen_saver` (4 mock-D-Bus) and `screenbox-vlc::player` volume-mapping tests.
- Gated libvlc suites (`--features libvlc-tests --test output -- --test-threads=1`, `DISPLAY=:5`):
  **5/5 passed on VLC 3.0.24** (`$HOME/.local/share/screenbox-rs/dev/vlc3/root/usr/lib`, 16.0 s) and **5/5 on Cone
  VLC 4.0.0-dev** (`$HOME/.local/share/cone-player/usr/lib`, 8.1 s): vmem frames + snapshot + seek + pause, solid-red
  BGRA byte check, audio selection/volume/watch, 100 open/close cycles, xwindow attach/detach.
- 100 open/close leak gate (`--nocapture`): fds `4 -> 4` on both runtimes; RSS 69.8 → 67.9 MB (Cone VLC 4) and
  100.3 → 120.6 MB (VLC 3, +20 MB inside the 64 MB guard, the same libvlc decoder-pool growth seen in P4-B1).
- `scripts/check-deps.sh` — OK, 7 crates / 32 forbidden edges / 3 single-owner rules respected.
- `cargo deny check` — advisories, bans, licenses and sources all ok.
- `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --workspace` — clean.
- `./scripts/ci.sh` — PASSED (fmt, clippy, dependency boundaries, workspace tests, release check, harness self-check,
  harness unit tests, generated artefacts, cargo deny, rustdoc, release build).
- Benchmarks (`render_bench`, release, 10 s per clip): vmem on VLC 3 and VLC 4 at 720p30/1080p30/1080p60/2160p30, plus
  the xwindow baseline on both runtimes. Table and interpretation in `context/performance.md` § "P4-B5 video output
  bridge benchmark".
- Screenshots: 8 cases (fit, letterbox, rotation, crop, seek/pause, resize, fullscreen, xwindow) under the git-ignored
  `tests/e2e/out/p4b5/`, each inspected for colour order, padding and geometry.

### Follow-ups

- **P4-B6**: `PlayQueueCoordinator`, `QueueService`, `PlayQueueContext` (receives `UpdateMediaOptionsMessage`,
  publishes player into context, wires `MediaSourceFactory`).
- **P7-B10**: wire `DisplayRequestTracker` into player page play/pause/stop/drop and connect `VmemOutput` +
  `VideoSurface` to the real player page with visible-size crop; P7-B13 visualizer tap still open.
- Runtime packaging facts: VLC 3.0.24 lacks matroska demuxer, renderer discoverers and X11/xcb vout plugin.

## P4-B6 — PlayQueueCoordinator, QueueService & PlayQueueContext

**Completed:** 2026-12-19 · **Plan:** `plan/phase-04-playback-engine.md#p4-b6---playqueuecoordinator-queueservice--playqueuecontext`
**Commit:** this batch's commit (see `git log`).

### What was done

The play queue core: session building, shuffle bookkeeping, the coordinator that is the single writer of
`PlayQueueContext`, per-slot identity with origin, and the transport seam MPRIS2 will implement. Phase 4 is complete.

| File | Lines | Content |
|---|---|---|
| `crates/screenbox-core/src/queue/coordinator.rs` | 2843 | `PlayQueueCoordinator<M>`, config, `DeferredPlay`, event bridge (`PlayerEventSink`/`PlayerEventQueue`/`subscribe_player_events`), `expand_sub_items_for` + `SUB_ITEM_TIMEOUT`, message wiring (`CoordinatorSubscriptions`), 58 unit tests |
| `crates/screenbox-core/src/queue/service.rs` | 741 | `QueueService<M>` (create/parse file/uri/media, collection resolve, playlist origin, neighboring merge), `shuffle`/`shuffle_with_rng`/`restore_from_shuffle`/`update_shuffle_backup`, `QueueRandom`/`DefaultQueueRandom` (seeded xorshift), `QueueMediaFactory`, `QueueSettings`/`StaticQueueSettings`, `MAX_QUEUE_SIZE` |
| `crates/screenbox-core/src/queue/transport.rs` | 178 | object-safe `MediaTransportControls`, `TransportButton`, `TransportDisplay`, `NoopTransportControls`; 2 tests |
| `crates/screenbox-core/src/queue/mod.rs` | 25 | module map + re-exports |
| `crates/screenbox-core/src/view_models/queue_item.rs` | 154 | `QueueItemViewModel<M>` slot with atomic `is_media_active`/`is_playing`; 3 tests |
| `crates/screenbox-core/src/view_models/mod.rs` | 7 | module declaration |
| `crates/screenbox-core/src/playback/buffer.rs` | +~60 | `QueueMedia::options() -> Vec<String>` and `set_options(&self, Vec<String>)` (options are shared behind `Arc`, so they are replaced in place) |
| `crates/screenbox-core/src/state/contexts.rs` | +~10 | `PlayerContext<P: ?Sized>` so the coordinator can hold `PlayerContext<dyn MediaPlayer>` |
| `crates/screenbox-core/src/testing/player.rs` | +~20 | `TestMedia` stores options in a `Mutex`; `MemorySettingsStorage` re-export used by the gate |
| `crates/screenbox-vlc/tests/queue.rs` | 598 | gated headless real-libvlc queue scenario (folder/next/prev/shuffle/repeat/remove/insert/neighbors/1000 ops) |

`context/playback.md` §2f carries the durable reference: slot identity and origin, buffer window rule, shuffle
backup rules, session-started dedupe, deadlock-safe advance, message wiring, deferred play and the transport seam.

### Facts established (verified on both runtimes)

- **Slot identity is `Arc::ptr_eq`, never media equality.** The same file queued twice is two slots with independent
  badges; every diff/eviction/buffer lookup uses the slot pointer. `apply_queue_snapshot` diffs in place under 200
  items (`sync_items_by`) and `replace_items` above that, so a large queue swap does not do O(n²) work.
- **Origin stamping order matters:** `try_parse_queue` must drop the `start` handle before `set_origin`, because
  `Arc::get_mut` requires unique ownership of the slot. Stamping a token afterwards (the recent-items path) copies
  the origin with `with_token` instead.
- **Shuffle backup rules:** a backup is stored only when shuffle turns on for a non-empty, not-yet-shuffled session;
  `restore_from_shuffle` replays it and clears it; `update_shuffle_backup` keeps it in step while items change; turning
  shuffle off without a backup drops the flag rather than inventing an order.
- **Repeat-one seeks, repeat-all wraps:** `handle_media_ended` returns a navigation result for list repeat (wrap to 0)
  and none for track repeat, where the coordinator seeks to `TimeSpan::ZERO`. `previous()` restarts the item instead of
  navigating when playback is past 5 s — verified in the gated scenario, where `previous` after 11.8 s of playback
  stayed on the same file and only navigated once the position was rewound.
- **Single-file `next` does not grow the queue:** it crosses into the neighboring file and rebuilds the session as a
  *new single-item* queue carrying the next file's own neighboring query (VLC3 run: `clip-h264-aac.mp4` →
  `clip-multitrack.mkv`, queue length stays 1). The query is dropped on manual edits.
- **`UpdateMediaOptionsMessage` evicts buffered items but not the playing one:** options are parsed to `:option`
  tokens only, unchanged lists no-op, and `clean_playback_items` keeps the current slot's playback item so a settings
  change never interrupts playback.
- **Deferred play is replayed by `drain()`**, and replacing the player drops the previous `PlayerEventQueue` first, so a
  stale `MediaEnded` cannot advance the new queue (unit-tested).
- **Gated scenario, VLC 3.0.24:** 20.1 s, RSS 96.08 MB → 96.08 MB across 1000 queue operations. **Cone VLC 4.0.0-dev:**
  30.4 s, RSS 63.0 MB → 58.3 MB. Both deadlock-free with `--vout=dummy --aout=dummy` and no X display.

### Decisions and deviations

- **Concrete slot type, not generic.** `PlayQueueCoordinator<M: QueueMedia>` over `Slot<M> = QueueItemViewModel<M>`
  (upstream's slot is fixed too). An earlier `FromMedia`/`S: BufferQueueSlot` attempt produced a trait cycle and
  dyn-compatibility errors; the concrete type removed both.
- **`QueueMedia::options` returns `Vec<String>` and gained `set_options(&self, ...)`** so option updates can mutate
  media shared behind `Arc` (upstream mutates `MediaViewModel.Options` on a shared object). `TestMedia` backs it with a
  `Mutex`.
- **Player events are bridged, not called in.** `subscribe_player_events` forwards only `MediaEnded`, `MediaFailed` and
  `PlaybackStateChanged` over `std::sync::mpsc`; `drain()` applies them on the UI thread. No dispatcher enqueue exists
  because every coordinator entry point is already UI-thread — upstream's `TryExecuteOrEnqueue` guards handlers that
  can run on libvlc threads, which this port does not have.
- **`IsPlaying` requires a current item.** A stale `Playing` notice after `clear()` must not resurrect the flag; the
  check lives in `on_playback_state_changed` and is unit-tested.
- **Transport is a trait, not D-Bus.** `MediaTransportControls` + `TransportDisplay { location, title, caption }` keeps
  `screenbox-core` free of `zbus`; `NoopTransportControls` is the app/test default and P8-B1 supplies the MPRIS2 impl.
- **`DefaultQueueRandom` is a seeded xorshift** instead of pulling in `rand`: the only requirement is a uniform index
  and a reproducible seed for tests.
- **Sub-item expansion runs off the UI thread.** `expand_sub_items_for` is a free function for the app's blocking pool
  and `apply_expanded_sub_items` applies the result; `PlaybackItem::expand_sub_items` is synchronous and may block for
  its whole 5 s `SUB_ITEM_TIMEOUT`.
- **`PlayerContext<P: ?Sized>`** so the coordinator can hold `PlayerContext<dyn MediaPlayer>` without erasing the
  context's own type.

### Evidence

- `cargo fmt --all -- --check` — clean.
- `cargo clippy --workspace --all-targets --all-features -- -D warnings` — clean (fixed `while_let_loop` in `drain`
  via a `next_player_event` helper, `collapsible_if` in `create_single_file_queue`, `ptr_arg` on `shuffle_list`,
  an unused `mut`, an unused test helper and an unused import in the gated test).
- `cargo test --offline --workspace` — **1023 passed, 0 failed, 3 ignored** across 34 test binaries, including
  `screenbox-core` queue unit tests **61** and `view_models::queue_item` **3** (up from 974 in P4-B5).
- Gated libvlc queue scenario (`--features libvlc-tests --test queue -- --test-threads=1`, no display, dummy outputs):
  **1/1 passed on VLC 3.0.24** (20.1 s) and **1/1 on Cone VLC 4.0.0-dev** (30.4 s).
- 1000-operation queue loop, RSS: VLC 3 `96,075,776 → 96,079,872` bytes; VLC 4 `62,992,384 → 58,339,328` bytes —
  inside the 64 MB guard on both runtimes, and the queue/context are empty at the end.
- `scripts/check-deps.sh` — OK, 7 crates / 32 forbidden edges / 3 single-owner rules respected (no new edges; the
  queue lives entirely in `screenbox-core`).
- `cargo deny check` — advisories, bans, licenses and sources ok.
- `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --workspace` — clean (fixed 8 broken/private intra-doc links in the
  new module docs).
- `./scripts/ci.sh` — PASSED (fmt, clippy, dependency boundaries, workspace tests, release check, harness self-check,
  harness unit tests, generated artefacts, cargo deny, rustdoc, release build).

### Follow-ups

- **P5-B1**: `LibraryService` & `LibraryCoordinator` (first consumer of `QueueService`/`PlayQueueCoordinator`).
- **P5-B3**: `MediaViewModel` must satisfy `QueueMedia` (`options`/`set_options`, `source`, `location`) — that is the
  production slot media type.
- **P7-B8**: play queue UI reads `PlayQueueContext` only; every mutation goes through the coordinator.
- **P8-B1**: implement `MediaTransportControls` over MPRIS2 (`TransportDisplay` → metadata/artwork).
- **P7-B10**: player page wiring of `DisplayRequestTracker` (P4-B5) and the video surface.

## P5-B1 — LibraryService & LibraryCoordinator

**Completed:** 2026-12-19 · **Plan:** `plan/phase-05-coordinators-collections.md#p5-b1---libraryservice--librarycoordinator`
**Commit:** this batch's commit (see `git log`).

### What was done

The library subsystem: the scan pipeline (walk → probe → cache round-trip), snapshot assembly with upstream's
album/artist grouping, the configured-folder store, the `notify` watcher, and the coordinator that is the single
writer of `LibraryContext`. Phase 5 is now in progress (P5-B2 next).

| File | Lines | Content |
|---|---|---|
| `crates/screenbox-core/src/library/coordinator.rs` | 861 | `LibraryCoordinator<F>`, `LibraryState<F>`, `LibraryCoordinatorConfig`, `MusicFetchJob`/`VideoFetchJob` (Send, `run()`), `MusicFetchOutcome`/`VideoFetchOutcome`, `FetchReport`, `FetchKind`, `REFRESH_DEBOUNCE = 1 s`, bus wiring, `empty_music_library`/`empty_videos_library` |
| `crates/screenbox-core/src/library/service.rs` | 228 | `LibraryService<F>` (records → entities → snapshots), `FactoryMusicLibrary<F>`/`FactoryVideosLibrary<F>`, cache-row builders |
| `crates/screenbox-core/src/library/grouping.rs` | 371 | `album_key`, `artist_key`, `split_artist_names`, `album_display_artist`, `extract_genres`, `AlbumGrouping<S>`, `ArtistGrouping<S>`, `song_identity` |
| `crates/screenbox-core/src/library/folders.rs` | 291 | `LibraryFolderKind`, `LibraryFolders`, `LibraryFoldersStorage`, `LibraryHandle`, `MemoryLibraryFolders`, `handle_for`/`shared_handle_for` |
| `crates/screenbox-core/src/library/scanner.rs` | 259 | scan contracts: `LibraryScanRequest`, `MusicScanSnapshot`/`VideoScanSnapshot`, `LibraryScanService`, `LibraryWatcher`/`LibraryWatchGuard`, `LibraryError`, `NoopLibraryWatcher`, `ScanProgress`, `SharedLibraryScanner` |
| `crates/screenbox-core/src/library/entities.rs` | 147 | `LibraryMediaEntity`, `LibraryAlbum<S>`, `LibraryArtist<S>`, `LibraryEntityFactory` |
| `crates/screenbox-core/src/library/records.rs` | 125 | `LibrarySongRecord`, `LibraryVideoRecord` + `unprobed` constructors |
| `crates/screenbox-core/src/library/tests.rs` | 700 | 32 unit tests: grouping keys, artist splitting, genres, unknown placeholders, album year/date rules, service assembly, cache rows |
| `crates/screenbox-core/tests/library_coordinator.rs` | 857 | 21 tests: prepare/run/apply, cancellation, loading flags, debounce via `TestClock`, watcher refresh on settings change, superseded fetches |
| `crates/screenbox-media/src/library/scanner.rs` | 805 | `FsLibraryScanner`, `walk_folders`, `PROBE_BATCH = 50`, probe + record conversion, cache load/validate/save |
| `crates/screenbox-media/src/library/folders.rs` | 324 | `JsonLibraryFolders` (`library.json`, atomic write, corrupt quarantine), `library_folders_path` |
| `crates/screenbox-media/src/library/watcher.rs` | 247 | `NotifyLibraryWatcher` (`notify` 8, recursive, extension-filtered), `LibraryWatchers` |
| `crates/screenbox-media/tests/library.rs` | 577 | 13 integration tests over the tracked fixtures: counts/tags/grouping, warm cache = 0 probes, deep rescan, changed paths, folder-list change, cancellation, unreadable folder, cache-save failure, JSON round-trip |
| `crates/screenbox-media/examples/library_bench.rs` | 286 | 10k-file cold/warm/incremental/deep scan benchmark with RSS and probe counts |

`context/architecture.md` carries the durable reference: the folder document vs the cache table, first-run empty,
`UseIndexer` semantics, the removable-storage no-op, the three-step coordinator pump, the grouping rules and the
entity-trait seam.

### Facts established

- **A warm scan probes nothing and does not touch tags.** With a valid cache and no changed paths the scan is a
  directory walk plus a path-set comparison: 9,000 songs in 23.7 ms (≈379k files/s) with `probes = 0`. The path-set
  comparison is what replaces `StorageLibraryChangeTracker` for additions and removals.
- **Changed paths re-probe exactly those paths.** 90 watcher paths → 90 probes, 43 ms total, cache rebuilt and
  re-saved. A vanished path is dropped without a probe; a new path is probed even when it was never in the cache.
- **The folder list is part of cache validity.** A cached record set whose `folder_paths` differ from the current
  configured list is ignored entirely (upstream's `AreLibraryPathsChanged`), so adding a folder forces a full scan
  instead of merging stale rows.
- **Cancellation is checked before the walk starts and between probe batches.** A superseded job returns
  `MusicFetchOutcome { snapshot: None, error: None }` and probes nothing further; the successor already set
  `IsLoadingMusic`, so the flag is left set and the successor clears it.
- **A scan-wide failure is not a per-file error.** An unreadable folder becomes one `LibraryScanError` in the
  snapshot and the rest of the walk continues (test: one bogus folder + the fixture tree still yields 8 songs);
  only a failure of the cache layer itself surfaces as `LibraryError::Cache`.
- **Folder documents survive a real round trip.** `JsonLibraryFolders::open` + `add_folder` + reopen preserves the
  list; blank and relative paths are dropped on load, duplicates are dropped case-insensitively keeping the first,
  and a corrupt file is quarantined rather than silently discarded.
- **Grouping is reference-keyed.** Songs map to albums/artists by `Arc` pointer identity, so the same album name with
  a different album artist is a different album, and the unknown album/artist are real entities that also appear in
  the snapshot's maps.
- **Album metadata merges the way upstream does:** a new album takes the song's year, an existing album only fills a
  missing year (`Year ??=`), and the earliest non-default `DateAdded` wins across the album's songs.
- **The `notify` watcher is extension-filtered and recursive**, so a burst of writes in a music folder produces one
  debounce window rather than one per file, and a non-media write never reaches the coordinator.

### Decisions and deviations

- **Configured folders live in `library.json`, not in `library_folders`.** That table is the cache's copy of the
  folder list and is replaced wholesale by `save_music_cache`/`save_video_cache` (ADR-0001), so it cannot hold user
  configuration. No schema change, no new settings key: the six-table golden test and the 35-key `ALL_SETTINGS`
  parity table are untouched.
- **First run starts empty** rather than adopting `XDG_MUSIC_DIR`/`XDG_VIDEOS_DIR`; adding a folder is the only way
  in, and the picker opens at the XDG directory.
- **`UseIndexer` = cache-trust, `false` = deep rescan**, with the watcher's changed-path list as the incremental
  path. Documented deviation: a content change with no watcher event keeps cached tags until a deep rescan, because
  the cache schema has no mtime column and adding one is a schema change.
- **`SearchRemovableStorage` composes to `false`** (`setting && is_xbox()`, and `is_xbox()` is always false); the
  subscription is still wired so the shape matches upstream, and removable scanning is not ported.
- **The coordinator is two-phase instead of async**: `begin_*_fetch` on the UI thread, `*FetchJob::run` on the
  blocking pool reporting over `mpsc`, `apply_*_fetch` on the UI thread. `drain()` never blocks.
- **`drain()` counts events per library before arming the timer.** `Timer::debounce(..)` installs its own callback,
  which would overwrite the due-flag callback, so the timers use `start(REFRESH_DEBOUNCE)` and a separate due flag.
  Re-arming only on new events matters: re-arming on every drain while paths are pending would push the deadline out
  forever.
- **Jobs check `token.is_cancelled()` before scanning**, so a superseded job returns the cancelled outcome instead of
  scanning a library nobody is waiting for.
- **`LibraryContext::with_libraries` + `MusicLibrary::with_placeholders`** let the coordinator build the context from
  the factory's unknown placeholders without requiring `Default` on the entity types.

### Evidence

- `cargo fmt --all -- --check` — clean.
- `cargo clippy --workspace --all-targets --all-features -- -D warnings` — clean (fixed `type_complexity` by
  introducing `LibraryState<F>`/`FactoryMusicLibrary<F>`/`FactoryVideosLibrary<F>` aliases, `manual_is_multiple_of`
  in the scanner, `ptr_arg` on the watcher's `interested`, `bool_comparison` and `assertions_on_constants` in tests,
  and three unused test helpers).
- `cargo test --offline --workspace` — **1097 passed, 0 failed, 0 ignored** across 36 test binaries (up from 1023),
  including `screenbox-core` library unit tests **32**, coordinator tests **21**, media library unit tests **15** and
  media library integration tests **13**.
- `screenbox-media` 10k-file benchmark (`cargo run --release -p screenbox-media --example library_bench`):
  cold music 9,000 files **496.9 ms (18,111 files/s, 9,000 probes)**; warm **23.7 ms (379,220 files/s, 0 probes)**;
  warm + 90 changed paths **43.0 ms (90 probes)**; deep rescan **529.7 ms**; RSS after the warm scan 20.9 MB, growth
  across the cold scan 4.3 MB. Budget is ≥ 500 files/s warm — **≈758× the budget** with zero probes.
- `scripts/check-deps.sh` — OK, 7 crates / 32 forbidden edges / 3 single-owner rules respected (media → core only;
  `notify`/`serde_json` added to `screenbox-media` only).
- `cargo deny check` — advisories, bans, licenses and sources ok (`notify 8.2.1`, `inotify 0.11.5`,
  `walkdir 2.5.1`).
- `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --workspace` — clean (fixed two broken intra-doc links in the
  folder store and service module docs).
- `./scripts/ci.sh` — PASSED.

### Follow-ups

- **P5-B2**: `RecentMediaCoordinator` (next batch).
- **P5-B3**: `MediaViewModel`/`AlbumViewModel`/`ArtistViewModel` must satisfy `LibraryMediaEntity`/`LibraryAlbum`/
  `LibraryArtist` and `LibraryEntityFactory`; that is the production factory the coordinator is generic over.
- **P7-B1**: call `ensure_watching()` at startup, run `*FetchJob::run` on the blocking pool, and pump `drain()` from
  the frame loop.
- **Later batch (schema change):** an mtime/size column on the cache rows would let a warm scan detect in-place edits
  without a watcher event. Deferred because the cache schema is golden-tested.
- **P8-B3**: removable mounts are ordinary folders today; a mount watcher would need `udisks2`/udev.

---

## P5-B2 — RecentMediaCoordinator

### What was done

Ported recent-media tracking to `crates/screenbox-core/src/coordinators/recent.rs` (~830 lines with docs/tests seam),
updated `RecentContext<I>` to allow `?Sized` item types, extended `MemoryDatabase` with recent-load counting/failure
injection, and added `crates/screenbox-core/tests/recent_media_coordinator.rs` (31 tests). `PlaylistsContext` now
documents shared `Arc<Playlist>` handles as element identity. Tasks T5.2.1–T5.2.3 complete.

### Facts established

- `RecentMediaCoordinator<F: RecentItemFactory>` owns `RecentContext<dyn RecentItem<F::Media>>`; `RecentItem<M>`,
  `RecentMedia`, `RecentPlaylist` and `RecentItemFactory` isolate the P5-B3 view-model types. The factory provides
  `resolve` and `hydrate` defaults implementing upstream's five-kind origin resolution and hydration rules.
- Entry dedupe uses `QueueOrigin::entry_id()`; deferred upgrades pass `replaced_entry_id` (only used when non-empty
  and different from the new id). An individually tracked origin without live media resolves to no entry.
- Loading is a generation-guarded begin/run/apply pump: the job is `Send` for a blocking pool, stale outcomes are
  ignored, failed loads leave `is_loaded` unchanged for retry, and the in-flight marker is cleared on drop.
- Hydration reuses live media from `find_music_song` when the pointer matches, otherwise wraps it; single-media
  records fall back through `media_from_entry`; collection cards reuse existing cards and refresh non-empty tokens;
  playlists/albums/artists relink to live objects or fresh placeholders.
- Playlist changes are observed via `PlaylistsContext` collection subscription: same-id `Replace` swaps the live
  `Arc` card, `Remove` deletes matching playlist entries, immediate application or `drain()` queueing when the
  coordinator is borrowed. `subscribe` returns a guard over two bus subscriptions and the playlist listener.

### Decisions and deviations

- **No WinRT MRU/FutureAccess tokens on Linux:** persisted tokens are origin tokens for containers (usually `None`
  for single media); hydration performs path/URI resolution only, never applies a token to a single media, and does
  not call `MostRecentlyUsedList.Clear()`.
- **Playlist rename is modelled as `CollectionChange::Replace`:** `Named::name` returns `&str` and playlists are
  shared `Arc` values, so a rename replaces the live handle under the same id; the coordinator swaps the card.
- **UI-thread coordinator, optional worker load:** no internal lock is held across messenger dispatch; immutable
  `Vec` snapshots are swapped atomically. The blocking-pool path is exposed as `begin_load`/`RecentLoadJob::run`/
  `apply_load`, while `load(force)` is a synchronous convenience.
- **Failed resolution is a no-op:** `record_session_started` resolves before mutating, returning `false` with no
  state/DB change (unlike upstream's potential map/list inconsistency on a missing media object).
- **No schema or settings changes:** six-table golden schema and 35-key `ALL_SETTINGS` remain untouched.

### Evidence

- `cargo fmt --all -- --check` — clean.
- `cargo clippy --offline --workspace --all-targets --all-features -- -D warnings` — clean (collapsible-if and
  test clippy fixes: `AtomicBool`/`Mutex` card test double, no `Arc` of non-`Send` items).
- `cargo test --offline --workspace` — **1128 passed, 0 failed, 3 ignored** (up from 1097); recent coordinator
  integration tests **31 passed**.
- `RUSTDOCFLAGS="-D warnings" cargo doc --offline --no-deps --workspace` — clean.
- `scripts/check-deps.sh` — OK (7 crates, 32 forbidden edges, 3 single-owner rules).
- `cargo deny --offline check` — advisories, bans, licenses, sources ok.
- `./scripts/ci.sh` — PASSED (fmt, clippy, tests, docs, deny, release build).

### Follow-ups

- **P5-B3:** implement the production `RecentItemFactory` over the concrete card types (`RecentMediaItemViewModel`,
  `MediaCollectionViewModel`, `PlaylistViewModel`, `AlbumViewModel`, `ArtistViewModel`), satisfying
  `RecentMedia`, `RecentPlaylist`, `RecentItem<Media>` and `LibraryMediaEntity`/`LibraryAlbum`/
  `LibraryArtist`/`LibraryEntityFactory`; the coordinator's generic seam is ready.
- **P7-B1:** wire `QueueSessionStartedMessage`/`Playlist` listeners at startup, run recent loads via
  `begin_load`/`RecentLoadJob::run` on the blocking pool and apply via `apply_load`, and pump `drain()`.
- No further work in P5-B2; stop here per the phase end note.
