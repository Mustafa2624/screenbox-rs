//! Video container properties: frame size, duration and bit rate (T2.3.2, video half).
//!
//! `lofty` reads tags and *audio* properties from every format it supports, and mp4/m4a happen to be ones it
//! supports, but it exposes no video dimensions. Upstream got those from WinRT's `VideoProperties`, which wraps the
//! shell's property handler — effectively a container demux. On Linux the same facts come from the container:
//!
//! | Container | Reader | What it gives |
//! |---|---|---|
//! | mp4 / m4a / mov (`ftyp` ISO BMFF) | `mp4parse` | `tkhd`/`stsd` video track: width, height, display matrix (rotation), timescale, duration |
//! | mkv / webm (EBML) | [`super::ebml`] | `Info.duration`, `TrackEntry` video settings: pixel/display width and height |
//! | everything else | — | nothing; tags and audio duration from `lofty` still apply |
//!
//! ## Why in-process readers and not `ffprobe`
//!
//! A library scan probes thousands of files; spawning `ffprobe` per file costs a process (~3–6 ms each, plus RSS
//! churn) and makes probing depend on an external binary. Both readers are pure Rust, in-process and read only the
//! headers. `mp4parse` is Mozilla's (the parser behind Firefox's `<video>`); the EBML scanner is in this crate so
//! that a crafted MKV cannot trip an assertion inside a dependency (see [`super::ebml`] for that reasoning).
//!
//! ## Rotation
//!
//! A phone video stores a landscape frame plus a `tkhd` matrix that rotates it. `ffprobe` reports the *displayed*
//! size, and so does WinRT, so the port applies the matrix: a 90°/270° rotation swaps width and height. Only the
//! matrix's `a`/`b` entries matter (the 2×2 part), which is how `ffprobe` decides too.
//!
//! ## Failure is not an error
//!
//! A container that cannot be parsed, or has no video track, yields [`VideoProperties::default`] — zeros — and the
//! caller keeps whatever `lofty` found. Probing never panics: `mp4parse` returns `Result` and only runs on files
//! whose extension says ISO BMFF, and the EBML scanner is length-checked throughout.

use std::fs::File;
use std::io::Read;
use std::path::Path;

use screenbox_core::time::TimeSpan;

/// The video facts a container exposes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct VideoProperties {
    /// Displayed frame width in pixels after applying rotation; `0` when unknown.
    pub width: u32,
    /// Displayed frame height in pixels after applying rotation; `0` when unknown.
    pub height: u32,
    /// Container duration; [`TimeSpan::ZERO`] when the container does not state one.
    pub duration: TimeSpan,
    /// Video track bit rate in bits per second; `0` when the container does not state one.
    ///
    /// ISO BMFF stores it in `btrt` or the sample entry, neither of which `mp4parse` surfaces, and Matroska does not
    /// store a per-track rate at all. Upstream's WinRT value came from the same place, so the field stays `0` for
    /// most files and the properties panel shows `0 kbps`, exactly as it does on Windows for such files.
    pub bitrate: u32,
}

impl VideoProperties {
    /// True when nothing was read.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.width == 0 && self.height == 0 && self.duration.ticks() == 0
    }
}

/// The container family a path belongs to, decided by extension.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContainerKind {
    /// ISO base media file format: `.mp4 .m4v .m4a .mov .3gp .3g2 .f4v`.
    IsoBmff,
    /// Matroska / WebM: `.mkv .webm .mka`.
    Matroska,
    /// Anything else: no in-process video-property reader.
    Other,
}

impl ContainerKind {
    /// Classifies `path` by its extension, case-insensitively.
    #[must_use]
    pub fn of_path(path: &str) -> Self {
        let extension = path
            .rsplit_once('.')
            .map(|(_, extension)| extension)
            .unwrap_or("");
        Self::of_extension(extension)
    }

    /// Classifies an extension, with or without its leading dot.
    #[must_use]
    pub fn of_extension(extension: &str) -> Self {
        let extension = extension.trim_start_matches('.').to_ascii_lowercase();
        match extension.as_str() {
            "mp4" | "m4v" | "m4a" | "m4b" | "mov" | "3gp" | "3g2" | "f4v" => Self::IsoBmff,
            "mkv" | "webm" | "mka" => Self::Matroska,
            _ => Self::Other,
        }
    }
}

/// Reads video properties for `path`, choosing the reader by extension.
///
/// Never fails: an unreadable or unparsable file yields [`VideoProperties::default`].
#[must_use]
pub fn read_video_properties(path: &Path) -> VideoProperties {
    let extension = path.extension().and_then(|value| value.to_str()).unwrap_or("");
    match ContainerKind::of_extension(extension) {
        ContainerKind::IsoBmff => read_iso_bmff(path),
        ContainerKind::Matroska => read_matroska(path),
        ContainerKind::Other => VideoProperties::default(),
    }
}

/// Reads the first video track of an ISO BMFF file.
fn read_iso_bmff(path: &Path) -> VideoProperties {
    let Ok(mut file) = File::open(path) else {
        return VideoProperties::default();
    };
    // `mp4parse` only needs the moov box; it skips `mdat` by seeking over it, so the file handle is enough.
    let Ok(context) = mp4parse::read_mp4(&mut file) else {
        return VideoProperties::default();
    };

    let Some(track) = context
        .tracks
        .iter()
        .find(|track| track.track_type == mp4parse::TrackType::Video)
    else {
        return VideoProperties::default();
    };

    // The sample entry is the encoded frame size; `tkhd` is the display size after matrix scaling. They agree for
    // square-pixel video, and the sample entry is the value a decoder reports, so prefer it.
    let (mut width, mut height) = track
        .stsd
        .iter()
        .flat_map(|stsd| stsd.descriptions.iter())
        .find_map(|entry| match entry {
            mp4parse::SampleEntry::Video(video) => Some((u32::from(video.width), u32::from(video.height))),
            _ => None,
        })
        .unwrap_or_default();

    if let Some(header) = &track.tkhd {
        // `tkhd` is 16.16 fixed point; the fractional part is zero for real files, so truncation is exact.
        let display_width = header.width >> 16;
        let display_height = header.height >> 16;
        if width == 0 || height == 0 {
            (width, height) = (display_width, display_height);
        }
        // A rotation matrix swaps the axes for 90°/270°; `a`/`b` are the top row in 16.16 fixed point.
        let rotated = header.matrix.a == 0 && header.matrix.b != 0;
        if rotated {
            (width, height) = (height, width);
        }
    }

    VideoProperties {
        width,
        height,
        duration: track_duration(track)
            .or_else(|| movie_duration(&context))
            .unwrap_or_default(),
        bitrate: 0,
    }
}

/// The track's own duration, in its media timescale.
fn track_duration(track: &mp4parse::Track) -> Option<TimeSpan> {
    let duration = track.duration?;
    let timescale = track.timescale?;
    duration_from_scaled(duration.0, timescale.0)
}

/// The movie's duration, in the movie timescale.
///
/// `MediaContext` does not expose the movie header's duration — `mp4parse` does not surface `mvhd` — so the
/// longest track stands in for it. Every file the port shows a duration for has one video and one audio track that
/// start together, and the timeline is the longer of the two.
fn movie_duration(context: &mp4parse::MediaContext) -> Option<TimeSpan> {
    let timescale = context.timescale?.0;
    // A track without its own `mdhd` timescale falls back to the movie timescale (fragmented files).
    let by_track = |track: &mp4parse::Track| {
        let duration = track.duration?;
        let rate = track.timescale.map_or(timescale, |owned| owned.0);
        duration_from_scaled(duration.0, rate)
    };
    context
        .tracks
        .iter()
        .filter_map(by_track)
        .max_by_key(|duration| duration.ticks())
}

/// Converts `units / timescale` seconds to a [`TimeSpan`], saturating instead of panicking.
fn duration_from_scaled(units: u64, timescale: u64) -> Option<TimeSpan> {
    if timescale == 0 {
        return None;
    }
    // Nanoseconds would overflow for absurd inputs, so go through `f64` seconds and let `TimeSpan` saturate.
    #[allow(clippy::cast_precision_loss)]
    let seconds = units as f64 / timescale as f64;
    Some(TimeSpan::from_millis_f64(seconds * 1000.0))
}

/// Reads the first video track of a Matroska/WebM file.
///
/// The reader is [`super::ebml`], a small panic-free EBML scanner, rather than the `matroska` crate: that crate
/// asserts on element IDs it reads from the file, which would abort the process on a crafted MKV under
/// `panic = "abort"`. See the module docs for the elements read and the bounds applied.
fn read_matroska(path: &Path) -> VideoProperties {
    let properties = super::ebml::read_matroska_properties(path);
    VideoProperties {
        width: properties.width,
        height: properties.height,
        duration: properties.duration,
        // Matroska does not store a per-track video bit rate the way ISO BMFF's `btrt` does.
        bitrate: 0,
    }
}

/// Reads the leading box to decide whether `path` really is ISO BMFF, for callers that want to probe by content.
///
/// The extension already decides which reader runs, so this is only used by the fixture tests that assert the two
/// readers agree with `ffprobe` on brand detection.
#[must_use]
pub fn is_iso_bmff(path: &Path) -> bool {
    let Ok(mut file) = File::open(path) else {
        return false;
    };
    let mut header = [0_u8; 8];
    if file.read_exact(&mut header).is_err() {
        return false;
    }
    // A top-level `ftyp` box: 4-byte size, then the four-character type.
    header[4..8] == *b"ftyp"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn container_kind_classifies_by_extension_case_insensitively() {
        assert_eq!(ContainerKind::of_path("/a/b.mp4"), ContainerKind::IsoBmff);
        assert_eq!(ContainerKind::of_path("/a/b.M4A"), ContainerKind::IsoBmff);
        assert_eq!(ContainerKind::of_path("/a/b.mkv"), ContainerKind::Matroska);
        assert_eq!(ContainerKind::of_path("/a/b.WebM"), ContainerKind::Matroska);
        assert_eq!(ContainerKind::of_path("/a/b.avi"), ContainerKind::Other);
        assert_eq!(ContainerKind::of_path("/a/no-extension"), ContainerKind::Other);
        assert_eq!(ContainerKind::of_extension(".mov"), ContainerKind::IsoBmff);
        assert_eq!(ContainerKind::of_extension("mkv"), ContainerKind::Matroska);
    }

    #[test]
    fn missing_and_corrupt_files_yield_empty_properties() {
        assert_eq!(
            read_video_properties(Path::new("/definitely/not/a/file.mp4")),
            VideoProperties::default()
        );
        let dir = crate::test_support::TempDir::new("video-props");
        let empty = crate::test_support::write_temp(&dir, "empty.mp4", b"");
        assert!(read_video_properties(&empty).is_empty());
        let junk = crate::test_support::write_temp(&dir, "junk.mkv", b"not an ebml file at all");
        assert!(read_video_properties(&junk).is_empty());
    }

    #[test]
    fn scaled_durations_saturate_instead_of_panicking() {
        assert_eq!(duration_from_scaled(15360, 15360), Some(TimeSpan::from_secs(1)));
        assert_eq!(duration_from_scaled(1, 0), None);
        assert!(duration_from_scaled(u64::MAX, 1).is_some());
    }

    #[test]
    fn empty_properties_report_empty() {
        assert!(VideoProperties::default().is_empty());
        assert!(
            !VideoProperties {
                width: 320,
                ..VideoProperties::default()
            }
            .is_empty()
        );
    }
}
