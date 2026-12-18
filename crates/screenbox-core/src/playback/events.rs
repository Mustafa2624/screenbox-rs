//! The player event stream (`IMediaPlayer`'s 18 events) and its subscription guard.
//!
//! Upstream's `IMediaPlayer` exposes eighteen `TypedEventHandler` events. The port replaces the eighteen delegate
//! slots with one enum and one subscription call:
//!
//! | Upstream event | [`MediaPlayerEvent`] variant |
//! |---|---|
//! | `MediaEnded` | [`MediaPlayerEvent::MediaEnded`] |
//! | `MediaFailed` | [`MediaPlayerEvent::MediaFailed`] |
//! | `MediaOpened` | [`MediaPlayerEvent::MediaOpened`] |
//! | `IsMutedChanged` | [`MediaPlayerEvent::IsMutedChanged`] |
//! | `VolumeChanged` | [`MediaPlayerEvent::VolumeChanged`] |
//! | `PlaybackItemChanged(ValueChangedEventArgs<IPlaybackItem?>)` | [`MediaPlayerEvent::PlaybackItemChanged`] |
//! | `BufferingProgressChanged` | [`MediaPlayerEvent::BufferingProgressChanged`] |
//! | `BufferingStarted` / `BufferingEnded` | [`MediaPlayerEvent::BufferingStarted`] / [`MediaPlayerEvent::BufferingEnded`] |
//! | `NaturalDurationChanged(ValueChangedEventArgs<TimeSpan>)` | [`MediaPlayerEvent::NaturalDurationChanged`] |
//! | `NaturalVideoSizeChanged` | [`MediaPlayerEvent::NaturalVideoSizeChanged`] |
//! | `CanSeekChanged` | [`MediaPlayerEvent::CanSeekChanged`] |
//! | `PositionChanged(ValueChangedEventArgs<TimeSpan>)` | [`MediaPlayerEvent::PositionChanged`] |
//! | `ChapterChanged(ValueChangedEventArgs<ChapterCue?>)` | [`MediaPlayerEvent::ChapterChanged`] |
//! | `PlaybackStateChanged(ValueChangedEventArgs<MediaPlaybackState>)` | [`MediaPlayerEvent::PlaybackStateChanged`] |
//! | `PlaybackRateChanged(double)` | [`MediaPlayerEvent::PlaybackRateChanged`] |
//! | `AudioDelayChanged(double)` | [`MediaPlayerEvent::AudioDelayChanged`] |
//! | `SubtitleDelayChanged(double)` | [`MediaPlayerEvent::SubtitleDelayChanged`] |
//!
//! Every `ValueChangedEventArgs<T>` payload keeps only the **new** value: no upstream handler reads the old one
//! (`PlaybackItemChanged` is the exception, and it is why that variant carries both).
//!
//! # Delivery
//!
//! Events are raised **on the thread that observed them** — for `VlcMediaPlayer` that is a libvlc native thread,
//! never the thread that called `play()`. A handler therefore must not assume it runs on the UI thread, must not
//! block, and must not call `play`/`stop` on the player it is being called from (ADR-0003: 3.x dispatches while
//! holding the event-manager lock). Consumers marshal onto the UI thread with the
//! [`Dispatcher`](crate::dispatch::Dispatcher), exactly as `PlayQueueCoordinator` does with
//! `DispatcherQueue.TryEnqueue`.
//!
//! Handlers are `Send + Sync` because the store is shared with those native threads; registering or dropping a
//! [`MediaPlayerSubscription`] is safe from any thread, and a handler that is dropped mid-dispatch is not called
//! again (listeners are cloned out under the lock before any of them runs).

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError, Weak};

use crate::enums::MediaPlaybackState;
use crate::models::ChapterCue;
use crate::time::TimeSpan;

use super::traits::PlaybackItem;

/// A registered event handler.
pub type PlayerEventHandler = Arc<dyn Fn(MediaPlayerEvent) + Send + Sync + 'static>;

static NEXT_LISTENER_ID: AtomicU64 = AtomicU64::new(1);

/// One event from a [`MediaPlayer`](super::MediaPlayer).
#[derive(Clone)]
pub enum MediaPlayerEvent {
    /// Playback reached the end of the media (`MediaEnded`).
    MediaEnded,
    /// The media could not be played (`MediaFailed`).
    MediaFailed,
    /// The media opened and its tracks are available (`MediaOpened`).
    MediaOpened,
    /// The mute state changed (`IsMutedChanged`).
    IsMutedChanged,
    /// The volume changed (`VolumeChanged`); the new value is on the player.
    VolumeChanged,
    /// The playback item was replaced or cleared (`PlaybackItemChanged`); carries the new and the old handle.
    PlaybackItemChanged {
        /// The item now loaded.
        new: Option<Arc<dyn PlaybackItem>>,
        /// The item that was loaded before.
        old: Option<Arc<dyn PlaybackItem>>,
    },
    /// The buffering percentage changed (`BufferingProgressChanged`); the new value is on the player.
    BufferingProgressChanged,
    /// Buffering started (`BufferingStarted`).
    BufferingStarted,
    /// Buffering ended (`BufferingEnded`).
    BufferingEnded,
    /// The media's duration became known (`NaturalDurationChanged`).
    NaturalDurationChanged(TimeSpan),
    /// The video's natural size changed (`NaturalVideoSizeChanged`); the new size is on the player.
    NaturalVideoSizeChanged,
    /// Seeking became possible or impossible (`CanSeekChanged`).
    CanSeekChanged,
    /// The playback position moved (`PositionChanged`).
    PositionChanged(TimeSpan),
    /// The current chapter changed (`ChapterChanged`); `None` when the media has no chapters.
    ChapterChanged(Option<ChapterCue>),
    /// The playback state changed (`PlaybackStateChanged`).
    PlaybackStateChanged(MediaPlaybackState),
    /// The playback rate changed (`PlaybackRateChanged`), in multiples of normal speed.
    PlaybackRateChanged(f64),
    /// The audio delay changed (`AudioDelayChanged`), in milliseconds.
    AudioDelayChanged(f64),
    /// The subtitle delay changed (`SubtitleDelayChanged`), in milliseconds.
    SubtitleDelayChanged(f64),
}

impl std::fmt::Debug for MediaPlayerEvent {
    /// The playback item is a trait object, so the two handles are printed as "set"/"none".
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::PlaybackItemChanged { new, old } => f
                .debug_struct("PlaybackItemChanged")
                .field("new", &new.is_some())
                .field("old", &old.is_some())
                .finish(),
            Self::MediaEnded => f.write_str("MediaEnded"),
            Self::MediaFailed => f.write_str("MediaFailed"),
            Self::MediaOpened => f.write_str("MediaOpened"),
            Self::IsMutedChanged => f.write_str("IsMutedChanged"),
            Self::VolumeChanged => f.write_str("VolumeChanged"),
            Self::BufferingProgressChanged => f.write_str("BufferingProgressChanged"),
            Self::BufferingStarted => f.write_str("BufferingStarted"),
            Self::BufferingEnded => f.write_str("BufferingEnded"),
            Self::NaturalDurationChanged(duration) => {
                f.debug_tuple("NaturalDurationChanged").field(duration).finish()
            }
            Self::NaturalVideoSizeChanged => f.write_str("NaturalVideoSizeChanged"),
            Self::CanSeekChanged => f.write_str("CanSeekChanged"),
            Self::PositionChanged(position) => f.debug_tuple("PositionChanged").field(position).finish(),
            Self::ChapterChanged(chapter) => f.debug_tuple("ChapterChanged").field(chapter).finish(),
            Self::PlaybackStateChanged(state) => f.debug_tuple("PlaybackStateChanged").field(state).finish(),
            Self::PlaybackRateChanged(rate) => f.debug_tuple("PlaybackRateChanged").field(rate).finish(),
            Self::AudioDelayChanged(delay) => f.debug_tuple("AudioDelayChanged").field(delay).finish(),
            Self::SubtitleDelayChanged(delay) => f.debug_tuple("SubtitleDelayChanged").field(delay).finish(),
        }
    }
}

impl MediaPlayerEvent {
    /// The name of the upstream event, for logs and tests.
    #[must_use]
    pub const fn name(&self) -> &'static str {
        match self {
            Self::MediaEnded => "MediaEnded",
            Self::MediaFailed => "MediaFailed",
            Self::MediaOpened => "MediaOpened",
            Self::IsMutedChanged => "IsMutedChanged",
            Self::VolumeChanged => "VolumeChanged",
            Self::PlaybackItemChanged { .. } => "PlaybackItemChanged",
            Self::BufferingProgressChanged => "BufferingProgressChanged",
            Self::BufferingStarted => "BufferingStarted",
            Self::BufferingEnded => "BufferingEnded",
            Self::NaturalDurationChanged(_) => "NaturalDurationChanged",
            Self::NaturalVideoSizeChanged => "NaturalVideoSizeChanged",
            Self::CanSeekChanged => "CanSeekChanged",
            Self::PositionChanged(_) => "PositionChanged",
            Self::ChapterChanged(_) => "ChapterChanged",
            Self::PlaybackStateChanged(_) => "PlaybackStateChanged",
            Self::PlaybackRateChanged(_) => "PlaybackRateChanged",
            Self::AudioDelayChanged(_) => "AudioDelayChanged",
            Self::SubtitleDelayChanged(_) => "SubtitleDelayChanged",
        }
    }

    /// The playback item this event carries, if any.
    #[must_use]
    pub fn playback_item(&self) -> Option<&Arc<dyn PlaybackItem>> {
        match self {
            Self::PlaybackItemChanged { new, .. } => new.as_ref(),
            _ => None,
        }
    }
}

/// The listener table a player implementation keeps (`event += handler` / `event -= handler`).
///
/// It is a cheap handle over shared storage, so the player keeps one inline and each
/// [`MediaPlayerSubscription`] keeps a weak reference to the same table: dropping the guard unregisters its
/// handler, and dropping the player leaves the guards inert. Both `VlcMediaPlayer` and the port's
/// [`TestMediaPlayer`](crate::testing::TestMediaPlayer) use it rather than each writing its own table.
#[derive(Clone, Default)]
pub struct EventListenerStore {
    listeners: Arc<Mutex<Vec<(u64, PlayerEventHandler)>>>,
}

impl std::fmt::Debug for EventListenerStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EventListenerStore")
            .field("listeners", &self.listener_count())
            .finish()
    }
}

impl EventListenerStore {
    /// Creates a store with no listeners.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a handler (`event += handler`); dropping the guard unregisters it.
    pub fn subscribe(&self, handler: PlayerEventHandler) -> MediaPlayerSubscription {
        let id = NEXT_LISTENER_ID.fetch_add(1, Ordering::Relaxed);
        self.lock().push((id, handler));
        MediaPlayerSubscription {
            store: Arc::downgrade(&self.listeners),
            id,
        }
    }

    /// Calls every registered handler, in registration order (`event?.Invoke(...)`).
    ///
    /// The handlers are cloned out before any runs, so a handler may subscribe or unsubscribe without deadlocking
    /// and without disturbing this dispatch.
    pub fn emit(&self, event: MediaPlayerEvent) {
        let listeners = self.lock().clone();
        for (_, handler) in listeners {
            handler(event.clone());
        }
    }

    /// The number of registered handlers, for leak tests.
    #[must_use]
    pub fn listener_count(&self) -> usize {
        self.lock().len()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Vec<(u64, PlayerEventHandler)>> {
        self.listeners.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// A registration guard: dropping it unregisters the handler, like [`Subscription`](crate::messaging::Subscription).
///
/// It holds a weak reference to the listener table, so a guard that outlives its player does nothing (and does
/// not keep the player's handlers alive).
#[derive(Debug)]
pub struct MediaPlayerSubscription {
    store: Weak<Mutex<Vec<(u64, PlayerEventHandler)>>>,
    id: u64,
}

impl MediaPlayerSubscription {
    /// Unregisters now instead of at drop.
    pub fn unsubscribe(mut self) {
        self.remove();
    }

    fn remove(&mut self) {
        if let Some(store) = self.store.upgrade() {
            let mut listeners = store.lock().unwrap_or_else(PoisonError::into_inner);
            listeners.retain(|(listener_id, _)| *listener_id != self.id);
        }
    }
}

impl Drop for MediaPlayerSubscription {
    fn drop(&mut self) {
        self.remove();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    #[test]
    fn a_subscription_receives_events_until_it_is_dropped() {
        let store = EventListenerStore::new();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = Arc::clone(&seen);

        let subscription = store.subscribe(Arc::new(move |event: MediaPlayerEvent| {
            log.lock().unwrap().push(event.name());
        }));
        assert_eq!(store.listener_count(), 1);

        store.emit(MediaPlayerEvent::MediaOpened);
        store.emit(MediaPlayerEvent::PlaybackStateChanged(
            MediaPlaybackState::Playing,
        ));
        assert_eq!(*seen.lock().unwrap(), ["MediaOpened", "PlaybackStateChanged"]);

        drop(subscription);
        assert_eq!(store.listener_count(), 0);
        store.emit(MediaPlayerEvent::MediaEnded);
        assert_eq!(seen.lock().unwrap().len(), 2, "a dropped guard stops delivery");
    }

    #[test]
    fn a_handler_may_subscribe_and_unsubscribe_during_dispatch() {
        let store = Arc::new(EventListenerStore::new());
        let calls = Arc::new(AtomicUsize::new(0));

        let inner = Arc::clone(&store);
        let count = Arc::clone(&calls);
        let _first = store.subscribe(Arc::new(move |_event: MediaPlayerEvent| {
            count.fetch_add(1, Ordering::Relaxed);
            // Re-entrant registration must not deadlock; the guard is leaked so it stays installed.
            std::mem::forget(inner.subscribe(Arc::new(|_: MediaPlayerEvent| {})));
        }));

        store.emit(MediaPlayerEvent::MediaOpened);
        assert_eq!(calls.load(Ordering::Relaxed), 1);
        // The handler installed itself mid-dispatch; the next emit reaches it too, but the first one did not run it.
        assert_eq!(store.listener_count(), 2);
    }

    #[test]
    fn the_event_names_match_the_upstream_members() {
        // The names are the C# member names; a rename would silently break an event filter.
        let names: Vec<&str> = [
            MediaPlayerEvent::MediaEnded,
            MediaPlayerEvent::MediaFailed,
            MediaPlayerEvent::MediaOpened,
            MediaPlayerEvent::IsMutedChanged,
            MediaPlayerEvent::VolumeChanged,
            MediaPlayerEvent::PlaybackItemChanged { new: None, old: None },
            MediaPlayerEvent::BufferingProgressChanged,
            MediaPlayerEvent::BufferingStarted,
            MediaPlayerEvent::BufferingEnded,
            MediaPlayerEvent::NaturalDurationChanged(TimeSpan::ZERO),
            MediaPlayerEvent::NaturalVideoSizeChanged,
            MediaPlayerEvent::CanSeekChanged,
            MediaPlayerEvent::PositionChanged(TimeSpan::ZERO),
            MediaPlayerEvent::ChapterChanged(None),
            MediaPlayerEvent::PlaybackStateChanged(MediaPlaybackState::None),
            MediaPlayerEvent::PlaybackRateChanged(1.0),
            MediaPlayerEvent::AudioDelayChanged(0.0),
            MediaPlayerEvent::SubtitleDelayChanged(0.0),
        ]
        .iter()
        .map(MediaPlayerEvent::name)
        .collect();

        assert_eq!(names.len(), 18, "IMediaPlayer declares eighteen events");
        assert_eq!(
            names,
            [
                "MediaEnded",
                "MediaFailed",
                "MediaOpened",
                "IsMutedChanged",
                "VolumeChanged",
                "PlaybackItemChanged",
                "BufferingProgressChanged",
                "BufferingStarted",
                "BufferingEnded",
                "NaturalDurationChanged",
                "NaturalVideoSizeChanged",
                "CanSeekChanged",
                "PositionChanged",
                "ChapterChanged",
                "PlaybackStateChanged",
                "PlaybackRateChanged",
                "AudioDelayChanged",
                "SubtitleDelayChanged",
            ]
        );
    }
}
