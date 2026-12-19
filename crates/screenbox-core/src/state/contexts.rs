//! Every application context: the observable state holders from `Screenbox.Core/Contexts/`.
//!
//! The seven application contexts and the four settings contexts are ported one file each. Each is a plain struct
//! (no interior mutability): reads take `&self`, writes take `&mut self`, and a change notifies local listeners
//! first and then — for the properties upstream marks `[NotifyPropertyChangedRecipients]` — the message bus.
//!
//! # Generic payloads
//!
//! A context that holds a type the domain layer does not have yet is generic over it: [`PlayerContext<P>`] over the
//! media player handle, [`LibraryContext`] over the library snapshot's entity types, [`RecentContext<I>`] over the
//! recent-item type, [`PlayQueueContext<S>`] over the queue slot. The type parameter is chosen once in
//! `screenbox-app` (P5/P7), exactly like the models in P1-B1.
//!
//! # Settings
//!
//! The four settings contexts share [`SettingsContextCore`], a direct port of `SettingsContextBase<TSelf>`: a
//! write-through cache over [`SettingsStorage`], where
//!
//! - the first `set` of a property always writes storage and always notifies, with the previous value read from
//!   storage (or the type's zero value when storage has none);
//! - a later `set` with an equal value is a complete no-op returning `false`;
//! - every real change raises the local `PropertyChanged` listener, then `PropertyChangedMessage<T>`, then
//!   `SettingChangedMessage<Self, T>` — the last one typed by the context so recipients only see their own domain.
//!
//! Storage is behind [`SettingsStorage`]. The in-memory implementation (upstream's `MemorySettingsStorage`, used by
//! the tests) is [`crate::testing::MemorySettingsStorage`]; the JSON file store is [`crate::settings::SettingsFile`].

use std::any::Any;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use crate::collections::{BulkObservableCollection, ObservableCollection};
use crate::enums::{
    AlbumSortOrder, ElementTheme, MediaPlaybackAutoRepeatMode, PersistedEnum, PlaybackActionKind,
    PlayerAutoResizeOption, SongSortOrder, VideoUpscaleOption, WindowViewMode,
};
use crate::messaging::MessageBus;
use crate::models::{MusicLibrary, QueueOrigin, Renderer, SessionId, VideosLibrary};
use crate::state::property::{ContextId, ContextNotifier, Property, SubscriptionId, same_handle};

// ---------------------------------------------------------------------------
// Settings storage
// ---------------------------------------------------------------------------

/// Key-value storage behind the settings contexts (`ISettingsStorage`).
///
/// The port keeps the generic shape of the C# interface — a key plus a value, with the caller naming the type.
/// Upstream's UWP implementation stores `object` in an `IPropertySet` and returns the default when the stored value
/// is not a `T`; the Linux store ([`crate::settings::SettingsFile`]) persists JSON and applies the same rule. The values that actually occur are
/// `bool`, `i32`, `f64`, `String` and the enums (stored as `i32` through the enum's [`PersistedEnum`] conversions,
/// exactly as the C# `Set<TEnum>` casts to `int`).
///
/// `get_value` returns the stored value only when it really is a `T`; anything else — missing key, a value written
/// with a different type — yields `default`. That is upstream's `value is T typedValue` check and is why a
/// hand-edited `settings.json` cannot crash a context.
pub trait SettingsStorage: 'static {
    /// Reads the stored value for `key`, or `None` when nothing is stored under it.
    fn get_stored(&self, key: &str) -> Option<Box<dyn Any + Send + Sync>>;

    /// Writes the stored value for `key`.
    fn set_stored(&self, key: &str, value: Box<dyn Any + Send + Sync>);
}

/// The typed view of [`SettingsStorage`], mirroring `ISettingsStorage.GetValue<T>` / `SetValue<T>`.
///
/// Blanket-implemented for every storage, so a store only has to keep arbitrary values by key and the typed rule
/// — "the stored value counts only when it is a `T`" — lives in one place.
pub trait SettingsStorageExt: SettingsStorage {
    /// Reads `key`, or `default` when it is absent or not of type `T`.
    fn get_value<T: SettingsStorageValue>(&self, key: &str, default: T) -> T {
        self.get_stored(key)
            .and_then(|stored| stored.downcast::<T>().ok())
            .map_or(default, |stored| *stored)
    }

    /// Writes `key`.
    fn set_value<T: SettingsStorageValue>(&self, key: &str, value: T) {
        self.set_stored(key, Box::new(value));
    }
}

impl<T: SettingsStorage + ?Sized> SettingsStorageExt for T {}

/// Sharing one storage between contexts: an `Arc<dyn SettingsStorage + Send + Sync>` is itself a
/// [`SettingsStorage`], so each settings context can box a cheap handle to the same store.
impl<T: SettingsStorage + ?Sized> SettingsStorage for Arc<T> {
    fn get_stored(&self, key: &str) -> Option<Box<dyn Any + Send + Sync>> {
        (**self).get_stored(key)
    }

    fn set_stored(&self, key: &str, value: Box<dyn Any + Send + Sync>) {
        (**self).set_stored(key, value);
    }
}

/// A type that can be stored in [`SettingsStorage`].
///
/// Implemented for the value kinds settings use: `bool`, `i32`, `f64` and `String`. Enums are stored through their
/// `i32` form, so they do not implement this trait.
pub trait SettingsStorageValue: Clone + PartialEq + Default + Send + Sync + 'static {
    /// Boxes the value for type-erased storage.
    fn into_stored(self) -> Box<dyn Any + Send + Sync>;

    /// Recovers the value, or `None` when the stored value is not of this type.
    fn from_stored(stored: &(dyn Any + Send + Sync)) -> Option<Self>;
}

macro_rules! settings_value {
    ($($type:ty),* $(,)?) => {
        $(
            impl SettingsStorageValue for $type {
                fn into_stored(self) -> Box<dyn Any + Send + Sync> {
                    Box::new(self)
                }

                fn from_stored(stored: &(dyn Any + Send + Sync)) -> Option<Self> {
                    stored.downcast_ref::<Self>().cloned()
                }
            }
        )*
    };
}

settings_value!(bool, i32, f64, String);

/// One cached setting, with the type it was cached as.
///
/// Upstream's cache is `Dictionary<string, object?>` and a hit requires `cached is T`. Keeping the values boxed gives
/// exactly that check, which matters because the enum accessors cache the *enum* while raw storage holds the
/// *integer*: a later plain `i32` read must miss the cache rather than misread the enum.
type Cached = Box<dyn Any + Send + Sync>;

/// An enum setting. Blanket-implemented for every ported enum.
pub trait SettingsEnum: PersistedEnum + Send + Sync {}

impl<E: PersistedEnum + Send + Sync> SettingsEnum for E {}

/// The cache plus storage behind the settings contexts.
///
/// The typed `get_*` / `set_*` methods on [`SettingsContextCore`] wrap this and add the notifications. It is kept
/// internal: contexts, not callers, own the key names.
struct SettingsCache {
    storage: Box<dyn SettingsStorage>,
    values: HashMap<&'static str, Cached>,
}

impl SettingsCache {
    fn new(storage: impl SettingsStorage) -> Self {
        Self {
            storage: Box::new(storage),
            values: HashMap::new(),
        }
    }

    /// `GetCore<T>`: a cache hit requires the cached value to be a `T`; otherwise storage is asked, which returns
    /// `default` for a missing or mistyped entry, and the result is cached.
    fn get<T: SettingsStorageValue>(&mut self, key: &'static str, default: T) -> T {
        if let Some(value) = self.values.get(key).and_then(|cached| cached.downcast_ref::<T>()) {
            return value.clone();
        }
        let loaded = self.storage.get_value(key, default);
        self.values.insert(key, loaded.clone().into_stored());
        loaded
    }

    /// `Get<TEnum>`: the enum is cached as the enum itself; storage holds the integer. An integer that is not a
    /// member of the enum falls back to `default` — the only safe reading of a value written by a newer version or
    /// by hand.
    fn get_enum<E: SettingsEnum>(&mut self, key: &'static str, default: E) -> E {
        if let Some(value) = self.values.get(key).and_then(|cached| cached.downcast_ref::<E>()) {
            return *value;
        }
        let raw = self.storage.get_value(key, default.to_i32());
        let loaded = E::from_i32(raw).unwrap_or(default);
        self.values.insert(key, Box::new(loaded));
        loaded
    }

    /// `SetCore<T>`: `Some((previous, value))` when the write changed the setting, `None` when it was a no-op.
    fn set<T: SettingsStorageValue>(&mut self, key: &'static str, value: T) -> Option<(T, T)> {
        let cached = self
            .values
            .get(key)
            .and_then(|cached| cached.downcast_ref::<T>())
            .cloned();
        match cached {
            Some(current) if current == value => None,
            Some(current) => {
                self.values.insert(key, value.clone().into_stored());
                self.storage.set_value(key, value.clone());
                Some((current, value))
            }
            None => {
                // First write: the previous value is what storage holds, or the type's zero (`default!`) when it
                // holds nothing. The write always happens and always notifies, even when the value equals that
                // zero.
                let previous = self.storage.get_value(key, T::default());
                self.values.insert(key, value.clone().into_stored());
                self.storage.set_value(key, value.clone());
                Some((previous, value))
            }
        }
    }

    /// `Set<TEnum>`: stores the integer; the first write reports the previous value as whatever storage's `0`
    /// decodes to, falling back to the enum's first member if that is not a valid member.
    fn set_enum<E: SettingsEnum>(&mut self, key: &'static str, value: E) -> Option<(E, E)> {
        let cached = self
            .values
            .get(key)
            .and_then(|cached| cached.downcast_ref::<E>())
            .copied();
        match cached {
            Some(current) if current == value => None,
            Some(current) => {
                self.values.insert(key, Box::new(value));
                self.storage.set_value(key, value.to_i32());
                Some((current, value))
            }
            None => {
                let previous_raw = self.storage.get_value(key, 0_i32);
                let previous = E::from_i32(previous_raw).unwrap_or_default();
                self.values.insert(key, Box::new(value));
                self.storage.set_value(key, value.to_i32());
                Some((previous, value))
            }
        }
    }
}

// ---------------------------------------------------------------------------
// SettingsContextCore
// ---------------------------------------------------------------------------

/// A setting's value as a local `PropertyChanged` listener sees it.
#[derive(Clone, Debug, PartialEq)]
pub enum SettingValue {
    /// A `bool` setting.
    Bool(bool),
    /// An `i32` setting.
    Int(i32),
    /// An `f64` setting.
    Double(f64),
    /// A `String` setting.
    Text(String),
    /// An enum setting, as its integer value.
    Enum(i32),
}

/// The base of the four settings contexts (`SettingsContextBase<TSelf>`).
///
/// Holds the cache, the storage, the context identity and the local `PropertyChanged` listeners. The write helpers
/// are per value type and take the property's C# name; each writes the cache and storage and then raises, in order:
///
/// 1. the local listeners with the property name;
/// 2. `PropertyChangedMessage<T>` on the bus (sender = this context);
/// 3. `SettingChangedMessage<C, T>` on the bus (context = this context), where `C` is the concrete context type the
///    accessor belongs to.
///
/// The context type `C` is a parameter of each write helper rather than of the struct, so the four contexts are
/// distinct types without duplicating the cache logic.
/// A registered settings listener: property name, old value, new value.
type PropertyListener = (
    SubscriptionId,
    Box<dyn FnMut(&'static str, &SettingValue, &SettingValue)>,
);

pub struct SettingsContextCore {
    cache: SettingsCache,
    notifier: ContextNotifier,
    property_listeners: Vec<PropertyListener>,
}

impl SettingsContextCore {
    /// Creates the base over `storage`, attached to an optional bus.
    #[must_use]
    pub fn new(storage: impl SettingsStorage, bus: Option<Rc<MessageBus>>) -> Self {
        Self {
            cache: SettingsCache::new(storage),
            notifier: ContextNotifier::new(bus),
            property_listeners: Vec::new(),
        }
    }

    /// This context's id, which is the `Sender`/`Context` of the messages it sends.
    #[must_use]
    pub const fn id(&self) -> ContextId {
        self.notifier.id()
    }

    /// Registers a local `PropertyChanged`-style listener receiving `(property, old, new)`.
    ///
    /// This is upstream's `context.PropertyChanged += (_, e) => e.PropertyName`, with the values kept because the
    /// ported listener tests (and later bound controls) want them.
    pub fn on_property_changed(
        &mut self,
        listener: impl FnMut(&'static str, &SettingValue, &SettingValue) + 'static,
    ) -> SubscriptionId {
        let id = SubscriptionId::new();
        self.property_listeners.push((id, Box::new(listener)));
        id
    }

    /// Removes a local listener; returns whether it was registered.
    pub fn off_property_changed(&mut self, id: SubscriptionId) -> bool {
        let before = self.property_listeners.len();
        self.property_listeners
            .retain(|(listener_id, _)| *listener_id != id);
        self.property_listeners.len() != before
    }

    /// The number of local listeners, for leak tests.
    #[must_use]
    pub fn listener_count(&self) -> usize {
        self.property_listeners.len()
    }

    fn emit_local(&mut self, property: &'static str, old: &SettingValue, new: &SettingValue) {
        for (_, listener) in &mut self.property_listeners {
            listener(property, old, new);
        }
    }

    /// Reads a `bool` setting (`Get(key, defaultValue)`).
    pub fn get_bool(&mut self, key: &'static str, default: bool) -> bool {
        self.cache.get(key, default)
    }

    /// Reads an `i32` setting.
    pub fn get_int(&mut self, key: &'static str, default: i32) -> i32 {
        self.cache.get(key, default)
    }

    /// Reads an `f64` setting.
    pub fn get_double(&mut self, key: &'static str, default: f64) -> f64 {
        self.cache.get(key, default)
    }

    /// Reads a `String` setting.
    pub fn get_string(&mut self, key: &'static str, default: &str) -> String {
        self.cache.get(key, default.to_string())
    }

    /// Reads an enum setting.
    pub fn get_enum<E: SettingsEnum>(&mut self, key: &'static str, default: E) -> E {
        self.cache.get_enum(key, default)
    }

    /// Writes a `bool` setting (`Set(key, value, propertyName)`), notifying when it changed.
    pub fn set_bool<C: 'static>(&mut self, key: &'static str, property: &'static str, value: bool) -> bool {
        let Some((old, new)) = self.cache.set(key, value) else {
            return false;
        };
        self.emit_local(property, &SettingValue::Bool(old), &SettingValue::Bool(new));
        self.notifier.setting_changed::<C, bool>(property, old, new);
        true
    }

    /// Writes an `i32` setting.
    pub fn set_int<C: 'static>(&mut self, key: &'static str, property: &'static str, value: i32) -> bool {
        let Some((old, new)) = self.cache.set(key, value) else {
            return false;
        };
        self.emit_local(property, &SettingValue::Int(old), &SettingValue::Int(new));
        self.notifier.setting_changed::<C, i32>(property, old, new);
        true
    }

    /// Writes an `f64` setting.
    pub fn set_double<C: 'static>(&mut self, key: &'static str, property: &'static str, value: f64) -> bool {
        let Some((old, new)) = self.cache.set(key, value) else {
            return false;
        };
        self.emit_local(property, &SettingValue::Double(old), &SettingValue::Double(new));
        self.notifier.setting_changed::<C, f64>(property, old, new);
        true
    }

    /// Writes a `String` setting.
    pub fn set_string<C: 'static>(
        &mut self,
        key: &'static str,
        property: &'static str,
        value: impl Into<String>,
    ) -> bool {
        let Some((old, new)) = self.cache.set(key, value.into()) else {
            return false;
        };
        self.emit_local(
            property,
            &SettingValue::Text(old.clone()),
            &SettingValue::Text(new.clone()),
        );
        self.notifier.setting_changed::<C, String>(property, old, new);
        true
    }

    /// Writes an enum setting; both bus messages carry the enum value.
    pub fn set_enum<C: 'static, E: SettingsEnum>(
        &mut self,
        key: &'static str,
        property: &'static str,
        value: E,
    ) -> bool {
        let Some((old, new)) = self.cache.set_enum(key, value) else {
            return false;
        };
        self.emit_local(
            property,
            &SettingValue::Enum(old.to_i32()),
            &SettingValue::Enum(new.to_i32()),
        );
        self.notifier.setting_changed::<C, E>(property, old, new);
        true
    }
}

impl std::fmt::Debug for SettingsContextCore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SettingsContextCore")
            .field("id", &self.notifier.id())
            .field("listeners", &self.property_listeners.len())
            .finish_non_exhaustive()
    }
}

/// A setting value kind: how it is read from and written to [`SettingsContextCore`].
///
/// The generated context accessors route through this trait, so a property's type alone selects the plain or the
/// enum storage path (the enum path stores the integer form and caches the enum).
pub trait SettingKind: Sized {
    /// Reads the setting.
    fn get_setting(core: &mut SettingsContextCore, key: &'static str, default: Self) -> Self;

    /// Writes the setting; `C` is the owning settings context (the routing marker of `SettingChangedMessage<C, T>`).
    fn set_setting<C: 'static>(
        core: &mut SettingsContextCore,
        key: &'static str,
        property: &'static str,
        value: Self,
    ) -> bool;
}

macro_rules! plain_setting_kind {
    ($($type:ty => $get:ident, $set:ident),* $(,)?) => {
        $(
            impl SettingKind for $type {
                fn get_setting(core: &mut SettingsContextCore, key: &'static str, default: Self) -> Self {
                    SettingsContextCore::$get(core, key, default)
                }

                fn set_setting<C: 'static>(
                    core: &mut SettingsContextCore,
                    key: &'static str,
                    property: &'static str,
                    value: Self,
                ) -> bool {
                    SettingsContextCore::$set::<C>(core, key, property, value)
                }
            }
        )*
    };
}

plain_setting_kind!(
    bool => get_bool, set_bool,
    i32 => get_int, set_int,
    f64 => get_double, set_double,
);

impl SettingKind for String {
    fn get_setting(core: &mut SettingsContextCore, key: &'static str, default: Self) -> Self {
        SettingsContextCore::get_string(core, key, &default)
    }

    fn set_setting<C: 'static>(
        core: &mut SettingsContextCore,
        key: &'static str,
        property: &'static str,
        value: Self,
    ) -> bool {
        SettingsContextCore::set_string::<C>(core, key, property, value)
    }
}

macro_rules! enum_setting_kind {
    ($($type:ty),* $(,)?) => {
        $(
            impl SettingKind for $type {
                fn get_setting(core: &mut SettingsContextCore, key: &'static str, default: Self) -> Self {
                    SettingsContextCore::get_enum(core, key, default)
                }

                fn set_setting<C: 'static>(
                    core: &mut SettingsContextCore,
                    key: &'static str,
                    property: &'static str,
                    value: Self,
                ) -> bool {
                    SettingsContextCore::set_enum::<C, Self>(core, key, property, value)
                }
            }
        )*
    };
}

enum_setting_kind!(
    ElementTheme,
    SongSortOrder,
    AlbumSortOrder,
    MediaPlaybackAutoRepeatMode,
    PlayerAutoResizeOption,
    PlaybackActionKind,
    VideoUpscaleOption,
);

/// Declares a settings context: the struct, its constructor, the listener plumbing, and one getter + setter per
/// setting with the exact upstream key, default and property name.
///
/// The property's type selects the storage kind through [`SettingKind`], so the declaration stays a table of
/// `Property: Type => { key, default, get, set }` matching the upstream C# property list one-for-one.
macro_rules! settings_context {
    (
        $(#[$meta:meta])*
        pub struct $name:ident {
            $(
                $(#[$field_meta:meta])*
                $field:ident : $type:ty => { key: $key:literal, default: $default:expr, get: $getter:ident, set: $setter:ident }
            ),* $(,)?
        }
    ) => {
        $(#[$meta])*
        pub struct $name {
            core: SettingsContextCore,
        }

        impl $name {
            /// Creates the context over `storage`, attached to an optional message bus.
            #[must_use]
            pub fn new(storage: impl SettingsStorage, bus: Option<Rc<MessageBus>>) -> Self {
                Self {
                    core: SettingsContextCore::new(storage, bus),
                }
            }

            /// This context's id, which is the `Sender`/`Context` of the messages it sends.
            #[must_use]
            pub const fn id(&self) -> ContextId {
                self.core.id()
            }

            /// Registers a local `PropertyChanged`-style listener receiving `(property, old, new)`.
            pub fn on_property_changed(
                &mut self,
                listener: impl FnMut(&'static str, &SettingValue, &SettingValue) + 'static,
            ) -> SubscriptionId {
                self.core.on_property_changed(listener)
            }

            /// Removes a local listener; returns whether it was registered.
            pub fn off_property_changed(&mut self, id: SubscriptionId) -> bool {
                self.core.off_property_changed(id)
            }

            /// The number of local listeners, for leak tests.
            #[must_use]
            pub fn listener_count(&self) -> usize {
                self.core.listener_count()
            }

            $(
                settings_context!(@accessor $field, $type, $key, $default, $getter, $setter);
            )*
        }

        impl std::fmt::Debug for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.debug_struct(stringify!($name))
                    .field("id", &self.core.id())
                    .finish_non_exhaustive()
            }
        }
    };
    (@accessor $field:ident, $type:ty, $key:literal, $default:expr, $getter:ident, $setter:ident) => {
        /// The setting's current value (the default when storage has none or holds another type).
        #[must_use]
        pub fn $getter(&mut self) -> $type {
            <$type as SettingKind>::get_setting(&mut self.core, $key, $default)
        }

        /// Writes the setting; returns whether it changed (and was persisted and notified).
        pub fn $setter(&mut self, value: $type) -> bool {
            <$type as SettingKind>::set_setting::<Self>(&mut self.core, $key, stringify!($field), value)
        }
    };
}

// ---------------------------------------------------------------------------
// Application contexts
// ---------------------------------------------------------------------------

/// The media player handle (`PlayerContext`).
///
/// One property, `media_player`, marked `[NotifyPropertyChangedRecipients]`: recipients of
/// `PropertyChangedMessage<Option<Arc<P>>>` react to the engine being replaced or torn down. Equality is by handle
/// (`Arc::ptr_eq`), as upstream compares an `IMediaPlayer` reference.
pub struct PlayerContext<P: ?Sized> {
    media_player: Property<Option<Arc<P>>>,
    notifier: ContextNotifier,
}

impl<P: ?Sized + 'static> PlayerContext<P> {
    /// Creates the context with no player, attached to an optional bus.
    #[must_use]
    pub fn new(bus: Option<Rc<MessageBus>>) -> Self {
        Self {
            media_player: Property::new(None),
            notifier: ContextNotifier::new(bus),
        }
    }

    /// This context's id.
    #[must_use]
    pub const fn id(&self) -> ContextId {
        self.notifier.id()
    }

    /// The current player (`MediaPlayer`), `None` before the engine is created.
    #[must_use]
    pub fn media_player(&self) -> Option<&Arc<P>> {
        self.media_player.get().as_ref()
    }

    /// Replaces the player (`MediaPlayer = value`), broadcasting `PropertyChangedMessage<Option<Arc<P>>>` when the
    /// handle changed.
    pub fn set_media_player(&mut self, value: Option<Arc<P>>) -> bool {
        let old = self.media_player.get().clone();
        let new = value;
        let changed = self.media_player.set_with_eq(new.clone(), same_handle);
        if changed {
            self.notifier.property_changed("MediaPlayer", old, new);
        }
        changed
    }

    /// Registers a local listener called with `(old, new)` after the player changes.
    pub fn on_media_player_changed(
        &mut self,
        listener: impl FnMut(&Option<Arc<P>>, &Option<Arc<P>>) + 'static,
    ) -> SubscriptionId {
        self.media_player.subscribe(listener)
    }

    /// The notifier, for tests.
    #[must_use]
    pub fn notifier(&self) -> &ContextNotifier {
        &self.notifier
    }
}

impl<P: ?Sized> std::fmt::Debug for PlayerContext<P> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PlayerContext")
            .field("has_player", &self.media_player.get().is_some())
            .finish_non_exhaustive()
    }
}

/// The library state (`LibraryContext`).
///
/// `music` and `videos` are whole snapshots swapped in on refresh, and both are `[NotifyPropertyChangedRecipients]`:
/// recipients of `PropertyChangedMessage<MusicLibrary<…>>` / `PropertyChangedMessage<VideosLibrary<…>>` re-bind when
/// a refresh completes. The storage-library handles are generic (`MusicHandle`/`VideosHandle`, the port's stand-in
/// for UWP `StorageLibrary`) and compare by handle.
pub struct LibraryContext<MusicHandle, VideosHandle, S, A, R, V> {
    music_storage_library: Property<Option<Arc<MusicHandle>>>,
    videos_storage_library: Property<Option<Arc<VideosHandle>>>,
    is_loading_videos: Property<bool>,
    is_loading_music: Property<bool>,
    music: Property<MusicLibrary<S, A, R>>,
    videos: Property<VideosLibrary<V>>,
    notifier: ContextNotifier,
}

impl<MusicHandle, VideosHandle, S: Default + 'static, A: Default + 'static, R: Default + 'static, V: 'static>
    LibraryContext<MusicHandle, VideosHandle, S, A, R, V>
{
    /// Creates the context with no storage handles, not loading, and both libraries empty
    /// (`Music = MusicLibrary.Empty`, `Videos = VideosLibrary.Empty`).
    #[must_use]
    pub fn new(bus: Option<Rc<MessageBus>>) -> Self {
        Self::with_libraries(bus, MusicLibrary::empty(), VideosLibrary::empty())
    }
}

impl<MusicHandle, VideosHandle, S: 'static, A: 'static, R: 'static, V: 'static>
    LibraryContext<MusicHandle, VideosHandle, S, A, R, V>
{
    /// Creates the context with caller-supplied empty snapshots.
    ///
    /// [`Self::new`] builds them with `Default` entities, which only exists for a placeholder type. The library
    /// coordinator (P5-B1) instead hands in snapshots carrying its factory's unknown album/artist, so the empty
    /// state already points at the same placeholder handles a later snapshot will use.
    #[must_use]
    pub fn with_libraries(
        bus: Option<Rc<MessageBus>>,
        music: MusicLibrary<S, A, R>,
        videos: VideosLibrary<V>,
    ) -> Self {
        Self {
            music_storage_library: Property::new(None),
            videos_storage_library: Property::new(None),
            is_loading_videos: Property::new(false),
            is_loading_music: Property::new(false),
            music: Property::new(music),
            videos: Property::new(videos),
            notifier: ContextNotifier::new(bus),
        }
    }

    /// This context's id.
    #[must_use]
    pub const fn id(&self) -> ContextId {
        self.notifier.id()
    }

    /// The music storage library handle (`MusicStorageLibrary`).
    #[must_use]
    pub fn music_storage_library(&self) -> Option<&Arc<MusicHandle>> {
        self.music_storage_library.get().as_ref()
    }

    /// Sets `MusicStorageLibrary`; notifies locally on change, does not broadcast.
    pub fn set_music_storage_library(&mut self, value: Option<Arc<MusicHandle>>) -> bool {
        self.music_storage_library.set_with_eq(value, same_handle)
    }

    /// The videos storage library handle (`VideosStorageLibrary`).
    #[must_use]
    pub fn videos_storage_library(&self) -> Option<&Arc<VideosHandle>> {
        self.videos_storage_library.get().as_ref()
    }

    /// Sets `VideosStorageLibrary`.
    pub fn set_videos_storage_library(&mut self, value: Option<Arc<VideosHandle>>) -> bool {
        self.videos_storage_library.set_with_eq(value, same_handle)
    }

    /// Whether the video library is being fetched (`IsLoadingVideos`).
    #[must_use]
    pub fn is_loading_videos(&self) -> bool {
        *self.is_loading_videos.get()
    }

    /// Sets `IsLoadingVideos`.
    pub fn set_is_loading_videos(&mut self, value: bool) -> bool {
        self.is_loading_videos.set(value)
    }

    /// Whether the music library is being fetched (`IsLoadingMusic`).
    #[must_use]
    pub fn is_loading_music(&self) -> bool {
        *self.is_loading_music.get()
    }

    /// Sets `IsLoadingMusic`.
    pub fn set_is_loading_music(&mut self, value: bool) -> bool {
        self.is_loading_music.set(value)
    }

    /// The current music snapshot (`Music`).
    #[must_use]
    pub fn music(&self) -> &MusicLibrary<S, A, R> {
        self.music.get()
    }

    /// Swaps in a new music snapshot (`Music = value`), broadcasting `PropertyChangedMessage<MusicLibrary<…>>`
    /// when it changed.
    ///
    /// A snapshot swap always counts as a change even if the new snapshot is empty like the old one: upstream's
    /// `EqualityComparer<MusicLibrary>.Default` is reference equality and a fresh snapshot is a new reference.
    pub fn set_music(&mut self, value: MusicLibrary<S, A, R>) -> bool {
        let old = self.music.get().clone();
        let changed = self.music.set_with_eq(value, |_, _| false);
        if changed {
            self.notifier
                .property_changed("Music", old, self.music.get().clone());
        }
        changed
    }

    /// Registers a local listener for `Music` changes.
    pub fn on_music_changed(
        &mut self,
        listener: impl FnMut(&MusicLibrary<S, A, R>, &MusicLibrary<S, A, R>) + 'static,
    ) -> SubscriptionId {
        self.music.subscribe(listener)
    }

    /// The current videos snapshot (`Videos`).
    #[must_use]
    pub fn videos(&self) -> &VideosLibrary<V> {
        self.videos.get()
    }

    /// Swaps in a new videos snapshot (`Videos = value`), broadcasting `PropertyChangedMessage<VideosLibrary<…>>`.
    pub fn set_videos(&mut self, value: VideosLibrary<V>) -> bool {
        let old = self.videos.get().clone();
        let changed = self.videos.set_with_eq(value, |_, _| false);
        if changed {
            self.notifier
                .property_changed("Videos", old, self.videos.get().clone());
        }
        changed
    }

    /// Registers a local listener for `Videos` changes.
    pub fn on_videos_changed(
        &mut self,
        listener: impl FnMut(&VideosLibrary<V>, &VideosLibrary<V>) + 'static,
    ) -> SubscriptionId {
        self.videos.subscribe(listener)
    }
}

impl<MusicHandle, VideosHandle, S, A, R, V> std::fmt::Debug
    for LibraryContext<MusicHandle, VideosHandle, S, A, R, V>
{
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LibraryContext")
            .field("is_loading_music", &self.is_loading_music.get())
            .field("is_loading_videos", &self.is_loading_videos.get())
            .finish_non_exhaustive()
    }
}

/// The application-wide playlists (`PlaylistsContext`).
///
/// A plain `ObservableObject`, not a recipient: nothing broadcasts; the list itself is observable and mutated in
/// place. `P` is the playlist view-model type (P5-B3).
pub struct PlaylistsContext<P> {
    playlists: ObservableCollection<P>,
}

impl<P> Default for PlaylistsContext<P> {
    fn default() -> Self {
        Self::new()
    }
}

impl<P> PlaylistsContext<P> {
    /// Creates the context with an empty list.
    #[must_use]
    pub fn new() -> Self {
        Self {
            playlists: ObservableCollection::new(),
        }
    }

    /// The playlist collection (`Playlists { get; } = new()`), for reading.
    #[must_use]
    pub const fn playlists(&self) -> &ObservableCollection<P> {
        &self.playlists
    }

    /// The playlist collection for mutation; the owner is the coordinator that maintains playlists.
    #[must_use]
    pub const fn playlists_mut(&mut self) -> &mut ObservableCollection<P> {
        &mut self.playlists
    }
}

impl<P> std::fmt::Debug for PlaylistsContext<P> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PlaylistsContext")
            .field("playlists", &self.playlists.len())
            .finish_non_exhaustive()
    }
}

/// The global play queue's observable state (`PlayQueueContext`).
///
/// This is the single source of truth the view models bind to; upstream writes it only from
/// `PlayQueueCoordinator` as a side effect of queue mutations. The port keeps that: the setters are `&mut self` and
/// the docs on each say which coordinator operation drives it.
///
/// The items collection is a [`BulkObservableCollection`] created once and mutated in place; [`replace_items`]
/// swaps all of it with one reset (upstream's `internal ReplaceItems`).
///
/// This context is a plain `ObservableObject`: nothing here is `[NotifyPropertyChangedRecipients]`, so changes reach
/// the coordinator and the player controls through local listeners.
///
/// [`replace_items`]: Self::replace_items
pub struct PlayQueueContext<S> {
    items: BulkObservableCollection<Arc<S>>,
    current_item: Property<Option<Arc<S>>>,
    current_index: Property<i32>,
    active_session_id: Property<SessionId>,
    active_origin: Property<Option<QueueOrigin>>,
    is_playing: Property<bool>,
    shuffle_mode: Property<bool>,
    repeat_mode: Property<MediaPlaybackAutoRepeatMode>,
}

impl<S: 'static> Default for PlayQueueContext<S> {
    fn default() -> Self {
        Self::new()
    }
}

impl<S: 'static> PlayQueueContext<S> {
    /// Creates the empty queue state: no items, `CurrentIndex = -1`, `ActiveSessionId = Guid.Empty`, not playing,
    /// unshuffled, repeat off.
    #[must_use]
    pub fn new() -> Self {
        Self {
            items: BulkObservableCollection::new(),
            current_item: Property::new(None),
            current_index: Property::new(-1),
            active_session_id: Property::new(SessionId::EMPTY),
            active_origin: Property::new(None),
            is_playing: Property::new(false),
            shuffle_mode: Property::new(false),
            repeat_mode: Property::new(MediaPlaybackAutoRepeatMode::None),
        }
    }

    /// The ordered queue items (`Items`).
    ///
    /// While a coordinator mutates it directly (single `add`/`insert`/`remove_by`), listeners see per-item events;
    /// batch updates go through [`replace_items`](Self::replace_items) or a
    /// [`defer_notifications`](BulkObservableCollection::defer_notifications) scope and arrive as one reset.
    #[must_use]
    pub const fn items(&self) -> &BulkObservableCollection<Arc<S>> {
        &self.items
    }

    /// The items collection for mutation.
    ///
    /// Queue slots compare by handle: use [`remove_by`](ObservableCollection::remove_by) /
    /// [`index_of_by`](ObservableCollection::index_of_by) with [`same_arc`](crate::state::same_arc) — `Arc<S>`'s
    /// `PartialEq` compares the slot values, whereas upstream's `List<QueueItemViewModel>.IndexOf` compares
    /// references.
    #[must_use]
    pub const fn items_mut(&mut self) -> &mut BulkObservableCollection<Arc<S>> {
        &mut self.items
    }

    /// Replaces every item with a single reset notification (`internal ReplaceItems`).
    pub fn replace_items(&mut self, items: impl IntoIterator<Item = Arc<S>>) {
        self.items.replace_all(items);
    }

    /// The queue item currently playing or selected (`CurrentItem`), `None` when nothing is active.
    #[must_use]
    pub fn current_item(&self) -> Option<&Arc<S>> {
        self.current_item.get().as_ref()
    }

    /// Sets `CurrentItem`; notifies locally when the handle changed.
    pub fn set_current_item(&mut self, value: Option<Arc<S>>) -> bool {
        self.current_item.set_with_eq(value, same_handle)
    }

    /// The zero-based index of the current item, or `-1` when nothing is active (`CurrentIndex`).
    #[must_use]
    pub const fn current_index(&self) -> i32 {
        *self.current_index.get()
    }

    /// Sets `CurrentIndex`.
    pub fn set_current_index(&mut self, value: i32) -> bool {
        self.current_index.set(value)
    }

    /// The active session id, or [`SessionId::EMPTY`] when the queue is cleared (`ActiveSessionId`).
    #[must_use]
    pub const fn active_session_id(&self) -> SessionId {
        *self.active_session_id.get()
    }

    /// Sets `ActiveSessionId`.
    pub fn set_active_session_id(&mut self, value: SessionId) -> bool {
        self.active_session_id.set(value)
    }

    /// The active session's origin metadata (`ActiveOrigin`).
    #[must_use]
    pub fn active_origin(&self) -> Option<&QueueOrigin> {
        self.active_origin.get().as_ref()
    }

    /// Sets `ActiveOrigin`.
    pub fn set_active_origin(&mut self, value: Option<QueueOrigin>) -> bool {
        self.active_origin.set(value)
    }

    /// Whether the active item is playing (`IsPlaying`).
    #[must_use]
    pub const fn is_playing(&self) -> bool {
        *self.is_playing.get()
    }

    /// Sets `IsPlaying`.
    pub fn set_is_playing(&mut self, value: bool) -> bool {
        self.is_playing.set(value)
    }

    /// Whether shuffle mode is active (`ShuffleMode`).
    #[must_use]
    pub const fn shuffle_mode(&self) -> bool {
        *self.shuffle_mode.get()
    }

    /// Sets `ShuffleMode`; view models may write this (e.g. a toggle button) and the coordinator observes it.
    pub fn set_shuffle_mode(&mut self, value: bool) -> bool {
        self.shuffle_mode.set(value)
    }

    /// The current repeat mode (`RepeatMode`).
    #[must_use]
    pub const fn repeat_mode(&self) -> MediaPlaybackAutoRepeatMode {
        *self.repeat_mode.get()
    }

    /// Sets `RepeatMode`; view models may write this (e.g. a toggle button).
    pub fn set_repeat_mode(&mut self, value: MediaPlaybackAutoRepeatMode) -> bool {
        self.repeat_mode.set(value)
    }

    /// Registers a local listener for `CurrentItem`.
    pub fn on_current_item_changed(
        &mut self,
        listener: impl FnMut(&Option<Arc<S>>, &Option<Arc<S>>) + 'static,
    ) -> SubscriptionId {
        self.current_item.subscribe(listener)
    }

    /// Registers a local listener for `CurrentIndex`.
    pub fn on_current_index_changed(&mut self, listener: impl FnMut(&i32, &i32) + 'static) -> SubscriptionId {
        self.current_index.subscribe(listener)
    }

    /// Registers a local listener for `ActiveSessionId`.
    pub fn on_active_session_id_changed(
        &mut self,
        listener: impl FnMut(&SessionId, &SessionId) + 'static,
    ) -> SubscriptionId {
        self.active_session_id.subscribe(listener)
    }

    /// Registers a local listener for `ActiveOrigin`.
    pub fn on_active_origin_changed(
        &mut self,
        listener: impl FnMut(&Option<QueueOrigin>, &Option<QueueOrigin>) + 'static,
    ) -> SubscriptionId {
        self.active_origin.subscribe(listener)
    }

    /// Registers a local listener for `IsPlaying`.
    pub fn on_is_playing_changed(&mut self, listener: impl FnMut(&bool, &bool) + 'static) -> SubscriptionId {
        self.is_playing.subscribe(listener)
    }

    /// Registers a local listener for `ShuffleMode`.
    pub fn on_shuffle_mode_changed(
        &mut self,
        listener: impl FnMut(&bool, &bool) + 'static,
    ) -> SubscriptionId {
        self.shuffle_mode.subscribe(listener)
    }

    /// Registers a local listener for `RepeatMode`.
    pub fn on_repeat_mode_changed(
        &mut self,
        listener: impl FnMut(&MediaPlaybackAutoRepeatMode, &MediaPlaybackAutoRepeatMode) + 'static,
    ) -> SubscriptionId {
        self.repeat_mode.subscribe(listener)
    }
}

impl<S> std::fmt::Debug for PlayQueueContext<S> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PlayQueueContext")
            .field("items", &self.items.len())
            .field("current_index", &self.current_index)
            .field("is_playing", &self.is_playing)
            .field("shuffle_mode", &self.shuffle_mode)
            .field("repeat_mode", &self.repeat_mode)
            .finish_non_exhaustive()
    }
}

/// The application-wide recent media list (`RecentContext`).
///
/// `recent` is an immutable snapshot swapped on every change and marked `[NotifyPropertyChangedRecipients]`:
/// `RecentMediaCoordinator` publishes a new snapshot and every recent-list view rebinds through
/// `PropertyChangedMessage<Vec<Arc<I>>>`.
///
/// `I` is the recent-item type (`IRecentItem` upstream, P5-B3). `MAX_RECENT_ITEMS` is upstream's
/// `public const int MaxRecentItems = 100`; trimming a list to it is the coordinator's job, not the context's.
pub struct RecentContext<I: ?Sized> {
    recent: Property<Vec<Arc<I>>>,
    notifier: ContextNotifier,
}

impl<I: ?Sized + 'static> RecentContext<I> {
    /// The maximum number of items retained in the recent list (`MaxRecentItems`).
    pub const MAX_RECENT_ITEMS: usize = 100;

    /// Creates a context with an empty recent list, attached to an optional bus.
    #[must_use]
    pub fn new(bus: Option<Rc<MessageBus>>) -> Self {
        Self {
            recent: Property::new(Vec::new()),
            notifier: ContextNotifier::new(bus),
        }
    }

    /// This context's id.
    #[must_use]
    pub const fn id(&self) -> ContextId {
        self.notifier.id()
    }

    /// The recent items snapshot (`Recent`).
    #[must_use]
    pub fn recent(&self) -> &[Arc<I>] {
        self.recent.get()
    }

    /// Publishes a new snapshot (`Recent = value`).
    ///
    /// A snapshot swap always notifies locally and broadcasts `PropertyChangedMessage<Vec<Arc<I>>>`; upstream
    /// assigns a fresh array each time and an empty-to-empty swap is still a reference change.
    pub fn set_recent(&mut self, snapshot: Vec<Arc<I>>) -> bool {
        let old = self.recent.get().clone();
        let new = snapshot;
        let changed = self.recent.set_with_eq(new.clone(), |_, _| false);
        if changed {
            self.notifier.property_changed("Recent", old, new);
        }
        changed
    }

    /// Registers a local listener for `Recent`.
    pub fn on_recent_changed(
        &mut self,
        listener: impl FnMut(&Vec<Arc<I>>, &Vec<Arc<I>>) + 'static,
    ) -> SubscriptionId {
        self.recent.subscribe(listener)
    }

    /// The notifier, for tests.
    #[must_use]
    pub fn notifier(&self) -> &ContextNotifier {
        &self.notifier
    }
}

impl<I: ?Sized> std::fmt::Debug for RecentContext<I> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RecentContext")
            .field("recent", &self.recent.get().len())
            .finish_non_exhaustive()
    }
}

/// The application window state (`WindowContext`).
///
/// One property, `view_mode`, marked `[NotifyPropertyChangedRecipients]`: written by the window service and observed
/// by view models through `PropertyChangedMessage<WindowViewMode>`.
pub struct WindowContext {
    view_mode: Property<WindowViewMode>,
    notifier: ContextNotifier,
}

impl WindowContext {
    /// Creates the context with the default view mode (`WindowViewMode::Default` is the zero variant).
    #[must_use]
    pub fn new(bus: Option<Rc<MessageBus>>) -> Self {
        Self {
            view_mode: Property::new(WindowViewMode::Default),
            notifier: ContextNotifier::new(bus),
        }
    }

    /// This context's id.
    #[must_use]
    pub const fn id(&self) -> ContextId {
        self.notifier.id()
    }

    /// The current view mode (`ViewMode`).
    #[must_use]
    pub const fn view_mode(&self) -> WindowViewMode {
        *self.view_mode.get()
    }

    /// Sets the view mode (`ViewMode = value`), broadcasting `PropertyChangedMessage<WindowViewMode>` on change.
    pub fn set_view_mode(&mut self, mode: WindowViewMode) -> bool {
        let old = *self.view_mode.get();
        let changed = self.view_mode.set(mode);
        if changed {
            self.notifier.property_changed("ViewMode", old, mode);
        }
        changed
    }

    /// Registers a local listener for `ViewMode`.
    pub fn on_view_mode_changed(
        &mut self,
        listener: impl FnMut(&WindowViewMode, &WindowViewMode) + 'static,
    ) -> SubscriptionId {
        self.view_mode.subscribe(listener)
    }
}

impl std::fmt::Debug for WindowContext {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WindowContext")
            .field("view_mode", &self.view_mode.get())
            .finish_non_exhaustive()
    }
}

/// The cast/rendering state (`CastContext`).
///
/// A plain `ObservableObject`: neither property broadcasts. `W` is the renderer-watcher handle (P4/P8, upstream's
/// `RendererWatcher`), compared by handle.
pub struct CastContext<W> {
    renderer_watcher: Property<Option<Arc<W>>>,
    active_renderer: Property<Option<Renderer>>,
}

impl<W: 'static> Default for CastContext<W> {
    fn default() -> Self {
        Self::new()
    }
}

impl<W: 'static> CastContext<W> {
    /// Creates the context with no watcher and no active renderer.
    #[must_use]
    pub fn new() -> Self {
        Self {
            renderer_watcher: Property::new(None),
            active_renderer: Property::new(None),
        }
    }

    /// The renderer watcher (`RendererWatcher`).
    #[must_use]
    pub fn renderer_watcher(&self) -> Option<&Arc<W>> {
        self.renderer_watcher.get().as_ref()
    }

    /// Sets `RendererWatcher`; notifies locally on handle change.
    pub fn set_renderer_watcher(&mut self, value: Option<Arc<W>>) -> bool {
        self.renderer_watcher.set_with_eq(value, same_handle)
    }

    /// The active cast target (`ActiveRenderer`).
    #[must_use]
    pub fn active_renderer(&self) -> Option<&Renderer> {
        self.active_renderer.get().as_ref()
    }

    /// Sets `ActiveRenderer`; notifies locally on change (`Renderer` is a plain description, compared by value).
    pub fn set_active_renderer(&mut self, value: Option<Renderer>) -> bool {
        self.active_renderer.set(value)
    }

    /// Registers a local listener for `ActiveRenderer`.
    pub fn on_active_renderer_changed(
        &mut self,
        listener: impl FnMut(&Option<Renderer>, &Option<Renderer>) + 'static,
    ) -> SubscriptionId {
        self.active_renderer.subscribe(listener)
    }
}

impl<W> std::fmt::Debug for CastContext<W> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CastContext")
            .field("has_watcher", &self.renderer_watcher.get().is_some())
            .field("active_renderer", &self.active_renderer.get())
            .finish_non_exhaustive()
    }
}

// ---------------------------------------------------------------------------
// The four settings contexts
// ---------------------------------------------------------------------------

settings_context! {
    /// Observable state holder for general application settings, shell appearance, history and instance lifecycle
    /// (`GeneralSettingsContext`).
    pub struct GeneralSettingsContext {
        /// Shell theme (`ElementTheme`, default `Default`).
        Theme: ElementTheme => { key: "General/Theme", default: ElementTheme::Default, get: theme, set: set_theme },
        /// UI language tag; empty means the system language (`string`, default `""`).
        Language: String => { key: "General/Language", default: String::new(), get: language, set: set_language },
        /// Whether recent media is shown and recorded (`bool`, default `true`).
        ShowRecent: bool => { key: "General/ShowRecent", default: true, get: show_recent, set: set_show_recent },
        /// Whether opening one file queues the whole folder (`bool`, default `false`).
        EnqueueAllFilesInFolder: bool => { key: "General/EnqueueAllInFolder", default: false, get: enqueue_all_files_in_folder, set: set_enqueue_all_files_in_folder },
        /// Whether multiple instances are allowed (`bool`, default `false`).
        UseMultipleInstances: bool => { key: "Advanced/MultipleInstances", default: false, get: use_multiple_instances, set: set_use_multiple_instances },
    }
}

settings_context! {
    /// Observable state holder for library indexing, removable storage scanning and collection sorting
    /// (`LibrarySettingsContext`).
    pub struct LibrarySettingsContext {
        /// Whether the platform indexer is used (`bool`, default `true`).
        UseIndexer: bool => { key: "Libraries/UseIndexer", default: true, get: use_indexer, set: set_use_indexer },
        /// Whether removable storage is searched (`bool`, default `true`).
        SearchRemovableStorage: bool => { key: "Libraries/SearchRemovableStorage", default: true, get: search_removable_storage, set: set_search_removable_storage },
        /// Songs page sort/group order (`SongSortOrder`, default `Title`).
        SongsSortOrder: SongSortOrder => { key: "Values/Songs/SortOrder", default: SongSortOrder::Title, get: songs_sort_order, set: set_songs_sort_order },
        /// Albums page sort/group order (`AlbumSortOrder`, default `Title`).
        AlbumsSortOrder: AlbumSortOrder => { key: "Values/Albums/SortOrder", default: AlbumSortOrder::Title, get: albums_sort_order, set: set_albums_sort_order },
    }
}

settings_context! {
    /// Observable state holder for volume, repeat mode, subtitle language, and playback position persistence
    /// (`PlaybackSettingsContext`).
    pub struct PlaybackSettingsContext {
        /// Volume (`int`, default `100`).
        Volume: i32 => { key: "Values/Volume", default: 100, get: volume, set: set_volume },
        /// Maximum volume / boost ceiling (`int`, default `100`).
        MaxVolume: i32 => { key: "Values/MaxVolume", default: 100, get: max_volume, set: set_max_volume },
        /// Previous repeat mode (`MediaPlaybackAutoRepeatMode`, default `None`).
        RepeatMode: MediaPlaybackAutoRepeatMode => { key: "Values/RepeatMode", default: MediaPlaybackAutoRepeatMode::None, get: repeat_mode, set: set_repeat_mode },
        /// Preferred subtitle language (`string`, default `""`).
        SubtitleLanguage: String => { key: "Values/SubtitleLanguage", default: String::new(), get: subtitle_language, set: set_subtitle_language },
        /// Whether playback position is saved to the database (`bool`, default `true`).
        PersistPlaybackPosition: bool => { key: "Privacy/PersistPlaybackPosition", default: true, get: persist_playback_position, set: set_persist_playback_position },
        /// Whether a resumed item restores its saved position (`bool`, default `false`).
        RestorePlaybackPosition: bool => { key: "General/RestorePlaybackPosition", default: false, get: restore_playback_position, set: set_restore_playback_position },
    }
}

settings_context! {
    /// Observable state holder for player chrome, transport steps, pointer gestures, the visualizer background and
    /// advanced engine options (`PlayerSettingsContext`).
    ///
    /// Gesture defaults are the desktop ones upstream uses when `SystemInformation.IsXbox` is false, which is always
    /// the case on Linux.
    pub struct PlayerSettingsContext {
        /// Window resize behaviour when a video starts (`PlayerAutoResizeOption`, default `Never`).
        AutoResize: PlayerAutoResizeOption => { key: "Player/AutoResize", default: PlayerAutoResizeOption::Never, get: auto_resize, set: set_auto_resize },
        /// Whether player controls are shown (`bool`, default `true`).
        ShowControls: bool => { key: "Player/ShowControls", default: true, get: show_controls, set: set_show_controls },
        /// Seconds before the controls hide (`int`, default `3`).
        ControlsHideDelay: i32 => { key: "Player/ControlsHideDelay", default: 3, get: controls_hide_delay, set: set_controls_hide_delay },
        /// Whether chapter markers are shown (`bool`, default `true`).
        ShowChapters: bool => { key: "Player/ShowChapters", default: true, get: show_chapters, set: set_show_chapters },
        /// Whether the time label counts down (`bool`, default `false`).
        ShowRemainingTime: bool => { key: "Values/ShowRemainingTime", default: false, get: show_remaining_time, set: set_show_remaining_time },
        /// Rewind step in seconds (`int`, default `5`).
        RewindStep: i32 => { key: "Player/RewindStep", default: 5, get: rewind_step, set: set_rewind_step },
        /// Fast-forward step in seconds (`int`, default `5`).
        FastForwardStep: i32 => { key: "Player/FastForwardStep", default: 5, get: fast_forward_step, set: set_fast_forward_step },
        /// Frame-capture destination token (`string`, default `""`).
        FrameCaptureFolderToken: String => { key: "General/FrameCaptureFolderToken", default: String::new(), get: frame_capture_folder_token, set: set_frame_capture_folder_token },
        /// Tap gesture action (`PlaybackActionKind`, default `PlayPause` on desktop).
        GestureTap: PlaybackActionKind => { key: "Player/Gesture/Tap", default: PlaybackActionKind::PlayPause, get: gesture_tap, set: set_gesture_tap },
        /// Swipe-up gesture action (`PlaybackActionKind`, default `IncreaseVolume`).
        GestureSwipeUp: PlaybackActionKind => { key: "Player/Gesture/SwipeUp", default: PlaybackActionKind::IncreaseVolume, get: gesture_swipe_up, set: set_gesture_swipe_up },
        /// Swipe-down gesture action (`PlaybackActionKind`, default `DecreaseVolume`).
        GestureSwipeDown: PlaybackActionKind => { key: "Player/Gesture/SwipeDown", default: PlaybackActionKind::DecreaseVolume, get: gesture_swipe_down, set: set_gesture_swipe_down },
        /// Swipe-left gesture action (`PlaybackActionKind`, default `Rewind`).
        GestureSwipeLeft: PlaybackActionKind => { key: "Player/Gesture/SwipeLeft", default: PlaybackActionKind::Rewind, get: gesture_swipe_left, set: set_gesture_swipe_left },
        /// Swipe-right gesture action (`PlaybackActionKind`, default `FastForward`).
        GestureSwipeRight: PlaybackActionKind => { key: "Player/Gesture/SwipeRight", default: PlaybackActionKind::FastForward, get: gesture_swipe_right, set: set_gesture_swipe_right },
        /// Whether vertical sliding gestures are enabled (`bool`, default `true` on desktop).
        GestureSlideVertical: bool => { key: "Player/Gesture/SlideVertical", default: true, get: gesture_slide_vertical, set: set_gesture_slide_vertical },
        /// Whether horizontal sliding gestures are enabled (`bool`, default `true` on desktop).
        GestureSlideHorizontal: bool => { key: "Player/Gesture/SlideHorizontal", default: true, get: gesture_slide_horizontal, set: set_gesture_slide_horizontal },
        /// Whether press-and-hold gestures are enabled (`bool`, default `true` on desktop).
        GesturePressAndHold: bool => { key: "Player/Gesture/PressAndHold", default: true, get: gesture_press_and_hold, set: set_gesture_press_and_hold },
        /// Selected visualizer/Lively background path (`string`, default `""`).
        LivelyActivePath: String => { key: "Player/Lively/Path", default: String::new(), get: lively_active_path, set: set_lively_active_path },
        /// Whether advanced player options are exposed (`bool`, default `false`).
        AdvancedMode: bool => { key: "Advanced/IsEnabled", default: false, get: advanced_mode, set: set_advanced_mode },
        /// Video upscaling filter (`VideoUpscaleOption`, default `Linear`).
        VideoUpscale: VideoUpscaleOption => { key: "Advanced/VideoUpscale", default: VideoUpscaleOption::Linear, get: video_upscale, set: set_video_upscale },
        /// Extra libvlc arguments (`string`, default `""`).
        GlobalArguments: String => { key: "Values/GlobalArguments", default: String::new(), get: global_arguments, set: set_global_arguments },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::messages::SettingChangedMessage;
    use crate::testing::MemorySettingsStorage;

    struct DummyContext {
        core: SettingsContextCore,
    }

    impl DummyContext {
        fn new(storage: impl SettingsStorage) -> Self {
            Self {
                core: SettingsContextCore::new(storage, None),
            }
        }

        fn scale(&mut self) -> f64 {
            self.core.get_double("Dummy/Scale", 1.0)
        }

        fn set_scale(&mut self, value: f64) -> bool {
            self.core.set_double::<Self>("Dummy/Scale", "Scale", value)
        }
    }

    #[test]
    fn rewind_step_updates_storage_and_notifies_once() {
        let storage = MemorySettingsStorage::new();
        let mut context = PlayerSettingsContext::new(storage.clone(), None);
        let changes = Rc::new(std::cell::RefCell::new(Vec::new()));
        let log = Rc::clone(&changes);
        context.on_property_changed(move |property, _, _| log.borrow_mut().push(property));

        assert!(context.set_rewind_step(15));
        assert!(!context.set_rewind_step(15), "an equal write is a no-op");
        assert_eq!(context.rewind_step(), 15);
        assert_eq!(storage.get_value("Player/RewindStep", 0_i32), 15);
        assert_eq!(*changes.borrow(), ["RewindStep"]);
    }

    #[test]
    fn theme_change_updates_storage_as_integer_and_broadcasts_both_messages() {
        let bus = Rc::new(MessageBus::new());
        let storage = MemorySettingsStorage::new();
        let mut context = GeneralSettingsContext::new(storage.clone(), Some(Rc::clone(&bus)));

        let received = Rc::new(std::cell::RefCell::new(None));
        let domain = Rc::new(std::cell::RefCell::new(None));
        let received_log = Rc::clone(&received);
        let domain_log = Rc::clone(&domain);
        let _property_subscription = bus.subscribe(
            move |message: &mut crate::messaging::PropertyChangedMessage<ElementTheme>| {
                *received_log.borrow_mut() = Some(message.clone());
            },
        );
        let _domain_subscription = bus.subscribe(
            move |message: &mut SettingChangedMessage<GeneralSettingsContext, ElementTheme>| {
                *domain_log.borrow_mut() = Some(message.clone());
            },
        );

        assert!(context.set_theme(ElementTheme::Dark));

        assert_eq!(context.theme(), ElementTheme::Dark);
        assert_eq!(
            storage.get_value("General/Theme", ElementTheme::Default.to_i32()),
            ElementTheme::Dark.to_i32()
        );
        let message = received.borrow();
        let message = message.as_ref().expect("property changed message");
        assert_eq!(message.new, ElementTheme::Dark);
        let domain = domain.borrow();
        let domain = domain.as_ref().expect("setting changed message");
        assert_eq!(domain.new_value, ElementTheme::Dark);
        assert_eq!(domain.property_name, "Theme");
        assert_eq!(domain.context, context.id());
    }

    #[test]
    fn setting_changed_message_routes_only_to_the_matching_context_domain() {
        let bus = Rc::new(MessageBus::new());
        let storage = MemorySettingsStorage::new();
        let mut player = PlayerSettingsContext::new(storage.clone(), Some(Rc::clone(&bus)));
        let mut general = GeneralSettingsContext::new(storage, Some(Rc::clone(&bus)));

        let player_count = Rc::new(std::cell::Cell::new(0_u32));
        let counter = Rc::clone(&player_count);
        let _subscription = bus.subscribe(
            move |_message: &mut SettingChangedMessage<PlayerSettingsContext, bool>| {
                counter.set(counter.get() + 1);
            },
        );

        general.set_show_recent(false);
        assert_eq!(
            player_count.get(),
            0,
            "a general bool setting is a different message type"
        );

        player.set_advanced_mode(true);
        assert_eq!(player_count.get(), 1);
    }

    #[test]
    fn playback_position_flags_persist_under_their_upstream_keys() {
        let storage = MemorySettingsStorage::new();
        let mut context = PlaybackSettingsContext::new(storage.clone(), None);

        context.set_persist_playback_position(false);
        context.set_restore_playback_position(true);

        assert!(!context.persist_playback_position());
        assert!(context.restore_playback_position());
        assert!(!storage.get_value("Privacy/PersistPlaybackPosition", true));
        assert!(storage.get_value("General/RestorePlaybackPosition", false));
    }

    #[test]
    fn global_arguments_persist_as_a_string() {
        let storage = MemorySettingsStorage::new();
        let mut context = PlayerSettingsContext::new(storage.clone(), None);

        context.set_global_arguments(String::from("-v --network-caching=1000"));

        assert_eq!(context.global_arguments(), "-v --network-caching=1000");
        assert_eq!(
            storage.get_value("Values/GlobalArguments", String::new()),
            "-v --network-caching=1000"
        );
    }

    #[test]
    fn double_overload_persists_and_notifies() {
        let storage = MemorySettingsStorage::new();
        let mut context = DummyContext::new(storage.clone());

        assert!(context.set_scale(1.5));
        assert_eq!(context.scale(), 1.5);
        assert_eq!(storage.get_value("Dummy/Scale", 0.0), 1.5);
        assert!(!context.set_scale(1.5));
    }

    #[test]
    fn first_write_reports_storage_value_as_previous_and_always_notifies() {
        let storage = MemorySettingsStorage::new();
        storage.set_value("Player/RewindStep", 9_i32);
        let mut context = PlayerSettingsContext::new(storage, None);
        let seen = Rc::new(std::cell::RefCell::new(Vec::new()));
        let log = Rc::clone(&seen);
        context.on_property_changed(move |property, old, new| {
            log.borrow_mut().push((property, old.clone(), new.clone()));
        });

        // Equal to what storage holds, but the cache is cold, so upstream still writes and notifies.
        assert!(context.set_rewind_step(9));
        assert_eq!(
            *seen.borrow(),
            [("RewindStep", SettingValue::Int(9), SettingValue::Int(9))]
        );

        // After the cache is warm, an equal write is a no-op and a change reports the cached value.
        assert!(!context.set_rewind_step(9));
        assert!(context.set_rewind_step(11));
        assert_eq!(
            *seen.borrow(),
            [
                ("RewindStep", SettingValue::Int(9), SettingValue::Int(9)),
                ("RewindStep", SettingValue::Int(9), SettingValue::Int(11)),
            ]
        );
    }

    #[test]
    fn enum_storage_is_integer_and_invalid_integers_fall_back_to_default() {
        let storage = MemorySettingsStorage::new();
        storage.set_value("Values/Songs/SortOrder", 99_i32);
        let mut context = LibrarySettingsContext::new(storage.clone(), None);

        assert_eq!(
            context.songs_sort_order(),
            SongSortOrder::Title,
            "invalid integer"
        );
        context.set_songs_sort_order(SongSortOrder::Artist);
        assert_eq!(
            storage.get_value("Values/Songs/SortOrder", 0_i32),
            SongSortOrder::Artist.to_i32()
        );
        // The enum is cached as an enum; a raw integer read of the same key asks storage, not the enum cache.
        assert_eq!(context.albums_sort_order(), AlbumSortOrder::Title);
    }

    #[test]
    fn defaults_match_the_upstream_property_defaults() {
        let storage = MemorySettingsStorage::new();

        let mut general = GeneralSettingsContext::new(storage.clone(), None);
        assert_eq!(general.theme(), ElementTheme::Default);
        assert_eq!(general.language(), "");
        assert!(general.show_recent());
        assert!(!general.enqueue_all_files_in_folder());
        assert!(!general.use_multiple_instances());

        let mut library = LibrarySettingsContext::new(storage.clone(), None);
        assert!(library.use_indexer());
        assert!(library.search_removable_storage());
        assert_eq!(library.songs_sort_order(), SongSortOrder::Title);
        assert_eq!(library.albums_sort_order(), AlbumSortOrder::Title);

        let mut playback = PlaybackSettingsContext::new(storage.clone(), None);
        assert_eq!(playback.volume(), 100);
        assert_eq!(playback.max_volume(), 100);
        assert_eq!(playback.repeat_mode(), MediaPlaybackAutoRepeatMode::None);
        assert_eq!(playback.subtitle_language(), "");
        assert!(playback.persist_playback_position());
        assert!(!playback.restore_playback_position());

        let mut player = PlayerSettingsContext::new(storage, None);
        assert_eq!(player.auto_resize(), PlayerAutoResizeOption::Never);
        assert!(player.show_controls());
        assert_eq!(player.controls_hide_delay(), 3);
        assert!(player.show_chapters());
        assert!(!player.show_remaining_time());
        assert_eq!(player.rewind_step(), 5);
        assert_eq!(player.fast_forward_step(), 5);
        assert_eq!(player.frame_capture_folder_token(), "");
        assert_eq!(player.gesture_tap(), PlaybackActionKind::PlayPause);
        assert_eq!(player.gesture_swipe_up(), PlaybackActionKind::IncreaseVolume);
        assert_eq!(player.gesture_swipe_down(), PlaybackActionKind::DecreaseVolume);
        assert_eq!(player.gesture_swipe_left(), PlaybackActionKind::Rewind);
        assert_eq!(player.gesture_swipe_right(), PlaybackActionKind::FastForward);
        assert!(player.gesture_slide_vertical());
        assert!(player.gesture_slide_horizontal());
        assert!(player.gesture_press_and_hold());
        assert_eq!(player.lively_active_path(), "");
        assert!(!player.advanced_mode());
        assert_eq!(player.video_upscale(), VideoUpscaleOption::Linear);
        assert_eq!(player.global_arguments(), "");
    }

    // ---- Other contexts ----

    #[test]
    fn recent_context_starts_empty() {
        let context: RecentContext<u32> = RecentContext::new(None);
        assert!(context.recent().is_empty());
        assert_eq!(RecentContext::<u32>::MAX_RECENT_ITEMS, 100);
    }

    #[test]
    fn recent_context_broadcasts_new_snapshot_with_the_same_item_handles() {
        let bus = Rc::new(MessageBus::new());
        let mut context: RecentContext<u32> = RecentContext::new(Some(Rc::clone(&bus)));
        let changed_property = Rc::new(std::cell::RefCell::new(None));
        let property_log = Rc::clone(&changed_property);
        context.on_recent_changed(move |_, _| *property_log.borrow_mut() = Some("Recent"));

        let received = Rc::new(std::cell::RefCell::new(None));
        let received_log = Rc::clone(&received);
        let _subscription = bus.subscribe(
            move |message: &mut crate::messaging::PropertyChangedMessage<Vec<Arc<u32>>>| {
                *received_log.borrow_mut() = Some(message.clone());
            },
        );

        let item = Arc::new(7_u32);
        context.set_recent(vec![Arc::clone(&item)]);

        assert_eq!(*changed_property.borrow(), Some("Recent"));
        let message = received.borrow();
        let message = message.as_ref().expect("broadcast");
        assert_eq!(message.sender, context.id());
        assert_eq!(message.new.len(), 1);
        assert!(
            Arc::ptr_eq(&message.new[0], &item),
            "the item handle travels, not a copy"
        );
        assert!(Arc::ptr_eq(&context.recent()[0], &item));
    }

    #[test]
    fn player_context_broadcasts_handle_changes_only() {
        let bus = Rc::new(MessageBus::new());
        let mut context: PlayerContext<u32> = PlayerContext::new(Some(Rc::clone(&bus)));
        let count = Rc::new(std::cell::Cell::new(0_u32));
        let counter = Rc::clone(&count);
        let _subscription = bus.subscribe(
            move |_message: &mut crate::messaging::PropertyChangedMessage<Option<Arc<u32>>>| {
                counter.set(counter.get() + 1);
            },
        );

        let player = Arc::new(1_u32);
        assert!(context.set_media_player(Some(Arc::clone(&player))));
        assert!(
            !context.set_media_player(Some(Arc::clone(&player))),
            "same handle is not a change"
        );
        assert!(
            context.set_media_player(Some(Arc::new(1_u32))),
            "a different handle with equal value is a change"
        );
        assert!(context.set_media_player(None));
        assert_eq!(count.get(), 3);
        assert!(context.media_player().is_none());
    }

    #[test]
    fn window_context_broadcasts_view_mode_defaulting_to_default() {
        let bus = Rc::new(MessageBus::new());
        let mut context = WindowContext::new(Some(Rc::clone(&bus)));
        assert_eq!(context.view_mode(), WindowViewMode::Default);

        let received = Rc::new(std::cell::RefCell::new(Vec::new()));
        let log = Rc::clone(&received);
        let _subscription = bus.subscribe(
            move |message: &mut crate::messaging::PropertyChangedMessage<WindowViewMode>| {
                log.borrow_mut().push(message.clone());
            },
        );

        assert!(context.set_view_mode(WindowViewMode::FullScreen));
        assert!(!context.set_view_mode(WindowViewMode::FullScreen));
        assert_eq!(received.borrow().len(), 1);
        assert_eq!(received.borrow()[0].old, WindowViewMode::Default);
        assert_eq!(received.borrow()[0].new, WindowViewMode::FullScreen);
    }

    #[test]
    fn play_queue_context_defaults_and_local_notifications() {
        let mut context: PlayQueueContext<u32> = PlayQueueContext::new();
        assert!(context.items().is_empty());
        assert!(context.current_item().is_none());
        assert_eq!(context.current_index(), -1);
        assert_eq!(context.active_session_id(), SessionId::EMPTY);
        assert!(context.active_origin().is_none());
        assert!(!context.is_playing());
        assert!(!context.shuffle_mode());
        assert_eq!(context.repeat_mode(), MediaPlaybackAutoRepeatMode::None);

        let changes = Rc::new(std::cell::RefCell::new(Vec::new()));
        let log = Rc::clone(&changes);
        context.on_shuffle_mode_changed(move |old, new| log.borrow_mut().push((*old, *new)));
        assert!(context.set_shuffle_mode(true));
        assert!(!context.set_shuffle_mode(true));
        assert_eq!(*changes.borrow(), [(false, true)]);

        let items = [Arc::new(1_u32), Arc::new(2_u32), Arc::new(3_u32), Arc::new(4_u32)];
        context.replace_items(items.iter().cloned());
        assert_eq!(context.items().len(), 4);
        let middle = context.items().index_of_by(&items[2], Arc::ptr_eq);
        assert_eq!(middle, Some(2));

        // Removing a specific handle (not by value) is the queue's normal removal.
        let target = Arc::clone(&items[1]);
        assert!(context.items_mut().remove_by(&target, Arc::ptr_eq));
        assert_eq!(context.items().len(), 3);
        assert!(Arc::ptr_eq(context.items().get(1).expect("item"), &items[2]));
    }

    #[test]
    fn library_context_swaps_snapshots_and_broadcasts() {
        let bus = Rc::new(MessageBus::new());
        let mut context: LibraryContext<(), (), u32, String, String, u32> =
            LibraryContext::new(Some(Rc::clone(&bus)));
        assert!(context.music().is_empty());
        assert!(context.videos().is_empty());

        let count = Rc::new(std::cell::Cell::new(0_u32));
        let counter = Rc::clone(&count);
        let _subscription = bus.subscribe(
            move |_message: &mut crate::messaging::PropertyChangedMessage<VideosLibrary<u32>>| {
                counter.set(counter.get() + 1);
            },
        );

        assert!(context.set_videos(VideosLibrary::new(Vec::new())));
        assert_eq!(
            count.get(),
            1,
            "a fresh snapshot is a change even when both are empty"
        );
        assert!(!context.is_loading_videos());
        assert!(context.set_is_loading_videos(true));
        assert!(context.is_loading_videos());
    }

    #[test]
    fn playlists_and_cast_contexts_have_no_recipient_broadcasts() {
        let mut playlists: PlaylistsContext<u32> = PlaylistsContext::new();
        assert!(playlists.playlists().is_empty());
        playlists.playlists_mut().add(1);
        assert_eq!(playlists.playlists().len(), 1);

        let mut cast: CastContext<u32> = CastContext::new();
        assert!(cast.renderer_watcher().is_none());
        assert!(cast.active_renderer().is_none());
        let watcher = Arc::new(5_u32);
        assert!(cast.set_renderer_watcher(Some(Arc::clone(&watcher))));
        assert!(!cast.set_renderer_watcher(Some(Arc::clone(&watcher))));
    }
}
