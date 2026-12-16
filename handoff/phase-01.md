# Handoff Ledger — Phase 1: Core Runtime (Models, State, Messaging, Registry)

Plan: `../plan/phase-01-core-runtime.md` · Active handoff: `CURRENT.md`

| Batch | Name | Status | Completed |
|---|---|---|---|
| P1-B1 | Domain models & enums | DONE | 2026-12-16 |
| P1-B2 | Reactive state, collections & messaging | IN_PROGRESS | — |
| P1-B3 | Service registry, lifecycle & diagnostics | PENDING | — |

---

## P1-B1 — Domain models & enums

- **Status:** DONE (2026-12-16)
- **Plan:** ../plan/phase-01-core-runtime.md#p1-b1---domain-models--enums

### What was done
Ported all 15 enum files (16 enums) and 27 model/DTO types from `Screenbox.Core/{Enums,Models}` into
`screenbox-core`, plus the two .NET value types they are built on (`TimeSpan`, `DateTimeOffset`), with exact
discriminants, defaults, equality and `System.Text.Json` semantics.

```
src/time/{mod,span,date_time}.rs         TimeSpan (100 ns ticks), DateTimeOffset (UTC ticks + offset)
src/enums/{mod,int_enum,media,notification,playback,recent,search,sort,ui}.rs
src/models/{mod,media,library,queue,dto,search,misc}.rs
tests/json_parity.rs                     + tests/fixtures/json/*.json (4 tracked fixtures)
```

### How it was done
- One `csharp_enum!` macro generates `#[repr(i32)]` enums with the C# discriminants, `ALL`/`COUNT`,
  `as_i32`/`from_i32`, `as_str`/`from_str_exact`, `Display`, `FromStr` and serde that writes the member name and
  reads a name or an integer (what `JsonStringEnumConverter` accepts). Unknown values are errors, not `Unknown`.
- `TimeSpan`/`DateTimeOffset` are newtypes over the exact .NET tick counts, so the SQLite `*_ticks` columns are the
  wire format; both write the `System.Text.Json` string forms and read more leniently than they write.
- Models upstream that reference view models are inverted: string parameters (`QueueOrigin::*`), generics
  (`MusicLibrary<S,A,R>`, `QueueSession<S>`, `SearchResult<S,A,B,P>`) and traits (`MediaRecordSource`, `QueueSlot`,
  `Located`) so P5-B3 instantiates them without touching the logic. Platform types are inverted the same way
  (`NeighboringFilesQuery`, engine-free `Renderer`, `SearchSuggestionData` replacing `object?`).

### Verification evidence
| Check | Result |
|---|---|
| `cargo test -p screenbox-core` | **79 tests** (70 lib + 9 parity), 0 failed |
| `cargo clippy --workspace --all-targets --all-features -- -D warnings` | clean |
| `RUSTDOCFLAGS='-D warnings' cargo doc -p screenbox-core --no-deps` | clean |
| `./scripts/check-deps.sh` | boundaries respected; core still depends on no workspace crate, no `unsafe` |
| `cargo deny check` | ok (new `uuid` dep is MIT OR Apache-2.0) |
| `./scripts/ci.sh` | **CI PASSED** |

Three bugs were found by the port itself: the civil-date conversion was off by 719 468 days (day 0 is `0001-01-01`,
so the shift is `+306`), the offset parser validated the wrong slice (`+05:30` failed), and
`TimeSpan::from_millis_f64(1.000_05)` must round half away from zero to `10 001` ticks.

### What should be done next
**P1-B2** is active — see `CURRENT.md`. Carry-forward: P2-B5 builds grouping keys on `MusicLibrary`; P3-B2 maps
`SqlValue` → rusqlite and `*_ticks` ↔ `TimeSpan`/`DateTimeOffset`; P3-B5 replaces `SearchSuggestionData`'s
placeholders; P4-B2 keys the buffer by `QueueSlot` identity; P4-B4 fills `Renderer`; P5-B3 instantiates the generics.
Also: `cargo::unused_dependencies` stays `allow` until **P1-B3**.

---

## P1-B2 — Reactive state, collections & messaging

- **Status:** IN_PROGRESS (started 2026-12-16)
- **Plan:** ../plan/phase-01-core-runtime.md#p1-b2---reactive-state-collections--messaging

### What is being done
The reactive runtime every layer above the domain model is written against: an `ObservableRecipient`-equivalent
state primitive, the 12 Contexts with exact upstream property lists and defaults, a clock-driven timer primitive,
`BulkObservableCollection<T>` with range change events, a typed message broker plus all 33 message types, and a
synchronous-only `Dispatcher` with a deterministic test implementation. No coordinator behaviour, no UI, no I/O.

### How it is being done
Tasks T1.2.1–T1.2.5. Audit `Screenbox.Core/Contexts/**` (12 files), `Helpers/{BulkObservableCollection,
CollectionExtensions,DispatcherQueueExtensions,MessengerExtensions}.cs`, `Messages/*.cs` (33 files) and the
corresponding tests **before** designing the primitives; port tests alongside each module; record the message
inventory table and the exact context defaults in `context/architecture.md`; treat source as authoritative over the
plan (P1-B1 already corrected one plan guess).

### What should be done next
Active — see `CURRENT.md`.

---

## P1-B3 — Service registry, lifecycle & diagnostics

- **Status:** PENDING · **Plan:** ../plan/phase-01-core-runtime.md#p1-b3---service-registry-lifecycle--diagnostics

### What is being done
Mirror `ServiceHelpers.PopulateCoreServices` as explicit constructor-injection wiring, define startup/shutdown
lifecycle, tracing/logging (privacy-preserving, opt-in telemetry), error model, and port `ServiceHelpersTests`.

### How it is being done
Planned tasks T1.3.1–T1.3.5: registry table (31 VMs, 12 contexts, coordinators, 17 services, 4 factories), suspend/
shutdown hooks, `tracing` setup, `SBX_E2E` markers, critical error mapping.

### What should be done next
After P1-B2: build registry + lifecycle tests, headless `SBX_E2E ready` startup check; record upstream Sentry/privacy
observation; P1 complete → promote P2-B1.
