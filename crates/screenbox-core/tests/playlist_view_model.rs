//! Durable playlists (`PlaylistViewModelTests`).
//!
//! Upstream awaits real async thumbnail calls gated by `TaskCompletionSource`; the port's thumbnail state machine
//! is synchronous, so the same scenarios are driven with a gated backend: a call stays `Pending` until the test
//! releases it, then `resume_thumbnail` continues the job. Timer debounces run on a `TestClock`.

mod support;

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

use screenbox_core::enums::RecentItemKind;
use screenbox_core::helpers::CancellationToken;
use screenbox_core::models::PlaylistThumbnailItem;
use screenbox_core::models::{PlaylistRecordDto, RawMediaRecordDto};
use screenbox_core::services::Thumbnail;
use screenbox_core::testing::TestClock;
use screenbox_core::time::{DateTimeOffset, TimeSpan};
use screenbox_core::view_models::playlist::{PlaylistThumbnailBackend, Step};
use screenbox_core::view_models::{MediaViewModel, PlaylistDetailsPageViewModel, PlaylistViewModel};

use support::{FakeCollages, media};

fn id(n: u32) -> String {
    format!("00000000-0000-0000-0000-{n:012}")
}

fn create_playlist(
    thumbnails: Arc<dyn screenbox_core::services::PlaylistThumbnailService>,
) -> PlaylistViewModel {
    let playlist = PlaylistViewModel::new(None, thumbnails, None, TestClock::new().queue(), None);
    playlist.set_name("Favorites");
    playlist
}

/// A backend whose read/build calls can be parked until the test releases them.
#[derive(Default)]
struct GatedBackend {
    read_calls: Cell<u32>,
    build_calls: Cell<u32>,
    read_released: Cell<bool>,
    build_released: Cell<bool>,
    build_tokens: RefCell<Vec<CancellationToken>>,
    deleted: RefCell<Vec<String>>,
    build_result: RefCell<Option<Vec<u8>>>,
}

impl GatedBackend {
    fn release_read(&self) {
        self.read_released.set(true);
    }

    fn release_build(&self) {
        self.build_released.set(true);
    }

    fn deleted(&self) -> Vec<String> {
        self.deleted.borrow().clone()
    }

    fn build_tokens(&self) -> Vec<CancellationToken> {
        self.build_tokens.borrow().clone()
    }
}

impl PlaylistThumbnailBackend for GatedBackend {
    fn read(&self, _playlist_id: &str, _token: &CancellationToken) -> Step<Option<Vec<u8>>> {
        self.read_calls.set(self.read_calls.get() + 1);
        if self.read_released.get() {
            Step::Ready(None)
        } else {
            Step::Pending
        }
    }

    fn build(
        &self,
        _playlist_id: &str,
        _items: &[PlaylistThumbnailItem],
        token: &CancellationToken,
    ) -> Step<Option<Vec<u8>>> {
        self.build_calls.set(self.build_calls.get() + 1);
        {
            let mut tokens = self.build_tokens.borrow_mut();
            if tokens.last().map(CancellationToken::is_cancelled) != Some(token.is_cancelled())
                || tokens.is_empty()
            {
                tokens.push(token.clone());
            }
        }
        if self.build_released.get() {
            Step::Ready(self.build_result.borrow_mut().take())
        } else {
            Step::Pending
        }
    }

    fn delete(&self, playlist_id: &str) {
        self.deleted.borrow_mut().push(playlist_id.to_string());
    }

    fn decode(&self, bytes: &[u8]) -> Option<Thumbnail> {
        (!bytes.is_empty()).then(|| support::thumbnail(bytes))
    }
}

fn gated_playlist(backend: Rc<GatedBackend>) -> PlaylistViewModel {
    PlaylistViewModel::with_backend(None, backend, None, TestClock::new().queue(), None)
}

#[test]
fn adding_duplicate_media_wraps_canonical_media_in_distinct_entries() {
    let playlist = create_playlist(Arc::new(FakeCollages::new()));
    let media = media("song1");

    playlist.add_items(&[Arc::clone(&media), Arc::clone(&media)]);

    let items = playlist.items();
    assert_eq!(items.len(), 2);
    assert!(!Arc::ptr_eq(&items[0], &items[1]));
    assert!(Arc::ptr_eq(items[0].media(), &media));
    assert!(Arc::ptr_eq(items[1].media(), &media));
}

#[test]
fn adding_duplicate_at_an_index_inserts_at_the_target_without_cloning_media() {
    let playlist = create_playlist(Arc::new(FakeCollages::new()));
    let media1 = media("song1");
    let media2 = media("song2");

    playlist.add_items(&[Arc::clone(&media1), Arc::clone(&media2)]);
    playlist.add_items_at(&[Arc::clone(&media1)], 1);

    let items = playlist.items();
    assert_eq!(items.len(), 3);
    assert!(Arc::ptr_eq(items[0].media(), &media1));
    assert!(Arc::ptr_eq(items[1].media(), &media1));
    assert!(Arc::ptr_eq(items[2].media(), &media2));
    assert!(!Arc::ptr_eq(&items[0], &items[1]));
}

#[test]
fn removing_a_duplicate_entry_removes_only_the_targeted_entry() {
    let playlist = create_playlist(Arc::new(FakeCollages::new()));
    let media = media("song1");

    playlist.add_items(&[Arc::clone(&media), Arc::clone(&media)]);
    let first = playlist.item_at(0).expect("first");
    let second = playlist.item_at(1).expect("second");

    assert!(playlist.remove(&first));

    let items = playlist.items();
    assert_eq!(items.len(), 1);
    assert!(Arc::ptr_eq(&items[0], &second));
    assert!(Arc::ptr_eq(items[0].media(), &media));
}

#[test]
fn to_queue_session_wraps_canonical_media_with_the_playlist_origin() {
    let playlist = create_playlist(Arc::new(FakeCollages::new()));
    let media1 = media("song1");
    let media2 = media("song2");

    playlist.add_items(&[Arc::clone(&media1), Arc::clone(&media2), Arc::clone(&media1)]);
    let session = playlist.to_queue_session();

    assert_eq!(session.items().len(), 3);
    assert_eq!(session.current_index(), 0);
    let origin = session
        .current_item()
        .and_then(|slot| slot.origin())
        .expect("origin");
    assert_eq!(origin.kind, RecentItemKind::Playlist);
    assert_eq!(origin.source_id, playlist.id());
    assert!(Arc::ptr_eq(session.items()[0].media(), &media1));
    assert!(Arc::ptr_eq(session.items()[1].media(), &media2));
    assert!(Arc::ptr_eq(session.items()[2].media(), &media1));
    assert!(!Arc::ptr_eq(&session.items()[0], &session.items()[2]));
}

#[test]
#[allow(clippy::arc_with_non_send_sync)] // PlaylistDetailsPageViewModel takes Arc; the view model is UI-thread confined
fn playing_a_duplicate_entry_starts_the_queue_at_the_clicked_index() {
    let playlist = Arc::new(create_playlist(Arc::new(FakeCollages::new())));
    let media_a = media("songA");
    let media_b = media("songB");
    playlist.add_items(&[Arc::clone(&media_a), Arc::clone(&media_b), Arc::clone(&media_a)]);

    let bus = Rc::new(screenbox_core::messaging::MessageBus::new());
    let mut details =
        PlaylistDetailsPageViewModel::new(None, None, None, None, None, Some(Rc::clone(&bus)), None);
    details.on_navigated_to(Arc::clone(&playlist));

    let sent = Arc::new(std::sync::Mutex::new(None));
    let recorder = Arc::clone(&sent);
    let _guard = bus.subscribe(
        move |message: &mut screenbox_core::messages::SetQueueMessage<
            screenbox_core::view_models::QueueItemViewModel<MediaViewModel>,
        >| {
            *recorder.lock().expect("lock") = Some((message.should_play, message.value.clone()));
        },
    );

    let clicked = playlist.item_at(2).expect("entry");
    details.play(&clicked);

    let (should_play, session) = sent.lock().expect("lock").clone().expect("queue sent");
    assert!(should_play);
    assert_eq!(session.current_index(), 2);
    let current = session.current_item().expect("current");
    assert!(Arc::ptr_eq(current.media(), &media_a));
    assert_eq!(session.items().len(), 3);
    let origin = current.origin().expect("origin");
    assert_eq!(origin.kind, RecentItemKind::Playlist);
    assert_eq!(origin.source_id, playlist.id());
}

#[test]
fn loading_a_placeholder_playlist_reads_the_cache_without_generating_a_collage() {
    let thumbnails = Arc::new(FakeCollages::new());
    let playlist = create_playlist(thumbnails.clone());
    playlist.load_placeholder(&id(1), "Recent Playlist");

    playlist.load_thumbnail();

    assert_eq!(thumbnails.read_calls(), 1);
    assert_eq!(thumbnails.build_calls(), 0);
}

#[test]
fn concurrent_loads_dedupe_the_in_flight_read() {
    let backend = Rc::new(GatedBackend::default());
    let playlist = gated_playlist(Rc::clone(&backend));
    playlist.load_placeholder(&id(2), "Recent Playlist");

    playlist.load_thumbnail();
    playlist.load_thumbnail();
    assert_eq!(
        backend.read_calls.get(),
        1,
        "second load joins the in-flight read"
    );

    backend.release_read();
    assert!(playlist.resume_thumbnail());
    assert!(playlist.thumbnail().is_none());
}

#[test]
fn refreshing_an_empty_playlist_deletes_the_cached_thumbnail() {
    let backend = Rc::new(GatedBackend::default());
    let playlist = gated_playlist(Rc::clone(&backend));

    playlist.refresh_thumbnail();

    assert!(playlist.thumbnail().is_none());
    assert_eq!(backend.deleted(), vec![playlist.id()]);
}

#[test]
fn a_superseded_refresh_cancels_the_previous_operation() {
    let backend = Rc::new(GatedBackend::default());
    let playlist = gated_playlist(Rc::clone(&backend));
    playlist.add_items(&[media("song1")]);

    playlist.refresh_thumbnail();
    playlist.refresh_thumbnail();

    let tokens = backend.build_tokens();
    assert_eq!(tokens.len(), 2);
    assert!(tokens[0].is_cancelled());
    assert!(!tokens[1].is_cancelled());

    backend.release_build();
    assert!(playlist.resume_thumbnail());
}

fn large_record() -> PlaylistRecordDto {
    PlaylistRecordDto {
        id: id(3),
        display_name: "Large Playlist".to_string(),
        last_updated: DateTimeOffset::now(),
        items: (0..35)
            .map(|i| RawMediaRecordDto {
                path: format!("https://example.com/song{i}.mp3"),
                title: format!("Song {i}"),
                ..RawMediaRecordDto::default()
            })
            .collect(),
    }
}

fn loaded_playlist(
    thumbnails: Arc<dyn screenbox_core::services::PlaylistThumbnailService>,
    queue: &screenbox_core::state::TimerQueue,
) -> PlaylistViewModel {
    let playlist = PlaylistViewModel::new(
        None,
        thumbnails,
        Some(Rc::new(support::detached_factory())),
        queue.clone(),
        None,
    );
    playlist.load(&large_record());
    playlist
}

#[test]
fn item_edits_refresh_within_the_scan_window_and_are_ignored_beyond_it() {
    let clock = TestClock::new();
    let queue = clock.queue();
    let thumbnails = Arc::new(FakeCollages::new());
    let playlist = loaded_playlist(thumbnails.clone(), &queue);

    playlist.move_item(32, 33);
    playlist.replace_item(
        32,
        Arc::new(screenbox_core::view_models::PlaylistItemViewModel::new(media(
            "replaced",
        ))),
    );
    playlist.remove_at(32);

    clock.advance_and_poll(&queue, TimeSpan::from_millis(150));
    assert_eq!(thumbnails.build_calls(), 0);

    playlist.remove_at(4);
    clock.advance_and_poll(&queue, TimeSpan::from_millis(50));
    assert_eq!(thumbnails.build_calls(), 1);

    playlist.remove_at(31);
    clock.advance_and_poll(&queue, TimeSpan::from_millis(50));
    assert_eq!(thumbnails.build_calls(), 2);
}

#[test]
fn bulk_add_and_insert_beyond_the_scan_window_with_an_existing_thumbnail_does_not_rebuild_the_cover() {
    let clock = TestClock::new();
    let queue = clock.queue();
    let thumbnails = Arc::new(FakeCollages::new());
    let playlist = loaded_playlist(thumbnails.clone(), &queue);
    playlist.set_thumbnail(Some(Arc::new(support::thumbnail(&[1, 2, 3]))));

    playlist.add_items(&[media("extra1"), media("extra2")]);
    playlist.add_items_at(&[media("extra3"), media("extra4")], 32);

    clock.advance_and_poll(&queue, TimeSpan::from_millis(150));
    assert_eq!(thumbnails.build_calls(), 0);

    playlist.add_items_at(&[media("early1"), media("early2")], 5);
    clock.advance_and_poll(&queue, TimeSpan::from_millis(50));
    assert_eq!(thumbnails.build_calls(), 1);
}

#[test]
fn a_load_superseded_while_reading_the_cache_does_not_delete_the_cached_thumbnail() {
    let backend = Rc::new(GatedBackend::default());
    let playlist = gated_playlist(Rc::clone(&backend));
    playlist.add_items(&[media("song1")]);

    playlist.load_thumbnail();
    playlist.refresh_thumbnail();
    backend.release_read();
    let _ = playlist.resume_thumbnail();

    assert!(backend.deleted().is_empty());
}

#[test]
fn a_load_while_a_refresh_is_in_flight_awaits_it_without_cancelling() {
    let backend = Rc::new(GatedBackend::default());
    let playlist = gated_playlist(Rc::clone(&backend));
    playlist.add_items(&[media("song1")]);

    playlist.refresh_thumbnail();
    playlist.load_thumbnail();

    assert_eq!(backend.read_calls.get(), 0);
    let tokens = backend.build_tokens();
    assert_eq!(tokens.len(), 1);
    assert!(!tokens[0].is_cancelled());

    backend.release_build();
    assert!(playlist.resume_thumbnail());
}
