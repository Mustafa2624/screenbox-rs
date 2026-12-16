# Phase 8 — Linux Platform Integration

**Goal:** replace every Windows/OS integration surface with Linux-native equivalents while preserving app behavior:
MPRIS2 system media controls, desktop integration (file associations, open-with, open-folder, notifications, single
instance), network shares/remote browsing, and casting/renderer discovery.

**Phase exit criteria:** MPRIS2 bus interface passes `playerctl`/D-Bus introspection tests; `.desktop` + MIME
associations open media files/URIs in the app under XDG; network browsing & URL streaming work against local fixtures;
renderer discovery/cast at least matches libvlc capabilities with documented limitations and UI parity; all platform
interactions mocked in tests and replaced by fakes where hardware is required.

| Batch | Name | Depends on | Status |
|---|---|---|---|
| P8-B1 | MPRIS2 & media transport | P4-B6, P7-B10 | PENDING |
| P8-B2 | Desktop integration & file associations | P7-B1, P2-B2 | PENDING |
| P8-B3 | Network shares & remote browsing | P4-B1, P7-B7 | PENDING |
| P8-B4 | Casting & renderer discovery | P4-B4 | PENDING |

---

## P8-B1 — MPRIS2 & media transport

- **Depends on:** P4-B6, P7-B10
- **Source map:** `Screenbox.Core/Services/{SystemMediaTransportControlsService?}` (audit exact class; Windows
  `SystemMediaTransportControls` usage), `PlayQueueCoordinator` transport hooks (P4-B6 trait),
  `PlayerContext`/`PlayQueueContext`/`PlaybackSessionViewModel` playback properties (title/artist/album/artwork/status/
  rates/shuffle/loop), `DisplayRequestTracker.cs` (screen saver inhibitor; P4-B5 stub), `docs/PROJECT_STRUCTURE.md`
  platform services list, tests for transport service fakes.

### Tasks
1. **T8.1.1 MPRIS2 service (zbus)** — implement `org.mpris.MediaPlayer2.screenbox` object exposing:
   `org.mpris.MediaPlayer2` (Identity, DesktopEntry, SupportedUriSchemes, SupportedMimeTypes, CanQuit, CanRaise,
   HasTrackList, Raise, Quit), `org.mpris.MediaPlayer2.Player` (PlaybackStatus, LoopStatus, Rate, Shuffle, Metadata
   (mpris:trackid, mpris:length, mpris:artUrl, xesam:title/artist/album/genre/trackNumber/url etc. as upstream mapping),
   Volume, Position, CanGoNext/Previous/Play/Pause/Seek/Control, Next, Previous, Pause, Play, PlayPause, Stop, Seek,
   SetPosition, OpenUri), `org.mpris.MediaPlayer2.TrackList`? (optional — if queue exposed, choose and document);
   PropertiesChanged signals; unique D-Bus well-known name with multi-instance suffix handling (`screenbox.instance…`).
2. **T8.1.2 Coordinator integration** — replace the fake transport trait from P4-B6 with MPRIS-backed implementation
   (or vice versa: coordinator calls transport trait methods on state changes; MPRIS handler dispatches actions back
   to queue/player via messages: play/pause/toggle, next/prev, stop, seek/position, rate?, loop/shuffle changes, volume,
   quit/raise/open-uri). Copper metadata updates from `QueueCurrentItemChangedMessage`/metadata loads/artwork (artUrl
   file URL or temp cached art path; update when art loads); no blocking on D-Bus from UI thread (zbus async).
3. **T8.1.3 Screen saver inhibitor (finish P4-B5 stub)** — `org.freedesktop.ScreenSaver.Inhibit`/`UnInhibit` via zbus
   on active playback (session bus), plus fallback to `org.gnome.SessionManager` if needed; cookie management RAII;
   hold while playing, release on pause/stop/close; unit tests with mock D-Bus service (zbus test or fake trait).
4. **T8.1.4 Tests & manual verification** — D-Bus integration tests spinning a private session bus (`dbus-run-session`
   / zbus test) invoking MPRIS methods and inspecting properties; E2E: launch app under session bus, use `playerctl`
   (if installed; else `gdbus call`/`busctl`) to play/pause/next/seek/set position/query metadata while verifying app
   state via logs + screenshots; test artwork URL reachable; inhibit calls verified with mock.

### Rust deliverables
- `crates/screenbox-app/src/platform/{mpris,screen_saver,transport}.rs`, integration tests, E2E scenario
  `mpris_control` (with helper script `scripts/mpris_drive.sh` using gdbus/busctl fallback).

### Verification gate
- Introspection shows required interfaces/props; playback changes emit PropertiesChanged; remote commands mutate app
  state identically to UI controls; MPRIS metadata matches current item and artwork loads; inhibitor acquire/release
  verified; app works if session bus unavailable (logs warning, no crash).

### Handoff & context updates
- `context/architecture.md`: transport trait ↔ MPRIS mapping, metadata field table; `context/batch-log.md`: entry;
  `handoff/CURRENT.md`: promote P8-B2.

---

## P8-B2 — Desktop integration & file associations

- **Depends on:** P7-B1, P2-B2
- **Source map:** `Screenbox/Package.appxmanifest` (file type associations, activation kinds, logos),
  `Screenbox.Core/Services/FilesService.cs` (recent/MRU tokens, pickers), `Screenbox/Commands/*` (`OpenInFileExplorer`,
  `OpenWith`, `OpenUrl`), `Screenbox.Core/Helpers/FilesHelpers.cs` (supported extensions), `App.xaml.cs` activation
  handling (protocol/file activation, multi-instance), `Screenbox/Services` (desktop notifications? telemetry),
  `Screenbox/Assets/**` app icons, `Screenbox/Strings/*/ManifestResources.resw` (display names/descriptions).

### Tasks
1. **T8.2.1 Desktop entry & MIME associations** — generate `screenbox.desktop` (Name, GenericName, Comment localized
   from manifest resources?, Exec, Icon, Categories=AudioVideo;Audio;Video;Player, MimeType list generated from
   manifest/`FilesHelpers` extensions, StartupWMClass, DBusActivatable?, SingleMainWindow=true?), plus MIME XML if
   nonstandard types needed; install path & validation with `desktop-file-validate` (if available; else schema test);
   map every upstream `FileTypeAssociation` extension/content-type to MIME types; record association count/gaps in
   context.
2. **T8.2.2 Launch activation & single instance** — parse file paths/URIs from CLI (GApplication-style or manual
   single-instance over D-Bus `org.freedesktop.Application` / custom `org.screenbox.Screenbox` interface: `Open`,
   `Activate`, `OpenFile`/`OpenUri`); respect `Advanced/MultipleInstances` setting (default false → forward to running
   instance and raise window / enqueue or play per upstream; true → spawn separate process); cold-start with file arg
   opens/plays immediately after startup; URI schemes (http/https/rtsp/etc. if manifest supports? audit);
   `xdg-open` style `%U`/`%F` handling; Wayland activation token handling for raise/focus (`xdg_activation_v1` via winit
   or fallback); logs.
3. **T8.2.3 Desktop file operations** — finish `OpenInFileExplorer` (P2-B2 stub → `org.freedesktop.FileManager1.ShowItems`
   with `xdg-open` parent fallback), `OpenWith` (mimeapps list / xdg-open), system notifications (if upstream uses toast
   notifications for e.g. updates/errors — map to `org.freedesktop.Notifications`, clicking action "Open" focuses app;
   otherwise only in-app notifications and document parity), thumbnail exposure? (optional freedesktop thumbnail cache
   for frame captures? audit).
4. **T8.2.4 App icon & desktop metadata** — install icons (scalable SVG/PNG generated from upstream assets licensed
   GPL) in hicolor theme sizes; window icon/Wayland app_id (`screenbox`); set `StartupWMClass`/app-id on both backends.
5. **T8.2.5 Tests & E2E** — launch `screenbox /path/fixture.mp4` via CLI with isolated XDG dirs → opens and plays;
   second invocation forwards to running instance (no second window; log marker), `Advanced/MultipleInstances=true`
   spawns second window; desktop entry validation test; `gio mime`/`xdg-mime query default` on a test XDG_DATA_HOME
   resolves to our entry; FileManager1 mock or `xdg-open` stub log verified.

### Rust deliverables
- `packaging/screenbox.desktop`, `screenbox-app/src/platform/{desktop,activation,single_instance,notifications,icons}.rs`,
  tests + E2E scenario `file_activation` + packaging test script.

### Verification gate
- File arg + URI activation works cold and forwarded; multi-instance setting honored; desktop/MIME validation passes;
  open-folder/open-with/notification calls verified via test stubs; icons present in expected theme paths; E2E passes.

### Handoff & context updates
- `context/architecture.md`: activation/single-instance flow; `context/ui-design.md`: app identity/icon notes;
  `context/batch-log.md`: entry; `handoff/CURRENT.md`: promote P8-B3.

---

## P8-B3 — Network shares & remote browsing

- **Depends on:** P4-B1, P7-B7
- **Source map:** `Screenbox/Pages/NetworkPage.xaml(.cs)` + `NetworkPageViewModel.cs` (network share discovery/browse
  parts), `Screenbox.Core/MediaSources/UriMediaSource.cs`/`M3u*`, `Screenbox.Core/Services/FilesService` network
  aspects, app manifest capabilities, upstream strings/keys `Network*`; inspect `Screenbox.Core` for any SMB/UPnP/DLNA
  browsing code (Windows `StorageFolder` network pickers? `KnownFolders`? `ItemsView`?); `CastService`/renderer maybe
  separate (P8-B4).

### Tasks
1. **T8.3.1 Determine upstream network capability** — audit exactly what `NetworkPage` offers on Windows (e.g.
   add network location via picker / browse network shares / open URL list) and mirror the user-visible model:
   discovered shares/servers list, saved network locations (persisted), add/edit/remove share (scheme smb/ftp/sftp/nfs/
   http/dav), credential prompt behavior; record parity notes for anything relying on Windows network discovery.
2. **T8.3.2 Linux discovery backends** — implement `NetworkDiscovery` trait with backends: (a) GVFS `gio`/`gvfsd` mounts
   and `gio list` availability (best integration with GNOME/KDE file pickers; optional runtime check), (b) SMB discovery
   via `avahi-browse` for `_smb._tcp`/`_workstation._tcp` if available + `smbclient -L` fallback, (c) configurable
   manual servers from saved settings. Keep everything optional/graceful: if daemons absent, show empty state + manual
   URL entry; never shell out on UI thread; timeouts/cancel; parse safely (no shell interpolation; Command args).
   Record chosen persisted storage (`$XDG_CONFIG_HOME/screenbox/network-locations.json` or DB? prefer settings JSON
   independent of cache; document).
3. **T8.3.3 Streaming/browsing integration** — opening a share/location in UI passes a `UriMediaSource`/file URL to
   playback queue (libvlc handles SMB/FTP/HTTP/HTTPS/RTSP per protocol module availability in bundled libvlc — verify
   module list via `~/.local/bin/vlc -l`/strings or loading probe; record supported schemes); credentials attach as
   libvlc options (`:smb-user`, `:smb-pwd`? or dialog handler) and optionally store in OS keyring? (do not persist plain
   passwords by default; use libvlc dialog prompt or session-only credentials — document security decision).
4. **T8.3.4 Tests & E2E** — unit tests for discovery parser fixtures, saved locations CRUD; local SMB fixture not
   assumed available: gate real-SMB test behind env `SCREENBOX_TEST_SMB_URL` and skip with notice when absent; HTTP
   streaming already covered in P7-B7; E2E `network_page`: add manual HTTP stream location + saved entry persists,
   remove entry, empty state on no-discovery environment, open stream plays.

### Rust deliverables
- `crates/screenbox-media/src/network/{discovery,gvfs,avahi,smb,locations}.rs`,
  `crates/screenbox-app/src/pages/network` wiring, tests + scenarios.

### Verification gate
- Manual locations add/persist/remove; discovery backends degrade gracefully when tools/daemons missing (tests simulate
  absent tools); local HTTP stream opens from network page; credential options/model tested; E2E passes; environment
  capability matrix recorded in `context/testing-and-input.md`/`context/architecture.md`.

### Handoff & context updates
- `context/architecture.md`: network discovery contract, saved locations format, credential policy, libvlc scheme
  support; `context/batch-log.md`: entry; `handoff/CURRENT.md`: promote P8-B4.

---

## P8-B4 — Casting & renderer discovery

- **Depends on:** P4-B4 (plus P7-B11 planner: `CompositeTrackPicker`/cast UI slot)
- **Source map:** `Screenbox.Core/Services/{ICastService,CastService}.cs`, `Screenbox.Core/Helpers/RendererWatcher.cs`,
  `Screenbox.Core/Models/Renderer.cs`, `Screenbox/Controls/CastControl.xaml(.cs)` + `CastControlViewModel.cs`,
  `Screenbox/Controls/CompositeTrackPicker` cast tab?, `PlayerControls.xaml` cast button (`Ctrl+K`),
  `Screenbox.Core/Messages` renderer/cast related, tests if any (`RendererWatcher` tests? audit).

### Tasks
1. **T8.4.1 Renderer discovery on Linux libvlc** — evaluate bundled Cone VLC 4 libvlc modules (`libvlc_renderer_*`
   API availability, discoverer modules present: microdns/UPnP/Chromecast/AirPlay?), implement discovery start/stop/lifecycle
   in `screenbox-vlc::renderer` (already sketched P4-B4) with real discoverer event loop; expose renderer list
   (name, type, icon/label, can cast) to `CastControlViewModel`; handle no-discoverer-available gracefully (empty state
   "No devices found", errors logged) — verify locally whether any fixture renderer discoverable; tests with fake
   discoverer callbacks deterministic.
2. **T8.4.2 Cast UI** — port `CastControl`: cast button visibility/enablement, flyout/panel listing discovered renderers
   with icon/name/status (connecting/connected), stop casting (disconnect) action, keyboard navigation/accelerator
   `Ctrl+K` (open cast control per upstream), connected indicator, error notification if connection fails, selection
   state; audio/subtitle behavior while casting (libvlc handles; UI reflects `MediaPlayer` state), keep playing locally
   if cast fails.
3. **T8.4.3 CastService wiring** — initialize renderer discoverer on player start/stop per upstream; select renderer
   (`SetActiveRenderer` equivalent: `libvlc_media_player_set_renderer` + start playback semantics), clear selection,
   track current renderer in `PlayerContext`/Cast context, transport controls still work; replay when cast reconnects?
   follow upstream service.
4. **T8.4.4 Tests & E2E** — unit tests for CastControlViewModel with fake discovery stream (found/lost/select/failure
   states); libvlc renderer API smoke (start/stop discoverer 100 cycles no leak, list snapshot logged); E2E `cast_ui`:
   open cast flyout via button + Ctrl+K, shows discovered list (or empty-state), select fake renderer only in test mode
   (env `SCREENBOX_TEST_RENDERERS` injects mock entries) → UI shows connected → stop; screenshots/goldens.

### Rust deliverables
- `crates/screenbox-vlc/src/renderer*.rs` finalized, `crates/screenbox-app/src/platform/cast.rs`/player cast control,
  injection hook for test renderers, scenarios + goldens.

### Verification gate
- Discovery lifecycle leak-free and non-blocking; CastControl state machine fully covered by tests; UI parity verified
  via injected input + goldens; Linux discoverer availability documented in `context/playback.md` (what real devices can
  be cast to with the bundled runtime); E2E passes.

### Handoff & context updates
- `context/playback.md`: renderer discovery capabilities/limitations of Cone libvlc on this machine; `context/architecture.md`:
  cast data flow; `context/batch-log.md`: entry; `handoff/phase-08.md`: phase complete; `handoff/CURRENT.md`: promote P9-B1.
