//! External subtitle discovery over the filesystem (`SubtitleService`, P2-B4).
//!
//! The matching rules — tokenizing a file name, the strict token skeleton, the partial-token fallback, the
//! preferred-track index — live in [`screenbox_core::services::subtitles`] because they are pure and the core is
//! where both the playback layer and this crate can reach them. This module supplies the two things the core cannot:
//! a folder to search and a way to read it.
//!
//! | Upstream | Port |
//! |---|---|
//! | `SubtitleService(IFilesService, ILogger)` | [`FileSubtitleService::new`] |
//! | `FindSubtitlesForFileAsync(file, neighboringFilesQuery, token)` | [`FileSubtitleService::find_subtitles_for_file`] |
//! | `MatchSubtitleCandidates` | [`screenbox_core::services::subtitles::match_subtitle_files`] |
//! | `QueryOptions(DefaultQuery, SupportedSubtitleFormats)` + `ApplicationSearchFilter` | [`subtitle_query`] |
//!
//! # Two paths
//!
//! When the queue already built a neighbouring-file query for the folder, the service reads the first
//! [`MAX_NEIGHBORING_FILES`] entries of that query and
//! filters them by name. When there is no query — or the query yields no subtitle — the service builds its own,
//! filtered to subtitle extensions and the strict name pattern. If that returns nothing and the name has more than
//! one token, it re-runs with the shorter pattern: the same two strategies as the in-memory matcher, only pushed
//! down into the directory read.
//!
//! # Deviation (upstream bug): the neighbouring query never contains a subtitle
//!
//! Upstream's `FindSubtitlesForFileAsync` treats the neighbouring query as a fast path and returns its filtered
//! result **without a fallback**. But that query is the queue's, built by `GetNeighboringFilesQueryAsync` with
//! `new QueryOptions(CommonFileQuery.DefaultQuery, FilesHelpers.SupportedFormats)`, and `SupportedFormats` is
//! video + audio + playlists — no subtitle extension is in it. `MatchSubtitleCandidates` then rejects every
//! candidate with `IsSupportedSubtitle`, so the fast path always returns an empty list, and because there is no
//! fallback, external subtitles are *never* discovered for a video opened from a folder. That is the common case:
//! `CompositeTrackPickerViewModel` passes the queue session's query.
//!
//! The port keeps the query parameter but treats a miss as "try the dedicated query" instead of "give up", so the
//! working path is always reached. A caller that supplies a query which *does* include subtitles (an all-files
//! listing) still gets the fast path.
//!
//! # Deviation: no Windows Search
//!
//! Upstream's `ApplicationSearchFilter` is an AQS string handed to the shell index. The port's
//! [`QueryOptions::name_pattern`](screenbox_core::services::QueryOptions::name_pattern) is a `*` glob matched with
//! the same linear algorithm as [`name_pattern_matches`](screenbox_core::services::name_pattern_matches), so a
//! hostile name cannot make the read quadratic. The glob is built from the same tokens as the in-memory matcher, so
//! both paths find the same set of files.
//!
//! # Deviation: `ApplyNewQueryOptions`
//!
//! Upstream mutates the live `StorageFileQueryResult` and re-reads it. A [`DirectoryQuery`] is immutable, so the
//! fallback builds a second query over the same folder. The observable behaviour is identical — the second read
//! sees the current directory contents — and no state is shared with the caller.

use std::sync::Arc;

use screenbox_core::helpers::CancellationToken;
use screenbox_core::helpers::files::SUPPORTED_SUBTITLE_FORMATS;
use screenbox_core::models::{MediaFile, NeighboringFilesQuery};
use screenbox_core::services::subtitles::{
    MAX_NEIGHBORING_FILES, SubtitleService, fallback_tokens, match_subtitle_files, subtitle_name_pattern,
    tokenize_file_name,
};
use screenbox_core::services::{FilesService, QueryOptions};

use crate::files::DirectoryQuery;

/// The query the fallback path builds: subtitle extensions plus a name pattern.
///
/// Exposed so the service's two strategies can be tested without a filesystem and so a future search backend can
/// reuse the same filter.
#[must_use]
pub fn subtitle_query(pattern: &str) -> QueryOptions {
    QueryOptions::for_file_types(SUPPORTED_SUBTITLE_FORMATS.iter().copied()).with_name_pattern(pattern)
}

/// The Linux [`SubtitleService`]: reads a folder and applies the core's name rules.
pub struct FileSubtitleService {
    files: Arc<dyn FilesService>,
}

impl std::fmt::Debug for FileSubtitleService {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("FileSubtitleService")
            .finish_non_exhaustive()
    }
}

impl FileSubtitleService {
    /// Creates the service over a filesystem service.
    #[must_use]
    pub fn new(files: Arc<dyn FilesService>) -> Self {
        Self { files }
    }

    /// Reads up to [`MAX_NEIGHBORING_FILES`] entries of `query` and keeps the subtitles that belong to `file`.
    ///
    /// A failed read yields an empty vector: upstream catches the enumeration exception, logs it and returns
    /// `Array.Empty<StorageFile>()`, and a subtitle search must never break playback.
    fn find_in_neighboring_query(
        &self,
        file: &MediaFile,
        query: &dyn NeighboringFilesQuery,
        cancellation_token: &CancellationToken,
    ) -> Vec<MediaFile> {
        let candidates = query.files_in_range(0, MAX_NEIGHBORING_FILES);
        if cancellation_token.is_cancelled() {
            return Vec::new();
        }
        match_subtitle_files(file.name(), &candidates)
    }

    /// Builds a subtitle query for `file`'s folder and runs the strict pass, then the fallback pass.
    fn find_in_new_query(&self, file: &MediaFile, cancellation_token: &CancellationToken) -> Vec<MediaFile> {
        let tokens = tokenize_file_name(file.name());
        if tokens.is_empty() {
            return Vec::new();
        }

        let strict_pattern = subtitle_name_pattern(&tokens);
        let Some(mut subtitles) = self.read_query(file, &strict_pattern, cancellation_token) else {
            return Vec::new();
        };
        if !subtitles.is_empty() || cancellation_token.is_cancelled() {
            return subtitles;
        }

        // Strategy B: drop the last token (at most three remain) and search again. A missing year in the subtitle
        // name no longer blocks the match.
        let fallback = fallback_tokens(&tokens);
        if fallback.is_empty() {
            return subtitles;
        }
        subtitles = self
            .read_query(file, &subtitle_name_pattern(fallback), cancellation_token)
            .unwrap_or_default();
        subtitles
    }

    /// Builds and reads one subtitle query, or `None` when the folder cannot be listed.
    fn read_query(
        &self,
        file: &MediaFile,
        pattern: &str,
        cancellation_token: &CancellationToken,
    ) -> Option<Vec<MediaFile>> {
        if cancellation_token.is_cancelled() {
            return None;
        }
        let options = subtitle_query(pattern);
        let query = self.files.get_neighboring_files_query(file, Some(&options))?;
        if cancellation_token.is_cancelled() {
            return None;
        }
        Some(query.files_in_range(0, MAX_NEIGHBORING_FILES))
    }
}

impl SubtitleService for FileSubtitleService {
    fn find_subtitles_for_file(
        &self,
        file: &MediaFile,
        neighboring: Option<&dyn NeighboringFilesQuery>,
        cancellation_token: &CancellationToken,
    ) -> Vec<MediaFile> {
        if cancellation_token.is_cancelled() {
            return Vec::new();
        }
        // An empty name has no tokens, so no pattern can match it; check before touching the disk.
        if tokenize_file_name(file.name()).is_empty() {
            return Vec::new();
        }
        // See the module docs: upstream's neighbouring-query fast path can never match, so a miss falls through
        // to the dedicated subtitle query rather than ending the search.
        if let Some(query) = neighboring {
            let matches = self.find_in_neighboring_query(file, query, cancellation_token);
            if !matches.is_empty() || cancellation_token.is_cancelled() {
                return matches;
            }
        }
        self.find_in_new_query(file, cancellation_token)
    }
}

/// Builds a [`DirectoryQuery`] over `folder`, filtered to subtitle extensions and `pattern`.
///
/// The free-function form of the service's fallback read, for callers that already have a folder path. `None` when
/// the folder cannot be read.
#[must_use]
pub fn read_subtitle_folder(folder: &std::path::Path, pattern: &str) -> Option<DirectoryQuery> {
    DirectoryQuery::build(folder, &subtitle_query(pattern))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::{FakePicker, FakeShell, FsFilesService, XdgDirs};
    use crate::test_support::TempDir;

    fn write(dir: &TempDir, name: &str) {
        std::fs::write(dir.join(name), b"").expect("write scratch file");
    }

    fn service_for(dir: &TempDir) -> FileSubtitleService {
        let dirs = XdgDirs::resolve().with_overrides(
            Some(dir.path().to_path_buf()),
            Some(dir.path().to_path_buf()),
            Some(dir.path().to_path_buf()),
        );
        FileSubtitleService::new(Arc::new(FsFilesService::with_collaborators(
            dirs,
            Arc::new(FakeShell::new()),
            Arc::new(FakePicker::cancelling()),
        )))
    }

    #[test]
    fn the_fallback_query_filters_to_subtitle_extensions() {
        let options = subtitle_query("Iron*Man*2008*");
        assert_eq!(options.name_pattern.as_deref(), Some("Iron*Man*2008*"));
        assert_eq!(options.file_types.len(), SUPPORTED_SUBTITLE_FORMATS.len());
        assert!(options.matches(&MediaFile::new("/movies/Iron.Man.2008.en.srt")));
        assert!(!options.matches(&MediaFile::new("/movies/Iron.Man.2008.mkv")));
        assert!(!options.matches(&MediaFile::new("/movies/Other.srt")));
    }

    #[test]
    fn a_folder_read_applies_the_strict_pattern() {
        let dir = TempDir::new("subtitles-strict");
        for name in [
            "Iron.Man.2008.en.srt",
            "Iron.Man.2008.fr.ass",
            "Other.Movie.srt",
            "Iron.Man.2008.mkv",
        ] {
            write(&dir, name);
        }
        let query = read_subtitle_folder(dir.path(), "Iron*Man*2008*").expect("folder readable");
        let names = query
            .files_in_range(0, 10)
            .into_iter()
            .map(|file| file.name().to_string())
            .collect::<Vec<_>>();
        assert_eq!(names, ["Iron.Man.2008.en.srt", "Iron.Man.2008.fr.ass"]);
    }

    #[test]
    fn an_unreadable_folder_yields_no_query() {
        assert!(read_subtitle_folder(std::path::Path::new("/nonexistent/sbx-subtitles"), "a*").is_none());
    }

    #[test]
    fn the_strict_pass_finds_subtitles_next_to_the_video() {
        let dir = TempDir::new("subtitles-service");
        for name in [
            "Iron.Man.2008.en.srt",
            "Iron.Man.2008.fr.ass",
            "Iron.Man.2008.mkv",
            "Other.Movie.srt",
        ] {
            write(&dir, name);
        }
        let service = service_for(&dir);
        let video = MediaFile::new(dir.join("Iron.Man.2008.mkv").to_string_lossy());

        let found = service.find_subtitles_for_file(&video, None, &CancellationToken::new());
        let names = found.iter().map(|file| file.name()).collect::<Vec<_>>();
        assert_eq!(names, ["Iron.Man.2008.en.srt", "Iron.Man.2008.fr.ass"]);
    }

    #[test]
    fn the_fallback_pass_runs_when_the_year_is_missing() {
        let dir = TempDir::new("subtitles-fallback");
        for name in ["Iron.Man.en.srt", "Iron.Man.2008.mkv", "Something.Else.srt"] {
            write(&dir, name);
        }
        let service = service_for(&dir);
        let video = MediaFile::new(dir.join("Iron.Man.2008.mkv").to_string_lossy());

        let found = service.find_subtitles_for_file(&video, None, &CancellationToken::new());
        let names = found.iter().map(|file| file.name()).collect::<Vec<_>>();
        assert_eq!(names, ["Iron.Man.en.srt"]);
    }

    #[test]
    fn a_neighboring_query_without_subtitles_falls_through_to_the_dedicated_query() {
        let dir = TempDir::new("subtitles-neighboring");
        for name in ["Iron.Man.2008.en.srt", "Iron.Man.2008.mkv", "Other.srt"] {
            write(&dir, name);
        }
        let service = service_for(&dir);
        let video = MediaFile::new(dir.join("Iron.Man.2008.mkv").to_string_lossy());

        // The queue builds its query over `FilesHelpers.SupportedFormats` — video, audio and playlists, but not
        // subtitles — so it cannot contain a candidate. Upstream returns an empty list here; the port falls
        // through to its own subtitle query and finds the subtitle.
        let queue_query =
            DirectoryQuery::build(dir.path(), &QueryOptions::supported_formats()).expect("folder");
        assert_eq!(
            queue_query.len(),
            1,
            "only the video passes the supported-format filter"
        );

        let found = service.find_subtitles_for_file(&video, Some(&queue_query), &CancellationToken::new());
        let names = found.iter().map(|file| file.name()).collect::<Vec<_>>();
        assert_eq!(names, ["Iron.Man.2008.en.srt"]);
    }

    #[test]
    fn a_neighboring_query_that_does_list_subtitles_is_used_directly() {
        let dir = TempDir::new("subtitles-neighboring-all");
        for name in ["Iron.Man.2008.en.srt", "Iron.Man.2008.mkv", "Other.srt"] {
            write(&dir, name);
        }
        let service = service_for(&dir);
        let video = MediaFile::new(dir.join("Iron.Man.2008.mkv").to_string_lossy());

        // An all-files listing: the name rule filters it, and the result is the same as the dedicated query.
        let all_files = DirectoryQuery::build(dir.path(), &QueryOptions::default()).expect("folder");
        let found = service.find_subtitles_for_file(&video, Some(&all_files), &CancellationToken::new());
        let names = found.iter().map(|file| file.name()).collect::<Vec<_>>();
        assert_eq!(names, ["Iron.Man.2008.en.srt"]);
    }

    #[test]
    fn cancellation_and_empty_names_find_nothing() {
        let dir = TempDir::new("subtitles-cancel");
        write(&dir, "Iron.Man.2008.en.srt");
        let service = service_for(&dir);
        let video = MediaFile::new(dir.join("Iron.Man.2008.mkv").to_string_lossy());

        assert!(
            service
                .find_subtitles_for_file(&video, None, &CancellationToken::cancelled())
                .is_empty()
        );
        // A dotfile whose whole name is its extension has no tokens, so nothing is read.
        assert!(
            service
                .find_subtitles_for_file(
                    &MediaFile::new(dir.join(".mkv").to_string_lossy()),
                    None,
                    &CancellationToken::new()
                )
                .is_empty()
        );
    }
}
