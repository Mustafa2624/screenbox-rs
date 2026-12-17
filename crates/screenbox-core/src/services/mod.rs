//! Service contracts implemented outside the core (P2–P5).
//!
//! `screenbox-core` owns the interfaces so the registry, coordinators and lifecycle depend only on traits; the
//! implementations live in `screenbox-media` (files, metadata, thumbnails, search), `screenbox-db` (persistence),
//! `screenbox-vlc` (playback, cast) and `screenbox-app` (window, MTP, MPRIS). Later batches add one module per
//! service group here; only the contract the runtime already needs is present now.

mod database;
pub mod files;
pub mod metadata;
pub mod playlist;
pub mod playlist_thumbnails;
pub mod progress_tracker;
pub mod subtitles;
pub mod thumbnails;

pub use database::DatabaseService;
pub use files::{
    FileServiceError, FilesService, PickerLocationId, QueryOptions, SnapshotSource, name_pattern_matches,
};
pub use metadata::{
    MediaSummary, PlaybackMetadataItem, PlaybackMetadataService, SourceMetadataService,
    summary_from_media_info,
};
pub use playlist::{
    ABOUT_BLANK, DefaultPlaylistService, NEWLINE, PlaylistService, PlaylistServiceError, format_m3u8,
};
pub use playlist_thumbnails::{
    COLLAGE_CACHE_FOLDER, COLLAGE_JPEG_QUALITY, COLLAGE_SIZE, MAX_ARTWORK_COUNT, MAX_SCAN_COUNT,
    PlaylistThumbnailService, ThumbnailSource,
};
pub use progress_tracker::{CAPACITY, PlaybackProgressTracker};
pub use subtitles::{
    MAX_NEIGHBORING_FILES, SubtitleLanguage, SubtitleService, fallback_tokens, match_subtitle_file_names,
    match_subtitle_files, subtitle_name_pattern, tokenize_file_name,
};
pub use thumbnails::{DEFAULT_THUMBNAIL_SIZE, MediaThumbnailService, Thumbnail, ThumbnailFormat};
