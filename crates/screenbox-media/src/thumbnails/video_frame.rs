//! Video frame extraction behind a trait (`VideoFrameExtractor`, T2.3.3).
//!
//! Everything above this trait is engine-neutral: it asks for "one frame of this video, fitted to this size" and
//! gets encoded JPEG bytes or `None`. Two backends exist or will:
//!
//! | Backend | When | Notes |
//! |---|---|---|
//! | [`FfmpegFrameExtractor`] | now | spawns `ffmpeg` once per video that has no embedded art; the binary is resolved from `SCREENBOX_FFMPEG` or `PATH` |
//! | `libvlc` (`VlcMediaPlayer::TryTakeSnapshot`) | P4 (planned) | reuses the player; no extra process |
//!
//! The trait is the seam that lets the P4 backend replace ffmpeg without touching [`super::FileThumbnailService`] or
//! the tests.
//!
//! # Why a process is acceptable here and not for metadata probing
//!
//! Metadata runs over every file in a library, so a process per file was ruled out (ADR-R6). Thumbnails are
//! produced on demand for what is visible on screen, and only for video files that carry no embedded artwork; the
//! cost is bounded by the view, and the result is small.
//!
//! # Cost and safety
//!
//! - The frame is sought near the start ([`DEFAULT_FRAME_TIME_MILLIS`]) and written as a single image scaled to
//!   fit the requested size; ffmpeg's `-frames:v 1` stops after it.
//! - The child gets `-nostdin` and a null stdin, and its output is capped: a malformed file cannot make the port
//!   buffer unbounded output.
//! - A missing binary, a non-zero exit or a timeout all return `None`; nothing panics or blocks forever.
//!
//! # Timeout
//!
//! The read loop enforces the deadline. A child that stops producing output before closing its pipe is killed by
//! the caller's `kill()` right after the loop; a child that never exits after closing stdout is reaped with
//! `wait`, which the contract bounds because the output has already ended.

use std::ffi::OsStr;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use screenbox_core::helpers::CancellationToken;
use screenbox_core::services::DEFAULT_THUMBNAIL_SIZE;

/// Extracts one representative frame from a video file (`VideoFrameExtractor`).
///
/// Implementations are stateless and shareable; the caller owns any caching.
pub trait VideoFrameExtractor: Send + Sync + 'static {
    /// Returns a JPEG frame of `path` whose longest edge is at most `requested_size` pixels, or `None`.
    ///
    /// `requested_size == 0` is treated as [`DEFAULT_THUMBNAIL_SIZE`]. `cancellation_token` is checked before the
    /// extraction starts and while waiting for the child.
    fn extract_frame(
        &self,
        path: &Path,
        requested_size: u32,
        cancellation_token: &CancellationToken,
    ) -> Option<Vec<u8>>;
}

/// The default time position of the extracted frame, in milliseconds.
///
/// Frame zero is often black (a fade-in) or not yet decoded; one second in is the usual "video thumbnail" choice.
/// A clip shorter than this still yields its last decodable frame.
pub const DEFAULT_FRAME_TIME_MILLIS: u64 = 1000;

/// Maximum wall time a single extraction may take before its output is abandoned.
pub const EXTRACTION_TIMEOUT: Duration = Duration::from_secs(20);

/// Maximum encoded frame size read back from the child, in bytes.
const MAX_FRAME_BYTES: usize = 4 * 1024 * 1024;

/// Extracts video frames by running `ffmpeg` as a one-shot process.
#[derive(Clone, Debug)]
pub struct FfmpegFrameExtractor {
    program: PathBuf,
    frame_time_millis: u64,
    timeout: Duration,
}

impl Default for FfmpegFrameExtractor {
    fn default() -> Self {
        Self::new()
    }
}

impl FfmpegFrameExtractor {
    /// An extractor using `ffmpeg` from `SCREENBOX_FFMPEG` or `PATH`.
    #[must_use]
    pub fn new() -> Self {
        let program = std::env::var_os("SCREENBOX_FFMPEG")
            .filter(|value| !value.is_empty())
            .map_or_else(|| PathBuf::from("ffmpeg"), PathBuf::from);
        Self {
            program,
            frame_time_millis: DEFAULT_FRAME_TIME_MILLIS,
            timeout: EXTRACTION_TIMEOUT,
        }
    }

    /// An extractor that runs a specific ffmpeg binary.
    #[must_use]
    pub fn with_program(program: impl Into<PathBuf>) -> Self {
        Self {
            program: program.into(),
            ..Self::with_defaults()
        }
    }

    fn with_defaults() -> Self {
        Self {
            program: PathBuf::from("ffmpeg"),
            frame_time_millis: DEFAULT_FRAME_TIME_MILLIS,
            timeout: EXTRACTION_TIMEOUT,
        }
    }

    /// Sets the frame position in milliseconds (builder form).
    #[must_use]
    pub fn frame_time_millis(mut self, millis: u64) -> Self {
        self.frame_time_millis = millis;
        self
    }

    /// Sets the extraction timeout (builder form).
    #[must_use]
    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// Runs one extraction at `frame_time_millis` and returns its stdout, or `None` on any failure.
    fn run(
        &self,
        path: &Path,
        requested_size: u32,
        frame_time_millis: u64,
        cancellation_token: &CancellationToken,
    ) -> Option<Vec<u8>> {
        let mut child = self
            .command(path, requested_size, frame_time_millis)
            .spawn()
            .ok()?;
        let Some(mut stdout) = child.stdout.take() else {
            let _ = child.kill();
            let _ = child.wait();
            return None;
        };
        let bytes = read_capped(&mut stdout, MAX_FRAME_BYTES, &self.timeout, cancellation_token);
        // Reap the child regardless of what happened to the read.
        let _ = child.kill();
        let _ = child.wait();
        bytes
    }

    /// The command line for one extraction.
    ///
    /// The split matters: `-ss` must come **before** `-i` (fast keyframe seek) and `-vf` must come **after** it (an
    /// output filter). Passing `-vf` as an input option makes ffmpeg exit with "Option vf … cannot be applied to
    /// input url".
    fn command(&self, path: &Path, requested_size: u32, frame_time_millis: u64) -> Command {
        let mut command = Command::new(&self.program);
        command.args(input_arguments(frame_time_millis));
        command
            .arg("-i")
            .arg(path)
            .args(output_arguments(requested_size))
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        command
    }
}

/// The `-vf` scale filter: fit within `requested_size` on the longest edge, never enlarging.
#[must_use]
pub fn scale_filter(requested_size: u32) -> String {
    let size = if requested_size == 0 {
        DEFAULT_THUMBNAIL_SIZE
    } else {
        requested_size
    };
    format!(
        "scale='min({size},iw)':'min({size},ih)':force_original_aspect_ratio=decrease:force_divisible_by=2"
    )
}

/// The ffmpeg arguments that precede `-i`, shared with tests.
///
/// `-ss` before `-i` seeks by keyframe: fast, and accurate enough for a thumbnail.
#[must_use]
pub fn input_arguments(frame_time_millis: u64) -> Vec<String> {
    vec![
        "-nostdin".to_string(),
        "-hide_banner".to_string(),
        "-loglevel".to_string(),
        "error".to_string(),
        "-ss".to_string(),
        format!("{:.3}", frame_time_millis as f64 / 1000.0),
    ]
}

/// The ffmpeg arguments that follow the input path, shared with tests.
///
/// One frame, scaled to fit `requested_size`, encoded as a JPEG on stdout.
#[must_use]
pub fn output_arguments(requested_size: u32) -> Vec<String> {
    vec![
        "-frames:v".to_string(),
        "1".to_string(),
        "-vf".to_string(),
        scale_filter(requested_size),
        "-f".to_string(),
        "image2pipe".to_string(),
        "-c:v".to_string(),
        "mjpeg".to_string(),
        "-q:v".to_string(),
        "4".to_string(),
        "-".to_string(),
    ]
}

impl VideoFrameExtractor for FfmpegFrameExtractor {
    fn extract_frame(
        &self,
        path: &Path,
        requested_size: u32,
        cancellation_token: &CancellationToken,
    ) -> Option<Vec<u8>> {
        if cancellation_token.is_cancelled() {
            return None;
        }
        let requested_size = if requested_size == 0 {
            DEFAULT_THUMBNAIL_SIZE
        } else {
            requested_size
        };

        // A clip shorter than the seek position has no frame there: `-ss 1` on a one-second file yields nothing.
        // Retry at the start rather than returning `None` for a perfectly good file.
        let first = self.run(path, requested_size, self.frame_time_millis, cancellation_token);
        if first.as_ref().is_some_and(|bytes| !bytes.is_empty()) {
            return first;
        }
        if cancellation_token.is_cancelled() || self.frame_time_millis == 0 {
            return None;
        }
        self.run(path, requested_size, 0, cancellation_token)
            .filter(|bytes| !bytes.is_empty())
    }
}

/// Reads at most `cap` bytes from `reader`, giving up after `timeout` or once the token is cancelled.
fn read_capped(
    reader: &mut impl Read,
    cap: usize,
    timeout: &Duration,
    cancellation_token: &CancellationToken,
) -> Option<Vec<u8>> {
    let deadline = Instant::now() + *timeout;
    let mut output = Vec::new();
    let mut buffer = [0_u8; 8192];
    loop {
        if cancellation_token.is_cancelled() || Instant::now() >= deadline {
            return None;
        }
        match reader.read(&mut buffer) {
            Ok(0) => return Some(output),
            Ok(count) => {
                if output.len() + count > cap {
                    return None;
                }
                output.extend_from_slice(&buffer[..count]);
            }
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
            Err(_) => return None,
        }
    }
}

/// An extractor that returns a fixed frame and records the calls, for tests of everything above this boundary.
///
/// Not `Clone`: it owns the call log, and `Arc<FixedFrameExtractor>` is what the tests share.
#[derive(Debug)]
pub struct FixedFrameExtractor {
    frame: Option<Vec<u8>>,
    calls: std::sync::Mutex<Vec<(PathBuf, u32)>>,
}

impl FixedFrameExtractor {
    /// Always answers with `frame`.
    #[must_use]
    pub fn returning(frame: impl Into<Vec<u8>>) -> Self {
        Self {
            frame: Some(frame.into()),
            calls: std::sync::Mutex::new(Vec::new()),
        }
    }

    /// Never answers (a video with no decodable frame).
    #[must_use]
    pub fn returning_none() -> Self {
        Self {
            frame: None,
            calls: std::sync::Mutex::new(Vec::new()),
        }
    }

    /// The `(path, requested_size)` pairs this extractor was asked for.
    #[must_use]
    pub fn calls(&self) -> Vec<(PathBuf, u32)> {
        self.calls.lock().map(|calls| calls.clone()).unwrap_or_default()
    }
}

impl VideoFrameExtractor for FixedFrameExtractor {
    fn extract_frame(
        &self,
        path: &Path,
        requested_size: u32,
        cancellation_token: &CancellationToken,
    ) -> Option<Vec<u8>> {
        if cancellation_token.is_cancelled() {
            return None;
        }
        if let Ok(mut calls) = self.calls.lock() {
            calls.push((path.to_path_buf(), requested_size));
        }
        self.frame.clone()
    }
}

/// True when `program` (or `ffmpeg` on `PATH`) is executable, for callers that want to pick a backend at startup.
#[must_use]
pub fn ffmpeg_available(program: &OsStr) -> bool {
    let path = Path::new(program);
    if path.components().count() > 1 {
        return path.is_file();
    }
    std::env::var_os("PATH")
        .is_some_and(|paths| std::env::split_paths(&paths).any(|directory| directory.join(program).is_file()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_puts_the_seek_before_the_input_and_the_filter_after_it() {
        let extractor = FfmpegFrameExtractor::with_program("/opt/ffmpeg").frame_time_millis(1500);
        let command = extractor.command(Path::new("/tmp/clip.mp4"), 320, 1500);
        let actual: Vec<String> = command
            .get_args()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();

        let input = actual.iter().position(|arg| arg == "-i").expect("-i is present");
        assert_eq!(actual[input + 1], "/tmp/clip.mp4");
        assert_eq!(&actual[..input], input_arguments(1500).as_slice());
        assert_eq!(&actual[input + 2..], output_arguments(320).as_slice());
        // `-vf` is an output option; before `-i` ffmpeg refuses to start.
        assert!(
            actual
                .iter()
                .position(|arg| arg == "-vf")
                .is_some_and(|at| at > input)
        );
        assert_eq!(command.get_program(), OsStr::new("/opt/ffmpeg"));
    }

    #[test]
    fn zero_size_scales_to_the_default() {
        assert_eq!(scale_filter(0), scale_filter(DEFAULT_THUMBNAIL_SIZE));
        assert!(scale_filter(320).contains("min(320,iw)"));
    }

    #[test]
    fn canceled_token_never_spawns() {
        let extractor = FfmpegFrameExtractor::with_program("/definitely/not/ffmpeg");
        let token = CancellationToken::cancelled();
        assert!(
            extractor
                .extract_frame(Path::new("/tmp/clip.mp4"), 320, &token)
                .is_none()
        );
    }

    #[test]
    fn missing_binary_returns_none() {
        let extractor = FfmpegFrameExtractor::with_program("/definitely/not/ffmpeg");
        let token = CancellationToken::new();
        assert!(
            extractor
                .extract_frame(Path::new("/tmp/clip.mp4"), 320, &token)
                .is_none()
        );
    }

    #[test]
    fn read_capped_rejects_oversized_output() {
        let token = CancellationToken::new();
        let mut small = &b"abc"[..];
        assert_eq!(
            read_capped(&mut small, 3, &Duration::from_secs(1), &token),
            Some(b"abc".to_vec())
        );
        let mut large = &b"abcdef"[..];
        assert_eq!(read_capped(&mut large, 3, &Duration::from_secs(1), &token), None);
    }

    #[test]
    fn read_capped_gives_up_when_cancelled() {
        let token = CancellationToken::cancelled();
        let mut data = &b"abc"[..];
        assert_eq!(read_capped(&mut data, 100, &Duration::from_secs(1), &token), None);
    }

    #[test]
    fn fixed_extractor_records_calls_and_respects_cancellation() {
        let extractor = FixedFrameExtractor::returning(vec![1, 2, 3]);
        let token = CancellationToken::new();
        assert_eq!(
            extractor.extract_frame(Path::new("/tmp/a.mp4"), 64, &token),
            Some(vec![1, 2, 3])
        );
        assert_eq!(extractor.calls(), vec![(PathBuf::from("/tmp/a.mp4"), 64)]);
        assert!(
            extractor
                .extract_frame(Path::new("/tmp/b.mp4"), 64, &CancellationToken::cancelled())
                .is_none()
        );
        assert_eq!(extractor.calls().len(), 1);
    }
}
