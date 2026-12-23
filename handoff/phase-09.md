> **Authority note (2026-12-23):** historical ledger. P6 delivered (acceptance re-verified by `ui_plan` U0–U5);
> P7–P10 are frozen and superseded by `ui_plan/` (see `ui_plan/COVERAGE-MAP.md`). Live status lives in
> `ui_plan/LEDGER.md` and `handoff/CURRENT.md`.

# Handoff Ledger — Phase 9: Verification, E2E, Performance & Hardening

Plan: `../plan/phase-09-verification-hardening.md` · Active handoff: `CURRENT.md`

| Batch | Name | Status | Completed |
|---|---|---|---|
| P9-B1 | Full test-suite port & coverage gate | PENDING | — |
| P9-B2 | Manual-input E2E suite (no visual goldens) | PENDING | — |
| P9-B3 | Performance & memory verification | PENDING | — |
| P9-B4 | Stability, fuzzing, accessibility & i18n audit | PENDING | — |

---

## P9-B1 — Full test-suite port & coverage gate

- **Status:** PENDING · **Plan:** ../plan/phase-09-verification-hardening.md#p9-b1---full-test-suite-port--coverage-gate
- **What:** Complete the 273-test / 40-class port matrix (`tests/PORTING_MATRIX.md`), add Rust-native threading/drop/
  property tests, measure coverage with `cargo llvm-cov` (gate ≥80% lines overall, ≥90% core/media/db/vlc logic), test hygiene.
- **How:** tasks T9.1.1–T9.1.5; script extracts upstream test inventory; port remaining VM/service tests using existing
  fakes; `cargo nextest run --workspace --all-features`; coverage script.
- **Next:** after P4–P7 complete → fill matrix, port remaining classes, verify all mapped tests + coverage gate, record
  test commands in `context/testing-and-input.md`, promote P9-B2.

## P9-B2 — Manual-input E2E suite (no visual goldens)

- **Status:** PENDING · **Plan:** ../plan/phase-09-verification-hardening.md#p9-b2---manual-input-e2e-suite--visual-goldens
- **What:** Complete scenario catalog per parity matrix (keyboard-only & mouse-only journeys, DnD, multi-instance,
  200% DPI, compact width, empty/error states; English only — no RTL locale), visual regression system with tolerances/HTML diff/reviewed update flow,
  hardened runner + reports; run on X11/Xwayland and Wayland twice consecutively.
- **How:** tasks T9.2.1–T9.2.5 using `scripts/input_inject.py` (XTEST shared with `DISPLAY=:0`), `scripts/screenshot.sh`,
  `tests/e2e/runner.py`, `tests/golden/`; log markers not sleeps; isolated XDG dirs.
- **Next:** after P7 + P0-B4 → audit matrix coverage, add missing scenarios/goldens, run backends, fix flaky/failed,
  document catalog in `context/testing-and-input.md`, promote P9-B3.

## P9-B3 — Performance & memory verification

- **Status:** PENDING · **Plan:** ../plan/phase-09-verification-hardening.md#p9-b3---performance--memory-verification
- **What:** Final bench harness (cold/warm startup, idle/playback/4K RSS/PSS, 10k list fps, library scan 10k, search 50k,
  soak/leak slope, FD/thread/handle stability, allocation counts, input→OSD latency), run against `PLAN.md` budgets, fix
  misses or record approved waivers, publish `reports/performance.md` + baselines wired into CI.
- **How:** tasks T9.3.1–T9.3.5 using `scripts/bench.py`, counting allocator feature, `/proc` sampling, release profile.
- **Next:** after P9-B1/B2 → implement harness checks, run full baseline matrix, triage fixes, record final tables in
  `context/performance.md`, promote P9-B4.

## P9-B4 — Stability, fuzzing, accessibility & i18n audit

- **Status:** PENDING · **Plan:** ../plan/phase-09-verification-hardening.md#p9-b4---stability-fuzzing-accessibility--i18n-audit
- **What:** `cargo-fuzz`/proptest on parsers + DB corruption, 2h+ soak/adverse conditions (slow library, permission denied,
  removed media, stream drop, audio device loss, surface loss, DB locked, disk full), keyboard-only/AccessKit/contrast/
  reduce-motion accessibility audit, hardcoded-string grep gate + key fallback tests (English only — no pseudo-loc/RTL),
  security/privacy review, `reports/audit.md`.
- **How:** tasks T9.4.1–T9.4.6; fuzz targets + committed corpus; soak scripts; `cargo deny
  check`/`cargo audit`; fix issues and reopen earlier batch entries if functional bugs found.
- **Next:** after P9-B1/B2/B3 → run audits, fix, re-run affected gates, document final i18n/testing facts, Phase 9
  complete → promote P10-B1.
