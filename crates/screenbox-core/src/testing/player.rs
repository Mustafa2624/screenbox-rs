//! Playback test doubles: [`TestMediaPlayer`], [`TestPlayerService`] and [`TestPlaybackItem`].
//!
//! Upstream has two of these. `TestMediaPlayer` is a full `IMediaPlayer` whose only behaviour is its property
//! defaults plus `Play()`/`Pause()` setting the state; every event is declared and never raised
//! (`#pragma warning disable CS0067`). `TestPlayerService` throws `NotImplementedException` from every method but
//! `DisposePlayer`. Each test file that needs more (the `PlayQueueBufferManagerTests` `MockPlayerService`) declares
//! its own.
//!
//! The port keeps the defaults but makes both scriptable, because a Rust test cannot subclass and override the way
//! the C# tests do, and because the view-model tests of P5 need to raise events:
//!
//! - [`TestMediaPlayer`] has the upstream defaults and an [`emit`](TestMediaPlayer::emit) method to raise any
//!   [`MediaPlayerEvent`], plus [`set_state`](TestMediaPlayer::set_state) for assertions without an event.
//! - [`TestPlayerService`] fails by default like upstream, but takes an optional item factory, so a test that
//!   wants created items writes one closure instead of a new `IPlayerService` implementation.
//! - [`TestPlaybackItem`] is the `DummyPlaybackItem` of the buffer tests: a real item over a source and an options
//!   list that counts its own disposal.
//!
//! Everything here is engine-free and lives in the library (not `#[cfg(test)]`) for the same reason as the other
//! doubles: integration tests in other crates use them.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use crate::enums::MediaPlaybackState;
use crate::helpers::CancellationToken;
use crate::media_source::{ExpandedMediaItem, MediaSource};
use crate::models::{ChapterCue, MediaFile};
use crate::playback::{
    AudioDevice, AudioTrack, EventListenerStore, MediaPlayer, MediaPlayerEvent, MediaTrackKind, PlaybackItem,
    PlaybackItemError, PlayerService, Rect, SingleSelectTrackList, SubtitleTrack, SubtitleTrackList,
    VideoTrack,
};
use crate::time::TimeSpan;

// ---------------------------------------------------------------------------
// TestMediaPlayer
// ---------------------------------------------------------------------------

/// The mutable half of [`TestMediaPlayer`].
struct PlayerState {
    can_pause: bool,
    can_seek: bool,
    is_muted: bool,
    is_looping_enabled: bool,
    audio_device: Option<AudioDevice>,
    playback_state: MediaPlaybackState,
    buffering_progress: f64,
    natural_video_height: u32,
    natural_video_width: u32,
    position: TimeSpan,
    natural_duration: TimeSpan,
    chapter: Option<ChapterCue>,
    playback_rate: f64,
    audio_delay: f64,
    subtitle_delay: f64,
    normalized_source_rect: Rect,
    volume: f64,
    playback_item: Option<Arc<dyn PlaybackItem>>,
    closed: bool,
}

impl Default for PlayerState {
    /// Every default of `TestMediaPlayer`: pausable and seekable, rate `1.0`, volume `1.0`, nothing loaded.
    fn default() -> Self {
        Self {
            can_pause: true,
            can_seek: true,
            is_muted: false,
            is_looping_enabled: false,
            audio_device: None,
            playback_state: MediaPlaybackState::None,
            buffering_progress: 0.0,
            natural_video_height: 0,
            natural_video_width: 0,
            position: TimeSpan::ZERO,
            natural_duration: TimeSpan::ZERO,
            chapter: None,
            playback_rate: 1.0,
            audio_delay: 0.0,
            subtitle_delay: 0.0,
            normalized_source_rect: Rect::FULL,
            volume: 1.0,
            playback_item: None,
            closed: false,
        }
    }
}

/// A player that plays nothing (`TestMediaPlayer`).
///
/// It implements the whole [`MediaPlayer`] surface so the buffer manager, the coordinators and the view-model
/// tests can be written without libvlc. `play()` and `pause()` set the state like upstream and emit the matching
/// [`MediaPlayerEvent::PlaybackStateChanged`]; nothing else is simulated.
///
/// The handle is `Send + Sync`: unlike a libvlc player, this one has no thread affinity, so a test may drive it
/// from any thread. Events still arrive synchronously on the thread that calls [`emit`](Self::emit).
#[derive(Default)]
pub struct TestMediaPlayer {
    state: Mutex<PlayerState>,
    events: EventListenerStore,
    subtitles: Mutex<Vec<MediaFile>>,
    snapshots: AtomicU64,
}

impl std::fmt::Debug for TestMediaPlayer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let state = self.lock();
        f.debug_struct("TestMediaPlayer")
            .field("playback_state", &state.playback_state)
            .field("volume", &state.volume)
            .field("playback_item", &state.playback_item.is_some())
            .field("closed", &state.closed)
            .finish_non_exhaustive()
    }
}

impl TestMediaPlayer {
    /// Creates a player with the upstream defaults.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Raises `event` on every registered handler (`event?.Invoke(this, args)`).
    pub fn emit(&self, event: MediaPlayerEvent) {
        self.events.emit(event);
    }

    /// Sets the playback state and raises [`MediaPlayerEvent::PlaybackStateChanged`], as the backend does when
    /// libvlc reports a state change.
    pub fn set_state(&self, state: MediaPlaybackState) {
        {
            let mut current = self.lock();
            if current.playback_state == state {
                return;
            }
            current.playback_state = state;
        }
        self.emit(MediaPlayerEvent::PlaybackStateChanged(state));
    }

    /// Sets the duration and raises [`MediaPlayerEvent::NaturalDurationChanged`].
    pub fn set_duration(&self, duration: TimeSpan) {
        self.lock().natural_duration = duration;
        self.emit(MediaPlayerEvent::NaturalDurationChanged(duration));
    }

    /// Sets the position and raises [`MediaPlayerEvent::PositionChanged`].
    pub fn set_position_and_notify(&self, position: TimeSpan) {
        self.lock().position = position;
        self.emit(MediaPlayerEvent::PositionChanged(position));
    }

    /// Sets the natural video size and raises [`MediaPlayerEvent::NaturalVideoSizeChanged`].
    pub fn set_video_size(&self, width: u32, height: u32) {
        {
            let mut current = self.lock();
            current.natural_video_width = width;
            current.natural_video_height = height;
        }
        self.emit(MediaPlayerEvent::NaturalVideoSizeChanged);
    }

    /// Sets `can_seek` and raises [`MediaPlayerEvent::CanSeekChanged`].
    pub fn set_can_seek(&self, can_seek: bool) {
        self.lock().can_seek = can_seek;
        self.emit(MediaPlayerEvent::CanSeekChanged);
    }

    /// Whether [`close`](MediaPlayer::close) has run.
    #[must_use]
    pub fn is_closed(&self) -> bool {
        self.lock().closed
    }

    /// The subtitles added through [`add_subtitle`](MediaPlayer::add_subtitle), in call order.
    #[must_use]
    pub fn added_subtitles(&self) -> Vec<MediaFile> {
        self.subtitles
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// How many snapshots [`try_take_snapshot`](MediaPlayer::try_take_snapshot) reported success for.
    #[must_use]
    pub fn snapshot_count(&self) -> u64 {
        self.snapshots.load(Ordering::Relaxed)
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, PlayerState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl MediaPlayer for TestMediaPlayer {
    fn can_pause(&self) -> bool {
        self.lock().can_pause
    }

    fn can_seek(&self) -> bool {
        self.lock().can_seek
    }

    fn is_muted(&self) -> bool {
        self.lock().is_muted
    }

    fn set_is_muted(&self, muted: bool) {
        self.lock().is_muted = muted;
        self.emit(MediaPlayerEvent::IsMutedChanged);
    }

    fn is_looping_enabled(&self) -> bool {
        self.lock().is_looping_enabled
    }

    fn set_is_looping_enabled(&self, looping: bool) {
        self.lock().is_looping_enabled = looping;
    }

    fn audio_device(&self) -> Option<AudioDevice> {
        self.lock().audio_device.clone()
    }

    fn set_audio_device(&self, device: Option<AudioDevice>) {
        self.lock().audio_device = device;
    }

    fn playback_state(&self) -> MediaPlaybackState {
        self.lock().playback_state
    }

    fn buffering_progress(&self) -> f64 {
        self.lock().buffering_progress
    }

    fn natural_video_height(&self) -> u32 {
        self.lock().natural_video_height
    }

    fn natural_video_width(&self) -> u32 {
        self.lock().natural_video_width
    }

    fn position(&self) -> TimeSpan {
        self.lock().position
    }

    fn set_position(&self, position: TimeSpan) {
        self.lock().position = position;
    }

    fn natural_duration(&self) -> TimeSpan {
        self.lock().natural_duration
    }

    fn chapter(&self) -> Option<ChapterCue> {
        self.lock().chapter.clone()
    }

    fn playback_rate(&self) -> f64 {
        self.lock().playback_rate
    }

    fn set_playback_rate(&self, rate: f64) {
        self.lock().playback_rate = rate;
        self.emit(MediaPlayerEvent::PlaybackRateChanged(rate));
    }

    fn audio_delay(&self) -> f64 {
        self.lock().audio_delay
    }

    fn set_audio_delay(&self, delay: f64) {
        self.lock().audio_delay = delay;
        self.emit(MediaPlayerEvent::AudioDelayChanged(delay));
    }

    fn subtitle_delay(&self) -> f64 {
        self.lock().subtitle_delay
    }

    fn set_subtitle_delay(&self, delay: f64) {
        self.lock().subtitle_delay = delay;
        self.emit(MediaPlayerEvent::SubtitleDelayChanged(delay));
    }

    fn normalized_source_rect(&self) -> Rect {
        self.lock().normalized_source_rect
    }

    fn set_normalized_source_rect(&self, rect: Rect) {
        self.lock().normalized_source_rect = rect;
    }

    fn volume(&self) -> f64 {
        self.lock().volume
    }

    fn set_volume(&self, volume: f64) {
        self.lock().volume = volume;
        self.emit(MediaPlayerEvent::VolumeChanged);
    }

    fn playback_item(&self) -> Option<Arc<dyn PlaybackItem>> {
        self.lock().playback_item.clone()
    }

    fn set_playback_item(&self, item: Option<Arc<dyn PlaybackItem>>) {
        let old = std::mem::replace(&mut self.lock().playback_item, item.clone());
        self.emit(MediaPlayerEvent::PlaybackItemChanged { new: item, old });
    }

    fn close(&self) {
        self.lock().closed = true;
    }

    fn play(&self) {
        self.set_state(MediaPlaybackState::Playing);
    }

    fn pause(&self) {
        self.set_state(MediaPlaybackState::Paused);
    }

    fn step_forward_one_frame(&self) {}

    fn step_backward_one_frame(&self) {}

    fn add_subtitle(&self, file: &MediaFile, select: bool) {
        let _ = select;
        self.subtitles
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(file.clone());
    }

    fn next_chapter(&self) -> bool {
        false
    }

    fn previous_chapter(&self) -> bool {
        false
    }

    fn try_take_snapshot(&self, destination_folder_path: &str, width: u32, height: u32) -> bool {
        // Upstream's test double always reports failure (`=> false`); the port counts attempts so a test can tell
        // "the service asked for a snapshot" from "the service skipped it", and still reports false by default.
        let _ = (destination_folder_path, width, height);
        self.snapshots.fetch_add(1, Ordering::Relaxed);
        false
    }

    fn events(&self) -> &EventListenerStore {
        &self.events
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

// ---------------------------------------------------------------------------
// TestPlaybackItem
// ---------------------------------------------------------------------------

/// A playback item over an arbitrary source (`DummyPlaybackItem` in `PlayQueueBufferManagerTests`).
///
/// It has empty track lists (audio and video selected at `0` like the real lists, subtitles at `-1`), no chapters,
/// and an [`is_disposed`](PlaybackItem::is_disposed) flag the buffer tests assert on.
#[derive(Debug)]
pub struct TestPlaybackItem {
    source: Arc<dyn MediaSource>,
    options: Vec<String>,
    audio_tracks: SingleSelectTrackList<AudioTrack>,
    video_tracks: SingleSelectTrackList<VideoTrack>,
    subtitle_tracks: crate::playback::DefaultSubtitleTrackList,
    duration: Option<TimeSpan>,
    chapters: Vec<ChapterCue>,
    parsed: bool,
    expanded: Vec<ExpandedMediaItem>,
    disposed: AtomicBool,
}

impl TestPlaybackItem {
    /// Creates an item for `source` with no options and no tracks.
    #[must_use]
    pub fn new(source: Arc<dyn MediaSource>) -> Self {
        let audio_tracks = SingleSelectTrackList::new();
        audio_tracks.set_selected_index(0);
        let video_tracks = SingleSelectTrackList::new();
        video_tracks.set_selected_index(0);
        Self {
            source,
            options: Vec::new(),
            audio_tracks,
            video_tracks,
            subtitle_tracks: crate::playback::DefaultSubtitleTrackList::new(),
            duration: None,
            chapters: Vec::new(),
            parsed: true,
            expanded: Vec::new(),
            disposed: AtomicBool::new(false),
        }
    }

    /// Creates an item for `source` with libvlc-style options.
    #[must_use]
    pub fn with_options(source: Arc<dyn MediaSource>, options: Vec<String>) -> Self {
        let mut item = Self::new(source);
        item.options = options;
        item
    }

    /// The options the item was created with.
    #[must_use]
    pub fn options(&self) -> &[String] {
        &self.options
    }

    /// Sets the duration reported by [`duration`](PlaybackItem::duration).
    pub fn set_duration(&mut self, duration: Option<TimeSpan>) {
        self.duration = duration;
    }

    /// Sets the chapters reported by [`chapters`](PlaybackItem::chapters).
    pub fn set_chapters(&mut self, chapters: Vec<ChapterCue>) {
        self.chapters = chapters;
    }

    /// Sets whether [`wait_for_parsed`](PlaybackItem::wait_for_parsed) succeeds.
    pub fn set_parsed(&mut self, parsed: bool) {
        self.parsed = parsed;
    }

    /// Sets what [`expand_sub_items`](PlaybackItem::expand_sub_items) returns.
    pub fn set_expanded(&mut self, expanded: Vec<ExpandedMediaItem>) {
        self.expanded = expanded;
    }

    /// Adds an audio track (`TrackList.Add`).
    pub fn push_audio_track(&mut self, track: AudioTrack) {
        self.audio_tracks.push(track);
    }

    /// Adds a video track.
    pub fn push_video_track(&mut self, track: VideoTrack) {
        self.video_tracks.push(track);
    }

    /// Adds a subtitle track.
    pub fn push_subtitle_track(&mut self, track: SubtitleTrack) {
        self.subtitle_tracks.tracks().push(track);
    }
}

impl PlaybackItem for TestPlaybackItem {
    fn source(&self) -> &Arc<dyn MediaSource> {
        &self.source
    }

    fn duration(&self) -> Option<TimeSpan> {
        self.duration
    }

    fn audio_tracks(&self) -> &SingleSelectTrackList<AudioTrack> {
        &self.audio_tracks
    }

    fn video_tracks(&self) -> &SingleSelectTrackList<VideoTrack> {
        &self.video_tracks
    }

    fn subtitle_tracks(&self) -> &dyn SubtitleTrackList {
        &self.subtitle_tracks
    }

    fn chapters(&self) -> &[ChapterCue] {
        &self.chapters
    }

    fn wait_for_parsed(&self, timeout: TimeSpan, cancellation_token: &CancellationToken) -> bool {
        let _ = timeout;
        self.parsed && cancellation_token.is_active()
    }

    fn expand_sub_items(
        &self,
        timeout: TimeSpan,
        cancellation_token: &CancellationToken,
    ) -> Vec<ExpandedMediaItem> {
        let _ = timeout;
        if cancellation_token.is_cancelled() {
            return Vec::new();
        }
        self.expanded.clone()
    }

    fn dispose(&self) {
        self.disposed.store(true, Ordering::Release);
    }

    fn is_disposed(&self) -> bool {
        self.disposed.load(Ordering::Acquire)
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

// ---------------------------------------------------------------------------
// TestPlayerService
// ---------------------------------------------------------------------------

/// What a [`TestPlayerService`]'s factory produces for one `create_playback_item` call.
pub type ItemFactory = dyn Fn(&dyn MediaPlayer, &Arc<dyn MediaSource>, &[String]) -> Result<Arc<dyn PlaybackItem>, PlaybackItemError>
    + Send
    + Sync;

/// A player service that fails by default (`TestPlayerService`).
///
/// Upstream throws `NotImplementedException` from `Initialize` and `CreatePlaybackItem`, and does nothing in
/// `DisposePlayer`. The port returns `None`/an error instead of panicking and lets a test supply a factory with
/// [`with_factory`](Self::with_factory); a factory that records what it was asked for is the port of
/// `PlayQueueBufferManagerTests.MockPlayerService`.
#[derive(Clone)]
pub struct TestPlayerService {
    factory: Option<Arc<ItemFactory>>,
    create_count: Arc<AtomicU64>,
    disposed_players: Arc<AtomicU64>,
    created_options: Arc<Mutex<Vec<Vec<String>>>>,
}

impl Default for TestPlayerService {
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Debug for TestPlayerService {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TestPlayerService")
            .field("has_factory", &self.factory.is_some())
            .field("create_count", &self.create_count.load(Ordering::Relaxed))
            .finish_non_exhaustive()
    }
}

impl TestPlayerService {
    /// Creates a service that fails every item creation, like upstream's throwing double.
    #[must_use]
    pub fn new() -> Self {
        Self {
            factory: None,
            create_count: Arc::new(AtomicU64::new(0)),
            disposed_players: Arc::new(AtomicU64::new(0)),
            created_options: Arc::new(Mutex::new(Vec::new())),
        }
    }

    /// Creates a service that builds items with `factory` (`MockPlayerService.CreatePlaybackItem`).
    #[must_use]
    pub fn with_factory(
        factory: impl Fn(
            &dyn MediaPlayer,
            &Arc<dyn MediaSource>,
            &[String],
        ) -> Result<Arc<dyn PlaybackItem>, PlaybackItemError>
        + Send
        + Sync
        + 'static,
    ) -> Self {
        let mut service = Self::new();
        service.factory = Some(Arc::new(factory));
        service
    }

    /// Creates a service that returns a fresh [`TestPlaybackItem`] for every source.
    ///
    /// The buffer manager tests only need "an item per slot"; this is that, without a closure at every call site.
    #[must_use]
    pub fn creating_test_items() -> Self {
        Self::with_factory(|_player, source, options| {
            Ok(Arc::new(TestPlaybackItem::with_options(
                Arc::clone(source),
                options.to_vec(),
            )))
        })
    }

    /// How many times [`create_playback_item`](PlayerService::create_playback_item) was called, successful or not
    /// (`MockPlayerService.CreateCount`).
    #[must_use]
    pub fn create_count(&self) -> u64 {
        self.create_count.load(Ordering::Relaxed)
    }

    /// The options each successful creation was given, in call order.
    #[must_use]
    pub fn created_options(&self) -> Vec<Vec<String>> {
        self.created_options
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// How many times [`dispose_player`](PlayerService::dispose_player) was called.
    #[must_use]
    pub fn disposed_players(&self) -> u64 {
        self.disposed_players.load(Ordering::Relaxed)
    }
}

impl PlayerService for TestPlayerService {
    fn initialize(&self, swap_chain_options: &[String]) -> Option<Arc<dyn MediaPlayer>> {
        let _ = swap_chain_options;
        None
    }

    fn create_playback_item(
        &self,
        player: &dyn MediaPlayer,
        source: &Arc<dyn MediaSource>,
        options: &[String],
    ) -> Result<Arc<dyn PlaybackItem>, PlaybackItemError> {
        self.create_count.fetch_add(1, Ordering::Relaxed);
        let Some(factory) = &self.factory else {
            return Err(PlaybackItemError::Engine(
                "TestPlayerService has no item factory".to_string(),
            ));
        };
        let item = factory(player, source, options)?;
        self.created_options
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(options.to_vec());
        Ok(item)
    }

    fn dispose_player(&self, player: Arc<dyn MediaPlayer>) {
        self.disposed_players.fetch_add(1, Ordering::Relaxed);
        drop(player);
    }
}

/// A media handle for buffer-manager tests (`MediaViewModel` in `PlayQueueBufferManagerTests`).
///
/// It implements [`QueueMedia`](crate::playback::QueueMedia) so it can sit in a [`MediaSlot`](crate::models::MediaSlot), and compares by
/// identity like every other media handle in the port.
#[derive(Debug)]
pub struct TestMedia {
    source: Arc<dyn MediaSource>,
    options: Mutex<Vec<String>>,
    location: String,
}

impl TestMedia {
    /// Creates a media handle over `source`; its location is the source's location.
    #[must_use]
    pub fn new(source: Arc<dyn MediaSource>) -> Self {
        let location = source.location().to_string();
        Self {
            source,
            options: Mutex::new(Vec::new()),
            location,
        }
    }

    /// Adds libvlc options (`SetOptions`).
    pub fn set_options(&mut self, options: Vec<String>) {
        *self.options.get_mut().unwrap_or_else(PoisonError::into_inner) = options;
    }
}

impl crate::playback::QueueMedia for TestMedia {
    fn source(&self) -> &Arc<dyn MediaSource> {
        &self.source
    }

    fn options(&self) -> Vec<String> {
        self.options
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    fn set_options(&self, options: Vec<String>) {
        *self.options.lock().unwrap_or_else(PoisonError::into_inner) = options;
    }

    fn location(&self) -> &str {
        &self.location
    }
}

/// A track whose kind is fixed by the caller, for tests that need all three kinds in one list.
#[must_use]
pub fn test_track(
    kind: MediaTrackKind,
    id: &str,
    label: &str,
    language: &str,
) -> crate::playback::MediaTrack {
    crate::playback::MediaTrack::new(kind, id, label, language)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::media_source::UriMediaSource;

    fn source(name: &str) -> Arc<dyn MediaSource> {
        Arc::new(UriMediaSource::new(format!("https://example.com/{name}.mp3")).expect("valid URI"))
    }

    #[test]
    fn the_test_player_has_the_upstream_defaults() {
        let player = TestMediaPlayer::new();
        assert!(player.can_pause());
        assert!(player.can_seek());
        assert_eq!(player.playback_state(), MediaPlaybackState::None);
        assert_eq!(player.playback_rate(), 1.0);
        assert_eq!(player.volume(), 1.0);
        assert_eq!(player.audio_delay(), 0.0);
        assert_eq!(player.subtitle_delay(), 0.0);
        assert_eq!(player.normalized_source_rect(), Rect::FULL);
        assert!(!player.is_muted());
        assert!(!player.is_looping_enabled());
        assert_eq!(player.audio_device(), None, "upstream's getter answers null");
        assert_eq!(player.natural_video_width(), 0);
        assert!(player.chapter().is_none());
        assert!(!player.next_chapter());
        assert!(!player.previous_chapter());
    }

    #[test]
    fn play_and_pause_move_the_state_and_notify() {
        let player = TestMediaPlayer::new();
        let states = Arc::new(Mutex::new(Vec::new()));
        let log = Arc::clone(&states);
        let _subscription = player.subscribe(Arc::new(move |event: MediaPlayerEvent| {
            if let MediaPlayerEvent::PlaybackStateChanged(state) = event {
                log.lock().unwrap().push(state);
            }
        }));

        player.play();
        assert_eq!(player.playback_state(), MediaPlaybackState::Playing);
        player.play();
        assert_eq!(
            *states.lock().unwrap(),
            [MediaPlaybackState::Playing],
            "an unchanged state does not notify"
        );
        player.pause();
        assert_eq!(
            *states.lock().unwrap(),
            [MediaPlaybackState::Playing, MediaPlaybackState::Paused]
        );
    }

    #[test]
    fn replacing_the_playback_item_reports_both_handles() {
        let player = TestMediaPlayer::new();
        let seen = Arc::new(Mutex::new(None));
        let log = Arc::clone(&seen);
        let _subscription = player.subscribe(Arc::new(move |event: MediaPlayerEvent| {
            if let MediaPlayerEvent::PlaybackItemChanged { new, old } = event {
                *log.lock().unwrap() = Some((new.is_some(), old.is_some()));
            }
        }));

        let item: Arc<dyn PlaybackItem> = Arc::new(TestPlaybackItem::new(source("a")));
        player.set_playback_item(Some(Arc::clone(&item)));
        assert_eq!(*seen.lock().unwrap(), Some((true, false)));
        assert!(player.playback_item().is_some());

        player.set_playback_item(None);
        assert_eq!(*seen.lock().unwrap(), Some((false, true)));
    }

    #[test]
    fn a_test_playback_item_starts_with_no_subtitle_and_counts_its_disposal() {
        let item = TestPlaybackItem::new(source("a"));
        assert_eq!(item.audio_tracks().selected_index(), 0);
        assert_eq!(item.video_tracks().selected_index(), 0);
        assert_eq!(item.subtitle_tracks().tracks().selected_index(), -1);
        assert!(item.chapters().is_empty());
        assert!(item.wait_for_parsed(TimeSpan::from_secs(1), &CancellationToken::new()));
        assert!(
            item.expand_sub_items(TimeSpan::from_secs(1), &CancellationToken::new())
                .is_empty()
        );

        assert!(!item.is_disposed());
        item.dispose();
        assert!(item.is_disposed());
        item.dispose();
        assert!(item.is_disposed(), "dispose is idempotent");
    }

    #[test]
    fn the_test_service_fails_by_default_and_records_creation() {
        let player = TestMediaPlayer::new();
        let media_source = source("a");

        let failing = TestPlayerService::new();
        let failed = failing.create_playback_item(&player, &media_source, &[]);
        assert!(matches!(failed, Err(PlaybackItemError::Engine(_))), "no factory");
        assert_eq!(failing.create_count(), 1);

        let service = TestPlayerService::creating_test_items();
        let item = service
            .create_playback_item(&player, &media_source, &[":no-audio".to_string()])
            .expect("factory");
        assert_eq!(service.create_count(), 1);
        assert_eq!(service.created_options(), [vec![":no-audio".to_string()]]);
        assert!(!item.is_disposed());
        assert!(item.as_any().downcast_ref::<TestPlaybackItem>().is_some());
    }

    #[test]
    fn added_subtitles_and_snapshot_attempts_are_observable() {
        let player = TestMediaPlayer::new();
        player.add_subtitle(&MediaFile::new("/media/a.srt"), true);
        assert_eq!(player.added_subtitles(), [MediaFile::new("/media/a.srt")]);

        assert!(!player.try_take_snapshot("/tmp", 0, 0));
        assert_eq!(player.snapshot_count(), 1);
    }
}
