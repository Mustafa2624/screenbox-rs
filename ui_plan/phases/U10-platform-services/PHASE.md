# Phase U10 — Platform services completion

**Part:** II (integration) · **Status:** PENDING · **Depends on:** U6, U8, U9-B4
**Upstream spec:** `Screenbox/App.xaml.cs`, `Screenbox/Services/**`, `Screenbox.Core/Services/**`,
`Screenbox.Core/Helpers/RendererWatcher.cs`, `Screenbox.Core/Models/Renderer.cs`,
`Screenbox/Controls/CastControl.xaml(.cs)`, `Screenbox/Pages/NetworkPage.xaml(.cs)`, `Screenbox/Program.cs`.

**Goal:** finish the Linux platform services the UI depends on. U9-B4 integrated the UI side; this phase implements
the real services behind it so the app is actually complete: MPRIS2, desktop activation/single instance, network
shares, casting/renderer discovery, display requests.

**Exit criteria:** MPRIS2 passes `playerctl`/D-Bus introspection; `.desktop` + MIME associations open media under
XDG; network browsing and URL streaming work against local fixtures; renderer discovery matches libvlc capabilities
with documented limitations; all platform interactions mocked in tests and faked where hardware is required; the
platform E2E scenarios pass.

| Batch | Name | Depends on | Status |
|---|---|---|---|
| U10-B1 | MPRIS2 & media transport | U6, U8-B2 | PENDING |
| U10-B2 | Desktop integration, activation & single instance | U6-B4 | PENDING |
| U10-B3 | Network shares & remote browsing | U7-B6 | PENDING |
| U10-B4 | Casting & renderer discovery | U5-B6, U8-B3 | PENDING |
| U10-B5 | Display request, screen saver & power | U6-B4 | PENDING |
| U10-B6 | Platform E2E scenarios | U10-B1..B5 | PENDING |

---

## U10-B1 — MPRIS2 & media transport

- **Upstream:** Windows `SystemMediaTransportControls` usage in `Screenbox.Core/Services/**`, player contexts.
- **Rust:** `screenbox-app/src/platform`, `crates/screenbox-app` services; `zbus`.
- **Contract:** `C-PLAT-MPRIS` (L6).
- **Scope:** `org.mpris.MediaPlayer2.screenbox` (Identity, DesktopEntry, SupportedUriSchemes, SupportedMimeTypes,
  CanQuit/Raise, Raise, Quit) and `.Player` (PlaybackStatus, LoopStatus, Rate, Shuffle, Metadata incl. mpris:trackid/
  length/artUrl/xesam:*, Volume, Position, CanGoNext/Previous/Play/Pause/Seek/Control, Next, Previous, Pause, Play,
  PlayPause, Stop, Seek, SetPosition, OpenUri); PropertiesChanged signals; multi-instance well-known-name suffix;
  TrackList decision documented if the queue is exposed.
- **Tasks:**
  1. Map every UI playback property to its MPRIS field and back (two-way).
  2. Implement the D-Bus object(s) and uniqueness handling.
  3. Wire to PlayerService/PlayQueueContext via the P4-B6 transport hooks.
  4. Test: D-Bus introspection exact interface; `playerctl` play/pause/next/previous/seek/volume; PropertiesChanged on
     state change; metadata mapping; OpenUri; second instance name.
- **Gate:** playerctl round-trip green; no field drift between UI and bus.

## U10-B2 — Desktop integration, activation & single instance

- **Upstream:** file activation, protocol activation, `FutureAccessList`/MRU, "open folder" action, multi-instance setting.
- **Rust:** `screenbox-app/src/platform/{desktop,activation,single_instance,notifications,icons}.rs`,
  `packaging/screenbox.desktop`.
- **Contract:** `C-PLAT-Desktop` (L6).
- **Scope:** `.desktop` entry with `%U`/`%F`, MIME associations, icon install; open-with; open-folder via
  `org.freedesktop.FileManager1`/`xdg-open`; desktop notifications (`org.freedesktop.Notifications`); single-instance
  D-Bus (`Open`, `Activate`, `OpenFile`/`OpenUri`) respecting `Advanced/MultipleInstances`; Wayland activation token;
  cold start with a file arg.
- **Tasks:**
  1. Enumerate every activation path upstream and map it.
  2. Implement activation parsing and forwarding.
  3. Implement single-instance service and raise/focus.
  4. Implement notifications and open-folder.
  5. Test: MIME open from a temp XDG env, second launch forwarding, cold start, multiple-instances setting, missing
     D-Bus fallback.
- **Gate:** `file_activation` E2E passes; every path logged and tested.

## U10-B3 — Network shares & remote browsing

- **Upstream:** `NetworkPage.xaml(.cs)`, `NetworkPageViewModel`, `UriMediaSource`, `M3u*`, `FilesService` network aspects.
- **Rust:** `crates/screenbox-media/src/network/{discovery,gvfs,avahi,smb,locations}.rs`, `screenbox-app/src/pages/network`.
- **Contract:** `C-PLAT-Network` (L6).
- **Scope:** discovery backends (gvfs/avahi/smb) with graceful degradation when tools/daemons are missing; saved
  locations add/persist/remove; credentials model and policy; HTTP/RTSP stream opening; libvlc scheme support documented.
- **Tasks:**
  1. Audit upstream network behaviour and map to the Rust sources.
  2. Implement discovery with capability detection and graceful fallback.
  3. Implement saved locations and credential storage policy.
  4. Test with a local HTTP fixture server; simulate absent tools; credential model tests; E2E stream open.
- **Gate:** local fixture stream plays; missing backends degrade without crash; capability matrix recorded.

## U10-B4 — Casting & renderer discovery

- **Upstream:** `ICastService`/`CastService`, `RendererWatcher`, `Renderer`, `CastControl`, `CompositeTrackPicker` cast tab, `Ctrl+K`.
- **Rust:** `crates/screenbox-vlc/src/renderer*.rs`, `screenbox-app/src/platform/cast.rs`.
- **Contract:** `C-PLAT-Cast` (L6).
- **Scope:** renderer watcher lifecycle (leak-free, non-blocking), CastService state machine, CastControl wired to real discovery, injection hook for test renderers, Linux capabilities documented.
- **Tasks:**
  1. Finalize the renderer watcher and cast service.
  2. Wire CastControl and the cast shortcut.
  3. Inject fake renderers in tests; cover the full state machine.
  4. Document real Cone libvlc capabilities on this machine.
- **Gate:** state machine fully covered; discovery lifecycle leak-free; limitations documented.

## U10-B5 — Display request, screen saver & power

- **Upstream:** `DisplayRequestTracker.cs`.
- **Rust:** `screenbox-app/src/platform/screen_saver.rs`.
- **Contract:** `C-PLAT-Display` (L6).
- **Scope:** inhibit screen saver/sleep during playback (logind `Inhibit` or portal `org.freedesktop.ScreenSaver`), release on pause/stop/exit, restore on crash-safe exit, no inhibitor leak across instances.
- **Tasks:**
  1. Implement inhibitor acquire/release with reference counting; logind first, portal fallback, no-op with a logged diagnostic when neither exists.
  2. Test acquire/release across play/pause/stop/exit and second instance.
  3. Verify no leak with a fake D-Bus service.
- **Gate:** no inhibitor left after any exit path.

## U10-B6 — Platform E2E scenarios

- **Scenarios:** `file_activation`, `single_instance_forward`, `mpris_transport`, `network_stream` (fixture), `display_inhibit`.
- Each: isolated XDG, deterministic fixtures, observable assertions (not just exit code), transcript recorded.
- **Gate:** all scenarios pass on headless Xwayland `:9`; Wayland marker smoke clean.

---

## Phase U10 gate

U10-B1..B6 DONE; platform services working end to end; capability matrix documented; UI stays in sync both ways;
user acceptance; `context/architecture.md` and `context/playback.md` updated.