# Phase U11 — Verification & hardening

**Part:** III (closeout) · **Status:** PENDING · **Depends on:** U0..U10
**Upstream spec:** the whole upstream UI and app behaviour, plus the platform surfaces completed in U10.

**Goal:** prove the whole app, not just its parts: full suite, E2E matrix, a11y/i18n audit, performance, environments,
and the acceptance dossier draft. No new features in this phase.

**Exit criteria:** every gate below passes or is an approved deviation; the acceptance dossier is ready for user
sign-off in U12.

| Batch | Name | Depends on | Status |
|---|---|---|---|
| U11-B1 | Full test suite & coverage gate | U0..U10 | PENDING |
| U11-B2 | Injected-input & scenario E2E matrix | U11-B1 | PENDING |
| U11-B3 | Accessibility & i18n audit | U11-B1 | PENDING |
| U11-B4 | Performance & memory verification | U11-B1 | PENDING |
| U11-B5 | Cross-environment matrix | U11-B1 | PENDING |
| U11-B6 | Acceptance dossier | U11-B1..B5 | PENDING |

---

## U11-B1 — Full test suite & coverage gate

- Run every test: unit, property, kittest, integration, regression, platform.
- Traceability: 100 % of contract items have a passing test or an approved deferral.
- Coverage is measured against contract items per level, not line coverage.
- Mutation sampling: disable N behaviours across components, confirm tests fail, restore (record N and results).
- Zero ignored tests without a recorded reason.
- **Gate:** traceability 100 %, mutation sample passes, suite green.

## U11-B2 — Injected-input & scenario E2E matrix

- Full gallery pass: every component page driven by pointer, keyboard, gamepad, hold and drag where supported.
- App scenarios: startup, library browse, play video/audio, queue, settings change, search, notification, shutdown,
  file activation, single instance, MPRIS transport, network stream fixture, display inhibit.
- Record the scenario list and each transcript.
- **Gate:** every scenario passes on headless Xwayland `:9`; Wayland marker smoke clean; deferred cells listed.

## U11-B3 — Accessibility & i18n audit

- AccessKit tree walk of every page/control: roles, names, values, states, focus order, live regions.
- Keyboard-only pass over every page.
- High-contrast pass.
- String audit: no hardcoded UI strings; every string resolves from the resource pipeline; long-string layout.
- **Gate:** zero unapproved a11y defects; i18n audit clean.

## U11-B4 — Performance & memory verification

- Frame budget for 10k-row lists, page transitions and playback OSD.
- Allocation gate for paint paths.
- Memory growth over a 10-minute soak with page navigation and playback.
- Record numbers in `context/performance.md`; regressions over 10 % block.
- **Gate:** numbers recorded and within budget or approved deviation.

## U11-B5 — Cross-environment matrix

- Themes: light/dark/high contrast.
- Scales: 100/200 %.
- Window widths: expanded/compact/minimal.
- Platforms: X11 headless, Wayland (headless wlroots/Hyprland where runnable).
- Compositors: Hyprland (tiling), sway/wlroots; GNOME/KDE where available.
- Portals/desktop: portal present and portal absent (fallback path).
- Audio: PipeWire, PulseAudio, ALSA fallback.
- Reduced motion, fast animations.
- Every deferred matrix cell listed with the environment that can run it.
- **Gate:** matrix complete or explicitly deferred.

## U11-B6 — Acceptance dossier

- Re-derive the final checklist from contracts and phases (never copy the old ledger).
- Fill the dossier: contracts done, deviations, deferred items, test totals, performance numbers, platform capability
  matrix, open risks.
- **Gate:** dossier reviewed and ready for U12-B4 sign-off.

---

## Phase U11 gate

All batches DONE; dossier ready; downstream U12 unblocked.