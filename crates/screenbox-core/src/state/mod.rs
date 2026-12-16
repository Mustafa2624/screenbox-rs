//! Single-writer state containers, contexts, timers and their notifier primitives.
//!
//! Upstream has twelve types under `Screenbox.Core/Contexts/`: seven application contexts, one non-generic base,
//! one generic `SettingsContextBase<TSelf>` and four settings contexts. The port keeps that split:
//!
//! - [`Property<T>`] is the observable cell. It owns the value and its local listeners, and [`Property::set`]
//!   returns `false` for an equal write without notifying — the `EqualityComparer<T>.Default` gate of a generated
//!   `[ObservableProperty]`.
//! - Every context exposes `x(&self)` / `set_x(&mut self, …)` / `on_x_changed(&mut self, …)`. The `&mut self` on
//!   the write side is ADR-R4's single writer made visible in the type: a reader can only obtain `&T`.
//! - [`ContextNotifier`] carries the context's [`ContextId`] and optional message bus and does the broadcast. A
//!   context created without a bus (isolated tests) still notifies its local listeners.
//! - [`timer`] holds the deterministic timer primitive (`TimerQueue`, `Clock`, `Timer`) that replaces
//!   `DispatcherQueue.CreateTimer()` and the `Debounce` extension.
//!
//! # Context inventory (12 types)
//!
//! | Context | Recipient broadcasts (`PropertyChangedMessage`) | Properties (defaults) |
//! |---|---|---|
//! | [`PlayerContext<P>`] | `Option<Arc<P>>` | `media_player: None` |
//! | [`PlayQueueContext<S>`] | — (local only) | `items` (bulk collection, mutated in place), `current_item: None`, `current_index: -1`, `active_session_id: EMPTY`, `active_origin: None`, `is_playing: false`, `shuffle_mode: false`, `repeat_mode: None` |
//! | [`LibraryContext`] | `MusicLibrary<S, A, R>`, `VideosLibrary<V>` | `music_storage_library: None`, `videos_storage_library: None`, `is_loading_videos: false`, `is_loading_music: false`, `music: MusicLibrary::empty()`, `videos: VideosLibrary::empty()` |
//! | [`PlaylistsContext<P>`] | — | `playlists: ObservableCollection<P>` (empty, mutated in place) |
//! | [`RecentContext<I>`] | `Vec<Arc<I>>` | `recent: []`, `MAX_RECENT_ITEMS = 100` |
//! | [`CastContext<W>`] | — | `renderer_watcher: None`, `active_renderer: None` |
//! | [`WindowContext`] | `WindowViewMode` | `view_mode: WindowViewMode::Default` |
//! | [`GeneralSettingsContext`] | every setting | 5 settings, see `contexts` |
//! | [`LibrarySettingsContext`] | every setting | 4 settings |
//! | [`PlaybackSettingsContext`] | every setting | 6 settings |
//! | [`PlayerSettingsContext`] | every setting | 21 settings (including the 8 gesture settings) |
//!
//! # Threading
//!
//! A context is **not** `Send` and is confined to the thread that owns it (the UI thread). Its listeners are
//! `FnMut` closures that may capture view-model state, and its properties are written through `&mut self`.
//! Background work that needs to change state posts a closure to the [`Dispatcher`](crate::dispatch::Dispatcher);
//! see the [`messaging`](crate::messaging) module docs for the full rule.

mod contexts;
mod property;
pub mod timer;

pub use contexts::{
    CastContext, GeneralSettingsContext, LibraryContext, LibrarySettingsContext, PlayQueueContext,
    PlaybackSettingsContext, PlayerContext, PlayerSettingsContext, PlaylistsContext, RecentContext,
    SettingValue, SettingsContextCore, SettingsEnum, SettingsStorage, SettingsStorageExt,
    SettingsStorageValue, WindowContext,
};
pub use property::{ContextId, ContextNotifier, Property, SubscriptionId, same_arc, same_handle};
pub use timer::{Clock, SystemClock, Timer, TimerQueue};
