# Phase 10 — Packaging, Distribution & Closeout

**Goal:** ship the Linux port as a reproducible, installable release with all runtime dependencies documented and
bundled where needed (notably libvlc), with migration notes from Screenbox on Windows and a finalized parity sign-off.

**Phase exit criteria:** release binary built reproducibly with LTO/strip and size baseline recorded; packages install
and run on a clean environment (or isolated prefix/container) with libvlc discovery working out of the box; `.desktop`
entries, MIME associations, icons, appstream metadata installed; docs and sign-off complete.

| Batch | Name | Depends on | Status |
|---|---|---|---|
| P10-B1 | Release builds, packaging & distribution | P9 | PENDING |
| P10-B2 | Documentation, migration notes & closeout | P10-B1 | PENDING |

---

## P10-B1 — Release builds, packaging & distribution

- **Depends on:** P9 complete (all gates green)
- **Source map:** `Screenbox/Package.appxmanifest`, `Screenbox/Assets/**` icons, `LICENSE`, `PRIVACY.md`,
  `docs/PROJECT_STRUCTURE.md`, Linux runtime environment (bundled Cone VLC 4 dev libs for local tests; release should
  target a documented supported libvlc version range, preferably libvlc 3.0.x matching upstream LibVLC.UWP 3.0.24 and/or
  validated 4.x), `packaging/` created earlier (desktop file, test install scripts).

### Tasks
1. **T10.1.1 Release build reproducibility** — finalize `Cargo.toml` release profile (thin LTO, codegen-units=1,
   panic=abort, strip), `--locked` builds with committed `Cargo.lock`; `scripts/build-release.sh` producing
   `target/release/screenbox` + `.debug` symbols optionally; reproducible environment notes (rustc version, profile);
   binary size baseline vs budget (< ~30–40 MB target, record actual) in `context/performance.md`.
2. **T10.1.2 Native packages** —
   - Install layout: `/usr/bin/screenbox`, `/usr/lib/screenbox/` helpers if any, `/usr/share/applications/screenbox.desktop`,
     `/usr/share/metainfo/org.screenbox.Screenbox.metainfo.xml` (AppStream: summary/description localized, screenshots
     from docs, launchable, content ratings? license GPL-3.0-only, developer), icons in hicolor sizes, MIME XML if any,
     `LICENSE`/`THIRD_PARTY.md`/copyright.
   - Provide a simple `Makefile`/`install.sh` with `DESTDIR` support + packaging recipes: Debian (`debian/` or
     `nfpm.yaml` generating .deb), Arch `PKGBUILD`, Flatpak manifest (org.freedesktop.Platform, bundle libvlc or
     use shared-modules `libvlc`? document; Wayland socket, DRI device, MPRIS/portal permissions), AppImage recipe
     (linuxdeploy + libvlc bundling/plugin path via launcher script `AppRun` setting `VLC_PLUGIN_PATH`/`SCREENBOX_LIBVLC_DIR`).
   - Decide primary documented install method (e.g., native package + Flatpak/AppImage artifacts produced by scripts),
     ensure every recipe references exact build steps.
3. **T10.1.3 libvlc runtime strategy** — finalize loader search order + plugin path discovery and runtime diagnostics
   (`screenbox --check-runtime` printing found libvlc path/version/plugin dir/codecs/VA-API availability, exit code);
   document dependency on libvlc 3.x/4.x compatibility and plugin modules required (video output, audio output, codecs,
   demuxers); package bundling for Flatpak/AppImage; script `scripts/check-runtime.sh`; test on this machine with Cone
   libvlc and via env override to simulate missing (clear error message + GUI dialog if app launch fails).
4. **T10.1.4 Packaging verification** — build artifacts in CI/local; install into a clean prefix (`DESTDIR=/tmp/pkg`
   plus run with `LD_LIBRARY_PATH`/env or in a minimal container if available); run `desktop-file-validate`, appstreamcli
   validate (if installed; else schema checks), MIME association via `gio`; smoke test from installed path: launch,
   play fixture, MPRIS, file association opens app; verify uninstall leaves user config/data untouched; checksums of
   artifacts; record artifact paths/sizes/hashes in `context/batch-log.md`.
5. **T10.1.5 Release CI workflow** — `.github/workflows/release.yml` (tag-triggered): build, test gate references,
   package, validate, upload artifacts/checksums; reproducible notes in `docs/BUILDING.md`.

### Rust deliverables
- `packaging/{screenbox.desktop,org.screenbox.Screenbox.metainfo.xml,icons/,nfpm.yaml,Pkgfile/PKGBUILD,flatpak/,appimage/}`,
  `scripts/{build-release.sh,install.sh,check-runtime.sh}`, `--check-runtime` flag, `.github/workflows/release.yml`,
  `docs/BUILDING.md`, `reports/packaging.md`.

### Verification gate
- Release binary builds from clean `--locked` build; installed tree validation passes (desktop/metainfo/MIME/icons);
  installed smoke E2E passes (launch, play, MPRIS, file activation) from the packaged install; missing-libvlc path emits
  clear diagnostic; artifact sizes/hashes recorded; Flatpak/AppImage/deb/PKGBUILD recipes each build successfully on this
  machine (or documented exact blocker with evidence).

### Handoff & context updates
- `context/performance.md`: binary size + package sizes; `context/playback.md`: runtime dependency/plugin docs;
  `context/batch-log.md`: entry; `handoff/CURRENT.md`: promote P10-B2.

---

## P10-B2 — Documentation, migration notes & closeout

- **Depends on:** P10-B1
- **Source map:** all `context/*.md`, `handoff/*.md`, `PLAN.md`, parity matrix, `tests/PORTING_MATRIX.md`,
  `reports/*`, upstream `README.md`/`docs/*` for comparison, `LICENSE`, `PRIVACY.md`.

### Tasks
1. **T10.2.1 User documentation** — `docs/README.md` (what it is, Linux port of Screenbox, feature list, differences
   from Windows version, supported formats/protocols as actually verified, system requirements, hardware decode notes),
   `docs/KEYBINDINGS.md` (full accelerator table generated from the registry snapshot, Linux differences),
   `docs/TROUBLESHOOTING.md` (libvlc discovery, `--check-runtime`, plugin paths, codecs, Wayland/X11 notes, PiP/casting
   limitations, visualizer notes), `docs/MIGRATION_FROM_WINDOWS.md` (can copy media/playlists: legacy JSON import supported
   from copied files? DB schema-compatible copy caveats with Windows paths unresolved → remapped? Settings keys recreate
   defaults; M3U export/import; no automatic transfer tool).
2. **T10.2.2 Developer documentation** — `docs/ARCHITECTURE.md` (rendered from context/architecture.md + crate graph),
   `docs/CONTRIBUTING.md` (build/test/E2E/bench/golden commands, crate dependency rules, ADR process, code style,
   commit conventions), `docs/TESTING.md` (unit/integration/E2E harness usage incl. input injection and fixtures),
   `scripts/README.md` final; ensure every script has `--help` + docs.
3. **T10.2.3 Parity sign-off matrix** — produce final `reports/PARITY.md` from the 24-row feature matrix: status
   (full/partial/platform-substitute), evidence links (tests/E2E/golden/bench), list of documented platform differences
   (Lively→visualizer/wallpaper equivalent, SMTC→MPRIS, Xbox/gamepad dropped, Windows indexer→filesystem+cache, WinRT
   tokens→paths, casting capabilities dependent on libvlc discoverer, etc.); get explicit approval/record of residual
   gaps in handoff.
4. **T10.2.4 Final verification sweep** — fresh clone/build from workspace state: `scripts/ci.sh` (fmt/clippy/deps/tests/
   doc), full E2E suite, benchmarks check against baselines, fuzz regression corpus quick run, packaging validation;
   archive summary outputs to `reports/final/`; update all context files with final verified facts and ensure
   `CONTEXT.md` index is accurate; ensure LICENSE (GPL-3.0-only), NOTICE/THIRD_PARTY complete.
5. **T10.2.5 Closeout** — update all phase handoffs to DONE where applicable, `BATCH_INDEX.md` all `DONE` (or explicit
   `BLOCKED` with reason for anything unfinished), write final `handoff/CURRENT.md` stating project complete and how to
   resume maintenance (where to start for bug fixes/features); tag release in git; summarize deliverables to user.

### Rust deliverables
- Final docs under `docs/`, `reports/{PARITY,final/*}.md`, finalized handoff/context files, release tag.

### Verification gate
- Fresh-build checklist passes end-to-end from written docs alone (someone following `docs/BUILDING.md`/`CONTRIBUTING.md`
  succeeds); PARITY.md covers all 24 feature rows with evidence; all context/handoff files consistent and final; license
  files present; no stale `IN_PROGRESS`/`PENDING` entries without documented reason.

### Handoff & context updates
- Finalize all handoff ledgers and context files; `handoff/CURRENT.md` = maintenance mode handoff; final entry in
  `context/batch-log.md`.
