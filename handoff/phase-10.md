> **Authority note (2026-12-23):** historical ledger. P6 delivered (acceptance re-verified by `ui_plan` U0–U5);
> P7–P10 are frozen and superseded by `ui_plan/` (see `ui_plan/COVERAGE-MAP.md`). Live status lives in
> `ui_plan/LEDGER.md` and `handoff/CURRENT.md`.

# Handoff Ledger — Phase 10: Packaging, Distribution & Closeout

Plan: `../plan/phase-10-packaging-release.md` · Active handoff: `CURRENT.md`

| Batch | Name | Status | Completed |
|---|---|---|---|
| P10-B1 | Release builds, packaging & distribution | PENDING | — |
| P10-B2 | Documentation, migration notes & closeout | PENDING | — |

---

## P10-B1 — Release builds, packaging & distribution

- **Status:** PENDING · **Plan:** ../plan/phase-10-packaging-release.md#p10-b1---release-builds-packaging--distribution
- **What:** Reproducible `--locked` release builds with LTO/strip/size baseline; install tree (`/usr/bin`, desktop entry,
  AppStream metainfo, hicolor icons, MIME); package recipes (deb via nfpm, Arch PKGBUILD, Flatpak manifest, AppImage) and
  install script with DESTDIR; libvlc runtime strategy (`--check-runtime`, loader search order, plugin paths, bundling);
  packaging validation + installed smoke E2E; release CI workflow.
- **How:** tasks T10.1.1–T10.1.5; validate with desktop-file-validate/appstreamcli/gio MIME; install to clean prefix and
  run smoke (launch/play/MPRIS/file activation); test missing-libvlc diagnostics via env override; record sizes/hashes.
- **Next:** after P9 complete → build release, create packaging recipes, validate installed package + missing-libvlc
  path, record artifacts in `context/batch-log.md` and sizes in perf context, promote P10-B2.

## P10-B2 — Documentation, migration notes & closeout

- **Status:** PENDING · **Plan:** ../plan/phase-10-packaging-release.md#p10-b2---documentation-migration-notes--closeout
- **What:** User docs (README, feature/platform differences, KEYBINDINGS generated from registry, troubleshooting,
  `MIGRATION_FROM_WINDOWS.md` covering DB copy caveats/M3U export-import/no auto-transfer), developer docs (ARCHITECTURE,
  CONTRIBUTING, TESTING, scripts README), final `reports/PARITY.md` evidence matrix for all 24 feature rows + approved
  platform differences, fresh-build final verification sweep, finalized context/handoff, maintenance-mode `CURRENT.md`,
  release tag.
- **How:** tasks T10.2.1–T10.2.5; run fresh clone/build ci + full E2E + bench check + fuzz corpus + packaging validation;
  archive reports/final; ensure all statuses DONE or explicitly BLOCKED with reasons.
- **Next:** after P10-B1 → write docs/parity, run final verification sweep from written instructions alone, finalize
  handoff/context and tag release; report deliverables to user.
