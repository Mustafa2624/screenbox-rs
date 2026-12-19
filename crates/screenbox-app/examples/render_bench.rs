//! Render benchmark and screenshot harness for the two libvlc video output bridges.
//!
//! * `--bridge vmem` (default) opens a `Screenbox` eframe/wgpu window, attaches [`VmemOutput`] to the
//!   [`VlcMediaPlayer`], uploads every new frame to a [`VideoTexture`] and paints it with [`VideoSurface`].
//!   It prints frame, copy, dropped-frame, RSS and CPU measurements as one JSON line followed by an
//!   `SBX_E2E bench` marker.
//! * `--bridge xwindow` creates an X11 window with `x11rb`, embeds libvlc's native video output into it with
//!   `libvlc_media_player_set_xwindow` and measures the same process resources. It is the fallback/baseline
//!   for X11-only sessions and cannot composite fit/rotation/crop inside the UI.
//!
//! Example:
//!
//! ```text
//! SCREENBOX_LIBVLC_DIR=... cargo run --release -p screenbox-app --example render_bench -- \
//!     --bridge vmem --media tests/fixtures/media/hd/clip-1080p60.mp4 --seconds 8 \
//!     --size 1280x720 --label 1080p60-vmem
//! ```
//!
//! `--x11-display :7` re-executes the example once with `DISPLAY=:7` and `WINIT_UNIX_BACKEND=x11` (winit reads
//! `DISPLAY` before the event loop starts).

use std::error::Error;
use std::fs;
use std::io;
use std::path::PathBuf;
use std::process::Command;
use std::sync::Arc;
use std::time::{Duration, Instant};

use eframe::egui;
use screenbox_core::media_source::{FileMediaSource, MediaSource};
use screenbox_core::playback::{MediaPlayer, PlaybackItem, PlayerService as _};
use screenbox_core::time::TimeSpan;
use screenbox_ui::video::{VideoCrop, VideoFit, VideoPixelFormat, VideoRotation, VideoSurface, VideoTexture};
use screenbox_vlc::output::{VmemOutput, XWindowOutput};
use screenbox_vlc::player::VlcMediaPlayer;
use screenbox_vlc::services::PlayerService;

const ELEMENTARY_TICKS_PER_SECOND: f64 = 100.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Bridge {
    Vmem,
    Xwindow,
}

impl Bridge {
    fn as_str(self) -> &'static str {
        match self {
            Self::Vmem => "vmem",
            Self::Xwindow => "xwindow",
        }
    }
}

#[derive(Debug, Clone)]
struct Config {
    bridge: Bridge,
    media: PathBuf,
    seconds: f64,
    size: (u32, u32),
    fit: VideoFit,
    rotation: VideoRotation,
    crop: VideoCrop,
    seek_ms: Option<u64>,
    pause_at: Option<f64>,
    resize_at: Option<(f64, u32, u32)>,
    fullscreen_at: Option<f64>,
    x11_display: Option<String>,
    label: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            bridge: Bridge::Vmem,
            media: PathBuf::new(),
            seconds: 5.0,
            size: (1280, 720),
            fit: VideoFit::Contain,
            rotation: VideoRotation::None,
            crop: VideoCrop::FULL,
            seek_ms: None,
            pause_at: None,
            resize_at: None,
            fullscreen_at: None,
            x11_display: None,
            label: "bench".to_owned(),
        }
    }
}

fn parse_size(value: &str) -> Result<(u32, u32), String> {
    let (width, height) = value
        .split_once('x')
        .or_else(|| value.split_once('X'))
        .ok_or_else(|| format!("invalid size {value:?}; expected WxH"))?;
    let width: u32 = width
        .parse()
        .map_err(|_| format!("invalid width in size {value:?}"))?;
    let height: u32 = height
        .parse()
        .map_err(|_| format!("invalid height in size {value:?}"))?;
    if width == 0 || height == 0 {
        return Err(format!("size {value:?} must be non-zero"));
    }
    Ok((width, height))
}

fn parse_crop(value: &str) -> Result<VideoCrop, String> {
    let parts: Vec<&str> = value.split(',').collect();
    if parts.len() != 4 {
        return Err(format!("invalid crop {value:?}; expected x,y,width,height"));
    }
    let mut numbers = [0.0f32; 4];
    for (slot, part) in numbers.iter_mut().zip(parts) {
        *slot = part
            .trim()
            .parse()
            .map_err(|_| format!("invalid number in crop {value:?}"))?;
    }
    Ok(VideoCrop::new(numbers[0], numbers[1], numbers[2], numbers[3]))
}

fn parse_resize(value: &str) -> Result<(f64, u32, u32), String> {
    let (at, size) = value
        .split_once(':')
        .ok_or_else(|| format!("invalid resize {value:?}; expected SEC:WxH"))?;
    let at: f64 = at
        .parse()
        .map_err(|_| format!("invalid time in resize {value:?}"))?;
    let size = parse_size(size)?;
    Ok((at, size.0, size.1))
}

fn parse_rotation(value: &str) -> Result<VideoRotation, String> {
    match value {
        "0" | "none" => Ok(VideoRotation::None),
        "90" | "cw90" => Ok(VideoRotation::Clockwise90),
        "180" => Ok(VideoRotation::Clockwise180),
        "270" | "cw270" => Ok(VideoRotation::Clockwise270),
        _ => Err(format!("invalid rotation {value:?}; expected 0, 90, 180 or 270")),
    }
}

fn parse_fit(value: &str) -> Result<VideoFit, String> {
    match value {
        "contain" => Ok(VideoFit::Contain),
        "cover" => Ok(VideoFit::Cover),
        "stretch" => Ok(VideoFit::Stretch),
        _ => Err(format!(
            "invalid fit {value:?}; expected contain, cover or stretch"
        )),
    }
}

fn parse_args<I: IntoIterator<Item = String>>(args: I) -> Result<Option<Config>, String> {
    let mut config = Config::default();
    let mut iter = args.into_iter();
    while let Some(arg) = iter.next() {
        let (flag, inline) = match arg.split_once('=') {
            Some((flag, value)) => (flag.to_owned(), Some(value.to_owned())),
            None => (arg.clone(), None),
        };
        let mut value = || -> Result<String, String> {
            if let Some(value) = inline.clone() {
                return Ok(value);
            }
            iter.next().ok_or_else(|| format!("missing value for {flag}"))
        };
        match flag.as_str() {
            "--help" | "-h" => {
                print_usage();
                return Ok(None);
            }
            "--bridge" => {
                config.bridge = match value()?.as_str() {
                    "vmem" => Bridge::Vmem,
                    "xwindow" => Bridge::Xwindow,
                    other => return Err(format!("invalid bridge {other:?}; expected vmem or xwindow")),
                };
            }
            "--media" => config.media = PathBuf::from(value()?),
            "--seconds" => {
                config.seconds = value()?
                    .parse()
                    .map_err(|_| "invalid value for --seconds".to_owned())?;
            }
            "--size" => config.size = parse_size(&value()?)?,
            "--fit" => config.fit = parse_fit(&value()?)?,
            "--rotation" => config.rotation = parse_rotation(&value()?)?,
            "--crop" => config.crop = parse_crop(&value()?)?,
            "--seek-ms" => {
                config.seek_ms = Some(
                    value()?
                        .parse()
                        .map_err(|_| "invalid value for --seek-ms".to_owned())?,
                );
            }
            "--pause-at" => {
                config.pause_at = Some(
                    value()?
                        .parse()
                        .map_err(|_| "invalid value for --pause-at".to_owned())?,
                );
            }
            "--resize-at" => config.resize_at = Some(parse_resize(&value()?)?),
            "--fullscreen-at" => {
                config.fullscreen_at = Some(
                    value()?
                        .parse()
                        .map_err(|_| "invalid value for --fullscreen-at".to_owned())?,
                );
            }
            "--x11-display" => config.x11_display = Some(value()?),
            "--label" => config.label = value()?,
            other => return Err(format!("unknown option {other:?}\n\n{}", usage())),
        }
    }
    if config.media.as_os_str().is_empty() {
        return Err(format!("--media PATH is required\n\n{}", usage()));
    }
    if !config.seconds.is_finite() || config.seconds <= 0.0 {
        return Err("--seconds must be a positive number".to_owned());
    }
    Ok(Some(config))
}

fn usage() -> &'static str {
    "Usage: render_bench --media PATH [options]\n\
     \n\
     Options:\n\
       --bridge vmem|xwindow       output bridge (default vmem)\n\
       --seconds N                 run duration in seconds (default 5)\n\
       --size WxH                  window size (default 1280x720)\n\
       --fit contain|cover|stretch video fit mode (default contain)\n\
       --rotation 0|90|180|270     clockwise rotation (default 0)\n\
       --crop x,y,w,h              normalized source crop (default 0,0,1,1)\n\
       --seek-ms N                 seek once to N milliseconds shortly after start\n\
       --pause-at SEC              pause playback at SEC seconds\n\
       --resize-at SEC:WxH         resize the window at SEC seconds\n\
       --fullscreen-at SEC         go fullscreen at SEC seconds (vmem)\n\
       --x11-display :N            X11 display; re-executes with DISPLAY=:N\n\
       --label NAME                label included in the JSON summary"
}

fn print_usage() {
    println!("{}", usage());
}

/// Re-executes the example with `DISPLAY` and the X11 winit backend set, because winit and libvlc read
/// `DISPLAY` when they initialise and `std::env::set_var` is unavailable under `forbid(unsafe_code)`.
fn maybe_reexec_with_display(display: &str) -> Result<(), Box<dyn Error>> {
    let display_matches = std::env::var("DISPLAY").ok().as_deref() == Some(display);
    let backend_matches = std::env::var("WINIT_UNIX_BACKEND").ok().as_deref() == Some("x11");
    if display_matches && backend_matches {
        return Ok(());
    }
    if std::env::var_os("SBX_BENCH_REEXEC").is_some() {
        return Err(io::Error::other("re-exec did not apply DISPLAY/WINIT_UNIX_BACKEND").into());
    }
    let exe = std::env::current_exe()?;
    let args: Vec<String> = std::env::args().skip(1).collect();
    let status = Command::new(exe)
        .args(args)
        .env("DISPLAY", display)
        .env("WINIT_UNIX_BACKEND", "x11")
        .env("SBX_BENCH_REEXEC", "1")
        .status()?;
    std::process::exit(status.code().unwrap_or(1));
}

#[derive(Debug, Clone, Copy, Default)]
struct Resources {
    rss_bytes: u64,
    threads: u64,
}

fn read_resources() -> Resources {
    let mut resources = Resources::default();
    if let Ok(status) = fs::read_to_string("/proc/self/status") {
        for line in status.lines() {
            if let Some(rest) = line.strip_prefix("VmRSS:") {
                if let Some(kb) = rest.split_whitespace().next().and_then(|v| v.parse::<u64>().ok()) {
                    resources.rss_bytes = kb * 1024;
                }
            } else if let Some(rest) = line.strip_prefix("Threads:")
                && let Some(count) = rest.split_whitespace().next().and_then(|v| v.parse().ok())
            {
                resources.threads = count;
            }
        }
    }
    resources
}

fn process_cpu_ticks() -> Option<u64> {
    let stat = fs::read_to_string("/proc/self/stat").ok()?;
    let (_, rest) = stat.rsplit_once(')')?;
    let fields: Vec<&str> = rest.split_whitespace().collect();
    // Field 1 is pid and field 2 is the command; after `)` the first token is field 3 (state), so utime
    // (field 14) is index 11 and stime (field 15) is index 12.
    let utime: u64 = fields.get(11)?.parse().ok()?;
    let stime: u64 = fields.get(12)?.parse().ok()?;
    Some(utime + stime)
}

fn cpu_percent(start_ticks: Option<u64>, elapsed_secs: f64) -> f64 {
    let (Some(start), Some(end), true) = (start_ticks, process_cpu_ticks(), elapsed_secs > 0.0) else {
        return 0.0;
    };
    let ticks = end.saturating_sub(start);
    #[allow(clippy::cast_precision_loss)]
    let tick_delta = ticks as f64;
    tick_delta / ELEMENTARY_TICKS_PER_SECOND / elapsed_secs * 100.0
}

fn percentile(sorted: &[f64], fraction: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss
    )]
    let index = ((sorted.len() - 1) as f64 * fraction).round() as usize;
    sorted[index.min(sorted.len() - 1)]
}

fn json_escape(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => {
                use std::fmt::Write as _;
                let _ = write!(out, "\\u{:04x}", u32::from(c));
            }
            other => out.push(other),
        }
    }
    out
}

fn marker_encode(input: &str) -> String {
    input
        .replace('%', "%25")
        .replace(' ', "%20")
        .replace('=', "%3D")
        .replace('\n', "%0A")
}

struct Summary {
    bridge: &'static str,
    label: String,
    width: u32,
    height: u32,
    video_width: u32,
    video_height: u32,
    fps: f64,
    p50_ms: f64,
    p95_ms: f64,
    max_ms: f64,
    copy_p50_ms: f64,
    copy_p95_ms: f64,
    frames_presented: u64,
    frames_dropped: u64,
    ui_frames: u64,
    rss_mb: f64,
    rss_peak_mb: f64,
    cpu_percent: f64,
    threads: u64,
    position_ms: i64,
    extra: Option<String>,
}

#[allow(clippy::cast_precision_loss)]
fn emit_summary(summary: &Summary) {
    let extra = summary
        .extra
        .as_ref()
        .map_or_else(String::new, |extra| format!(",{extra}"));
    println!(
        "{{\"bridge\":\"{}\",\"label\":\"{}\",\"width\":{},\"height\":{},\"video_width\":{},\"video_height\":{},\"fps\":{:.2},\"p50_ms\":{:.3},\"p95_ms\":{:.3},\"max_ms\":{:.3},\"copy_p50_ms\":{:.3},\"copy_p95_ms\":{:.3},\"frames_presented\":{},\"frames_dropped\":{},\"ui_frames\":{},\"rss_mb\":{:.1},\"rss_peak_mb\":{:.1},\"cpu_percent\":{:.1},\"threads\":{},\"position_ms\":{}{}}}",
        summary.bridge,
        json_escape(&summary.label),
        summary.width,
        summary.height,
        summary.video_width,
        summary.video_height,
        summary.fps,
        summary.p50_ms,
        summary.p95_ms,
        summary.max_ms,
        summary.copy_p50_ms,
        summary.copy_p95_ms,
        summary.frames_presented,
        summary.frames_dropped,
        summary.ui_frames,
        summary.rss_mb,
        summary.rss_peak_mb,
        summary.cpu_percent,
        summary.threads,
        summary.position_ms,
        extra
    );
    println!(
        "SBX_E2E bench bridge={} label={} frames_presented={} frames_dropped={} ui_frames={} p50_ms={:.2} p95_ms={:.2} rss_mb={:.1} cpu_percent={:.1}",
        summary.bridge,
        marker_encode(&summary.label),
        summary.frames_presented,
        summary.frames_dropped,
        summary.ui_frames,
        summary.p50_ms,
        summary.p95_ms,
        summary.rss_mb,
        summary.cpu_percent
    );
}

struct BenchApp {
    config: Config,
    render_state: egui_wgpu::RenderState,
    service: PlayerService,
    player: Arc<dyn MediaPlayer>,
    vmem: VmemOutput,
    item: Arc<dyn PlaybackItem>,
    texture: Option<VideoTexture>,
    started: Instant,
    cpu_start_ticks: Option<u64>,
    ui_frames: u64,
    ui_ms: Vec<f64>,
    copy_ms: Vec<f64>,
    frame_intervals_ms: Vec<f64>,
    last_frame_at: Option<Instant>,
    last_sample_at: Instant,
    rss_bytes: u64,
    peak_rss_bytes: u64,
    threads: u64,
    seek_done: bool,
    pause_done: bool,
    resize_done: bool,
    fullscreen_done: bool,
    finished: bool,
}

fn playback_app_args() -> Vec<String> {
    vec!["--no-video-title-show".to_owned(), "--aout=dummy".to_owned()]
}

impl BenchApp {
    fn new(
        config: Config,
        render_state: egui_wgpu::RenderState,
    ) -> Result<Self, Box<dyn Error + Send + Sync>> {
        let service = PlayerService::new();
        let args = playback_app_args();
        let player = service
            .initialize(&args)
            .ok_or_else(|| io::Error::other("libvlc failed to initialise; check SCREENBOX_LIBVLC_DIR"))?;
        let vlc = player
            .as_any()
            .downcast_ref::<VlcMediaPlayer>()
            .ok_or_else(|| io::Error::other("player service did not return a VlcMediaPlayer"))?;
        let vmem = VmemOutput::attach(vlc.handle())?;
        let source: Arc<dyn MediaSource> = Arc::new(FileMediaSource::new(config.media.display().to_string()));
        let item = service
            .create_playback_item(player.as_ref(), &source, &[])
            .map_err(|error| {
                io::Error::other(format!("could not create a playback item for --media: {error:?}"))
            })?;
        player.set_playback_item(Some(Arc::clone(&item)));
        let started = Instant::now();
        let cpu_start_ticks = process_cpu_ticks();
        player.play();
        let resources = read_resources();
        Ok(Self {
            config,
            render_state,
            service,
            player,
            vmem,
            item,
            texture: None,
            started,
            cpu_start_ticks,
            ui_frames: 0,
            ui_ms: Vec::new(),
            copy_ms: Vec::new(),
            frame_intervals_ms: Vec::new(),
            last_frame_at: None,
            last_sample_at: Instant::now(),
            rss_bytes: resources.rss_bytes,
            peak_rss_bytes: resources.rss_bytes,
            threads: resources.threads,
            seek_done: false,
            pause_done: false,
            resize_done: false,
            fullscreen_done: false,
            finished: false,
        })
    }

    fn sample_resources(&mut self) {
        let resources = read_resources();
        self.rss_bytes = resources.rss_bytes;
        self.peak_rss_bytes = self.peak_rss_bytes.max(resources.rss_bytes);
        if resources.threads > 0 {
            self.threads = resources.threads;
        }
    }

    fn ensure_texture(&mut self) {
        let Some(format) = self.vmem.format() else {
            return;
        };
        let pixel_format =
            VideoPixelFormat::from_chroma(format.chroma).unwrap_or(VideoPixelFormat::Bgra8Unorm);
        let size = [format.width, format.height];
        let needs_recreate = self
            .texture
            .as_ref()
            .is_none_or(|texture| texture.size() != size || texture.format() != pixel_format.wgpu_format());
        if !needs_recreate {
            return;
        }
        let mut renderer = self.render_state.renderer.write();
        if let Some(mut old) = self.texture.take() {
            old.free(&mut renderer);
        }
        match VideoTexture::from_pixel_format(&self.render_state.device, pixel_format, size) {
            Ok(mut texture) => {
                let _ = texture.register(&self.render_state.device, &mut renderer, wgpu::FilterMode::Linear);
                self.texture = Some(texture);
            }
            Err(error) => {
                eprintln!("render_bench: could not create video texture {size:?}: {error}");
            }
        }
    }

    /// Maps the user's crop (normalized to the visible video) into the padded buffer coordinates libvlc
    /// offers through vmem, dropping decoder alignment padding around the visible picture.
    fn effective_crop(&self) -> VideoCrop {
        let user = self.config.crop.sanitized();
        let Some([buffer_width, buffer_height]) = self.texture.as_ref().map(VideoTexture::size) else {
            return user;
        };
        let visible_width = self.player.natural_video_width();
        let visible_height = self.player.natural_video_height();
        if visible_width == 0 || visible_height == 0 || buffer_width == 0 || buffer_height == 0 {
            return user;
        }
        #[allow(clippy::cast_precision_loss)]
        let scale_x = (visible_width as f32 / buffer_width as f32).min(1.0);
        #[allow(clippy::cast_precision_loss)]
        let scale_y = (visible_height as f32 / buffer_height as f32).min(1.0);
        VideoCrop::new(
            user.x * scale_x,
            user.y * scale_y,
            user.width * scale_x,
            user.height * scale_y,
        )
        .sanitized()
    }

    fn upload_latest_frame(&mut self) -> Option<Duration> {
        let texture = self.texture.as_ref()?;
        let queue = &self.render_state.queue;
        let started = Instant::now();
        let result = self
            .vmem
            .with_latest_frame(|data, format| texture.upload(queue, data, format.pitch));
        let elapsed = started.elapsed();
        match result {
            Some(Ok(())) => Some(elapsed),
            Some(Err(error)) => {
                eprintln!("render_bench: video upload failed: {error}");
                None
            }
            None => None,
        }
    }

    fn apply_schedule(&mut self, ctx: &egui::Context, elapsed: f64) {
        if let Some(seek_ms) = self.config.seek_ms
            && !self.seek_done
            && elapsed >= 0.5
            && self.player.playback_state() == screenbox_core::enums::MediaPlaybackState::Playing
        {
            self.seek_done = true;
            if let Ok(millis) = i64::try_from(seek_ms) {
                self.player.set_position(TimeSpan::from_millis(millis));
            }
        }
        if let Some(pause_at) = self.config.pause_at
            && !self.pause_done
            && elapsed >= pause_at
        {
            self.pause_done = true;
            self.player.pause();
        }
        if let Some((at, width, height)) = self.config.resize_at
            && !self.resize_done
            && elapsed >= at
        {
            self.resize_done = true;
            #[allow(clippy::cast_precision_loss)]
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::Vec2::new(
                width as f32,
                height as f32,
            )));
        }
        if let Some(fullscreen_at) = self.config.fullscreen_at
            && !self.fullscreen_done
            && elapsed >= fullscreen_at
        {
            self.fullscreen_done = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(true));
        }
    }

    #[allow(clippy::cast_precision_loss)]
    fn build_summary(&self, elapsed: f64) -> Summary {
        let stats = self.vmem.stats();
        let mut ui_sorted = self.ui_ms.clone();
        ui_sorted.sort_by(f64::total_cmp);
        let mut copy_sorted = self.copy_ms.clone();
        copy_sorted.sort_by(f64::total_cmp);
        let video_size = self
            .vmem
            .format()
            .map(|format| (format.width, format.height))
            .unwrap_or((0, 0));
        let fps = if elapsed > 0.0 {
            stats.frames_presented as f64 / elapsed
        } else {
            0.0
        };
        Summary {
            bridge: self.config.bridge.as_str(),
            label: self.config.label.clone(),
            width: self.config.size.0,
            height: self.config.size.1,
            video_width: video_size.0,
            video_height: video_size.1,
            fps,
            p50_ms: percentile(&ui_sorted, 0.5),
            p95_ms: percentile(&ui_sorted, 0.95),
            max_ms: ui_sorted.last().copied().unwrap_or(0.0),
            copy_p50_ms: percentile(&copy_sorted, 0.5),
            copy_p95_ms: percentile(&copy_sorted, 0.95),
            frames_presented: stats.frames_presented,
            frames_dropped: stats.frames_dropped,
            ui_frames: self.ui_frames,
            rss_mb: self.rss_bytes as f64 / (1024.0 * 1024.0),
            rss_peak_mb: self.peak_rss_bytes as f64 / (1024.0 * 1024.0),
            cpu_percent: cpu_percent(self.cpu_start_ticks, elapsed),
            threads: self.threads,
            position_ms: self.player.position().as_millis(),
            extra: Some(format!(
                "\"frame_interval_p50_ms\":{:.3}",
                percentile(&self.frame_intervals_ms, 0.5)
            )),
        }
    }

    fn finish(&mut self) {
        if self.finished {
            return;
        }
        self.finished = true;
        self.sample_resources();
        let elapsed = self.started.elapsed().as_secs_f64();
        let summary = self.build_summary(elapsed);
        emit_summary(&summary);
    }

    fn paint_video(&mut self, ui: &mut egui::Ui) {
        self.ensure_texture();
        if let Some(copy_time) = self.upload_latest_frame() {
            let now = Instant::now();
            if let Some(last) = self.last_frame_at {
                self.frame_intervals_ms
                    .push((now.saturating_duration_since(last)).as_secs_f64() * 1000.0);
            }
            self.last_frame_at = Some(now);
            self.copy_ms.push(copy_time.as_secs_f64() * 1000.0);
        }
        let crop = self.effective_crop();
        let surface = VideoSurface::new()
            .with_fit(self.config.fit)
            .with_rotation(self.config.rotation)
            .with_crop(crop);
        let texture = self
            .texture
            .as_ref()
            .and_then(|texture| texture.texture_id().map(|id| (id, texture.size())));
        surface.paint(ui.painter(), ui.max_rect(), texture);
    }
}

impl eframe::App for BenchApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let frame_started = Instant::now();
        let elapsed = self.started.elapsed().as_secs_f64();
        self.apply_schedule(ui.ctx(), elapsed);
        if self.last_sample_at.elapsed() >= Duration::from_millis(200) {
            self.sample_resources();
            self.last_sample_at = Instant::now();
        }
        self.paint_video(ui);
        self.ui_frames += 1;
        self.ui_ms.push(frame_started.elapsed().as_secs_f64() * 1000.0);
        if self.started.elapsed().as_secs_f64() >= self.config.seconds {
            self.finish();
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
        } else {
            ui.ctx().request_repaint();
        }
    }
}

impl Drop for BenchApp {
    fn drop(&mut self) {
        if !self.finished {
            self.finish();
        }
        if let Some(mut texture) = self.texture.take() {
            let mut renderer = self.render_state.renderer.write();
            texture.free(&mut renderer);
        }
        self.player.set_playback_item(None);
        self.item.dispose();
        self.player.close();
        self.service.dispose_player(Arc::clone(&self.player));
    }
}

fn run_vmem(config: Config) -> Result<(), Box<dyn Error>> {
    let size = config.size;
    #[allow(clippy::cast_precision_loss)]
    let viewport = egui::ViewportBuilder::default()
        .with_title("Screenbox")
        .with_inner_size(egui::Vec2::new(size.0 as f32, size.1 as f32))
        .with_resizable(true);
    let options = eframe::NativeOptions {
        viewport,
        renderer: eframe::Renderer::Wgpu,
        ..Default::default()
    };
    eframe::run_native(
        "Screenbox",
        options,
        Box::new(move |creation| {
            let render_state = creation
                .wgpu_render_state
                .clone()
                .ok_or_else(|| io::Error::other("eframe did not provide a wgpu render state"))?;
            let app = BenchApp::new(config, render_state)?;
            Ok(Box::new(app))
        }),
    )?;
    Ok(())
}

fn run_xwindow(config: &Config) -> Result<(), Box<dyn Error>> {
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::{
        AtomEnum, ConfigureWindowAux, ConnectionExt as _, CreateWindowAux, EventMask, PropMode, WindowClass,
    };
    use x11rb::rust_connection::RustConnection;
    use x11rb::wrapper::ConnectionExt as _;

    #[allow(clippy::cast_possible_truncation)]
    let (window_width, window_height) = (config.size.0 as u16, config.size.1 as u16);
    let (connection, screen_num) = RustConnection::connect(config.x11_display.as_deref())?;
    let screen = &connection.setup().roots[screen_num];
    let window = connection.generate_id()?;
    let aux = CreateWindowAux::new()
        .background_pixel(screen.black_pixel)
        .event_mask(EventMask::EXPOSURE | EventMask::STRUCTURE_NOTIFY);
    connection.create_window(
        screen.root_depth,
        window,
        screen.root,
        0,
        0,
        window_width,
        window_height,
        0,
        WindowClass::INPUT_OUTPUT,
        0,
        &aux,
    )?;
    connection.change_property8(
        PropMode::REPLACE,
        window,
        AtomEnum::WM_NAME,
        AtomEnum::STRING,
        b"Screenbox",
    )?;
    let net_wm_name = connection.intern_atom(false, b"_NET_WM_NAME")?.reply()?.atom;
    let utf8_string = connection.intern_atom(false, b"UTF8_STRING")?.reply()?.atom;
    connection.change_property8(PropMode::REPLACE, window, net_wm_name, utf8_string, b"Screenbox")?;
    connection.map_window(window)?;
    connection.flush()?;

    let service = PlayerService::new();
    let args = playback_app_args();
    let player = service
        .initialize(&args)
        .ok_or_else(|| io::Error::other("libvlc failed to initialise; check SCREENBOX_LIBVLC_DIR"))?;
    let vlc = player
        .as_any()
        .downcast_ref::<VlcMediaPlayer>()
        .ok_or_else(|| io::Error::other("player service did not return a VlcMediaPlayer"))?;
    let output = XWindowOutput::attach(vlc.handle(), window)?;
    let source: Arc<dyn MediaSource> = Arc::new(FileMediaSource::new(config.media.display().to_string()));
    let item = service
        .create_playback_item(player.as_ref(), &source, &[])
        .map_err(|error| {
            io::Error::other(format!("could not create a playback item for --media: {error:?}"))
        })?;
    player.set_playback_item(Some(Arc::clone(&item)));

    let started = Instant::now();
    let cpu_start_ticks = process_cpu_ticks();
    let mut resources = read_resources();
    let mut peak_rss = resources.rss_bytes;
    let mut last_sample = Instant::now();
    player.play();

    let mut seek_done = false;
    let mut pause_done = false;
    let mut resize_done = false;
    let mut fullscreen_done = false;
    let mut vout_max = 0;
    loop {
        let elapsed = started.elapsed().as_secs_f64();
        vout_max = vout_max.max(vlc.handle().has_vout());
        if let Some(seek_ms) = config.seek_ms
            && !seek_done
            && elapsed >= 0.5
            && player.playback_state() == screenbox_core::enums::MediaPlaybackState::Playing
        {
            seek_done = true;
            if let Ok(millis) = i64::try_from(seek_ms) {
                player.set_position(TimeSpan::from_millis(millis));
            }
        }
        if let Some(pause_at) = config.pause_at
            && !pause_done
            && elapsed >= pause_at
        {
            pause_done = true;
            player.pause();
        }
        if let Some((at, width, height)) = config.resize_at
            && !resize_done
            && elapsed >= at
        {
            resize_done = true;
            connection.configure_window(window, &ConfigureWindowAux::new().width(width).height(height))?;
            connection.flush()?;
        }
        if let Some(fullscreen_at) = config.fullscreen_at
            && !fullscreen_done
            && elapsed >= fullscreen_at
        {
            fullscreen_done = true;
            connection.configure_window(
                window,
                &ConfigureWindowAux::new()
                    .x(0)
                    .y(0)
                    .width(u32::from(screen.width_in_pixels))
                    .height(u32::from(screen.height_in_pixels)),
            )?;
            connection.flush()?;
        }
        if last_sample.elapsed() >= Duration::from_millis(100) {
            resources = read_resources();
            peak_rss = peak_rss.max(resources.rss_bytes);
            last_sample = Instant::now();
        }
        if elapsed >= config.seconds {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let elapsed = started.elapsed().as_secs_f64();
    resources = read_resources();
    peak_rss = peak_rss.max(resources.rss_bytes);
    let position_ms = player.position().as_millis();
    let playback_state = player.playback_state();
    let video_width = player.natural_video_width();
    let video_height = player.natural_video_height();
    output.detach(vlc.handle());
    player.set_playback_item(None);
    item.dispose();
    player.close();
    service.dispose_player(Arc::clone(&player));
    connection.destroy_window(window)?;
    connection.flush()?;

    #[allow(clippy::cast_precision_loss)]
    let summary = Summary {
        bridge: config.bridge.as_str(),
        label: config.label.clone(),
        width: config.size.0,
        height: config.size.1,
        video_width,
        video_height,
        fps: 0.0,
        p50_ms: 0.0,
        p95_ms: 0.0,
        max_ms: 0.0,
        copy_p50_ms: 0.0,
        copy_p95_ms: 0.0,
        frames_presented: 0,
        frames_dropped: 0,
        ui_frames: 0,
        rss_mb: resources.rss_bytes as f64 / (1024.0 * 1024.0),
        rss_peak_mb: peak_rss as f64 / (1024.0 * 1024.0),
        cpu_percent: cpu_percent(cpu_start_ticks, elapsed),
        threads: resources.threads,
        position_ms,
        extra: Some(format!(
            "\"state\":\"{playback_state:?}\",\"duration_s\":{elapsed:.2},\"vout_max\":{vout_max}"
        )),
    };
    emit_summary(&summary);
    Ok(())
}

fn run() -> Result<(), Box<dyn Error>> {
    let Some(config) = parse_args(std::env::args().skip(1)).map_err(io::Error::other)? else {
        return Ok(());
    };
    if let Some(display) = &config.x11_display {
        maybe_reexec_with_display(display)?;
    }
    if !config.media.is_file() {
        return Err(io::Error::other(format!("media file not found: {}", config.media.display())).into());
    }
    match config.bridge {
        Bridge::Vmem => run_vmem(config),
        Bridge::Xwindow => run_xwindow(&config),
    }
}

fn main() {
    if let Err(error) = run() {
        eprintln!("render_bench: {error}");
        std::process::exit(1);
    }
}
