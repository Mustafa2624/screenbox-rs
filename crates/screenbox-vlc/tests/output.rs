//! Integration tests for the video output bridges, audio integration and lifecycle leaks.
//!
//! Every test skips when no libvlc runtime can be loaded, and enabling the `libvlc-tests` feature turns that
//! skip into a failure (same convention as `tests/player.rs`). Run with `--test-threads=1`; parallel libvlc
//! instances in one process have crashed.
//!
//! ```text
//! SCREENBOX_LIBVLC_DIR=$HOME/.local/share/screenbox-rs/dev/vlc3/root/usr/lib \
//!     cargo test -p screenbox-vlc --features libvlc-tests --test output -- --test-threads=1
//! SCREENBOX_LIBVLC_DIR=$HOME/.local/share/cone-player/usr/lib \
//!     cargo test -p screenbox-vlc --features libvlc-tests --test output -- --test-threads=1
//! ```
//!
//! The vmem tests negotiate `BGRA` (packed 32-bit pixels) and inspect the bytes memory. libvlc offers the
//! decoder's aligned storage size (for example 320x258 for a 320x240 H.264 clip), so the tests check the buffer
//! geometry against the visible size reported by the player rather than assuming they are equal. The solid-red
//! test verifies the channel order (`B, G, R, X` on little-endian, matching `wgpu::TextureFormat::Bgra8Unorm`).
//! The xwindow test needs an X11 `DISPLAY` and skips when no X server is reachable.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use screenbox_core::enums::MediaPlaybackState;
use screenbox_core::media_source::FileMediaSource;
use screenbox_core::playback::{MediaPlayer, PlaybackItem};
use screenbox_core::time::TimeSpan;
use screenbox_vlc::handle::Instance;
use screenbox_vlc::loader;
use screenbox_vlc::output::{VmemFormat, VmemOutput, XWindowError, XWindowOutput};
use screenbox_vlc::player::{VlcMediaPlayer, VlcPlaybackItem};
use screenbox_vlc::services::{AudioDeviceWatcher, output_device, output_devices, set_output_device};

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

macro_rules! require_fixture {
    ($name:expr) => {
        match fixture($name) {
            Some(path) => path,
            None => return,
        }
    };
}

/// A unique temporary directory removed when dropped.
struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(tag: &str) -> Option<Self> {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_nanos();
        let path =
            std::env::temp_dir().join(format!("screenbox-output-{tag}-{}-{nanos}", std::process::id()));
        std::fs::create_dir_all(&path).ok()?;
        Some(Self { path })
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

/// A player with vmem attached, configured with no native video output.
struct VmemSession {
    instance: Arc<Instance>,
    player: Arc<VlcMediaPlayer>,
    output: VmemOutput,
}

impl VmemSession {
    fn new(lib: &'static loader::Libvlc) -> Self {
        let args = vec![
            "--no-video-title-show".to_owned(),
            "--no-osd".to_owned(),
            "--aout=dummy".to_owned(),
        ];
        let instance = Instance::new(lib, &args).expect("libvlc instance");
        let player = VlcMediaPlayer::new(&instance).expect("libvlc player");
        let output = VmemOutput::attach(player.handle()).expect("attach vmem output");
        Self {
            instance,
            player,
            output,
        }
    }

    fn load(&self, path: &Path) -> Arc<VlcPlaybackItem> {
        let media = self.instance.media_from_path(path).expect("media descriptor");
        let source = Arc::new(FileMediaSource::new(path.display().to_string()));
        let item = Arc::new(VlcPlaybackItem::new(source, media, None));
        self.player
            .set_playback_item(Some(Arc::clone(&item) as Arc<dyn PlaybackItem>));
        item
    }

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

    fn wait_for_visible_size(&self, width: u32, height: u32) {
        let started = Instant::now();
        while (
            self.player.natural_video_width(),
            self.player.natural_video_height(),
        ) != (width, height)
        {
            assert!(
                started.elapsed() < TIMEOUT,
                "timed out waiting for visible video size {width}x{height}; got {}x{}",
                self.player.natural_video_width(),
                self.player.natural_video_height()
            );
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn wait_for_frame(&self) -> FrameProbe {
        let started = Instant::now();
        loop {
            if let Some(probe) = self.output.with_latest_frame(probe_frame) {
                return probe;
            }
            assert!(
                started.elapsed() < TIMEOUT,
                "timed out waiting for a vmem frame; stats: {:?}",
                self.output.stats()
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// Waits until a frame newer than `sequence` has been consumed.
    fn wait_for_frame_after(&self, sequence: u64) -> FrameProbe {
        let started = Instant::now();
        loop {
            if self.output.latest_sequence() > sequence
                && let Some(probe) = self.output.with_latest_frame(probe_frame)
            {
                return probe;
            }
            assert!(
                started.elapsed() < TIMEOUT,
                "timed out waiting for a frame after sequence {sequence}; stats: {:?}",
                self.output.stats()
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

impl Drop for VmemSession {
    fn drop(&mut self) {
        self.player.close();
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct FrameProbe {
    format: VmemFormat,
    length: usize,
    first_pixel: [u8; 4],
    center_pixel: [u8; 4],
    nonzero_bytes: bool,
}

fn probe_frame(data: &[u8], format: VmemFormat) -> FrameProbe {
    let mut first_pixel = [0u8; 4];
    let mut center_pixel = [0u8; 4];
    if data.len() >= 4 {
        first_pixel.copy_from_slice(&data[..4]);
    }
    let center_offset =
        (format.lines as usize / 2) * (format.pitch as usize) + (format.width as usize / 2) * 4;
    if data.len() >= center_offset + 4 {
        center_pixel.copy_from_slice(&data[center_offset..center_offset + 4]);
    }
    FrameProbe {
        format,
        length: data.len(),
        first_pixel,
        center_pixel,
        nonzero_bytes: data.iter().any(|byte| *byte != 0),
    }
}

#[test]
fn vmem_bridge_produces_bgra_frames_and_supports_snapshot_seek_and_pause() {
    let lib = require_libvlc!();
    let clip = require_fixture!("clip-h264-aac.mp4");
    let session = VmemSession::new(lib);
    let item = session.load(&clip);
    session.player.play();
    session.wait_for_state(MediaPlaybackState::Playing);
    session.wait_for_visible_size(320, 240);

    let probe = session.wait_for_frame();
    // libvlc may offer an aligned buffer larger than the visible 320x240 picture.
    assert!(
        probe.format.width >= 320,
        "buffer narrower than visible video: {probe:?}"
    );
    assert!(
        probe.format.height >= 240,
        "buffer shorter than visible video: {probe:?}"
    );
    assert_eq!(probe.format.width, probe.format.pitch / 4);
    assert_eq!(probe.format.height, probe.format.lines);
    assert_eq!(probe.format.pitch, probe.format.width * 4);
    assert_eq!(probe.format.lines, probe.format.height);
    assert_eq!(probe.format.chroma, *b"BGRA");
    assert!(probe.format.is_bgra());
    assert_eq!(probe.format.byte_len(), probe.length);
    assert!(
        probe.format.byte_len() >= 320 * 240 * 4,
        "buffer cannot hold the visible picture"
    );
    assert!(probe.nonzero_bytes, "decoded frame must not be all zero bytes");
    assert_eq!(session.output.format(), Some(probe.format));
    assert!(session.output.latest_sequence() > 0);

    let stats = session.output.stats();
    assert!(stats.frames_locked > 0);
    assert!(stats.frames_unlocked > 0);
    assert!(stats.frames_displayed > 0);
    assert!(stats.frames_presented > 0);
    assert_eq!(session.output.slot_count(), 3);
    assert!(session.output.format_generation() >= 1);

    // Snapshot through libvlc while the vmem output is active.
    let snap_dir = TempDir::new("snapshot").expect("temp dir");
    let folder = snap_dir.path().to_string_lossy().into_owned();
    assert!(
        session.player.try_take_snapshot(&folder, 320, 240),
        "libvlc agreed to take a snapshot from the vmem picture"
    );
    let snapshot = wait_for_png(snap_dir.path());
    let bytes = std::fs::read(&snapshot).expect("read snapshot");
    assert!(
        bytes.starts_with(b"\x89PNG\r\n\x1a\n"),
        "snapshot {snapshot:?} is not a PNG"
    );

    // Seek: position and decoded frame sequence both move forward.
    let before_seek = session.output.latest_sequence();
    session.player.set_position(TimeSpan::from_secs(6));
    let started = Instant::now();
    while session.player.position() < TimeSpan::from_secs(5) {
        assert!(
            started.elapsed() < TIMEOUT,
            "position never reached the seek target; it is {:?}",
            session.player.position()
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    let after_seek = session.wait_for_frame_after(before_seek);
    assert_eq!(after_seek.format, probe.format);

    // Pause: the playback state holds and the bridge keeps its negotiated format. libvlc refreshes the held
    // paused picture periodically (VOUT_REDISPLAY_DELAY in its video output), so the lock/display counters may
    // keep increasing with identical pixels while paused; only the state and format are asserted here.
    session.player.pause();
    session.wait_for_state(MediaPlaybackState::Paused);
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(session.player.playback_state(), MediaPlaybackState::Paused);
    assert_eq!(session.output.format(), Some(probe.format));

    session.player.set_playback_item(None);
    item.dispose();
}

fn wait_for_png(folder: &Path) -> PathBuf {
    let started = Instant::now();
    loop {
        if let Ok(entries) = std::fs::read_dir(folder) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().is_some_and(|ext| ext == "png")
                    && path.metadata().is_ok_and(|m| m.len() > 0)
                {
                    return path;
                }
            }
        }
        assert!(
            started.elapsed() < TIMEOUT,
            "timed out waiting for a snapshot PNG in {}",
            folder.display()
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn vmem_bgra_bytes_are_verified_with_a_solid_red_clip() {
    let lib = require_libvlc!();
    let Some(temp) = TempDir::new("red") else {
        return;
    };
    let clip = temp.path().join("solid-red.mp4");
    let generated = Command::new("ffmpeg")
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "color=c=red:s=64x64:r=10:d=3",
            "-c:v",
            "libx264",
            "-preset",
            "ultrafast",
            "-pix_fmt",
            "yuv420p",
            "-g",
            "10",
        ])
        .arg(&clip)
        .output();
    let Ok(output) = generated else {
        eprintln!("skipping solid-red channel-order test: ffmpeg not available");
        return;
    };
    if !output.status.success() {
        eprintln!(
            "skipping solid-red channel-order test: ffmpeg failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        return;
    }

    let session = VmemSession::new(lib);
    let item = session.load(&clip);
    session.player.play();
    session.wait_for_state(MediaPlaybackState::Playing);
    session.wait_for_visible_size(64, 64);
    let probe = session.wait_for_frame();
    assert!(
        probe.format.width >= 64,
        "buffer narrower than visible video: {probe:?}"
    );
    assert!(
        probe.format.height >= 64,
        "buffer shorter than visible video: {probe:?}"
    );
    assert_eq!(probe.format.pitch, probe.format.width * 4);
    assert_eq!(probe.format.lines, probe.format.height);
    assert_eq!(probe.format.chroma, *b"BGRA");
    assert!(probe.format.is_bgra());
    assert_eq!(probe.format.byte_len(), probe.length);

    // On little-endian Linux BGRA stores B, G, R, X per texel. A solid red frame must therefore have a large
    // third byte and near-zero blue/green; this is exactly wgpu's Bgra8Unorm layout. The probe samples the
    // center of the buffer, which lies inside the visible picture even when libvlc pads the buffer.
    let pixel = probe.center_pixel;
    assert!(
        pixel[2] >= 160 && pixel[0] <= 90 && pixel[1] <= 90,
        "BGRA red frame center pixel is not BGRA-ordered: {pixel:?}"
    );
    session.player.set_playback_item(None);
    item.dispose();
}

#[test]
fn audio_selection_volume_boost_and_default_device_watch() {
    let lib = require_libvlc!();
    let clip = require_fixture!("clip-h264-aac.mp4");
    let args = vec![
        "--no-video-title-show".to_owned(),
        "--no-osd".to_owned(),
        "--vout=dummy".to_owned(),
    ];
    let instance = Instance::new(lib, &args).expect("libvlc instance");
    let player = VlcMediaPlayer::new(&instance).expect("libvlc player");
    let media = instance.media_from_path(&clip).expect("media descriptor");
    let source = Arc::new(FileMediaSource::new(clip.display().to_string()));
    let item = Arc::new(VlcPlaybackItem::new(source, media, None));
    player.set_playback_item(Some(Arc::clone(&item) as Arc<dyn PlaybackItem>));
    player.play();

    let started = Instant::now();
    while player.playback_state() != MediaPlaybackState::Playing {
        assert!(started.elapsed() < TIMEOUT, "timed out waiting for playback");
        std::thread::sleep(Duration::from_millis(10));
    }
    // Give the audio output a moment to initialise its device.
    std::thread::sleep(Duration::from_millis(300));

    let handle = player.handle();
    // The public AudioDevice getter mirrors upstream's unimplemented getter and stays null.
    assert_eq!(player.audio_device(), None);
    let devices = output_devices(handle);
    assert!(
        !devices.is_empty(),
        "libvlc should enumerate at least one output device"
    );

    let mut watcher = AudioDeviceWatcher::new(handle);
    assert!(
        watcher.poll(handle).is_none(),
        "polling twice with no change must report no delta"
    );

    let current = output_device(handle);
    let alternative = devices
        .iter()
        .find(|device| current.as_ref().is_none_or(|cur| cur.id() != device.id()));
    if let Some(device) = alternative {
        player.set_audio_device(Some(device.clone()));
        let selected = output_device(handle);
        if let Some(selected) = &selected {
            assert_eq!(selected.id(), device.id());
        } else {
            eprintln!("note: runtime does not report a current audio device after selection");
        }
        let delta = watcher.poll(handle);
        if let Some(delta) = delta {
            assert!(delta.current_device_changed());
            assert_eq!(
                delta.current().current().map(|device| device.id()),
                selected.as_ref().map(|device| device.id())
            );
        }
        // `None` re-selects the current device and leaves the selection unchanged.
        player.set_audio_device(None);
        assert_eq!(
            output_device(handle).map(|device| device.id().to_owned()),
            selected.map(|device| device.id().to_owned())
        );
        assert!(watcher.poll(handle).is_none());
    } else {
        eprintln!("note: only one audio output device is enumerated; selection change skipped");
    }
    // The service helper follows the same rule and never panics without a device.
    set_output_device(handle, None);

    // Volume boost: MaxVolume 200% maps to libvlc gain 2.0 when the runtime has a working audio output. The
    // 3.x dummy audio output reports gain 0 / ignores setters; note it instead of failing.
    let gain_before = player.volume();
    if gain_before > 0.0 {
        player.set_volume(2.0);
        let started = Instant::now();
        while (player.volume() - 2.0).abs() > 0.02 {
            assert!(
                started.elapsed() < TIMEOUT,
                "volume boost did not reach 2.0; it is {}",
                player.volume()
            );
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!((player.volume() - 2.0).abs() <= 0.02);

        player.set_volume(0.5);
        let started = Instant::now();
        while (player.volume() - 0.5).abs() > 0.02 {
            assert!(
                started.elapsed() < TIMEOUT,
                "volume did not reach 0.5; it is {}",
                player.volume()
            );
            std::thread::sleep(Duration::from_millis(10));
        }

        player.set_is_muted(true);
        assert!(player.is_muted());
        player.set_is_muted(false);
        assert!(!player.is_muted());
    } else {
        eprintln!(
            "note: audio output reports gain {gain_before}; volume boost reached 200% mapping is covered by the unit test"
        );
    }

    player.set_playback_item(None);
    item.dispose();
    player.close();
}

fn open_fd_count() -> Option<usize> {
    std::fs::read_dir("/proc/self/fd")
        .ok()
        .map(|entries| entries.flatten().count())
}

fn rss_bytes() -> Option<u64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    for line in status.lines() {
        if let Some(rest) = line.strip_prefix("VmRSS:") {
            let kb: u64 = rest.split_whitespace().next()?.parse().ok()?;
            return Some(kb * 1024);
        }
    }
    None
}

fn run_cycle(instance: &Arc<Instance>, clip: &Path) {
    let player = VlcMediaPlayer::new(instance).expect("libvlc player");
    let output = VmemOutput::attach(player.handle()).expect("attach vmem output");
    let media = instance.media_from_path(clip).expect("media descriptor");
    let source = Arc::new(FileMediaSource::new(clip.display().to_string()));
    let item = Arc::new(VlcPlaybackItem::new(source, media, None));
    player.set_playback_item(Some(Arc::clone(&item) as Arc<dyn PlaybackItem>));
    player.play();
    let started = Instant::now();
    loop {
        if output
            .with_latest_frame(|data, _| data.iter().any(|byte| *byte != 0))
            .unwrap_or(false)
        {
            break;
        }
        assert!(
            started.elapsed() < TIMEOUT,
            "cycle did not produce a vmem frame; stats: {:?}",
            output.stats()
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    player.close();
    drop(output);
    item.dispose();
    drop(player);
}

#[test]
fn hundred_open_close_cycles_do_not_leak_descriptors_or_memory() {
    let lib = require_libvlc!();
    let clip = require_fixture!("clip-h264-aac.mp4");
    let args = vec![
        "--no-video-title-show".to_owned(),
        "--no-osd".to_owned(),
        "--aout=dummy".to_owned(),
    ];
    let instance = Instance::new(lib, &args).expect("libvlc instance");

    // Warm up libvlc's decoder/vout thread pools before taking the baseline.
    for _ in 0..5 {
        run_cycle(&instance, &clip);
    }
    let fds_before = open_fd_count();
    let rss_before = rss_bytes();

    for _ in 0..100 {
        run_cycle(&instance, &clip);
    }
    // Give worker threads time to finish teardown before measuring.
    std::thread::sleep(Duration::from_millis(500));

    let fds_after = open_fd_count();
    let rss_after = rss_bytes();
    eprintln!(
        "open/close cycles: 105 (5 warm-up + 100 measured); fds {fds_before:?} -> {fds_after:?}; rss {rss_before:?} -> {rss_after:?}"
    );

    if let (Some(before), Some(after)) = (fds_before, fds_after) {
        assert!(
            after <= before + 8,
            "file descriptor leak across 100 cycles: {before} -> {after}"
        );
    }
    if let (Some(before), Some(after)) = (rss_before, rss_after) {
        let growth = after.saturating_sub(before);
        assert!(
            growth < 64 * 1024 * 1024,
            "RSS grew by {growth} bytes across 100 cycles ({before} -> {after})"
        );
    }
}

#[test]
fn xwindow_bridge_attaches_to_an_x11_window_and_detaches() {
    let lib = require_libvlc!();
    let clip = require_fixture!("clip-h264-aac.mp4");
    if std::env::var_os("DISPLAY").is_none() {
        eprintln!("skipping xwindow test: DISPLAY is not set");
        return;
    }
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::{ConnectionExt, CreateWindowAux, WindowClass};
    use x11rb::rust_connection::RustConnection;

    let Ok((connection, screen_num)) = RustConnection::connect(None) else {
        eprintln!("skipping xwindow test: cannot connect to X11 DISPLAY");
        return;
    };
    let screen = &connection.setup().roots[screen_num];
    let window = connection.generate_id().expect("X11 window id");
    let aux = CreateWindowAux::new().background_pixel(screen.black_pixel);
    connection
        .create_window(
            screen.root_depth,
            window,
            screen.root,
            0,
            0,
            320,
            240,
            0,
            WindowClass::INPUT_OUTPUT,
            0,
            &aux,
        )
        .expect("create X11 window");
    connection.map_window(window).expect("map X11 window");
    connection.flush().expect("flush X11 connection");

    let instance = Instance::new(
        lib,
        &[
            "--no-video-title-show".to_owned(),
            "--no-osd".to_owned(),
            "--aout=dummy".to_owned(),
        ],
    )
    .expect("libvlc instance");
    let player = VlcMediaPlayer::new(&instance).expect("libvlc player");

    assert_eq!(
        XWindowOutput::attach(player.handle(), 0),
        Err(XWindowError::InvalidDrawable)
    );
    let output = XWindowOutput::attach(player.handle(), window).expect("attach xwindow");
    assert_eq!(output.drawable(), window);
    assert_eq!(player.handle().xwindow(), window);
    assert_eq!(
        XWindowOutput::current(player.handle()).map(XWindowOutput::drawable),
        Some(window)
    );

    let media = instance.media_from_path(&clip).expect("media descriptor");
    let source = Arc::new(FileMediaSource::new(clip.display().to_string()));
    let item = Arc::new(VlcPlaybackItem::new(source, media, None));
    player.set_playback_item(Some(Arc::clone(&item) as Arc<dyn PlaybackItem>));
    player.play();
    let started = Instant::now();
    while player.playback_state() != MediaPlaybackState::Playing {
        assert!(started.elapsed() < TIMEOUT, "timed out waiting for playback");
        std::thread::sleep(Duration::from_millis(10));
    }
    // Give libvlc's XCB video output time to attach to the window.
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(player.playback_state(), MediaPlaybackState::Playing);
    assert_eq!(player.handle().xwindow(), window);

    player.set_playback_item(None);
    output.detach(player.handle());
    assert_eq!(player.handle().xwindow(), 0);
    assert!(XWindowOutput::current(player.handle()).is_none());
    item.dispose();
    player.close();

    connection.destroy_window(window).expect("destroy X11 window");
    connection.flush().expect("flush X11 connection");
}
