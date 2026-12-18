//! Ports of `Screenbox.Core.Tests/Playback/PlayQueueBufferManagerTests.cs`, the `GetMediaBufferIndices` case from
//! `QueueServiceTests`, and `VlcDialogHandlerTests.cs`.
//!
//! The buffer tests key everything by slot identity, so each test builds its own `MediaSlot<TestMedia>` handles
//! and compares the resulting `Arc`s with `Arc::ptr_eq` rather than by value, exactly as the C# test uses
//! `IsSameReferenceAs` / `IsNotSameReferenceAs`. The dialog tests drive the pure half of `VlcDialogHandler`
//! through a real [`MessageBus`] and script the wait outcome that upstream expresses as a `Task`.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use screenbox_core::enums::{MediaPlaybackAutoRepeatMode, NotificationKind, NotificationLevel};
use screenbox_core::helpers::CancellationToken;
use screenbox_core::media_source::{MediaSource, UriMediaSource};
use screenbox_core::messages::{
    LoginDialogRequestMessage, LoginDialogResult, NotificationMessage, QuestionDialogRequestMessage,
    QuestionDialogResult,
};
use screenbox_core::messaging::{AsyncRequestMessage, MessageBus};
use screenbox_core::models::{MediaSlot, QueueSession};
use screenbox_core::playback::{
    DialogReply, LoginPrompt, PlayQueueBufferManager, PlaybackItem, QuestionPrompt, handle_error,
    handle_login_async, handle_question_async, media_buffer_indices,
};
use screenbox_core::testing::{TestMedia, TestMediaPlayer, TestPlayerService};

type Slot = MediaSlot<TestMedia>;

fn media(name: &str) -> Arc<TestMedia> {
    let source = UriMediaSource::new(format!("https://example.com/{name}.mp3")).expect("valid URI");
    Arc::new(TestMedia::new(Arc::new(source) as Arc<dyn MediaSource>))
}

fn slot(media: &Arc<TestMedia>) -> Arc<Slot> {
    Arc::new(MediaSlot::new(Arc::clone(media), None))
}

fn slot_named(name: &str) -> Arc<Slot> {
    slot(&media(name))
}

fn manager(service: &TestPlayerService) -> PlayQueueBufferManager<Slot> {
    PlayQueueBufferManager::new(Rc::new(service.clone()), None)
}

fn same(left: &Arc<Slot>, right: &Arc<Slot>) -> bool {
    Arc::ptr_eq(left, right)
}

// ---------------------------------------------------------------------------
// PlayQueueBufferManagerTests (7)
// ---------------------------------------------------------------------------

#[test]
fn get_or_create_playback_item_caches_and_returns_the_same_item() {
    // GetOrCreatePlaybackItem_CachesAndReturnsSameItem
    let service = TestPlayerService::creating_test_items();
    let mut buffer = manager(&service);
    let player = TestMediaPlayer::new();
    let queue_item = slot_named("test1");

    let item1 = buffer
        .get_or_create_playback_item(Some(&player), &queue_item)
        .expect("item");
    let item2 = buffer
        .get_or_create_playback_item(Some(&player), &queue_item)
        .expect("item");

    assert!(Arc::ptr_eq(&item1, &item2));
    assert_eq!(service.create_count(), 1);
}

#[test]
fn get_or_create_playback_item_buffers_duplicate_media_slots_independently() {
    // GetOrCreatePlaybackItem_DuplicateMediaInDifferentQueueSlots_BuffersIndependently
    let service = TestPlayerService::creating_test_items();
    let mut buffer = manager(&service);
    let player = TestMediaPlayer::new();
    let shared_media = media("shared");
    let slot1 = slot(&shared_media);
    let slot2 = slot(&shared_media);

    let playback1 = buffer
        .get_or_create_playback_item(Some(&player), &slot1)
        .expect("item");
    let playback2 = buffer
        .get_or_create_playback_item(Some(&player), &slot2)
        .expect("item");

    assert!(!Arc::ptr_eq(&playback1, &playback2));
    assert_eq!(service.create_count(), 2);
}

#[test]
fn clean_playback_item_disposes_and_removes_the_item() {
    // CleanPlaybackItem_DisposesAndRemovesItem
    let service = TestPlayerService::creating_test_items();
    let mut buffer = manager(&service);
    let player = TestMediaPlayer::new();
    let queue_item = slot_named("test1");

    let item1 = buffer
        .get_or_create_playback_item(Some(&player), &queue_item)
        .expect("item");
    assert!(!item1.is_disposed());

    buffer.clean_playback_item(&queue_item);
    assert!(item1.is_disposed());

    let item2 = buffer
        .get_or_create_playback_item(Some(&player), &queue_item)
        .expect("item");
    assert!(!Arc::ptr_eq(&item2, &item1));
    assert_eq!(service.create_count(), 2);
}

#[test]
fn clean_playback_items_evicts_matching_media_slots_except_the_excluded_one() {
    // CleanPlaybackItems_EvictsMatchingMediaSlotsExceptExcluded
    let service = TestPlayerService::creating_test_items();
    let mut buffer = manager(&service);
    let player = TestMediaPlayer::new();
    let shared_media = media("shared");
    let other_media = media("other");
    let active_slot = slot(&shared_media);
    let queued_duplicate_slot = slot(&shared_media);
    let other_slot = slot(&other_media);

    let active_playback = buffer
        .get_or_create_playback_item(Some(&player), &active_slot)
        .expect("item");
    let duplicate_playback = buffer
        .get_or_create_playback_item(Some(&player), &queued_duplicate_slot)
        .expect("item");
    let other_playback = buffer
        .get_or_create_playback_item(Some(&player), &other_slot)
        .expect("item");

    buffer.clean_playback_items(&shared_media, Some(&active_slot));

    assert!(!active_playback.is_disposed());
    assert!(duplicate_playback.is_disposed());
    assert!(!other_playback.is_disposed());
    assert!(buffer.try_get_playback_item(&active_slot).is_some());
    assert!(buffer.try_get_playback_item(&queued_duplicate_slot).is_none());
    assert!(buffer.try_get_playback_item(&other_slot).is_some());
}

#[test]
fn clear_disposes_all_cached_items() {
    // Clear_DisposesAllCachedItems
    let service = TestPlayerService::creating_test_items();
    let mut buffer = manager(&service);
    let player = TestMediaPlayer::new();
    let slot1 = slot_named("test1");
    let slot2 = slot_named("test2");

    let item1 = buffer
        .get_or_create_playback_item(Some(&player), &slot1)
        .expect("item");
    let item2 = buffer
        .get_or_create_playback_item(Some(&player), &slot2)
        .expect("item");

    buffer.clear();

    assert!(item1.is_disposed());
    assert!(item2.is_disposed());
    assert!(buffer.buffered_items().is_empty());
}

#[test]
fn update_buffer_evicts_out_of_window_items_and_exposes_buffered_items() {
    // UpdateBuffer_EvictsOutOfWindowItemsAndExposesBufferedItems
    let service = TestPlayerService::creating_test_items();
    let mut buffer = manager(&service);
    let player = TestMediaPlayer::new();

    let items: Vec<Arc<Slot>> = (0..5).map(|index| slot_named(&format!("song{index}"))).collect();
    let session = QueueSession::with_current_index(0, items.clone(), None);

    // At index 0 the window is [0, 1, 2].
    buffer.update_buffer(Some(&player), &session, MediaPlaybackAutoRepeatMode::None);
    let item0 = buffer
        .get_or_create_playback_item(Some(&player), &items[0])
        .expect("item");
    let item1 = buffer
        .get_or_create_playback_item(Some(&player), &items[1])
        .expect("item");
    assert!(!item0.is_disposed());
    assert!(!item1.is_disposed());
    assert_eq!(buffer.buffered_items().len(), 3);
    assert!(same(&buffer.buffered_items()[0], &items[0]));
    assert!(same(&buffer.buffered_items()[1], &items[1]));
    assert!(same(&buffer.buffered_items()[2], &items[2]));

    // Slide to index 4: window [2, 3, 4]; items 0 and 1 slid out.
    let mut session = session;
    session.set_current_index(4);
    buffer.update_buffer(Some(&player), &session, MediaPlaybackAutoRepeatMode::None);

    assert!(item0.is_disposed());
    assert!(item1.is_disposed());
    assert_eq!(buffer.buffered_items().len(), 3);
    assert!(same(&buffer.buffered_items()[0], &items[2]));
    assert!(same(&buffer.buffered_items()[1], &items[3]));
    assert!(same(&buffer.buffered_items()[2], &items[4]));
    // The newly exposed slot 4 was pre-created by the update.
    assert!(buffer.try_get_playback_item(&items[4]).is_some());
}

#[test]
fn try_get_playback_item_returns_buffered_items_without_creating_new_ones() {
    // TryGetPlaybackItem_WhenBuffered_ReturnsTrueAndItemWithoutCreatingNew
    let service = TestPlayerService::creating_test_items();
    let mut buffer = manager(&service);
    let player = TestMediaPlayer::new();
    let shared_media = media("test1");
    let queue_item = slot(&shared_media);

    assert!(buffer.try_get_playback_item(&queue_item).is_none());
    assert!(buffer.try_get_playback_item_by_media(&shared_media).is_none());
    assert_eq!(service.create_count(), 0);

    let created = buffer
        .get_or_create_playback_item(Some(&player), &queue_item)
        .expect("item");

    let buffered_slot = buffer.try_get_playback_item(&queue_item).expect("buffered");
    assert!(Arc::ptr_eq(&buffered_slot, &created));
    let buffered_media = buffer
        .try_get_playback_item_by_media(&shared_media)
        .expect("buffered");
    assert!(Arc::ptr_eq(&buffered_media, &created));
    assert_eq!(service.create_count(), 1);
}

// ---------------------------------------------------------------------------
// Failure path and lifecycle (port additions)
// ---------------------------------------------------------------------------

#[test]
fn a_failed_creation_broadcasts_the_upstream_notification_and_caches_nothing() {
    let bus = Rc::new(MessageBus::new());
    let seen = Rc::new(RefCell::new(Vec::new()));
    let log = Rc::clone(&seen);
    let _subscription = bus.subscribe(move |message: &mut NotificationMessage| {
        log.borrow_mut().push(message.clone());
    });

    let service = TestPlayerService::with_factory(|_player, _source, _options| {
        Err(screenbox_core::playback::PlaybackItemError::Engine(
            "cannot open".to_string(),
        ))
    });
    let mut buffer = PlayQueueBufferManager::new(Rc::new(service.clone()), Some(bus.sender()));
    let player = TestMediaPlayer::new();
    let queue_item = slot_named("broken");

    assert!(
        buffer
            .get_or_create_playback_item(Some(&player), &queue_item)
            .is_none()
    );

    let messages = seen.borrow();
    assert_eq!(messages.len(), 1);
    let message = &messages[0];
    assert_eq!(message.level, NotificationLevel::Error);
    assert_eq!(message.kind, NotificationKind::MediaLoadFailed);
    assert_eq!(message.title, None, "the upstream message carries no title");
    assert_eq!(
        message.message.as_deref(),
        Some("https://example.com/broken.mp3\ncannot open")
    );
    drop(messages);

    // A failed slot is not cached, so the next attempt asks the service again.
    assert!(buffer.try_get_playback_item(&queue_item).is_none());
    assert!(
        buffer
            .get_or_create_playback_item(Some(&player), &queue_item)
            .is_none()
    );
    assert_eq!(service.create_count(), 2);
}

#[test]
fn a_none_player_creates_nothing_and_update_without_a_player_only_moves_the_window() {
    let service = TestPlayerService::creating_test_items();
    let mut buffer = manager(&service);
    let items: Vec<Arc<Slot>> = (0..4).map(|index| slot_named(&format!("song{index}"))).collect();
    let session = QueueSession::with_current_index(1, items.clone(), None);

    assert!(buffer.get_or_create_playback_item(None, &items[0]).is_none());
    assert_eq!(service.create_count(), 0);

    // Index 1 of a four-item queue: start 0, end 3, so the window is the whole queue.
    buffer.update_buffer(None, &session, MediaPlaybackAutoRepeatMode::None);
    assert_eq!(service.create_count(), 0);
    assert_eq!(buffer.buffered_items().len(), 4);
    for (index, item) in items.iter().enumerate() {
        assert!(same(&buffer.buffered_items()[index], item));
    }
}

#[test]
fn a_disposed_manager_is_inert_and_disposes_its_items() {
    let service = TestPlayerService::creating_test_items();
    let mut buffer = manager(&service);
    let player = TestMediaPlayer::new();
    let items: Vec<Arc<Slot>> = (0..3).map(|index| slot_named(&format!("song{index}"))).collect();
    let session = QueueSession::with_current_index(1, items.clone(), None);

    buffer.update_buffer(Some(&player), &session, MediaPlaybackAutoRepeatMode::None);
    let item = buffer.try_get_playback_item(&items[1]).expect("buffered");
    assert_eq!(service.create_count(), 3);

    buffer.dispose();
    assert!(buffer.is_disposed());
    assert!(item.is_disposed());
    assert!(buffer.buffered_items().is_empty());

    buffer.update_buffer(Some(&player), &session, MediaPlaybackAutoRepeatMode::None);
    assert!(buffer.try_get_playback_item(&items[0]).is_none());
    assert!(buffer.try_get_playback_item_by_media(&media("song0")).is_none());
    assert!(
        buffer
            .get_or_create_playback_item(Some(&player), &items[0])
            .is_none()
    );
    assert_eq!(service.create_count(), 3, "a disposed manager creates nothing");

    buffer.dispose();
    buffer.clear();
    assert!(buffer.is_disposed(), "dispose and clear are idempotent");
}

#[test]
fn dropping_the_manager_disposes_the_buffered_items() {
    let service = TestPlayerService::creating_test_items();
    let player = TestMediaPlayer::new();
    let items: Vec<Arc<Slot>> = (0..3).map(|index| slot_named(&format!("song{index}"))).collect();
    let session = QueueSession::with_current_index(1, items.clone(), None);

    let item: Arc<dyn PlaybackItem> = {
        let mut buffer = manager(&service);
        buffer.update_buffer(Some(&player), &session, MediaPlaybackAutoRepeatMode::None);
        buffer.try_get_playback_item(&items[1]).expect("buffered")
    };
    assert!(item.is_disposed(), "Drop delegates to dispose");
}

// ---------------------------------------------------------------------------
// GetMediaBufferIndices (QueueServiceTests) + repeat-List wrap cases
// ---------------------------------------------------------------------------

#[test]
fn get_media_buffer_indices_returns_the_expected_range_around_the_current_index() {
    // QueueServiceTests.GetMediaBufferIndices_ReturnsExpectedRangeAroundCurrent
    assert_eq!(
        media_buffer_indices(3, 10, MediaPlaybackAutoRepeatMode::None),
        [1, 2, 3, 4, 5]
    );
    assert!(media_buffer_indices(-1, 10, MediaPlaybackAutoRepeatMode::None).is_empty());
    assert!(media_buffer_indices(0, 0, MediaPlaybackAutoRepeatMode::None).is_empty());
}

#[test]
fn get_media_buffer_indices_wraps_only_for_list_repeat_mode() {
    assert_eq!(
        media_buffer_indices(0, 10, MediaPlaybackAutoRepeatMode::List),
        [0, 1, 2, 9]
    );
    assert_eq!(
        media_buffer_indices(9, 10, MediaPlaybackAutoRepeatMode::List),
        [0, 7, 8, 9]
    );
    assert_eq!(
        media_buffer_indices(0, 10, MediaPlaybackAutoRepeatMode::Track),
        [0, 1, 2]
    );
    assert_eq!(
        media_buffer_indices(9, 10, MediaPlaybackAutoRepeatMode::Track),
        [7, 8, 9]
    );
}

// ---------------------------------------------------------------------------
// VlcDialogHandlerTests (6)
// ---------------------------------------------------------------------------

#[test]
fn handle_error_sends_an_error_notification_message() {
    // HandleError_SendsErrorNotificationMessage
    let bus = MessageBus::new();
    let received = Rc::new(RefCell::new(None));
    let log = Rc::clone(&received);
    let _subscription = bus.subscribe(move |message: &mut NotificationMessage| {
        *log.borrow_mut() = Some(message.clone());
    });

    handle_error(&bus, Some("Playback error"), Some("Unable to open stream"));

    let received = received.borrow();
    let received = received.as_ref().expect("a notification");
    assert_eq!(received.level, NotificationLevel::Error);
    assert_eq!(received.title.as_deref(), Some("Playback error"));
    assert_eq!(received.message.as_deref(), Some("Unable to open stream"));
}

#[test]
fn handle_login_async_posts_credentials_when_a_recipient_replies() {
    // HandleLoginAsync_PostsCredentials_WhenRecipientRepliesWithCredentials
    let bus = MessageBus::new();
    let _subscription = bus.subscribe(|message: &mut LoginDialogRequestMessage| {
        message.reply(Some(LoginDialogResult::new(Some("alice".into()), "secret", true)));
    });

    let posted = Rc::new(RefCell::new(None));
    let dismissed = Rc::new(RefCell::new(false));
    let posted_in = Rc::clone(&posted);
    let dismissed_in = Rc::clone(&dismissed);

    handle_login_async(
        &bus,
        LoginPrompt {
            title: Some("Login"),
            text: Some("Enter credentials"),
            default_username: Some("defaultUser"),
            ask_store_credential: true,
        },
        move |username, password, store| {
            *posted_in.borrow_mut() = Some((username, password, store));
        },
        move || *dismissed_in.borrow_mut() = true,
        &CancellationToken::new(),
        |handle| DialogReply::Answered(handle.try_take().expect("the reply is in the slot")),
    );

    assert_eq!(
        *posted.borrow(),
        Some((Some("alice".to_string()), "secret".to_string(), true))
    );
    assert!(!*dismissed.borrow());
}

#[test]
fn handle_login_async_dismisses_the_dialog_when_no_recipient_is_registered() {
    // HandleLoginAsync_DismissesDialog_WhenNoRecipientRegistered
    let bus = MessageBus::new();
    let posted = Rc::new(RefCell::new(false));
    let dismissed = Rc::new(RefCell::new(false));
    let posted_in = Rc::clone(&posted);
    let dismissed_in = Rc::clone(&dismissed);

    handle_login_async(
        &bus,
        LoginPrompt {
            title: Some("Login"),
            text: Some("Enter credentials"),
            ..LoginPrompt::new()
        },
        move |_, _, _| *posted_in.borrow_mut() = true,
        move || *dismissed_in.borrow_mut() = true,
        &CancellationToken::new(),
        |_| panic!("no recipient claimed the request, so nothing is waited on"),
    );

    assert!(!*posted.borrow());
    assert!(*dismissed.borrow());
}

#[test]
fn handle_login_async_dismisses_the_dialog_when_the_recipient_fails() {
    // HandleLoginAsync_DismissesDialog_WhenRecipientThrows
    let bus = MessageBus::new();
    // A recipient claims the request but never stores an answer; the wait reports the failure, which is what
    // upstream's `Task.FromException<LoginDialogResult?>` surfaces from `await request.Response`.
    let _subscription = bus.subscribe(|message: &mut LoginDialogRequestMessage| {
        message.claim();
    });

    let posted = Rc::new(RefCell::new(false));
    let dismissed = Rc::new(RefCell::new(false));
    let posted_in = Rc::clone(&posted);
    let dismissed_in = Rc::clone(&dismissed);

    handle_login_async(
        &bus,
        LoginPrompt {
            title: Some("Login"),
            text: Some("Enter credentials"),
            ..LoginPrompt::new()
        },
        move |_, _, _| *posted_in.borrow_mut() = true,
        move || *dismissed_in.borrow_mut() = true,
        &CancellationToken::new(),
        |_handle| DialogReply::Failed,
    );

    assert!(!*posted.borrow());
    assert!(
        *dismissed.borrow(),
        "a failed wait dismisses while the token is live"
    );
}

#[test]
fn handle_question_async_posts_primary_and_secondary_actions() {
    // HandleQuestionAsync_PostsPrimaryAndSecondaryActions
    let bus = MessageBus::new();
    let next_result = Rc::new(RefCell::new(QuestionDialogResult::Primary));
    let reply_result = Rc::clone(&next_result);
    let _subscription = bus.subscribe(move |message: &mut QuestionDialogRequestMessage| {
        message.reply(*reply_result.borrow());
    });

    let posted = Rc::new(RefCell::new(None));
    let dismissed = Rc::new(RefCell::new(false));
    let posted_in = Rc::clone(&posted);
    let dismissed_in = Rc::clone(&dismissed);
    handle_question_async(
        &bus,
        QuestionPrompt {
            title: Some("Question"),
            text: Some("Fix index?"),
            cancel_text: Some("Cancel"),
            primary_action_text: Some("Fix"),
            secondary_action_text: Some("Play as is"),
        },
        move |action| *posted_in.borrow_mut() = Some(action),
        move || *dismissed_in.borrow_mut() = true,
        &CancellationToken::new(),
        |handle| DialogReply::Answered(handle.try_take().expect("the reply is in the slot")),
    );

    assert_eq!(*posted.borrow(), Some(1));
    assert!(!*dismissed.borrow());

    // The secondary result takes the other branch; a fresh bus recipient replies with it.
    let bus = MessageBus::new();
    let _subscription = bus.subscribe(|message: &mut QuestionDialogRequestMessage| {
        message.reply(QuestionDialogResult::Secondary);
    });
    let posted = Rc::new(RefCell::new(None));
    let dismissed = Rc::new(RefCell::new(false));
    let posted_in = Rc::clone(&posted);
    let dismissed_in = Rc::clone(&dismissed);
    handle_question_async(
        &bus,
        QuestionPrompt {
            title: Some("Question"),
            text: Some("Fix index?"),
            cancel_text: Some("Cancel"),
            primary_action_text: Some("Fix"),
            secondary_action_text: Some("Play as is"),
        },
        move |action| *posted_in.borrow_mut() = Some(action),
        move || *dismissed_in.borrow_mut() = true,
        &CancellationToken::new(),
        |handle| DialogReply::Answered(handle.try_take().expect("the reply is in the slot")),
    );
    assert_eq!(*posted.borrow(), Some(2));
    assert!(!*dismissed.borrow());
}

#[test]
fn handle_question_async_does_not_dismiss_when_cancelled() {
    // HandleQuestionAsync_DoesNotDismiss_WhenCancelled
    let bus = MessageBus::new();
    let token = CancellationToken::new();
    let _subscription = bus.subscribe({
        let token = token.clone();
        move |message: &mut QuestionDialogRequestMessage| {
            token.cancel();
            message.reply(QuestionDialogResult::None);
        }
    });

    let posted = Rc::new(RefCell::new(false));
    let dismissed = Rc::new(RefCell::new(false));
    let posted_in = Rc::clone(&posted);
    let dismissed_in = Rc::clone(&dismissed);

    handle_question_async(
        &bus,
        QuestionPrompt {
            title: Some("Question"),
            text: Some("Fix index?"),
            cancel_text: Some("Cancel"),
            primary_action_text: Some("Fix"),
            secondary_action_text: None,
        },
        move |_| *posted_in.borrow_mut() = true,
        move || *dismissed_in.borrow_mut() = true,
        &token,
        |_handle| DialogReply::Cancelled,
    );

    assert!(!*posted.borrow());
    assert!(!*dismissed.borrow());
}
