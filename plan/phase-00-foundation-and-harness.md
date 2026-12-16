# Phase 0 — Foundation, Decisions, Harness & Assets

**Goal:** eliminate unknowns and build the scaffolding every later phase depends on: a verified source map,
locked architecture decisions (with spikes where needed), a compiling Rust workspace with quality gates, a
working test/input-injection/benchmark harness, and the localization + manifest extraction pipeline.

**Phase exit criteria:** workspace `cargo test`/`clippy`/`fmt` green; decisions recorded with spike evidence;
input injector + screenshot + fixture generator proven on the reference machine; i18n keys generated with key
parity test; handoff/context updated.

| Batch | Name | Depends on | Status |
|---|---|---|---|
| P0-B1 | Graphify & source inventory | — | DONE |
| P0-B2 | Architecture decisions & spikes | P0-B1 | DONE |
| P0-B3 | Rust workspace & quality gates | P0-B2 | DONE |
| P0-B4 | Test, input-injection & benchmark harness | P0-B3 | DONE |
| P0-B5 | Localization & manifest extraction pipeline | P0-B3 | IN_PROGRESS |

---

## P0-B1 — Graphify & source inventory

- **Status:** DONE (2026-12-16)
- **Depends on:** —
- **Source map:** whole repository `/home/zain/Projects/screenbox` @ `e267e222`

### Tasks
1. **T0.1.1 Run graphify on the app** — DONE. Outputs in `/home/zain/Projects/screenbox/graphify-out/`:
   `graph.json` (8,784 nodes, 22,318 edges, 308 communities), `GRAPH_REPORT.md`, `graph.html`, `manifest.json`,
   `cost.json`.
2. **T0.1.2 Verify coverage** — DONE. 538 code files (432 C#, 69 XAML, scripts/csproj/json/yml) AST-extracted;
   20 meaningful docs semantically extracted (74 nodes, 105 edges, 3 hyperedges); 109 image assets and locale
   `STORE.md` deliberately excluded from semantic extraction (icons/screenshots/translations have no graph value).
3. **T0.1.3 Record graph caveats** — DONE. Diagnostics reported 1,789 dangling-endpoint edges (mostly external
   WinRT/CommunityToolkit/framework references), 37 self-loops, 975 undirected same-endpoint collapsed edges.
   Use `graphify-out/graph.json` / `GRAPH_REPORT.md` as a navigation aid; always confirm in source files.
4. **T0.1.4 Seed context** — DONE. Facts copied into `context/*.md` and `context/batch-log.md`.

### Verification gate
- `graphify-out/graph.html`, `graph.json`, `GRAPH_REPORT.md` exist.
- Context seed files exist with source references.

### Handoff & context updates
- `handoff/phase-00.md` records completion; `context/batch-log.md` entry P0-B1; domain context files seeded.

---

## P0-B2 — Architecture decisions & spikes

- **Status:** DONE (2026-12-16)
- **Depends on:** P0-B1
- **Source map:** `Screenbox.Core/Screenbox.slnx`, `Screenbox/Screenbox.csproj`, `Directory.Packages.props`,
  `docs/PROJECT_STRUCTURE.md`, `docs/adr/0001…0005`, `Screenbox.UI/Themes/Generic.xaml`, `Screenbox/Styles/*.xaml`.

### Tasks
1. **T0.2.1 Lock the UI stack (spike-gated)**
   - Step: build two tiny throwaway spikes (in `/tmp/spike-*`, not in the workspace):
     (a) `egui + wgpu + winit` window with custom Fluent styling, an image/texture widget, a virtualized 10k-row list,
     keyboard/mouse input, AccessKit label, and a CPU pixel-buffer texture updated at 60 fps;
     (b) `Slint` (declarative, GPL-3.0-compatible since upstream is GPL-3.0) equivalent screen with a video frame feed.
   - Step: measure idle RSS, frame time, binary size, startup time, and video-feed copy cost; confirm Wayland and
     X11 operation on this machine.
   - Step: choose the winner and record rationale + rejected options in `context/architecture.md` (ADR-R1).
     Recommended baseline to validate: **egui + wgpu + winit** with a custom Fluent layer, because it gives
     pixel-level control for exact Fluent design, native wgpu texture binding for libvlc frames, AccessKit,
     small footprint, and avoids a second UI runtime. Fall back to Slint only if the spike shows a blocking
     accessibility/typing/IME problem.
2. **T0.2.2 Lock playback/video/audio architecture (ADR-R2, ADR-R3)**
   - Decide FFI strategy for libvlc: `libloading` dynamic loading (works with bundled Cone `libvlc.so.12` at
     `~/.local/share/cone-player/usr/lib`, env `LIBVLC_PATH`, pkg-config, and system paths) vs link-time binding;
     default dynamic loading for runtime discovery + a thin typed wrapper.
   - Decide video output path to benchmark in P4-B5: (a) libvlc `vmem` callbacks → reusable wgpu texture ring →
     shader; (b) native libvlc vout embedded into an X11/Wayland window/underlay. Record both candidate designs and
     the benchmark protocol.
   - Decide audio device model: libvlc audio output selection via `libvlc_audio_output_device_*` and MPRIS/PipeWire
     interaction; display-sleep inhibitor via `org.freedesktop.ScreenSaver.Inhibit` over zbus.
3. **T0.2.3 Lock core architecture mapping (ADR-R4, ADR-R5, ADR-R6)**
   - Map upstream ADR-0002 (engine-neutral contracts), ADR-0003 (callback threading), ADR-0004 (canonical
     ViewModel + container wrappers), ADR-0005 (injectable I/O, split metadata services), ADR-0001 (cache vs durable)
     to Rust crates/traits; record the dependency-rule enforcement command (e.g., `cargo tree` assertion script).
   - Decide state/messaging implementation: typed enum message bus + request/response oneshots; contexts as
     single-writer state; UI reads on winit thread; background writes marshalled via dispatcher channel.
   - Decide persistence/settings: `rusqlite` with `bundled` SQLite vs system SQLite; settings JSON file location
     (`$XDG_CONFIG_HOME/screenbox/settings.json`), data dir `$XDG_DATA_HOME/screenbox/`, cache dir
     `$XDG_CACHE_HOME/screenbox/`; exact upstream key names.
   - Decide metadata/thumbnail implementation: `lofty` (tags) + `symphonia` or libvlc probe for audio properties;
     `ffmpeg` CLI vs libvlc snapshot vs `image`-based decode for video thumbnails; playlist collage via `image`
     (JPEG q≈85, 400×400, 2×2 grid, max 32 scanned items — mirror `PlaylistThumbnailService` constants).
4. **T0.2.4 Platform-substitute decisions (ADR-R7)**
   - Lively Wallpaper (Windows-only): decide Linux background provider (embedded web view with the shipped
     `Assets/Visualizers/Music Tunnel` HTML vs native GPU visualizer vs static/album-art fallback); keep the
     provider interface and `Settings Audio & Visual` UX.
   - Windows SMTC → MPRIS2 (`zbus`); WinRT `FutureAccessList`/MRU tokens → XDG path-based persistence with token
     column preserved for schema compatibility; `Open in File Explorer` → D-Bus `org.freedesktop.FileManager1` /
     `xdg-open`; desktop notifications → `org.freedesktop.Notifications`; Xbox/gamepad code paths dropped with
     documented parity note.
5. **T0.2.5 ADR package** — write `context/architecture.md` decisions (ADR-R1…R7) with status, date, rejected
   alternatives, consequences; add a copy under `plan/decisions/` if a standalone file is easier to review.

### Rust deliverables
- `context/architecture.md` (decision records + crate graph + threading model)
- spike evidence (commands, numbers, screenshots) appended to `context/batch-log.md`

### Verification gate
- Each ADR has: decision, alternatives rejected, rationale, measurable gate for later verification.
- UI spike compiles and runs on Wayland and X11/Xwayland (`WINIT_UNIX_BACKEND=x11`), shows a Fluent-styled window,
  receives injected input via `scripts/input_inject.py` (created in P0-B4; for the spike use a throwaway XTEST
  one-liner), and displays a 60 fps animated texture; RSS number recorded.
- libvlc loading spike (small standalone Rust or C program) opens `libvlc.so.12` from Cone via `libloading` and
  prints `libvlc_get_version()`.

### Handoff & context updates
- `context/architecture.md`: all ADR-R decisions finalized.
- `context/batch-log.md`: P0-B2 entry with spike numbers.
- `handoff/phase-00.md`: P0-B2 DONE; `handoff/CURRENT.md`: promote P0-B3.

---

## P0-B3 — Rust workspace & quality gates

- **Status:** DONE (2026-12-16)
- **Depends on:** P0-B2
- **Source map:** `Screenbox.slnx`, `Directory.Build.props`, `Directory.Packages.props`, `.github/workflows/*`

### Tasks
1. **T0.3.1 Create workspace** — `Cargo.toml` with workspace members (`screenbox-core`, `screenbox-media`,
   `screenbox-db`, `screenbox-vlc`, `screenbox-ui`, `screenbox-i18n`, `screenbox-app`), `resolver = "3"`,
   workspace package metadata (version `0.1.0`, license `GPL-3.0-only`, edition 2024, rust-version 1.100).
   Release profile: `opt-level = 3`, `lto = "thin"`, `codegen-units = 1`, `strip = "symbols"`, `panic = "abort"`,
   `debug = 0`; dev profile with `debug = 1` for fast iteration; `[profile.bench]` inherits release.
2. **T0.3.2 Crate skeletons with dependency rules** —
   `screenbox-core`: `models/ enums/ messages/ playback/ media_source/ state/ services/ coordinators/ helpers/ testing/`;
   `screenbox-media`: `files/ sources/ metadata/ thumbnails/ subtitles/ search/`;
   `screenbox-db`: `schema.rs cache.rs playlists.rs recent.rs progress.rs`;
   `screenbox-vlc`: `ffi.rs loader.rs player.rs item.rs tracks.rs chapters.rs dialogs.rs renderer.rs output.rs`;
   `screenbox-ui`: `tokens.rs theme.rs fonts.rs widgets/ input/ shell.rs video.rs`;
   `screenbox-i18n`: `build.rs` + generated `strings.rs`;
   `screenbox-app`: `main.rs app.rs shell/ pages/ player/ view_models/ platform/ visualizer/`.
   Enforce: `screenbox-vlc` is the only crate depending on libvlc/FFI; `screenbox-core` depends on no UI/DB/VLC/OS
   crates; add `scripts/check-deps.sh` that greps `cargo tree` output against forbidden edges.
3. **T0.3.3 Lint/format/test configuration** — workspace lints (`unsafe_code = "forbid"` outside `screenbox-vlc`,
   `clippy::all`, `clippy::pedantic` selected allow-list, `unused_must_use`, `rust_2018_idioms`), `rustfmt.toml`,
   `cargo-nextest` config, `_typos.toml`/`cargo-deny` (license allow-list includes GPL-3.0-only and compatible
   third-party licenses). Add `scripts/ci.sh` (fmt --check, clippy -D warnings, check-deps, test, doc build).
4. **T0.3.4 CI workflow skeleton** — `.github/workflows/rust-ci.yml` (format → clippy → build → test → dependency
   check); Linux runner with libvlc skip: unit tests must run without VLC installed; integration tests gated by
   env/presence of `LIBVLC_PATH`.
5. **T0.3.5 License & provenance files** — carry upstream `LICENSE` (GPL-3.0), `NOTICE.md` attribution, and add
   `THIRD_PARTY.md` listing ported assets (fonts, Music Tunnel files, icons) with license notes.

### Rust deliverables
- Workspace `Cargo.toml`, 7 crate skeletons compiling empty, `scripts/ci.sh`, `scripts/check-deps.sh`,
  `.github/workflows/rust-ci.yml`.

### Verification gate
- `cargo fmt --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace` green.
- `scripts/check-deps.sh` passes and fails on an intentional forbidden dependency (test the check).
- `cargo build --release` produces a stripped binary under a recorded size baseline in `context/performance.md`.

### Handoff & context updates
- `context/architecture.md`: final crate list + dependency checker location.
- `context/batch-log.md`: P0-B3 entry (workspace decisions, CI commands).
- `handoff/CURRENT.md`: promote P0-B4.

---

## P0-B4 — Test, input-injection & benchmark harness

- **Status:** DONE (2026-12-16)
- **Depends on:** P0-B3
- **Source map:** `Screenbox.Core.Tests/**` (TUnit patterns, fakes), environment inventory in
  `context/testing-and-input.md`.

### Tasks
1. **T0.4.1 Input injector (`scripts/input_inject.py`)**
   - Implement a dependency-free Python tool using `ctypes` with `libX11.so.6` + `libXtst.so.6`: subcommands
     `key <combo>` (e.g. `ctrl+o`, `shift+f`, `F11`, `KP_5`, `Escape`), `type <text>`, `click x y [button]`,
     `move x y`, `drag x1 y1 x2 y2`, `scroll <up|down> [count]`, `sleep ms`, `focus-window <title>`. Support
     modifier precedence and keysym lookup via `XStringToKeysym`/`XKeysymToKeycode`; add `--display :0` default
     from env.
   - Document the backend constraint: XTEST works against X11 windows and Xwayland apps; the app's E2E mode must
     run with `WINIT_UNIX_BACKEND=x11` (or `WAYLAND_DISPLAY=` unset) so injected events arrive deterministically.
     For native Wayland testing without Xwayland, document `wtype`/`ydotool`/Hyprland IPC dispatch as optional
     external alternatives (not installed on this machine as of 2026-12-16).
2. **T0.4.2 Screenshot & window helper (`scripts/screenshot.sh`)**
   - Auto-detect `WAYLAND_DISPLAY` → `grim <file>`; `DISPLAY` → ImageMagick `import -window root <file>` or
     `xwd`; optional window crop via `wmctrl -lG` title match. Add `scripts/find-window.sh` helper.
3. **T0.4.3 Test fixture media (`scripts/make_fixtures.py`)**
   - Generate deterministic fixtures with `ffmpeg` into `tests/fixtures/media/`: short MP4 (H.264/AAC, 320×240,
     60 s with burned timecode), MKV with 2 audio tracks + 2 subtitle tracks (.srt/.ass) + chapters, MP3/FLAC/OGG/M4A
     files with tags (title/artist/album/album_artist/genre/year/track/composers/disc), a silent video, a
     portrait video, a 4K 5 s file (generated only on demand, `--big`), `.m3u`/`.m3u8` playlists, nested folder
     trees (`tests/fixtures/library/{music,videos}`), an invalid/corrupt media file, and a local HTTP range-server
     fixture for streaming tests (`scripts/serve_fixtures.py`).
4. **T0.4.4 Perf/memory sampler (`scripts/bench.py`)**
   - Sample `/proc/<pid>/status` (VmRSS, VmHWM), `/proc/<pid>/smaps_rollup` (PSS), CPU%, thread count at intervals;
     record JSON timeline; support `--label`, `--duration`, `--threshold` checks from
     `tests/baselines/budgets.json`; capture app frame timings from tracing log or app `--bench-json` output.
   - Add cold/warm startup timer helper (from process spawn to app-emitted "home-first-frame" log marker; app has
     `--trace-markers` in debug/E2E mode).
5. **T0.4.5 E2E runner skeleton (`tests/e2e/runner.py`)**
   - Launch app with isolated env (`XDG_DATA_HOME`, `XDG_CONFIG_HOME`, `XDG_CACHE_HOME` pointing to a temp dir,
     `SCREENBOX_TEST=1`, fixed window size/position, `WINIT_UNIX_BACKEND=x11`), wait for ready marker on stdout,
     run scenario steps (`key`, `type`, `click`, `wait_for_log`, `assert_log`, `screenshot <name>`), compare
     screenshots with tolerance or assert log markers; save artifacts under `tests/e2e/out/<run>/`.
   - Define the app's test hooks contract (log line format `SBX_E2E <event> <json>`, deterministic data dir,
     `--geometry WxH+X+Y`, `--test-fast-animations` disabling long animations only when enabled).
6. **T0.4.6 Harness self-test** — write a trivial `screenbox-app` probe window (or use the P0-B2 spike app) and
   run one scripted key injection producing a log line + screenshot to prove the loop end-to-end.

### Rust deliverables
- `scripts/input_inject.py`, `scripts/screenshot.sh`, `scripts/make_fixtures.py`, `scripts/serve_fixtures.py`,
  `scripts/bench.py`, `tests/e2e/runner.py`, `tests/baselines/budgets.json` (initial budget values from `PLAN.md`).

### Verification gate
- `python3 scripts/input_inject.py --help` works without third-party packages.
- Scripted smoke: launch probe → inject `ctrl+h` → log marker received → screenshot saved (`grim` or `import`).
- `python3 scripts/make_fixtures.py` creates all fixtures; `ffprobe` confirms streams/tags/chapters.
- `scripts/bench.py` produces a JSON timeline for a running process.
- All commands documented in `context/testing-and-input.md` and `scripts/README.md`.

### Handoff & context updates
- `context/testing-and-input.md`: exact working commands, Xwayland/Wayland caveats, fixture inventory.
- `context/performance.md`: measurement commands and baseline fixture paths.
- `context/batch-log.md`: P0-B4 entry.
- `handoff/CURRENT.md`: promote P0-B5.

---

## P0-B5 — Localization & manifest extraction pipeline

- **Status:** IN_PROGRESS
- **Depends on:** P0-B3
- **Source map:** `Screenbox/Strings/en-US/{Resources,KeyboardResources,ManifestResources}.resw`,
  `Screenbox/Strings/*/`, `Screenbox/Screenbox.csproj` (`PRIResource Remove` list), `Screenbox/Package.appxmanifest`.

### Tasks
1. **T0.5.1 Write `.resw` parser in `screenbox-i18n/build.rs` (or `xtask`)**
   - Parse XML `<data name="..."><value>...</value></data>` and `<comment>`; handle XML entities, `{}`/`{0}`
     format placeholders, ReswPlus plural patterns (`.One`/`.Other`/`_Variant0`, `ItemsSelected_One`,
     `ChapterPluralized_Other` — inspect generated patterns in upstream code-behind references before coding),
     and `.resw`-specific escaping (`&`, `<`, `>`, `\n`).
   - Generate `screenbox-i18n/src/generated.rs`: `pub fn lookup(locale: &str, key: &str) -> Option<&'static str>`
     using sorted static tables / `phf`; compile only active locales (all dirs with 3 `.resw` minus the 7
     pending-excluded languages `af-ZA da-DK fa-IR no-NO sr-SP sv-SE ta-IN`, mirroring csproj removal);
     en-US is the fallback.
   - Locale detection: `LC_ALL`/`LC_MESSAGES`/`LANG` with `General/Language` setting override (`string.Empty` =
     system default); normalize tags (`pt-BR`, `zh-Hans`, `he-IL`, `ar-SA`, `fa-IR`).
   - Provide strongly-typed key constants or a macro `tr!(ctx, Key::PlayerPlayPause)`; audit that no raw string
     keys are used in UI code (`clippy`/grep check in gate).
2. **T0.5.2 Key-parity tests** — test that en-US generated key set equals all 3 `.resw` files (list exact counts
   after parsing; upstream line counts: Resources 1204, KeyboardResources 555, ManifestResources 320 lines, key
   counts may differ); every included locale has same keys as en store or gracefully falls back; RTL languages
   flag available (`ar-SA`, `fa-IR`, `he-IL`). Record counts in `context/localization.md`.
3. **T0.5.3 Manifest extraction** — parse `Package.appxmanifest` into `screenbox-app/resources/manifest.json`:
   all `FileTypeAssociation` entries (extension, content type, display-name resource key), app display name,
   description key, tile/splash logo asset paths; generate later `.desktop` MIME list from it. Extract supported
   extensions/media types from `FilesHelpers.GetMediaTypeForExtension`/`FilesHelpers.IsSupported` and cross-check
   against manifest extensions; record discrepancies as facts.
4. **T0.5.4 Asset inventory** — catalog reusable upstream assets for the Rust port: `Screenbox/Assets/Fonts/
   ScreenboxFluentIcons.ttf`, `ScreenboxMDL2Assets.ttf`; icons; `Assets/Visualizers/Music Tunnel` (HTML/JS/CSS/
   shaders, license files); docs screenshots (for visual golden references). Record licenses and copy plan into
   `context/ui-design.md`/`context/localization.md`. Do not copy anything into the Rust workspace yet (P0-B3
   skeleton only; copy in P6-B1/P7-B13).

### Rust deliverables
- `crates/screenbox-i18n` (build-time generator + runtime lookup + tests), `scripts/check-resw-parity.py` (optional
  CI cross-check against upstream path when available), `screenbox-app/resources/manifest.json`.

### Verification gate
- `cargo test -p screenbox-i18n`: key parity, XML escaping, plural/variant lookups, locale fallback, RTL flags.
- Generated en-US lookup returns expected values for 20 sampled keys from each `.resw` file.
- Manifest JSON contains every file-type association (count recorded) and matches source extensions.
- Build time impact recorded (< 2 s extra).

### Handoff & context updates
- `context/localization.md`: parsed key counts, active/pending locale list, placeholder syntax notes,
  manifest association count, RTL list.
- `context/batch-log.md`: P0-B5 entry.
- `handoff/CURRENT.md`: promote P1-B1 (with reminder that P1 can start once P0-B3 is done).
