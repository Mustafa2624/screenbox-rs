//! Subtitle discovery and preferred-track selection (T2.4.3).
//!
//! The five cases are the port of `Screenbox.Core.Tests/Services/SubtitleServiceTests.cs`. The three
//! `MatchSubtitleFileNames` cases run against the pure matcher in `screenbox_core::services::subtitles` — the same
//! code the service uses — and the two `FindPreferredSubtitleIndex` cases run against the trait's default
//! implementation through [`FileSubtitleService`], so the port's public entry points are what the assertions cover.
//!
//! Added on top: a real-directory discovery case (upstream's service test could not express one without WinRT
//! storage) and the language-tag conversion that feeds track construction.

use std::path::PathBuf;
use std::sync::Arc;

use screenbox_core::helpers::CancellationToken;
use screenbox_core::helpers::language::{track_language, try_convert_iso6392_to_iso6391};
use screenbox_core::models::MediaFile;
use screenbox_core::services::subtitles::{
    SubtitleLanguage, SubtitleService, match_subtitle_file_names, match_subtitle_files,
};
use screenbox_media::files::{FakePicker, FakeShell, FsFilesService, XdgDirs};
use screenbox_media::subtitles::FileSubtitleService;

fn names(values: &[&str]) -> Vec<String> {
    values.iter().map(|value| (*value).to_string()).collect()
}

fn service() -> FileSubtitleService {
    let dirs = XdgDirs::resolve();
    FileSubtitleService::new(Arc::new(FsFilesService::with_collaborators(
        dirs,
        Arc::new(FakeShell::new()),
        Arc::new(FakePicker::cancelling()),
    )))
}

// ---------------------------------------------------------------- MatchSubtitleFileNames

/// `MatchSubtitleFileNames_StrictSkeletonMatch_FindsMatchingSubtitlesOnly`.
#[test]
fn strict_skeleton_match_finds_only_matching_subtitles() {
    let candidates = names(&[
        "Iron.Man.2008.en.srt",
        "Iron Man 2008 (1080p).fr.ass",
        "Iron.Man.2008.mp4",
        "Other.Movie.2008.srt",
    ]);

    let matches = match_subtitle_file_names("Iron.Man.2008.mkv", &candidates);

    assert_eq!(matches.len(), 2);
    assert!(matches.contains(&"Iron.Man.2008.en.srt".to_string()));
    assert!(matches.contains(&"Iron Man 2008 (1080p).fr.ass".to_string()));
}

/// `MatchSubtitleFileNames_WhenStrictFails_FallsBackToPartialTokens`.
#[test]
fn a_strict_failure_falls_back_to_partial_tokens() {
    let candidates = names(&["Iron.Man.en.srt", "Something.Else.srt"]);

    let matches = match_subtitle_file_names("Iron.Man.2008.mkv", &candidates);

    assert_eq!(matches, ["Iron.Man.en.srt"]);
}

// ---------------------------------------------------------------- FindPreferredSubtitleIndex

/// `FindPreferredSubtitleIndex_EmptyPreferencesOrEmptyTracks_ReturnsNegativeOne`.
#[test]
fn empty_preferences_or_empty_tracks_select_nothing() {
    let service = service();
    let tracks = [SubtitleLanguage::new("en", "English")];

    assert_eq!(service.find_preferred_subtitle_index(&[], "en"), None);
    assert_eq!(service.find_preferred_subtitle_index(&tracks, ""), None);
}

/// `FindPreferredSubtitleIndex_SingleTrackWithPreference_SelectsZero`.
#[test]
fn a_single_track_is_selected_with_a_preference() {
    let service = service();
    let tracks = [SubtitleLanguage::new("ja", "Japanese")];

    assert_eq!(
        service.find_preferred_subtitle_index(&tracks, "en,English"),
        Some(0)
    );
}

/// `FindPreferredSubtitleIndex_MultipleTracks_MatchesHighestPriorityLanguage`.
#[test]
fn multiple_tracks_match_the_highest_priority_language() {
    let service = service();
    let tracks = [
        SubtitleLanguage::new("fr", "French"),
        SubtitleLanguage::new("es", "Spanish"),
        SubtitleLanguage::new("en", "English"),
    ];

    assert_eq!(service.find_preferred_subtitle_index(&tracks, "es,en"), Some(1));
}

// ---------------------------------------------------------------- discovery over a real folder

/// A temporary directory removed on drop.
struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(label: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "screenbox-subs-{label}-{}-{:?}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|duration| duration.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&path).expect("create scratch directory");
        Self { path }
    }

    fn write(&self, name: &str) -> MediaFile {
        let path = self.path.join(name);
        std::fs::write(&path, b"").expect("write scratch file");
        MediaFile::new(path.to_string_lossy())
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

#[test]
fn discovery_finds_subtitles_in_the_video_folder_and_ignores_other_files() {
    let dir = TempDir::new("discovery");
    let video = dir.write("Iron.Man.2008.mkv");
    dir.write("Iron.Man.2008.en.srt");
    dir.write("Iron.Man.2008.pt-BR.vtt");
    dir.write("Iron.Man.2008.txt");
    dir.write("Unrelated.Movie.srt");

    let service = service();
    let found = service.find_subtitles_for_file(&video, None, &CancellationToken::new());
    let found = found.iter().map(MediaFile::name).collect::<Vec<_>>();
    assert_eq!(
        found,
        ["Iron.Man.2008.en.srt", "Iron.Man.2008.pt-BR.vtt"],
        "only supported subtitle extensions for this video"
    );
}

#[test]
fn the_media_file_helper_and_the_name_helper_agree() {
    let dir = TempDir::new("agree");
    dir.write("Iron.Man.2008.en.srt");
    dir.write("Iron.Man.2008.mkv");
    dir.write("Other.srt");

    let candidates = ["Iron.Man.2008.en.srt", "Iron.Man.2008.mkv", "Other.srt"];
    let by_name = match_subtitle_file_names("Iron.Man.2008.mkv", &names(&candidates));
    assert_eq!(by_name, ["Iron.Man.2008.en.srt"]);

    let files = candidates
        .iter()
        .map(|name| MediaFile::new(dir.path.join(name).to_string_lossy()))
        .collect::<Vec<_>>();
    let by_file = match_subtitle_files("Iron.Man.2008.mkv", &files);
    assert_eq!(
        by_file.iter().map(MediaFile::name).collect::<Vec<_>>(),
        ["Iron.Man.2008.en.srt"]
    );
}

// ---------------------------------------------------------------- language tags

#[test]
fn a_three_letter_track_language_becomes_the_tag_preferences_are_stored_with() {
    // VLC reports `eng`; the picker stores `LanguageTag,Language,PreferredLanguage` and later compares the tag.
    let english = track_language("eng");
    assert_eq!(english.tag, "en");
    assert_eq!(english.display_name, "English");
    assert_eq!(try_convert_iso6392_to_iso6391("eng"), Some("en"));

    let service = service();
    let tracks = [
        SubtitleLanguage::new(&english.tag, &english.display_name),
        SubtitleLanguage::new("fr", "French"),
    ];
    // A preference list stored by the picker for the English track selects it again on the next playback.
    let stored = format!("{},{}", english.tag, english.display_name);
    assert_eq!(service.find_preferred_subtitle_index(&tracks, &stored), Some(0));
}

#[test]
fn a_free_form_track_language_matches_by_name_only() {
    // A label with spaces and parentheses is not a tag, so the track reports no tag and matches by name. (A bare
    // word like `Forced` *is* syntactically a valid primary subtag, so it would become the tag — `Language.IsWellFormed`
    // accepts it upstream too.)
    let commentary = track_language("Director commentary");
    assert_eq!(commentary.tag, "");
    assert_eq!(commentary.display_name, "Director commentary");

    let service = service();
    let tracks = [
        SubtitleLanguage::new(&commentary.tag, &commentary.display_name),
        SubtitleLanguage::new("en", "English"),
    ];
    assert_eq!(
        service.find_preferred_subtitle_index(&tracks, "director commentary"),
        Some(0)
    );
}
