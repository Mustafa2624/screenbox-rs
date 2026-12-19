//! The Home page (`HomePageViewModelTests`).

mod support;

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use screenbox_core::coordinators::RecentItem;
use screenbox_core::enums::RecentItemKind;
use screenbox_core::messages::{
    PlayMediaMessage, QueuePlaybackState, QueuePlaybackStateChangedMessage, QueuePlaybackStateRequestMessage,
    QueueRequestMessage, SetQueueMessage, TogglePlayPauseMessage,
};
use screenbox_core::messaging::{MessageBus, PropertyChangedMessage};
use screenbox_core::models::{QueueOrigin, QueueSession, SessionId};
use screenbox_core::state::{GeneralSettingsContext, RecentContext};
use screenbox_core::testing::{MemorySettingsStorage, TestClock};
use screenbox_core::view_models::home_page::RecentActions;
use screenbox_core::view_models::{
    AlbumViewModel, ArtistViewModel, HomePageViewModel, ItemIndexRange, MediaViewModel, PlaylistViewModel,
    QueueItemViewModel, RecentMediaItemViewModel,
};

use support::FakeCollages;

type Card = Arc<dyn RecentItem<MediaViewModel>>;

struct Harness {
    bus: Rc<MessageBus>,
    recent: Rc<RefCell<RecentContext<dyn RecentItem<MediaViewModel>>>>,
    settings: Rc<RefCell<GeneralSettingsContext>>,
    page: HomePageViewModel,
}

fn harness(recent_items: Vec<Card>) -> Harness {
    let bus = Rc::new(MessageBus::new());
    let recent: Rc<RefCell<RecentContext<dyn RecentItem<MediaViewModel>>>> =
        Rc::new(RefCell::new(RecentContext::new(Some(Rc::clone(&bus)))));
    recent.borrow_mut().set_recent(recent_items);
    let settings = Rc::new(RefCell::new(GeneralSettingsContext::new(
        MemorySettingsStorage::new(),
        None,
    )));
    let page = HomePageViewModel::new(
        Rc::clone(&recent),
        Rc::clone(&settings),
        Rc::new(support::detached_factory()),
        None,
        None,
        Some(Rc::clone(&bus)),
    );
    Harness {
        bus,
        recent,
        settings,
        page,
    }
}

fn single_card(media: Arc<MediaViewModel>) -> Card {
    Arc::new(RecentMediaItemViewModel::new(media))
}

fn playlist(empty: bool) -> PlaylistViewModel {
    let playlist = PlaylistViewModel::new(
        None,
        Arc::new(FakeCollages::new()),
        None,
        TestClock::new().queue(),
        None,
    );
    playlist.load_placeholder(
        &if empty {
            uuid_like("empty")
        } else {
            uuid_like("full")
        },
        "Playlist A",
    );
    if !empty {
        playlist.add_items(&[support::media("song1")]);
    }
    playlist
}

/// A stable GUID-shaped id, so `load_placeholder` accepts it.
fn uuid_like(seed: &str) -> String {
    let byte = seed.bytes().next().unwrap_or(0);
    format!(
        "{:02x}{:02x}{:02x}{:02x}-0000-0000-0000-000000000000",
        byte, byte, byte, byte
    )
}

fn respond_with_empty_queue(bus: &MessageBus) -> screenbox_core::messaging::Subscription {
    bus.subscribe(
        |message: &mut QueueRequestMessage<QueueItemViewModel<MediaViewModel>>| {
            screenbox_core::messaging::RequestMessage::set_response(
                message,
                QueueSession::with_current_index(0, Vec::new(), None),
            );
        },
    )
}

fn record_set_queue(
    bus: &MessageBus,
    recorded: Arc<std::sync::Mutex<Option<QueueSession<QueueItemViewModel<MediaViewModel>>>>>,
) -> screenbox_core::messaging::Subscription {
    bus.subscribe(
        move |message: &mut SetQueueMessage<QueueItemViewModel<MediaViewModel>>| {
            *recorded.lock().expect("lock") = Some(message.value.clone());
        },
    )
}

#[test]
fn play_selected_next_queues_selected_items_in_natural_forward_order() {
    let track1 = support::media("Track 1");
    let track2 = support::media("Track 2");
    let track3 = support::media("Track 3");
    let album = Arc::new(AlbumViewModel::new("Album 1", "Artist 1"));
    album.add_related_song(Arc::clone(&track1));
    album.add_related_song(Arc::clone(&track2));

    let mut h = harness(vec![album, single_card(track3)]);
    let _responder = respond_with_empty_queue(&h.bus);
    let queued = Arc::new(std::sync::Mutex::new(None));
    let _recorder = record_set_queue(&h.bus, Arc::clone(&queued));

    h.page.selection_mut().select_range(ItemIndexRange::new(0, 2));
    h.page.play_selected_next();

    let queued = queued.lock().expect("lock").clone().expect("queue sent");
    let names: Vec<&str> = queued.items().iter().map(|slot| slot.media().name()).collect();
    assert_eq!(names, vec!["Track 1", "Track 2", "Track 3"]);
}

#[test]
fn play_selected_multiple_items_clears_container_origin_so_tracks_record_individually() {
    let track1 = support::media("Track 1");
    let track2 = support::media("Track 2");
    let mut h = harness(vec![single_card(track1), single_card(track2)]);
    let sent = Arc::new(std::sync::Mutex::new(None));
    let _recorder = record_set_queue(&h.bus, Arc::clone(&sent));

    h.page.selection_mut().select_range(ItemIndexRange::new(0, 2));
    h.page.play_selected();

    let sent = sent.lock().expect("lock").clone().expect("queue sent");
    assert_eq!(sent.items().len(), 2);
    assert!(sent.items()[0].origin().is_none());
    assert!(sent.items()[1].origin().is_none());
}

#[test]
#[allow(clippy::arc_with_non_send_sync)] // the bus and the cards are UI-thread confined; RecentItem needs Arc
fn context_media_resolves_album_artist_and_playlist() {
    let mut h = harness(Vec::new());
    let artist = Arc::new(ArtistViewModel::new("Artist A"));
    let album = Arc::new(AlbumViewModel::new("Album A", "Artist A"));
    let track = support::media("Track 1");
    track.set_album_handle(Some(Arc::clone(&album)));
    track.set_artist_handles(vec![Arc::clone(&artist)]);
    album.add_related_song(Arc::clone(&track));
    artist.add_related_song(Arc::clone(&track));

    h.page.set_context_media(Some(single_card(track)));
    assert!(Arc::ptr_eq(&h.page.context_album().expect("album"), &album));
    assert!(Arc::ptr_eq(&h.page.context_artist().expect("artist"), &artist));
    assert!(h.page.context_playlist().is_none());

    h.page.set_context_media(Some(album.clone() as Card));
    assert!(Arc::ptr_eq(&h.page.context_album().expect("album"), &album));
    assert!(Arc::ptr_eq(&h.page.context_artist().expect("artist"), &artist));

    h.page.set_context_media(Some(artist.clone() as Card));
    assert!(h.page.context_album().is_none());
    assert!(Arc::ptr_eq(&h.page.context_artist().expect("artist"), &artist));

    // Empty placeholders do not expose ContextAlbum/ContextArtist/ContextPlaylist.
    h.page.set_context_media(Some(
        Arc::new(AlbumViewModel::new("Empty Album", "Artist")) as Card
    ));
    assert!(h.page.context_album().is_none());
    h.page
        .set_context_media(Some(Arc::new(ArtistViewModel::new("Empty Artist")) as Card));
    assert!(h.page.context_artist().is_none());
    h.page.set_context_media(Some(Arc::new(playlist(true)) as Card));
    assert!(h.page.context_playlist().is_none());
}

#[test]
fn play_media_view_model_toggles_only_when_playing_individually() {
    let track = support::media("Track 1");
    let album = Arc::new(AlbumViewModel::new("Album A", "Artist A"));
    let h = harness(Vec::new());
    let card = Arc::new(RecentMediaItemViewModel::new(Arc::clone(&track)));
    let _binding = screenbox_core::view_models::recent_media_item::bind_playback(&h.bus, &card);

    let plays = Arc::new(AtomicU32::new(0));
    let plays_recorder = Arc::clone(&plays);
    let _play_guard = h
        .bus
        .subscribe(move |_message: &mut PlayMediaMessage<MediaViewModel>| {
            plays_recorder.fetch_add(1, Ordering::Relaxed);
        });
    let toggles = Arc::new(AtomicU32::new(0));
    let toggles_recorder = Arc::clone(&toggles);
    let _toggle_guard = h.bus.subscribe(move |_message: &mut TogglePlayPauseMessage| {
        toggles_recorder.fetch_add(1, Ordering::Relaxed);
    });

    h.bus
        .broadcast(QueuePlaybackStateChangedMessage::new(QueuePlaybackState::new(
            SessionId::new(),
            Some(QueueOrigin::album(album.album_key(), album.name(), "Artist A")),
            Some(Arc::clone(&track)),
            true,
        )));
    let card_item = card.clone() as Card;
    assert!(!card_item.is_media_active());
    h.page.play(&card_item);
    assert_eq!(plays.load(Ordering::Relaxed), 1);
    assert_eq!(toggles.load(Ordering::Relaxed), 0);

    h.bus
        .broadcast(QueuePlaybackStateChangedMessage::new(QueuePlaybackState::new(
            SessionId::new(),
            None,
            Some(Arc::clone(&track)),
            true,
        )));
    assert!(card_item.is_media_active());
    assert!(card.is_playing());
    h.page.play(&card_item);
    assert_eq!(toggles.load(Ordering::Relaxed), 1);
}

#[test]
fn recent_syncs_ordering_and_removals_from_recent_context_snapshots() {
    let track1 = single_card(support::media("Track 1"));
    let track2 = single_card(support::media("Track 2"));
    let track3 = single_card(support::media("Track 3"));
    let mut h = harness(vec![Arc::clone(&track1), Arc::clone(&track2)]);

    assert_eq!(h.page.recent().len(), 2);
    assert!(Arc::ptr_eq(&h.page.recent()[0], &track1));
    assert!(Arc::ptr_eq(&h.page.recent()[1], &track2));

    let sender = h.recent.borrow().id();
    let old = h.page.recent().to_vec();
    let new = vec![Arc::clone(&track3), Arc::clone(&track2), Arc::clone(&track1)];
    h.recent.borrow_mut().set_recent(new.clone());
    h.page
        .receive_recent_changed(&PropertyChangedMessage::new(sender, "Recent", old, new));

    assert_eq!(h.page.recent().len(), 3);
    assert!(Arc::ptr_eq(&h.page.recent()[0], &track3));
    assert!(Arc::ptr_eq(&h.page.recent()[1], &track2));
    assert!(Arc::ptr_eq(&h.page.recent()[2], &track1));

    let sender = h.recent.borrow().id();
    let old = h.page.recent().to_vec();
    h.recent.borrow_mut().set_recent(Vec::new());
    h.page
        .receive_recent_changed(&PropertyChangedMessage::new(sender, "Recent", old, Vec::new()));
    assert!(h.page.recent().is_empty());
}

#[derive(Default)]
struct RecordingCoordinator {
    removed: Vec<String>,
}

impl RecentActions for RecordingCoordinator {
    fn load(&mut self, _force: bool) {}
    fn load_details(&self) {}
    fn remove(&mut self, item: &Card) {
        self.removed.push(item.name().to_string());
    }
    fn clear(&mut self) {}
}

#[test]
#[allow(clippy::arc_with_non_send_sync)] // the bus and the cards are UI-thread confined; RecentItem needs Arc
fn placeholder_containers_disable_play_and_queue_but_allow_remove() {
    let h = harness(Vec::new());
    let coordinator = Rc::new(RefCell::new(RecordingCoordinator::default()));
    let mut page = HomePageViewModel::new(
        Rc::clone(&h.recent),
        Rc::clone(&h.settings),
        Rc::new(support::detached_factory()),
        None,
        None,
        Some(Rc::clone(&h.bus)),
    )
    .with_coordinator(coordinator.clone());

    let placeholders: Vec<Card> = vec![
        Arc::new(AlbumViewModel::new("Album A", "Artist A")),
        Arc::new(ArtistViewModel::new("Artist A")),
        Arc::new(playlist(true)),
    ];
    for placeholder in &placeholders {
        assert!(!placeholder.can_play());
        assert!(placeholder.queue_items().is_empty());
        page.remove(placeholder);
    }
    assert_eq!(
        coordinator.borrow().removed,
        vec!["Album A", "Artist A", "Playlist A"]
    );
}

#[test]
fn play_command_resumes_a_paused_single_media_in_an_individual_queue() {
    let track = support::media("Track 1");
    let album = Arc::new(AlbumViewModel::new("Album A", "Artist A"));
    let h = harness(Vec::new());
    let state = Arc::new(std::sync::Mutex::new(QueuePlaybackState::new(
        SessionId::new(),
        None,
        Some(Arc::clone(&track)),
        false,
    )));
    let responder_state = Arc::clone(&state);
    let _responder = h.bus.subscribe(
        move |message: &mut QueuePlaybackStateRequestMessage<MediaViewModel>| {
            screenbox_core::messaging::RequestMessage::set_response(
                message,
                responder_state.lock().expect("lock").clone(),
            );
        },
    );
    let card = Arc::new(RecentMediaItemViewModel::new(Arc::clone(&track)));
    let _binding = screenbox_core::view_models::recent_media_item::bind_playback(&h.bus, &card);
    let card_item = card.clone() as Card;

    let toggles = Arc::new(AtomicU32::new(0));
    let toggles_recorder = Arc::clone(&toggles);
    let _toggle_guard = h.bus.subscribe(move |_message: &mut TogglePlayPauseMessage| {
        toggles_recorder.fetch_add(1, Ordering::Relaxed);
    });
    let plays = Arc::new(AtomicU32::new(0));
    let plays_recorder = Arc::clone(&plays);
    let _play_guard = h
        .bus
        .subscribe(move |_message: &mut PlayMediaMessage<MediaViewModel>| {
            plays_recorder.fetch_add(1, Ordering::Relaxed);
        });

    // Paused in an individually tracked queue -> toggles play/pause instead of replacing the queue.
    assert!(card_item.is_media_active());
    assert!(!card.is_playing());
    h.page.play(&card_item);
    assert_eq!(toggles.load(Ordering::Relaxed), 1);
    assert_eq!(plays.load(Ordering::Relaxed), 0);

    // Paused inside a container queue (Album) -> starts the track standalone.
    *state.lock().expect("lock") = QueuePlaybackState::new(
        SessionId::new(),
        Some(QueueOrigin::album(album.album_key(), album.name(), "Artist A")),
        Some(Arc::clone(&track)),
        false,
    );
    h.bus.broadcast(QueuePlaybackStateChangedMessage::new(
        state.lock().expect("lock").clone(),
    ));
    assert!(!card_item.is_media_active());
    h.page.play(&card_item);
    assert_eq!(toggles.load(Ordering::Relaxed), 1);
    assert_eq!(plays.load(Ordering::Relaxed), 1);
}

#[test]
fn show_recent_when_disabled_hides_recent_items() {
    let track1 = single_card(support::media("Track 1"));
    let mut h = harness(vec![Arc::clone(&track1)]);
    h.settings.borrow_mut().set_show_recent(false);
    h.page.on_loaded();
    assert!(h.page.recent().is_empty());

    let sender = h.recent.borrow().id();
    let old = h.page.recent().to_vec();
    let new = vec![Arc::clone(&track1), single_card(support::media("Track 2"))];
    h.recent.borrow_mut().set_recent(new.clone());
    h.page
        .receive_recent_changed(&PropertyChangedMessage::new(sender, "Recent", old, new));
    assert!(h.page.recent().is_empty());

    h.settings.borrow_mut().set_show_recent(true);
    h.page.on_loaded();
    assert_eq!(h.page.recent().len(), 2);
}

#[test]
fn play_selected_mixed_recent_origins_preserves_per_item_origins() {
    let album = Arc::new(AlbumViewModel::new("Album A", "Artist A"));
    let album_track = support::media("Album Track");
    album.add_related_song(Arc::clone(&album_track));
    let single_track = support::media("Single Track");
    let mut h = harness(vec![album, single_card(Arc::clone(&single_track))]);
    let sent = Arc::new(std::sync::Mutex::new(None));
    let _recorder = record_set_queue(&h.bus, Arc::clone(&sent));

    h.page.selection_mut().select_range(ItemIndexRange::new(0, 2));
    h.page.play_selected();

    let sent = sent.lock().expect("lock").clone().expect("queue sent");
    assert_eq!(sent.items().len(), 2);
    assert!(Arc::ptr_eq(sent.items()[0].media(), &album_track));
    assert_eq!(
        sent.items()[0].origin().map(|origin| origin.kind),
        Some(RecentItemKind::Album)
    );
    assert!(Arc::ptr_eq(sent.items()[1].media(), &single_track));
    assert!(sent.items()[1].origin().is_none());
}
