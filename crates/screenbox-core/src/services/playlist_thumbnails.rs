//! Playlist collage thumbnails (`IPlaylistThumbnailService`, P2-B4).
//!
//! A playlist has no artwork of its own, so upstream builds one: it takes up to four of the playlist's first 32
//! items, extracts each item's thumbnail through [`MediaThumbnailService`], and
//! composites them into a 400×400 JPEG that is cached on disk under `LocalCacheFolder\PlaylistThumbnails\<id>.jpg`.
//!
//! | Upstream | Port |
//! |---|---|
//! | `IPlaylistThumbnailService` | [`PlaylistThumbnailService`] |
//! | `PlaylistThumbnailService` (519 lines) | `screenbox-media::playlist_thumbnails::FilePlaylistThumbnailService` |
//! | `PlaylistThumbnailItem(Source, GroupKey)` | [`PlaylistThumbnailItem`] |
//! | `ReadThumbnailAsync` / `BuildAndCacheThumbnailAsync` / `DeleteThumbnailAsync` | same names, synchronous |
//!
//! # What the contract fixes, and what it leaves open
//!
//! The trait fixes the *policy*: which items are scanned, how many artworks are used, the canvas size, the output
//! encoding and the cache key. It does not fix the compositing, which is an implementation detail of the imaging
//! library (`image` here). That split is deliberate — the policy is what the view models depend on (the
//! `MaxScanCount` skip-window rule in `PlaylistViewModel`), and it must be identical to upstream, while the pixel
//! pipeline cannot be identical because WIC is not available.
//!
//! # Cache layout
//!
//! `<cache>/PlaylistThumbnails/<playlist id>.jpg`, where the id is the playlist's GUID string. The file name is the
//! id's last path component (`Path.GetFileName`), so an id that contains a separator cannot escape the cache
//! directory. Writes are atomic (temp file + rename) and a failed build deletes the entry instead of leaving a stale
//! collage behind.

use crate::helpers::CancellationToken;
use crate::models::PlaylistThumbnailItem;
use crate::services::MediaThumbnailService;

/// The collage canvas edge in pixels (`ThumbnailCollageSize`).
pub const COLLAGE_SIZE: u32 = 400;

/// How many artworks a collage uses at most (`MaxArtworkCount`).
pub const MAX_ARTWORK_COUNT: usize = 4;

/// How many playlist items are scanned for artwork (`MaxScanCount`).
///
/// `PlaylistViewModel` reads this constant to decide whether a collection change can affect the collage: a change
/// beyond this index is ignored because the scan never reaches it.
pub const MAX_SCAN_COUNT: usize = 32;

/// The JPEG quality the collage is encoded at (`JpegQuality = 0.85f`).
pub const COLLAGE_JPEG_QUALITY: u8 = 85;

/// The subdirectory of the app cache directory that holds collages (`CacheFolderName`).
pub const COLLAGE_CACHE_FOLDER: &str = "PlaylistThumbnails";

/// Manages generation and disk caching of playlist thumbnail collages (`IPlaylistThumbnailService`).
///
/// Every method is synchronous: the caller runs it on the blocking pool, as it does for
/// [`MediaThumbnailService`]. Upstream's `Task` return type exists because WinRT decoding is async; here the work is
/// a few image operations and a file write.
pub trait PlaylistThumbnailService: Send + Sync + 'static {
    /// Reads the cached collage for `playlist_id`, or `None` when there is no cache entry (`ReadThumbnailAsync`).
    ///
    /// A missing, unreadable or empty file is `None`; so is a blank id.
    fn read_thumbnail(&self, playlist_id: &str) -> Option<Vec<u8>>;

    /// Builds a collage from `items`, caches it atomically and returns the encoded bytes
    /// (`BuildAndCacheThumbnailAsync`).
    ///
    /// Returns `None` and **deletes** any cached collage when:
    ///
    /// - `playlist_id` is blank (nothing to key the cache on);
    /// - `items` is empty;
    /// - none of the first [`MAX_SCAN_COUNT`] items yields a readable thumbnail;
    /// - the token is cancelled.
    ///
    /// The deletion is what upstream does, and it matters: a playlist that lost its only readable artwork must stop
    /// showing the old collage rather than keep a picture of a track it no longer contains.
    fn build_and_cache_thumbnail(
        &self,
        playlist_id: &str,
        items: &[PlaylistThumbnailItem],
        cancellation_token: &CancellationToken,
    ) -> Option<Vec<u8>>;

    /// Deletes the cached collage for `playlist_id`, if any (`DeleteThumbnailAsync`).
    ///
    /// Never fails: a missing file, a blank id and an unreadable directory are all fine.
    fn delete_thumbnail(&self, playlist_id: &str);
}

/// The artwork sources a collage needs, one per candidate item.
///
/// Upstream's `PlaylistThumbnailService` is constructed with an `IMediaThumbnailService`; this alias exists so the
/// implementation can name the bound once. It is a separate trait object from the one the UI uses for list
/// thumbnails because the collage code calls it in a tight loop and may want a different cache policy later.
pub type ThumbnailSource = dyn MediaThumbnailService;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_policy_constants_match_upstream() {
        assert_eq!(COLLAGE_SIZE, 400);
        assert_eq!(MAX_ARTWORK_COUNT, 4);
        assert_eq!(MAX_SCAN_COUNT, 32);
        assert_eq!(COLLAGE_JPEG_QUALITY, 85);
        assert_eq!(COLLAGE_CACHE_FOLDER, "PlaylistThumbnails");
    }
}
