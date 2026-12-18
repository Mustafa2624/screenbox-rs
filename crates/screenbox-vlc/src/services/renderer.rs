//! Renderer discovery and cast target selection (`RendererWatcher` + `CastService`).
//!
//! Upstream's `RendererWatcher` wraps LibVLCSharp's `RendererDiscoverer`, which enumerates whichever renderer
//! discovery services the runtime ships and raises `ItemAdded`/`ItemDeleted` callbacks on libvlc threads.
//! `Screenbox.Core.Models.Renderer` then caches the item's description behind an `IsAvailable` flag, and
//! `CastService.SetActiveRenderer` forwards `renderer?.Target` to `VlcPlayer.SetRenderer`.
//!
//! The port keeps the same split with an explicit division of ownership:
//!
//! - [`crate::handle::RendererItem`] owns one held libvlc reference (`hold`/`retain`, released on drop), and
//!   [`crate::handle::RendererDiscoverer`] owns one discoverer plus its callback state (3.x event manager or 4.x
//!   callback struct).
//! - [`Renderer`] here is the `Models.Renderer` counterpart: it owns one [`RendererItem`], caches `name`,
//!   `type`, `icon_uri` and both capability flags at construction, and exposes [`Renderer::snapshot`] as the
//!   engine-neutral [`screenbox_core::models::Renderer`] description. `is_available` flips to `false` on
//!   [`Renderer::dispose`] (which `RendererWatcher::stop` calls for every listed renderer); `target` only
//!   answers while available.
//! - [`RendererWatcher`] owns the discoverer, the live renderer list, and the found/lost listener tables.
//!   `start` creates a discoverer for the first service libvlc lists that starts successfully (3.0.24 ships no
//!   renderer discovery plugins, so `start` returns `false` there; 4.0.0-dev lists `upnp_renderer` and
//!   `avahi_renderer`). `stop` stops and destroys the discoverer, marks the remaining renderers unavailable, and
//!   clears the list without raising lost events — upstream's `Stop` does the same.
//! - [`CastService`] is upstream's `ICastService` implementation: `create_renderer_watcher` requires a
//!   [`VlcMediaPlayer`], and `set_active_renderer` forwards to `libvlc_media_player_set_renderer` through
//!   [`handle::MediaPlayer::set_renderer`].
//!
//! # Threading
//!
//! Discovery callbacks run on libvlc's discovery thread, so the watcher's state is behind mutexes and its
//! listeners are `Send + Sync`. A listener runs inline on that callback thread (the C sink catches panics so
//! unwinding cannot reach libvlc); UI code marshals onto its own thread upstream of the callback, as
//! `CastControlViewModel` does with its dispatcher queue.

use std::fmt;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};

use screenbox_core::playback::MediaPlayer;

use crate::handle::{
    self, Instance, RendererDiscoverer, RendererDiscovererEvent, RendererDiscovererHandler, RendererItem,
};
use crate::player::VlcMediaPlayer;

/// A discovered cast renderer (`Screenbox.Core.Models.Renderer`).
///
/// The fields are cached at construction from the libvlc item, like upstream; [`dispose`](Self::dispose) marks
/// the renderer unavailable without freeing the held libvlc reference early (the reference is released when the
/// last `Arc<Renderer>` drops).
pub struct Renderer {
    item: RendererItem,
    name: String,
    renderer_type: String,
    icon_uri: Option<String>,
    can_render_video: bool,
    can_render_audio: bool,
    available: AtomicBool,
}

impl fmt::Debug for Renderer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Renderer")
            .field("name", &self.name)
            .field("type", &self.renderer_type)
            .field("icon_uri", &self.icon_uri)
            .field("can_render_video", &self.can_render_video)
            .field("can_render_audio", &self.can_render_audio)
            .field("available", &self.available.load(Ordering::Relaxed))
            .finish_non_exhaustive()
    }
}

impl Renderer {
    /// Wraps a held renderer item, caching its description (`new Renderer(item)`).
    #[must_use]
    pub fn new(item: RendererItem) -> Self {
        let name = item.name();
        let renderer_type = item.renderer_type();
        let icon_uri = item.icon_uri();
        let can_render_video = item.can_render_video();
        let can_render_audio = item.can_render_audio();
        Self {
            item,
            name,
            renderer_type,
            icon_uri,
            can_render_video,
            can_render_audio,
            available: AtomicBool::new(true),
        }
    }

    /// Whether the renderer is still selectable (`IsAvailable`).
    #[must_use]
    pub fn is_available(&self) -> bool {
        self.available.load(Ordering::Acquire)
    }

    /// Renderer name, e.g. a Chromecast's friendly name (`Name`).
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Renderer type reported by the discoverer, e.g. `"chromecast"` (`Type`).
    #[must_use]
    pub fn renderer_type(&self) -> &str {
        &self.renderer_type
    }

    /// Icon location, when the discoverer supplied one (`IconUri`).
    #[must_use]
    pub fn icon_uri(&self) -> Option<&str> {
        self.icon_uri.as_deref()
    }

    /// Whether the renderer can show video (`CanRenderVideo`).
    #[must_use]
    pub fn can_render_video(&self) -> bool {
        self.can_render_video
    }

    /// Whether the renderer can play audio (`CanRenderAudio`).
    #[must_use]
    pub fn can_render_audio(&self) -> bool {
        self.can_render_audio
    }

    /// The libvlc item while the renderer is available (`Target`); `None` once disposed.
    #[must_use]
    pub fn target(&self) -> Option<&RendererItem> {
        if self.is_available() {
            Some(&self.item)
        } else {
            None
        }
    }

    /// Marks the renderer unavailable (`Dispose`); idempotent.
    pub fn dispose(&self) {
        self.available.store(false, Ordering::Release);
    }

    /// The engine-neutral description for `screenbox-core` (`screenbox_core::models::Renderer`).
    #[must_use]
    pub fn snapshot(&self) -> screenbox_core::models::Renderer {
        screenbox_core::models::Renderer {
            is_available: self.is_available(),
            name: self.name.clone(),
            renderer_type: self.renderer_type.clone(),
            icon_uri: self.icon_uri.clone(),
            can_render_video: self.can_render_video,
            can_render_audio: self.can_render_audio,
        }
    }
}

impl fmt::Display for Renderer {
    /// `ToString()` upstream: `"{Name}, {Type}"`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}, {}", self.name, self.renderer_type)
    }
}

/// A listener called when a renderer is found or lost on the discovery thread.
pub type RendererEventHandler = Arc<dyn Fn(Arc<Renderer>) + Send + Sync + 'static>;

static NEXT_LISTENER_ID: AtomicU64 = AtomicU64::new(1);

/// One listener table (the found and lost events have separate tables upstream).
struct ListenerTable {
    handlers: Mutex<Vec<(u64, RendererEventHandler)>>,
}

impl ListenerTable {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            handlers: Mutex::new(Vec::new()),
        })
    }

    fn lock(&self) -> MutexGuard<'_, Vec<(u64, RendererEventHandler)>> {
        self.handlers.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn subscribe(self: &Arc<Self>, handler: RendererEventHandler) -> RendererSubscription {
        let id = NEXT_LISTENER_ID.fetch_add(1, Ordering::Relaxed);
        self.lock().push((id, handler));
        RendererSubscription {
            table: Arc::downgrade(self),
            id,
        }
    }

    fn emit(&self, renderer: Arc<Renderer>) {
        // Snapshot under the lock so a listener may subscribe/unsubscribe without deadlocking.
        let listeners = self.lock().clone();
        for (_, handler) in listeners {
            handler(Arc::clone(&renderer));
        }
    }
}

/// A registration guard for a [`RendererWatcher`] listener; dropping it unsubscribes.
#[derive(Debug)]
pub struct RendererSubscription {
    table: Weak<ListenerTable>,
    id: u64,
}

impl RendererSubscription {
    /// Unregisters now instead of at drop.
    pub fn unsubscribe(self) {
        // Dropping does the removal.
    }
}

impl Drop for RendererSubscription {
    fn drop(&mut self) {
        if let Some(table) = self.table.upgrade() {
            table.lock().retain(|(id, _)| *id != self.id);
        }
    }
}

/// The shared state a discovery callback reaches through a weak reference.
struct WatcherInner {
    instance: Arc<Instance>,
    renderers: Mutex<Vec<Arc<Renderer>>>,
    found: Arc<ListenerTable>,
    lost: Arc<ListenerTable>,
    started: AtomicBool,
}

impl WatcherInner {
    fn renderers(&self) -> MutexGuard<'_, Vec<Arc<Renderer>>> {
        self.renderers.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Handles one native discovery callback (`OnItemAdded` / `OnItemDeleted`).
    fn handle_event(&self, event: RendererDiscovererEvent) {
        if !self.started.load(Ordering::Acquire) {
            return;
        }
        match event {
            RendererDiscovererEvent::ItemAdded(item) => {
                let renderer = Arc::new(Renderer::new(item));
                self.renderers().push(Arc::clone(&renderer));
                self.found.emit(renderer);
            }
            RendererDiscovererEvent::ItemRemoved(item) => {
                let target = item.as_ptr();
                let removed = {
                    let mut renderers = self.renderers();
                    let index = renderers.iter().position(|renderer| {
                        renderer
                            .target()
                            .is_some_and(|candidate| candidate.as_ptr() == target)
                    });
                    index.map(|index| renderers.remove(index))
                };
                // Upstream only raises `RendererLost` when the item is still listed; `target()` comparison is
                // pointer identity on the libvlc item, not display-name equality.
                if let Some(renderer) = removed {
                    self.lost.emit(renderer);
                }
            }
        }
    }
}

/// Discovers cast renderers for one libvlc instance (`RendererWatcher`).
///
/// Create it with [`RendererWatcher::new`] (or through [`CastService::create_renderer_watcher`]), subscribe with
/// [`on_found`](Self::on_found)/[`on_lost`](Self::on_lost), then call [`start`](Self::start). Dropping the watcher
/// stops discovery, like `Dispose()` upstream.
pub struct RendererWatcher {
    inner: Arc<WatcherInner>,
    discoverer: Mutex<Option<RendererDiscoverer>>,
}

impl fmt::Debug for RendererWatcher {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RendererWatcher")
            .field("started", &self.is_started())
            .field("renderers", &self.renderers().len())
            .finish_non_exhaustive()
    }
}

impl RendererWatcher {
    /// Creates a watcher on `instance` (not started yet).
    #[must_use]
    pub fn new(instance: &Arc<Instance>) -> Arc<Self> {
        Arc::new(Self {
            inner: Arc::new(WatcherInner {
                instance: Arc::clone(instance),
                renderers: Mutex::new(Vec::new()),
                found: ListenerTable::new(),
                lost: ListenerTable::new(),
                started: AtomicBool::new(false),
            }),
            discoverer: Mutex::new(None),
        })
    }

    fn discoverer_slot(&self) -> MutexGuard<'_, Option<RendererDiscoverer>> {
        self.discoverer.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Whether discovery has been started (`IsStarted`).
    #[must_use]
    pub fn is_started(&self) -> bool {
        self.inner.started.load(Ordering::Acquire)
    }

    /// The renderers currently known (`GetRenderers`), in discovery order.
    #[must_use]
    pub fn renderers(&self) -> Vec<Arc<Renderer>> {
        self.inner.renderers().clone()
    }

    /// Registers a listener for newly discovered renderers (`RendererFound +=`).
    pub fn on_found(&self, handler: impl Fn(Arc<Renderer>) + Send + Sync + 'static) -> RendererSubscription {
        self.inner.found.subscribe(Arc::new(handler))
    }

    /// Registers a listener for vanished renderers (`RendererLost +=`).
    pub fn on_lost(&self, handler: impl Fn(Arc<Renderer>) + Send + Sync + 'static) -> RendererSubscription {
        self.inner.lost.subscribe(Arc::new(handler))
    }

    /// Starts discovery (`Start`): `true` when a discoverer started, `false` when none is available or starts.
    ///
    /// Creates the discoverer for the first renderer discovery service libvlc lists that accepts `start` (3.0.24
    /// ships none, so this returns `false`; 4.0.0-dev ships `upnp_renderer`/`avahi_renderer`). Calling `start` on
    /// an already started watcher returns `true` without creating a second discoverer, like upstream.
    #[must_use]
    pub fn start(&self) -> bool {
        if self.is_started() {
            return true;
        }
        let mut slot = self.discoverer_slot();
        if self.is_started() {
            return true;
        }
        let weak = Arc::downgrade(&self.inner);
        let handler: RendererDiscovererHandler = Arc::new(move |event| {
            if let Some(inner) = weak.upgrade() {
                inner.handle_event(event);
            }
        });
        let descriptions = handle::renderer_discoverer_descriptions(&self.inner.instance);
        for description in descriptions {
            let Some(discoverer) =
                RendererDiscoverer::new(&self.inner.instance, &description.name, Arc::clone(&handler))
            else {
                continue;
            };
            if discoverer.start() {
                self.inner.started.store(true, Ordering::Release);
                *slot = Some(discoverer);
                return true;
            }
        }
        false
    }

    /// Stops discovery and clears the renderer list without raising lost events (`Stop`).
    ///
    /// Each listed renderer is disposed (marked unavailable) first, matching upstream's loop before `Clear()`.
    pub fn stop(&self) {
        let discoverer = self.discoverer_slot().take();
        let Some(discoverer) = discoverer else {
            return;
        };
        // Flip first so a callback racing the shutdown cannot append to the list we are about to clear.
        self.inner.started.store(false, Ordering::Release);
        discoverer.stop();
        drop(discoverer);
        let renderers = std::mem::take(&mut *self.inner.renderers());
        for renderer in renderers {
            renderer.dispose();
        }
    }
}

impl Drop for RendererWatcher {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Casting support: creates watchers and selects the active renderer (`CastService`).
#[derive(Debug, Clone, Copy, Default)]
pub struct CastService;

impl CastService {
    /// Creates the service.
    #[must_use]
    pub const fn new() -> Self {
        Self
    }

    /// Creates a renderer watcher for `player` (`CreateRendererWatcher`).
    ///
    /// Upstream throws `NotSupportedException` for any player that is not a `VlcMediaPlayer`; the port answers
    /// `None`.
    #[must_use]
    pub fn create_renderer_watcher(&self, player: &dyn MediaPlayer) -> Option<Arc<RendererWatcher>> {
        let player = player.as_any().downcast_ref::<VlcMediaPlayer>()?;
        Some(RendererWatcher::new(player.instance()))
    }

    /// Selects `renderer` as the player's cast output, or clears it with `None` (`SetActiveRenderer`).
    ///
    /// Returns `false` for a non-VLC player or when libvlc rejects the call. An unavailable/disposed renderer has
    /// no target, so it clears the active renderer — the same `renderer?.Target` null behavior upstream has.
    #[must_use]
    pub fn set_active_renderer(&self, player: &dyn MediaPlayer, renderer: Option<&Renderer>) -> bool {
        let Some(player) = player.as_any().downcast_ref::<VlcMediaPlayer>() else {
            return false;
        };
        player.handle().set_renderer(renderer.and_then(Renderer::target))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use screenbox_core::testing::TestMediaPlayer;

    #[test]
    fn cast_service_rejects_a_foreign_player() {
        let service = CastService::new();
        let player = TestMediaPlayer::new();
        assert!(service.create_renderer_watcher(&player).is_none());
        assert!(!service.set_active_renderer(&player, None));
    }
}
