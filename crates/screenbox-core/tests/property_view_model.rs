//! The properties pane (`PropertyViewModelTests`).
//!
//! Upstream's `FakePlayerService`/`FakeBufferManager` are ported onto the real buffer manager and a capturing
//! player service: the buffer manager is a concrete type, so the buffered-item case fills a real one.

mod support;

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use screenbox_core::enums::{MediaPlaybackType, MediaProperty};
use screenbox_core::media_source::{FileMediaSource, MediaSource};
use screenbox_core::models::{MediaInfo, MusicInfo, VideoInfo};
use screenbox_core::playback::{
    MediaPlayer, PlayQueueBufferManager, PlaybackItem, PlaybackItemError, PlayerService,
};
use screenbox_core::state::PlayerContext;
use screenbox_core::testing::TestMediaPlayer;
use screenbox_core::view_models::property::MediaBufferManager;
use screenbox_core::view_models::{MediaViewModel, PropertyViewModel, QueueItemViewModel};

use support::{FakePlaybackMetadata, FakeSourceMetadata};

/// A player service that records what it created and can hand out disposable items.
#[derive(Default)]
struct RecordingPlayerService {
    creates: AtomicU32,
    options: Mutex<Vec<Vec<String>>>,
    created: Mutex<Vec<Arc<dyn PlaybackItem>>>,
}

impl RecordingPlayerService {
    fn create_count(&self) -> u32 {
        self.creates.load(Ordering::Relaxed)
    }

    fn last_options(&self) -> Option<Vec<String>> {
        self.options.lock().expect("lock").last().cloned()
    }

    fn last_created(&self) -> Option<Arc<dyn PlaybackItem>> {
        self.created.lock().expect("lock").last().cloned()
    }
}

impl PlayerService for RecordingPlayerService {
    fn initialize(&self, _swap_chain_options: &[String]) -> Option<Arc<dyn MediaPlayer>> {
        None
    }

    fn create_playback_item(
        &self,
        _player: &dyn MediaPlayer,
        source: &Arc<dyn MediaSource>,
        options: &[String],
    ) -> Result<Arc<dyn PlaybackItem>, PlaybackItemError> {
        self.creates.fetch_add(1, Ordering::Relaxed);
        self.options.lock().expect("lock").push(options.to_vec());
        let item: Arc<dyn PlaybackItem> = Arc::new(support::dummy_item(Arc::clone(source)));
        self.created.lock().expect("lock").push(Arc::clone(&item));
        Ok(item)
    }

    fn dispose_player(&self, _player: Arc<dyn MediaPlayer>) {}
}

fn player_context(player: Arc<TestMediaPlayer>) -> Rc<RefCell<PlayerContext<dyn MediaPlayer>>> {
    let mut context = PlayerContext::new(None);
    context.set_media_player(Some(player as Arc<dyn MediaPlayer>));
    Rc::new(RefCell::new(context))
}

fn pane(
    files: Option<Rc<dyn screenbox_core::services::FilesService>>,
    metadata: Option<Rc<dyn screenbox_core::services::SourceMetadataService>>,
    playback: Option<Rc<dyn screenbox_core::services::PlaybackMetadataService>>,
    context: Option<Rc<RefCell<PlayerContext<dyn MediaPlayer>>>>,
    service: Option<Rc<dyn PlayerService>>,
    buffer: Option<Rc<RefCell<MediaBufferManager>>>,
) -> PropertyViewModel {
    PropertyViewModel::new(files, metadata, playback, context, service, buffer)
}

fn row(rows: &[screenbox_core::models::MediaMetadata], key: MediaProperty) -> &str {
    &rows
        .iter()
        .find(|row| row.key == key)
        .unwrap_or_else(|| panic!("missing row {key:?}"))
        .value
}

#[test]
fn load_properties_extracts_metadata_and_populates_updated_properties() {
    let source: Arc<dyn MediaSource> = Arc::new(FileMediaSource::new(r"C:\music\song.ogg"));
    let probed_music = MusicInfo {
        title: "Probed Ogg Title".to_string(),
        artist: "Probed Artist".to_string(),
        album: "Probed Album".to_string(),
        album_artist: "Probed Album Artist".to_string(),
        genre: "Electronic".to_string(),
        track_number: 7,
        year: 2024,
        duration: screenbox_core::time::TimeSpan::from_secs(195),
        bitrate: 256_000,
        ..MusicInfo::default()
    };
    let playback = Rc::new(FakePlaybackMetadata::returning(MediaInfo::new_full(
        MediaPlaybackType::Music,
        probed_music,
        VideoInfo::default(),
    )));
    let player = Arc::new(TestMediaPlayer::new());
    let service = Rc::new(RecordingPlayerService::default());
    let media = Arc::new(MediaViewModel::new(source));
    media.set_media_info(MediaInfo::new(MediaPlaybackType::Music));
    media.set_options_text(":network-caching=1000");
    let mut vm = pane(
        None,
        Some(Rc::new(FakeSourceMetadata::returning(MediaInfo::new(
            MediaPlaybackType::Music,
        )))),
        Some(playback.clone()),
        Some(player_context(player)),
        Some(service.clone()),
        None,
    );

    vm.update_properties(&media);
    assert_eq!(row(vm.media_properties(), MediaProperty::Title), "");

    vm.load_properties(&media);

    assert!(media.details_loaded());
    assert_eq!(playback.call_count(), 1);
    assert_eq!(service.create_count(), 1);
    assert!(
        service
            .last_options()
            .expect("options")
            .contains(&":network-caching=1000".to_string())
    );
    assert!(service.last_created().expect("created").is_disposed());
    assert_eq!(
        row(vm.media_properties(), MediaProperty::Title),
        "Probed Ogg Title"
    );
    assert_eq!(
        row(vm.media_properties(), MediaProperty::ContributingArtists),
        "Probed Artist"
    );
    assert_eq!(row(vm.media_properties(), MediaProperty::Album), "Probed Album");
    assert_eq!(
        row(vm.media_properties(), MediaProperty::AlbumArtist),
        "Probed Album Artist"
    );
    assert_eq!(row(vm.media_properties(), MediaProperty::Genre), "Electronic");
    assert_eq!(row(vm.media_properties(), MediaProperty::Track), "7");
    assert_eq!(row(vm.media_properties(), MediaProperty::Year), "2024");
    assert_eq!(row(vm.audio_properties(), MediaProperty::BitRate), "256 kbps");
}

#[test]
fn load_properties_when_item_is_buffered_uses_it_without_creating_a_temporary_item() {
    let source: Arc<dyn MediaSource> = Arc::new(FileMediaSource::new(r"C:\videos\movie.mp4"));
    let expected_source_address = Arc::as_ptr(&source) as *const () as usize;
    let media = Arc::new(MediaViewModel::new(source));
    media.set_media_info(MediaInfo::new(MediaPlaybackType::Video));

    let player = Arc::new(TestMediaPlayer::new());
    let service = Rc::new(RecordingPlayerService::default());
    let buffer: MediaBufferManager = PlayQueueBufferManager::new(service.clone(), None);
    let buffer = Rc::new(RefCell::new(buffer));
    let slot = Arc::new(QueueItemViewModel::new(Arc::clone(&media), None));
    let buffered = buffer
        .borrow_mut()
        .get_or_create_playback_item(Some(player.as_ref()), &slot)
        .expect("buffered item");
    let creates_after_buffer = service.create_count();

    let playback = Rc::new(FakePlaybackMetadata::returning(MediaInfo::new_full(
        MediaPlaybackType::Video,
        MusicInfo::default(),
        VideoInfo {
            width: 1920,
            height: 1080,
            ..VideoInfo::default()
        },
    )));
    let mut vm = pane(
        None,
        None,
        Some(playback.clone()),
        Some(player_context(player)),
        Some(service.clone()),
        Some(buffer),
    );

    vm.load_properties(&media);

    assert_eq!(service.create_count(), creates_after_buffer);
    assert_eq!(playback.last_item_address(), Some(expected_source_address));
    assert!(!buffered.is_disposed());
    assert_eq!(
        row(vm.video_properties(), MediaProperty::Resolution),
        "1920\u{00d7}1080"
    );
}

#[test]
fn update_properties_called_multiple_times_updates_without_duplicates() {
    let source: Arc<dyn MediaSource> = Arc::new(FileMediaSource::new(r"C:\videos\clip.mp4"));
    let media = Arc::new(MediaViewModel::new(source));
    media.set_media_info(MediaInfo::new(MediaPlaybackType::Video));
    let mut vm = pane(
        None,
        None,
        Some(Rc::new(FakePlaybackMetadata::empty())),
        Some(player_context(Arc::new(TestMediaPlayer::new()))),
        Some(Rc::new(RecordingPlayerService::default())),
        None,
    );

    vm.update_properties(&media);
    let initial_media = vm.media_properties().len();
    let initial_video = vm.video_properties().len();
    let initial_audio = vm.audio_properties().len();

    let updated_video = VideoInfo {
        title: "Updated Title".to_string(),
        width: 1920,
        height: 1080,
        bitrate: 8_000_000,
        ..VideoInfo::default()
    };
    media.load_details_source(&FakeSourceMetadata::returning(MediaInfo::new_full(
        MediaPlaybackType::Video,
        MusicInfo {
            bitrate: 192_000,
            ..MusicInfo::default()
        },
        updated_video,
    )));
    vm.update_properties(&media);

    assert_eq!(vm.media_properties().len(), initial_media);
    assert_eq!(vm.video_properties().len(), initial_video);
    assert_eq!(vm.audio_properties().len(), initial_audio);
    assert_eq!(row(vm.media_properties(), MediaProperty::Title), "Updated Title");
    assert_eq!(
        row(vm.video_properties(), MediaProperty::Resolution),
        "1920\u{00d7}1080"
    );
    assert_eq!(row(vm.video_properties(), MediaProperty::BitRate), "8000 kbps");
    assert_eq!(row(vm.audio_properties(), MediaProperty::BitRate), "192 kbps");
}

#[test]
fn load_properties_when_media_already_has_storage_properties_does_not_reset_them_to_empty() {
    let source: Arc<dyn MediaSource> = Arc::new(FileMediaSource::new(r"C:\videos\movie.mp4"));
    let video = VideoInfo {
        title: "Storage Title".to_string(),
        bitrate: 5_000_000,
        producers: "Storage Producer".to_string(),
        ..VideoInfo::default()
    };
    let media = Arc::new(MediaViewModel::new(source));
    media.set_media_info(MediaInfo::new_full(
        MediaPlaybackType::Video,
        MusicInfo::default(),
        video,
    ));

    let vlc_video = VideoInfo {
        width: 1920,
        height: 1080,
        bitrate: 0,
        ..VideoInfo::default()
    };
    let mut vm = pane(
        None,
        None,
        Some(Rc::new(FakePlaybackMetadata::returning(MediaInfo::new_full(
            MediaPlaybackType::Video,
            MusicInfo::default(),
            vlc_video,
        )))),
        Some(player_context(Arc::new(TestMediaPlayer::new()))),
        Some(Rc::new(RecordingPlayerService::default())),
        None,
    );

    vm.load_properties(&media);

    assert_eq!(row(vm.media_properties(), MediaProperty::Title), "Storage Title");
    assert_eq!(
        row(vm.media_properties(), MediaProperty::Producers),
        "Storage Producer"
    );
    assert_eq!(row(vm.video_properties(), MediaProperty::BitRate), "5000 kbps");
    assert_eq!(
        row(vm.video_properties(), MediaProperty::Resolution),
        "1920\u{00d7}1080"
    );
}

#[test]
fn load_properties_resolves_the_content_type_on_demand_when_the_file_is_not_cached() {
    let path = "/tmp/screenbox-property-tests/cover.jpg";
    let source: Arc<dyn MediaSource> = Arc::new(FileMediaSource::new(path));
    let media = Arc::new(MediaViewModel::new(source));
    media.load_details_source(&FakeSourceMetadata::returning(MediaInfo::new(
        MediaPlaybackType::Image,
    )));

    let files = Rc::new(support::FakeFiles::new());
    files.existing.lock().expect("lock").push(path.to_string());
    let mut vm = pane(
        Some(files),
        None,
        Some(Rc::new(FakePlaybackMetadata::empty())),
        Some(player_context(Arc::new(TestMediaPlayer::new()))),
        Some(Rc::new(RecordingPlayerService::default())),
        None,
    );

    vm.load_properties(&media);

    assert!(
        vm.file_properties()
            .iter()
            .any(|row| row.key == MediaProperty::ContentType && !row.value.is_empty()),
        "content type row should be resolved from the file"
    );
}
