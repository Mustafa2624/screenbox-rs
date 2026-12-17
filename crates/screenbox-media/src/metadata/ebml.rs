//! A minimal, panic-free EBML reader for Matroska/WebM headers (T2.3.2, `.mkv`/`.webm` half).
//!
//! # Why not the `matroska` crate
//!
//! `matroska 0.30` was the first choice and reads everything the port needs, but its seektable path contains
//! `assert_eq!(id, ids::INFO)` on element IDs read **from the file**. The release profile uses `panic = "abort"`,
//! so a crafted MKV whose seektable points at a different element would abort the whole process — a crash on
//! untrusted input, which is exactly what this port's corrupt-file tests exist to rule out. Replacing the crate with
//! the ~200 lines below removes that path, and with it the `phf`/`bitstream-io` dependency tree.
//!
//! # What is read
//!
//! Only the two elements a properties panel needs:
//!
//! | Element | ID | Field |
//! |---|---|---|
//! | `Info/TimecodeScale` | `0x2AD7B1` | ticks per second, default `1_000_000` (milliseconds) |
//! | `Info/Duration` | `0x4489` | float, in `TimecodeScale` units |
//! | `Tracks/TrackEntry/TrackType` | `0x83` | `1` = video |
//! | `Tracks/TrackEntry/Video/PixelWidth` | `0xB0` | stored frame width |
//! | `Tracks/TrackEntry/Video/PixelHeight` | `0xBA` | stored frame height |
//! | `Tracks/TrackEntry/Video/DisplayWidth` | `0x54B0` | displayed width (anamorphic video) |
//! | `Tracks/TrackEntry/Video/DisplayHeight` | `0x54BA` | displayed height |
//!
//! Everything else is skipped by seeking, so a multi-gigabyte file costs a handful of reads.
//!
//! # Bounds
//!
//! - Element sizes are honoured, so a size field cannot make the reader walk past its parent.
//! - The scan stops at the first `Cluster` (`0x1F43B675`) once both `Info` and `Tracks` have been seen: media data
//!   lives there and is never needed. A file with `Info` after its clusters (streaming output) yields nothing
//!   rather than scanning gigabytes.
//! - A hard cap ([`MAX_SCANNED_BYTES`]) bounds the whole scan.
//! - Every read is length-checked; a truncated file ends the scan instead of panicking.

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};

use screenbox_core::time::TimeSpan;

/// Top-level EBML header (`EBML`).
const ID_EBML: u32 = 0x1A45_DFA3;
/// Segment.
const ID_SEGMENT: u32 = 0x1853_8067;
/// Segment/Info.
const ID_INFO: u32 = 0x1549_A966;
/// Segment/Tracks.
const ID_TRACKS: u32 = 0x1654_AE6B;
/// Segment/Cluster — media data, the scan stops here.
const ID_CLUSTER: u32 = 0x1F43_B675;
/// Info/TimecodeScale.
const ID_TIMECODE_SCALE: u32 = 0x002A_D7B1;
/// Info/Duration.
const ID_DURATION: u32 = 0x4489;
/// Tracks/TrackEntry.
const ID_TRACK_ENTRY: u32 = 0xAE;
/// TrackEntry/TrackType.
const ID_TRACK_TYPE: u32 = 0x83;
/// TrackEntry/Video.
const ID_VIDEO: u32 = 0xE0;
/// Video/PixelWidth.
const ID_PIXEL_WIDTH: u32 = 0xB0;
/// Video/PixelHeight.
const ID_PIXEL_HEIGHT: u32 = 0xBA;
/// Video/DisplayWidth.
const ID_DISPLAY_WIDTH: u32 = 0x54B0;
/// Video/DisplayHeight.
const ID_DISPLAY_HEIGHT: u32 = 0x54BA;

/// `TrackType` value for a video track.
const TRACK_TYPE_VIDEO: u64 = 1;

/// The default `TimecodeScale`: one millisecond per tick.
const DEFAULT_TIMECODE_SCALE: u64 = 1_000_000;

/// Hard bound on how many bytes the header scan may read, so a pathological file cannot stall a library scan.
pub const MAX_SCANNED_BYTES: u64 = 8 * 1024 * 1024;

/// Maximum master-element nesting the reader descends into. Matroska's real depth is 4
/// (`Segment/Tracks/TrackEntry/Video`); the limit stops a crafted file from recursing without end.
const MAX_DEPTH: u8 = 6;

/// The Matroska facts the port uses.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MatroskaProperties {
    /// Displayed frame width in pixels; `0` when the file has no readable video track.
    pub width: u32,
    /// Displayed frame height in pixels; `0` when the file has no readable video track.
    pub height: u32,
    /// `Info/Duration` scaled to a [`TimeSpan`]; [`TimeSpan::ZERO`] when absent.
    pub duration: TimeSpan,
}

impl MatroskaProperties {
    /// True when nothing was read.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.width == 0 && self.height == 0 && self.duration.ticks() == 0
    }
}

/// Reads `Info` and the first video `TrackEntry` from a Matroska/WebM file.
///
/// Never fails: a file that is not EBML, is truncated, or has no video track yields
/// [`MatroskaProperties::default`].
#[must_use]
pub fn read_matroska_properties(path: &std::path::Path) -> MatroskaProperties {
    let Ok(mut file) = File::open(path) else {
        return MatroskaProperties::default();
    };
    read_from(&mut file).unwrap_or_default()
}

/// The parsing core, over any seekable reader (tests use a byte slice).
fn read_from<R: Read + Seek>(reader: &mut R) -> io::Result<MatroskaProperties> {
    let total = reader.seek(SeekFrom::End(0))?;
    reader.seek(SeekFrom::Start(0))?;

    let Some((id, size)) = read_element_header(reader)? else {
        return Ok(MatroskaProperties::default());
    };
    if id != ID_EBML {
        return Ok(MatroskaProperties::default());
    }
    skip(reader, size)?;

    let mut state = State::default();
    let limit = total.min(MAX_SCANNED_BYTES);
    while reader.stream_position()? < limit {
        let Some((id, size)) = read_element_header(reader)? else {
            break;
        };
        if id == ID_SEGMENT {
            // The segment is usually "unknown size" (streaming); either way its children follow immediately.
            let end = size.map_or(limit, |size| {
                reader
                    .stream_position()
                    .map_or(limit, |start| start + size)
                    .min(limit)
            });
            scan_children(reader, end, 1, &mut state)?;
            break;
        }
        skip(reader, size)?;
    }
    Ok(state.properties())
}

/// Walks the children of a master element, recording the elements the port needs.
fn scan_children<R: Read + Seek>(reader: &mut R, end: u64, depth: u8, state: &mut State) -> io::Result<()> {
    if depth > MAX_DEPTH {
        return Ok(());
    }
    loop {
        let position = reader.stream_position()?;
        if position >= end || state.complete() {
            return Ok(());
        }
        let Some((id, size)) = read_element_header(reader)? else {
            return Ok(());
        };
        let data_start = reader.stream_position()?;
        let child_end = size.map_or(end, |size| data_start.saturating_add(size).min(end));

        match id {
            // Media data: never needed, and never scanned.
            ID_CLUSTER => return Ok(()),
            ID_INFO | ID_TRACKS | ID_TRACK_ENTRY | ID_VIDEO => {
                scan_children(reader, child_end, depth + 1, state)?;
            }
            ID_TIMECODE_SCALE => state.timecode_scale = read_unsigned(reader, child_end)?,
            ID_DURATION => state.duration_ticks = read_float(reader, child_end)?,
            ID_TRACK_TYPE => {
                // A new `TrackEntry` resets the per-track video fields; only the first video track is kept.
                let track_type = read_unsigned(reader, child_end)?;
                state.enter_track(track_type == Some(TRACK_TYPE_VIDEO));
            }
            ID_PIXEL_WIDTH => state.pixel_width = read_unsigned(reader, child_end)?,
            ID_PIXEL_HEIGHT => state.pixel_height = read_unsigned(reader, child_end)?,
            ID_DISPLAY_WIDTH => state.display_width = read_unsigned(reader, child_end)?,
            ID_DISPLAY_HEIGHT => state.display_height = read_unsigned(reader, child_end)?,
            _ => {}
        }

        // Always resume at the element's declared end, whatever the handler consumed.
        if reader.stream_position()? != child_end {
            reader.seek(SeekFrom::Start(child_end))?;
        }
        if child_end <= position {
            // A zero-length element would loop forever; the header reader already rejects that, but be explicit.
            return Ok(());
        }
    }
}

/// What the scan has collected so far.
#[derive(Default)]
struct State {
    timecode_scale: Option<u64>,
    duration_ticks: Option<f64>,
    in_video_track: bool,
    have_video_track: bool,
    pixel_width: Option<u64>,
    pixel_height: Option<u64>,
    display_width: Option<u64>,
    display_height: Option<u64>,
}

impl State {
    /// Records that a `TrackEntry` started, keeping the first video track's dimensions only.
    fn enter_track(&mut self, is_video: bool) {
        self.in_video_track = is_video;
        if is_video && !self.have_video_track {
            self.have_video_track = true;
            self.pixel_width = None;
            self.pixel_height = None;
            self.display_width = None;
            self.display_height = None;
        }
    }

    /// True once the duration and both dimensions of the video track are known.
    ///
    /// Both dimensions are required: stopping after `PixelWidth` alone would report a frame with no height, which
    /// is worse than reading a few more bytes.
    fn complete(&self) -> bool {
        self.duration_ticks.is_some()
            && self.have_video_track
            && self.pixel_width.is_some()
            && self.pixel_height.is_some()
    }

    /// Builds the result, dropping dimensions recorded for a non-video track.
    fn properties(&self) -> MatroskaProperties {
        if !self.in_video_track && !self.have_video_track {
            return MatroskaProperties {
                duration: self.duration(),
                ..MatroskaProperties::default()
            };
        }
        let width = self.display_width.or(self.pixel_width).unwrap_or(0);
        let height = self.display_height.or(self.pixel_height).unwrap_or(0);
        MatroskaProperties {
            width: u32::try_from(width).unwrap_or(0),
            height: u32::try_from(height).unwrap_or(0),
            duration: self.duration(),
        }
    }

    /// `Duration` is in `TimecodeScale` units, which default to one millisecond.
    fn duration(&self) -> TimeSpan {
        let Some(ticks) = self.duration_ticks else {
            return TimeSpan::ZERO;
        };
        let scale = self.timecode_scale.unwrap_or(DEFAULT_TIMECODE_SCALE);
        if !ticks.is_finite() || ticks <= 0.0 {
            return TimeSpan::ZERO;
        }
        #[allow(clippy::cast_precision_loss)]
        let seconds = ticks * scale as f64 / 1_000_000_000.0;
        if !seconds.is_finite() {
            return TimeSpan::ZERO;
        }
        TimeSpan::from_millis_f64(seconds * 1000.0)
    }
}

/// An element ID and its declared size (`None` = "unknown size", used by streaming segments and clusters).
fn read_element_header<R: Read>(reader: &mut R) -> io::Result<Option<(u32, Option<u64>)>> {
    let Some(first) = read_byte(reader)? else {
        return Ok(None);
    };
    if first == 0 {
        // Not a valid ID length marker: 0 is reserved.
        return Ok(None);
    }
    let id_length = first.leading_zeros() + 1;
    if id_length > 4 {
        return Ok(None);
    }
    let mut id = u32::from(first);
    for _ in 1..id_length {
        let Some(byte) = read_byte(reader)? else {
            return Ok(None);
        };
        id = (id << 8) | u32::from(byte);
    }

    let Some(size_first) = read_byte(reader)? else {
        return Ok(None);
    };
    if size_first == 0 {
        return Ok(None);
    }
    let size_length = size_first.leading_zeros() + 1;
    if size_length > 8 {
        return Ok(None);
    }
    // Strip the length marker: the value bits are everything below the marker bit. `u16` so an 8-byte size (shift
    // of 8) is representable; for a 1-byte size the mask is 0x7F, as the spec says.
    let mask = u16::from(u8::MAX) >> size_length;
    let mask = u8::try_from(mask).unwrap_or(u8::MAX);
    let mut size = u64::from(size_first & mask);
    let mut all_ones = (size_first & mask) == mask;
    for _ in 1..size_length {
        let Some(byte) = read_byte(reader)? else {
            return Ok(None);
        };
        size = (size << 8) | u64::from(byte);
        all_ones = all_ones && byte == 0xFF;
    }
    // "Unknown size" is encoded as every value bit set.
    Ok(Some((id, (!all_ones).then_some(size))))
}

/// Reads one byte, or `None` at end of file.
fn read_byte<R: Read>(reader: &mut R) -> io::Result<Option<u8>> {
    let mut buffer = [0_u8; 1];
    match reader.read(&mut buffer) {
        Ok(0) => Ok(None),
        Ok(_) => Ok(Some(buffer[0])),
        Err(error) if error.kind() == io::ErrorKind::Interrupted => read_byte(reader),
        Err(error) => Err(error),
    }
}

/// Skips `size` bytes (`None` = unknown, which cannot be skipped, so it is treated as "to the end").
fn skip<R: Read + Seek>(reader: &mut R, size: Option<u64>) -> io::Result<()> {
    match size {
        Some(size) => {
            let size = i64::try_from(size).unwrap_or(i64::MAX);
            reader.seek(SeekFrom::Current(size))?;
        }
        None => {
            reader.seek(SeekFrom::End(0))?;
        }
    }
    Ok(())
}

/// Reads an unsigned integer element of 1–8 bytes, big-endian.
fn read_unsigned<R: Read + Seek>(reader: &mut R, end: u64) -> io::Result<Option<u64>> {
    let length = usize::try_from(end.saturating_sub(reader.stream_position()?)).unwrap_or(0);
    if length == 0 || length > 8 {
        return Ok(None);
    }
    let mut buffer = [0_u8; 8];
    reader.read_exact(&mut buffer[8 - length..])?;
    Ok(Some(u64::from_be_bytes(buffer)))
}

/// Reads a float element of 4 or 8 bytes, big-endian.
fn read_float<R: Read + Seek>(reader: &mut R, end: u64) -> io::Result<Option<f64>> {
    let length = usize::try_from(end.saturating_sub(reader.stream_position()?)).unwrap_or(0);
    match length {
        4 => {
            let mut buffer = [0_u8; 4];
            reader.read_exact(&mut buffer)?;
            Ok(Some(f64::from(f32::from_be_bytes(buffer))))
        }
        8 => {
            let mut buffer = [0_u8; 8];
            reader.read_exact(&mut buffer)?;
            Ok(Some(f64::from_be_bytes(buffer)))
        }
        _ => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn fixture(name: &str) -> std::path::PathBuf {
        crate::test_support::fixture(name)
    }

    #[test]
    fn reads_duration_and_dimensions_from_a_matroska_fixture() {
        let properties = read_matroska_properties(&fixture("video/clip.mkv"));
        assert_eq!((properties.width, properties.height), (96, 64));
        assert!(
            properties.duration >= TimeSpan::from_millis(900)
                && properties.duration <= TimeSpan::from_millis(1100),
            "duration {:?}",
            properties.duration
        );
    }

    #[test]
    fn reads_a_webm_file() {
        let properties = read_matroska_properties(&fixture("video/clip.webm"));
        assert_eq!((properties.width, properties.height), (96, 64));
        assert!(properties.duration > TimeSpan::ZERO);
    }

    #[test]
    fn rejects_files_that_are_not_ebml() {
        assert!(read_matroska_properties(&fixture("broken/not-media.mp4")).is_empty());
        assert!(read_matroska_properties(&fixture("broken/empty.mkv")).is_empty());
        assert!(read_matroska_properties(&fixture("video/clip.mp4")).is_empty());
        assert!(read_matroska_properties(std::path::Path::new("/definitely/not/a/file.mkv")).is_empty());
    }

    #[test]
    fn a_truncated_header_ends_the_scan_without_panicking() {
        let bytes = std::fs::read(fixture("video/clip.mkv")).unwrap();
        for length in [0, 1, 2, 4, 8, 16, 32, 64] {
            let mut cursor = Cursor::new(&bytes[..length.min(bytes.len())]);
            let result = read_from(&mut cursor);
            assert!(result.is_ok(), "length {length}: {result:?}");
        }
    }

    #[test]
    fn random_bytes_are_rejected_without_panicking() {
        // A fuzz-lite sweep: every prefix of a text file, and pseudo-random byte runs.
        let junk = b"this is not an ebml file at all, just some text\n";
        for length in 0..junk.len() {
            let mut cursor = Cursor::new(&junk[..length]);
            assert!(read_from(&mut cursor).is_ok(), "prefix {length}");
        }
        let mut seed = 0x1234_5678_u32;
        for _ in 0..64 {
            let bytes: Vec<u8> = (0..96)
                .map(|_| {
                    seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    (seed >> 16) as u8
                })
                .collect();
            let mut cursor = Cursor::new(&bytes);
            assert!(read_from(&mut cursor).is_ok());
        }
    }

    #[test]
    fn sizes_and_ids_decode_like_the_spec_says() {
        // 1-byte size: marker 0x80, value 5.
        let mut cursor = Cursor::new([0x80_u8 | 5]);
        assert_eq!(read_element_header(&mut cursor).unwrap(), None); // no ID first
        // ID 0xA3 (1 byte) + size 0x85 (1 byte, 5).
        let mut cursor = Cursor::new([0xA3_u8, 0x85]);
        assert_eq!(read_element_header(&mut cursor).unwrap(), Some((0xA3, Some(5))));
        // Unknown size: 0xFF (all value bits set).
        let mut cursor = Cursor::new([0xA3_u8, 0xFF]);
        assert_eq!(read_element_header(&mut cursor).unwrap(), Some((0xA3, None)));
        // 2-byte size: 0x40 0x10 → 16.
        let mut cursor = Cursor::new([0xA3_u8, 0x40, 0x10]);
        assert_eq!(read_element_header(&mut cursor).unwrap(), Some((0xA3, Some(16))));
    }

    #[test]
    fn durations_scale_by_the_timecode_scale() {
        let state = State {
            duration_ticks: Some(1023.0),
            ..State::default()
        };
        assert_eq!(state.duration(), TimeSpan::from_millis(1023));

        let state = State {
            timecode_scale: Some(1_000_000_000),
            duration_ticks: Some(2.0),
            ..State::default()
        };
        assert_eq!(state.duration(), TimeSpan::from_secs(2));
    }

    #[test]
    fn nonsense_durations_become_zero() {
        for ticks in [None, Some(0.0), Some(-1.0), Some(f64::NAN), Some(f64::INFINITY)] {
            let state = State {
                duration_ticks: ticks,
                ..State::default()
            };
            assert_eq!(state.duration(), TimeSpan::ZERO, "{ticks:?}");
        }
    }

    #[test]
    fn display_dimensions_win_over_pixel_dimensions() {
        let mut state = State::default();
        state.enter_track(true);
        state.pixel_width = Some(720);
        state.pixel_height = Some(576);
        state.display_width = Some(1024);
        state.display_height = Some(576);
        let properties = state.properties();
        assert_eq!((properties.width, properties.height), (1024, 576));
    }

    #[test]
    fn only_the_first_video_track_is_kept() {
        let mut state = State::default();
        state.enter_track(true);
        state.pixel_width = Some(320);
        state.pixel_height = Some(240);
        state.enter_track(false); // an audio track resets nothing
        state.enter_track(true); // a second video track must not overwrite the first
        assert_eq!(state.pixel_width, Some(320));
        assert_eq!(state.pixel_height, Some(240));
    }

    #[test]
    fn an_audio_only_file_has_no_dimensions_but_keeps_its_duration() {
        let mut state = State::default();
        state.enter_track(false);
        state.pixel_width = Some(1);
        state.duration_ticks = Some(5.0);
        let properties = state.properties();
        assert_eq!((properties.width, properties.height), (0, 0));
        assert_eq!(properties.duration, TimeSpan::from_millis(5));
    }
}
