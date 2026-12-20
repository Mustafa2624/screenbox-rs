//! `MediaViewModelFactory` lookup rules (`MediaViewModelFactoryTests`).

mod support;

use std::sync::Arc;

use screenbox_core::media_source::{FileMediaSource, MediaSource, MediaSourceError, UriMediaSource};
use screenbox_core::models::MediaInfo;
use screenbox_core::models::library::{MusicLibrary, VideosLibrary};
use screenbox_core::view_models::{AlbumViewModel, ArtistViewModel, MediaViewModel};

use support::{empty_music, library_context, snapshot_factory, source_factory};

fn create_media(location: &str) -> Arc<MediaViewModel> {
    let source = UriMediaSource::new(location).expect("uri");
    Arc::new(MediaViewModel::new(Arc::new(source) as Arc<dyn MediaSource>))
}

fn music_with(song: Arc<MediaViewModel>) -> MusicLibrary<MediaViewModel, AlbumViewModel, ArtistViewModel> {
    MusicLibrary::new(
        vec![song],
        std::collections::BTreeMap::new(),
        std::collections::BTreeMap::new(),
        Vec::new(),
        Arc::new(AlbumViewModel::new("", "")),
        Arc::new(ArtistViewModel::new("")),
    )
}

#[test]
fn get_or_create_matches_a_music_song_case_insensitively() {
    let song = create_media("https://example.com/Music/Track01.mp3");
    let factory = snapshot_factory(music_with(Arc::clone(&song)), VideosLibrary::empty());

    let resolved = factory.get_or_create_location("HTTPS://EXAMPLE.COM/MUSIC/TRACK01.MP3");

    assert!(Arc::ptr_eq(&resolved.expect("resolved"), &song));
}

#[test]
fn get_or_create_matches_a_video_case_insensitively() {
    let video = create_media("https://example.com/Videos/Clip01.mp4");
    let factory = snapshot_factory(empty_music(), VideosLibrary::new(vec![Arc::clone(&video)]));

    let resolved = factory.get_or_create_location("https://example.com/videos/clip01.mp4");

    assert!(Arc::ptr_eq(&resolved.expect("resolved"), &video));
}

#[test]
fn get_or_create_with_duplicate_locations_returns_the_first_match() {
    let first = create_media("https://example.com/Videos/Dup.mp4");
    let second = create_media("https://example.com/videos/dup.mp4");
    let factory = snapshot_factory(
        empty_music(),
        VideosLibrary::new(vec![Arc::clone(&first), Arc::clone(&second)]),
    );

    let resolved = factory.get_or_create_location("https://example.com/VIDEOS/DUP.MP4");

    assert!(Arc::ptr_eq(&resolved.expect("resolved"), &first));
}

#[test]
fn get_or_create_sees_a_replaced_library_snapshot() {
    let original = create_media("https://example.com/Videos/Episode1.mp4");
    let replacement = create_media("https://example.com/Videos/Episode1.mp4");
    let context = library_context(empty_music(), VideosLibrary::new(vec![Arc::clone(&original)]));
    let factory = screenbox_core::factories::MediaViewModelFactory::with_context(
        source_factory(),
        std::rc::Rc::clone(&context),
    );

    let first = factory
        .get_or_create_location(original.location())
        .expect("first");
    assert!(Arc::ptr_eq(&first, &original));

    context
        .borrow_mut()
        .set_videos(VideosLibrary::new(vec![Arc::clone(&replacement)]));

    let second = factory
        .get_or_create_location(original.location())
        .expect("second");
    assert!(Arc::ptr_eq(&second, &replacement));
}

#[test]
fn get_or_create_creates_new_media_for_an_unknown_location() {
    let factory = snapshot_factory(empty_music(), VideosLibrary::empty());

    let resolved = factory
        .get_or_create_location("https://example.com/unknown/track.mp3")
        .expect("created");

    assert_eq!(resolved.location(), "https://example.com/unknown/track.mp3");
    assert!(factory.find_in_library(resolved.location()).is_none());
}

#[test]
fn try_get_or_create_reports_whether_the_item_came_from_the_library() {
    let song = create_media("https://example.com/Music/Track01.mp3");
    let factory = snapshot_factory(music_with(Arc::clone(&song)), VideosLibrary::empty());

    let (hit, found) = factory
        .try_get_or_create_location("https://example.com/Music/Track01.mp3")
        .expect("hit");
    assert!(found);
    assert!(Arc::ptr_eq(&hit, &song));

    let (miss, found) = factory
        .try_get_or_create_location("https://example.com/Music/Other.mp3")
        .expect("miss");
    assert!(!found);
    assert_eq!(miss.location(), "https://example.com/Music/Other.mp3");
}

#[test]
fn create_expanded_stamps_the_title_and_both_durations() {
    let factory = snapshot_factory(empty_music(), VideosLibrary::empty());
    let source = UriMediaSource::new("https://example.com/playlist/track.mp3").expect("uri");
    let item = screenbox_core::media_source::ExpandedMediaItem {
        source: Arc::new(source),
        title: Some("Entry Title".to_string()),
        duration: Some(screenbox_core::time::TimeSpan::from_secs(90)),
    };

    let media = factory.create_expanded(&item);

    assert_eq!(media.name(), "Entry Title");
    assert_eq!(
        media.media_info().music_properties.duration,
        screenbox_core::time::TimeSpan::from_secs(90)
    );
    assert_eq!(
        media.media_info().video_properties.duration,
        screenbox_core::time::TimeSpan::from_secs(90)
    );
}

#[test]
fn get_or_create_uri_matches_library_entries_by_their_normalized_location() {
    let remote = create_media("https://example.com/Music/Track01.mp3");
    let factory = snapshot_factory(music_with(Arc::clone(&remote)), VideosLibrary::empty());

    let resolved = factory
        .get_or_create_uri("https://example.com/music/track01.mp3")
        .expect("remote hit");
    assert!(Arc::ptr_eq(&resolved, &remote));

    let source: Arc<dyn MediaSource> = Arc::new(FileMediaSource::new("/music/track01.mp3"));
    let local = Arc::new(MediaViewModel::new(source));
    let factory = snapshot_factory(music_with(Arc::clone(&local)), VideosLibrary::empty());

    let resolved = factory
        .get_or_create_uri("file:///music/track01.mp3")
        .expect("file URI hit");
    assert!(Arc::ptr_eq(&resolved, &local));
}

#[test]
fn get_or_create_uri_creates_fresh_media_through_the_source_factory() {
    let factory = snapshot_factory(empty_music(), VideosLibrary::empty());

    let remote = factory
        .get_or_create_uri("https://example.com/Music/New.mp3")
        .expect("remote miss");
    assert_eq!(remote.location(), "https://example.com/Music/New.mp3");
    assert!(remote.source().as_uri().is_some());

    let playlist = factory
        .get_or_create_uri("file:///music/list.m3u8")
        .expect("file URI miss");
    assert_eq!(playlist.location(), "/music/list.m3u8");
    assert!(playlist.source().as_expandable().is_some());
}

#[test]
fn get_or_create_uri_rejects_empty_and_invalid_uris() {
    let factory = snapshot_factory(empty_music(), VideosLibrary::empty());

    assert!(matches!(
        factory.get_or_create_uri(""),
        Err(MediaSourceError::EmptyLocation)
    ));
    assert!(matches!(
        factory.get_or_create_uri("not a uri"),
        Err(MediaSourceError::InvalidUri(_))
    ));
}

#[test]
fn create_about_blank_is_unavailable_placeholder_media() {
    let factory = snapshot_factory(empty_music(), VideosLibrary::empty());
    let media = factory.create_about_blank();
    assert_eq!(media.location(), "about:blank");
}

#[test]
fn thumbnail_item_groups_by_album_for_music() {
    let factory = snapshot_factory(empty_music(), VideosLibrary::empty());
    let song = create_media("https://example.com/Music/Track01.mp3");
    let mut info = MediaInfo::new(screenbox_core::enums::MediaPlaybackType::Music);
    info.music_properties.album = "Album A".to_string();
    info.music_properties.album_artist = "Artist A".to_string();
    song.set_media_info(info);

    let candidate = screenbox_core::factories::MediaViewModelFactory::thumbnail_item(&song);

    // The group key is the album key, which combines the album name and its artist.
    assert_eq!(
        candidate.group_key.as_deref(),
        Some(
            format!(
                "album:{}",
                screenbox_core::library::grouping::album_key("Album A", "Artist A")
            )
            .as_str()
        )
    );
    let _ = factory;
}

#[test]
fn ten_thousand_library_entities_are_looked_up_without_copying() {
    let mut videos = Vec::with_capacity(10_000);
    for index in 0..10_000 {
        videos.push(create_media(&format!(
            "https://example.com/Videos/Clip{index}.mp4"
        )));
    }
    let factory = snapshot_factory(empty_music(), VideosLibrary::new(videos.clone()));

    for (index, media) in videos.iter().enumerate() {
        let found = factory
            .find_in_library(&format!("https://example.com/Videos/Clip{index}.mp4"))
            .expect("the library item is found");
        assert!(
            Arc::ptr_eq(&found, media),
            "lookup returns the shared entity, not a copy"
        );
        let created = factory
            .get_or_create_location(&format!("https://example.com/videos/clip{index}.mp4"))
            .expect("case-insensitive lookup");
        assert!(Arc::ptr_eq(&created, media));
        drop(found);
        drop(created);
        // The library snapshot, the test's own handle and the lazily built location index share the entity;
        // repeated lookups must not add more handles on top.
        let baseline = Arc::strong_count(media);
        assert!(
            baseline <= 3,
            "the entity is shared, not copied: {baseline} handles"
        );
        for _ in 0..32 {
            let again = factory
                .find_in_library(&format!("https://example.com/Videos/Clip{index}.mp4"))
                .expect("found again");
            assert!(Arc::ptr_eq(&again, media));
        }
        assert_eq!(
            Arc::strong_count(media),
            baseline,
            "repeated lookups do not accumulate handles"
        );
    }
}
