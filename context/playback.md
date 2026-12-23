> **Authority note (2026-12-23):** this file is durable reference knowledge. Active rules, contracts and
> acceptance are in `ui_plan/`. Batch references below (P6–P10) are historical; each maps through
> `ui_plan/COVERAGE-MAP.md`. Status or process claims are not instructions. Where this file conflicts with
> `ui_plan/`, `ui_plan/` wins.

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
  changes. Window rule: `QueueService.GetMediaBufferIndices` — ported in P4-B2, see §2b.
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

### 2a. What P4-B1 actually built (verified 2026-12-18)

**Resolution order** (`screenbox_vlc::loader`), first candidate that yields a working pair wins:

1. `$SCREENBOX_LIBVLC_DIR` — explicit override; what the harness, tests and `--services-check` set.
2. `$LIBVLC_PATH` — the variable LibVLCSharp/`vlc.py` users already have.
3. `pkg-config --variable=libdir libvlc` — only if `pkg-config` exists **and** knows `libvlc`; absence is not an error.
4. The two dev bundles below, if present.
5. The system loader's default path (`libvlc.so.5`, then `libvlc.so.12`).

Per directory: `libvlccore.so.9` (or unversioned `libvlccore.so`) is `dlopen`ed `RTLD_NOW|RTLD_GLOBAL` **first** and the
handle is leaked for the process lifetime; then `libvlc.so.5`, then `libvlc.so.12`. The ABI is then probed by symbol, and
the matching table is resolved; **every** missing symbol is reported at once (`LoadError::MissingSymbols`), not the first
one. `VLC_PLUGIN_PATH` is set to `<dir>/vlc/plugins` when that directory exists and the variable is unset — it is never
overwritten, because the caller may have pointed it somewhere deliberate.

Environment summary: **only** `SCREENBOX_LIBVLC_DIR`/`LIBVLC_PATH` are inputs; `VLC_PLUGIN_PATH` is an output (read back
via `Libvlc::plugin_path()`). No CLI flag exists — the P0-B4 e2e marker contract is untouched.

**Symbol surface** — 127 symbols in `V3Api`, 115 in `V4Api`, all verified against the exports of both runtimes:

| Group | 3.x | 4.x |
|---|---|---|
| instance/version | `libvlc_new`, `_release`, `_retain`→void, `get_version`, `get_changeset`, `libvlc_free`, `log_set/unset` | same, but `_retain`→ptr, plus `libvlc_abi_version` |
| media | `media_new_path/location(inst,path)`, `add_option`, `release`, `retain`→void, `get_mrl`, `get_meta`, `get_duration`, `subitems`, `is_parsed`→int, `get_state`, `parse_async`, `parse_with_options`, `get_parsed_status`, `tracks_get/release` | `media_new_path/location(path)` **no instance**, `retain`→ptr, `is_parsed`→bool, `get_tracklist`, `tracklist_count/at/delete`, `media_track_retain/release`; no parse/state/tracks_get |
| media list | `media_list_new(inst)`, `count`, `item_at_index`, `lock/unlock/release` | `media_list_new()` |
| player | `media_player_new(inst)`, `set_media`, `get_media`, `play`→int, `pause`, `set_pause`, `stop` **void/sync**, `set_time` void, `get_time` ms, `get_position` f32, `set_position` f32, `set_rate`→int, `is_seekable`/`can_pause`→int, `get_state`, `will_play`, `next_frame`, `has_vout`, `add_slave`, `set_renderer`, `event_manager` | `media_player_new(inst,cbs,opaque)`, `new_from_media(inst,md,cbs,opaque)`, `stop_async`→int, `set_time(mp,i64,bool)`→int, `get_position` **f64**, `set_position(f64,bool)`→int, `is_seekable`/`can_pause`→bool, `previous_frame`, `get_tracklist`, `select_track`, `unselect_track_type`, `get_track_from_id`, `get_selected_track`; no `stop`, no `will_play`, no event manager |
| chapters/titles | `get/set_chapter`, `get_chapter_count[_for_title]`, `next/previous_chapter`, `get/set_title(int)`, `get_title_count`, `get_full_*_descriptions` + `*_release` (ms) | same, but `set_title(unsigned)` and description times in **µs** |
| audio | `get/set_volume`, `get/set_mute`, `get/set_delay` (µs), `audio_output_list_get/release`, `audio_output_set`, `audio_output_device_enum/list_get/device_set(mp,module,id)` **void** | `device_set(mp,id)`→int (no module); no `device_list_get` |
| video | `get_size`, `get_width/height`, `take_snapshot`, `set_aspect_ratio`, `set_scale`, `set_crop_geometry`, `set_deinterlace(mp,mode)` void, `get/set_spu`, `get_spu_count/description`, `get/set_track*`, `track_description_list_release` | `set_deinterlace(mp,int,mode)`→int, `set_crop_ratio/border/window`; **no** `get_width/height`, `set_crop_geometry`, `get/set_spu*`, `get/set_track*` |
| dialogs | `dialog_set_callbacks(inst,DialogCbsV3,data)`, `post_login/action`, `dismiss`, `set/get_context` | same with `DialogCbsV4` (no `pf_display_error`), plus `dialog_set_error_callback(inst, cb, data)` |
| events | `event_attach/detach/type_name` (3.x only) | — (constructor callbacks) |
| renderer | `renderer_discoverer_new(inst,name)`, `_release`, `_start/stop`, `_event_manager`, `item_name/type/icon_uri/flags`, `item_hold`, `item_release` | `renderer_discoverer_new(inst,name,cbs,opaque)`, `_destroy`, `_start/stop`, `item_name/type/icon_uri/flags`, `item_retain`, `item_release` |

**Two layout differences that are easy to get wrong:**
- `libvlc_video_track_t` gains `int i_multiview` after `pose` in 4.x, so `VideoTrackInfo` (v3) and `VideoTrackInfoV4` are
  **separate structs**. `MediaTrackData::video` in the v4 struct is only a prefix.
- `libvlc_title_description_t` / `libvlc_chapter_description_t` have the same shape in both, but the time fields are ms
  in 3.x and µs in 4.x.

**Event bridge (`handle.rs`)**: 3.x attaches 24 events (the upstream `VlcMediaPlayer.cs` set plus `Vout`,
`SnapshotTaken`, `MediaChanged`) on `libvlc_media_player_event_manager`, with one `Box<EventSink>` as userdata, detached
in `Drop` before the player is released. 4.x installs a `MediaPlayerCbsV4` whose struct and sink live in a
`Box<V4State>` owned by the player, so both pointers stay valid for the player's whole life. `PlayerEvent` is
`#[non_exhaustive]` and its times are **always µs**; the negative "unknown" sentinel (`-1`) is preserved rather than
multiplied (`-1 ms` would otherwise become `-1000 µs`).

**Two normalisations the probe found empirically (both fixed in `handle.rs`):**
- **Buffering is 0–100 in 3.x and 0–1 in 4.x.** The event is divided by 100 on the 3.x path; `PlayerEvent::Buffering` is
  always 0.0–1.0. Upstream divides by 100 for the same reason (`VlcPlayer_Buffering`).
- **3.x emits `TimeChanged` and `PositionChanged` as two events; 4.x folds both into `on_position_changed(us, pos)`.**
  The 4.x callback re-emits them as the two events so a consumer sees one shape on both backends. `TimeChanged` carries
  `time_us` only; `PositionChanged` carries the fraction only — upstream consumes only `TimeChanged`, so conflating them
  would have been a silent behaviour change.

**Deliberate gaps (documented, not forgotten):**
- **libvlc log callback is not bound.** `libvlc_log_cb` takes a C `va_list`, which cannot be soundly consumed from Rust
  without `vsnprintf`; forwarding libvlc's log stream is deferred to P4-B4, where the instance arguments (`--verbose`)
  are configured. `libvlc_log_set/unset` are in the tables so P4-B4 can add a callback then.
- **`VlcMediaPlayer`'s `RendererItem`/discoverer wrapper is P4-B4**, not P4-B1: the discoverer's 4.x constructor needs a
  callback struct and the item needs a retain/release owner, both of which belong with `RendererWatcher`.

**Observed on the reference machine (2026-12-18):** both runtimes load, probe and play the 12 s `clip-h264-aac.mp4`
fixture to `EndReached`; `Opening` → `Playing` → `EndReached` arrives in order on both. 100 create/play/destroy cycles
leave RSS flat (numbers in `context/batch-log.md`).

### 2b. Engine-neutral contracts & buffer window (P4-B2, verified 2026-12-18)

`screenbox-core::playback` is the port of everything above `VlcMediaPlayer`. No libvlc type appears in it
(`scripts/check-deps.sh` enforces the edge); `screenbox-vlc` maps `PlayerEvent` (§2a) onto it in P4-B3.

| Module | Upstream | Notes |
|---|---|---|
| `playback::traits` | `IMediaPlayer` (60 lines), `IPlaybackItem` (28), `IPlayerService` | `MediaPlayer`, `PlaybackItem`, `PlayerService` |
| `playback::events` | the 18 `IMediaPlayer` events | one `MediaPlayerEvent` enum + `MediaPlayerSubscription` guard |
| `playback::tracks` | `MediaTrack`, `AudioTrack`, `VideoTrack`, `SubtitleTrack`, `SingleSelectTrackList`, `ISubtitleTrackList` | same names + `DefaultSubtitleTrackList` |
| `playback::state` | `Windows.Foundation.Rect`, `DeviceInformation` | `Rect`, `AudioDevice` |
| `playback::buffer` | `PlayQueueBufferManager` (178 lines) + `QueueService.GetMediaBufferIndices` | `PlayQueueBufferManager<S>`, `media_buffer_indices` |
| `playback::dialog` | `VlcDialogHandler` minus libvlc | `handle_error`, `handle_login_async`, `handle_question_async` |

**Trait contract decisions (not in the C# source — they are Rust-specific):**

- **Every `MediaPlayer` method takes `&self`.** One player handle is shared by the player context, the buffer manager
  and several view models while libvlc mutates its own state from native threads; encoding that as interior mutability
  in the backend is honest and keeps the trait object-safe (`dyn MediaPlayer`).
- **`MediaPlayer` is deliberately `!Send`/`!Sync`.** A libvlc handle must be created, driven and dropped on one thread
  (`screenbox-vlc::handle`), and requiring `Send + Sync` would force the scripted test double to be thread-safe for a
  use that does not exist. The player is owned by `PlayerContext<P>`, passed as `&dyn MediaPlayer` on that thread, and
  **data** (events) crosses threads instead of the handle. `PlaybackItem` **is** `Send + Sync`: the buffer manager
  caches items and the UI reads track lists from another thread.
- **`PlaybackItem` is disposed explicitly and on drop.** `dispose(&self)` is idempotent (`is_disposed()` reports it);
  implementations also release the native handle in `Drop`, so a missed call is not a leak (libvlc `Media` is
  refcounted).
- **Async is folded into plain values.** `wait_for_parsed(timeout, token) -> bool` and
  `expand_sub_items(timeout, token) -> Vec<ExpandedMediaItem>` are synchronous (the core has no runtime); timeout and
  cancellation return `false`/empty, which lands in the callers' existing "parsing failed" path.
- **Units are upstream's, except the two delays:** `TimeSpan` for times, `0.0..=1.0` for `volume`/`buffering_progress`,
  multiplier for `playback_rate`. `audio_delay`/`subtitle_delay` are **milliseconds**, not upstream's seconds —
  milliseconds are the resolution libvlc stores, so a set/get round trip cannot drift (§2c). libvlc's percent and µs
  conversions stay in `screenbox-vlc`.
- **`audio_device()` returns `None`, always.** `VlcMediaPlayer.cs:203` is `get => null; // TODO: Implement AudioDevice
  getter`; the port keeps the behaviour instead of inventing a value. The setter follows
  `value?.Id ?? OutputDevice`, returns early when both are missing, then `SetOutputDevice(id)`.
- **`MediaPlaybackState` has five members, no `Stopped`** (§ above; `VlcMediaPlayer` maps libvlc `Stopped`/`EndReached`
  to `None`).
- **`PlaybackMetadataItem` is blanket-implemented over `PlaybackItem`** (P2-B4 left it waiting): `source()`/`as_any()`
  forward, which is what `VlcMetadataService`'s `is VlcPlaybackItem` downcast becomes in P4-B4.
- **`SnapshotSource` (P2-B2) is blanket-implemented over `MediaPlayer`**, so `SaveSnapshotAsync` takes any player.
- **`EventListenerStore`** is the listener table both `VlcMediaPlayer` and `TestMediaPlayer` use; handlers are
  `Send + Sync` `Fn(MediaPlayerEvent)`, cloned out of the lock before dispatch (a handler may subscribe/unsubscribe
  mid-dispatch), and `MediaPlayerSubscription` holds a `Weak` so a guard outliving its player is inert.

**Event delivery model:** events arrive on the thread that observed them — for the backend, a **libvlc native thread**,
never the thread that called `play()`. Handlers must not block and must not call `play`/`stop` on the player they came
from (ADR-0003). Consumers marshal onto the UI thread with `Dispatcher`, exactly as `PlayQueueCoordinator` does with
`DispatcherQueue.TryEnqueue`. `PlaybackItemChanged` keeps both handles (`new`, `old`); every other
`ValueChangedEventArgs<T>` payload keeps only the new value because no upstream handler reads the old one.

**Track label rule** (`MediaTrack.GetFullLabel`, `MediaTrack.cs:49-62`): empty label → the language display name; both
non-empty and different → `"{label} ({language})"`; otherwise the label as written. Language normalization goes
through `helpers::language::track_language` **first** (`eng` → tag `en`, name `English`), so the parentheses show the
name, not the raw code. `AudioTrack`/`VideoTrack` pass `label ?? name`; `SubtitleTrack` passes `label ?? ""` and uses
`MediaTrackKind::TimedMetadata`. `SingleSelectTrackList` starts at `-1` and fires `selected_index` listeners only on a
real change (audio/video lists set `0` themselves, subtitles stay `-1`).

**Interior mutability in the track list.** Upstream's list is a mutable C# object; the port's is shared
(`&SingleSelectTrackList<T>`) because a playback item is `Arc<dyn PlaybackItem>` handed to the UI while libvlc threads
may still append tracks and rewrite the selected subtitle's id. The list guards its state with a `Mutex` and runs
listeners **after** releasing the lock, so a listener may read the list or select another track without deadlocking.

**Buffer window rule** (`QueueService.GetMediaBufferIndices`, `QueueService.cs:451`), ported verbatim as
`playback::buffer::media_buffer_indices(current_index, queue_count, repeat_mode)`:

```
currentIndex < 0 || queueCount == 0            -> []
start = max(currentIndex - 2, 0)
end   = min(currentIndex + 2, queueCount - 1)
indices = start..=end                                   // at most 5
if repeatMode == List && indices.Count < 5:
    start == 0 && end < queueCount - 1        -> append queueCount - 1
    start > 0  && end == queueCount - 1       -> insert 0 at the front
```

The wrap is **asymmetric on purpose**: 10 items at index 0 → `[0,1,2,9]`; at index 9 → `[0,7,8,9]`; a full window
(index 2) never wraps. `Track` repeat never wraps. A short queue is not padded with itself (`[0,1]` for 2 items).
Arithmetic is signed like C#'s `int`, so an out-of-range `current_index` behaves identically (the index is allowed to
drift out of range). P4-B6's `QueueService` must call this function, not re-derive it. Test: index 3 of 10 →
`[1,2,3,4,5]`.

**Buffer manager mechanics:** cache keyed by slot identity (`Arc::ptr_eq`, upstream's `ReferenceEquals`), never by
media or slot value, so duplicate media in two slots buffers two independent items. `update_buffer` disposes old window
slots not in the new window **by identity**, pre-creates items for the new window only when `player.is_some()`, then
replaces the window. A disposed manager no-ops and returns `None`; `clear()`/`dispose()` are idempotent, and `Drop`
delegates to `dispose`. Failure path: upstream sends
`new NotificationMessage(Error, MediaLoadFailed, message: $"{location}\n{error.Message}")` — **message only, no
title**; the port broadcasts the same `NotificationMessage` when a `MessageSender` was injected and caches nothing, so
the next attempt retries.

**Dialog decisions (`VlcDialogHandler`, pure half).** `ReplySlot` only holds a value, so "the wait failed" and "the
wait was cancelled" cannot be expressed in the reply type. They are expressed by the caller: `send_dialog_request`
takes a `wait` closure returning `DialogReply<T>` = `Answered(T) | Unclaimed | Failed | Cancelled`, which is the four
ways upstream's `await request.Response` can finish. Order of checks, each with a different consequence:
(1) token cancelled before sending → no message, no callback; (2) `Unclaimed` → `dismiss`; `Failed` → log + `dismiss`
unless the token was cancelled; `Cancelled` → nothing; (3) reply in hand but token cancelled meanwhile → nothing, and
**no** dismiss (the dialog is already gone). Login: `Some(credentials)` → `post_login(username, password, store)`,
`None` → `dismiss`. Question: `Primary` → `post_action(1)`, `Secondary` → `post_action(2)`, `None` → `dismiss`.
`handle_error` is `Error` + `NotificationKind::None` (not `MediaLoadFailed`) with title/message defaulting to `""`.
`TryDismiss`'s `try/catch` disappears: Rust callbacks return `()`, so the dismiss callback is called directly.
`DisplayProgress`/`UpdateProgress` are intentional no-ops upstream and are not ported. `Attach(LibVLC)` is P4-B3.

### 2c. libvlc implementation of the contracts (P4-B3, verified 2026-12-18)

`screenbox-vlc::player` is the engine side. Every engine-neutral trait from §2b now has a libvlc implementation, and
`handle.rs` gained the wrappers they need (chapter/title descriptions, media and player track lists, audio output
devices, dialog callbacks). No libvlc type leaves the crate.

| Module | Content |
|---|---|
| `player::vlc_player` | `VlcMediaPlayer` (`MediaPlayer`), the `PlayerEvent` → `MediaPlayerEvent` bridge, item handlers |
| `player::item` | `VlcPlaybackItem` (`PlaybackItem`), `from_any`, `refresh_tracks`, `expand_sub_items` |
| `player::tracks` | `audio_tracks`/`video_tracks`/`subtitle_tracks` mappers, `VlcSubtitleTrackList` |
| `player::chapters` | `ChapterList`, `load_into`, ms/µs normalisation |
| `player::dialogs` | `DialogRequest`, `DialogResponder`, `DialogSink`, `DialogRegistration` |
| `player::vlc_media` | `file_mrl`, `is_parsed`, parse/poll helpers |

**Event mapping (`PlayerEvent` → `MediaPlayerEvent`).** State transitions are collapsed: libvlc's `Stopped` and
`EndReached` both become `MediaPlaybackState::None` (the five-member enum has no `Stopped`), `Opening` maps straight
across, `Buffering` is the 0–1 progress the handle already normalises, and `EncounteredError` raises `MediaFailed`.
`TimeChanged` drives `PositionChanged`, `LengthChanged` drives `NaturalDurationChanged`, `SeekableChanged`/`PausableChanged`
drive `CanSeekChanged`, `ChapterChanged` re-reads the chapter cue from the loaded list, and `EsAdded`/`EsSelected` are
consumed by the item (subtitle id rewrite, selection) rather than re-emitted. `MediaEnded` is raised once per natural
end and the replay path spawns a thread instead of calling `stop`/`play` from the callback (ADR-0003).

**Track ids are strings.** 3.x ids are `int`; 4.x ids are opaque (`"video/1"`, `"audio/2"`, `"spu/4"`). Everything that
carries an id — `PlayerEvent::{EsAdded,EsDeleted,EsSelected}.id`, `SubtitleTrackList::notify_track_added`,
`VlcSubtitleTrackList::{select_vlc_spu,delay_spu}`, `handle::MediaPlayer::{set_audio_track,set_video_track,set_spu}` —
takes `&str`/`String`, and `parse_v3_track_id` converts to `i32` on the 3.x path only (`-1` for "off"/unparseable).

**4.x callback table.** 4.x has no event manager: `MediaPlayerCbsV4` is installed at construction and must cover
everything the shared event table exposes. Beyond the 3.x-shaped callbacks, the bridge wires
`on_capabilities_changed` (bitmask: `seek 0x01`, `pause 0x02`, `change_rate 0x04`, `rewind 0x08`; re-emitted as
`SeekableChanged`/`PausableChanged` so both backends look alike), `on_track_list_changed` (`added 0`/`removed 1`/
`updated 2`; `updated` ignored), `on_track_selection_changed` (NULL selection → `"-1"`) and
`on_chapter_selection_changed`. Omitting them leaves 4.x silently event-blind — no `ChapterChanged`, no `ESAdded` for
an external subtitle.

**Teardown must wait for 4.x's asynchronous stop.** `libvlc_media_player_stop_async` only schedules the stop; libvlc's
header says to wait for the `libvlc_Stopped` state before assuming the input and decoder threads are gone. Releasing
the player earlier tears libvlc's own decoder threads down underneath themselves — an intermittent `SIGSEGV` in
`vlc_mutex_lock` inside `libfaad`/`libsoxr`, after the caller's work had already finished. `handle::MediaPlayer::wait_for_stopped`
polls for up to 5 s (no-op on 3.x, whose stop is synchronous) and `close`/`set_playback_item(None)` call it.

**Never echo an engine selection back.** `EsSelected` updates a track list, whose selection listener calls back into
libvlc — on libvlc's own callback thread. `VlcMediaPlayer` records the index libvlc just reported (`Mutex<Option<i32>>`,
cleared by an RAII guard) and the subtitle listener skips exactly that index. Storing the index rather than a flag means
a user selection racing the callback still reaches libvlc.

**Delay units are milliseconds.** `µs/1000.0` out, `ms * 1000.0` in, `EPSILON = 0.0001` so a no-op set raises nothing.
Upstream's `double` properties are seconds; milliseconds are the resolution libvlc stores, so a round trip cannot drift.

**Chapters.** `ChapterList` keeps a `Mutex<&'static [ChapterCue]>` and each load leaks one `Box<[ChapterCue]>` before
swapping the pointer, because the committed core trait returns `&[ChapterCue]` and a slice cannot come out of a lock.
The leak is bounded (a handful of loads per item) and documented at the site. Times are normalised to milliseconds via
`Backend::time_unit()` (3.x descriptions are ms, 4.x µs) and converted with `helpers::chapter::from_vlc_descriptions`.

**Dialogs are non-blocking by construction.** The C callback builds an owned, `Send` `DialogRequest` and hands it to a
`DialogSink`, then returns; the sink's thread runs the core `handle_login_async`/`handle_question_async` (§2b) and
replies through `DialogResponder`, which posts `post_login`/`post_action`/`dismiss` and is idempotent via `AtomicBool`.
`DialogRegistration` owns the callback struct and unregisters on drop. `DisplayProgress`/`UpdateProgress` stay no-ops.
The app's sink (a UI-thread marshal) is P7; the tests use an inline sink.

**Runtime differences recorded so they are not mistaken for port bugs** (both runtimes verified 2026-12-18):

| Behaviour | 3.0.24 | 4.0.0-dev |
|---|---|---|
| matroska demuxer | absent (plays via `libavformat`) | present |
| chapter names | `psz_name` is `None` | `" Chapter One"` (leading space kept) |
| `next_chapter` on the mkv | seeks then drops to `Stopped` | works |
| `--aout=dummy` | volume stays 0; `set_volume`/`set_muted` swallowed | volume `-1` |
| `SeekableChanged` | never delivered for the fixture | capability bit, not the event |
| external subtitle via `add_subtitle` | `ESAdded` arrives, id rewritten from `"-1"` | no `ESAdded`; stays pending |
| audio labels | `["eng (English)", "fra"]` | `["English stereo (English)", "French stereo (fra)"]` |
| video track id | `"0"` | `"video/1"` |
| subtitle selection after load | `-1` | `0` |

The core language table maps `fre`→French and `spa`→"Spanish; Castilian" but **not** `fra`, matching the .NET culture
table upstream uses, so a `fra` track keeps the raw tag in its label.

### 2d. Services layer (P4-B4, verified 2026-12-18)

`screenbox-vlc::services` implements the core service contracts and helpers on top of `handle.rs`/`player`; no libvlc
type leaks into `screenbox-core`.

| Module | Content |
|---|---|
| `services::player` | `PlayerService` (`initialize`, `create_playback_item`, `dispose_player`), `instance_arguments` |
| `services::metadata` | `VlcMetadataService` (`PlaybackMetadataService`), `MetaSource` + `build_media_info` mapping |
| `services::renderer` | `Renderer` model + `snapshot()`, `RendererWatcher` (`start`/`stop`/`renderers`/`on_found`/`on_lost`), `CastService` |
| `services::audio_device` | `output_devices`, `output_device`, `set_output_device` over `handle::MediaPlayer` |

**LibVLC instance arguments** (`instance_arguments(swap_chain_options)`; upstream `PlayerService.InitializeLibVlc`):

| Upstream argument | Port | Reason |
|---|---|---|
| `--verbose=3` (DEBUG) / `--verbose=0` (Release) | kept, `cfg!(debug_assertions)` | same verbosity |
| `--aout=winstore` | **dropped** | WinRT audio module, Windows-only; libvlc auto-selects PulseAudio/PipeWire/ALSA |
| `--no-osd` | kept | upstream passes it on every platform |
| `--d3d11-upscale-mode` (WinUI) | **dropped** | Direct3D 11 only; Linux vout options arrive via `swap_chain_options` in P4-B5 |
| `--sout-chromecast-conversion-quality=0` | commented out upstream, not passed | — |
| `swap_chain_options` | appended verbatim | P4-B5's Linux vout options |

`--no-video-title-show` is **not** passed because upstream does not pass it. No `libvlc_log_set` bridge is
installed: the callback receives a `va_list` and Rust stable has no safe way to format one (needs `vsnprintf`);
libvlc writes its own log to stderr at the level `--verbose` sets. Instance/player creation failure logs through
`tracing::error!` and returns `None` (never panics). `initialize` does **not** attach the dialog bridge:
`DialogRegistration::attach` needs the app's `DialogSink` (P7, UI-thread marshal), and `player::dialogs` is the
bridge; the gated player test installs an inline sink. `dispose_player` downcasts to `VlcMediaPlayer`, calls
`close()` (waits for 4.x async stop) and drops the `Arc`, releasing the instance.

**`create_playback_item`** rejects any non-`VlcMediaPlayer` with `PlaybackItemError::UnsupportedSource` (upstream
throws `NotSupportedException`), builds `Media` with `media_from_path` for file sources and `media_from_location` for
URI sources (other source kinds → `UnsupportedSource`), applies each `options` entry with `media.add_option`, and
returns a `VlcPlaybackItem` with a `None` `MediaSourceFactory` (expansion returns empty until P4-B6 wires the
playlist reader). **`UpdateMediaOptionsMessage`** is received by `PlayQueueCoordinator` upstream and in the port
(P4-B6, D8), not here: options are per-media-descriptor, applied at creation, and option updates replace the
descriptor without stopping playback. Publishing the created player into `PlayerContext` is likewise P4-B6.

**Metadata** (`VlcMetadataService::get_media_info` over `PlaybackMetadataItem`):
- downcasts `PlaybackMetadataItem::as_any` to `VlcPlaybackItem`; anything else → `None` (upstream throws).
- waits for parse through `parse_and_wait` (10 s, cancellation-aware) only when not already parsed; cancelled →
  `None`; if still not parsed and not playing and no tracks → `None` (4.x has no `ParsedStatus`/`State` media
  query, so "parsed" is `is_parsed()` and "playing" is unreachable there; parsed tracks make the check pass).
- maps upstream `VlcMediaExtensions.GetMediaInfo` exactly: any video track → `Video`; else parsed/playing/with
  tracks → `Music`; else `Unknown`. Width/height from the first video track with `width > 0`; first non-zero
  bitrate per kind; duration = `duration_us > 0` → µs → `TimeSpan`, else zero. `MusicInfo`: title, artist, album,
  album artist, genre, track number, year, duration, bitrate = audio bitrate (composers empty). `VideoInfo`: title,
  subtitle = `Description`, year, duration, width, height, bitrate = video bitrate, show name, season, episode
  (producers/writers empty). Artwork URL is kept only when absolute and not `file:`. Title normalization: blank →
  `Guid.TryParse` shape (via `SessionId::from_str`) → equals percent-decoded last MRL segment → `""`. Track number:
  `"3/12"` → 3. Year: integer → first 4 chars → `DateTimeOffset::from_str` (offset-required, so naive dates keep the
  4-char value upstream's `DateTimeOffset.TryParse` would reinterpret). `VlcTrackInfo` gained `bitrate`, `width`,
  `height` for this mapping.

**Renderer discovery** — runtime status on Linux (verified 2026-12-18):

| Runtime | `renderer_discoverer_list_get` | `RendererWatcher::start()` | Renderers discovered |
|---|---|---|---|
| VLC 3.0.24 | **0** entries (no renderer discovery modules shipped) | `false` | none |
| VLC 4.0.0-dev | **4** entries (`upnp_renderer` ×2, `avahi_renderer` ×2) | `true` (first discoverer that starts is kept) | asynchronous (`upnp`/`avahi` callbacks) |

`handle::RendererItem` holds one libvlc reference (`libvlc_renderer_item_hold` on 3.x / `_retain` on 4.x, released on
drop); `RendererDiscoverer` owns a 3.x event manager (`RENDERER_DISCOVERER_ITEM_ADDED 0x502`/`_DELETED 0x503`) or a
4.x `RendererDiscovererCbsV4 { version: 0, on_item_added, on_item_removed }`, releases/destroys in `Drop`, and
exposes `start()`/`stop()`. `services::renderer::Renderer` caches name/type/icon/capabilities (flags: `CAN_AUDIO
0x0001`, `CAN_VIDEO 0x0002`) with an `AtomicBool` availability (flipped false by `dispose`; `snapshot()` yields the
core model). `RendererWatcher::stop` stops discovery, marks listed renderers unavailable, clears the list, and raises
no lost events; `start` on a started watcher returns `true`. `CastService::create_renderer_watcher` rejects non-VLC
players (`None`), and `set_active_renderer` calls `libvlc_media_player_set_renderer` via
`handle::MediaPlayer::set_renderer(Option<&RendererItem>)` (returns `rc == 0`; `None`/disposed clears the active
renderer). Full network cast verification is P8-B4. Discovery callbacks run on libvlc's thread and listeners are
`Send + Sync`.

**Audio devices** (`services::audio_device`): both runtimes export `libvlc_audio_output_device_enum` and
`_list_release`; the port walks `AudioOutputDevice { p_next, psz_device, psz_description }`, copies both strings,
and releases the list once. The core `MediaPlayer::audio_device()` getter stays `None` (upstream's getter is a TODO);
`handle::MediaPlayer::output_device()` reads libvlc's current id, and `services::audio_device::set_output_device`
mirrors upstream's setter: `device.id ?? output_device`, no call when neither is known — `None` therefore means
"keep current", not "unset". Verified:
- **3.0.24**: lists ALSA/PipeWire devices (`null`, `pipewire`, `default`, `sysdefault:CARD=PCH`, …).
- **4.0.0-dev**: lists 2 devices (`"52"` "Built-in Audio Analog Stereo" and `"6798"` "Serpantinum").

### Output bridge candidates (decision benchmark in P4-B5, ADR-R2b)

- (a) `libvlc_video_set_callbacks` + `set_format_callbacks` (`vmem`) writing into a reusable 3-slot GPU-upload ring
  (RGBA/RV32 matching wgpu texture format), minimal work in callback, drop/overwrite policy to avoid decoder stall.
- (b) native libvlc vout into X11 window id (`libvlc_media_player_set_xwindow`) or Wayland embedded surface on
  Xwayland/native compositor; UI hosts/composites the child window.
- Bench matrix: 720p30/1080p60/4K30 — frame copy cost, CPU%, frame latency, dropped frames, RSS; plus no-per-frame
  allocations in bridge (counting allocator), resize/HiDPI/crop/aspect/surface-loss/fullscreen/PiP transitions.
- Snapshot (`video_take_snapshot`) and frame stepping require real video output — test under chosen bridge.

### 2e. Video output bridge, audio integration & display inhibitor (P4-B5, verified 2026-12-19)

**Chosen bridge — Option A: `vmem` → reusable `wgpu` texture → egui image (primary).** Option B
(`libvlc_media_player_set_xwindow` into an application-owned X11 window) is implemented as the X11 fallback and
benchmark baseline. Rationale: the ADR-R1 UI is egui + wgpu, and only a `wgpu` texture can be composited inside
the Fluent shell, under Wayland/Hyprland as well as X11, with fit/rotation/crop/fullscreen/overlays handled in one
layout path. `xwindow` cannot be embedded into an egui panel or a Wayland surface; it also requires a runtime
whose libvlc ships an X11 video-output module. Verified in this environment: the VLC 3.0.24 dev bundle's
`video_output` plugins are `fb/dummy/vmem/yuv` (no xcb/x11, so its xwindow playback logs `video output creation
failed`; the API attach/detach test still passes), while VLC 4.0.0-dev has the XCB/X11 plugins and creates the
native output (window-close message on detach). Bench numbers are in `context/performance.md`.

**`screenbox-vlc::output::vmem` format and ring:**
- Format callback overrides chroma to **`BGRA`**, sets `pitches[0] = width * 4`, `lines[0] = height`, and
  returns **3** reusable slots. `BGRA` gives bytes `B, G, R, X` on little-endian Linux, i.e.
  `wgpu::TextureFormat::Bgra8Unorm` (gamma space, as egui samples user textures): verified with a solid-red clip
  on both runtimes. **Do not negotiate `RV32` across versions**: VLC 3 maps it to the same `B,G,R,X` packed
  layout, but VLC 4 aliases `RV32` to its XRGB codec (bytes `X,R,G,B`; the solid-red byte check read
  `[255,252,0,0]`). `CHROMA_BGRA`/`VmemFormat::is_bgra()` and
  `VideoPixelFormat::from_chroma(*b"BGRA") -> Bgra8Unorm` are the canonical names.
- **Padding:** libvlc passes decoder-aligned storage dimensions to the format callback, not necessarily the
  visible picture size. Measured on VLC 3.0.24: 320x240 → 320x258, 64x64 → 64x66 (width aligned to 16, height to
  32 + 2), 1280x720 → 1280x738, 1920x1080 → 1920x1090. VLC's converter keeps the visible picture 1:1 in the
  top-left and replicates padding on the right/bottom. `VmemFormat` records the buffer dimensions; the visible
  size comes from media track info (`libvlc_video_get_size` → `VlcMediaPlayer::natural_video_width/height`),
  and the UI crops the top-left visible region (e.g. `VideoCrop::new(0,0,vis_w/buf_w,vis_h/buf_h)` with padded
  source size) before fit/rotation.
- **Ring:** three slots (`EMPTY → WRITING → DECODED → READY → READING → EMPTY`), each with its own buffer
  allocation; buffers are allocated/reallocated only in the format callback (reused across cleanup/stop/resize).
  Lock reserves a free slot; unlock marks decoded; display stamps a sequence and publishes
  `(sequence, slot)` in one atomic word; UI takes the newest `READY` slot through
  `VmemOutput::with_latest_frame` and releases it to `EMPTY` even on panic. If all three are busy the decoder
  waits; an unconsumed `READY` frame is overwritten and counted in `frames_dropped`. No heap allocation, lock or
  condition wait occurs on the callback/with-frame path — proven by a unit test with a thread-local counting
  allocator. The `Arc<VmemState>` is kept alive by `handle::MediaPlayer::vmem_keepalive` until after libvlc
  releases the player, so dropping the UI handle early is safe.
- **Pause behaviour (VLC 3):** libvlc calls the vmem callbacks at picture presentation time, but while paused it
  periodically redraws the held picture (`display` repeats lock/unlock/display with identical pixels). The
  sequence and counters therefore may keep advancing while `playback_state()` is `Paused`; the UI should hold
  the last uploaded texture and not assume "paused = no callback". The gated test asserts paused state and stable
  format, not frozen counters.
- **Snapshot:** `try_take_snapshot` works while vmem is active (verified: PNG produced on both runtimes).

**`screenbox-ui::video` contract:** pure layout types `VideoFit {Contain, Cover, Stretch}`,
`VideoRotation {None, Clockwise90, Clockwise180, Clockwise270}`, `VideoCrop` (normalized source rect,
sanitized), `layout_video(container, video_size, fit, rotation, crop)` (rotation swaps dimensions; contain
letterboxes; cover overflows and clips; stretch fills), `compute_surface_extent`/`surface_scale_matrix` (port of
`SwapChainPanel` scaling math), `rotated_corner_uvs`. `VideoTexture` owns a `wgpu` texture + view and
uploads with `queue.write_texture` (`from_pixel_format`, `resize`, `register`/`free` with
`egui_wgpu::Renderer`). `VideoSurface` holds fit/rotation/crop/background and paints background + texture
(`Painter::image` for 0/180, a quad `Mesh` with rotated UVs for 90/270). 15 unit tests cover layout, crop,
extent/scale, pixel format mapping and texture errors.

**Audio integration:**
- `VlcMediaPlayer::volume()`/`set_volume(f64)` use normalized volume where **1.0 = 100%** and boosts up to
  **2.0 = 200%**; mapping to libvlc's integer gain is `volume * 100` (truncating, as upstream) and back
  `gain / 100.0`. Unit tests cover 0.5/1.0/1.25/2.0 and zero/negative gains. `set_volume` skips the call when
  the current libvlc value is negative (no audio output) or already equal.
- `services::audio_device`: existing enumeration + `set_output_device` selection rule (now handles
  `None`/unknown current without calling libvlc) plus `AudioDeviceSnapshot { devices(), current() }`,
  `AudioDeviceDelta { previous(), current(), current_device_changed(), device_list_changed() }` and
  `AudioDeviceWatcher { new(), last(), poll() }`. Linux has no direct `DefaultAudioRenderDeviceChanged`;
  the watcher is a low-rate polling replacement (call from UI/settings, not per frame), while libvlc's own
  `MediaPlayerAudioDevice` event remains mapped to `PlayerEvent::AudioDeviceChanged`. Unit tests cover
  unchanged snapshots, device list/current changes and selection behaviour; gated `tests/output.rs` covers
  audio device selection/volume/watch on VLC 3 and 4.

**Display inhibitor — `screenbox-app::platform::screen_saver::DisplayRequestTracker`:** port of upstream's
refcounted `DisplayRequestTracker`. `request_active()` acquires on `0 → 1`; `request_release()` releases on
`1 → 0`; `Drop` releases. Backends are tried in order: `org.freedesktop.ScreenSaver` (`/org/freedesktop/
ScreenSaver`, `Inhibit(s app, s reason) -> u cookie`, `UnInhibit(u cookie)`) then
`org.gnome.SessionManager` (`/org/gnome/SessionManager`, `Inhibit(s app, u app_id, u xid, s reason, u flags)`,
`Uninhibit(u cookie)`). Calls are synchronous `zbus` blocking calls (control path: play/pause/stop/drop);
failures are logged and swallowed so a missing screen saver never blocks playback. `new()`,
`with_connection(Connection)`, `is_active()`, `active_requests()`, `held_cookie()` are exposed. Tests spin up
a private `dbus-daemon --session --nofork` with mock `ScreenSaver` and GNOME services (skip if `dbus-daemon`
is absent) and verify refcounting, cookie use, fallback order and no-bus behaviour (4 tests). Wiring these calls
into the player page lifecycle (play/resume → active, pause/stop/drop → release) belongs to the player UI batch
(P7-B10); P4-B5 delivers and verifies the tracker itself.

### 2f. Play queue: `QueueService`, `PlayQueueCoordinator` & transport seam (P4-B6, verified 2026-12-19)

`screenbox-core::queue` is the play queue. Three files, one owner per concern: `service.rs` builds and reshapes
sessions (pure), `coordinator.rs` is the **single writer** of `PlayQueueContext` and the only place that turns queue
state into player calls, `transport.rs` is the seam MPRIS2 plugs into in P8-B1. Slots are
`QueueItemViewModel<M>` (`view_models::queue_item`), the concrete type upstream also fixes; `M` is any `QueueMedia`
(`TestMedia` in tests, `MediaViewModel` in P5-B3).

**Slot identity and origin.** `QueueSession<Slot<M>>` keys everything by `Arc::ptr_eq` on the slot, never by media:
the same file twice is two independent slots with independent `is_media_active`/`is_playing` flags (both `AtomicBool`,
so badges can be read without a borrow). `QueueOrigin { kind, source, token, entry_id }` is stamped once when a
session is built and travels with the slot through shuffle, enqueue and removal; a slot's origin is `None` for a
plain file and `Some` for a collection entry. `QueueService::try_parse_queue` deliberately drops the `start` handle
before `session.set_origin(..)`, because `Arc::get_mut` needs unique ownership of the slot.

**Buffer window rule** (ported in P4-B2, reused here). `QueueService::get_media_buffer_indices(current, count,
repeat)` is the exact upstream window: current ± 2, clamped to five entries, wrapping only under
`MediaPlaybackAutoRepeatMode::List`. The coordinator feeds it to `PlayQueueBufferManager` on every queue/current
change; eviction is by slot identity, so a re-ordered queue does not recreate playback items it already has.

**Shuffle.** `QueueService::shuffle` permutes in place with a `QueueRandom` (default: seeded xorshift, no `rand`
dependency) and stores the pre-shuffle order as a `ShuffleBackup` **only when the session is non-empty and has no
backup yet**; `restore_from_shuffle` replays it and clears the backup; `update_shuffle_backup` keeps the backup in
step when items are added/removed while shuffled. Turning shuffle off with no backup drops the shuffle flag instead
of inventing an order (`session_without_shuffle`). The coordinator re-derives the current index after every shuffle
so the playing slot stays current.

**Session and origin semantics.** `BroadcastSessionStarted(origin, media, replaced_entry_id)` is deduped on
`(session_id, entry_id)` unless `replaced_entry_id` is set — that is the placeholder-expansion upgrade path
(`apply_expanded_sub_items`), which replaces the placeholder slot in place and re-broadcasts with the real entry id
so recent-items tracking records the playable entry, not the placeholder. Collection origins are recorded on the
first play only; single-media origins are recorded every time. `OnCollectionChanged` (any enqueue/remove/insert)
updates the shuffle backup, the buffer window and the total duration, **clears the session when the queue becomes
empty**, and drops the neighboring-files query on manual edits (the query only survives for a single-file queue that
has not been edited).

**Deadlock-safe advance (ADR-0003).** `MediaEnded`, `MediaFailed` and `PlaybackStateChanged` arrive on libvlc native
threads. `subscribe_player_events` forwards exactly those three over `std::sync::mpsc`; `PlayQueueCoordinator::drain()`
applies them on the UI thread. The callback therefore only ever sends — no libvlc call, no lock held across a player
call, and no `Task.Run` equivalent (upstream's offload exists only to escape the callback thread). `drain()` returns
the number of notices applied, so a UI loop can cheaply no-op. Repeat-one is handled by seeking to zero on the
player, repeat-all by `PlaybackControlService::handle_media_ended` wrapping to index 0.

**Message wiring.** `PlayQueueCoordinator::subscribe(&Rc<RefCell<Self>>, &Rc<MessageBus>)` returns a
`CoordinatorSubscriptions` guard (drop = unsubscribe) for: `PlayMediaMessage` (clear unless `existing`; `existing`
reuses the matching slot and expands it), `SetQueueMessage` (adopts the session as given — the caller must not keep
mutating it; `should_play` is downgraded when the session has no current item or no player exists yet),
`ClearQueueMessage`, `UpdateMediaOptionsMessage` (keeps only `:option` tokens, no-ops when unchanged, replaces the
options on the shared media handle in place, and evicts every buffered playback item for that media **except the
current slot**, which is playing with the old options), `QueueRequestMessage` and
`QueuePlaybackStateRequestMessage` (request/response snapshots), and
`PropertyChangedMessage<Option<Arc<dyn MediaPlayer>>>`.

**Deferred play.** Until `PlayerContext` publishes a player, play requests are kept in `DeferredPlay`
(`Media { media, existing }` or `CurrentItem`) and replayed by `drain()` after `on_player_changed` runs
`process_media_player_ready` — upstream's `_delayPlay`. Replacing the player drops the old event queue (and therefore
its subscription) first, so a stale `MediaEnded` from a torn-down player cannot advance the new queue.

**Transport seam.** `MediaTransportControls` is object-safe and `Send + Sync`: `update_display(Option<TransportDisplay>)`,
`set_playback_state`, `set_auto_repeat_mode`, `set_shuffle_enabled`, `clear`. `TransportDisplay { location, title,
caption }` carries only what SMTC/MPRIS needs, so `screenbox-core` never names D-Bus. `NoopTransportControls` is the
test/app placeholder; P8-B1 implements it over `org.mpris.MediaPlayer2`. `clear()` closes the transport session, which
is what stops a stale now-playing entry outliving the queue.

**Size limits.** `MAX_QUEUE_SIZE = 10_000` (upstream `MaxQueueSize`) caps every builder; `QueueService` never returns a
session larger than that, and `add_neighboring_files` truncates at the cap.

## 3. Platform substitute facts

- **Media transport:** Windows SMTC → **MPRIS2** `org.mpris.MediaPlayer2.screenbox` via `zbus` (P8-B1): root + Player
  interfaces, PropertiesChanged signals, metadata/artwork mapping; coordinator transport trait decouples core from D-Bus.
- **Screen saver inhibitor:** D-Bus `org.freedesktop.ScreenSaver.Inhibit`/`UnInhibit` (+ GNOME fallback) while playing;
  release on pause/stop. Mock D-Bus unit test. (**P4-B5 done**: `DisplayRequestTracker` in §2e uses freedesktop then GNOME fallback; player-page wiring in P7-B10.)
- **Casting:** Linux libvlc renderer discoverer status probed in P4-B4: VLC 3.0.24 ships **no** discovery modules
  (4 entries on VLC 4.0.0-dev: `upnp_renderer`/`avahi_renderer`); UI must degrade gracefully (empty state) and
  support test-mode renderer injection (`SCREENBOX_TEST_RENDERERS`). Full network cast verification is P8-B4.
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

- [ ] P0-B2: libvlc load spike version output + plugin path requirements. — **done**: see §2, both runtimes probed.
- [x] P4-B1: exact 3.x symbol list vs 4.x availability; loader diagnostics. — **done**: §2a, 127/115 symbols, typed
  `LoadError`, `libvlccore` preload, `VLC_PLUGIN_PATH` output, event bridge with µs normalisation and 0–1 buffering.
- [x] P4-B2: trait shape, event delivery, buffer window rule, dialog decision table. — **done**: §2b.
- [x] P4-B3: event mapping table (`PlayerEvent` → `MediaPlayerEvent`), volume (0–200%), delay/rate units,
  track/chapter IDs, dialog protocol attach half. — **done**: §2c (delays are **milliseconds**; track ids are
  strings; 4.x needs capabilities/track/chapter callbacks; teardown waits for the async stop).
- [x] P4-B4: LibVLC instance args; audio device API behavior on PipeWire/Pulse; renderer discoverer modules list; the
  libvlc log callback deferred from P4-B1. — **done**: §2d (log callback deliberately not bridged; `--aout=winstore`/
  `--d3d11-upscale-mode` dropped; 3.0.24 lists 0 discoverers, 4.0.0-dev lists 4; audio enum works on both).
- [x] P4-B5: chosen output bridge + measured numbers; inhibitor API details. — **done**: §2e (`vmem` BGRA primary; xwindow fallback; padded-info crop; pause redraw; audio watcher/volume; DisplayRequestTracker mock D-Bus tests; bench numbers in `context/performance.md`).
- [x] P4-B6: shuffle backup/restore, origin session rules, transport trait shape. — **done**: §2f (backup only when
  non-empty and unset; origin stamped once per session; transport is object-safe `MediaTransportControls`; advance is
  drain-based, never on the callback thread).
- [ ] P8-B1/B3/B4: MPRIS metadata fields, network schemes, cast capabilities.
- [ ] P7-B13: audio tap mechanism + visualizer approach.
