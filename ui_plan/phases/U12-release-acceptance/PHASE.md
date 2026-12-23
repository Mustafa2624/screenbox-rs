# Phase U12 — Release, packaging & final acceptance

**Part:** III (closeout) · **Status:** PENDING · **Depends on:** U11
**Upstream spec:** none for packaging (Linux-native); app identity from `Screenbox/Package.appxmanifest`, assets,
strings and `docs/PROJECT_STRUCTURE.md`.

**Goal:** turn the verified app into a shippable, installed, documented product and record the final acceptance.
Completing this phase means the port is complete: feature parity, verified, packaged and accepted.

**Exit criteria:** release binary builds from a clean `--locked` checkout; every packaging recipe builds or has a
documented exact blocker; installed smoke E2E passes (launch, play, MPRIS, file activation); docs complete; final
acceptance signed by the user.

| Batch | Name | Depends on | Status |
|---|---|---|---|
| U12-B1 | Release builds, runtime strategy & diagnostics | U11 | PENDING |
| U12-B2 | Packaging recipes & install tree | U12-B1 | PENDING |
| U12-B3 | Documentation, migration notes & closeout | U12-B1 | PENDING |
| U12-B4 | Final acceptance | U12-B2, U12-B3 | PENDING |

---

## U12-B1 — Release builds, runtime strategy & diagnostics

- **Scope:** release profile, reproducible `--locked` build, libvlc loader search order and plugin path discovery,
  `--check-runtime` diagnostics, missing-libvlc clear error, artifact hashes.
- **Tasks:**
  1. Verify a clean release build.
  2. Finalize libvlc runtime loader and plugin discovery; test found/missing/wrong-version cases.
  3. Implement `--check-runtime` and document its output.
  4. Record artifact sizes/hashes in `reports/packaging.md`.
- **Gate:** clean build passes; runtime diagnostics correct for all three cases.

## U12-B2 — Packaging recipes & install tree

- **Scope:** `packaging/{screenbox.desktop,org.screenbox.Screenbox.metainfo.xml,icons/,nfpm.yaml,PKGBUILD,flatpak/,
  appimage/}`, `scripts/{build-release.sh,install.sh,check-runtime.sh}`, `Makefile`/`install.sh` with `DESTDIR`.
- **Tasks:**
  1. Produce Debian (nfpm), Arch (PKGBUILD), Flatpak and AppImage recipes (or exact documented blockers).
  2. Validate the installed tree: desktop file, metainfo, MIME, icons, binary, libs.
  3. Run the installed smoke E2E from the packaged tree: launch, play, MPRIS, file activation.
  4. Validate Flatpak sandbox permissions: Wayland socket, DRI, MPRIS, notifications, portals; document each.
5. Document the primary install method.
- **Gate:** each recipe builds on this machine or has an evidence-backed blocker; installed smoke passes.

## U12-B3 — Documentation, migration notes & closeout

- **Scope:** `docs/BUILDING.md`, user-facing README, migration notes (Windows → Linux differences, deviations),
  architecture/handoff closeout, `ui_plan/ACCEPTANCE.md` draft.
- **Tasks:**
  1. Write the build/run/install guide.
  2. Collect every approved deviation into one migration document.
  3. Update `context/**`, `handoff/CURRENT.md`, `BATCH_INDEX.md`.
- **Gate:** docs reviewed; no undocumented deviation.

## U12-B4 — Final acceptance

- Re-derive the final checklist from all contracts and phases (never copy the old ledger).
- Every item: pass or approved deviation.
- User reviews every UI surface (chat description, no screenshots) and signs off.
- Write `ui_plan/ACCEPTANCE.md`: date, commit, contracts done, deviations, deferred items, test totals, performance
  numbers, packaging artifacts, user sign-off.
- **Gate:** user sign-off; project complete.

---

## Phase U12 gate

All batches DONE; packaged install smoke-tested; acceptance record written and signed. **Completing U12 completes the
whole remaining project — nothing is left outside `ui_plan/`.**