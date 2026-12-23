# Phase U6 — Shell & startup integration

**Part:** II (integration) · **Status:** PENDING · **Depends on:** U1 (shell L6), U4 (InfoBar), U5 (NotificationView)
**Upstream spec:** `Screenbox/App.xaml.cs` (`OnLaunched`, `OnFileActivated`), `Screenbox/Pages/MainPage.xaml.cs`,
`Screenbox.Core/ViewModels/{MainPage,Shell}ViewModel`, `Screenbox.Core/Services/**`, `Screenbox/Services/**`,
`Screenbox.Core/Helpers/ServiceHelpers.cs`.

**Goal:** the repaired UI wired into the real application: composition root, shell bindings, notifications, activation
and lifecycle. This is where the UI meets the app.

**Exit criteria:** U6 contracts DONE; startup E2E scenario passes; app launches to Home with real services; notifications
behave per upstream; clean shutdown with DB flush; no fake data in the production path.

| Batch | Name | Depends on | Status |
|---|---|---|---|
| U6-B1 | Composition root & service graph | U0 | PENDING |
| U6-B2 | Shell bindings & navigation service | U1-B1..B5 | PENDING |
| U6-B3 | Notifications | U4-B1, U5-B6 | PENDING |
| U6-B4 | Activation, CLI arguments & lifecycle | U6-B1 | PENDING |
| U6-B5 | Startup E2E scenario | U6-B1..B4 | PENDING |

---

## U6-B1 — Composition root & service graph

- **Upstream:** `App.xaml.cs`, `ServiceHelpers.cs`, `Screenbox.Core/Factories/**`.
- **Rust:** `screenbox-app::services`, `screenbox-core::runtime`.
- **Contract:** `C-INT-Composition` (L6).
- **Scope:** build the real service graph from the P1-B3 registry: XDG DB + migrations, settings stores/contexts,
  media/metadata services, PlayerService + playback contexts, coordinators (library/recent/playlist/queue), page and
  ViewModel services with upstream transient/singleton lifetimes, navigation service with the VM→page map, window
  service, notification service, opt-in telemetry.

### Tasks

1. **T-U6-B1-1** Map every upstream service registration and lifetime to the Rust registry.
2. **T-U6-B1-2** Startup order mirroring `App.OnLaunched`: root frame/theme -> libvlc -> DB init (non-blocking) ->
   navigate MainPage -> activate/show after first frame -> background `FetchLibraries()`.
3. **T-U6-B1-3** Keep `SCREENBOX_TEST`/isolated-XDG hooks and a test composition root with fakes for non-criteria hardware.
4. **T-U6-B1-4** Test: graph resolves; lifetimes correct (singleton identity, transient uniqueness); no fake data in
   the production path.

### Test matrix

T1 registry resolution; T5 composition integration; T6 isolated XDG; T8 regressions.

### Gate

App builds a real graph; tests prove lifetimes; auditor sign-off.

---

## U6-B2 — Shell bindings & navigation service

- **Upstream:** `MainPageViewModel`, `ShellViewModel`, `NavigationService`, `MainPage.xaml.cs` handlers.
- **Rust:** `screenbox-app::{shell,routes,search_binding,page_stack}`.
- **Contract:** `C-INT-Shell` (L6).
- **Scope:** nav items visible/enabled per context, pane open state, current page/header via frame events, player
  mini-bar/restore state, shell search over the real library snapshot, notification host area, critical error state,
  gamepad shell handlers, drag & drop.

### Tasks

1. **T-U6-B2-1** Bind every MainPageViewModel property/command to the shell.
2. **T-U6-B2-2** Replace the P6-B4 empty search fixture with real fetched libraries.
3. **T-U6-B2-3** Navigation service with the 22-row VM→page map; verify every row.
4. **T-U6-B2-4** Critical error state and notification host.
5. **T-U6-B2-5** Tests for nav visibility per context and search results.

### Test matrix

T1 binding reducers; T3 a11y; T4 gallery/app; T5 full shell with services; T8 legacy shell items.

### Gate

Every nav entry and search path works with real data; auditor sign-off.

---

## U6-B3 — Notifications

- **Upstream:** `NotificationView`, `NotificationViewModel`, notification service and en-US resource keys.
- **Rust:** notification host + service.
- **Contract:** `C-INT-Notifications` (L6).
- **Scope:** single current notification (new replaces current with field reset), InfoBar severity map, per-kind
  title/message/action, close, timers (Error 15 s, Warning 8 s, Info/Success 5 s, override wins), actions (privacy
  settings action navigates to the Settings placeholder on Linux — documented deviation), ResumePosition error guard,
  single-slot, no stacking.

### Tasks

1. **T-U6-B3-1** Enumerate every notification kind and its strings/actions from upstream.
2. **T-U6-B3-2** Implement the service + host binding.
3. **T-U6-B3-3** Timer and replacement semantics.
4. **T-U6-B3-4** Action dispatch and the Linux privacy-settings deviation.
5. **T-U6-B3-5** Tests for every kind/action/duration/replacement/close/cancel.

### Test matrix

T1 timer/slot model; T3 a11y; T4 deterministic notification trigger in the app; T5 service; T8 legacy items.

### Gate

Every kind verified; no stacking; auditor sign-off.

---

## U6-B4 — Activation, CLI arguments & lifecycle

- **Upstream:** `OnFileActivated`, `OnLaunched`, `Program.cs` argument handling, `SuspendingMessage`.
- **Rust:** `screenbox-app::{cli,main,winit_host}`.
- **Contract:** `C-INT-Lifecycle` (L6).
- **Scope:** `MainPage(playFilesOnStart=true)` + `PlayFilesAsync` (files/URIs/folders/neighbours, unsupported filtered/
  logged, failure notifications); `--geometry`, `--test-mode` markers, isolated XDG, fast animations, startup timing
  markers, first frame before activate (no white flash), second-launch hook; close/SIGTERM/SIGINT intercept -> flush
  DB WAL, save progress/queue/settings via `SuspendingMessage`, stop watchers/timers/libvlc/display inhibitor, exit 0
  with timeout fallback; no crash on a second signal.

### Tasks

1. **T-U6-B4-1** Argument parsing parity and tests.
2. **T-U6-B4-2** File/folder/URI activation paths with real media service.
3. **T-U6-B4-3** Lifecycle shutdown sequence and timeout fallback.
4. **T-U6-B4-4** Startup timing markers and first-frame ordering.
5. **T-U6-B4-5** Tests for each activation shape and signal path.
6. **T-U6-B4-6 Linux desktop specifics:** `xdg-activation` token on Wayland, D-Bus single instance, portal open-URI
   fallback, SIGTERM/SIGINT under systemd, no Windows activation paths (`LINUX-SPECIFIC.md` §2). `--geometry` is
   X11-only: under Wayland it is parsed, logged as ignored and documented.

### Test matrix

T1 arg parser; T4 E2E launch variants; T5 real activation; T8 regressions.

### Gate

Every activation shape works; clean shutdown verified; auditor sign-off.

---

## U6-B5 — Startup E2E scenario

- **Scenario id:** `shell_startup`.
- **Steps:** isolated data dir -> wait ready -> Home route -> sidebar click + Ctrl navigation -> deterministic
  notification trigger -> assert InfoBar title/message/severity/action -> action/close/auto-dismiss timing with fast
  clock -> close/SIGTERM cleanly with DB flush/WAL checkpoint marker -> repeat with seeded library/recent playlist to
  verify fetch-order markers (music/videos/playlists -> playlists again -> recent force reload).
- **Contract:** `C-INT-StartupE2E` (L6).

### Tasks

1. **T-U6-B5-1** Implement the scenario with deterministic seeds and fast clock.
2. **T-U6-B5-2** Assert every step's observable state (not just exit code).
3. **T-U6-B5-3** Record the transcript as evidence.

### Gate

Scenario passes on headless Xwayland `:9`; native Wayland marker smoke clean; transcript attached.

---

## Phase U6 gate

U6-B1..B5 DONE; real app starts to Home with real data; notifications and lifecycle verified; user acceptance;
handoff updated.