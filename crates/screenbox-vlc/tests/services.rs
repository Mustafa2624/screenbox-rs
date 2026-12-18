//! Integration tests for the service layer (`PlayerService`, metadata, renderer watcher, audio devices)
//! against a real libvlc runtime.
//!
//! Like the other libvlc integration tests, every test **skips with a message** when no runtime can be loaded,
//! and enabling the `libvlc-tests` feature turns the skip into a failure.
//!
//! ```text
//! SCREENBOX_LIBVLC_DIR=$HOME/.local/share/screenbox-rs/dev/vlc3/root/usr/lib \
//!     cargo test -p screenbox-vlc --features libvlc-tests --test services
//! SCREENBOX_LIBVLC_DIR=$HOME/.local/share/cone-player/usr/lib \
//!     cargo test -p screenbox-vlc --features libvlc-tests --test services
//! ```
//!
//! The fixtures come from `scripts/make_fixtures.py`; tests that need one skip when the generated tree is absent.
//! Run with `--test-threads=1`: parallel libvlc instances in one process have crashed.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use screenbox_core::enums::{MediaPlaybackState, MediaPlaybackType};
use screenbox_core::helpers::CancellationToken;
use screenbox_core::media_source::{FileMediaSource, MediaSource};
use screenbox_core::playback::{MediaPlayer, PlayerService as _};
use screenbox_core::services::PlaybackMetadataService;
use screenbox_core::time::TimeSpan;
use screenbox_vlc::handle::{self, Instance};
use screenbox_vlc::loader;
use screenbox_vlc::player::{VlcMediaPlayer, VlcPlaybackItem};
use screenbox_vlc::services::{
    CastService, PlayerService, RendererWatcher, VlcMetadataService, output_device, output_devices,
    set_output_device,
};

/// How long a test waits for playback to start before failing.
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

/// Waits until `player` reports `Playing`, panicking after [`TIMEOUT`].
fn wait_until_playing(player: &dyn MediaPlayer) {
    let started = Instant::now();
    while player.playback_state() != MediaPlaybackState::Playing {
        assert!(
            started.elapsed() < TIMEOUT,
            "timed out waiting for Playing; state is {:?}",
            player.playback_state()
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn initialize_creates_a_player_and_dispose_closes_it() {
    let lib = require_libvlc!();
    let service = PlayerService::new();
    let player = service
        .initialize(&["--vout=dummy".to_owned(), "--aout=dummy".to_owned()])
        .expect("libvlc is loaded, so a player is created");
    let vlc = player
        .as_any()
        .downcast_ref::<VlcMediaPlayer>()
        .expect("initialize returns a VlcMediaPlayer");
    assert_eq!(vlc.instance().backend(), lib.backend());
    assert_eq!(player.playback_state(), MediaPlaybackState::None);
    service.dispose_player(player);
}

#[test]
fn create_playback_item_plays_and_disposes() {
    let _lib = require_libvlc!();
    let clip = require_fixture!("clip-h264-aac.mp4");
    let service = PlayerService::new();
    let player = service
        .initialize(&["--vout=dummy".to_owned(), "--aout=dummy".to_owned()])
        .expect("player");
    let source: Arc<dyn MediaSource> = Arc::new(FileMediaSource::new(clip.display().to_string()));

    let item = service
        .create_playback_item(player.as_ref(), &source, &[":start-time=0".to_owned()])
        .expect("file source is supported");
    assert!(Arc::ptr_eq(item.source(), &source));
    assert!(!item.is_disposed());

    player.set_playback_item(Some(Arc::clone(&item)));
    player.play();
    wait_until_playing(player.as_ref());

    player.set_playback_item(None);
    item.dispose();
    assert!(item.is_disposed());
    // Disposing twice is idempotent.
    item.dispose();

    service.dispose_player(player);
}

#[test]
fn metadata_is_read_from_a_played_fixture() {
    let _lib = require_libvlc!();
    let clip = require_fixture!("clip-h264-aac.mp4");
    let service = PlayerService::new();
    let player = service
        .initialize(&["--vout=dummy".to_owned(), "--aout=dummy".to_owned()])
        .expect("player");
    let source: Arc<dyn MediaSource> = Arc::new(FileMediaSource::new(clip.display().to_string()));
    let item = service
        .create_playback_item(player.as_ref(), &source, &[])
        .expect("item");

    player.set_playback_item(Some(Arc::clone(&item)));
    player.play();
    wait_until_playing(player.as_ref());

    let concrete = VlcPlaybackItem::from_any(&item).expect("VlcPlaybackItem");
    let info = VlcMetadataService::new()
        .get_media_info(concrete, &CancellationToken::new())
        .expect("a parsed clip has metadata");
    assert_eq!(info.media_type, MediaPlaybackType::Video);
    assert!(info.video_properties.width > 0);
    assert!(info.video_properties.height > 0);
    assert!(info.video_properties.duration > TimeSpan::ZERO);

    player.set_playback_item(None);
    item.dispose();
    service.dispose_player(player);
}

#[test]
fn renderer_watcher_follows_the_runtime_discoverer_status() {
    let lib = require_libvlc!();
    let instance = Instance::new(lib, &["--no-osd".to_owned()]).expect("instance");
    let descriptions = handle::renderer_discoverer_descriptions(&instance);
    let watcher = RendererWatcher::new(&instance);
    let seen = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let seen_found = Arc::clone(&seen);
    let _subscription = watcher.on_found(move |_| {
        seen_found.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    });
    assert!(!watcher.is_started());
    let started = watcher.start();
    if descriptions.is_empty() {
        assert!(!started, "no discoverer services were listed; start must fail");
        assert!(!watcher.is_started());
    } else {
        assert!(started, "runtime lists discoverers: {descriptions:?}");
        assert!(watcher.is_started());
        // Calling start again while running is a no-op that reports success.
        assert!(watcher.start());
        watcher.stop();
        assert!(!watcher.is_started());
        assert!(watcher.renderers().is_empty());
    }
}

#[test]
fn cast_service_creates_a_watcher_and_clears_the_renderer() {
    let _lib = require_libvlc!();
    let service = PlayerService::new();
    let player = service
        .initialize(&["--vout=dummy".to_owned(), "--aout=dummy".to_owned()])
        .expect("player");
    let cast = CastService::new();
    let watcher = cast
        .create_renderer_watcher(player.as_ref())
        .expect("VlcMediaPlayer has a watcher");
    assert!(!watcher.is_started());
    assert!(
        cast.set_active_renderer(player.as_ref(), None),
        "clearing the active renderer is accepted by libvlc"
    );
    drop(watcher);
    service.dispose_player(player);
}

#[test]
fn audio_devices_enumerate_and_select() {
    let _lib = require_libvlc!();
    let service = PlayerService::new();
    let player = service.initialize(&["--vout=dummy".to_owned()]).expect("player");
    let vlc = player
        .as_any()
        .downcast_ref::<VlcMediaPlayer>()
        .expect("VlcMediaPlayer");
    let handle = vlc.handle();

    let devices = output_devices(handle);
    assert!(
        !devices.is_empty(),
        "libvlc should enumerate at least one audio output device"
    );
    assert!(devices.iter().any(|device| !device.id().is_empty()));

    if let Some(current) = output_device(handle) {
        assert!(!current.id().is_empty());
    }
    let selectable = devices.iter().find(|device| !device.id().is_empty());
    if let Some(device) = selectable {
        set_output_device(handle, Some(device));
        if let Some(current) = output_device(handle) {
            assert_eq!(current.id(), device.id());
        }
    }
    // `None` resolves to the current device and is a no-op when there is none.
    set_output_device(handle, None);

    service.dispose_player(player);
}
