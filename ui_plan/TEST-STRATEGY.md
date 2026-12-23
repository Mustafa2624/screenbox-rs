# Test strategy

Goal: every contract item is proven by an automated test, and the test would fail if the behaviour were removed.
Rendering alone is never a proof.

## 1. Test taxonomy

| Level | Name | What it proves | Tooling |
|---|---|---|---|
| T0 | Traceability | every contract item has a test, every test names a contract item | `scripts/check_ui_traceability` |
| T1 | Unit | pure state machines, layout math, formatting, reducers, timers | `cargo nextest`, plain `#[test]` |
| T2 | Property | invariants over generated sequences (selection, focus, virtualisation ranges, state transitions) | `proptest`/`quickcheck` where already used |
| T3 | Widget / A11y | widget tree, AccessKit role/name/value/state, keyboard traversal, focus order, simulated egui input | `egui_kittest` |
| T4 | Injected-input E2E | real gallery/app driven through the `egui` MCP tools: pointer, keyboard, gamepad, hold, drag, timers | MCP + scenario scripts |
| T5 | Integration | component against real ViewModels/services with isolated XDG dirs and seeded databases | app-level tests |
| T6 | Cross-cutting matrix | theme/scale/input modality/motion/platform combinations | parametrised T3/T4 |
| T7 | Performance | frame budget, virtualization, allocation counters | project benchmarks |
| T8 | Regression | one test per defect, named after it | nextest |
| T9 | User acceptance | visual resemblance reviewed by the user (no screenshots created) | chat description |

## 2. What each contract level requires

| Level | Minimum automated tests | Supplementary |
|---|---|---|
| L1 Anatomy | T3: the widget tree exposes the expected roles/structure for every sub-component | T9 |
| L2 States | T1/T3: one test per state transition; T4 observation for visual states | T9 |
| L3 Interaction | T1/T2/T3: one test per behaviour row; T4 for pointer/keyboard/gamepad sequences | T6 |
| L4 Data | T1/T5: bindings, loading/empty/error, async cancellation | T4 |
| L5 A11y & i18n | T3: role/name/value/state queries; string table test | T6 |
| L6 Merge-ready | all of the above + T0 green + T8 for every fixed defect | audit |

Rules:

- Every contract item maps to at least one automated test at T1–T5 or T7. T4/T6/T9 may supplement but never replace.
- A batch gate requires T0 traceability at 100% for its contracts.
- If a behaviour is untestable in this environment (no Wayland compositor, no clipboard, no IME, no gamepad
  hardware), record it as `DEFERRED` with the reason and the environment that can test it later. Do not tick it.

## 3. Test case format

```
id:          u1_b1_navigationview_compact_overlay_light_dismiss
contract:    C-NAV-NavigationView-012
precondition: gallery page Navigation, window width 900 (compact), pane closed
steps:       1. click pane toggle  2. click scrim outside pane
expected:    pane open as overlay above content; light dismiss closes it; focus returns to toggle
evidence:    test pass + MCP transcript
```

## 4. Cross-cutting matrix (T6)

Every interactive component must be exercised across:

| Dimension | Values |
|---|---|
| Theme | light, dark, high contrast |
| Scale | 100 %, 200 % |
| Window width | expanded (>1057), compact (701–1057), minimal (<701) |
| Input | pointer, keyboard-only, gamepad, touch where supported |
| Motion | normal, reduced motion |
| Text | English, long strings, IME composition, RTL not supported upstream unless proven |
| Platform | X11 (headless Xwayland :9), Wayland (headless wlroots/Hyprland where runnable) |
| Compositor | Hyprland (tiling), sway/wlroots, GNOME/KDE where available |
| Portals/desktop | portal present, portal absent (fallback path) |
| Audio | PipeWire, PulseAudio, ALSA fallback (null sink in tests) |

Matrix cells that cannot run in this environment are listed as deferred, never silently skipped.

## 5. Anti-patterns (a test with one of these is rejected)

- Asserts only that a widget exists or renders.
- Asserts implementation details (private field values) instead of observable behaviour.
- Passes when the behaviour is removed (mutation check fails).
- Sleeps instead of waiting for a condition.
- Depends on another test's state or a shared mutable directory.
- Golden/snapshot only, with nothing comparing the golden.
- Tests a copy of the logic instead of the real component.
- Hides a failure behind `unwrap_or_default` or an ignored error.

## 6. Audit

The test-audit thread (`test-quality-auditor` role) audits each batch's tests before the batch gate. For every
component it samples at least
three tests and performs a mutation check: disable the behaviour, confirm the test fails, restore. Results go into
the batch's acceptance record. A failed audit blocks the batch.

## 7. Environments

- Automated: `cargo nextest` (unit/integration), `egui_kittest` (widget/a11y).
- Interactive: Widgets Gallery on headless Xwayland `:9` via the `egui` MCP tools; isolated XDG dirs; fast animations;
  `SCREENBOX_TEST` hooks for deterministic data.
- Wayland: marker smoke only unless a compositor is available.
- No screenshots, no visual goldens: visual states are described in chat for user review.

## 8. Traceability

Rust tests carry a `// contract: <ID>` annotation above them. `scripts/check_ui_traceability` (U0-B5) parses the
contract files and the test sources and fails when:

- a contract item has no test;
- a test names a contract item that does not exist;
- a ticked item's test is missing or ignored.

The script runs in the batch gate and in CI.