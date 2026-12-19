//! `MediaViewModel` entity behaviour (`MediaViewModelTests`, `MediaViewModelOptionsTests`).
//!
//! Upstream's tests await `LoadDetailsAsync` on a fake service; the port's services are synchronous, so the same
//! assertions run without the await.

mod support;

use std::sync::Arc;

use screenbox_core::enums::MediaPlaybackType;
use screenbox_core::media_source::{FileMediaSource, MediaSource, UriMediaSource};
use screenbox_core::messages::UpdateMediaOptionsMessage;
use screenbox_core::messaging::MessageBus;
use screenbox_core::models::{MediaInfo, MusicInfo, VideoInfo};
use screenbox_core::time::TimeSpan;
use screenbox_core::view_models::MediaViewModel;

use support::{FakePlaybackMetadata, FakeSourceMetadata, FakeThumbnails};

fn uri_source(location: &str) -> Arc<dyn MediaSource> {
    Arc::new(UriMediaSource::new(location).expect("uri"))
}

fn file_source(path: &str) -> Arc<dyn MediaSource> {
    Arc::new(FileMediaSource::new(path))
}

// ---------------------------------------------------------------------------
// MediaViewModelTests (LoadDetails / captions)
// ---------------------------------------------------------------------------

#[test]
fn load_details_with_playback_metadata_updates_info_and_captions() {
    let source = uri_source("https://example.com/stream.ogg");
    let vm = MediaViewModel::new(Arc::clone(&source));
    let probed_music = MusicInfo {
        title: "Vorbis Track".to_string(),
        artist: "Vorbis Artist".to_string(),
        album: "Vorbis Album".to_string(),
        album_artist: "Vorbis Album Artist".to_string(),
        genre: "Indie".to_string(),
        track_number: 3,
        year: 2023,
        duration: TimeSpan::from_secs(4 * 60),
        bitrate: 192_000,
        ..MusicInfo::default()
    };
    let metadata_service = FakePlaybackMetadata::returning(MediaInfo::new_full(
        MediaPlaybackType::Music,
        probed_music,
        VideoInfo::default(),
    ));

    vm.load_details_playback(&metadata_service, &support::dummy_item(Arc::clone(&source)));

    assert!(vm.details_loaded());
    assert_eq!(vm.media_type(), MediaPlaybackType::Music);
    assert_eq!(vm.name(), "Vorbis Track");
    assert_eq!(vm.caption(), "Vorbis Artist");
    assert_eq!(vm.alt_caption(), "Vorbis Artist \u{2013} Vorbis Album");
    assert_eq!(vm.track_number_text(), "3");
    assert_eq!(vm.duration(), TimeSpan::from_secs(4 * 60));
    assert_eq!(
        vm.media_info().music_properties.album_artist,
        "Vorbis Album Artist"
    );
    assert_eq!(vm.media_info().music_properties.genre, "Indie");
    assert_eq!(vm.media_info().music_properties.year, 2023);
    assert_eq!(vm.media_info().music_properties.bitrate, 192_000);
}

#[test]
fn load_details_with_playback_metadata_on_file_source_does_not_mark_details_loaded() {
    let source = file_source(r"C:\videos\movie.mkv");
    let vm = MediaViewModel::new(Arc::clone(&source));
    let vlc_video = VideoInfo {
        width: 1920,
        height: 1080,
        ..VideoInfo::default()
    };
    let playback = FakePlaybackMetadata::returning(MediaInfo::new_full(
        MediaPlaybackType::Video,
        MusicInfo::default(),
        vlc_video,
    ));

    vm.load_details_playback(&playback, &support::dummy_item(Arc::clone(&source)));

    assert!(!vm.details_loaded());
    assert_eq!(vm.media_info().video_properties.width, 1920);

    let storage = FakeSourceMetadata::returning(MediaInfo::new(MediaPlaybackType::Video));
    vm.load_details_source(&storage);

    assert!(vm.details_loaded());
}

#[test]
fn load_details_preserves_known_media_type() {
    let source = file_source(r"C:\music\song.mp3");
    let vm = MediaViewModel::new(Arc::clone(&source));
    vm.set_media_info(MediaInfo::new(MediaPlaybackType::Music));
    let playback = FakePlaybackMetadata::returning(MediaInfo::new_full(
        MediaPlaybackType::Video,
        MusicInfo::default(),
        VideoInfo {
            title: "Embedded Cover Track".to_string(),
            ..VideoInfo::default()
        },
    ));

    vm.load_details_playback(&playback, &support::dummy_item(Arc::clone(&source)));

    assert_eq!(vm.media_type(), MediaPlaybackType::Music);
    assert_eq!(vm.name(), "Embedded Cover Track");
}

#[test]
fn load_details_does_not_reset_existing_storage_properties() {
    let source = file_source(r"C:\videos\movie.mp4");
    let vm = MediaViewModel::new(Arc::clone(&source));
    let storage_video = VideoInfo {
        title: "Storage Movie Title".to_string(),
        subtitle: "Storage Subtitle".to_string(),
        producers: "Storage Producer".to_string(),
        writers: "Storage Writer".to_string(),
        year: 2021,
        duration: TimeSpan::from_secs(95 * 60),
        width: 1920,
        height: 1080,
        bitrate: 5_000_000,
        ..VideoInfo::default()
    };
    let storage_music = MusicInfo {
        bitrate: 320_000,
        ..MusicInfo::default()
    };
    let mut storage_info = MediaInfo::new_full(MediaPlaybackType::Video, storage_music, storage_video);
    storage_info.size = 1_500_000_000;
    vm.load_details_source(&FakeSourceMetadata::returning(storage_info));

    let vlc_video = VideoInfo {
        width: 1920,
        height: 1080,
        show_name: "Sci-Fi Series".to_string(),
        season: "Season 1".to_string(),
        episode: "Episode 4".to_string(),
        ..VideoInfo::default()
    };
    let vlc_info = MediaInfo::new_full(MediaPlaybackType::Video, MusicInfo::default(), vlc_video);
    vm.load_details_playback(
        &FakePlaybackMetadata::returning(vlc_info),
        &support::dummy_item(Arc::clone(&source)),
    );

    assert_eq!(vm.name(), "Storage Movie Title");
    let info = vm.media_info();
    assert_eq!(info.video_properties.title, "Storage Movie Title");
    assert_eq!(info.video_properties.subtitle, "Storage Subtitle");
    assert_eq!(info.video_properties.producers, "Storage Producer");
    assert_eq!(info.video_properties.writers, "Storage Writer");
    assert_eq!(info.video_properties.year, 2021);
    assert_eq!(info.video_properties.duration, TimeSpan::from_secs(95 * 60));
    assert_eq!(info.video_properties.bitrate, 5_000_000);
    assert_eq!(info.music_properties.bitrate, 320_000);
    assert_eq!(info.size, 1_500_000_000);
    assert_eq!(info.video_properties.show_name, "Sci-Fi Series");
    assert_eq!(info.video_properties.season, "Season 1");
    assert_eq!(info.video_properties.episode, "Episode 4");
}

#[test]
fn load_details_when_storage_field_is_zero_or_empty_updates_from_playback_metadata() {
    let source = file_source(r"C:\videos\clip.mkv");
    let vm = MediaViewModel::new(Arc::clone(&source));
    let storage_video = VideoInfo {
        title: "Storage MKV".to_string(),
        ..VideoInfo::default()
    };
    vm.load_details_source(&FakeSourceMetadata::returning(MediaInfo::new_full(
        MediaPlaybackType::Video,
        MusicInfo::default(),
        storage_video,
    )));

    let vlc_video = VideoInfo {
        bitrate: 4_500_000,
        width: 1920,
        height: 1080,
        ..VideoInfo::default()
    };
    let vlc_music = MusicInfo {
        bitrate: 192_000,
        ..MusicInfo::default()
    };
    vm.load_details_playback(
        &FakePlaybackMetadata::returning(MediaInfo::new_full(
            MediaPlaybackType::Video,
            vlc_music,
            vlc_video,
        )),
        &support::dummy_item(Arc::clone(&source)),
    );

    let info = vm.media_info();
    assert_eq!(info.video_properties.title, "Storage MKV");
    assert_eq!(info.video_properties.bitrate, 4_500_000);
    assert_eq!(info.video_properties.width, 1920);
    assert_eq!(info.video_properties.height, 1080);
    assert_eq!(info.music_properties.bitrate, 192_000);
}

#[test]
fn load_thumbnail_delegates_to_thumbnail_service_with_media_source() {
    let source = file_source(r"C:\music\track.mp3");
    let vm = MediaViewModel::new(Arc::clone(&source));
    let service = FakeThumbnails::new();

    vm.load_thumbnail(&service);

    assert_eq!(service.call_count(), 1);
    let expected = Arc::as_ptr(&source) as *const () as usize;
    assert_eq!(service.last_source_address(), Some(expected));
    assert!(vm.thumbnail().is_none());
}

// ---------------------------------------------------------------------------
// MediaViewModelOptionsTests
// ---------------------------------------------------------------------------

#[test]
fn set_options_stores_valid_colon_options() {
    let media = uri_media("test");
    media.set_options_text(":network-caching=5000 :aspect-ratio=16:9");

    assert_eq!(
        media.options(),
        vec![
            ":network-caching=5000".to_string(),
            ":aspect-ratio=16:9".to_string()
        ]
    );
}

#[test]
fn set_options_keeps_quoted_value_with_spaces_as_one_option() {
    let media = uri_media("test");
    media.set_options_text(":freetype-font=\"Arial Rounded MT Bold\" :sub-delay=100");

    assert_eq!(
        media.options(),
        vec![
            ":freetype-font=Arial Rounded MT Bold".to_string(),
            ":sub-delay=100".to_string()
        ]
    );
}

#[test]
fn set_options_filters_non_colon_and_empty_tokens() {
    let media = uri_media("test");
    media.set_options_text("  invalidArg   :valid-opt=1   --also-invalid : :audio-track=2   ");

    assert_eq!(
        media.options(),
        vec![":valid-opt=1".to_string(), ":audio-track=2".to_string()]
    );
}

#[test]
fn set_options_empty_string_clears_options() {
    let media = uri_media("test");
    media.set_options_text(":network-caching=1000");
    assert_eq!(media.options().len(), 1);

    media.set_options_text("");
    assert!(media.options().is_empty());
}

#[test]
fn update_media_options_message_sets_options_via_bus() {
    let bus = MessageBus::new();
    let media = uri_media("test");
    let _subscription = bus.subscribe(move |message: &mut UpdateMediaOptionsMessage<MediaViewModel>| {
        message.media.set_options_text(&message.options);
    });

    bus.broadcast(UpdateMediaOptionsMessage::new(
        Arc::clone(&media),
        ":start-time=30 :sub-delay=100",
    ));

    assert_eq!(
        media.options(),
        vec![":start-time=30".to_string(), ":sub-delay=100".to_string()]
    );
}

fn uri_media(name: &str) -> Arc<MediaViewModel> {
    let source = uri_source(&format!("https://example.com/{name}.mp4"));
    let media = Arc::new(MediaViewModel::new(source));
    media.set_name(name);
    media
}
