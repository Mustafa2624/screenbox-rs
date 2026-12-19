//! Playback badges on containers and the queue helpers (`ContainerPlaybackStateTests`).

mod support;

use std::sync::Arc;

use screenbox_core::enums::RecentItemKind;
use screenbox_core::helpers::messenger_extensions;
use screenbox_core::messages::{
    QueuePlaybackState, QueuePlaybackStateRequestMessage, QueueRequestMessage, SetQueueMessage,
    TogglePlayPauseMessage,
};
use screenbox_core::messaging::MessageBus;
use screenbox_core::models::{QueueOrigin, QueueSession};
use screenbox_core::testing::TestClock;
use screenbox_core::time::TimeSpan;
use screenbox_core::view_models::{
    AlbumViewModel, ArtistViewModel, MediaViewModel, PlaylistViewModel, QueueItemViewModel, album, artist,
};

use support::media;

fn session_id() -> screenbox_core::models::SessionId {
    screenbox_core::models::SessionId::new()
}

#[test]
fn album_queue_playback_state_updates_when_origin_matches() {
    let bus = MessageBus::new();
    let album = AlbumViewModel::new("Abbey Road", "The Beatles");
    let song = media("Come Together");
    let id = session_id();

    bus.broadcast(screenbox_core::messages::QueuePlaybackStateChangedMessage::new(
        QueuePlaybackState::new(
            id,
            Some(QueueOrigin::album(album.album_key(), album.name(), "The Beatles")),
            Some(Arc::clone(&song)),
            true,
        ),
    ));
    album.apply_playback_state(&QueuePlaybackState::new(
        id,
        Some(QueueOrigin::album(album.album_key(), album.name(), "The Beatles")),
        Some(Arc::clone(&song)),
        true,
    ));

    assert!(album.is_queue_active());
    assert!(album.is_playing());

    album.apply_playback_state(&QueuePlaybackState::new(
        id,
        Some(QueueOrigin::album(album.album_key(), album.name(), "The Beatles")),
        Some(Arc::clone(&song)),
        false,
    ));

    assert!(album.is_queue_active());
    assert!(!album.is_playing());
}

#[test]
fn album_remains_inactive_when_origin_does_not_match() {
    let bus = MessageBus::new();
    let album = AlbumViewModel::new("Abbey Road", "The Beatles");
    let song = media("Come Together");
    let state = QueuePlaybackState::new(
        session_id(),
        Some(QueueOrigin::single_media(
            song.location(),
            song.name(),
            song.caption(),
        )),
        Some(Arc::clone(&song)),
        true,
    );

    album.apply_playback_state(&state);
    let _ = AssertUnused(bus);

    assert!(!album.is_queue_active());
    assert!(!album.is_playing());
}

struct AssertUnused<T>(T);
impl<T> Drop for AssertUnused<T> {
    fn drop(&mut self) {}
}

#[test]
fn artist_queue_playback_state_updates_when_origin_matches() {
    let artist = ArtistViewModel::new("The Beatles");
    let song = media("Come Together");
    let id = session_id();
    let matching = QueuePlaybackState::new(
        id,
        Some(QueueOrigin::artist(artist.artist_key(), artist.name())),
        Some(Arc::clone(&song)),
        true,
    );

    artist.apply_playback_state(&matching);
    assert!(artist.is_queue_active());
    assert!(artist.is_playing());

    artist.apply_playback_state(&QueuePlaybackState::new(
        id,
        Some(QueueOrigin::artist(artist.artist_key(), artist.name())),
        Some(song),
        false,
    ));
    assert!(artist.is_queue_active());
    assert!(!artist.is_playing());
}

#[test]
fn artist_remains_inactive_when_another_artist_is_playing() {
    let artist = ArtistViewModel::new("The Beatles");
    let other = ArtistViewModel::new("Queen");
    let song = media("Bohemian Rhapsody");
    let state = QueuePlaybackState::new(
        session_id(),
        Some(QueueOrigin::artist(other.artist_key(), other.name())),
        Some(song),
        true,
    );

    artist.apply_playback_state(&state);
    assert!(!artist.is_queue_active());
    assert!(!artist.is_playing());
}

#[test]
fn playlist_queue_playback_state_matches_its_origin_and_ignores_others() {
    let timers = TestClock::new().queue();
    let playlist = PlaylistViewModel::new(None, Arc::new(support::FakeCollages::new()), None, timers, None);
    let song = media("Track 1");
    let id = session_id();
    let origin = QueueOrigin::playlist(playlist.id(), playlist.name());

    playlist.apply_playback_state(&QueuePlaybackState::new(
        id,
        Some(origin.clone()),
        Some(Arc::clone(&song)),
        true,
    ));
    assert!(playlist.is_queue_active());
    assert!(playlist.is_playing());

    playlist.apply_playback_state(&QueuePlaybackState::new(
        id,
        Some(origin),
        Some(Arc::clone(&song)),
        false,
    ));
    assert!(playlist.is_queue_active());
    assert!(!playlist.is_playing());

    playlist.apply_playback_state(&QueuePlaybackState::new(
        id,
        Some(QueueOrigin::single_media(
            song.location(),
            song.name(),
            song.caption(),
        )),
        Some(song),
        true,
    ));
    assert!(!playlist.is_queue_active());
    assert!(!playlist.is_playing());
}

#[test]
fn album_play_toggles_when_its_queue_is_active() {
    let bus = MessageBus::new();
    let album = AlbumViewModel::new("Abbey Road", "The Beatles");
    let song = media("Come Together");
    album.add_related_song(Arc::clone(&song));
    album.apply_playback_state(&QueuePlaybackState::new(
        session_id(),
        Some(album.queue_origin()),
        Some(song),
        true,
    ));
    let toggled = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let recorder = std::sync::Arc::clone(&toggled);
    let _guard = bus.subscribe(move |_message: &mut TogglePlayPauseMessage| {
        recorder.store(true, std::sync::atomic::Ordering::Release);
    });

    album.play_album(&bus);

    assert!(toggled.load(std::sync::atomic::Ordering::Acquire));
}

#[test]
fn empty_album_artist_keeps_album_key_stable_after_update_properties() {
    let album = AlbumViewModel::new("Abbey Road", "");
    let initial_key = album.album_key();
    let artist = Arc::new(ArtistViewModel::new("The Beatles"));
    let song = media("Come Together");
    song.set_artist_handles(vec![Arc::clone(&artist)]);
    album.add_related_song(Arc::clone(&song));

    album.update_properties();

    assert_eq!(album.artist_name(), "The Beatles");
    assert_eq!(album.album_key(), initial_key);
}

#[test]
fn queue_and_play_with_an_active_media_and_different_origin_starts_a_new_session() {
    let bus = MessageBus::new();
    let album = AlbumViewModel::new("Abbey Road", "The Beatles");
    let song1 = media("Come Together");
    let song2 = media("Something");
    song1.set_is_media_active(true);
    let active_state = QueuePlaybackState::new(
        session_id(),
        Some(QueueOrigin::single_media(
            song1.location(),
            song1.name(),
            song1.caption(),
        )),
        Some(Arc::clone(&song1)),
        true,
    );
    let _responder = bus.subscribe(
        move |message: &mut QueuePlaybackStateRequestMessage<MediaViewModel>| {
            screenbox_core::messaging::RequestMessage::set_response(message, active_state.clone());
        },
    );
    let toggled = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let toggled_recorder = std::sync::Arc::clone(&toggled);
    let _toggle_guard = bus.subscribe(move |_message: &mut TogglePlayPauseMessage| {
        toggled_recorder.store(true, std::sync::atomic::Ordering::Release);
    });
    let queued: Arc<std::sync::Mutex<Option<QueueSession<QueueItemViewModel<MediaViewModel>>>>> =
        Arc::new(std::sync::Mutex::new(None));
    let queued_recorder = Arc::clone(&queued);
    let _queue_guard = bus.subscribe(
        move |message: &mut SetQueueMessage<QueueItemViewModel<MediaViewModel>>| {
            *queued_recorder.lock().expect("lock") = Some(message.value.clone());
        },
    );

    messenger_extensions::send_queue_and_play(
        &bus,
        &song1,
        &[Arc::clone(&song1), Arc::clone(&song2)],
        true,
        Some(QueueOrigin::album(album.album_key(), album.name(), "The Beatles")),
    );

    assert!(!toggled.load(std::sync::atomic::Ordering::Acquire));
    let queued = queued.lock().expect("lock").clone().expect("a queue was sent");
    let origin = queued
        .current_item()
        .and_then(|slot| slot.origin())
        .cloned()
        .expect("origin");
    assert!(origin.matches(RecentItemKind::Album, &album.album_key()));
}

#[test]
fn play_next_and_add_to_queue_preserve_existing_origins_and_stamp_inserted_items() {
    let bus = MessageBus::new();
    let album = AlbumViewModel::new("Abbey Road", "The Beatles");
    let album_origin = QueueOrigin::album(album.album_key(), album.name(), "The Beatles");
    let song1 = media("Come Together");
    let song2 = media("Something");
    let extra_song = media("Extra");

    let active_queue = QueueSession::with_current_index(
        0,
        vec![
            Arc::new(QueueItemViewModel::new(
                Arc::clone(&song1),
                Some(album_origin.clone()),
            )),
            Arc::new(QueueItemViewModel::new(
                Arc::clone(&song2),
                Some(album_origin.clone()),
            )),
        ],
        None,
    );
    let responder_queue = active_queue.clone();
    let _responder = bus.subscribe(
        move |message: &mut QueueRequestMessage<QueueItemViewModel<MediaViewModel>>| {
            screenbox_core::messaging::RequestMessage::set_response(message, responder_queue.clone());
        },
    );
    let last_sent: Arc<std::sync::Mutex<Option<QueueSession<QueueItemViewModel<MediaViewModel>>>>> =
        Arc::new(std::sync::Mutex::new(None));
    let recorder = Arc::clone(&last_sent);
    let _guard = bus.subscribe(
        move |message: &mut SetQueueMessage<QueueItemViewModel<MediaViewModel>>| {
            *recorder.lock().expect("lock") = Some(message.value.clone());
        },
    );

    messenger_extensions::send_play_next_media(&bus, &extra_song);
    {
        let sent = last_sent
            .lock()
            .expect("lock")
            .clone()
            .expect("play next sent a queue");
        assert_eq!(sent.items().len(), 3);
        assert_eq!(sent.items()[0].origin(), Some(&album_origin));
        assert_eq!(sent.items()[1].origin(), None);
        assert_eq!(sent.items()[2].origin(), Some(&album_origin));
    }

    *last_sent.lock().expect("lock") = None;
    let other_album = AlbumViewModel::new("Let It Be", "The Beatles");
    let other_origin = QueueOrigin::album(other_album.album_key(), other_album.name(), "The Beatles");
    messenger_extensions::send_add_to_queue_media(
        &bus,
        &[Arc::clone(&extra_song)],
        Some(other_origin.clone()),
    );
    let sent = last_sent
        .lock()
        .expect("lock")
        .clone()
        .expect("add to queue sent a queue");
    assert_eq!(sent.items()[0].origin(), Some(&album_origin));
    assert_eq!(sent.items()[2].origin(), Some(&other_origin));
}

#[test]
fn play_next_single_clears_shuffle_backup_and_neighboring_query() {
    let bus = MessageBus::new();
    let song1 = media("One");
    let extra = media("Two");
    let mut active_queue = QueueSession::with_current_index(
        0,
        vec![Arc::new(QueueItemViewModel::new(Arc::clone(&song1), None))],
        None,
    );
    active_queue.set_shuffle_backup(Some(screenbox_core::models::ShuffleBackup::new(
        active_queue.items().to_vec(),
    )));
    let responder_queue = active_queue.clone();
    let _responder = bus.subscribe(
        move |message: &mut QueueRequestMessage<QueueItemViewModel<MediaViewModel>>| {
            screenbox_core::messaging::RequestMessage::set_response(message, responder_queue.clone());
        },
    );
    let last_sent: Arc<std::sync::Mutex<Option<QueueSession<QueueItemViewModel<MediaViewModel>>>>> =
        Arc::new(std::sync::Mutex::new(None));
    let recorder = Arc::clone(&last_sent);
    let _guard = bus.subscribe(
        move |message: &mut SetQueueMessage<QueueItemViewModel<MediaViewModel>>| {
            *recorder.lock().expect("lock") = Some(message.value.clone());
        },
    );

    messenger_extensions::send_play_next_media(&bus, &extra);

    let sent = last_sent.lock().expect("lock").clone().expect("sent");
    assert!(sent.shuffle_backup().is_none());
    assert!(sent.neighboring_files_query().is_none());
    assert_eq!(sent.items().len(), 2);
}

#[test]
fn duplicate_media_slots_keep_independent_badges() {
    let song = media("Song");
    let first = Arc::new(QueueItemViewModel::new(Arc::clone(&song), None));
    let second = Arc::new(QueueItemViewModel::new(Arc::clone(&song), None));

    first.set_is_media_active(true);
    first.set_is_playing(true);

    assert!(first.is_media_active());
    assert!(first.is_playing());
    assert!(!second.is_media_active());
    assert!(!second.is_playing());
    assert!(Arc::ptr_eq(first.media(), second.media()));
    let _ = TimeSpan::from_millis(1);
}

#[test]
fn bind_playback_syncs_the_initial_state_when_registered() {
    let bus = MessageBus::new();
    let album = Arc::new(AlbumViewModel::new("Abbey Road", "The Beatles"));
    let song = media("Come Together");
    let state = QueuePlaybackState::new(
        session_id(),
        Some(QueueOrigin::album(album.album_key(), album.name(), "The Beatles")),
        Some(Arc::clone(&song)),
        true,
    );
    let _responder = bus.subscribe(
        move |message: &mut QueuePlaybackStateRequestMessage<MediaViewModel>| {
            screenbox_core::messaging::RequestMessage::set_response(message, state.clone());
        },
    );

    let subscription = album::bind_playback(&bus, &album);

    assert!(album.is_queue_active());
    assert!(album.is_playing());
    drop(subscription);
}

#[test]
fn artist_bind_playback_syncs_the_initial_state() {
    let bus = MessageBus::new();
    let artist = Arc::new(ArtistViewModel::new("The Beatles"));
    let song = media("Come Together");
    let state = QueuePlaybackState::new(
        session_id(),
        Some(QueueOrigin::artist(artist.artist_key(), artist.name())),
        Some(song),
        true,
    );
    let _responder = bus.subscribe(
        move |message: &mut QueuePlaybackStateRequestMessage<MediaViewModel>| {
            screenbox_core::messaging::RequestMessage::set_response(message, state.clone());
        },
    );

    let subscription = artist::bind_playback(&bus, &artist);

    assert!(artist.is_queue_active());
    drop(subscription);
}
