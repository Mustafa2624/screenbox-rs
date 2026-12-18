# CURRENT HANDOFF — Active Batch

**Updated:** 2026-12-18
**Project:** Screenbox → Linux (Rust) port, workspace `/home/zain/Projects/screenbox-rs`
**Reference source:** `/home/zain/Projects/screenbox` @ `e267e222` (GPL-3.0, read-only)
**Knowledge graph:** `/home/zain/Projects/screenbox/graphify-out/`
**Active batch:** **P4-B4 — PlayerService, metadata, renderer discovery & playback controls**
**Plan:** `plan/phase-04-playback-engine.md#p4-b4---playerservice-metadata-renderer-discovery--playback-controls`
**Previous work:** Phases 0–3 complete. P4-B1 `9957e54`, P4-B2 `0f503b0`, P4-B3 committed (see `git log`).
**This is the fourth batch of phase 4.**

---

## 1. What is being done

The **service layer** above the libvlc bridge: owning the LibVLC instance and its arguments, creating and disposing
players, reading live metadata, deciding next/previous, discovering cast renderers, and enumerating audio devices.

Upstream sources (read-only reference, `e267e222`):

- `Screenbox.Core/Services/{IPlayerService.cs, PlayerService.cs (219 lines)}`
- `Screenbox.Core/Services/{IPlaybackMetadataService.cs, VlcMetadataService.cs}`
- `Screenbox.Core/Services/{IPlaybackControlService.cs, PlaybackControlService.cs}`
- `Screenbox.Core/Services/{ICastService.cs, CastService.cs}`, `Screenbox.Core/Helpers/RendererWatcher.cs`,
  `Screenbox.Core/Models/Renderer.cs`
- `Screenbox.Core/Helpers/VlcMediaExtensions.cs` — `GetMediaInfo` (the metadata half P4-B3 deferred)
- `Screenbox.Core/Playback/VlcMediaPlayer.cs` — the audio-device part
- Tests: `VlcMetadataServiceTests.cs`, `PlaybackControlServiceTests.cs`, `TestPlayerService.cs`

## 2. Already in place (do not rewrite)

- **`screenbox-vlc::player`** (P4-B3, verified on VLC 3.0.24 and 4.0.0-dev, 21/21 gated tests each):
  `VlcMediaPlayer` (full `MediaPlayer` impl, event bridge, item handlers), `VlcPlaybackItem`, track lists,
  `ChapterList`, `VlcSubtitleTrackList`, dialog bridge. Re-exports in `screenbox-vlc/src/player/mod.rs`.
- **`screenbox-vlc::handle`** — `Instance` (`Arc`, `Send + Sync`), `Media`, `MediaPlayer` wrappers: play/pause/stop,
  `wait_for_stopped`, time/position/rate/volume/mute, chapter/title descriptions, media and player track lists,
  audio output device enum/get/set, dialog callbacks, `will_play`, media parse/is_parsed/subitems, snapshot,
  frame stepping. `PlayerEvent` (µs) and `PlayerState`.
- **`screenbox-core::playback`** (P4-B2): `MediaPlayer`/`PlaybackItem`/`PlayerService` traits,
  `MediaPlayerEvent` + `EventListenerStore`, track models, `Rect`/`AudioDevice`, `PlayQueueBufferManager<S>`,
  `media_buffer_indices`, dialog helpers. `PlaybackMetadataItem` and `SnapshotSource` are **blanket-implemented**
  over `PlaybackItem`/`MediaPlayer` — do not add impls for them.
- **`screenbox-core::services`** — `IMetadataService`-side pieces from P2 (`MediaMetadata`, `MediaInfo`) already exist;
  reuse them rather than inventing a metadata model.
- **`screenbox-vlc::loader`** — `Libvlc::{backend, version, directory, plugin_path, v3, v4}`, `load()`.
- Rules: `#![forbid(unsafe_code)]` in `screenbox-core`; only `screenbox-vlc` may use `unsafe`/`libloading`; only
  `screenbox-app` may depend on `screenbox-ui`/`screenbox-vlc`; `scripts/check-deps.sh` enforces it.

## 3. What P4-B4 must do

### T4.4.1 `PlayerService` (`crates/screenbox-vlc/src/services/player.rs`)

- Implements the core `PlayerService` trait: `initialize(&[String]) -> Option<Box<dyn MediaPlayer>>`,
  `create_playback_item(&dyn MediaPlayer, &Arc<dyn MediaSource>, &[String])`, `dispose_player(Box<dyn MediaPlayer>)`.
- **Audit the exact libvlc arguments from `PlayerService.cs`** (`Values/GlobalArguments` from settings + defaults,
  `--no-video-title-show`, hardware decoding flags, `--no-osd`, `--aout=winstore`). Map each to a Linux equivalent
  and record the table in `context/playback.md`. `--aout=winstore` is Windows-only; `--aout=pulse`/default is the
  Linux path. Anything dropped needs a written reason.
- Player creation failure must take the critical-error path, not panic.
- `UpdateMediaOptionsMessage` receiver: media options change **without stopping playback** (upstream replaces the
  media descriptor; verify the equivalent here).
- `dispose_player` must go through `VlcMediaPlayer::close` (which now waits for 4.x's async stop).

### T4.4.2 Metadata (`crates/screenbox-vlc/src/services/metadata.rs`)

- Port `VlcMetadataService` + `VlcMediaExtensions.GetMediaInfo` (deferred from P4-B3): read `libvlc_media_get_meta`
  and the track list off the live item, map onto the existing `MediaMetadata`/`MediaInfo` types.
- The libvlc **log callback** deferred from P4-B1 belongs here (the instance args are configured here, so `--verbose`
  is known): `libvlc_log_set` with a `va_list`-safe implementation, or a documented decision to keep it out.

### T4.4.3 `PlaybackControlService` (`crates/screenbox-core/src/playback_control.rs`)

- Pure next/previous decisions over `QueueSession` + repeat mode + shuffle: can-next/can-previous, wrap rules.
- Port `PlaybackControlServiceTests` **fully** — it is pure, so all of it is portable and must pass.

### T4.4.4 `RendererWatcher` + `CastService` (`crates/screenbox-vlc/src/services/renderer.rs`)

- `libvlc_renderer_discoverer_new` + callbacks (item added/deleted), list maintenance, start/stop/dispose.
  The 4.x constructor takes a callback struct and the item needs retain/release ownership.
- `CastService::set_active_renderer(player, renderer)` → `libvlc_media_player_set_renderer`.
- Test with a fake discoverer callback table; probe which discoverer modules the local runtimes actually ship and
  record the status. Full network cast verification is P8-B4.

### T4.4.5 Audio devices (`crates/screenbox-vlc/src/services/audio_device.rs`)

- Enumerate devices (3.x `audio_output_device_enum` + list walk; 4.x `device_set(mp, id)` only — no list), default
  device, selection, refresh. Map to `AudioDevice { id, name }`.
- The core `MediaPlayer::audio_device()` getter is `None` by upstream design (P4-B2); the **setter** is the path that
  matters. Verify against the local Pulse/PipeWire or record that the runtime exposes nothing.

### Verification gate

- `PlaybackControlServiceTests` and the metadata mapping tests ported and green.
- `PlayerService` creates a player, publishes the player context equivalent, and applies option updates without
  stopping playback.
- Renderer watcher events tested with fake callbacks; real discoverer status recorded.
- Gated tests must **skip** (not fail) when libvlc is absent, following `tests/loader.rs`'s convention.
- `cargo test --workspace`, `clippy -D warnings`, `rustdoc -D warnings`, `check-deps.sh`, `cargo deny check`,
  `./scripts/ci.sh`.

### Handoff & context updates

- `context/playback.md`: libvlc args table, metadata source rules, renderer discoverer Linux status, audio device
  mapping.
- `context/batch-log.md`: P4-B4 entry.
- `handoff/phase-04.md`: mark P4-B4 DONE, promote P4-B5.
- `handoff/CURRENT.md`: rewrite for P4-B5; `current_batch.md`: clear to the four headings.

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
# VLC 3.0.24 — no matroska demuxer plugin
SCREENBOX_LIBVLC_DIR=$HOME/.local/share/screenbox-rs/dev/vlc3/root/usr/lib \
  cargo test -p screenbox-vlc --features libvlc-tests -- --test-threads=1

# VLC 4.0.0-dev — has libmkv_plugin.so
SCREENBOX_LIBVLC_DIR=$HOME/.local/share/cone-player/usr/lib \
  cargo test -p screenbox-vlc --features libvlc-tests -- --test-threads=1
```

- Run gated tests with `--test-threads=1`: parallel libvlc instances in one process have crashed.
- VLC 4 prints heavy Fontconfig/Xlib/libva noise on stderr; filter with
  `grep -vE 'Fontconfig|Xlib|libva|decdev'`.
- `cargo fmt --all` after any `.rs` edit; CI starts with `cargo fmt --check`.
- Clippy `-D warnings` gotchas already hit: `collapsible_if` (let-chains are available, edition 2024),
  `cloned_ref_to_slice_refs`, `field_reassign_with_default`, non-snake-case fn names, redundant closures,
  `inconsistent_digit_grouping`, `arc_with_non_send_sync`, `too_many_arguments` (7 max), rustdoc redundant/broken/
  private intra-doc links, cast lints, `module_inception`.
- Every public item needs a doc comment; every `unsafe` block a `// SAFETY:` comment.
- `tests/fixtures/` and `tests/e2e/out/` are git-ignored (regenerated by `scripts/make_fixtures.py`); tracked test data
  goes under `crates/.../tests/fixtures/`. Do not touch `tests/e2e/runner.py`, `tests/e2e/budgets.json`, `SBX_E2E`.
- Commit signing unavailable: write the message to a file and `git -c commit.gpgsign=false commit -F <file>`.
- Upstream C# cannot be executed here (no `dotnet`/`mono`): port by reading source.

## 5. Facts worth not re-deriving

- **`PlayerEvent` (P4-B1) is raw libvlc-shaped and µs-based**: `Opening`, `Playing`, `Paused`, `Stopped`,
  `EndReached`, `EncounteredError`, `Buffering(f64 0.0–1.0)`, `TimeChanged { time_us }`,
  `PositionChanged { position }`, `LengthChanged { length_us }`, `SeekableChanged(bool)`, `PausableChanged(bool)`,
  `ChapterChanged(i32)`, `TitleChanged(i32)`, `MediaChanged`, `Vout(u32)`,
  `EsAdded/EsDeleted/EsSelected { kind, id: String }`, `VolumeChanged`, `MutedChanged`, `SnapshotTaken`,
  `MediaParsed`, `MediaMetaChanged`, `MediaSubItemAdded`, `MediaPlayerNothingSpecial`…
- **Track ids are strings** end to end: 3.x numeric (`"4"`), 4.x opaque (`"spu/4"`, `"audio/2"`, `"video/1"`).
  `handle::MediaPlayer::{set_audio_track, set_video_track, set_spu}` take `&str`; `parse_v3_track_id` converts for 3.x.
- **Delays are milliseconds** on the public `MediaPlayer` API (`µs/1000.0` out, `ms*1000.0` in, `EPSILON = 0.0001`).
  Upstream's `double` is seconds; libvlc stores µs.
- **4.x `stop` is asynchronous.** `handle::MediaPlayer::wait_for_stopped` (≤5 s, no-op on 3.x) must be called before
  releasing a player, or libvlc's decoder threads are torn down underneath themselves (`SIGSEGV` in
  `vlc_mutex_lock` inside `libfaad`/`libsoxr`). `VlcMediaPlayer::{close, set_playback_item}` already do it.
- **Never call libvlc Stop/Play from inside a libvlc callback** (ADR-0003). The replay path spawns a thread. A
  selection libvlc reports is not echoed back: `VlcMediaPlayer` records the reported index in
  `engine_selected: Mutex<Option<i32>>` and the subtitle listener skips exactly that index.
- **4.x needs the capability/track/chapter callbacks** to look like 3.x: `on_capabilities_changed` (bitmask
  `seek 0x01`, `pause 0x02`, `change_rate 0x04`, `rewind 0x08`), `on_track_list_changed` (added 0 / removed 1 /
  updated 2), `on_track_selection_changed`, `on_chapter_selection_changed`. All four are wired.
- **Runtime differences** (both verified): the 3.x bundle has **no matroska demuxer** (plays via `libavformat`;
  chapter names come back `None`, `next_chapter` drops the stream to `Stopped`); 3.x `--aout=dummy` pins volume at 0
  and swallows `set_volume`/`set_muted`; 3.x never delivers `SeekableChanged` for the fixture; 4.x never emits
  `ESAdded` for an external subtitle added via `add_subtitle`; 4.x selects subtitle index 0 after load where 3.x
  leaves `-1`.
- **The core language table maps `fre`→French and `spa`→"Spanish; Castilian" but not `fra`**, matching the .NET
  culture table; a `fra` track keeps the raw tag in its label. Not a bug.
- **`MediaPlaybackState` has five members** (`None=0 … Paused=4`, no `Stopped`); libvlc `Stopped`/`EndReached` map to
  `None`.
- **`PlaybackMetadataItem` and `SnapshotSource` are blanket-implemented** over `PlaybackItem`/`MediaPlayer` (P4-B2);
  P4-B4's metadata service downcasts with `as_any`, it does not add impls.
- **Slot identity in `QueueSession` is `Arc::ptr_eq`**; the buffer cache keys on it. `media_buffer_indices` =
  current ± 2, at most 5, with List-repeat wrap (P4-B6 must call it, not re-derive it).
- **`VlcDialogHandler` progress dialogs are intentional no-ops** upstream; the attach half is done (P4-B3), the real
  UI sink is P7.
- **`ChapterList` leaks one `Box<[ChapterCue]>` per load** by design: the committed core trait returns `&[ChapterCue]`,
  which cannot come out of a lock. Bounded and documented at the site.
- **`Instance::new` returns `Arc<Instance>`**; `Media`/`MediaPlayer`/`Instance` are `Send + Sync` via documented
  `unsafe impl` (libvlc refcounts and documents cross-thread calls). This supersedes P4-B1's `!Send` contract.