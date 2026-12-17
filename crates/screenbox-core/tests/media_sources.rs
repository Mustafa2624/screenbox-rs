//! Port of `Screenbox.Core.Tests/MediaSources/MediaSourceTests.cs` plus edge cases for the pure media-source
//! layer.
//!
//! Upstream has 13 tests. The first eight are behavioural and are ported below with the same names. The last
//! five (`FileMediaSource_FromStorageFile_StaysPinnedAcrossGC`, `FileMediaSource_ReleaseStorageFile_AllowsGarbageCollection`,
//! `FileMediaSource_FromPath_UpdateStorageFile_UsesWeakReference`, `FileMediaSource_WithToken_UpdateStorageFile_AndRelease_StaysPinned`
//! and `FileMediaSource_SettingTokenPromotesWeakStorageFileToPinned`) verify the WinRT `StorageFile` cache's
//! weak/pinned GC lifetime. The Linux port has no `StorageFile` COM proxy to pin (`FileMediaSource::path` is
//! always synchronously available), so those storage-cache methods are intentionally not ported; the token's
//! persistence semantics are covered by `file_media_source_token_round_trips`.
//!
//! Playlist bytes come from [`MemoryPlaylistReader`], so the core stays I/O-free; the filesystem reader is tested
//! end-to-end in `screenbox-media`.

use std::sync::Arc;

use screenbox_core::enums::MediaPlaybackType;
use screenbox_core::helpers::CancellationToken;
use screenbox_core::helpers::files::{
    SUPPORTED_AUDIO_FORMATS, SUPPORTED_FORMATS, SUPPORTED_PLAYLIST_FORMATS, SUPPORTED_SUBTITLE_FORMATS,
    SUPPORTED_VIDEO_FORMATS, is_supported, is_supported_audio, is_supported_playlist, is_supported_subtitle,
    is_supported_video, media_type_for_extension,
};
use screenbox_core::media_source::{
    DefaultMediaSourceFactory, ExpandableMediaSource, FileMediaSource, MediaSource, MediaSourceError,
    MediaSourceFactory, PlaylistReader, UriMediaSource,
};
use screenbox_core::testing::MemoryPlaylistReader;
use screenbox_core::time::TimeSpan;

fn factory_with(reader: &MemoryPlaylistReader) -> DefaultMediaSourceFactory {
    DefaultMediaSourceFactory::new(Arc::new(reader.clone()))
}

fn factory() -> DefaultMediaSourceFactory {
    DefaultMediaSourceFactory::new(Arc::new(MemoryPlaylistReader::new()))
}

fn expand(
    source: &Arc<dyn MediaSource>,
    cancellation_token: &CancellationToken,
) -> Result<Vec<screenbox_core::media_source::ExpandedMediaItem>, MediaSourceError> {
    source
        .as_expandable()
        .expect("expandable source")
        .expand(cancellation_token)
}

// ---------------------------------------------------------------------------
// Ported upstream tests (behavioural half)
// ---------------------------------------------------------------------------

#[test]
fn file_media_source_from_path_populates_properties() {
    let factory = factory();
    let path = r"C:\Music\TestArtist\AwesomeSong.mp3";
    let source = factory.create(path).expect("file source");

    assert!(source.as_uri().is_none());
    assert!(source.as_expandable().is_none());
    let file_source = source.as_file().expect("IFileMediaSource equivalent");
    assert_eq!(file_source.path(), path);
    assert_eq!(source.location(), path);
    assert_eq!(source.name(), "AwesomeSong.mp3");
    assert_eq!(file_source.file_type(), ".mp3");
    assert_eq!(source.media_type(), MediaPlaybackType::Music);
    assert_eq!(file_source.token(), None);
    assert_eq!(source.to_string(), path);
}

#[test]
fn video_formats_including_ts_and_m2ts_classified_as_video() {
    let factory = factory();
    for path in [
        r"C:\Videos\recording.ts",
        r"C:\Videos\bluray.m2ts",
        r"C:\Videos\clip.mp4",
    ] {
        assert_eq!(
            factory.create(path).expect("video source").media_type(),
            MediaPlaybackType::Video,
            "{path}"
        );
    }
}

#[test]
fn m3u_files_created_as_expandable_media_source() {
    let factory = factory();
    for path in [
        r"C:\Playlists\favorites.m3u",
        r"C:\Playlists\favorites.m3u8",
        r"C:\Playlists\favorites.M3U",
        r"C:\Playlists\favorites.M3U8",
    ] {
        let source = factory.create(path).expect("playlist source");
        assert!(source.as_expandable().is_some(), "{path}");
        assert!(source.as_file().is_some(), "{path}");
        assert_eq!(source.media_type(), MediaPlaybackType::Playlist, "{path}");
        assert!(source.as_uri().is_none(), "{path}");
    }
}

#[test]
fn uri_media_source_from_network_uri_populates_properties() {
    let factory = factory();
    let source = factory
        .create("https://stream.example.com/live/audio.aac")
        .expect("uri source");

    assert!(source.as_file().is_none());
    assert!(source.as_expandable().is_none());
    let uri_source: &UriMediaSource = source.as_uri().expect("IUriMediaSource equivalent");
    assert_eq!(uri_source.uri(), "https://stream.example.com/live/audio.aac");
    assert_eq!(source.location(), "https://stream.example.com/live/audio.aac");
    assert_eq!(source.name(), "audio.aac");
    assert_eq!(source.media_type(), MediaPlaybackType::Unknown);
    assert_eq!(source.to_string(), "https://stream.example.com/live/audio.aac");

    // `Create(Uri)` path.
    let via_uri = factory
        .create_uri("https://stream.example.com/live/audio.aac")
        .expect("uri source");
    assert_eq!(via_uri.location(), source.location());
    assert_eq!(via_uri.name(), "audio.aac");
    assert!(via_uri.as_uri().is_some());
}

#[test]
fn file_uri_normalized_to_file_media_source() {
    let factory = factory();
    for source in [
        factory
            .create("file:///C:/Media/Track01.flac")
            .expect("file uri via create"),
        factory
            .create_uri("file:///C:/Media/Track01.flac")
            .expect("file uri via create_uri"),
    ] {
        let file_source = source.as_file().expect("file source");
        assert_eq!(file_source.path(), r"C:\Media\Track01.flac");
        assert_eq!(source.location(), r"C:\Media\Track01.flac");
        assert_eq!(source.name(), "Track01.flac");
        assert_eq!(source.media_type(), MediaPlaybackType::Music);
    }

    // Percent escapes are decoded and POSIX paths keep `/`.
    let posix = factory
        .create("file:///home/user/My%20Song.mp3")
        .expect("posix file uri");
    assert_eq!(posix.location(), "/home/user/My Song.mp3");
    assert_eq!(posix.name(), "My Song.mp3");
    assert_eq!(posix.media_type(), MediaPlaybackType::Music);

    // A localhost authority is local; other authorities become UNC paths.
    let localhost = factory
        .create("file://localhost/tmp/song.mp3")
        .expect("localhost file uri");
    assert_eq!(localhost.location(), "/tmp/song.mp3");
    let unc = factory
        .create("file://server/share/media/song.mp3")
        .expect("unc file uri");
    assert_eq!(unc.location(), r"\\server\share\media\song.mp3");
    assert_eq!(unc.name(), "song.mp3");
}

#[test]
fn files_helpers_extension_methods_match_correctly() {
    assert!(is_supported_audio(".flac"));
    assert!(is_supported_audio(".mp3"));
    assert!(!is_supported_audio(".mp4"));

    assert!(is_supported_video(".m2ts"));
    assert!(is_supported_video(".ts"));
    assert!(is_supported_video(".mkv"));
    assert!(!is_supported_video(".mp3"));

    assert!(is_supported_playlist(".m3u"));
    assert!(is_supported_playlist(".m3u8"));
    assert!(!is_supported_playlist(".ts"));
}

#[test]
fn m3u_playlist_expand_parses_extinf_and_resolves_relative_paths() {
    let playlist_path = "/tmp/screenbox-media-tests/playlists/test.m3u";
    let reader = MemoryPlaylistReader::new().with_file(
        playlist_path,
        include_bytes!("fixtures/media/playlist.m3u").to_vec(),
    );
    let factory = factory_with(&reader);
    let source = factory.create(playlist_path).expect("playlist source");
    let items = expand(&source, &CancellationToken::new()).expect("expansion succeeds");

    assert_eq!(items.len(), 2);

    assert_eq!(items[0].title.as_deref(), Some("Artist One - Song One"));
    assert_eq!(items[0].duration, Some(TimeSpan::from_secs(180)));
    assert_eq!(
        items[0].source.location(),
        "/tmp/screenbox-media-tests/playlists/song1.mp3"
    );
    assert_eq!(items[0].source.name(), "song1.mp3");
    assert_eq!(items[0].source.media_type(), MediaPlaybackType::Music);
    assert!(items[0].source.as_file().is_some());

    assert_eq!(items[1].title.as_deref(), Some("Song Two"));
    assert_eq!(items[1].duration, Some(TimeSpan::from_secs(240)));
    assert_eq!(items[1].source.location(), "https://example.com/song2.mp3");
    assert_eq!(items[1].source.name(), "song2.mp3");
    assert_eq!(items[1].source.media_type(), MediaPlaybackType::Unknown);
    assert!(items[1].source.as_uri().is_some());
}

#[test]
fn m3u_playlist_expand_hls_stream_manifest_returns_empty_for_direct_playback() {
    let playlist_path = "/tmp/screenbox-media-tests/hls.m3u8";
    let reader = MemoryPlaylistReader::new()
        .with_file(playlist_path, include_bytes!("fixtures/media/hls.m3u8").to_vec());
    let factory = factory_with(&reader);
    let source = factory.create(playlist_path).expect("playlist source");
    let items = expand(&source, &CancellationToken::new()).expect("expansion succeeds");
    assert!(items.is_empty());

    // The marker checks are case-insensitive and either marker is enough.
    let lower = MemoryPlaylistReader::new().with_file(
        "/tmp/screenbox-media-tests/lower.m3u8",
        "#EXTM3U\n#ext-x-stream-inf:avg=1\nhttp://example.com/a.m3u8\n",
    );
    let source = factory_with(&lower)
        .create("/tmp/screenbox-media-tests/lower.m3u8")
        .expect("playlist source");
    assert!(
        expand(&source, &CancellationToken::new())
            .expect("expansion")
            .is_empty()
    );
}

// ---------------------------------------------------------------------------
// Edge cases beyond the upstream tests
// ---------------------------------------------------------------------------

#[test]
fn file_media_source_token_round_trips() {
    let source = FileMediaSource::new(r"C:\Music\song.mp3");
    assert_eq!(source.token(), None);
    source.set_token(Some("mru-token".to_string()));
    assert_eq!(source.token().as_deref(), Some("mru-token"));

    let through_trait = factory().create(r"C:\Music\song.mp3").expect("file source");
    let file_source = through_trait.as_file().expect("file source");
    file_source.set_token(Some("resolved-token".to_string()));
    assert_eq!(file_source.token().as_deref(), Some("resolved-token"));
    file_source.set_token(None);
    assert_eq!(file_source.token(), None);

    let with_token = FileMediaSource::with_token(r"C:\Music\song.mp3", Some("initial".to_string()));
    assert_eq!(with_token.token().as_deref(), Some("initial"));
}

#[test]
fn file_names_extensions_and_types_follow_dotnet_rules() {
    let factory = factory();

    // Extension matching is case-insensitive, but `FileType`/`Name` preserve the path's casing.
    let upper = factory
        .create(r"C:\Music\Song.MP3")
        .expect("upper-case extension");
    let file = upper.as_file().expect("file source");
    assert_eq!(file.file_type(), ".MP3");
    assert_eq!(upper.name(), "Song.MP3");
    assert_eq!(upper.media_type(), MediaPlaybackType::Music);

    let upper_video = factory.create(r"C:\Videos\Clip.MP4").expect("upper-case video");
    assert_eq!(upper_video.media_type(), MediaPlaybackType::Video);

    // Dotfiles: .NET's Path.GetExtension(".bashrc") is ".bashrc"; trailing dots and missing
    // extensions are empty; a trailing separator yields an empty name.
    let dotfile = factory.create("/home/user/.bashrc").expect("dotfile");
    assert_eq!(dotfile.name(), ".bashrc");
    assert_eq!(dotfile.as_file().expect("file").file_type(), ".bashrc");
    assert_eq!(dotfile.media_type(), MediaPlaybackType::Unknown);

    let trailing_dot = factory.create("/home/user/file.").expect("trailing dot");
    assert_eq!(trailing_dot.name(), "file.");
    assert_eq!(trailing_dot.as_file().expect("file").file_type(), "");
    assert_eq!(trailing_dot.media_type(), MediaPlaybackType::Unknown);

    let multiple_dots = factory
        .create("/home/user/archive.tar.flac")
        .expect("multiple dots");
    assert_eq!(multiple_dots.name(), "archive.tar.flac");
    assert_eq!(multiple_dots.as_file().expect("file").file_type(), ".flac");
    assert_eq!(multiple_dots.media_type(), MediaPlaybackType::Music);

    let trailing_sep = factory.create(r"C:\Music\").expect("trailing separator");
    assert_eq!(trailing_sep.name(), "");
    assert_eq!(trailing_sep.as_file().expect("file").file_type(), "");
    assert_eq!(trailing_sep.media_type(), MediaPlaybackType::Unknown);

    let no_extension = factory.create(r"C:\Music\song").expect("no extension");
    assert_eq!(no_extension.name(), "song");
    assert_eq!(no_extension.as_file().expect("file").file_type(), "");
}

#[test]
fn files_helpers_tables_cover_every_upstream_extension() {
    let check_all = |formats: &[&str],
                     supports: fn(&str) -> bool,
                     expected_type: MediaPlaybackType,
                     supported: fn(&str) -> bool| {
        for &extension in formats {
            let without_dot = extension.strip_prefix('.').expect("leading dot");
            let uppercase = extension.to_uppercase();
            let uppercase_without_dot = without_dot.to_uppercase();

            assert!(supports(extension), "{extension}");
            assert!(supports(without_dot), "{without_dot}");
            assert!(supports(&uppercase), "{uppercase}");
            assert!(supports(&uppercase_without_dot), "{uppercase_without_dot}");
            assert!(supported(extension));
            assert_eq!(media_type_for_extension(extension), expected_type);
            assert_eq!(media_type_for_extension(&uppercase), expected_type);
            assert_eq!(media_type_for_extension(without_dot), expected_type);
        }
    };

    check_all(
        SUPPORTED_VIDEO_FORMATS,
        is_supported_video,
        MediaPlaybackType::Video,
        is_supported,
    );
    check_all(
        SUPPORTED_AUDIO_FORMATS,
        is_supported_audio,
        MediaPlaybackType::Music,
        is_supported,
    );
    check_all(
        SUPPORTED_PLAYLIST_FORMATS,
        is_supported_playlist,
        MediaPlaybackType::Playlist,
        is_supported,
    );

    for &extension in SUPPORTED_SUBTITLE_FORMATS {
        assert!(is_supported_subtitle(extension), "{extension}");
        assert!(!is_supported(extension), "subtitles are not playable media");
        assert_eq!(media_type_for_extension(extension), MediaPlaybackType::Unknown);
    }

    assert!(!is_supported(".jpg"));
    assert!(!is_supported_audio(""));
    assert_eq!(media_type_for_extension(".jpg"), MediaPlaybackType::Unknown);
    assert_eq!(media_type_for_extension(""), MediaPlaybackType::Unknown);
    assert!(!is_supported(".m2ts2"));

    let combined: Vec<&str> = SUPPORTED_VIDEO_FORMATS
        .iter()
        .chain(SUPPORTED_AUDIO_FORMATS)
        .chain(SUPPORTED_PLAYLIST_FORMATS)
        .copied()
        .collect();
    assert_eq!(SUPPORTED_FORMATS, combined.as_slice());
}

#[test]
fn windows_and_relative_m3u_entries_resolve_against_windows_playlist_paths() {
    let playlist_path = r"C:\Playlists\test.m3u";
    let content = concat!(
        "#EXTM3U\r\n",
        "#EXTINF:10,Relative sibling\r\n",
        "sub\\song.flac\r\n",
        "#EXTINF:20,Relative parent\r\n",
        "..\\other\\song.mp3\r\n",
        "#EXTINF:30,File URI\r\n",
        "file:///C:/Media/Track01.flac\r\n",
        "#EXTINF:40,Drive path\r\n",
        "D:\\Archive\\clip.mp4\r\n",
    );
    let reader = MemoryPlaylistReader::new().with_file(playlist_path, content);
    let factory = factory_with(&reader);
    let source = factory.create(playlist_path).expect("playlist source");
    let items = expand(&source, &CancellationToken::new()).expect("expansion");

    let locations: Vec<&str> = items.iter().map(|item| item.source.location()).collect();
    assert_eq!(
        locations,
        [
            r"C:\Playlists\sub\song.flac",
            r"C:\other\song.mp3",
            r"C:\Media\Track01.flac",
            r"D:\Archive\clip.mp4",
        ]
    );
    assert_eq!(items[0].source.name(), "song.flac");
    assert_eq!(items[0].source.media_type(), MediaPlaybackType::Music);
    assert_eq!(items[3].source.media_type(), MediaPlaybackType::Video);
    assert_eq!(items[0].duration, Some(TimeSpan::from_secs(10)));
    assert_eq!(items[3].duration, Some(TimeSpan::from_secs(40)));
}

#[test]
fn m3u_extinf_variants_and_comment_lines_follow_upstream_rules() {
    let playlist_path = "/tmp/screenbox-media-tests/extinf.m3u";
    let content = concat!(
        "#EXTM3U\n",
        "#EXTINF:12.5 tvg-name=\"x\", Title With Space \n",
        "attributes.mp3\n",
        "#EXTINF:5,Title\n",
        "# a comment between the directive and its entry does not reset it\n",
        "comment-between.mp3\n",
        "#EXTINF:5,\n",
        "empty-title.mp3\n",
        "#EXTINF:0,Zero duration\n",
        "zero.mp3\n",
        "#EXTINF:-5,Negative duration\n",
        "negative.mp3\n",
        "#EXTINF:abc,Not a number\n",
        "not-a-number.mp3\n",
        "#EXTINF:NaN,Nan duration\n",
        "nan.mp3\n",
        "#EXTINF:inf,Infinite duration\n",
        "infinite.mp3\n",
        "#EXTINF:10\n",
        "no-comma.mp3\n",
        "#EXTINF:20,Reset after skipped relative entry\n",
        "../outside.mp3\n",
        "after-skip.mp3\n",
        "https://example.com/stream.mp3\n",
    );
    let reader = MemoryPlaylistReader::new().with_file(playlist_path, content);
    let factory = factory_with(&reader);
    let source = factory.create(playlist_path).expect("playlist source");
    let items = expand(&source, &CancellationToken::new()).expect("expansion");

    // Every non-comment entry becomes an item; `../outside.mp3` resolves against `/tmp/screenbox-media-tests/`.
    let by_name = |name: &str| {
        items
            .iter()
            .find(|item| item.source.name() == name)
            .unwrap_or_else(|| panic!("missing item {name}"))
    };

    let attributes = by_name("attributes.mp3");
    assert_eq!(attributes.title.as_deref(), Some("Title With Space"));
    assert_eq!(attributes.duration, Some(TimeSpan::from_millis(12_500)));

    let comment_between = by_name("comment-between.mp3");
    assert_eq!(comment_between.title.as_deref(), Some("Title"));
    assert_eq!(comment_between.duration, Some(TimeSpan::from_secs(5)));

    let empty_title = by_name("empty-title.mp3");
    assert_eq!(empty_title.title, None);
    assert_eq!(empty_title.duration, Some(TimeSpan::from_secs(5)));

    let zero = by_name("zero.mp3");
    assert_eq!(zero.title.as_deref(), Some("Zero duration"));
    assert_eq!(zero.duration, None);

    for name in ["negative.mp3", "not-a-number.mp3", "nan.mp3", "infinite.mp3"] {
        assert_eq!(by_name(name).duration, None, "{name}");
    }
    assert_eq!(
        by_name("negative.mp3").title.as_deref(),
        Some("Negative duration")
    );
    assert_eq!(by_name("not-a-number.mp3").title.as_deref(), Some("Not a number"));

    let no_comma = by_name("no-comma.mp3");
    assert_eq!(no_comma.title, None);
    assert_eq!(no_comma.duration, None);

    let parent = by_name("outside.mp3");
    assert_eq!(parent.source.location(), "/tmp/outside.mp3");
    assert_eq!(
        parent.title.as_deref(),
        Some("Reset after skipped relative entry")
    );
    assert_eq!(parent.duration, Some(TimeSpan::from_secs(20)));

    // The pending `#EXTINF` was reset after the previous entry line, so this one has no inherited metadata.
    let after_skip = by_name("after-skip.mp3");
    assert_eq!(after_skip.title, None);
    assert_eq!(after_skip.duration, None);

    let uri = by_name("stream.mp3");
    assert_eq!(uri.source.location(), "https://example.com/stream.mp3");
    assert_eq!(uri.title, None);
    assert_eq!(uri.duration, None);
}

#[test]
fn m3u_relative_resolution_normalizes_dot_segments_and_percent_escapes() {
    let playlist_path = "/tmp/screenbox-media-tests/playlists/list.m3u";
    let content = concat!(
        "sub/../track%201.flac\n",
        "./local.mp3\n",
        "../../top.mp3\n",
        "sub/song.mp3?query=1#fragment\n",
    );
    let reader = MemoryPlaylistReader::new().with_file(playlist_path, content);
    let factory = factory_with(&reader);
    let source = factory.create(playlist_path).expect("playlist source");
    let items = expand(&source, &CancellationToken::new()).expect("expansion");
    let locations: Vec<&str> = items.iter().map(|item| item.source.location()).collect();
    assert_eq!(
        locations,
        [
            "/tmp/screenbox-media-tests/playlists/track 1.flac",
            "/tmp/screenbox-media-tests/playlists/local.mp3",
            "/tmp/top.mp3",
            "/tmp/screenbox-media-tests/playlists/sub/song.mp3",
        ]
    );
}

#[test]
fn m3u_with_relative_playlist_path_skips_relative_entries_but_keeps_absolutes() {
    let playlist_path = "relative/folder/test.m3u";
    let content = concat!(
        "#EXTINF:10,First\n",
        "song.mp3\n",
        "#EXTINF:20,Second\n",
        "https://example.com/b.mp3\n",
        "#EXTINF:30,Third\n",
        "/abs/path/c.flac\n",
    );
    let reader = MemoryPlaylistReader::new().with_file(playlist_path, content);
    let factory = factory_with(&reader);
    let source = factory.create(playlist_path).expect("playlist source");
    let items = expand(&source, &CancellationToken::new()).expect("expansion");

    assert_eq!(items.len(), 2);
    assert_eq!(items[0].source.location(), "https://example.com/b.mp3");
    assert_eq!(items[0].title.as_deref(), Some("Second"));
    assert_eq!(items[0].duration, Some(TimeSpan::from_secs(20)));
    assert_eq!(items[1].source.location(), "/abs/path/c.flac");
    assert_eq!(items[1].title.as_deref(), Some("Third"));
    assert_eq!(items[1].duration, Some(TimeSpan::from_secs(30)));
}

#[test]
fn m3u_expansion_decodes_utf8_bom_and_utf16_with_crlf() {
    let playlist_path = "/tmp/screenbox-media-tests/bom.m3u";
    let mut utf8_bom = vec![0xEF, 0xBB, 0xBF];
    utf8_bom.extend_from_slice(
        b"#EXTM3U\r\n\r\n  #EXTINF:9,  Spaced Title  \r\n  song.mp3  \r\n# just a comment\r\n",
    );
    let reader = MemoryPlaylistReader::new().with_file(playlist_path, utf8_bom);
    let source = factory_with(&reader)
        .create(playlist_path)
        .expect("playlist source");
    let items = expand(&source, &CancellationToken::new()).expect("expansion");
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].title.as_deref(), Some("Spaced Title"));
    assert_eq!(items[0].duration, Some(TimeSpan::from_secs(9)));
    assert_eq!(items[0].source.location(), "/tmp/screenbox-media-tests/song.mp3");

    let utf16_path = "/tmp/screenbox-media-tests/bom-utf16.m3u";
    let text = "#EXTM3U\r\n#EXTINF:7,Unicode ♪\r\ntrack.flac\r\n";
    let mut utf16_le = vec![0xFF, 0xFE];
    for unit in text.encode_utf16() {
        utf16_le.extend_from_slice(&unit.to_le_bytes());
    }
    let reader = MemoryPlaylistReader::new().with_file(utf16_path, utf16_le);
    let source = factory_with(&reader).create(utf16_path).expect("playlist source");
    let items = expand(&source, &CancellationToken::new()).expect("expansion");
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].title.as_deref(), Some("Unicode ♪"));
    assert_eq!(items[0].duration, Some(TimeSpan::from_secs(7)));
    assert_eq!(
        items[0].source.location(),
        "/tmp/screenbox-media-tests/track.flac"
    );
}

#[test]
fn m3u_missing_playlist_expands_to_empty_and_cancellation_is_reported() {
    let reader = MemoryPlaylistReader::new()
        .with_file("/tmp/screenbox-media-tests/cancelled.m3u", "#EXTM3U\nsong.mp3\n");
    let factory = factory_with(&reader);

    // Missing playlist: empty, even when the token is already cancelled (upstream returns before the loop).
    let missing = factory
        .create("/tmp/screenbox-media-tests/missing.m3u")
        .expect("playlist source");
    assert!(
        expand(&missing, &CancellationToken::cancelled())
            .expect("missing playlist is not a cancellation")
            .is_empty()
    );

    let existing = factory
        .create("/tmp/screenbox-media-tests/cancelled.m3u")
        .expect("playlist source");
    assert_eq!(
        expand(&existing, &CancellationToken::cancelled()),
        Err(MediaSourceError::Cancelled)
    );
}

#[test]
fn nested_playlists_expand_with_the_same_reader() {
    let outer_path = "/tmp/screenbox-media-tests/nested/outer.m3u";
    let inner_path = "/tmp/screenbox-media-tests/nested/inner.m3u";
    let track_path = "/tmp/screenbox-media-tests/nested/track.flac";
    let reader = MemoryPlaylistReader::new()
        .with_file(outer_path, "#EXTM3U\n#EXTINF:5,List\ninner.m3u\n")
        .with_file(inner_path, "#EXTINF:3,Track\ntrack.flac\n");
    let factory = factory_with(&reader);
    let outer = factory.create(outer_path).expect("outer playlist");
    let outer_items = expand(&outer, &CancellationToken::new()).expect("outer expansion");
    assert_eq!(outer_items.len(), 1);
    assert_eq!(outer_items[0].title.as_deref(), Some("List"));
    assert_eq!(outer_items[0].source.location(), inner_path);
    assert_eq!(outer_items[0].source.media_type(), MediaPlaybackType::Playlist);
    assert!(outer_items[0].source.as_expandable().is_some());

    let inner_items = expand(&outer_items[0].source, &CancellationToken::new()).expect("inner expansion");
    assert_eq!(inner_items.len(), 1);
    assert_eq!(inner_items[0].title.as_deref(), Some("Track"));
    assert_eq!(inner_items[0].duration, Some(TimeSpan::from_secs(3)));
    assert_eq!(inner_items[0].source.location(), track_path);
    assert_eq!(inner_items[0].source.media_type(), MediaPlaybackType::Music);
}

#[test]
fn factory_rejects_empty_locations_and_invalid_uris() {
    let factory = factory();
    for empty in ["", " ", "\t\n"] {
        assert_eq!(
            factory.create(empty).unwrap_err(),
            MediaSourceError::EmptyLocation
        );
        assert_eq!(
            factory.create_uri(empty).unwrap_err(),
            MediaSourceError::EmptyLocation
        );
    }

    for invalid in ["relative/path.mp3", "https:", "not a uri", "file:"] {
        assert!(
            matches!(factory.create_uri(invalid), Err(MediaSourceError::InvalidUri(_))),
            "{invalid}"
        );
    }

    // Drive paths are accepted as file URIs by `Create(Uri)`.
    let drive = factory.create_uri(r"C:\Media\Track.flac").expect("drive path");
    assert_eq!(drive.location(), r"C:\Media\Track.flac");
    assert_eq!(drive.media_type(), MediaPlaybackType::Music);

    // A `.m3u` file URI becomes the expandable playlist source with the converted local path.
    let playlist = factory
        .create("file:///tmp/screenbox-media-tests/list%20one.m3u")
        .expect("playlist file uri");
    assert_eq!(playlist.location(), "/tmp/screenbox-media-tests/list one.m3u");
    assert_eq!(playlist.name(), "list one.m3u");
    assert_eq!(playlist.media_type(), MediaPlaybackType::Playlist);
    assert!(playlist.as_expandable().is_some());
    assert!(playlist.as_file().is_some());
}

#[test]
fn uri_names_handle_queries_fragments_opaque_uris_and_percent_decoding() {
    let factory = factory();

    let query = factory
        .create("https://example.com/a%20b.mp3?token=1#frag")
        .expect("uri with query");
    assert_eq!(query.name(), "a b.mp3");
    assert_eq!(query.location(), "https://example.com/a%20b.mp3?token=1#frag");

    let directory = factory.create("https://example.com/dir/").expect("directory uri");
    assert_eq!(directory.name(), "dir/");

    let root = factory.create("https://example.com").expect("root uri");
    assert_eq!(root.name(), "/");

    let opaque = factory.create("about:blank").expect("opaque uri");
    assert_eq!(opaque.name(), "");
    assert_eq!(opaque.location(), "about:blank");

    let rtsp = factory.create("rtsp://camera.local/stream").expect("rtsp");
    assert_eq!(rtsp.name(), "stream");
    assert_eq!(rtsp.media_type(), MediaPlaybackType::Unknown);

    let utf8 = factory
        .create("https://example.com/caf%C3%A9.mp3")
        .expect("utf8 uri");
    assert_eq!(utf8.name(), "café.mp3");
}

#[test]
fn source_handles_have_reference_identity() {
    let factory = factory();
    let first = factory.create(r"C:\Music\song.mp3").expect("first");
    let second = factory.create(r"C:\Music\song.mp3").expect("second");
    let clone = Arc::clone(&first);

    assert!(!Arc::ptr_eq(&first, &second));
    assert!(Arc::ptr_eq(&first, &clone));
    assert_eq!(first.location(), second.location());
    assert_eq!(first.media_type(), second.media_type());

    // `ExpandedMediaItem` record equality compares the source by reference and metadata by value.
    let item = screenbox_core::media_source::ExpandedMediaItem::new(
        Arc::clone(&first),
        Some("Title".to_string()),
        Some(TimeSpan::from_secs(1)),
    );
    let same = screenbox_core::media_source::ExpandedMediaItem::new(
        Arc::clone(&first),
        Some("Title".to_string()),
        Some(TimeSpan::from_secs(1)),
    );
    let other_source = screenbox_core::media_source::ExpandedMediaItem::new(
        Arc::clone(&second),
        Some("Title".to_string()),
        Some(TimeSpan::from_secs(1)),
    );
    let other_meta = screenbox_core::media_source::ExpandedMediaItem::new(
        Arc::clone(&first),
        Some("Other".to_string()),
        Some(TimeSpan::from_secs(1)),
    );
    assert_eq!(item, same);
    assert_ne!(item, other_source);
    assert_ne!(item, other_meta);
}

#[test]
fn media_source_traits_are_object_safe_send_sync_and_printable() {
    fn assert_send_sync<T: Send + Sync + ?Sized>() {}
    fn assert_source<T: MediaSource + ?Sized>() {}

    assert_send_sync::<dyn MediaSource>();
    assert_send_sync::<dyn ExpandableMediaSource>();
    assert_send_sync::<dyn PlaylistReader>();
    assert_source::<dyn MediaSource>();
    assert_source::<dyn ExpandableMediaSource>();

    let factory = factory();
    let file = factory.create("/tmp/a.mp3").expect("file");
    let uri = factory.create("https://example.com/b.mp3").expect("uri");
    let playlist = factory.create("/tmp/c.m3u").expect("playlist");
    assert_eq!(file.to_string(), "/tmp/a.mp3");
    assert_eq!(uri.to_string(), "https://example.com/b.mp3");
    assert_eq!(playlist.to_string(), "/tmp/c.m3u");
    assert!(!format!("{file:?}").is_empty());
    assert!(!format!("{uri:?}").is_empty());
    assert!(!format!("{playlist:?}").is_empty());
}
