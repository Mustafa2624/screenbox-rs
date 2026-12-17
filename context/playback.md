# Context — Playback (libvlc, queue, output, audio, cast, streaming)

> Verified facts marked with source refs; sections marked **TBD in <batch>** are filled when that batch executes.

## 1. Upstream playback surface (verified)

- Upstream uses **LibVLCSharp.UWP 3.10.2 + LibVLC.UWP 3.0.24** (`Directory.Packages.props`); target behavior matches
  LibVLC 3.x semantics but the local test runtime is bundled **VLC 4.0.0-dev** (see §2) — P4-B1 must verify every
  symbol/behavior against both 3.x docs/ABI and the 4.x library actually loaded.
- Engine-neutral types in `Screenbox.Core/Playback/`: `IMediaPlayer`, `IPlaybackItem`, `MediaTrack` (+ `AudioTrack`,
  `VideoTrack`, `SubtitleTrack`), `ISingleSelectMediaTrackList`, `ISubtitleTrackList`, `SingleSelectTrackList`,
  `IPlayQueueBufferManager`, `PlayQueueBufferManager` (178 lines). No LibVLC types are exposed above this boundary
  (ADR-0002).
- `VlcMediaPlayer.cs` (595 lines) wraps `LibVLCSharp.Shared.MediaPlayer`: events update state (Position/TimeChanged,
  NaturalDuration/LengthChanged, PlaybackState, BufferingProgress, chapter, video size/crop rect, tracks/subtitles,
  volume/mute, rate/delays, CanSeek, snapshot, frame stepping, audio device), exposes `PlaybackItem`; owns a
  `VlcDialogHandler`; disposes handles.
- `VlcPlaybackItem.cs` creates `Media` from `IMediaSource` with options; expandable sources (m3u/folders) resolve
  subitems (`ExpandedMediaItem`). Track lists map libvlc track descriptions ↔ UI track models with selection setters;
  chapters via `VlcChapterList`/`ChapterHelper`.
- `VlcDialogHandler.cs`: libvlc dialog callback bridge (login/question/progress) → app messaging
  (`LoginDialogRequestMessage`, `QuestionDialogRequestMessage`), returns user results to libvlc; tests in
  `Screenbox.Core.Tests/Playback/VlcDialogHandlerTests.cs`.
- `PlayerService.cs` (219 lines): owns LibVLC instance, creates/disposes media players, publishes player in
  `PlayerContext`, handles `UpdateMediaOptionsMessage`, audio device list/default device, global arguments from
  settings (`Values/GlobalArguments`); exact instance args **TBD in P4-B4** (read source, don't guess).
- `VlcMetadataService.cs` (99 lines): playback metadata from the live item (tags/tracks) → `MediaMetadata`/`MediaInfo`.
  Split from source metadata per ADR-0005.
- `PlaybackControlService.cs`: pure next/previous/wrap decision logic; `PlaybackControlServiceTests` exists.
- `RendererWatcher.cs` + `CastService.cs`: libvlc renderer discoverer wrapper (found/lost events) and
  `SetActiveRenderer` (cast) integration; `CastControl`/`CastControlViewModel` UI.
- **Buffer manager:** `PlayQueueBufferManager` keeps a sliding window of `VlcPlaybackItem`s keyed by queue slot
  identity, using queue indices from `QueueService`; creates/evicts/disposes items on queue/current-item/repeat
  changes. Exact window rule lives in `QueueService.GetMediaBufferIndices` — **TBD in P4-B6** (read source).
- **Queue coordinator:** `PlayQueueCoordinator.cs` (1,072 lines) receives queue/playback messages, owns
  `PlayQueueContext` (`Items`, `CurrentItem`, `CurrentIndex`, shuffle/repeat, active session/origin), expands
  collections, records origin via `QueueSessionStartedMessage`, handles navigation/end-reached/replay, prefetch,
  buffer updates, and SystemMediaTransportControls (→ MPRIS trait in target). Tests:
  `PlayQueueCoordinatorTests`, `QueueServiceTests`, `QueueSessionTests`.
- **Deadlock rule (ADR-0003):** never call LibVLC Stop/Play/Replay synchronously inside a libvlc callback (notably
  `EndReached` replay); escape off-thread first. Dispatcher only carries synchronous UI updates.
  Target adds a debug assertion/thread-local guard in the wrapper during tests.

**TBD in P4-B1/3/4/6:** exact event attach list; volume/delay/rate unit math; chapter/track id semantics; instance
args; metadata fields; queue window indices; origin/session semantics; transport-control mapping.

## 1b. Argument parsing rules (P2-B5, verified)

Two free-text settings reach libvlc as a `char**`: the global instance arguments (`Values/GlobalArguments`) and
per-media options (`SetOptions`). `screenbox-core::helpers::args` is the single tokenizer for both; libvlc itself
never sees the raw string.

- **Grammar** (upstream `VlcArgumentHelper.Tokenize`): `"` toggles quote mode and counts as the start of a token, so
  `--opt=""` yields `--opt=` (parse) / `--opt=""` (keep-quotes). Whitespace outside quote mode ends a token;
  whitespace inside is literal. There is no escape character, and an unterminated quote runs to the end of the
  input. A literal `"` inside an argument therefore cannot be represented.
- **`parse_arguments(raw)`** drops the quote characters — this is what is handed to libvlc.
- **`sanitize_arguments(raw)`** tokenizes with quotes kept, keeps only tokens that start with `-` and are not bare
  `--` (a lone `-` *is* kept — upstream's code does, despite its doc comment), and joins with one space. It is the
  settings-field cleaner: pasting a whole command line leaves only the options.
- **`format_arguments(args)`** wraps any argument containing whitespace in `"`; `parse_arguments(format_arguments(x))
  == x` for every argument without `"` and without an empty string. An empty argument formats to nothing and
  disappears on parse.
- **Touchpad vs mouse wheel** (`helpers::touchpad`, used by the player's pointer-wheel handler in P4-B5/P7): a
  non-zero delta is granular (touchpad) when `|delta| < 120` or `delta % 120 != 0`; a multiple of 120 is treated as
  touchpad only if it arrives within 300 ms of the last granular delta on the same thread. `reset()` forgets the
  gesture. Tests inject the clock through `is_touchpad_delta_at`.

## 2. Local libvlc runtimes (verified 2026-12-16)

**Two runtimes, two incompatible ABIs.** This is the central playback risk; see ADR-R2 in `context/architecture.md` for the
full symbol/diff table and the adapter design.

| | VLC 3.0.24 (primary target) | VLC 4.0.0-dev (secondary) |
|---|---|---|
| Path | `~/.local/share/screenbox-rs/dev/vlc3/root/usr/lib` | `~/.local/share/cone-player/usr/lib` |
| Library | `libvlc.so.5.6.1` (`libvlc.so.5`), `libvlccore.so.9` | `libvlc.so.12`, `libvlccore.so.9` |
| Plugins | `.../root/usr/lib/vlc/plugins` (base + `vlc-plugin-ffmpeg`, `-alsa` extracted) | `.../cone-player/usr/lib/vlc/plugins` |
| Exports | 312 `libvlc_*` | 305 `libvlc_*` |
| API style | event manager, pull, `libvlc_event_t` | callback struct in constructor, push, **microsecond** times |
| Probe RSS / threads | 58 MB / 10 | 58 MB / 13 |

- No system `libvlc` pkg-config and no dev package → dynamic loading is mandatory. `~/.local/bin/vlc` is Cone Player (a
  VLC 4.0.0-dev build), not a standard CLI VLC. `mpv` is installed but unused by the port.
- The 3.0.24 runtime was fetched from `https://geo.mirror.pkgbuild.com/extra/os/x86_64/` (`libvlc-3.0.24-6`,
  `vlc-plugins-base`, `vlc-plugin-ffmpeg`, `vlc-plugin-alsa`) and extracted with `bsdtar`; it is a *test fixture*, not
  something shipped. Packaging (P10) must depend on the distro's libvlc rather than bundling.
- **Loader:** `dlopen("libvlccore.so.9", RTLD_GLOBAL)` by absolute path *first*, then `libvlc.so.<soversion>`. Verified that
  this removes any need for `LD_LIBRARY_PATH`; without the preload, `libvlc.so.5` fails to load at all. `VLC_PLUGIN_PATH`
  still has to point at `…/vlc/plugins` because plugin failures surface at play time, not load time.
- **Version detection:** probe `libvlc_media_player_event_manager` — present ⇒ 3.x, absent ⇒ 4.x. Do **not** trust the
  version string alone, and do not assume 4.x is a superset of 3.x symbols (it is not).
- Empirical 3.0.24 event order on a local 6 s MP4 (dummy vout/aout), which the state machine must match:
  `Opening` → `ESAdded`/`ESSelected`/`ESDeleted` (stream setup) → `SeekableChanged` → `PausableChanged` → `LengthChanged`
  → `Playing` → `Vout`×3 → `TimeChanged`/`PositionChanged` every ~400 ms → `Paused` on pause → `Stopped` on stop, with
  `AudioVolume` at teardown. `EndReached` arrives before `Stopped` on natural completion.
- 4.x caveat: polling `get_time()` while `get_state()==2` (Buffering) returned garbage (224 s at t=1 s), and
  `length_changed` reported 6 000 000 (µs). Drive 4.x from callbacks and treat its time fields as µs.
- Consequence for P4-B1: two FFI modules (`abi::v3`, `abi::v4`) with separate typed symbol tables, a `Backend` enum chosen
  by symbol probe, and a normalisation layer onto the engine-neutral playback types in `screenbox-core`. CI (P0-B3) must
  pass with **no** libvlc installed; playback integration tests are gated on a `SCREENBOX_LIBVLC_DIR` pointing at one of the
  two runtimes.

### Output bridge candidates (decision benchmark in P4-B5, ADR-R2b)

- (a) `libvlc_video_set_callbacks` + `set_format_callbacks` (`vmem`) writing into a reusable 3-slot GPU-upload ring
  (RGBA/RV32 matching wgpu texture format), minimal work in callback, drop/overwrite policy to avoid decoder stall.
- (b) native libvlc vout into X11 window id (`libvlc_media_player_set_xwindow`) or Wayland embedded surface on
  Xwayland/native compositor; UI hosts/composites the child window.
- Bench matrix: 720p30/1080p60/4K30 — frame copy cost, CPU%, frame latency, dropped frames, RSS; plus no-per-frame
  allocations in bridge (counting allocator), resize/HiDPI/crop/aspect/surface-loss/fullscreen/PiP transitions.
- Snapshot (`video_take_snapshot`) and frame stepping require real video output — test under chosen bridge.

## 3. Platform substitute facts

- **Media transport:** Windows SMTC → **MPRIS2** `org.mpris.MediaPlayer2.screenbox` via `zbus` (P8-B1): root + Player
  interfaces, PropertiesChanged signals, metadata/artwork mapping; coordinator transport trait decouples core from D-Bus.
- **Screen saver inhibitor:** D-Bus `org.freedesktop.ScreenSaver.Inhibit`/`UnInhibit` (+ GNOME fallback) while playing;
  release on pause/stop. Mock D-Bus unit test. (**TBD P4-B5/P8-B1** exact service fallback chain.)
- **Casting:** Linux libvlc renderer discoverer availability unknown until P4-B4/P8-B4 probe; UI must degrade gracefully
  (empty state) and support test-mode renderer injection (`SCREENBOX_TEST_RENDERERS`).
- **Network streams:** libvlc protocol modules determine supported schemes (http/https/rtsp/smb/ftp/etc.); verify with
  the bundled runtime and record scheme matrix in P8-B3. Credentials must not be logged/persisted in plaintext.
- **Visualizer audio tap:** libvlc does not expose spectrum directly to app; target needs PCM tap (e.g.
  `libvlc_audio_set_callbacks` / audio output `vmem`-style) → FFT ring for `Music Tunnel` visualization (P7-B13);
  compare webview (WebKitGTK) vs wgpu port of `Assets/Visualizers/Music Tunnel` for RSS/performance; record licenses.
- **Lively Wallpaper** is Windows-only; Linux equivalent = in-app visualizer background + optional desktop wallpaper
  window mode per compositor capabilities (document Hyprland/Sway layer-shell vs GNOME/KDE limits).

## 4. Testing playback without a GUI

- Headless tests/examples run libvlc with `--vout=dummy --aout=dummy` (or `caca`? use dummy) and generate fixtures with
  `ffmpeg` (P0-B4 `make_fixtures.py`); local HTTP range server (`serve_fixtures.py`) for streaming tests.
- Real playback integration tests skip with a clear message if libvlc is absent; on the reference machine they **must**
  run against the Cone bundle (`SCREENBOX_LIBVLC_DIR=~/.local/share/cone-player/usr/lib` or loader default).
- Diagnostics to capture in P4: event order (Opening→Playing→EndReached), 100× create/destroy RSS delta, 1000 rapid
  seeks, 500 EndReached replay cycles, 200 queue swaps.

## 5. Open questions / TBD checklist

- [ ] P0-B2: libvlc load spike version output + plugin path requirements.
- [ ] P4-B1: exact 3.x symbol list vs 4.x availability; loader diagnostics.
- [ ] P4-B3: event mapping table, volume (0–200%), delay/rate units, track/chapter IDs, dialog protocol.
- [ ] P4-B4: LibVLC instance args; audio device API behavior on PipeWire/Pulse; renderer discoverer modules list.
- [ ] P4-B5: chosen output bridge + measured numbers; inhibitor API details.
- [ ] P4-B6: buffer window indices, shuffle backup/restore, origin session rules, transport trait shape.
- [ ] P8-B1/B3/B4: MPRIS metadata fields, network schemes, cast capabilities.
- [ ] P7-B13: audio tap mechanism + visualizer approach.
