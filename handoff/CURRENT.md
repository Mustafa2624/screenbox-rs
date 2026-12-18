# CURRENT HANDOFF — Active Batch

**Updated:** 2026-12-18
**Project:** Screenbox → Linux (Rust) port, workspace `/home/zain/Projects/screenbox-rs`
**Reference source:** `/home/zain/Projects/screenbox` @ `e267e222` (GPL-3.0, read-only)
**Knowledge graph:** `/home/zain/Projects/screenbox/graphify-out/`
**Active batch:** **P4-B2 — Engine-neutral contracts & buffer manager** (`IN_PROGRESS`)
**Plan:** `plan/phase-04-playback-engine.md#p4-b2---engine-neutral-contracts--buffer-manager`
**Previous work:** Phases 0–3 complete. P4-B1 committed as `9957e54` (libvlc FFI & safe bindings).
**This is the second batch of phase 4.**

---

## 1. What is being done

Port the **engine-neutral playback contracts** into `screenbox-core`: the `MediaPlayer` trait (the port of
`IMediaPlayer`), `PlaybackItem` (`IPlaybackItem`), the track/chapter models and single-select track lists, the
`MediaPlaybackState` enum, and the sliding-window `PlayQueueBufferManager` together with its test doubles
(`TestMediaPlayer`, `TestPlayerService`).

**No libvlc type may appear in `screenbox-core`** (ADR-0002; `scripts/check-deps.sh` enforces it). `PlayerEvent` in
`screenbox-vlc/src/handle.rs` (P4-B1) is the raw libvlc-shaped stream; P4-B3's `VlcMediaPlayer` maps it onto these
contracts.

Upstream sources (read-only reference, `e267e222`):

- `Screenbox.Core/Playback/IMediaPlayer.cs` (60 lines), `IPlaybackItem.cs` (28)
- `Screenbox.Core/Playback/MediaTrack.cs` (63), `AudioTrack.cs` (19), `VideoTrack.cs` (19), `SubtitleTrack.cs` (15)
- `Screenbox.Core/Playback/{ISingleSelectMediaTrackList.cs, ISubtitleTrackList.cs, SingleSelectTrackList.cs}`
- `Screenbox.Core/Playback/{IPlayQueueBufferManager.cs (56), PlayQueueBufferManager.cs (178)}`
- `Screenbox.Core/Services/QueueService.cs:451` — `GetMediaBufferIndices` (the window rule)
- `Screenbox.Core.Tests/Playback/PlayQueueBufferManagerTests.cs`, `VlcDialogHandlerTests.cs`
- `Screenbox.Core.Tests/Helpers/{TestMediaPlayer.cs, TestPlayerService.cs}`

## 2. Already in place (do not rewrite)

- `crates/screenbox-core/src/playback/mod.rs` exists as a **placeholder** (`//! Placeholder module for \`playback\``).
  Everything in T4.2.1 goes under it.
- `screenbox-core/src/enums/system.rs` already has `MediaPlaybackAutoRepeatMode` (`None = 0`, `Track = 1`,
  `List = 2`, `csharp_enum!`). `MediaPlaybackState` does **not** exist yet — check `enums/playback.rs` and add it
  there with `csharp_enum!`.
- `screenbox-core/src/models/queue.rs`: `QueueSession<S: QueueSlot>` (`items()`, `current_index()`, `current_item()`,
  `clone()`), `MediaSlot<M>` (an `Arc<M>` + origin, **slot identity is `Arc::ptr_eq`**), `QueueSlot`, `SessionId`,
  `QueueOrigin`, `ShuffleBackup`.
- `screenbox-core/src/media_source/expanded.rs`: `ExpandedMediaItem { source: Arc<dyn MediaSource>, title, duration }`
  (already ported; `PlaybackItem::expand_sub_items` returns `Vec<ExpandedMediaItem>`).
- `screenbox-core/src/media_source/mod.rs`: `MediaSource` trait (`location`, `name`, `media_type`, `as_file`,
  `as_uri`, `as_expandable`; `Debug + Display + Send + Sync`), `ExpandableMediaSource::expand`.
- `screenbox-core/src/models/media.rs`: `ChapterCue { title, start_time: TimeSpan, duration: TimeSpan }`.
- `screenbox-core/src/helpers/chapter.rs`: `from_vlc_descriptions`, `sanitize_cues`, `sanitize` (already ported).
- `screenbox-core/src/helpers/language.rs`: `track_language(raw) -> TrackLanguage { tag, display_name }`
  (the `MediaTrack.Language` / `LanguageTag` normalization), `try_convert_iso6392_to_iso6391`.
- `screenbox-core/src/messages/dialog.rs`: `LoginDialogRequestMessage`, `LoginDialogResult`,
  `QuestionDialogRequestMessage`, `QuestionDialogResult` (already have `ReplySlot`-based reply; use them in the
  dialog handler port, not raw channels).
- `screenbox-core/src/messaging/mod.rs`: `MessageBus` (thread-confined, `Rc`), `MessageSender`, `Subscription`,
  `ReplySlot`, `AsyncRequestHandle`.
- `screenbox-core/src/testing/mod.rs`: `TestClock`, `TestDispatcher`, `MemorySettingsStorage`, `MemoryDatabase`,
  `MemoryPlaylistReader` — add the player doubles in `src/testing/player.rs`, exported from `testing`.
- `screenbox-core/src/services/database.rs`: `DatabaseService` trait — the buffer manager takes `Arc<dyn …>` only if
  it needs a service; upstream `PlayQueueBufferManager` takes `IPlayerService` + `IQueueService` + `IMessenger` +
  `ILogger` (C# DI). In Rust, design the seams as traits and inject them; do not depend on `screenbox-vlc`.
- **`screenbox-vlc/src/handle.rs` (P4-B1)** is the engine side: `PlayerEvent` (µs everywhere, `#[non_exhaustive]`),
  `PlayerState`, `Instance`/`Media`/`MediaPlayer` RAII, `!Send`/`!Sync` handles. `PlayerEvent` is the raw stream
  P4-B3 maps; P4-B2 does not depend on `screenbox-vlc`.
- Workspace rules (P0-B3): `#![forbid(unsafe_code)]` in `screenbox-core`; `screenbox-core` depends on no workspace
  crate; `scripts/check-deps.sh` blocks `screenbox-vlc`/`libloading` imports there. Add a workspace dependency only
  when used — check `Cargo.toml` before adding `tracing` etc.

## 3. What P4-B2 must do

### T4.2.1 Playback traits and models (`src/playback/{mod,traits,events,tracks,state}.rs`)

- **`MediaPlayer` trait** — port `IMediaPlayer` exactly, no libvlc types:
  - Properties as getters/setters: `position` (`TimeSpan`), `natural_duration`, `volume` (0.0–1.0 double),
    `is_muted`, `playback_rate` (double, 1.0 default), `subtitle_delay` (double, **seconds**),
    `audio_delay` (double, **seconds**), `normalized_source_rect` (A `Rect { x, y, width, height }` — upstream is
    `Windows.Foundation.Rect`, default `(0, 0, 1, 1)`), `audio_device` (`Option<DeviceInformation>` → a plain
    device id/name type; Linux name may be a string), `playback_state` (`MediaPlaybackState`), `playback_item`
    (`Option<Arc<dyn PlaybackItem>>`), `can_seek`, `is_looping_enabled`, `buffering_progress` (0.0–1.0),
    `natural_video_width/height` (`u32`), `can_pause`, `chapter` (`Option<ChapterCue>`).
  - Methods: `close()`, `play()`, `pause()`, `step_forward_one_frame()`, `step_backward_one_frame()`,
    `add_subtitle(file: &MediaFile, select: bool)`, `next_chapter() -> bool`, `previous_chapter() -> bool`,
    `try_take_snapshot(destination_folder_path: &str, width: u32, height: u32) -> bool`.
  - **Events** — 16 upstream events:
    `MediaEnded`, `MediaFailed`, `MediaOpened`, `IsMutedChanged`, `VolumeChanged`,
    `PlaybackItemChanged(Option<Arc<dyn PlaybackItem>>)`, `BufferingProgressChanged`, `BufferingStarted`,
    `BufferingEnded`, `NaturalDurationChanged(TimeSpan)`, `NaturalVideoSizeChanged`, `CanSeekChanged`,
    `PositionChanged(TimeSpan)`, `ChapterChanged(Option<ChapterCue>)`,
    `PlaybackStateChanged(MediaPlaybackState)`, `PlaybackRateChanged(double)`, `AudioDelayChanged(double)`,
    `SubtitleDelayChanged(double)`.
    In Rust use an enum `MediaPlayerEvent` (payload variants) + an observer/store, or per-event subscription
    callbacks. Document delivery: **events arrive on native threads; consumers marshal onto the UI thread via
    `Dispatcher`**. Keep a subscription handle that unsubscribes on drop, like `MessageBus::subscribe`.
  - Consider dyn-compatibility: if a trait method is generic, put it in an extension trait (see
    `Dispatcher`/`DispatcherExt`) or return boxed. `PlaybackItem` is used as `Arc<dyn PlaybackItem>`.
- **`PlaybackItem` trait** (`IPlaybackItem : IDisposable` → `Drop` semantics):
  - `source() -> &Arc<dyn MediaSource>` (or a `MediaSource` handle), `duration() -> Option<TimeSpan>`,
    `audio_tracks()`, `video_tracks()` (single-select lists), `subtitle_tracks()` (`SubtitleTrackList`),
    `chapters() -> &[ChapterCue]`, `wait_for_parsed(timeout, cancellation_token)` (synchronous port — core has no
    async runtime; return a result/bool and run callers on blocking pool; document), `expand_sub_items(timeout,
    cancellation_token) -> Vec<ExpandedMediaItem>`.
  - `Drop` must be callable explicitly too (`dispose` as a trait method that `Drop` delegates to, or a handle
    wrapper), matching `IDisposable` + the buffer manager's "dispose on eviction".
- **Track models** (`tracks.rs`):
  - `MediaTrackKind` (`Audio`, `Video`, `TimedMetadata` — upstream `Windows.Media.Core.MediaTrackKind`; upstream
    does not have the enum in source, it is WinRT; use `Audio = 0`, `Video = 1`, `TimedMetadata = 2`, document).
  - `MediaTrack { id: String, label: String (settable), language, language_tag, track_kind }` with
    `get_full_label(label, language)` → `""` → language; else `"{label} ({language})"` when both non-empty and
    differ (`MediaTrack.cs:49-62`). Language normalization delegates to `helpers::language::track_language`, and
    the constructor applies it to the raw language before `GetFullLabel` (upstream converts ISO 639-2 → 639-1
    first: `eng` → `en` `English`).
  - `AudioTrack { name }`, `VideoTrack { name }`, `SubtitleTrack` (constructed with empty id/label/language
    defaults; `SubtitleTrack` uses `TrackKind = TimedMetadata`, `label ?? ""`).
  - `SingleSelectTrackList<T: MediaTrack>`: list + `selected_index: i32` (default `-1`), **setter raises
    `SelectedIndexChanged` only when the value actually changes**; `refresh()` virtual; indexed access; `len`.
    `SubtitleTrackList` adds `add_external_subtitle(file, select = true)`.
  - `ChapterCue` already lives in `models::media`; reuse it.
- **Enums** (`state.rs` or `enums/playback.rs`): `MediaPlaybackState` — upstream is the WinRT
  `Windows.Media.Playback.MediaPlaybackState`, which has exactly **None=0, Opening=1, Buffering=2, Playing=3,
  Paused=4** (no `Stopped`: `VlcMediaPlayer.cs:293,338,414` maps the libvlc `Stopped`/`EndReached` paths to
  `None`). Only those five names are referenced in `Screenbox.Core`. Add it with `csharp_enum!` and pin those five
  values in a test. `MediaPlaybackAutoRepeatMode` already exists in `enums/system.rs`.

### T4.2.2 `PlayQueueBufferManager` (`src/playback/buffer.rs`)

Port `PlayQueueBufferManager.cs` + `IPlayQueueBufferManager.cs` faithfully with **slot identity** (`Arc::ptr_eq`
on the `Arc<QueueSlot>` keys, not value equality — upstream uses `Dictionary<QueueItemViewModel, …>` with reference
equality and `ReferenceEquals(entry.Key.Media, vm)`):

- `buffered_items() -> Vec<Arc<S>>` (the `_mediaBuffer` list)
- `try_get_playback_item(queue_item) -> Option<Arc<dyn PlaybackItem>>`
- `try_get_playback_item_by_media(vm) -> Option<…>` — first entry whose slot's media is the same `Arc`
  (`ReferenceEquals(entry.Key.Media, vm)`)
- `get_or_create_playback_item(player, queue_item) -> Option<Arc<dyn PlaybackItem>>` — `None` if player is `None`
  or disposed; on create, call the injected creator (`PlayerService::create_playback_item(player, source,
  options)`), cache under the slot; on error, **send a `NotificationMessage(Error, MediaLoadFailed, title
  location, message)`** and return `None`.
- `clean_playback_item(queue_item)` — remove + dispose the item.
- `clean_playback_items(media, exclude: Option<&slot>)` — remove + dispose every slot with the same media
  identity except `exclude`.
- `clear()` — dispose all + clear window and cache.
- `update_buffer(player, session, repeat_mode)` — compute indices via the **window rule** (see below), build the
  new buffer of slots by index, **dispose every old buffer slot not in the new buffer** (difference by slot
  identity, upstream `_mediaBuffer.Except(newBuffer)`), pre-create items for the new buffer when `player` is
  `Some`, then replace `_mediaBuffer`. Disposed manager: `update_buffer`/`try_get`/`get_or_create` do nothing /
  return `None`; `clear()` idempotent.
- `dispose()` / `Drop`: mark disposed, `clear()`.

**Window rule** (`QueueService.GetMediaBufferIndices(currentIndex, queueCount, repeatMode, bufferSize = 5)`):
- `currentIndex < 0 || queueCount == 0` → empty.
- `start = max(currentIndex - 2, 0)`, `end = min(currentIndex + 2, queueCount - 1)`; indices `start..=end`.
- If `repeatMode == List` and `indices.len() < bufferSize`:
  - `start == 0 && end < queueCount - 1` → append `queueCount - 1`;
  - `start > 0 && end == queueCount - 1` → **insert `0` at the front**.
- Port this as a pure function (`media_buffer_indices`) in `screenbox-core` and record it; P4-B6's `QueueService`
  must call the same function (do not duplicate the rule).
- Tests to port from `PlayQueueBufferManagerTests.cs` (7): cache-same-item, duplicate-media-different-slots,
  clean-disposes-and-removes, clean-matching-except-excluded, clear-disposes-all, update-buffer-evicts/count/
  order, try-get buffered vs not, and `QueueServiceTests.GetMediaBufferIndices_ReturnsExpectedRangeAroundCurrent`
  (index 3, count 10 → [1,2,3,4,5]); add repeat-List wrap cases from the rule above.

### T4.2.3 Test doubles (`src/testing/player.rs`)

- `TestMediaPlayer` implementing `MediaPlayer`: upstream defaults — `CanPause/CanSeek` true, `PlaybackState`
  `None`, `PlaybackRate` 1.0, `Volume` 1.0, `Play()` → state Playing, `Pause()` → state Paused, others no-op /
  `false`. Add scripted event raising (a method to fire each `MediaPlayerEvent` for later ViewModel tests).
- `TestPlayerService` implementing the player-service seam: `initialize` / `create_playback_item` /
  `dispose_player` (upstream default throws `NotImplementedException`; in Rust return an error/panic-free default
  and let tests script it). `PlayQueueBufferManagerTests` has its own `MockPlayerService` counting creates and
  collecting created items — provide or script that in the test.

### T4.2.4 Dialog handler (pure part of `VlcDialogHandlerTests`)

The plan asks for `VlcDialogHandlerTests` in P4-B2 ("dialog result modeling can be pure") while the actual
`VlcDialogHandler` libvlc wiring is P4-B3. Port the **messenger-driven decision logic** here so its three groups of
tests pass without libvlc:

- `handle_error(title, text)` → broadcast `NotificationMessage { level: Error, kind: None, title: title ?? "",
  message: text ?? "" }`.
- `handle_login_async(title, text, default_username, ask_store, post_login, dismiss, token)`:
  - token already cancelled → no message, no callback;
  - broadcast `LoginDialogRequestMessage`; if **no recipient claimed it** (`!has_received_response`) → `dismiss()`;
  - reply `Some(LoginDialogResult)` → `post_login(username, password, store_credential)`;
  - reply `None` → `dismiss()`;
  - recipient throws (a failed/cancelled `ReplySlot`) → `dismiss()` unless token cancelled; `OperationCanceled` →
    nothing; if token became cancelled before response applied → nothing.
- `handle_question_async(...)`: `Primary` → `post_action(1)`, `Secondary` → `post_action(2)`, `None`/other →
  `dismiss()`. Cancelled → no `dismiss()`, no action (`HandleQuestionAsync_DoesNotDismiss_WhenCancelled`).
- The blocking bridge to the UI thread lives in P4-B3 (`screenbox-vlc`), which will call these functions from
  its libvlc dialog callbacks. Put the pure handler in `screenbox-core::playback` (or `services`) with a
  `MessageBus`/`MessageSender` parameter, and port the 6 upstream tests in
  `crates/screenbox-core/tests/` (see `crates/screenbox-core/tests/` naming style).
- Upstream also has `DisplayProgress`/`UpdateProgress` **no-ops** (intentional) and `Attach(LibVLC)` — the attach
  half is P4-B3.

### Verification gate

- `cargo test --workspace` green (new tests included), `cargo clippy --workspace --all-targets --all-features -- -D
  warnings` clean, `RUSTDOCFLAGS='-D warnings' cargo doc --workspace --no-deps` clean, `./scripts/check-deps.sh`
  OK (no libvlc in `screenbox-core`), `cargo fmt --all`, `./scripts/ci.sh` green.
- Trait objects compile with `TestMediaPlayer` (`Arc<dyn MediaPlayer>`); ported buffer tests + dialog tests pass.
- `context/playback.md`: add the playback trait contract, event delivery model, buffer window rule (exact
  `GetMediaBufferIndices` semantics); `context/batch-log.md`: P4-B2 entry; `handoff/CURRENT.md`: promote P4-B3.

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

- `cargo fmt --all` after any `.rs` edit; CI starts with `cargo fmt --check`.
- `screenbox-core` has `#![forbid(unsafe_code)]` and may depend on **no** workspace crate; `screenbox-db` only on
  `screenbox-core`. `scripts/check-deps.sh` fails the build on a forbidden edge.
- Use `#[must_use]` on pure constructors/getters per the existing style; document every public item (rustdoc runs
  with `-D warnings`, broken intra-doc links fail). Look at an existing core module (`models/queue.rs`,
  `services/metadata.rs`) for doc-comment style and test placement (`#[cfg(test)] mod tests` inline for unit
  tests; integration tests in `crates/screenbox-core/tests/*.rs`).
- Clippy `-D warnings` gotchas already hit in this repo: `collapsible_if` (use let-chains), `cloned_ref_to_slice_refs`,
  `field_reassign_with_default`, non-snake-case fn names, redundant closures, `inconsistent_digit_grouping`.
- `tests/fixtures/` and `tests/e2e/out/` are git-ignored; tracked test data goes under `crates/.../tests/fixtures/`.
  Do not touch `tests/e2e/runner.py`, `tests/baselines/budgets.json`, `SBX_E2E`.
- Commit signing unavailable: write the message to a file and `git -c commit.gpgsign=false commit -F <file>`.
- Upstream C# cannot be executed here (no `dotnet`/`mono`): port by reading source.
- P4-B1 is committed (`9957e54`): `screenbox-vlc` now has `abi/`, `loader.rs`, `handle.rs`, `examples/probe.rs`,
  `tests/loader.rs`. Do not edit `screenbox-vlc` in P4-B2 unless a compile error demands it (it should not).

## 5. Facts worth not re-deriving

- **`PlayerEvent` (P4-B1) is raw libvlc-shaped**: `Opening`, `Playing`, `Paused`, `Stopped`, `EndReached`,
  `EncounteredError`, `Buffering(f64 0.0–1.0)`, `TimeChanged { time_us }`, `PositionChanged { position }`,
  `LengthChanged { length_us }`, `SeekableChanged(bool)`, `PausableChanged(bool)`, `ChapterChanged(i32)`,
  `TitleChanged(i32)`, `MediaChanged`, `Vout(u32)`, `EsAdded/EsSelected/EsDeleted { kind, id }`,
  `VolumeChanged`/`Muted`/`Unmuted`, `SnapshotTaken`, `MediaParsed`/`MediaMetaChanged`/`MediaSubItemAdded`,
  `MediaPlayerNothingSpecial`/`MediaPlayerForward`/`MediaPlayerBackward`/`Printless`… — see `handle.rs:136`.
  P4-B3 maps these onto `MediaPlayerEvent`. Times in `PlayerEvent` are **microseconds** on both backends; upstream
  `IMediaPlayer` is `TimeSpan`-based.
- **Slot identity in `QueueSession` is `Arc::ptr_eq`**; buffer cache keying must use it, not value equality of
  `QueueSlot` or media (`MediaSlot` has no `Eq` by design).
- **`QueueSession` is generic over `S: QueueSlot`**, so `PlayQueueBufferManager` should be generic or take the
  concrete slot type parameter the coordinator uses (P4-B6). Upstream's `QueueItemViewModel` is the slot; the
  port's data half is `MediaSlot<M>`, and P5-B3's `QueueItemViewModel` will implement `QueueSlot`.
- **`media_buffer_indices` window = current ± 2, at most 5 entries, with List-repeat wrap** (above). Upstream
  test: index 3, count 10 → `[1,2,3,4,5]`.
- **Most upstream `VlcDialogHandlerTests` are in `VlcDialogHandlerTests.cs`** (6 tests: HandleError, Login
  posts/dismisses-no-recipient/dismisses-recipient-throws, Question primary+secondary, Question cancelled does
  not dismiss).
- **`MediaPlaybackState` is a WinRT enum** (`None=0`, `Opening=1`, `Buffering=2`, `Playing=3`, `Paused=4` — five
  members, no `Stopped`), not defined in the repo; `Screenbox.Core` consumes all five
  (`VlcMediaPlayer.cs:293,338,414` sets `None` on `Stopped`/`EndReached`). Pin those values and document it.
- **Track kind**: `MediaTrackKind` is also WinRT (`Audio`, `Video`, `TimedMetadata` — `SubtitleTrack` uses
  `TimedMetadata`); upstream does not define numeric values. In Rust it is an internal enum (values are never
  persisted or compared with libvlc constants), so pin the three names and document that the discriminants are
  the WinRT declaration order (0, 1, 2).
- **Volume is 0.0–1.0** in `IMediaPlayer` (`TestMediaPlayer.Volume = 1.0`); libvlc is integer percent — the
  scaling lives in P4-B3 (`VlcMediaPlayer`, `/100`), not in the core contract.
- **Delays are `double` seconds** in `IMediaPlayer`; libvlc delays are µs on both backends (P4-B1) — conversion
  in P4-B3.
- `PlaybackItem.duration` is `TimeSpan?` (upstream `TimeSpan? Duration`); `ChapterCue` is in `models::media`.
- `ExpandedMediaItem` and `MediaSource` are already in `screenbox-core::media_source`.
- `VlcDialogHandler` progress dialogs (`DisplayProgress`, `UpdateProgress`) are **intentional no-ops** upstream.
- P3-B4 facts P7-B1 needs: `PlaybackProgressTracker::register_suspend_handler` is called on the UI thread
  (`Subscription` is `!Send`); `DefaultPlaylistService` takes the database + thumbnail service.
