# Handoff Ledger — Phase 1: Core Runtime (Models, State, Messaging, Registry)

Plan: `../plan/phase-01-core-runtime.md` · Active handoff: `CURRENT.md`

| Batch | Name | Status | Completed |
|---|---|---|---|
| P1-B1 | Domain models & enums | IN_PROGRESS | — |
| P1-B2 | Reactive state, collections & messaging | PENDING | — |
| P1-B3 | Service registry, lifecycle & diagnostics | PENDING | — |

---

## P1-B1 — Domain models & enums

- **Status:** IN_PROGRESS (started 2026-12-16) · **Plan:** ../plan/phase-01-core-runtime.md#p1-b1---domain-models--enums

### What is being done
Port all 15 enums and 27 model/DTO types from `Screenbox.Core/Models` and `Screenbox.Core/Enums` into
`screenbox-core` with exact serialization/equality semantics and golden JSON fixtures.

### How it is being done
Planned tasks T1.1.1–T1.1.5: enum discriminants, model structs (MediaInfo/MusicInfo/VideoInfo, libraries, queue/session
models, cache/playlist/recent DTOs, search/renderer), serde parity for legacy playlist JSON, ticks/DateTime units,
`QueueOrigin` dedupe normalization.

### What should be done next
Active — see `CURRENT.md`. Port enums first (verify discriminants against `DatabaseService*.cs` SQL bindings), then
models/DTOs with golden JSON fixtures, then the pure helpers; run `cargo test -p screenbox-core`,
`scripts/check-deps.sh` and `./scripts/ci.sh`, update context and promote P1-B2. Phase 0 (P0-B1…P0-B5) is complete.

---

## P1-B2 — Reactive state, collections & messaging

- **Status:** PENDING · **Plan:** ../plan/phase-01-core-runtime.md#p1-b2---reactive-state-collections--messaging

### What is being done
Implement observable state primitives, Contexts, Timers, `BulkObservableCollection` semantics, typed message broker,
and the sync-only Dispatcher abstraction; port all 33 message types.

### How it is being done
Planned tasks T1.2.1–T1.2.5. Use upstream `Contexts/*`, `Helpers/BulkObservableCollection.cs`, `Messages/*`,
`DispatcherQueueExtensions.cs` and tests (`BulkObservableCollectionTests`, `DispatcherQueueTests`, context basics).

### What should be done next
After P1-B1: implement state primitives + collections, message broker, message inventory truth table (record exact
count/table in context), deterministic `TestDispatcher`/`TestClock`, port tests, verify gate, promote P1-B3.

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
