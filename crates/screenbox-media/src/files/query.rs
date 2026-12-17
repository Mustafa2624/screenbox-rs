//! The directory-backed [`NeighboringFilesQuery`] (`StorageFileQueryResult`).
//!
//! Upstream's query result is a live WinRT view over a folder: `GetFilesAsync(start, count)` pages through it and
//! `FindStartIndexAsync(file)` locates a file inside it. On Linux a directory listing is a `readdir`, so the port
//! materialises the filtered list once when the query is built and answers the three operations from memory.
//!
//! # Order
//!
//! Results are sorted by name, ASCII case-insensitively, with ties broken by the exact name. That reproduces the
//! Windows default file query (`CommonFileQuery.DefaultQuery` sorts by `System.ItemNameDisplay`) closely enough for
//! next/previous navigation to be predictable, and it makes the port's behaviour independent of the filesystem's
//! directory order, which is not stable across filesystems.
//!
//! # Contents
//!
//! The query holds files only, because `GetFilesAsync` returns files. Subdirectories are a different query
//! (`GetSupportedItems`), and a file's neighbours are never folders.

use std::path::{Path, PathBuf};

use screenbox_core::models::{MediaFile, NeighboringFilesQuery};
use screenbox_core::services::QueryOptions;

/// A snapshot of the files in one folder that pass a [`QueryOptions`].
#[derive(Debug, Clone)]
pub struct DirectoryQuery {
    folder: PathBuf,
    files: Vec<MediaFile>,
}

impl DirectoryQuery {
    /// Reads `folder` and keeps the files that pass `options`.
    ///
    /// Returns `None` when the directory cannot be read, which is upstream's `catch → null` in
    /// `GetNeighboringFilesQueryAsync`.
    #[must_use]
    pub fn build(folder: &Path, options: &QueryOptions) -> Option<Self> {
        let entries = std::fs::read_dir(folder).ok()?;
        let mut files: Vec<MediaFile> = entries
            .filter_map(Result::ok)
            .filter(|entry| entry.file_type().is_ok_and(|file_type| file_type.is_file()))
            .map(|entry| MediaFile::new(entry.path().to_string_lossy().into_owned()))
            .filter(|file| options.matches(file))
            .collect();
        files.sort_by(|left, right| {
            let left_name = left.name();
            let right_name = right.name();
            left_name
                .to_ascii_lowercase()
                .cmp(&right_name.to_ascii_lowercase())
                .then_with(|| left_name.cmp(right_name))
        });
        Some(Self {
            folder: folder.to_path_buf(),
            files,
        })
    }

    /// The folder this query reads.
    #[must_use]
    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// The files the query holds, in result order.
    #[must_use]
    pub fn files(&self) -> &[MediaFile] {
        &self.files
    }
}

impl NeighboringFilesQuery for DirectoryQuery {
    fn index_of(&self, file: &MediaFile) -> Option<usize> {
        // Compare canonically when both sides exist so a symlinked or `./`-prefixed path still matches; fall back
        // to the literal string when it does not, which keeps a not-yet-existing file findable by path.
        let wanted = std::fs::canonicalize(file.path()).ok();
        self.files.iter().position(|candidate| {
            match (&wanted, std::fs::canonicalize(candidate.path()).ok()) {
                (Some(wanted), Some(candidate)) => *wanted == candidate,
                _ => candidate.path() == file.path(),
            }
        })
    }

    fn len(&self) -> usize {
        self.files.len()
    }

    fn files_in_range(&self, start: usize, end: usize) -> Vec<MediaFile> {
        if start >= end {
            return Vec::new();
        }
        let end = end.min(self.files.len());
        if start >= end {
            return Vec::new();
        }
        self.files
            .get(start..end)
            .map(<[MediaFile]>::to_vec)
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use screenbox_core::helpers::files::{SUPPORTED_FORMATS, SUPPORTED_SUBTITLE_FORMATS};

    /// Creates a directory with `names` as empty files.
    fn scratch(name: &str, names: &[&str]) -> PathBuf {
        let root = std::env::temp_dir().join(format!("sbx-query-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).expect("create scratch");
        for name in names {
            std::fs::write(root.join(name), b"x").expect("write");
        }
        root
    }

    #[test]
    fn query_keeps_only_supported_files_sorted_by_name() {
        let root = scratch(
            "filter",
            &["b.mkv", "A.mp3", "c.txt", "d.m3u", "notes.md", "E.FLAC"],
        );
        let query = DirectoryQuery::build(&root, &QueryOptions::supported_formats()).expect("query");
        let names: Vec<&str> = query.files().iter().map(MediaFile::name).collect();
        assert_eq!(names, vec!["A.mp3", "b.mkv", "d.m3u", "E.FLAC"]);
        assert_eq!(query.len(), 4);
        assert!(!query.is_empty());
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn explicit_extensions_restrict_the_result() {
        let root = scratch("subtitles", &["movie.srt", "movie.ass", "movie.mkv", "movie.vtt"]);
        let query = DirectoryQuery::build(
            &root,
            &QueryOptions::for_file_types(SUPPORTED_SUBTITLE_FORMATS.iter().copied()),
        )
        .expect("query");
        let names: Vec<&str> = query.files().iter().map(MediaFile::name).collect();
        assert_eq!(names, vec!["movie.ass", "movie.srt", "movie.vtt"]);
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn name_pattern_filters_the_result() {
        let root = scratch(
            "pattern",
            &["Iron.Man.2008.srt", "Iron.Man.2007.srt", "Other.srt"],
        );
        let options = QueryOptions::for_file_types([".srt"]).with_name_pattern("Iron*2008*");
        let query = DirectoryQuery::build(&root, &options).expect("query");
        let names: Vec<&str> = query.files().iter().map(MediaFile::name).collect();
        assert_eq!(names, vec!["Iron.Man.2008.srt"]);
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn index_and_ranges_behave_like_find_start_index_and_get_files() {
        let root = scratch("ranges", &["a.mkv", "b.mkv", "c.mkv", "d.mkv"]);
        let query = DirectoryQuery::build(&root, &QueryOptions::supported_formats()).expect("query");

        let b = MediaFile::new(root.join("b.mkv").to_string_lossy().into_owned());
        assert_eq!(query.index_of(&b), Some(1));
        let missing = MediaFile::new(root.join("zzz.mkv").to_string_lossy().into_owned());
        assert_eq!(query.index_of(&missing), None);

        let after: Vec<String> = query
            .files_in_range(2, usize::MAX)
            .iter()
            .map(|file| file.name().to_string())
            .collect();
        assert_eq!(after, vec!["c.mkv", "d.mkv"]);

        let before: Vec<String> = query
            .files_in_range(0, 2)
            .iter()
            .map(|file| file.name().to_string())
            .collect();
        assert_eq!(before, vec!["a.mkv", "b.mkv"]);

        // Degenerate and out-of-bounds ranges are empty rather than a panic.
        assert!(query.files_in_range(2, 2).is_empty());
        assert!(query.files_in_range(9, 2).is_empty());
        assert!(query.files_in_range(9, usize::MAX).is_empty());
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn unreadable_folder_yields_no_query() {
        let missing = std::env::temp_dir().join("sbx-query-does-not-exist-xyz");
        let _ = std::fs::remove_dir_all(&missing);
        assert!(DirectoryQuery::build(&missing, &QueryOptions::supported_formats()).is_none());
    }

    #[test]
    fn a_file_is_not_a_query_folder() {
        let root = scratch("file", &["a.mkv"]);
        assert!(DirectoryQuery::build(&root.join("a.mkv"), &QueryOptions::supported_formats()).is_none());
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn empty_folder_produces_an_empty_query() {
        let root = scratch("empty", &[]);
        let query = DirectoryQuery::build(&root, &QueryOptions::supported_formats()).expect("query");
        assert!(query.is_empty());
        assert_eq!(query.len(), 0);
        assert_eq!(query.folder(), root.as_path());
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn supported_format_table_drives_the_default_filter() {
        // A file of every supported extension is kept; this is the exhaustive classification check at the query
        // level (the table itself is verified in `screenbox-core`).
        let names: Vec<String> = SUPPORTED_FORMATS
            .iter()
            .map(|extension| format!("file{extension}"))
            .collect();
        let borrowed: Vec<&str> = names.iter().map(String::as_str).collect();
        let root = scratch("all-formats", &borrowed);
        let query = DirectoryQuery::build(&root, &QueryOptions::supported_formats()).expect("query");
        assert_eq!(query.len(), SUPPORTED_FORMATS.len());
        std::fs::remove_dir_all(&root).ok();
    }
}
