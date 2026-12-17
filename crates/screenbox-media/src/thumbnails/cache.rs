//! Bounded on-disk thumbnail cache (T2.3.3, `cache.rs`).
//!
//! Upstream's `MediaThumbnailService` is stateless: WinRT's shell thumbnail cache sits behind it. On Linux there is
//! no such broker, and a video frame costs an ffmpeg run, so the port keeps its own small **optional** cache. The
//! service works without it (the caller passes `None`); when enabled, the UI layer bounds it by size and age.
//!
//! # Layout
//!
//! ```text
//! <cache>/Thumbnails/<blake2-ish key>-<size>.jpg   (or .png for images with alpha)
//! ```
//!
//! The key is derived from the source path plus its modification time and size, so an edited file gets a new entry
//! instead of a stale picture, and the extension is the encoded format. Nothing here knows about UI types or the
//! playlist collage cache (`<cache>/PlaylistThumbnails`, P2-B4).
//!
//! # Bounds and eviction
//!
//! Every write first trims the directory to [`ThumbnailCache::max_bytes`] by deleting the oldest entries (by
//! modification time). That is a linear scan of the directory, which is cheap for the few thousand entries a
//! bounded cache holds and needs no index file that could get out of sync.
//!
//! # Atomic writes
//!
//! Writes go to a temporary file in the same directory and are renamed into place, so a reader never sees a
//! half-written image and two processes writing the same entry cannot corrupt each other.
//!
//! # Failure is not an error
//!
//! Any I/O failure (permissions, full disk, a vanished cache directory) is treated as a cache miss on read and a
//! skipped write, never as an error to the caller: the thumbnail can always be regenerated.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use screenbox_core::services::{Thumbnail, ThumbnailFormat};

/// A bounded directory of encoded thumbnails keyed by source identity.
#[derive(Clone, Debug)]
pub struct ThumbnailCache {
    directory: PathBuf,
    max_bytes: u64,
    max_age: Option<std::time::Duration>,
}

impl ThumbnailCache {
    /// The default size budget: 32 MiB, enough for a few thousand thumbnails at ~5–15 KB each.
    pub const DEFAULT_MAX_BYTES: u64 = 32 * 1024 * 1024;

    /// Creates a cache rooted at `directory` with the default budget.
    #[must_use]
    pub fn new(directory: impl Into<PathBuf>) -> Self {
        Self {
            directory: directory.into(),
            max_bytes: Self::DEFAULT_MAX_BYTES,
            max_age: None,
        }
    }

    /// Sets the size budget in bytes (builder form).
    #[must_use]
    pub fn max_bytes(mut self, max_bytes: u64) -> Self {
        self.max_bytes = max_bytes;
        self
    }

    /// Drops entries older than `max_age` (builder form); `None` keeps them until the size budget evicts them.
    #[must_use]
    pub fn max_age(mut self, max_age: std::time::Duration) -> Self {
        self.max_age = Some(max_age);
        self
    }

    /// The cache directory.
    #[must_use]
    pub fn directory(&self) -> &Path {
        &self.directory
    }

    /// The cache key for a file: its path, size and modification time, hashed.
    #[must_use]
    pub fn key_for(path: &Path) -> u64 {
        let mut hasher = Fnv1a::new();
        hasher.write(path.to_string_lossy().as_bytes());
        if let Ok(metadata) = fs::metadata(path) {
            hasher.write(&metadata.len().to_le_bytes());
            if let Ok(modified) = metadata.modified() {
                let seconds = modified
                    .duration_since(UNIX_EPOCH)
                    .map_or(0, |duration| duration.as_secs());
                hasher.write(&seconds.to_le_bytes());
            }
        }
        hasher.finish()
    }

    /// The cache file for `key` and `requested_size` in `format`.
    #[must_use]
    pub fn entry_path(&self, key: u64, requested_size: u32, format: ThumbnailFormat) -> PathBuf {
        self.directory
            .join(format!("{key:016x}-{requested_size}{}", format.extension()))
    }

    /// Looks up a cached thumbnail; `None` on a miss or any read failure.
    #[must_use]
    pub fn get(&self, key: u64, requested_size: u32, format: ThumbnailFormat) -> Option<Thumbnail> {
        let path = self.entry_path(key, requested_size, format);
        let data = fs::read(path).ok()?;
        if data.is_empty() {
            return None;
        }
        // The pixel size is not in the file name, so read the image header. `into_dimensions` parses only the
        // header, not the pixel data, so a hit costs a few hundred bytes of decoding. A corrupt entry is a miss.
        let (width, height) = image::ImageReader::new(std::io::Cursor::new(&data))
            .with_guessed_format()
            .ok()?
            .into_dimensions()
            .ok()?;
        Some(Thumbnail::new(data, format, width, height))
    }

    /// Stores `thumbnail` under `key`, then enforces the size budget.
    ///
    /// Failures are swallowed: the caller already has the thumbnail in hand.
    pub fn put(&self, key: u64, requested_size: u32, thumbnail: &Thumbnail) {
        if thumbnail.data.is_empty() {
            return;
        }
        if fs::create_dir_all(&self.directory).is_err() {
            return;
        }
        let target = self.entry_path(key, requested_size, thumbnail.format);
        let temporary = self
            .directory
            .join(format!(".tmp-{key:016x}-{requested_size}-{}", std::process::id()));
        if fs::write(&temporary, &thumbnail.data).is_err() {
            let _ = fs::remove_file(&temporary);
            return;
        }
        if fs::rename(&temporary, &target).is_err() {
            let _ = fs::remove_file(&temporary);
            return;
        }
        self.trim();
    }

    /// Removes the entry for `key` and `requested_size` in `format`, if present.
    pub fn remove(&self, key: u64, requested_size: u32, format: ThumbnailFormat) {
        let _ = fs::remove_file(self.entry_path(key, requested_size, format));
    }

    /// Empties the cache directory of entries; returns how many files were removed.
    pub fn clear(&self) -> usize {
        let Ok(entries) = fs::read_dir(&self.directory) else {
            return 0;
        };
        let mut removed = 0;
        for entry in entries.flatten() {
            if entry.file_type().is_ok_and(|kind| kind.is_file()) && fs::remove_file(entry.path()).is_ok() {
                removed += 1;
            }
        }
        removed
    }

    /// Deletes the oldest entries until the directory fits the size budget.
    fn trim(&self) {
        let Ok(entries) = fs::read_dir(&self.directory) else {
            return;
        };
        let now = SystemTime::now();
        let mut files: Vec<(SystemTime, u64, PathBuf)> = Vec::new();
        for entry in entries.flatten() {
            let Ok(metadata) = entry.metadata() else {
                continue;
            };
            if !metadata.is_file() {
                continue;
            }
            let modified = metadata.modified().unwrap_or(UNIX_EPOCH);
            files.push((modified, metadata.len(), entry.path()));
        }

        if let Some(max_age) = self.max_age {
            for (modified, _, path) in &files {
                if now.duration_since(*modified).is_ok_and(|age| age > max_age) {
                    let _ = fs::remove_file(path);
                }
            }
            files.retain(|(modified, _, _)| !now.duration_since(*modified).is_ok_and(|age| age > max_age));
        }

        let mut total: u64 = files.iter().map(|(_, size, _)| *size).sum();
        if total <= self.max_bytes {
            return;
        }
        // Oldest first; remove until within budget.
        files.sort_by_key(|(modified, _, _)| *modified);
        for (_, size, path) in files {
            if total <= self.max_bytes {
                break;
            }
            if fs::remove_file(&path).is_ok() {
                total = total.saturating_sub(size);
            }
        }
    }
}

/// A tiny FNV-1a 64-bit hasher, enough to key cache files without pulling a hash crate in.
struct Fnv1a(u64);

impl Fnv1a {
    fn new() -> Self {
        Self(0xcbf2_9ce4_8422_2325)
    }

    fn write(&mut self, bytes: &[u8]) {
        for byte in bytes {
            self.0 ^= u64::from(*byte);
            self.0 = self.0.wrapping_mul(0x0000_0100_0000_01b3);
        }
    }

    fn finish(&self) -> u64 {
        self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TempDir;

    fn jpeg_thumbnail() -> Thumbnail {
        let image = image::DynamicImage::new_rgb8(4, 3);
        let mut bytes = Vec::new();
        image
            .write_to(&mut std::io::Cursor::new(&mut bytes), image::ImageFormat::Jpeg)
            .unwrap();
        Thumbnail::new(bytes, ThumbnailFormat::Jpeg, 4, 3)
    }

    #[test]
    fn put_then_get_returns_the_same_thumbnail() {
        let dir = TempDir::new("cache");
        let cache = ThumbnailCache::new(dir.join("Thumbnails"));
        let thumbnail = jpeg_thumbnail();

        cache.put(42, 128, &thumbnail);
        let hit = cache.get(42, 128, ThumbnailFormat::Jpeg).expect("cached");

        assert_eq!(hit.data, thumbnail.data);
        assert_eq!((hit.width, hit.height), (4, 3));
    }

    #[test]
    fn miss_on_unknown_key_and_wrong_format() {
        let dir = TempDir::new("cache");
        let cache = ThumbnailCache::new(dir.join("Thumbnails"));
        cache.put(42, 128, &jpeg_thumbnail());
        assert!(cache.get(7, 128, ThumbnailFormat::Jpeg).is_none());
        assert!(cache.get(42, 64, ThumbnailFormat::Jpeg).is_none());
        assert!(cache.get(42, 128, ThumbnailFormat::Png).is_none());
    }

    #[test]
    fn corrupt_entry_reads_as_a_miss_not_a_panic() {
        let dir = TempDir::new("cache");
        let cache = ThumbnailCache::new(dir.join("Thumbnails"));
        let target = cache.entry_path(9, 128, ThumbnailFormat::Jpeg);
        fs::create_dir_all(cache.directory()).unwrap();
        fs::write(target, b"garbage").unwrap();
        assert!(cache.get(9, 128, ThumbnailFormat::Jpeg).is_none());
    }

    #[test]
    fn trim_evicts_the_oldest_entries_to_fit_the_budget() {
        let dir = TempDir::new("cache");
        let cache = ThumbnailCache::new(dir.join("Thumbnails")).max_bytes(10);
        let thumbnail = Thumbnail::new(vec![0_u8; 8], ThumbnailFormat::Jpeg, 1, 1);
        // Store three 8-byte entries directly (no image decode on get path here); budget 10 bytes keeps one.
        cache.put(1, 1, &thumbnail);
        std::thread::sleep(std::time::Duration::from_millis(20));
        cache.put(2, 1, &thumbnail);
        std::thread::sleep(std::time::Duration::from_millis(20));
        cache.put(3, 1, &thumbnail);

        let remaining: Vec<_> = fs::read_dir(cache.directory())
            .unwrap()
            .flatten()
            .map(|entry| entry.file_name())
            .collect();
        assert_eq!(
            remaining.len(),
            1,
            "budget of 10 bytes keeps one 8-byte entry: {remaining:?}"
        );
    }

    #[test]
    fn clear_removes_every_entry() {
        let dir = TempDir::new("cache");
        let cache = ThumbnailCache::new(dir.join("Thumbnails"));
        cache.put(1, 64, &jpeg_thumbnail());
        cache.put(2, 64, &jpeg_thumbnail());
        assert_eq!(cache.clear(), 2);
        assert!(cache.get(1, 64, ThumbnailFormat::Jpeg).is_none());
    }

    #[test]
    fn key_changes_when_the_file_changes() {
        let dir = TempDir::new("cache");
        let path = dir.join("a.mp4");
        fs::write(&path, b"one").unwrap();
        let first = ThumbnailCache::key_for(&path);
        fs::write(&path, b"two-two").unwrap();
        let second = ThumbnailCache::key_for(&path);
        assert_ne!(first, second);
        assert_eq!(second, ThumbnailCache::key_for(&path));
    }

    #[test]
    fn missing_file_has_a_stable_key() {
        let dir = TempDir::new("cache");
        let path = dir.join("missing.mp4");
        assert_eq!(ThumbnailCache::key_for(&path), ThumbnailCache::key_for(&path));
    }

    #[test]
    fn writes_leave_no_temporary_files_behind() {
        let dir = TempDir::new("cache");
        let cache = ThumbnailCache::new(dir.join("Thumbnails"));
        cache.put(5, 32, &jpeg_thumbnail());
        let names: Vec<String> = fs::read_dir(cache.directory())
            .unwrap()
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect();
        assert!(names.iter().all(|name| !name.starts_with(".tmp-")), "{names:?}");
    }
}
