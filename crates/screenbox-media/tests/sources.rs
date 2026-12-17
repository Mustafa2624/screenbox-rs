//! End-to-end tests for [`FsPlaylistReader`] with the core [`DefaultMediaSourceFactory`].
//!
//! These exercise real temp files (including BOMs, CRLF, missing files and nested playlists) so the
//! filesystem half of playlist expansion is verified outside `screenbox-core`.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use screenbox_core::enums::MediaPlaybackType;
use screenbox_core::helpers::CancellationToken;
use screenbox_core::media_source::{DefaultMediaSourceFactory, MediaSourceFactory, PlaylistReader};
use screenbox_core::time::TimeSpan;
use screenbox_media::sources::FsPlaylistReader;

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new() -> Self {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |duration| duration.as_nanos());
        let path = std::env::temp_dir().join(format!(
            "screenbox-media-test-{}-{nanos}-{id}",
            std::process::id()
        ));
        fs::create_dir_all(&path).expect("create temp dir");
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }

    fn join(&self, name: &str) -> PathBuf {
        self.path.join(name)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn factory() -> DefaultMediaSourceFactory {
    DefaultMediaSourceFactory::new(Arc::new(FsPlaylistReader::new()))
}

fn expand(
    source: &Arc<dyn screenbox_core::media_source::MediaSource>,
) -> Vec<screenbox_core::media_source::ExpandedMediaItem> {
    source
        .as_expandable()
        .expect("expandable source")
        .expand(&CancellationToken::new())
        .expect("expansion succeeds")
}

fn path_str(path: &Path) -> String {
    path.to_str().expect("utf-8 temp path").to_string()
}

#[test]
fn filesystem_reader_returns_raw_bytes_and_none_for_missing_or_directory() {
    let dir = TempDir::new();
    let playlist = dir.join("bytes.m3u");
    let raw = b"#EXTM3U\nsong.mp3\n";
    fs::write(&playlist, raw).expect("write playlist");

    let reader = FsPlaylistReader;
    assert_eq!(reader.read_playlist(&path_str(&playlist)), Some(raw.to_vec()));
    assert_eq!(reader.read_playlist(&path_str(&dir.join("missing.m3u"))), None);
    assert_eq!(reader.read_playlist(&path_str(dir.path())), None);
}

#[test]
fn filesystem_reader_expands_playlist_end_to_end() {
    let dir = TempDir::new();
    let playlist = dir.join("playlist.m3u");
    fs::write(
        &playlist,
        [
            b"\xEF\xBB\xBF".as_slice(),
            b"#EXTM3U\r\n#EXTINF:180,Artist One - Song One\r\nsong1.flac\r\n",
            b"#EXTINF:240,Song Two\r\nhttps://example.com/song2.mp3\r\n",
        ]
        .concat(),
    )
    .expect("write playlist");

    let source = factory().create(&path_str(&playlist)).expect("playlist source");
    assert_eq!(source.media_type(), MediaPlaybackType::Playlist);
    assert_eq!(source.name(), "playlist.m3u");

    let items = expand(&source);
    assert_eq!(items.len(), 2);
    assert_eq!(items[0].title.as_deref(), Some("Artist One - Song One"));
    assert_eq!(items[0].duration, Some(TimeSpan::from_secs(180)));
    assert_eq!(items[0].source.location(), path_str(&dir.join("song1.flac")));
    assert_eq!(items[0].source.media_type(), MediaPlaybackType::Music);

    assert_eq!(items[1].title.as_deref(), Some("Song Two"));
    assert_eq!(items[1].duration, Some(TimeSpan::from_secs(240)));
    assert_eq!(items[1].source.location(), "https://example.com/song2.mp3");
    assert_eq!(items[1].source.media_type(), MediaPlaybackType::Unknown);
}

#[test]
fn missing_playlist_and_hls_manifest_expand_to_empty() {
    let dir = TempDir::new();
    let missing = factory()
        .create(&path_str(&dir.join("missing.m3u8")))
        .expect("playlist source");
    assert!(expand(&missing).is_empty());

    let hls = dir.join("hls.m3u8");
    fs::write(
        &hls,
        "#EXTM3U\n#EXT-X-TARGETDURATION:10\n#EXTINF:10,\nsegment1.ts\n",
    )
    .expect("write hls manifest");
    let hls_source = factory().create(&path_str(&hls)).expect("hls source");
    assert!(expand(&hls_source).is_empty());
}

#[test]
fn nested_playlists_expand_through_the_filesystem() {
    let dir = TempDir::new();
    let nested = dir.join("nested");
    fs::create_dir_all(&nested).expect("create nested dir");
    fs::create_dir_all(dir.join("media")).expect("create media dir");
    let outer = nested.join("outer.m3u");
    let inner = nested.join("inner.m3u");
    fs::write(&outer, "#EXTM3U\n#EXTINF:5,Inner list\ninner.m3u\n").expect("write outer");
    fs::write(&inner, "#EXTINF:3,Track\n../media/track.mp3\n").expect("write inner");

    let source = factory().create(&path_str(&outer)).expect("outer source");
    let outer_items = expand(&source);
    assert_eq!(outer_items.len(), 1);
    assert_eq!(outer_items[0].title.as_deref(), Some("Inner list"));
    assert_eq!(outer_items[0].source.location(), path_str(&inner));
    assert_eq!(outer_items[0].source.media_type(), MediaPlaybackType::Playlist);

    let inner_items = expand(&outer_items[0].source);
    assert_eq!(inner_items.len(), 1);
    assert_eq!(inner_items[0].title.as_deref(), Some("Track"));
    assert_eq!(inner_items[0].duration, Some(TimeSpan::from_secs(3)));
    assert_eq!(
        inner_items[0].source.location(),
        path_str(&dir.join("media").join("track.mp3"))
    );
}

#[test]
fn utf16_playlist_file_is_decoded_from_its_byte_order_mark() {
    let dir = TempDir::new();
    let playlist = dir.join("utf16.m3u");
    let text = "#EXTM3U\r\n#EXTINF:11,Unicode ♪\r\ntrack.flac\r\n";
    let mut bytes = vec![0xFF, 0xFE];
    for unit in text.encode_utf16() {
        bytes.extend_from_slice(&unit.to_le_bytes());
    }
    fs::write(&playlist, bytes).expect("write utf16 playlist");

    let source = factory().create(&path_str(&playlist)).expect("playlist source");
    let items = expand(&source);
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].title.as_deref(), Some("Unicode ♪"));
    assert_eq!(items[0].duration, Some(TimeSpan::from_secs(11)));
    assert_eq!(items[0].source.location(), path_str(&dir.join("track.flac")));
}
