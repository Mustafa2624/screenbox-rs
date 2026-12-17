//! Metadata probing: file tags, container properties and the `SourceMetadataService` implementation (P2-B3).
//!
//! | Upstream | Port |
//! |---|---|
//! | `ISourceMetadataService` | [`screenbox_core::services::SourceMetadataService`] (contract) |
//! | `StorageMetadataService` (WinRT storage properties) | [`StorageMetadataService`] (this module) |
//! | `IPlaybackMetadataService` | [`screenbox_core::services::PlaybackMetadataService`] (contract, P4-B4) |
//! | `VlcMetadataService` (live libvlc parse) | `screenbox-vlc` (P4-B4) |
//!
//! # How a probe runs
//!
//! 1. **Resolve.** A [`MediaSource`](screenbox_core::media_source::MediaSource) that is not file-backed (a URL) has
//!    nothing local to read, so probing returns `None`. File sources resolve through
//!    [`FilesService::resolve_file`](screenbox_core::services::FilesService::resolve_file) — token path, then path.
//! 2. **Stat.** `size` and `date_modified` come from the filesystem.
//! 3. **Tags.** [`Tags::read`] reads `lofty` tags and audio properties.
//! 4. **Container.** Video files additionally read frame size and timeline duration from the container
//!    ([`read_video_properties`]).
//!
//! Steps 3 and 4 never fail: an unparsable file yields empty tags and zero properties, and the result still carries
//! the extension-derived media type, the size and the modification time. That is upstream's behaviour when WinRT
//! property reading throws a transient storage error.
//!
//! # Why these libraries
//!
//! ADR-R6 chose `lofty` for tags and `symphonia` for properties. The spike found that `lofty` already reports every
//! property the port uses (duration, sample rate, channels, bit depth, bit rate) for every format in the fixture
//! matrix, so `symphonia` was dropped rather than carried for nothing; and `lofty` exposes no video dimensions, so
//! the two containers that can be read in-process — ISO BMFF and Matroska — are read by `mp4parse` and `matroska`.
//! `ffprobe` is not spawned per file (that was the rejected option in the ADR). See `context/batch-log.md` P2-B3 for
//! the measured capability table.
//!
//! # Threading
//!
//! Every function here blocks on file I/O and belongs on the blocking pool. Nothing is cached: the caller owns
//! caching policy (upstream's `MediaViewModel.DetailsLoaded` and the library cache do the same).

pub mod ebml;
pub mod source;
pub mod tags;
pub mod video_props;

pub use ebml::{MatroskaProperties, read_matroska_properties};
pub use source::{StorageMetadataService, probe_file};
pub use tags::Tags;
pub use video_props::{ContainerKind, VideoProperties, read_video_properties};
