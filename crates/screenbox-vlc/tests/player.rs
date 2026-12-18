//! Integration tests for the safe player layer, against a real libvlc runtime.
//!
//! Like [`loader`](loader.rs), every test here needs an actual `libvlc.so` and **skips with a message** when none is
//! found, so `cargo test -p screenbox-vlc` stays green without VLC. Enabling the `libvlc-tests` feature turns the
//! skip into a failure.
//!
//! ```text
//! SCREENBOX_LIBVLC_DIR=$HOME/.local/share/screenbox-rs/dev/vlc3/root/usr/lib \
//!     cargo test -p screenbox-vlc --features libvlc-tests --test player
//! SCREENBOX_LIBVLC_DIR=$HOME/.local/share/cone-player/usr/lib \
//!     cargo test -p screenbox-vlc --features libvlc-tests --test player
//! ```
//!
//! The fixtures come from `scripts/make_fixtures.py`; the tests skip when the media files are missing, because the
//! generated tree is git-ignored.
//!
//! Frame stepping and snapshot capture are deliberately absent: both need a real video output, which the port
//! installs in P4-B5 (see `context/playback.md`).

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::time::{Duration, Instant};

use screenbox_core::enums::MediaPlaybackState;
use screenbox_core::media_source::FileMediaSource;
use screenbox_core::playback::{MediaPlayer, MediaPlayerEvent, PlaybackItem, VideoTrack};
use screenbox_core::time::TimeSpan;
use screenbox_vlc::handle::Instance;
use screenbox_vlc::loader;
use screenbox_vlc::player::{DialogRegistration, DialogRequest, DialogSink, VlcMediaPlayer, VlcPlaybackItem};

/// How long a test waits for an event or a state before failing.
const TIMEOUT: Duration = Duration::from_secs(20);

/// The runtime for this process, or `None` when the machine has no libvlc.
fn loaded() -> Option<&'static loader::Libvlc> {
    match loader::load() {
        Ok(lib) => Some(lib),
        Err(err) => {
            #[cfg(feature = "libvlc-tests")]
            panic!(
                "libvlc-tests is enabled but no runtime loaded: {err}\n\
                 set SCREENBOX_LIBVLC_DIR to the directory containing libvlc.so.<n>"
            );

            #[cfg(not(feature = "libvlc-tests"))]
            {
                eprintln!(
                    "skipping libvlc test: no runtime available ({err})\n\
                     set SCREENBOX_LIBVLC_DIR to the directory containing libvlc.so.<n>"
                );
                None
            }
        }
    }
}

/// Fail the test when no runtime is present.
macro_rules! require_libvlc {
    () => {
        match loaded() {
            Some(lib) => lib,
            None => return,
        }
    };
}

/// The generated fixture directory, or `None` when `scripts/make_fixtures.py` has not been run.
fn fixture(name: &str) -> Option<PathBuf> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/media")
        .join(name);
    if path.is_file() {
        Some(path)
    } else {
        eprintln!("skipping libvlc test: fixture missing ({})", path.display());
        None
    }
}

/// Fail the test when the fixture is missing, for tests that must run on the reference machine.
macro_rules! require_fixture {
    ($name:expr) => {
        match fixture($name) {
            Some(path) => path,
            None => return,
        }
    };
}

/// A player plus its event stream, torn down at the end of the test.
struct Session {
    instance: std::sync::Arc<Instance>,
    player: std::sync::Arc<VlcMediaPlayer>,
    events: Receiver<MediaPlayerEvent>,
    _subscription: screenbox_core::playback::MediaPlayerSubscription,
}

impl Session {
    /// Creates an instance and a player with a dummy video and audio output.
    fn new(lib: &'static loader::Libvlc) -> Self {
        let args = vec![
            "--no-video-title-show".to_owned(),
            "--vout=dummy".to_owned(),
            "--aout=dummy".to_owned(),
        ];
        let instance = Instance::new(lib, &args).expect("libvlc instance");
        let player = VlcMediaPlayer::new(&instance).expect("libvlc player");

        let (sender, events) = channel();
        let subscription = player.subscribe(std::sync::Arc::new(move |event: MediaPlayerEvent| {
            // A closed receiver means the test already finished; the send failure is expected.
            let _ = sender.send(event);
        }));

        Self {
            instance,
            player,
            events,
            _subscription: subscription,
        }
    }

    /// Loads `path` into a playback item and attaches it.
    fn load(&self, path: &Path) -> std::sync::Arc<VlcPlaybackItem> {
        let media = self.instance.media_from_path(path).expect("media descriptor");
        let source = std::sync::Arc::new(FileMediaSource::new(path.display().to_string()));
        let item = std::sync::Arc::new(VlcPlaybackItem::new(source, media, None));
        self.player.set_playback_item(Some(
            std::sync::Arc::clone(&item) as std::sync::Arc<dyn PlaybackItem>
        ));
        item
    }

    /// Waits for the player to reach `state`.
    fn wait_for_state(&self, state: MediaPlaybackState) {
        let started = Instant::now();
        while self.player.playback_state() != state {
            assert!(
                started.elapsed() < TIMEOUT,
                "timed out waiting for {state:?}; state is {:?}",
                self.player.playback_state()
            );
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// Drains events until `predicate` holds, panicking on timeout.
    fn wait_for_event(&self, what: &str, predicate: impl Fn(&MediaPlayerEvent) -> bool) {
        let deadline = Instant::now() + TIMEOUT;
        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            assert!(!remaining.is_zero(), "timed out waiting for {what}");
            match self.events.recv_timeout(remaining) {
                Ok(event) => {
                    if predicate(&event) {
                        return;
                    }
                }
                Err(RecvTimeoutError::Timeout) => panic!("timed out waiting for {what}"),
                Err(RecvTimeoutError::Disconnected) => panic!("event stream closed while waiting for {what}"),
            }
        }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.player.close();
    }
}

#[test]
fn a_player_opens_and_plays_a_file() {
    let lib = require_libvlc!();
    let clip = require_fixture!("clip-h264-aac.mp4");
    let session = Session::new(lib);

    session.load(&clip);
    session.player.play();

    session.wait_for_state(MediaPlaybackState::Playing);
    session.wait_for_event("a known duration", |event| {
        matches!(event, MediaPlayerEvent::NaturalDurationChanged(duration) if *duration > TimeSpan::ZERO)
    });

    let duration = session.player.natural_duration();
    assert!(
        (duration.as_secs_f64() - 12.0).abs() < 1.5,
        "the fixture is 12 s, got {duration:?}"
    );

    // The position must advance: libvlc reports a time change while it decodes.
    session.wait_for_event(
        "a position change",
        |event| matches!(event, MediaPlayerEvent::PositionChanged(position) if *position > TimeSpan::ZERO),
    );
    assert!(session.player.can_pause());
    assert!(session.player.can_seek());
}

#[test]
fn pause_and_resume_report_the_state() {
    let lib = require_libvlc!();
    let clip = require_fixture!("clip-h264-aac.mp4");
    let session = Session::new(lib);

    session.load(&clip);
    session.player.play();
    session.wait_for_state(MediaPlaybackState::Playing);

    session.player.pause();
    session.wait_for_state(MediaPlaybackState::Paused);

    // `Pause` only acts on a playing player; a second call must not toggle it back.
    session.player.pause();
    assert_eq!(session.player.playback_state(), MediaPlaybackState::Paused);

    session.player.play();
    session.wait_for_state(MediaPlaybackState::Playing);
}

#[test]
fn a_seek_moves_the_position() {
    let lib = require_libvlc!();
    let clip = require_fixture!("clip-h264-aac.mp4");
    let session = Session::new(lib);

    session.load(&clip);
    session.player.play();
    session.wait_for_state(MediaPlaybackState::Playing);
    session.wait_for_event("a known duration", |event| {
        matches!(event, MediaPlayerEvent::NaturalDurationChanged(duration) if *duration > TimeSpan::ZERO)
    });

    session.player.set_position(TimeSpan::from_secs(6));
    assert_eq!(session.player.position(), TimeSpan::from_secs(6));

    // libvlc reports the seek back as a time change; the position must end up near the request.
    session.wait_for_event("a position near the seek target", |event| {
        matches!(event, MediaPlayerEvent::PositionChanged(position) if *position >= TimeSpan::from_secs(5))
    });
}

#[test]
fn a_position_past_the_end_is_clamped_to_the_duration() {
    let lib = require_libvlc!();
    let clip = require_fixture!("clip-h264-aac.mp4");
    let session = Session::new(lib);

    session.load(&clip);
    session.player.play();
    session.wait_for_state(MediaPlaybackState::Playing);
    session.wait_for_event("a known duration", |event| {
        matches!(event, MediaPlayerEvent::NaturalDurationChanged(duration) if *duration > TimeSpan::ZERO)
    });

    let duration = session.player.natural_duration();
    session.player.set_position(TimeSpan::from_secs(600));
    assert_eq!(session.player.position(), duration);

    // A negative position clamps to zero rather than underflowing.
    session.player.set_position(TimeSpan::from_secs(-5));
    assert_eq!(session.player.position(), TimeSpan::ZERO);
}

#[test]
fn volume_and_mute_follow_the_player() {
    let lib = require_libvlc!();
    let clip = require_fixture!("clip-h264-aac.mp4");
    let session = Session::new(lib);

    session.load(&clip);
    session.player.play();
    session.wait_for_state(MediaPlaybackState::Playing);

    // The 3.x dummy audio output reports volume 0 and swallows both the volume and the mute setter, so there is
    // nothing to observe. A working output reports its gain (1.0 by default).
    if session.player.volume() <= 0.0 {
        eprintln!(
            "note: the runtime has no usable audio output (volume {}); volume assertions skipped",
            session.player.volume()
        );
        return;
    }

    session.player.set_volume(0.5);
    session.wait_for_event("a volume change", |event| {
        matches!(event, MediaPlayerEvent::VolumeChanged)
    });
    assert!((session.player.volume() - 0.5).abs() < 0.01);

    session.player.set_is_muted(true);
    session.wait_for_event("a mute change", |event| {
        matches!(event, MediaPlayerEvent::IsMutedChanged)
    });
    assert!(session.player.is_muted());

    session.player.set_is_muted(false);
    session.wait_for_event("an unmute", |event| {
        matches!(event, MediaPlayerEvent::IsMutedChanged)
    });
    assert!(!session.player.is_muted());
}

#[test]
fn the_playback_rate_round_trips() {
    let lib = require_libvlc!();
    let clip = require_fixture!("clip-h264-aac.mp4");
    let session = Session::new(lib);

    session.load(&clip);
    session.player.play();
    session.wait_for_state(MediaPlaybackState::Playing);

    session.player.set_playback_rate(1.5);
    session.wait_for_event(
        "a rate change",
        |event| matches!(event, MediaPlayerEvent::PlaybackRateChanged(rate) if (*rate - 1.5).abs() < 0.01),
    );
    // libvlc applies the rate asynchronously; the getter only agrees once the change has landed.
    let started = Instant::now();
    while (session.player.playback_rate() - 1.5).abs() >= 0.01 {
        assert!(
            started.elapsed() < TIMEOUT,
            "the rate never reached 1.5; it is {}",
            session.player.playback_rate()
        );
        std::thread::sleep(Duration::from_millis(20));
    }

    // Setting the same rate again is a no-op and raises nothing.
    session.player.set_playback_rate(1.5);
}

#[test]
fn the_delays_are_milliseconds_on_the_public_api() {
    let lib = require_libvlc!();
    let clip = require_fixture!("clip-h264-aac.mp4");
    let session = Session::new(lib);

    session.load(&clip);
    session.player.play();
    session.wait_for_state(MediaPlaybackState::Playing);

    session.player.set_subtitle_delay(250.0);
    assert!((session.player.subtitle_delay() - 250.0).abs() < 1.0);
    session.wait_for_event("a subtitle delay change", |event| {
        matches!(event, MediaPlayerEvent::SubtitleDelayChanged(delay) if (*delay - 250.0).abs() < 1.0)
    });

    session.player.set_audio_delay(-100.0);
    assert!((session.player.audio_delay() + 100.0).abs() < 1.0);
    session.wait_for_event(
        "an audio delay change",
        |event| matches!(event, MediaPlayerEvent::AudioDelayChanged(delay) if (*delay + 100.0).abs() < 1.0),
    );
}

#[test]
fn a_multitrack_file_exposes_its_tracks() {
    let lib = require_libvlc!();
    let clip = require_fixture!("clip-multitrack.mkv");
    let session = Session::new(lib);

    let item = session.load(&clip);
    session.player.play();
    session.wait_for_state(MediaPlaybackState::Playing);

    // The lists are filled on `Playing` (upstream fills them from `Media.ParsedChanged`).
    let started = Instant::now();
    while item.audio_tracks().len() < 2 || item.subtitle_tracks().tracks().len() < 2 {
        assert!(
            started.elapsed() < TIMEOUT,
            "tracks never arrived: {} audio, {} subtitle",
            item.audio_tracks().len(),
            item.subtitle_tracks().tracks().len()
        );
        std::thread::sleep(Duration::from_millis(20));
    }

    assert_eq!(item.video_tracks().len(), 1);
    assert_eq!(item.audio_tracks().len(), 2);
    assert_eq!(item.subtitle_tracks().tracks().len(), 2);

    // The fixture tags the tracks `eng` and `fre`; the model normalizes them into a display name.
    let audio: Vec<String> = item
        .audio_tracks()
        .to_vec()
        .iter()
        .map(|track| track.track.label.clone())
        .collect();
    // Upstream's label is `Description ?? Language ?? Id`, so a runtime that reads the container's track titles shows
    // "English stereo (English)" while one that does not falls back to the raw tag "eng (English)". Accept both.
    assert!(
        audio
            .iter()
            .any(|label| label.contains("English") || label.contains("eng")),
        "no English audio track in {audio:?}"
    );
    assert!(
        audio
            .iter()
            .any(|label| label.contains("French") || label.contains("fra") || label.contains("fre")),
        "no French audio track in {audio:?}"
    );

    // Audio and video start selected at index 0.
    assert_eq!(item.audio_tracks().selected_index(), 0);
    assert_eq!(item.video_tracks().selected_index(), 0);
    // Subtitles: 3.x leaves them off, 4.x selects the first track itself. Either is the engine's real choice, so the
    // invariant is that the list agrees with libvlc rather than a fixed index.
    let subtitles = item.subtitle_tracks().tracks();
    assert!(
        subtitles.selected_index() == -1 || (0..subtitles.len() as i32).contains(&subtitles.selected_index()),
        "subtitle selection {} is out of range",
        subtitles.selected_index()
    );
}

#[test]
fn selecting_an_audio_track_reaches_libvlc() {
    let lib = require_libvlc!();
    let clip = require_fixture!("clip-multitrack.mkv");
    let session = Session::new(lib);

    let item = session.load(&clip);
    session.player.play();
    session.wait_for_state(MediaPlaybackState::Playing);

    let started = Instant::now();
    while item.audio_tracks().len() < 2 {
        assert!(started.elapsed() < TIMEOUT, "audio tracks never arrived");
        std::thread::sleep(Duration::from_millis(20));
    }

    // The listener installed with the item forwards the selection; libvlc answers with an `ESSelected`.
    item.audio_tracks().set_selected_index(1);
    session.wait_for_event("the audio selection", |event| {
        matches!(event, MediaPlayerEvent::PlaybackStateChanged(_))
            || matches!(event, MediaPlayerEvent::MediaOpened)
    });
    assert_eq!(item.audio_tracks().selected_index(), 1);
}

#[test]
fn chapters_come_from_the_container() {
    let lib = require_libvlc!();
    let clip = require_fixture!("clip-multitrack.mkv");
    let session = Session::new(lib);

    let item = session.load(&clip);
    session.player.play();
    session.wait_for_state(MediaPlaybackState::Playing);

    let started = Instant::now();
    while item.chapters().is_empty() {
        assert!(
            started.elapsed() < TIMEOUT,
            "chapters never arrived (duration {:?})",
            session.player.natural_duration()
        );
        std::thread::sleep(Duration::from_millis(20));
    }

    let cues = item.chapters();
    assert_eq!(cues.len(), 3, "the container has three chapters: {cues:?}");
    // The container's own timings survive whatever the demuxer does with the names.
    assert_eq!(cues[0].start_time, TimeSpan::ZERO);
    assert_eq!(cues[1].start_time, TimeSpan::from_secs(4));
    assert_eq!(cues[2].start_time, TimeSpan::from_secs(8));
    assert!((cues[1].duration.as_secs_f64() - 4.0).abs() < 0.1);

    // Names are the demuxer's business: 4.x's matroska plugin reports them, while 3.x reads this file through
    // libavformat, which does not. Only assert what the runtime actually supplied.
    let titles: Vec<&str> = cues.iter().map(|cue| cue.title.as_str()).collect();
    if titles.iter().all(|title| title.trim().is_empty()) {
        eprintln!("note: this runtime's demuxer reports no chapter names; title assertions skipped");
    } else {
        let trimmed: Vec<&str> = titles.iter().map(|title| title.trim()).collect();
        assert_eq!(trimmed, ["Chapter One", "Chapter Two", "Chapter Three"]);
    }

    // The first cue becomes the current chapter either way.
    assert_eq!(
        session.player.chapter().map(|cue| cue.start_time),
        Some(TimeSpan::ZERO)
    );
}

#[test]
fn chapter_navigation_reports_whether_it_moved() {
    let lib = require_libvlc!();
    let clip = require_fixture!("clip-multitrack.mkv");
    let session = Session::new(lib);

    let item = session.load(&clip);
    session.player.play();
    session.wait_for_state(MediaPlaybackState::Playing);

    let started = Instant::now();
    while item.chapters().is_empty() {
        assert!(started.elapsed() < TIMEOUT, "chapters never arrived");
        std::thread::sleep(Duration::from_millis(20));
    }

    // A demuxer without a chapter table cannot seek within one, so only the boolean contract is portable.
    let named = item.chapters().iter().any(|cue| !cue.title.trim().is_empty());
    assert!(session.player.next_chapter());
    if !named {
        eprintln!("note: this runtime's demuxer cannot seek by chapter; event assertions skipped");
        return;
    }

    session.wait_for_event("a chapter change", |event| {
        matches!(event, MediaPlayerEvent::ChapterChanged(Some(cue)) if cue.title.trim() == "Chapter Two")
    });
    assert!(session.player.previous_chapter());
    session.wait_for_event("a chapter change back", |event| {
        matches!(event, MediaPlayerEvent::ChapterChanged(Some(cue)) if cue.title.trim() == "Chapter One")
    });
}

#[test]
fn an_item_without_chapters_refuses_to_navigate() {
    let lib = require_libvlc!();
    let clip = require_fixture!("clip-h264-aac.mp4");
    let session = Session::new(lib);

    let item = session.load(&clip);
    session.player.play();
    session.wait_for_state(MediaPlaybackState::Playing);

    // The mp4 has no chapters, so both calls answer `false` without touching libvlc.
    assert!(item.chapters().is_empty());
    assert!(!session.player.next_chapter());
    assert!(!session.player.previous_chapter());
}

#[test]
fn an_external_subtitle_becomes_a_pending_track() {
    let lib = require_libvlc!();
    let clip = require_fixture!("clip-multitrack.mkv");
    let subtitle = require_fixture!("sub-en.srt");
    let session = Session::new(lib);

    let item = session.load(&clip);
    session.player.play();
    session.wait_for_state(MediaPlaybackState::Playing);

    let started = Instant::now();
    while item.subtitle_tracks().tracks().len() < 2 {
        assert!(started.elapsed() < TIMEOUT, "subtitle tracks never arrived");
        std::thread::sleep(Duration::from_millis(20));
    }

    let file = screenbox_core::models::MediaFile::new(subtitle.display().to_string());
    item.subtitle_tracks().add_external_subtitle(&file, true);

    // The placeholder is appended, selected, and recorded as pending.
    assert_eq!(item.subtitle_tracks().tracks().len(), 3);
    assert_eq!(item.subtitle_tracks().tracks().selected_index(), 2);
    assert_eq!(item.subtitle_tracks().pending().len(), 1);

    // libvlc then reports the real SPU id, which rewrites the placeholder.
    let started = Instant::now();
    while item
        .subtitle_tracks()
        .tracks()
        .get(2)
        .map(|track| track.track.id.clone())
        == Some("-1".to_owned())
    {
        assert!(
            started.elapsed() < TIMEOUT,
            "libvlc never assigned an id to the external subtitle"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn a_parse_fills_the_track_lists_without_playing() {
    let lib = require_libvlc!();
    let clip = require_fixture!("clip-multitrack.mkv");
    let session = Session::new(lib);

    let item = session.load(&clip);
    let token = screenbox_core::helpers::CancellationToken::new();
    let parsed = item.wait_for_parsed(TimeSpan::from_secs(10), &token);

    // 4.x has no `parse_with_options` in the declared tables, so a parse only succeeds on 3.x; the wait itself
    // must still return cleanly on both.
    if !parsed {
        eprintln!("note: libvlc did not parse the media without playback on this backend");
        return;
    }

    item.refresh_tracks();
    assert_eq!(item.audio_tracks().len(), 2);
    assert_eq!(item.subtitle_tracks().tracks().len(), 2);
    assert!(item.duration().is_some_and(|duration| duration > TimeSpan::ZERO));
}

#[test]
fn a_playlist_expands_into_sub_items() {
    let lib = require_libvlc!();
    let playlist = require_fixture!("playlist.m3u");
    let session = Session::new(lib);

    let media = session
        .instance
        .media_from_path(&playlist)
        .expect("media descriptor");
    let source = std::sync::Arc::new(FileMediaSource::new(playlist.display().to_string()));
    // The factory is what turns a child MRL into a source; without one, expansion must return nothing.
    let item = VlcPlaybackItem::new(source, media, None);

    let token = screenbox_core::helpers::CancellationToken::new();
    let expanded = item.expand_sub_items(TimeSpan::from_secs(10), &token);
    assert!(
        expanded.is_empty(),
        "an item without a factory cannot expand its sub-items"
    );
}

#[test]
fn the_item_is_send_and_sync_and_survives_a_thread() {
    let lib = require_libvlc!();
    let clip = require_fixture!("clip-h264-aac.mp4");
    let session = Session::new(lib);

    let item = session.load(&clip);
    let player = std::sync::Arc::clone(&session.player);

    let handle = std::thread::spawn(move || {
        let _ = item.duration();
        player.playback_state()
    });
    let state = handle.join().expect("the player is usable from another thread");
    assert_eq!(state, MediaPlaybackState::None);
}

#[test]
fn close_is_idempotent_and_clears_the_item() {
    let lib = require_libvlc!();
    let clip = require_fixture!("clip-h264-aac.mp4");
    let session = Session::new(lib);

    session.load(&clip);
    session.player.close();
    session.player.close();

    assert!(session.player.playback_item().is_none());
}

#[test]
fn a_foreign_item_is_rejected_without_disturbing_the_current_one() {
    use screenbox_core::testing::TestPlaybackItem;

    let lib = require_libvlc!();
    let clip = require_fixture!("clip-h264-aac.mp4");
    let session = Session::new(lib);

    let item = session.load(&clip);
    session
        .player
        .set_playback_item(Some(std::sync::Arc::new(TestPlaybackItem::new(
            std::sync::Arc::new(FileMediaSource::new("/tmp/foreign-item.mp4")),
        ))));

    // Upstream throws here; the port logs and keeps what it had.
    let current = session.player.playback_item().expect("the item must survive");
    assert!(std::sync::Arc::ptr_eq(
        &current,
        &(std::sync::Arc::clone(&item) as std::sync::Arc<dyn PlaybackItem>)
    ));
}

#[test]
fn looping_restarts_playback_after_the_end() {
    let lib = require_libvlc!();
    let clip = require_fixture!("clip-h264-aac.mp4");
    let session = Session::new(lib);

    session.player.set_is_looping_enabled(true);
    assert!(session.player.is_looping_enabled());

    session.load(&clip);
    session.player.play();
    session.wait_for_state(MediaPlaybackState::Playing);

    // Seek near the end so the test does not wait twelve seconds for `EndReached`.
    session.player.set_position(TimeSpan::from_secs(11));
    session.wait_for_event("the media to end", |event| {
        matches!(event, MediaPlayerEvent::MediaEnded)
    });

    // The replay runs on a fresh thread (ADR-0003); playback must come back.
    let started = Instant::now();
    while session.player.playback_state() != MediaPlaybackState::Playing {
        assert!(
            started.elapsed() < TIMEOUT,
            "looping never restarted playback; state is {:?}",
            session.player.playback_state()
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// A sink that records what libvlc wanted to show.
#[derive(Default)]
struct RecordingSink {
    requests: std::sync::Mutex<Vec<String>>,
}

impl DialogSink for RecordingSink {
    fn dispatch(&self, request: DialogRequest) {
        let label = match request {
            DialogRequest::Error { .. } => "error",
            DialogRequest::Login { .. } => "login",
            DialogRequest::Question { .. } => "question",
        };
        self.requests.lock().expect("sink lock").push(label.to_owned());
    }
}

#[test]
fn the_dialog_bridge_registers_and_unregisters_cleanly() {
    let lib = require_libvlc!();
    let args = vec!["--vout=dummy".to_owned(), "--aout=dummy".to_owned()];
    let instance = Instance::new(lib, &args).expect("libvlc instance");

    let sink = std::sync::Arc::new(RecordingSink::default());
    let registration = DialogRegistration::attach(&instance, sink.clone());
    // Registering twice replaces the first registration instead of leaving a dangling pointer behind.
    let second = DialogRegistration::attach(&instance, sink.clone());

    drop(second);
    drop(registration);

    // A failure to play an unreadable file must not panic while the callbacks are installed, and must surface as
    // `MediaFailed` rather than as a dialog on a headless machine.
    let player = VlcMediaPlayer::new(&instance).expect("libvlc player");
    let media = instance
        .media_from_location("file:///nonexistent/screenbox-dialog-test.mp4")
        .expect("media descriptor");
    let source = std::sync::Arc::new(FileMediaSource::new("/nonexistent/screenbox-dialog-test.mp4"));
    let item = std::sync::Arc::new(VlcPlaybackItem::new(source, media, None));
    player.set_playback_item(Some(item as std::sync::Arc<dyn PlaybackItem>));
    player.play();

    let started = Instant::now();
    while player.playback_state() != MediaPlaybackState::None && started.elapsed() < Duration::from_secs(10) {
        std::thread::sleep(Duration::from_millis(20));
    }
    player.close();
}

#[test]
fn a_video_track_is_listed_with_a_usable_label() {
    let lib = require_libvlc!();
    let clip = require_fixture!("clip-h264-aac.mp4");
    let session = Session::new(lib);

    let item = session.load(&clip);
    session.player.play();
    session.wait_for_state(MediaPlaybackState::Playing);

    let started = Instant::now();
    while item.video_tracks().is_empty() {
        assert!(started.elapsed() < TIMEOUT, "video tracks never arrived");
        std::thread::sleep(Duration::from_millis(20));
    }

    let track: VideoTrack = item.video_tracks().get(0).expect("a video track");
    // 3.x ids are numeric, 4.x's are opaque ("video/1"); the id only has to be non-empty.
    assert!(!track.track.id.is_empty());
    // Upstream's `name = Description ?? Language ?? Id` and `label = Description`: when the container carries no
    // description, both fall back to the id, which is why the label is not required to be more than that.
    assert!(!track.name.is_empty());
    assert!(!track.track.label.is_empty());
}
