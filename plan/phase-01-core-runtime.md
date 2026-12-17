# Phase 1 — Core Runtime: Models, State, Messaging, Registry

**Goal:** port the engine-neutral foundation of `Screenbox.Core` (models, enums, observable state, collection
behavior, typed messaging, dispatcher/timers, DI-equivalent service registry, logging/lifecycle) with no UI,
libvlc, or SQLite dependency. Everything later depends on this phase.

**Phase exit criteria:** all domain models/enums/DTOs compile with serialization golden tests; reactive state and
collections match `BulkObservableCollection`/ObservableCollection semantics; all 33 message types have typed
equivalents; service registry resolves the full graph in a test mirroring `ServiceHelpersTests`; no forbidden
dependencies (`scripts/check-deps.sh`).

| Batch | Name | Depends on | Status |
|---|---|---|---|
| P1-B1 | Domain models & enums | P0-B3 | DONE |
| P1-B2 | Reactive state, collections & messaging | P1-B1 | DONE |
| P1-B3 | Service registry, lifecycle & diagnostics | P1-B2 | DONE |

---

## P1-B1 — Domain models & enums

- **Status:** DONE (2026-12-16)
- **Depends on:** P0-B3
- **Source map:** `Screenbox.Core/Models/**` (27 files: `MediaInfo`, `MusicInfo`, `VideoInfo`, `IMediaProperties`,
  `MediaMetadata`, `ChapterInfo`, `LanguageInfo`, `MusicLibrary`, `VideosLibrary`, `MediaPlaybackProgress`,
  `MusicCacheRecordDto`, `VideoCacheRecordDto`, `RawCacheLoadResultDto`, `RawMediaRecordDto`, `PlaylistRecordDto`,
  `RecentEntryDto`, `PlaylistThumbnailItem`, `PositionChangedResult`, `QueueOrigin`, `QueueSession`,
  `ShuffleBackup`, `PlaybackNavigationResult`, `Renderer`, `SearchResult`, `SearchSuggestion`, `SqlParameterDto`,
  `Serialization/CoreJsonContext.cs`), `Screenbox.Core/Enums/*` (15 files: `AlbumSortOrder`, `MediaPlaybackType`,
  `MediaProperty`, `NotificationKind`, `NotificationLevel`, `PlaybackActionKind`, `PlaybackCommandKind`,
  `PlayerVisibilityState`, `RecentItemKind`, `SearchSuggestionType`, `SettingsOptions`, `SongSortOrder`,
  `TrackNavigationDirection`, `TrackPickerDisplayMode`, `WindowViewMode`).

### Tasks
1. **T1.1.1 Port all 15 enums** with exact discriminants/numeric values where persisted or serialized (MediaPlaybackType,
   RecentItemKind, NotificationKind/Level, sort orders, etc.). Use `#[repr(i32)]`/`serde_repr` where DB columns store
   integers; verify against `DatabaseService` SQL bindings.
2. **T1.1.2 Port models** as plain Rust structs/enums with `serde` derives; preserve nullable semantics
   (`Option<T>`), defaults, and computed fields:
   - `MediaInfo` (base + `MusicProperties` / `VideoProperties`, `MediaPlaybackType`, `Duration`, `Title`,
     `Subtitle`, `Producers`, `Writers`, `Year`, `DateAdded`, bitrate, dimensions), `MusicInfo`, `VideoInfo`;
   - containers: `MusicLibrary` (`Songs`, `Albums`, `Artists`, `UnknownAlbum`, `UnknownArtist`, `Empty`),
     `VideosLibrary` (`Videos`, `Empty`) — immutable snapshots replaced atomically;
   - queue/session: `QueueSession`, `QueueOrigin`, `ShuffleBackup`, `PlaybackNavigationResult`,
     `PositionChangedResult`, `MediaMetadata`, `ChapterInfo`;
   - persistence DTOs: `RawMediaRecordDto`, `MusicCacheRecordDto`, `VideoCacheRecordDto`, `RawCacheLoadResultDto`,
     `PlaylistRecordDto`, `RecentEntryDto`, `MediaPlaybackProgress`, `PlaylistThumbnailItem`;
   - search/renderer: `SearchResult`, `SearchSuggestion`, `Renderer`, `LanguageInfo`.
3. **T1.1.3 JSON serialization parity** — replace `CoreJsonContext` with serde structs; preserve exact JSON field
   names/casing/enums used by legacy playlist files and any external format. Add golden JSON fixtures for every
   DTO (including legacy playlist JSON from upstream tests) and round-trip tests.
4. **T1.1.4 Unit-conversion helpers used by models** — ticks↔TimeSpan (`TimeSpan.Ticks` 100 ns), microseconds↔ms
   (`VlcMediaPlayer` helpers), `DateTimeOffset` for `DateAdded`/`LastPlayed`/`LastUpdated` (store epoch as upstream
   does — inspect exact SQL encoding during P3-B2 and keep type comments).
5. **T1.1.5 Derive/equality semantics audit** — `QueueOrigin.GetEntryId()` normalization (case-insensitive file
   paths vs ordinal URIs), record equality on `QueueSession`/container identity (reference identity concept via
   `Arc`/ids — finalize in P5-B3), `ShuffleBackup` semantics. Port pure methods from models (e.g. `QueueOrigin`
   constructors `ForPlaylist`, `ForAlbum`, etc.) with tests.

### Rust deliverables
- `crates/screenbox-core/src/enums.rs`, `models/*.rs`, `dto.rs`, `models/serialization` tests + golden fixtures
  under `tests/fixtures/json/`.

### Verification gate
- `cargo test -p screenbox-core` covers enum numeric mapping, golden JSON round-trips (legacy playlist JSON
  fixture from upstream tests), `QueueOrigin` dedupe-key tests, library `Empty` invariants.
- `scripts/check-deps.sh` confirms `screenbox-core` has no VLC/UI/DB deps.

### Handoff & context updates
- `context/architecture.md`: model module map, tick/time conventions, DTO naming.
- `context/batch-log.md`: P1-B1 entry with exact DTO/JSON discoveries.
- `handoff/CURRENT.md`: promote P1-B2.

---

## P1-B2 — Reactive state, collections & messaging

- **Status:** DONE (2026-12-16)
- **Depends on:** P1-B1
- **Source map:** `Screenbox.Core/Contexts/**` (12 files), `Screenbox.Core/Helpers/BulkObservableCollection.cs`,
  `Observed*`/`Observable*` helpers, `CollectionExtensions.cs`, `MessengerExtensions.cs`,
  `DispatcherQueueExtensions.cs`, `Screenbox.Core/Messages/*.cs` (33 files), `Screenbox.Core.Tests/Helpers/
  BulkObservableCollectionTests.cs`, `DispatcherQueueTests.cs`, `Contexts/*Tests.cs`.

### Tasks
1. **T1.2.1 Observable state primitives (`screenbox-core::state`)**
   - Implement a `Observable<T>`/property-notification model equivalent to CommunityToolkit `ObservableRecipient`
     + `[ObservableProperty]` + `[NotifyPropertyChangedFor]` + `[NotifyPropertyChangedRecipients]`: property reads,
     `set` returning change, listeners, broadcast via message bus, value equality checks (avoid no-op notifications).
   - Implement programmatic property/field structs for Contexts with the same semantics:
     `PlayerContext`, `PlayQueueContext`, `LibraryContext`, `PlaylistsContext`, `RecentContext`, `CastContext`,
     `WindowContext`, and the 4 Settings contexts (`General/Library/Playback/PlayerSettingsContext`) with the exact
     property lists and default values (settings keys finalized in P3-B3; keep typed accessors ready).
   - `Timers`: `DispatcherTimer` equivalent (`after`, repeating, pause/resume/cancel) usable from UI loop and tests
     with a deterministic clock (tokio time in tests); needed for opening timer, controls visibility delay, OSD
     message/badge timers, play/pause hold timer.
2. **T1.2.2 Collection behavior**
   - Implement `BulkObservableCollection<T>` equivalent: batch add/remove/reset with a single reset notification and
     exact upstream semantics (read `BulkObservableCollection.cs`; tests exist in `BulkObservableCollectionTests.cs`);
     back it with `Vec<T>` + `range` change events (insert/remove/move/replace/reset) enough for virtualized UI.
   - Port `CollectionExtensions`, `ListGrouping`/`ObservableGroup`/`AlbumMediaGroup` data structures (`ObservableAlbumGroup`,
     `ObservableArtistGroup`, `ObservableMediaGroup`) in P2-B5; keep the change-event interface ready here.
3. **T1.2.3 Typed messaging (`screenbox-core::messaging`)**
   - Implement a broker supporting: broadcast messages (fire-and-forget), value-changed messages (old/new),
     request/response oneshot replies, async requests (question dialog), collection responses (`SuspendingMessage`
     returns tasks to await), recipient registration with scoped lifetimes (prevent leaks; tests).
   - Port all 33 message types 1:1 with exact payloads:
     `ChangeAspectRatioMessage`, `ChangePlaybackRateRequestMessage`, `ChangeTimeRequestMessage`,
     `ChangeVolumeRequestMessage`, `ClearQueueMessage`, `CloseNotificationMessage`, `CriticalErrorMessage`,
     `DragDropMessage`, `LoginDialogRequestMessage`, `NavigationViewDisplayModeRequestMessage`,
     `NotificationMessage`, `OverrideControlsHideDelayMessage`, `PlayerControlsVisibilityChangedMessage`,
     `PlayerOsdUpdateMessage`, `PlayMediaMessage`, `QuestionDialogRequestMessage`,
     `QueueCanNavigateChangedMessage`, `QueueCurrentItemChangedMessage`, `QueuePlaybackStateChangedMessage`,
     `QueueRequestMessage`, `QueueSessionStartedMessage`, `RefreshFolderMessage`, `RepeatModeChangedMessage`,
     `ResetPlaybackSessionMessage`, `SetQueueMessage`, `SettingChangedMessage`, `SuspendingMessage`,
     `TimeChangeOverrideMessage`, `TogglePlayerVisibilityMessage`, `TogglePlayPauseMessage`,
     `TrackNavigationMessage`, `UpdateMediaOptionsMessage`, `VisualizerChangedMessage` (plus any request/response
     variants introduced by `QueuePlaybackStateRequestMessage`/`PropertyChangedMessage<T>` in source — audit all
     files and record the exact count/table in context).
4. **T1.2.4 Dispatcher abstraction**
   - `Dispatcher` trait/struct: `invoke_sync(FnOnce)` queued to UI thread (winit user-event proxy in app), plus a
     `TestDispatcher` for deterministic tests. **Only synchronous closures** cross the dispatcher (upstream
     ADR-0003). Background tasks never block UI; async operations live in coordinator/service futures.
5. **T1.2.5 Tests** — port `BulkObservableCollectionTests`, `DispatcherQueueTests` (ordering, nested invokes,
   cancellation), context notification tests (`RecentContextTests`, `SettingsContextTests` basics), message bus
   tests (request/response, collection responses, unsubscribe).

### Rust deliverables
- `crates/screenbox-core/src/state/`, `collections.rs`, `messaging.rs`, `messages/*.rs`, `dispatch.rs`,
  `testing/` fakes (`TestDispatcher`, `TestClock`).

### Verification gate
- Ported tests for `BulkObservableCollection`, dispatcher ordering, message request/response and recipient cleanup
  pass under `cargo test -p screenbox-core`.
- Stress test: 100k collection events + 10k message dispatches in ≤ 100 ms on reference machine (test timing logged,
  not brittle in CI; use a surrounding benchmark script for the actual gate).
- No `async` closure accepted by dispatcher API (compile-time/API check).

### Handoff & context updates
- `context/architecture.md`: state/messaging API summary with examples, exact message inventory counts.
- `context/batch-log.md`: P1-B2 entry.
- `handoff/CURRENT.md`: promote P1-B3.

---

## P1-B3 — Service registry, lifecycle & diagnostics

- **Status:** DONE (2026-12-17)
- **Depends on:** P1-B2
- **Source map:** `Screenbox.Core/Common/ServiceHelpers.cs`, `Screenbox.Core.Tests/Services/ServiceHelpersTests.cs`,
  `Screenbox.Core/Helpers/DefaultLogging.cs`, `Screenbox.Core/Helpers/SystemInformation.cs`,
  `Screenbox.Core/Common/IContentFrame.cs`, `IDialog.cs`, `IPropertiesDialog.cs`, `IStringKey.cs`,
  `NavigationMetadata.cs`, `Screenbox/Services/ITelemetryService.cs`, `SentryTelemetryService.cs`.

### Tasks
1. **T1.3.1 Registration graph** — mirror `ServiceHelpers.PopulateCoreServices` as an explicit `AppServices` builder
   (no runtime reflection): register 31 ViewModel constructors (transient except `CommonViewModel`,
   `PlaybackSessionViewModel`, `VolumeViewModel` singleton), 12 Contexts (singleton), 4 Coordinators + buffer
   manager + progress tracker (singleton), 17 services (singleton), 4 factories. Keep interface/impl separation
   (traits + `Arc<dyn Trait>` or generic wiring) and constructor injection only; no global service locator.
2. **T1.3.2 Lifecycle & shutdown** — startup order (DB initialize → settings load → playback services → contexts →
   coordinators start → background library/playlist/recent loads), graceful shutdown/suspension (`SuspendingMessage`
   equivalent: flush playback progress, recent, playlists, DB WAL checkpoint), re-entrancy-safe coordinator
   `dispose` order; cancellation tokens for background jobs.
3. **T1.3.3 Logging, tracing & diagnostics** — replace `Microsoft.Extensions.Logging` + Sentry with local
   `tracing` (structured logs, file/stdio sinks; opt-in telemetry off by default to respect `PRIVACY.md` policy —
   inspect upstream Sentry usage & secrets; record decision in context). Support E2E markers (`SBX_E2E` log lines,
   see P0-B4). Panic hook that logs + flushes state; no silent `catch {}` swallowing (map upstream patterns to
   logged errors where behaviorally safe).
4. **T1.3.4 Error model** — crate-level error enums (`thiserror`) at service boundaries; UI-friendly error
   messages via resource keys (`IStringKey` equivalent); map `VLCException`-style critical errors (e.g., no GPU
   device → `CriticalErrorMessage`) to Linux equivalents (no GPU/adapter, libvlc load failure).
5. **T1.3.5 Port ServiceHelpersTests** — assert full registration graph resolves with fakes (no runtime services
   needed), singletons share identity, transients do not.

### Rust deliverables
- `crates/screenbox-core/src/runtime/{registry,lifecycle,errors}.rs`, `screenbox-app` wiring stub,
  `tracing` setup helper.

### Verification gate
- `cargo test -p screenbox-core` with `ServiceHelpersTests` equivalent passes.
- App binary starts a headless "services ready" path under test env, emits `SBX_E2E ready`, exits cleanly on
  shutdown request (no pending tasks/panic).
- `scripts/ci.sh` green.

### Handoff & context updates
- `context/architecture.md`: registry table (service → trait → impl crate), startup/shutdown sequence.
- `context/batch-log.md`: P1-B3 entry including upstream Sentry/privacy observation.
- `handoff/phase-01.md`: phase complete; `handoff/CURRENT.md`: promote P2-B1 (or P3-B1 in parallel if preferred;
  keep P2-B1 first per critical path).

### End Note
- Move to the next phase when phase 1 is compeleted. You don't need to ask to move to 2nd phase.
