# CURRENT HANDOFF — Active Batch

**Updated:** 2026-12-18
**Project:** Screenbox → Linux (Rust) port, workspace `/home/zain/Projects/screenbox-rs`
**Reference source:** `/home/zain/Projects/screenbox` @ `e267e222` (GPL-3.0, read-only)
**Knowledge graph:** `/home/zain/Projects/screenbox/graphify-out/`
**Active batch:** **P4-B5 — Video/audio output bridge & display integration**
**Plan:** `plan/phase-04-playback-engine.md#p4-b5---videoaudio-output-bridge--display-integration`
**Previous work:** Phases 0–3 complete. P4-B1 `9957e54`, P4-B2 `0f503b0`, P4-B3 `7e7c18d`, P4-B4 committed (see `git log`).
**This is the fifth batch of phase 4.**

---

## 1. What is being done

The **video/audio output bridge and display integration**: choose between libvlc `vmem` callbacks feeding a wgpu
texture ring and a native output window, implement the bridge and the UI video surface, wire audio device/volume
behavior and a D-Bus screen-saver inhibitor, and measure frame times/RSS/CPU against the performance budgets.

Upstream sources (read-only reference, `e267e222`):

- `Screenbox.VideoView/{VideoView.cs, SwapChainPanelExtensions.cs}`
- `Screenbox/Controls/{PlayerElement.xaml, PlayerElement.xaml.cs}` (gestures), `Screenbox/Pages/PlayerPage.xaml(.cs)`
- `Screenbox.Core/Playback/VlcMediaPlayer.cs` (video callbacks, crop, snapshot, frame stepping)
- `Screenbox.Core/Helpers/DisplayRequestTracker.cs`, `Screenbox.Core/Services/WindowService.cs`

Dependencies already satisfied: P4-B3 (libvlc player bridge) and P4-B4 (PlayerService, metadata, audio-device
helpers, renderer discovery).

## 2. Already in place (do not rewrite)

- **`screenbox-vlc::player`** (P4-B3, verified on VLC 3.0.24 and 4.0.0-dev): `VlcMediaPlayer` (`MediaPlayer` impl,
  event bridge, `close`, snapshot/frame-step hooks), `VlcPlaybackItem`, track lists, `ChapterList`, dialog bridge.
  `VlcMediaPlayer::handle()` returns `&Arc<handle::MediaPlayer>`; its `libvlc_media_player_t` pointer is available via
  `handle::MediaPlayer::as_ptr()` (crate-internal).
- **`screenbox-vlc::handle`** — `Instance`, `Media`, `MediaPlayer` (play/pause/stop, `wait_for_stopped`, time,
  position, rate, volume/mute, chapters, tracks, crop `set_crop_geometry`? verify in handle, snapshot, frame step,
  audio output device enum/get/set, renderer, dialogs). `PlayerEvent` is µs-based; `PlayerState` raw states.
- **`screenbox-vlc::services`** (P4-B4): `PlayerService` (`initialize(swap_chain_options)` appends the slice verbatim
  after `--verbose=3|0`/`--no-osd`; use it to pass Linux vout options), `VlcMetadataService`, `RendererWatcher` /
  `CastService` / `Renderer`, audio-device helpers (`output_devices`/`output_device`/`set_output_device`).
- **`screenbox-core::playback`** (P4-B2): `MediaPlayer`, `PlaybackItem`, `PlayerService`, events/track/audio types,
  `PlayQueueBufferManager<S>`, `media_buffer_indices`; `PlaybackControlService` (P4-B4).
- **`screenbox-core::testing::TestMediaPlayer`** for pure UI/widget tests.
- Constraints: **no `unsafe` outside `screenbox-vlc`**; `screenbox-vlc` keeps `#![deny(unsafe_op_in_unsafe_fn)]`,
  `#![warn(missing_docs)]`, `// SAFETY:` on every `unsafe` block and docs on every public item. `screenbox-core` is
  `#![forbid(unsafe_code)]`. `scripts/check-deps.sh`: only `screenbox-vlc` may use `unsafe`/`libloading`; only
  `screenbox-app` may depend on `screenbox-ui`/`screenbox-vlc`; `screenbox-ui` must not depend on `screenbox-vlc`.

## 3. What P4-B5 must do

### T4.5.1 Bench & select the output bridge (ADR-R2)

- Option A: libvlc `vmem` video callbacks (`libvlc_video_set_callbacks` + `libvlc_video_set_format_callbacks`,
  RV32/RGBA or NV12) → write into a reusable wgpu texture staging ring → UI samples the texture. Benchmark copy cost,
  CPU, latency, RSS at 720p/1080p60/4K.
- Option B: native libvlc vout into an X11 window id (`libvlc_media_player_set_xwindow`) on Xwayland or a Wayland
  embedded surface (if libvlc 4 supports it); UI composites/hosts the child window. Benchmark same.
- Record the choice, fallback path, and format details (pitch/stride, chroma) in `context/playback.md`; baseline
  numbers in `context/performance.md`.

### T4.5.2 `screenbox-vlc::output` bridge + `screenbox-ui::video`

- vmem format negotiation callback (width/height/pitches; choose RGBA/RV32 to match wgpu `Bgra8UnormSrgb`/
  `Rgba8UnormSrgb`), frame buffer ring (3 slots; lock-free index handoff; overwrite/drop policy so the decoder never
  stalls), minimal work inside the callback (no per-frame allocation), cleanup on stop/resize/fullscreen/float/compact.
- Aspect ratio / letterbox / fill fit modes, normalized source rect from libvlc crop, rotation, HiDPI scale,
  multi-monitor DPI changes, window resize, surface-lost/recreate handling, background rendering when hidden.
- `screenbox-ui::video::VideoTexture` (or `VideoSurface`) widget contract usable with egui native texture
  integration and presentation layout; keep the video widget independent from playback (scene/visualizer overlays).
- Deliverables: `crates/screenbox-vlc/src/output/{mod,vmem,xwindow}.rs`, `crates/screenbox-ui/src/video.rs`.

### T4.5.3 Audio integration & display inhibitor

- Verify audio device selection end-to-end with fixtures (P4-B4 verified enumeration + selection on
  `handle::MediaPlayer`), mute/volume sync with player events, default-device watch, volume boost mapping
  (`Values/MaxVolume` up to 200%? verify upstream).
- `DisplayRequestTracker` equivalent (`screenbox-app::platform::screen_saver`): inhibit via D-Bus
  `org.freedesktop.ScreenSaver.Inhibit` / `org.gnome.SessionManager.Inhibit` while playback is active; release on
  pause/stop/drop. Unit test acquire/release with a mock D-Bus service.

### T4.5.4 Tests & measurements

- Render bench example (with UI spike or minimal wgpu window): 1080p60 & 4K frame times, dropped frames (libvlc
  stats/log), RSS, CPU vs budget in `context/performance.md`.
- Verify seek/pause/resize/fullscreen visual sanity via screenshots; no leaks across 100 open/close cycles; port
  VideoView/SwapChainPanel scaling logic tests.

### Verification gate

- Playback of a 1080p fixture renders in a window via the chosen bridge; measured RSS/CPU/frame times within the
  budgets in `context/performance.md`; fullscreen/resize/rotation/crop/aspect cases correct; screenshot evidence saved.
- Inhibitor acquire/release unit test with mock D-Bus; **no per-frame allocation** in the bridge (counting allocator
  instrumentation test/bench).
- `cargo test --workspace`, `clippy -D warnings`, `rustdoc -D warnings`, `./scripts/check-deps.sh`,
  `cargo deny check`, gated libvlc tests on both runtimes, `./scripts/ci.sh`.

### Handoff & context updates

- `context/playback.md`: chosen video bridge + format/ring details, audio device behavior, inhibitor interface.
- `context/performance.md`: output bridge benchmark numbers baseline.
- `context/batch-log.md`: P4-B5 entry.
- `handoff/phase-04.md`: mark P4-B5 DONE; `handoff/CURRENT.md`: promote P4-B6; `current_batch.md`: clear to four headings.

## 4. Practical commands & environment gotchas

```bash
cd /home/zain/Projects/screenbox-rs
cargo test -p screenbox-core
cargo test --workspace
cargo clippy --workspace --all-targets --all-features -- -D warnings
RUSTDOCFLAGS='-D warnings' cargo doc --workspace --no-deps
./scripts/check-deps.sh
cargo deny check
cargo fmt --all
./scripts/ci.sh
```

**Gated libvlc tests** (feature `libvlc-tests`, off by default):

```bash
# VLC 3.0.24 — no matroska demuxer plugin, no renderer discoverer modules
SCREENBOX_LIBVLC_DIR=$HOME/.local/share/screenbox-rs/dev/vlc3/root/usr/lib \
  cargo test -p screenbox-vlc --features libvlc-tests -- --test-threads=1

# VLC 4.0.0-dev — has libmkv_plugin.so, 4 renderer discoverer entries
SCREENBOX_LIBVLC_DIR=$HOME/.local/share/cone-player/usr/lib \
  cargo test -p screenbox-vlc --features libvlc-tests -- --test-threads=1
```

- Run gated tests with `--test-threads=1`: parallel libvlc instances in one process have crashed.
- VLC 4 prints heavy Fontconfig/Xlib/libva noise on stderr; filter with
  `grep -vE 'Fontconfig|Xlib|libva|decdev'`.
- **Never call libvlc Stop/Play from inside a libvlc callback** (ADR-0003). For vmem, `lock`/`unlock`/`display` run on
  libvlc's decoder/vout thread: minimal, non-blocking work only, and never call back into libvlc there.
- **4.x `stop` is asynchronous**: `VlcMediaPlayer::close`/`set_playback_item(None)` call `wait_for_stopped` (≤5 s);
  keep that path when tearing down output.
- `cargo fmt --all` after any `.rs` edit; CI starts with `cargo fmt --check`.
- Clippy `-D warnings` gotchas already hit: `collapsible_if`, `collapsible_match`, `cloned_ref_to_slice_refs`,
  `field_reassign_with_default`, `let_and_return`, `new_ret_no_self`, non-snake-case fn names, redundant closures,
  `inconsistent_digit_grouping`, `arc_with_non_send_sync`, `too_many_arguments` (7 max), rustdoc redundant/broken/
  private intra-doc links, cast lints, `module_inception`, unused imports.
- Every public item needs a doc comment; every `unsafe` block a `// SAFETY:` comment.
- `tests/fixtures/` and `tests/e2e/out/` are git-ignored (regenerated by `scripts/make_fixtures.py`); tracked test data
  goes under `crates/.../tests/fixtures/`. Do not touch `tests/e2e/runner.py`, `tests/e2e/budgets.json`, `SBX_E2E`.
- Commit signing unavailable: write the message to a file and `git -c commit.gpgsign=false commit -F <file>`.
- Upstream C# cannot be executed here (no `dotnet`/`mono`): port by reading source.
- There is a display session available for windowed/screenshot evidence; the harness `tests/e2e/` and budgets are
  off-limits to edit.

## 5. Facts worth not re-deriving

- **P4-B4 (full detail in `context/playback.md` §2d and `context/batch-log.md#p4-b4`):**
  - `PlayerService::initialize(&[String]) -> Option<Arc<dyn MediaPlayer>>`; args = debug `--verbose=3`/release
    `--verbose=0`, `--no-osd`, then the `swap_chain_options` slice verbatim. `--aout=winstore` and
    `--d3d11-upscale-mode` dropped; `--no-video-title-show` not passed; no libvlc log callback (`va_list`).
  - `create_playback_item` rejects non-`VlcMediaPlayer`; file/URI sources build media and apply `options` at
    creation. `dispose_player` calls `close()` then drops the `Arc`.
  - Metadata: `VlcMetadataService::get_media_info` downcasts `PlaybackMetadataItem::as_any` to `VlcPlaybackItem`;
    parse wait 10 s cancellation-aware; `VlcTrackInfo` carries `bitrate`/`width`/`height`.
  - Audio devices: both runtimes export `audio_output_device_enum`/`_list_release`; 3.0.24 lists ALSA/PipeWire
    devices, 4.0.0-dev lists 2 (`"52"`, `"6798"`). Core `MediaPlayer::audio_device()` stays `None`; setter is
    `device.id ?? output_device`.
  - Renderer discovery: 3.0.24 lists **0** discoverers; 4.0.0-dev lists **4** (`upnp_renderer` ×2, `avahi_renderer`
    ×2). `RendererWatcher::start` keeps the first that starts; `stop` clears without lost events.
  - `UpdateMediaOptionsMessage` receiver and `PlayerContext` publishing belong to **P4-B6** (`PlayQueueCoordinator`);
    `VlcPlaybackItem` currently has `None` `MediaSourceFactory` until P4-B6 wires playlist expansion.
  - Dialogs: `PlayerService::initialize` does not attach `DialogRegistration`; the app attaches its `DialogSink`
    (P7).
- **`MediaPlayer::as_any`** exists (returns `&dyn Any`) for `VlcMediaPlayer` downcasts; `TestMediaPlayer` implements it.
- **Track ids are strings** end to end: 3.x numeric (`"4"`), 4.x opaque (`"spu/4"`, `"audio/2"`, `"video/1"`).
- **Delays are milliseconds** on the public `MediaPlayer` API (`µs/1000.0` out, `ms*1000.0` in, `EPSILON = 0.0001`).
  Upstream's `double` is seconds; libvlc stores µs.
- **`MediaPlaybackState` has five members** (`None=0 … Paused=4`, no `Stopped`); libvlc `Stopped`/`EndReached` map to
  `None`.
- **4.x needs the capability/track/chapter callbacks** (all wired in `handle.rs`); teardown waits for the async stop
  via `handle::MediaPlayer::wait_for_stopped`.
- **Runtime differences** (both verified): 3.x has no matroska demuxer (chapter names `None`, `next_chapter` drops to
  `Stopped`); 3.x `--aout=dummy` pins volume at 0 and swallows `set_volume`/`set_muted`; 4.x never emits `ESAdded`
  for an external subtitle via `add_subtitle`; 4.x selects subtitle index 0 after load, 3.x leaves `-1`.
- **Core language table** maps `fre`→French and `spa`→"Spanish; Castilian" but not `fra`; raw tag kept. Not a bug.
- **`PlaybackMetadataItem` and `SnapshotSource` are blanket-implemented** over `PlaybackItem`/`MediaPlayer`; do not
  add impls.
- **Slot identity in `QueueSession` is `Arc::ptr_eq`**; buffer cache keys on it. `media_buffer_indices` =
  current ± 2, at most 5, with List-repeat wrap (P4-B6 must call it, not re-derive it).
- **`VlcDialogHandler` progress dialogs are intentional no-ops** upstream; the attach half is done (P4-B3), the real
  UI sink is P7.
- **`ChapterList` leaks one `Box<[ChapterCue]>` per load** by design (bounded; documented at the site).
- **`Instance::new` returns `Arc<Instance>`**; `Instance`/`Media`/`MediaPlayer`/`VlcMediaPlayer` are `Send + Sync`
  via documented `unsafe impl`s; the only rule that matters stays "never Stop/Play from a callback".
- `crates/screenbox-vlc/src/services/renderer.rs` listener subscriptions are `RendererSubscription` guards;
  callbacks run on libvlc threads and run inline (UI must marshal to its own thread).
- `PlayerService::initialize` logs failures with `tracing::error!` and returns `None`; no critical-error UI path yet.
