# Contract: C-<AREA>-<COMPONENT>

**Component:** `<upstream name>` -> `<Rust type/module>`
**Required level:** L<?> **Phase/batch:** U?/U?-B?
**Status:** DRAFT | LOCKED | IN_PROGRESS | AUDITED | DONE | REOPENED
**Owner of this file:** `individual-parity-checker` (author) / parent (lock) / auditor (findings)

## 1. Identity

| Field | Value |
|---|---|
| Upstream XAML | `path:line` |
| Upstream code-behind | `path:line` |
| Upstream ViewModel(s) | `path:line` |
| Screenbox.UI control | `path:line` |
| Rust files | `crates/...` |
| Substitutes / deviations | none / list |

## 2. Instances and placement (L0)

| # | Upstream usage | Page/feature | Variant | Rust usage |
|---|---|---|---|---|
| 1 | `file.xaml:line` | | | |

- [ ] All usages enumerated (grep command recorded)  evidence:

## 3. Anatomy (L1)

Upstream element tree -> Rust mapping:

| Upstream element | Parent | Rust component | Notes |
|---|---|---|---|
| | | | |

- [ ] Every upstream child element has a Rust counterpart or a documented substitute  evidence:

## 4. States (L2)

| Group | State | Upstream trigger | Expected visual/interaction | Rust mechanism | Evidence |
|---|---|---|---|---|---|
| CommonStates | Normal | | | | |
| CommonStates | PointerOver | | | | |
| CommonStates | Pressed | | | | |
| CommonStates | Disabled | | | | |
| FocusStates | ... | | | | |
| ... | | | | | |

- [ ] Every `VisualState` in every group is implemented and observed  evidence:
- [ ] Theme resources (light/dark/high contrast), metrics, typography, icons match  evidence:

## 5. Behaviours (L3)

| ID | Trigger | Upstream handler `file:line` | Expected result | Rust mechanism | Evidence |
|---|---|---|---|---|---|
| B1 | pointer click | | | | |
| B2 | keyboard Enter/Space | | | | |
| B3 | keyboard arrows | | | | |
| B4 | Escape | | | | |
| B5 | access key | | | | |
| B6 | gamepad | | | | |
| B7 | focus in/out | | | | |
| B8 | popup open/close | | | | |
| B9 | timer | | | | |
| B10 | drag/scroll | | | | |

- [ ] Every upstream event handler/command is mapped to a row  evidence:

## 6. Data contract (L4)

| Property/event/binding | Upstream | Consumer | Expected | Evidence |
|---|---|---|---|---|
| | | | | |

- [ ] Loading / empty / error states  evidence:
- [ ] Async and cancellation  evidence:

## 7. Accessibility (L5)

| Element | Role | Name | Value | Patterns | Evidence |
|---|---|---|---|---|---|
| | | | | | |

- [ ] AccessKit tree matches upstream AutomationPeer semantics  evidence:
- [ ] Keyboard reachable, focus order correct  evidence:

## 8. Strings (L5)

| Upstream resource key | en-US text | Upstream ref | Rust key |
|---|---|---|---|
| | | | |

- [ ] No hardcoded UI strings  evidence:

## 9. Visual tokens

| Token | Upstream resource ref | Value | Rust token |
|---|---|---|---|
| | | | |

## 10. Deferred / deviations

| Item | Reason | Owning phase | Approved by |
|---|---|---|---|
| | | | |

## 11. Checklist (grouped by level)

```md
### L0 Inventory
- [ ] ...  evidence:
### L1 Anatomy
- [ ] ...  evidence:
### L2 States
- [ ] ...  evidence:
### L3 Interaction
- [ ] ...  evidence:
### L4 Data
- [ ] ...  evidence:
### L5 A11y & i18n
- [ ] ...  evidence:
### L6 Merge-ready
- [ ] tests live in the owning crates  evidence:
- [ ] API documented for downstream phases  evidence:
```

## 12. Open questions (block the contract, not the code)

| # | Question | Why it matters | Resolved |
|---|---|---|---|
| 1 | | | no |