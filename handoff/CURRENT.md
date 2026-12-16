# CURRENT HANDOFF — Active Batch

**Updated:** 2026-12-16
**Project:** Screenbox → Linux (Rust) port, workspace `/home/zain/Projects/screenbox-rs`
**Reference source:** `/home/zain/Projects/screenbox` @ `e267e222` (GPL-3.0, read-only)
**Knowledge graph:** `/home/zain/Projects/screenbox/graphify-out/` (8,784 nodes, 22,318 edges, 308 communities)
**Active batch:** **P0-B5 — Localization & manifest extraction pipeline** (`IN_PROGRESS`)
**Plan:** `plan/phase-00-foundation-and-harness.md#p0-b5---localization--manifest-extraction-pipeline`
**Previous batches:** P0-B1, P0-B2, P0-B3, P0-B4 — all DONE (2026-12-16)

---

## 1. What is being done

Turn the upstream `.resw` resources and `Package.appxmanifest` into Rust data the app can use, and prove the conversion
is faithful. No UI work yet: this batch makes `screenbox-i18n` a real crate (generated locale tables + lookup) and
produces a manifest JSON that the later `.desktop`/MIME and file-association batches consume.

The upstream facts are already audited (do not re-derive them):

- 36 locale dirs under `Screenbox/Strings/`; 7 excluded as pending in `Screenbox/Screenbox.csproj`
  (`af-ZA da-DK fa-IR no-NO sr-SP sv-SE ta-IN`) → **29 active** including `en-US`.
- Active set uses `zh-Hans`/`zh-Hant`, a bare `vi`, `si-LK`; RTL among active is `ar-SA`, `he-IL`.
  **`context/localization.md` is authoritative** and was verified against the source; the table already in
  `crates/screenbox-i18n/src/lib.rs` matches it and is guarded by 6 tests.
- Three `.resw` files per locale: `Resources.resw`, `KeyboardResources.resw`, `ManifestResources.resw`.
- `Package.appxmanifest` has 49 `uap:FileTypeAssociation` entries.
- `FilesHelpers.GetMediaTypeForExtension` / `IsSupported` define the media types and need cross-checking against the
  manifest extensions; record any discrepancy rather than silently picking one.

## 2. How is it being done

### Steps (T0.5.1 – T0.5.4 in the plan file)

1. **`.resw` parser + generator.** Put the generator in `crates/screenbox-i18n/build.rs` (or an `xtask` if build.rs
   gets unwieldy) reading from the upstream path. Parse `<data name="..."><value>...</value></data>` (ignore
   `<comment>`); decode XML entities; preserve `{}`/`{0}` format placeholders verbatim. The generated file must expose a
   lookup by `(locale, key)` over `&'static str`, with `en-US` fallback. Decide on flat sorted slices vs `phf` —
   `phf` avoids a runtime map but adds a build dependency; measure build-time impact and record it.
   - Note the locale-table test in `screenbox-i18n` asserts `ACTIVE_LOCALES.len() == 29`; keep that invariant.
   - Filenames/tags in the generator must be derived from the real directory listing, not typed by hand (a previous
     hand-typed table was wrong — see `context/batch-log.md` P0-B3 "Important correction").
2. **Key-parity tests.** Assert the en-US key set equals the union of the three `.resw` files; assert every active
   locale's keys are a subset or fall back gracefully; test XML entities, `{}` placeholders, plural/variant patterns
   (inspect the real keys first — ReswPlus naming is not guaranteed to match the plan's guesses), fallback chain, RTL flag.
   Record exact key counts per file in `context/localization.md`.
3. **Manifest extraction.** Parse `Package.appxmanifest` → `crates/screenbox-app/resources/manifest.json`: every
   `uap:FileTypeAssociation` (extension, content type, display-name key), app display name, description key, tile/splash
   asset paths. Cross-check the extension list against `FilesHelpers`. Record the count (expected 49).
4. **Asset inventory.** Catalog fonts (`ScreenboxFluentIcons.ttf`, `ScreenboxMDL2Assets.ttf`), icons, the Music Tunnel
   visualizer, docs screenshots with their licences into `context/ui-design.md` / `context/localization.md`.
   **Do not copy assets into the Rust workspace yet** — that is P6-B1/P7-B13. Licensing notes already drafted in
   `THIRD_PARTY.md` at the repo root; keep it consistent.

### Decisions already made (do not re-litigate)

- Licence GPL-3.0-only. `screenbox-i18n` depends on **no** workspace crate and `#![forbid(unsafe_code)]`
  (`scripts/check-deps.sh` enforces both; a new workspace crate needs a rule entry there).
- `screenbox-ui` does not depend on `screenbox-core` (pure widget layer); `screenbox-app` is the only composition root.
- CI must pass with no libvlc installed. Release profile is fixed (`opt-level=3, lto="thin", codegen-units=1, strip,
  panic="abort"`).
- `cargo::unused_dependencies` is `allow` until P1-B1; do not be surprised by unused-dep lints in skeletons.

### Practical commands

```bash
cd /home/zain/Projects/screenbox-rs
cargo test -p screenbox-i18n          # fast inner loop for the generator
./scripts/ci.sh                       # full gate (now includes harness dry-run + 20 python tests)
./scripts/ci.sh --quick               # skip doc + release build (~faster)
cargo deny check                      # licence/advisory/bans audit
```

## 3. What should be done next

1. Inspect real key shapes before writing the parser:
   `ls /home/zain/Projects/screenbox/Screenbox/Strings/en-US/` and sample keys/plurals from each `.resw`
   (remember upstream is read-only — never write under `/home/zain/Projects/screenbox`).
2. Implement the generator, regenerate, run the parity tests, record counts.
3. Extract the manifest JSON and cross-check extensions against `FilesHelpers`.
4. Write the asset inventory; append the P0-B5 `context/batch-log.md` entry; flip P0-B5 → DONE in `BATCH_INDEX.md`,
   `plan/phase-00-foundation-and-harness.md`, `handoff/phase-00.md`; promote the next batch (P1-B1) in this file.
5. Commit with a `P0-B5: …` message (build the message in a file, not an inline shell heredoc — backticks inside
   `zsh` double quotes have bitten before).
6. After P0-B5, phase 0 is complete; P1-B1 (core domain models) can start. `P0-B5` says "P1 can start once P0-B3 is
   done", so P1 work is not blocked on this batch, but finish P0 first unless asked otherwise.

## 4. Environment gotchas (all verified this session)

- **XTEST drops events to an unfocused window** with no error. The E2E runner now auto-focuses, but any manual
  `input_inject.py` invocation must run `focus-window Screenbox` first on the headless display.
- Headless display: `./scripts/headless_x.sh start 5 1280x720` → `DISPLAY=:5`, then
  `./scripts/headless_x.sh stop 5`. `weston` is already running on that host; `status 5` checks Xwayland.
- E2E: `python3 tests/e2e/runner.py run` (starts `:5` itself if needed). Release binary is `target/release/screenbox`.
  A release rebuild with the egui/wgpu stack takes several minutes (incremental ~1–5 min), so batch edits before
  rebuilding.
- **Never run an E2E test while a build is replacing the binary** — a race during P0-B4 made a fresh binary appear only
  after the run started. Build first, then run.
- `ffmpeg` metadata flags are `-metadata key=value`, not `--title` etc. Fixtures under `tests/fixtures/` are generated
  by `scripts/make_fixtures.py` and git-ignored (deterministic, so any clone reproduces them; run the script once after a
  fresh clone). `tests/e2e/out/` is also ignored.
- `./scripts/ci.sh` includes `python3 tests/e2e/runner.py run --dry-run` and the 20 python unit tests — these need no
  display. The live E2E suite is **not** in `ci.sh` (it needs an X server and a built release binary); run it manually.
- VLC 3 test runtime: `~/.local/share/screenbox-rs/dev/vlc3/root/usr/lib`; VLC 4 (Cone):
  `~/.local/share/cone-player/usr/lib`. Not needed for P0-B5.
- Toolchain: rustc/cargo 1.100.1, clippy 0.1.100, rustfmt 1.11.0, cargo-nextest, cargo-deny 0.22.3, cargo-llvm-cov.
- No sudo, no `xdotool`/`xwininfo`/`Xvfb`; `import`/ImageMagick capture is broken here — use `scripts/screenshot_x11.py`.
