//! The libvlc media player (`VlcMediaPlayer`).
//!
//! This is the type P4-B4's player service hands to the app: it owns a [`handle::MediaPlayer`], keeps the state
//! upstream keeps in fields, and turns [`PlayerEvent`]s into [`MediaPlayerEvent`]s.
//!
//! # Event bridge
//!
//! Upstream subscribes to fifteen of libvlc's events and ignores the rest; the same set is translated here, in one
//! function (`VlcMediaPlayer::handle_event`), so the whole state machine reads top to bottom. Three things differ
//! from upstream, all because the port has no WinRT:
//!
//! - **No media event manager.** Upstream learns about parsing through `Media.ParsedChanged`; the track lists here
//!   are refreshed from libvlc's parse event and again on `Playing` (see [`super::vlc_media`]).
//! - **No `MediaDevice.DefaultAudioRenderDeviceChanged`.** There is no OS event for "the default sink changed", so
//!   the device is only read on demand; [`MediaPlayer::set_audio_device`] with `None` re-selects whatever libvlc
//!   currently reports as its output device.
//! - **`Close` does not free the native player.** The handle lives in an `Arc` so the replay thread can clone it, so
//!   it is released when the last clone drops — the player service's `dispose_player`, or the player's own `Drop`.
//!   `Close` stops playback and detaches the item, which is everything upstream's `Dispose` call visibly does.
//!
//! # Faithfully kept quirks
//!
//! - Chapters are loaded *before* `NaturalDuration` is updated on `LengthChanged`, so the first load sanitizes
//!   against the previous duration (usually zero). `Playing` then loads them again only when the list is still empty.
//!   This is upstream's order, and changing it would move the last chapter's end time.
//! - `Position` is stored before the seek is issued, and `PositionChanged` is raised only while paused, because
//!   libvlc raises its own time event for a seek during playback.
//! - `Volume` is not clamped: libvlc rejects an out-of-range value itself.
//! - Delays are **milliseconds** in this API and microseconds in libvlc.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError, Weak};
use std::time::{SystemTime, UNIX_EPOCH};

use screenbox_core::enums::MediaPlaybackState;
use screenbox_core::helpers::chapter::MAX_SUPPORTED_MILLISECONDS;
use screenbox_core::models::{ChapterCue, MediaFile};
use screenbox_core::playback::{
    AudioDevice, EventListenerStore, MediaPlayer, MediaPlayerEvent, PlaybackItem, Rect, SubtitleTrackList,
};
use screenbox_core::time::TimeSpan;

use crate::abi::types::{slave_type, track_type};
use crate::handle::{self, Instance, PlayerEvent, PlayerState};

use super::chapters;
use super::item::VlcPlaybackItem;
use super::vlc_media;

/// How much a reported length may drift before it counts as a change (`NaturalDuration`'s 50 ms tolerance).
const DURATION_JITTER_MS: i128 = 50;

/// Ticks in one millisecond, for the duration-jitter comparison.
const TICKS_PER_MILLISECOND: i128 = 10_000;

/// The tolerance the playback rate and the two delay setters use (`Math.Abs(a - b) > 0.0001`).
const EPSILON: f64 = 0.0001;

/// How far [`MediaPlayer::step_backward_one_frame`] rewinds: one frame at 24 fps (`TimeSpan.FromSeconds(0.042)`).
const ONE_FRAME: TimeSpan = TimeSpan::from_millis(42);

/// Clears [`VlcMediaPlayer::engine_selected`] on drop, including on unwind.
struct EngineSelectionGuard<'a>(&'a VlcMediaPlayer);

impl Drop for EngineSelectionGuard<'_> {
    fn drop(&mut self) {
        *self
            .0
            .engine_selected
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = None;
    }
}

/// Everything the player keeps in mutable state.
struct Inner {
    state: MediaPlaybackState,
    natural_duration: TimeSpan,
    position: TimeSpan,
    buffering_progress: f64,
    can_seek: bool,
    video_width: u32,
    video_height: u32,
    chapter: Option<ChapterCue>,
    normalized_source_rect: Rect,
    item: Option<Arc<dyn PlaybackItem>>,
    ready_to_play: bool,
    update_media_properties: bool,
    looping: bool,
    ended: bool,
}

impl Inner {
    fn new() -> Self {
        Self {
            state: MediaPlaybackState::None,
            natural_duration: TimeSpan::ZERO,
            position: TimeSpan::ZERO,
            buffering_progress: 0.0,
            can_seek: false,
            video_width: 0,
            video_height: 0,
            chapter: None,
            normalized_source_rect: Rect::FULL,
            item: None,
            ready_to_play: false,
            update_media_properties: false,
            looping: false,
            ended: false,
        }
    }
}

/// A libvlc-backed [`MediaPlayer`].
pub struct VlcMediaPlayer {
    instance: Arc<Instance>,
    player: Arc<handle::MediaPlayer>,
    events: EventListenerStore,
    inner: Mutex<Inner>,
    self_weak: OnceLock<Weak<VlcMediaPlayer>>,
    closed: AtomicBool,
    /// The subtitle index libvlc itself just selected, while it is being copied into the list.
    ///
    /// The lists' selection listeners call back into libvlc, and libvlc raises `ESSelected` from inside its own
    /// callback, so letting them run would issue a libvlc call on libvlc's thread — the ADR-0003 hazard. Upstream's
    /// re-entrant `set_spu` there is a redundant no-op anyway: the engine has already made that selection.
    ///
    /// The guard holds the *index*, not a flag, so a user selection that races with the callback still reaches
    /// libvlc: only the selection libvlc already made is skipped, and re-applying that one changes nothing.
    engine_selected: Mutex<Option<i32>>,
}

impl std::fmt::Debug for VlcMediaPlayer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let inner = self.lock();
        f.debug_struct("VlcMediaPlayer")
            .field("backend", &self.instance.backend())
            .field("state", &inner.state)
            .field("position", &inner.position)
            .field("natural_duration", &inner.natural_duration)
            .field("has_item", &inner.item.is_some())
            .field("listeners", &self.events.listener_count())
            .finish_non_exhaustive()
    }
}

impl VlcMediaPlayer {
    /// Creates a player on `instance` and starts forwarding its events (`new VlcMediaPlayer(libVlc)`).
    ///
    /// # Errors
    ///
    /// [`handle::HandleError::PlayerCreation`] when libvlc refuses to create the player, or
    /// [`handle::HandleError::EventAttach`] when a 3.x event cannot be subscribed.
    pub fn new(instance: &Arc<Instance>) -> Result<Arc<Self>, handle::HandleError> {
        // The event closure is registered before the player exists, so it reaches the player through this slot.
        let slot: Arc<Mutex<Option<Weak<VlcMediaPlayer>>>> = Arc::new(Mutex::new(None));
        let handler_slot = Arc::clone(&slot);
        let handler: handle::EventHandler = Arc::new(move |event: PlayerEvent| {
            let player = handler_slot
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .as_ref()
                .and_then(Weak::upgrade);
            if let Some(player) = player {
                player.handle_event(event);
            }
        });

        let player = instance.player_with_handler(handler)?;
        let this = Arc::new(Self {
            instance: Arc::clone(instance),
            player: Arc::new(player),
            events: EventListenerStore::new(),
            inner: Mutex::new(Inner::new()),
            self_weak: OnceLock::new(),
            closed: AtomicBool::new(false),
            engine_selected: Mutex::new(None),
        });
        let _ = this.self_weak.set(Arc::downgrade(&this));
        *slot.lock().unwrap_or_else(PoisonError::into_inner) = Some(Arc::downgrade(&this));
        Ok(this)
    }

    /// The libvlc instance this player belongs to, for the dialog bridge and the player service.
    #[must_use]
    pub fn instance(&self) -> &Arc<Instance> {
        &self.instance
    }

    /// The raw handle, for callers that need a libvlc call this type does not expose.
    #[must_use]
    pub fn handle(&self) -> &Arc<handle::MediaPlayer> {
        &self.player
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// True when `index` is the selection libvlc just reported, so it must not be sent back.
    fn is_engine_selection(&self, index: i32) -> bool {
        *self
            .engine_selected
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            == Some(index)
    }

    /// Copies a subtitle selection libvlc reported into the list, skipping the echo back to libvlc.
    fn apply_engine_selection(&self, index: Option<i32>, apply: impl FnOnce()) {
        *self
            .engine_selected
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = index;
        // Cleared even if a list listener panics, so the guard can never stay stuck on.
        let _guard = EngineSelectionGuard(self);
        apply();
    }

    /// A handle to this player, if it was created through [`VlcMediaPlayer::new`].
    fn weak_self(&self) -> Option<Weak<VlcMediaPlayer>> {
        self.self_weak.get().cloned()
    }

    /// The item currently loaded.
    fn item(&self) -> Option<Arc<dyn PlaybackItem>> {
        self.lock().item.clone()
    }

    /// The number of subtitle tracks libvlc reports, when the backend can tell (`VlcPlayer.SpuCount`).
    ///
    /// 4.x removed the count query, so this answers `None` there; the subtitle list then only treats a placeholder
    /// id as pending, which is the same decision upstream reaches for a freshly added external subtitle.
    #[must_use]
    pub fn spu_count(&self) -> Option<i32> {
        match self.instance.backend() {
            crate::abi::Backend::Vlc3 => Some(self.player.spu_count()),
            crate::abi::Backend::Vlc4 => None,
        }
    }

    /// Stops and starts playback on this thread (`Replay`).
    ///
    /// Only safe from a thread libvlc does not call back on; the event handlers use
    /// [`replay_async`](Self::replay_async) instead (ADR-0003).
    fn replay(&self) {
        let _ = self.player.stop();
        if let Err(error) = self.player.play() {
            tracing::warn!(target: "screenbox_vlc::player", %error, "replay failed");
        }
    }

    /// Stops and starts playback off the calling thread (`Task.Run(Replay)`).
    ///
    /// Used by the `EndReached` handler: libvlc forbids calling `stop`/`play` from inside its own callback.
    fn replay_async(&self) {
        let player = Arc::clone(&self.player);
        std::thread::spawn(move || {
            let _ = player.stop();
            if let Err(error) = player.play() {
                tracing::warn!(target: "screenbox_vlc::player", %error, "replay failed");
            }
        });
    }

    /// Sets the playback state, returning the event to raise when it changed (`PlaybackState` setter).
    fn set_state(inner: &mut Inner, state: MediaPlaybackState) -> Option<MediaPlayerEvent> {
        if inner.state == state {
            return None;
        }
        inner.state = state;
        Some(MediaPlayerEvent::PlaybackStateChanged(state))
    }

    /// Sets the natural duration with upstream's jitter tolerance (`NaturalDuration` setter).
    fn set_natural_duration(inner: &mut Inner, duration: TimeSpan) -> Option<MediaPlayerEvent> {
        let delta = (i128::from(inner.natural_duration.ticks()) - i128::from(duration.ticks())).abs();
        if delta / TICKS_PER_MILLISECOND <= DURATION_JITTER_MS {
            return None;
        }
        inner.natural_duration = duration;
        Some(MediaPlayerEvent::NaturalDurationChanged(duration))
    }

    /// Sets the current chapter, returning the event to raise when it changed (`Chapter` setter).
    fn set_chapter(inner: &mut Inner, chapter: Option<ChapterCue>) -> Option<MediaPlayerEvent> {
        if inner.chapter == chapter {
            return None;
        }
        inner.chapter = chapter.clone();
        Some(MediaPlayerEvent::ChapterChanged(chapter))
    }

    /// Loads the current item's chapters and makes the first one current (`_playbackItem?.Chapters.Load(this)`).
    fn load_chapters(&self, emitted: &mut Vec<MediaPlayerEvent>) {
        let Some(item) = self.item() else {
            return;
        };
        let Some(item) = VlcPlaybackItem::from_any(&item) else {
            return;
        };
        let natural = self.lock().natural_duration;
        let first = chapters::load_into(item.chapter_list(), &self.player, natural);
        let mut inner = self.lock();
        if let Some(event) = Self::set_chapter(&mut inner, first) {
            emitted.push(event);
        }
    }

    /// The `Playing` handler's property refresh: tracks, chapters and the video size.
    fn refresh_media_properties(&self, emitted: &mut Vec<MediaPlayerEvent>) {
        if let Some(item) = self.item()
            && let Some(item) = VlcPlaybackItem::from_any(&item)
        {
            item.refresh_tracks();
            if item.chapter_list().is_empty() {
                self.load_chapters(emitted);
            }
        }

        let (width, height) = self.player.video_size().unwrap_or((0, 0));
        let changed = {
            let mut inner = self.lock();
            if inner.video_width == width && inner.video_height == height {
                false
            } else {
                inner.video_width = width;
                inner.video_height = height;
                true
            }
        };
        if changed {
            emitted.push(MediaPlayerEvent::NaturalVideoSizeChanged);
        }
    }

    /// Removes the listeners an item installed on this player (`RemoveItemHandlers`).
    fn remove_item_handlers(&self, item: &Arc<dyn PlaybackItem>) {
        let Some(item) = VlcPlaybackItem::from_any(item) else {
            return;
        };
        item.subtitle_list().set_player(None);
        item.subtitle_list().tracks().clear_selected_index_listeners();
        item.audio_tracks().clear_selected_index_listeners();
        item.video_tracks().clear_selected_index_listeners();
    }

    /// Installs the selection listeners on an item (`RegisterItemHandlers`).
    ///
    /// The listeners hold weak references to both the player and the item, so an item's track lists never keep
    /// either alive: the item is owned by this player, and the player by its service.
    fn register_item_handlers(&self, item: &Arc<dyn PlaybackItem>) {
        self.remove_item_handlers(item);

        let Some(vlc_item) = VlcPlaybackItem::from_any(item) else {
            return;
        };
        let Some(weak_player) = self.weak_self() else {
            return;
        };
        vlc_item.subtitle_list().set_player(Some(weak_player.clone()));

        let audio_player = weak_player.clone();
        let audio_item = Arc::downgrade(item);
        vlc_item.audio_tracks().on_selected_index_changed(move |index| {
            let (Some(player), Some(item)) = (audio_player.upgrade(), audio_item.upgrade()) else {
                return;
            };

            let Some(item) = VlcPlaybackItem::from_any(&item) else {
                return;
            };
            let track_id = item
                .audio_tracks()
                .try_get(index)
                .map(|track| track.track.id.clone())
                .unwrap_or_else(|| "-1".to_owned());
            player.player.set_audio_track(&track_id);
        });

        let video_player = weak_player.clone();
        let video_item = Arc::downgrade(item);
        vlc_item.video_tracks().on_selected_index_changed(move |index| {
            let (Some(player), Some(item)) = (video_player.upgrade(), video_item.upgrade()) else {
                return;
            };
            let Some(item) = VlcPlaybackItem::from_any(&item) else {
                return;
            };
            let track_id = item
                .video_tracks()
                .try_get(index)
                .map(|track| track.track.id.clone())
                .unwrap_or_else(|| "-1".to_owned());
            player.player.set_video_track(&track_id);
        });

        let subtitle_player = weak_player;
        let subtitle_item = Arc::downgrade(item);
        vlc_item
            .subtitle_list()
            .tracks()
            .on_selected_index_changed(move |index| {
                let (Some(player), Some(item)) = (subtitle_player.upgrade(), subtitle_item.upgrade()) else {
                    return;
                };
                let Some(item) = VlcPlaybackItem::from_any(&item) else {
                    return;
                };
                // A selection libvlc just reported: echoing it back would call libvlc from its own callback thread.
                if player.is_engine_selection(index) {
                    return;
                }
                let subtitles = item.subtitle_list();
                // Upstream's list handler runs before the player's: it hands a pending file to libvlc.
                subtitles.handle_selected_index_changed(index);
                if index < 0 {
                    player.player.set_spu("-1");
                    return;
                }
                let spu = subtitles
                    .tracks()
                    .try_get(index)
                    .map(|track| track.track.id.clone());
                // The placeholder id means "libvlc has not assigned one yet"; `add_subtitle` above already asked for it.
                if let Some(spu) = spu.filter(|spu| spu != "-1") {
                    player.player.set_spu(&spu);
                }
            });
    }

    /// Turns one libvlc event into state changes and [`MediaPlayerEvent`]s.
    fn handle_event(&self, event: PlayerEvent) {
        let mut emitted: Vec<MediaPlayerEvent> = Vec::new();

        match event {
            PlayerEvent::Opening => {
                emitted.push(MediaPlayerEvent::MediaOpened);
                let mut inner = self.lock();
                if let Some(event) = Self::set_natural_duration(&mut inner, TimeSpan::ZERO) {
                    emitted.push(event);
                }
                if let Some(event) = Self::set_state(&mut inner, MediaPlaybackState::Opening) {
                    emitted.push(event);
                }
                inner.ended = false;
            }
            PlayerEvent::Playing => {
                {
                    let mut inner = self.lock();
                    if let Some(event) = Self::set_state(&mut inner, MediaPlaybackState::Playing) {
                        emitted.push(event);
                    }
                    inner.ended = false;
                }
                let update = {
                    let mut inner = self.lock();
                    std::mem::take(&mut inner.update_media_properties)
                };
                if update {
                    self.refresh_media_properties(&mut emitted);
                }
            }
            PlayerEvent::Paused => {
                let mut inner = self.lock();
                if let Some(event) = Self::set_state(&mut inner, MediaPlaybackState::Paused) {
                    emitted.push(event);
                }
            }
            PlayerEvent::Stopped => {
                let mut inner = self.lock();
                if let Some(event) = Self::set_state(&mut inner, MediaPlaybackState::None) {
                    emitted.push(event);
                }
            }
            PlayerEvent::EndReached => {
                emitted.push(MediaPlayerEvent::MediaEnded);
                let looping = {
                    let mut inner = self.lock();
                    if let Some(event) = Self::set_state(&mut inner, MediaPlaybackState::None) {
                        emitted.push(event);
                    }
                    inner.ended = true;
                    inner.looping
                };
                if looping {
                    // Escape libvlc's callback thread before calling `stop`/`play` (ADR-0003).
                    self.replay_async();
                }
            }
            PlayerEvent::EncounteredError => {
                emitted.push(MediaPlayerEvent::MediaFailed);
                let mut inner = self.lock();
                if let Some(event) = Self::set_state(&mut inner, MediaPlaybackState::None) {
                    emitted.push(event);
                }
            }
            PlayerEvent::Buffering(value) => {
                let (started, ended) = {
                    let mut inner = self.lock();
                    let started = inner.buffering_progress == 0.0;
                    inner.buffering_progress = f64::from(value);
                    let ended = inner.buffering_progress == 1.0;
                    if ended {
                        inner.buffering_progress = 0.0;
                    }
                    (started, ended)
                };
                if started {
                    emitted.push(MediaPlayerEvent::BufferingStarted);
                }
                emitted.push(MediaPlayerEvent::BufferingProgressChanged);
                if ended {
                    emitted.push(MediaPlayerEvent::BufferingEnded);
                }
            }
            PlayerEvent::TimeChanged { time_us } => {
                // A negative value is libvlc's "unknown" sentinel: no state change, no event.
                if time_us >= 0 {
                    let new_value = TimeSpan::from_micros(time_us);
                    let mut inner = self.lock();
                    if inner.position != new_value {
                        inner.position = new_value;
                        emitted.push(MediaPlayerEvent::PositionChanged(new_value));
                    }
                }
            }
            PlayerEvent::LengthChanged { length_us } => {
                if length_us <= 0 {
                    let mut inner = self.lock();
                    if let Some(event) = Self::set_natural_duration(&mut inner, TimeSpan::ZERO) {
                        emitted.push(event);
                    }
                } else {
                    let max_us = MAX_SUPPORTED_MILLISECONDS.saturating_mul(1_000);
                    let duration = if length_us > max_us {
                        TimeSpan::MAX
                    } else {
                        TimeSpan::from_micros(length_us)
                    };
                    // Upstream loads the chapters before it updates the duration, so the first load sanitizes
                    // against the previous value. Kept as-is; see the module docs.
                    self.load_chapters(&mut emitted);
                    let mut inner = self.lock();
                    if let Some(event) = Self::set_natural_duration(&mut inner, duration) {
                        emitted.push(event);
                    }
                }
            }
            PlayerEvent::SeekableChanged(seekable) => {
                let changed = {
                    let mut inner = self.lock();
                    if inner.can_seek == seekable {
                        false
                    } else {
                        inner.can_seek = seekable;
                        true
                    }
                };
                if changed {
                    emitted.push(MediaPlayerEvent::CanSeekChanged);
                }
            }
            PlayerEvent::MutedChanged(_) => emitted.push(MediaPlayerEvent::IsMutedChanged),
            PlayerEvent::VolumeChanged(_) => emitted.push(MediaPlayerEvent::VolumeChanged),
            PlayerEvent::ChapterChanged(index) => {
                let chapter = self.item().and_then(|item| {
                    VlcPlaybackItem::from_any(&item).and_then(|item| item.chapter_list().get(index))
                });
                let mut inner = self.lock();
                if let Some(event) = Self::set_chapter(&mut inner, chapter) {
                    emitted.push(event);
                }
            }
            PlayerEvent::EsAdded { kind, id } => {
                let forward = {
                    let inner = self.lock();
                    inner.item.is_some() && inner.state != MediaPlaybackState::Opening
                };
                if forward
                    && kind == track_type::TEXT
                    && let Some(item) = self.item()
                    && let Some(item) = VlcPlaybackItem::from_any(&item)
                {
                    // A new track has no index yet, so nothing can race with the echo here.
                    self.apply_engine_selection(None, || item.subtitle_list().notify_track_added(&id));
                }
            }
            PlayerEvent::EsSelected { kind, id } => {
                let forward = self.lock().item.is_some();
                // `"-1"` means libvlc turned subtitles off, which the list models as no selection.
                if forward
                    && kind == track_type::TEXT
                    && id != "-1"
                    && let Some(item) = self.item()
                    && let Some(item) = VlcPlaybackItem::from_any(&item)
                {
                    // The index libvlc reports is the one in the list it was just reconciled with; matching on it
                    // means only the redundant echo is skipped.
                    let index = item
                        .subtitle_list()
                        .tracks()
                        .to_vec()
                        .iter()
                        .position(|track| track.track.id == id)
                        .and_then(|index| i32::try_from(index).ok());
                    self.apply_engine_selection(index, || item.subtitle_list().select_vlc_spu(&id));
                }
            }
            // The media finished parsing: where upstream's `Media.ParsedChanged` fills the track lists.
            PlayerEvent::MediaParsed => {
                if let Some(item) = self.item()
                    && let Some(item) = VlcPlaybackItem::from_any(&item)
                {
                    item.refresh_tracks();
                }
            }
            // Everything else is either not subscribed upstream or has no consumer in this port yet.
            _ => {}
        }

        // Emitted with no lock held: a handler is allowed to call back into the player.
        for event in emitted {
            self.events.emit(event);
        }
    }
}

/// Maps the public normalized volume (`0.0..=2.0`, boost up to 200%) to libvlc's integer percentage.
#[allow(clippy::cast_possible_truncation)]
fn gain_from_volume(volume: f64) -> i32 {
    (volume * 100.0) as i32
}

/// Maps libvlc's integer percentage back to the public normalized volume.
fn volume_from_gain(gain: i32) -> f64 {
    f64::from(gain) / 100.0
}

#[cfg(test)]
mod volume_mapping_tests {
    use super::{gain_from_volume, volume_from_gain};

    #[test]
    fn volume_boost_maps_to_libvlc_gain_up_to_two_hundred_percent() {
        assert_eq!(gain_from_volume(1.0), 100);
        assert_eq!(gain_from_volume(0.5), 50);
        assert_eq!(gain_from_volume(2.0), 200);
        assert_eq!(gain_from_volume(1.25), 125);
        assert_eq!(volume_from_gain(200), 2.0);
        assert_eq!(volume_from_gain(125), 1.25);
        assert_eq!(volume_from_gain(0), 0.0);
        assert_eq!(volume_from_gain(-1), -0.01);
    }
}

impl MediaPlayer for VlcMediaPlayer {
    fn can_pause(&self) -> bool {
        self.player.can_pause()
    }

    fn can_seek(&self) -> bool {
        // Upstream exposes the field its `SeekableChanged` handler maintains, not a live query.
        self.lock().can_seek
    }

    fn is_muted(&self) -> bool {
        self.player.is_muted()
    }

    fn set_is_muted(&self, muted: bool) {
        if self.player.is_muted() != muted {
            self.player.set_muted(muted);
        }
    }

    fn is_looping_enabled(&self) -> bool {
        self.lock().looping
    }

    fn set_is_looping_enabled(&self, looping: bool) {
        self.lock().looping = looping;
    }

    fn audio_device(&self) -> Option<AudioDevice> {
        // Upstream's getter always answers `null` (`// TODO: Implement AudioDevice getter`).
        None
    }

    fn set_audio_device(&self, device: Option<AudioDevice>) {
        // `deviceId = value?.Id ?? VlcPlayer.OutputDevice; if (deviceId == null) return;`
        let device_id = device
            .as_ref()
            .map(|device| device.id().to_owned())
            .or_else(|| self.player.output_device());
        if let Some(device_id) = device_id {
            self.player.set_output_device(&device_id);
        }
    }

    fn playback_state(&self) -> MediaPlaybackState {
        self.lock().state
    }

    fn buffering_progress(&self) -> f64 {
        self.lock().buffering_progress
    }

    fn natural_video_height(&self) -> u32 {
        self.lock().video_height
    }

    fn natural_video_width(&self) -> u32 {
        self.lock().video_width
    }

    fn position(&self) -> TimeSpan {
        self.lock().position
    }

    fn set_position(&self, position: TimeSpan) {
        if self.player.length_us() < 0 {
            return;
        }
        let natural = self.lock().natural_duration;
        let mut value = position;
        if value < TimeSpan::ZERO {
            value = TimeSpan::ZERO;
        }
        if value > natural {
            value = natural;
        }

        // libvlc maps its `Ended` state onto `Stopped`, so the end flag tracks it.
        let at_end = self.lock().ended && self.player.state() == PlayerState::Stopped;
        if at_end {
            if value == natural {
                self.lock().position = value;
                return;
            }
            self.replay();
        }

        self.lock().position = value;
        if let Err(error) = self.player.set_time_us(value.as_micros()) {
            tracing::warn!(target: "screenbox_vlc::player", %error, "seek failed");
        }
        // `PositionChanged` will not fire while paused: libvlc only reports a time change during playback.
        if self.lock().state == MediaPlaybackState::Paused {
            self.events.emit(MediaPlayerEvent::PositionChanged(value));
        }
    }

    fn natural_duration(&self) -> TimeSpan {
        self.lock().natural_duration
    }

    fn chapter(&self) -> Option<ChapterCue> {
        self.lock().chapter.clone()
    }

    fn playback_rate(&self) -> f64 {
        f64::from(self.player.rate())
    }

    #[allow(clippy::cast_possible_truncation)]
    fn set_playback_rate(&self, rate: f64) {
        let current = f64::from(self.player.rate());
        if (current - rate).abs() <= EPSILON {
            return;
        }
        if let Err(error) = self.player.set_rate(rate as f32) {
            tracing::warn!(target: "screenbox_vlc::player", %error, "setting the rate failed");
            return;
        }
        self.events.emit(MediaPlayerEvent::PlaybackRateChanged(rate));
    }

    fn audio_delay(&self) -> f64 {
        delay_to_millis(self.player.audio_delay_us())
    }

    fn set_audio_delay(&self, delay: f64) {
        if (delay_to_millis(self.player.audio_delay_us()) - delay).abs() <= EPSILON {
            return;
        }
        if let Err(error) = self.player.set_audio_delay_us(millis_to_delay(delay)) {
            tracing::warn!(target: "screenbox_vlc::player", %error, "setting the audio delay failed");
            return;
        }
        self.events.emit(MediaPlayerEvent::AudioDelayChanged(delay));
    }

    fn subtitle_delay(&self) -> f64 {
        delay_to_millis(self.player.subtitle_delay_us())
    }

    fn set_subtitle_delay(&self, delay: f64) {
        if (delay_to_millis(self.player.subtitle_delay_us()) - delay).abs() <= EPSILON {
            return;
        }
        if let Err(error) = self.player.set_subtitle_delay_us(millis_to_delay(delay)) {
            tracing::warn!(target: "screenbox_vlc::player", %error, "setting the subtitle delay failed");
            return;
        }
        self.events.emit(MediaPlayerEvent::SubtitleDelayChanged(delay));
    }

    fn normalized_source_rect(&self) -> Rect {
        self.lock().normalized_source_rect
    }

    #[allow(clippy::cast_precision_loss)]
    fn set_normalized_source_rect(&self, rect: Rect) {
        if rect.is_full() {
            self.lock().normalized_source_rect = Rect::FULL;
            let _ = self.player.set_crop_geometry("");
            return;
        }

        let (width, height) = {
            let mut inner = self.lock();
            inner.normalized_source_rect = rect;
            (inner.video_width, inner.video_height)
        };
        // `$"{value.Width * NaturalVideoWidth:F0}:{value.Height * NaturalVideoHeight:F0}"`
        let geometry = format!(
            "{:.0}:{:.0}",
            rect.width * f64::from(width),
            rect.height * f64::from(height)
        );
        if let Err(error) = self.player.set_crop_geometry(&geometry) {
            tracing::warn!(target: "screenbox_vlc::player", %error, %geometry, "setting the crop failed");
        }
    }

    fn volume(&self) -> f64 {
        volume_from_gain(self.player.volume())
    }

    fn set_volume(&self, volume: f64) {
        let value = gain_from_volume(volume);
        let current = self.player.volume();
        // No clamping: libvlc rejects an out-of-range value itself, and a negative current value means
        // "no audio output", where setting the volume is pointless.
        if current != value
            && current >= 0
            && let Err(error) = self.player.set_volume(value)
        {
            tracing::warn!(target: "screenbox_vlc::player", %error, "setting the volume failed");
        }
    }

    fn playback_item(&self) -> Option<Arc<dyn PlaybackItem>> {
        self.item()
    }

    fn set_playback_item(&self, item: Option<Arc<dyn PlaybackItem>>) {
        let old = self.item();

        let Some(new_item) = item else {
            let _ = self.player.stop();
            self.player.wait_for_stopped();
            if let Some(old) = &old {
                self.remove_item_handlers(old);
            }
            self.lock().item = None;
            self.events
                .emit(MediaPlayerEvent::PlaybackItemChanged { new: None, old });
            return;
        };

        // Upstream throws `NotSupportedException` for a foreign item; the trait cannot throw, so the item is
        // rejected and the current one stays.
        if VlcPlaybackItem::from_any(&new_item).is_none() {
            tracing::warn!(
                target: "screenbox_vlc::player",
                "ignoring a playback item this backend did not create"
            );
            return;
        }

        if let Some(old) = &old {
            if Arc::ptr_eq(old, &new_item) {
                return;
            }
            self.remove_item_handlers(old);
        }

        self.lock().item = Some(Arc::clone(&new_item));
        self.register_item_handlers(&new_item);
        {
            let mut inner = self.lock();
            inner.ready_to_play = true;
            inner.update_media_properties = true;
        }

        self.events.emit(MediaPlayerEvent::PlaybackItemChanged {
            new: Some(new_item),
            old,
        });
    }

    fn close(&self) {
        if self.closed.swap(true, Ordering::AcqRel) {
            return;
        }
        let _ = self.player.stop();
        // 4.x stops asynchronously; releasing the player before it finishes tears down its decoder threads
        // underneath it. 3.x's stop is synchronous, so this returns immediately there.
        self.player.wait_for_stopped();
        if let Some(item) = self.item() {
            self.remove_item_handlers(&item);
        }
        self.lock().item = None;
    }

    fn play(&self) {
        let Some(item) = self.item() else {
            return;
        };
        let Some(item) = VlcPlaybackItem::from_any(&item) else {
            return;
        };

        let ready = {
            let mut inner = self.lock();
            std::mem::take(&mut inner.ready_to_play)
        };
        if ready {
            // `VlcPlayer.Play(_playbackItem.Media)`: hand the descriptor over, then start.
            self.player.set_media(item.media());
        } else if self.lock().ended {
            let _ = self.player.stop();
        }

        if let Err(error) = self.player.play() {
            tracing::warn!(target: "screenbox_vlc::player", %error, "play failed");
        }
    }

    fn pause(&self) {
        if self.playback_state() == MediaPlaybackState::Playing {
            self.player.pause();
        }
    }

    fn step_forward_one_frame(&self) {
        self.player.next_frame();
        let new_value = TimeSpan::from_micros(self.player.time_us());
        let changed = {
            let mut inner = self.lock();
            if inner.position == new_value {
                false
            } else {
                inner.position = new_value;
                true
            }
        };
        if changed {
            self.events.emit(MediaPlayerEvent::PositionChanged(new_value));
        }
    }

    fn step_backward_one_frame(&self) {
        self.set_position(self.position() - ONE_FRAME);
    }

    fn add_subtitle(&self, file: &MediaFile, select: bool) {
        if self.item().is_none() {
            return;
        }
        // Upstream uses `"winrt://" + FutureAccessList.Add(file, "subtitle")`; Linux has no access broker, so the
        // path becomes a `file://` MRL (see [`vlc_media::file_mrl`]).
        let mrl = vlc_media::file_mrl(file.path());
        if let Err(error) = self.player.add_slave(slave_type::SUBTITLE, &mrl, select) {
            tracing::warn!(target: "screenbox_vlc::player", %error, %mrl, "adding the subtitle failed");
        }
    }

    fn next_chapter(&self) -> bool {
        let Some(item) = self.item() else {
            return false;
        };
        if VlcPlaybackItem::from_any(&item).is_none_or(|item| item.chapter_list().is_empty()) {
            return false;
        }
        self.player.next_chapter();
        true
    }

    fn previous_chapter(&self) -> bool {
        let Some(item) = self.item() else {
            return false;
        };
        if VlcPlaybackItem::from_any(&item).is_none_or(|item| item.chapter_list().is_empty()) {
            return false;
        }
        self.player.previous_chapter();
        true
    }

    fn try_take_snapshot(&self, destination_folder_path: &str, width: u32, height: u32) -> bool {
        // libvlc takes a file path; upstream hands it a folder it has just created, so the name is made up here.
        let path = snapshot_path(destination_folder_path);
        match self.player.take_snapshot(Path::new(&path), width, height) {
            Ok(()) => true,
            Err(error) => {
                tracing::warn!(target: "screenbox_vlc::player", %error, %path, "snapshot failed");
                false
            }
        }
    }

    fn events(&self) -> &EventListenerStore {
        &self.events
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

/// libvlc microseconds → the millisecond `double` the player API uses.
fn delay_to_millis(delay_us: i64) -> f64 {
    delay_us as f64 / 1000.0
}

/// The millisecond `double` the player API uses → libvlc microseconds.
#[allow(clippy::cast_possible_truncation)]
fn millis_to_delay(delay_ms: f64) -> i64 {
    (delay_ms * 1000.0) as i64
}

/// A unique PNG path inside `folder` for [`MediaPlayer::try_take_snapshot`].
fn snapshot_path(folder: &str) -> String {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_nanos());
    format!("{folder}/screenbox-{stamp}.png")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn delays_round_trip_through_microseconds() {
        assert!((delay_to_millis(1_500_000) - 1500.0).abs() < f64::EPSILON);
        assert_eq!(millis_to_delay(1500.0), 1_500_000);
        assert_eq!(millis_to_delay(-250.0), -250_000);
        assert_eq!(millis_to_delay(0.0), 0);
    }

    #[test]
    fn a_snapshot_lands_inside_the_requested_folder() {
        let path = snapshot_path("/tmp/snaps");
        assert!(path.starts_with("/tmp/snaps/"));
        assert!(path.ends_with(".png"));
    }

    #[test]
    fn the_duration_jitter_threshold_is_fifty_milliseconds() {
        let mut inner = Inner::new();
        assert!(VlcMediaPlayer::set_natural_duration(&mut inner, TimeSpan::from_millis(40)).is_none());
        assert_eq!(inner.natural_duration, TimeSpan::ZERO);

        assert!(VlcMediaPlayer::set_natural_duration(&mut inner, TimeSpan::from_millis(200)).is_some());
        assert_eq!(inner.natural_duration, TimeSpan::from_millis(200));
    }

    #[test]
    fn a_state_only_reports_the_first_time_it_changes() {
        let mut inner = Inner::new();
        let event = VlcMediaPlayer::set_state(&mut inner, MediaPlaybackState::Opening);
        assert_eq!(event.map(|event| event.name()), Some("PlaybackStateChanged"));
        assert!(VlcMediaPlayer::set_state(&mut inner, MediaPlaybackState::Opening).is_none());
        assert_eq!(inner.state, MediaPlaybackState::Opening);
    }

    #[test]
    fn a_chapter_only_reports_the_first_time_it_changes() {
        let mut inner = Inner::new();
        let cue = ChapterCue::new("Intro", TimeSpan::ZERO, TimeSpan::from_secs(10));
        assert!(VlcMediaPlayer::set_chapter(&mut inner, Some(cue.clone())).is_some());
        assert!(VlcMediaPlayer::set_chapter(&mut inner, Some(cue.clone())).is_none());
        assert_eq!(inner.chapter, Some(cue));
    }
}
