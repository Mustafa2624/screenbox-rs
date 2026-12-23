# UI master plan

**Upstream spec:** `/home/zain/Projects/screenbox` @ `e267e222` (WinUI 3 / C#)
**Target:** `/home/zain/Projects/screenbox-rs` (egui / Rust)
**Status:** PROPOSED 2026-12-23

**This is the last plan.** It absorbs the remaining work of `plan/` phases 6-10; when U12 completes, the port is
complete. `COVERAGE-MAP.md` proves every old batch is DONE or absorbed.

## 1. The problem this plan solves

The old UI plan listed outcomes, not work units. The agent decided for itself what "a component" meant and when it
was finished, so it stopped as soon as the result looked like Screenbox. The result is measurable:

- Legacy P6 audit: 34 findings (11 confirmed, 23 suspected) across ~25 controls; acceptance ledger: 289 boxes
  unticked with the final checklist entirely unticked. (These files were removed from the tree on 2026-12-23; U0-B3
  recovers what it can and records the loss.)
- Phase 7 was started while the foundation it consumes is not accepted.

The fix is not "build it again". It is to make every UI requirement **derived, enumerated and evidenced** before
code is touched.

## 2. Principles

1. **Upstream is the only spec.** Every requirement cites upstream `file:line` or a `compare resemblance/` image.
2. **The unit of work is one component contract**, not a page or a phase.
3. **Scope is enumerated.** A contract lists anatomy, states, behaviours, data contract, accessibility, strings and
   tokens. The builder implements the list, no more and no less.
4. **Done is evidenced.** Every box names its evidence. No box is ticked from reading code.
5. **No invented behaviour.** Deviations exist only in writing with a reason.
6. **Contract first, code second, independent audit third.**
7. **Linux is the target, not an emulation of Windows.** Wayland first-class, X11 fallback. Windows-only chrome and
   APIs are replaced by Linux conventions and recorded as deviations. Windows-only extras that do not contribute to
   the app's function (Lively wallpaper, Xbox shell paths, taskbar/jump-list integration) are **not ported**: they get
   an out-of-scope deviation and no substitute unless the user asks. The cross-cutting checklist and the deviation
   register live in `LINUX-SPECIFIC.md`; every phase applies them.

## 3. Completion ladder (required level per component)

| Level | Name | Requirement | Evidence |
|---|---|---|---|
| L0 | Inventory | all upstream instances/variants found | usage list with `file:line` |
| L1 | Anatomy | sub-component tree matches upstream XAML hierarchy | anatomy table + Rust mapping |
| L2 | States | every VisualState group/state + theme resources + metrics | state table, each state observed |
| L3 | Interaction | every event handler/command: pointer, keyboard, gamepad, focus, popup, timers, drag, scroll | behaviour table + tests |
| L4 | Data | properties/events/bindings/ViewModel members, loading/empty/error, async/cancel | contract table + tests |
| L5 | A11y & i18n | AutomationPeer semantics, name/role/value, keyboard reachability, resource strings | AccessKit tree queries + string table |
| L6 | Merge-ready | L0–L5 pass, API stable, tests in owning crates, deviations documented | acceptance record + reviews |

A component consumed by a later phase must be L6 before that phase starts. Within a level, all-or-nothing.

## 4. How much to build

```
required_level(component) =
  L6  if a later phase consumes it
  L3  if it is visible in the foundation shell but not yet consumed
  L1  if it is only a placeholder for a platform-specific surface
```

- Take a component to L6 in one pass if several waves consume it.
- Raise a level at any time; lower it only with a written reason in the contract.
- No partial state tables, no "most behaviours".

## 5. Plan decomposition

The plan is recursive, and every level has the same rules:

```
phase (U0..U10)
  └ batch (U0-B1..)
      └ task (T-U0-B1-1..)
          └ contract item (assertion + upstream ref + evidence)
```

No leaf may be "implement component X". A leaf is an observable assertion, e.g. "NavigationView in Compact mode:
clicking the pane toggle opens the overlay pane above content with a scrim; light-dismiss closes it (upstream
NavigationView.xaml:NNN)".

## 6. Phases

| Phase | Name | Part | Batches | Exit intent |
|---|---|---|---|---|
| U0 | Reconciliation & contracts | I | 5 | every component has a contract and a required level; old findings triaged |
| U1 | Shell & navigation parity | I | 5 | NavigationView/TitleBar/CommandBar/page stack at L6 |
| U2 | Collections & item surfaces | I | 6 | lists/grids/items/SelectionBar/ScrollView at L6 |
| U3 | Inputs, menus & dialogs | I | 5 | all input/menu/dialog/button controls at L6 |
| U4 | Feedback, media & motion | I | 5 | InfoBar/progress/avatars/images/empty states/motion at L6 |
| U5 | Player surface | I | 6 | all player controls at L6 |
| U6 | Shell & startup integration | II | 5 | startup, shell bindings, notifications, activation wired |
| U7 | Library & discovery pages | II | 7 | Home/Videos/Music/Playlists/Search/Network/Queue pages |
| U8 | Player & settings pages | II | 5 | Settings, Player page, controls, menus, visualizer |
| U9 | Cross-surface integration | II | 5 | DnD, accelerators, window modes, platform UI, cross-page flows |
| U10 | Platform services completion | II | 6 | MPRIS2, desktop activation, network shares, casting, display inhibitor, platform E2E |
| U11 | Verification & hardening | III | 6 | full suite, E2E matrix, a11y, i18n, performance, environments, dossier |
| U12 | Release, packaging & final acceptance | III | 4 | release build, packaging recipes, docs, installed smoke, user sign-off |

## 7. Gates

- **Batch gate:** every contract item in the batch evidenced; tests green; audit findings closed; code and test
  reviews done.
- **Phase gate:** all batches DONE; cross-cutting checks for the phase pass or have approved deviations; user
  verification recorded (PASS/CORRECT requires tests *and* user verification).
- **Completion gate:** U12-B4 acceptance signed by the user. This is the end of the project; nothing is left
  outside `ui_plan/`.

## 8. Roles

## 8. Roles

Execution runs in River Pilot (`ui_plan/RIVER-PILOT.md`): one thread per role per contract, grouped in a phase warp.

| Role | Thread (role) | May not |
|---|---|---|
| Contract author | parity thread (extracts upstream truth) | invent behaviour, modify code |
| Builder | builder thread (owns the contract's worktree/branch) | exceed the contract, tick own boxes |
| UI auditor | `role: reviewer` (one-shot) | modify code |
| Code reviewer | `role: reviewer` | widen scope |
| Test auditor | `role: reviewer` | accept tests that don't prove behaviour |
| Upstream researcher | parity thread (extended scope) | work outside assigned scope |
| Coordinator | warp captain / Chief of Staff thread | implement without authorization |
| User | final acceptance via **Needs you** | — |

OpenCode-style subagent names (`individual-parity-checker`, `p6b2-problem-auditor`, `rust-code-reviewer`,
`test-quality-auditor`, `upstream-parity-researcher`) in the plan mean "a thread with that role".

## 9. Definition of done

- **Component DONE:** every mandatory box at its required level evidenced; zero open audit findings; reviews done.
- **Batch DONE:** all components in the batch DONE + batch test matrix complete.
- **Phase DONE:** all batches DONE + phase gate + user verification.
- **Project DONE:** `ui_plan/ACCEPTANCE.md` written and signed in U12-B4; packaged app smoke-tested; every deviation
  approved; no remaining work outside `ui_plan/`.