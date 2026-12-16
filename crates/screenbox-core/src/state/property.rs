//! Observable property primitives.
//!
//! Upstream state containers are CommunityToolkit.Mvvm `ObservableObject`/`ObservableRecipient` classes whose
//! `[ObservableProperty]` fields are rewritten by a source generator into a property whose setter compares with
//! `EqualityComparer<T>.Default`, raises `PropertyChanged`, and — with `[NotifyPropertyChangedRecipients]` — also
//! broadcasts a `PropertyChangedMessage<T>` through the messenger.
//!
//! Rust has no property interception, so the port splits that into three explicit pieces:
//!
//! - [`Property<T>`] holds a value plus its local listeners and returns `true` from [`Property::set`] only when the
//!   value actually changed. That is the equality gate; it is why a no-op write never notifies anyone.
//! - [`ContextNotifier`] owns the context's [`ContextId`] and optional message bus, and broadcasts
//!   [`PropertyChangedMessage`] for the properties upstream marks `[NotifyPropertyChangedRecipients]`.
//! - Each context exposes `get_x`, `set_x` and `on_x_changed` methods. The write API is a method taking `&mut self`
//!   rather than a public field, so "single writer" stays visible in the signature (ADR-R4): a reader can only get
//!   `&T`, and only the owner can call `set_x`.

use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::messaging::{MessageBus, PropertyChangedMessage};

static NEXT_CONTEXT_ID: AtomicU64 = AtomicU64::new(1);
static NEXT_SUBSCRIPTION_ID: AtomicU64 = AtomicU64::new(1);

/// Identifies one state-container instance.
///
/// Upstream uses the object reference itself as the `Sender` of a `PropertyChangedMessage`. The port uses a value
/// id instead, because messages are `'static` and must not borrow the context. The id is opaque: nothing reads it
/// except to tell two instances apart.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ContextId(u64);

impl ContextId {
    /// Allocates a new, process-unique id.
    #[must_use]
    pub fn new() -> Self {
        Self(NEXT_CONTEXT_ID.fetch_add(1, Ordering::Relaxed))
    }

    /// The raw value, for logging.
    #[must_use]
    pub const fn get(self) -> u64 {
        self.0
    }
}

impl Default for ContextId {
    fn default() -> Self {
        Self::new()
    }
}

/// Identifies a listener registered on a [`Property`] or a collection.
///
/// Ids are unique per process, so a subscription can be passed to the wrong property and simply fail to match
/// instead of removing someone else's listener.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SubscriptionId(u64);

impl SubscriptionId {
    pub(crate) fn new() -> Self {
        Self(NEXT_SUBSCRIPTION_ID.fetch_add(1, Ordering::Relaxed))
    }

    /// The raw value, for logging.
    #[must_use]
    pub const fn get(self) -> u64 {
        self.0
    }
}

/// A value with change listeners.
///
/// The value is only reachable through [`Self::get`] or the context's getter, so an observer cannot write through
/// a shared reference.
pub struct Property<T> {
    value: T,
    listeners: Vec<(SubscriptionId, Box<PropertyListener<T>>)>,
}

/// A registered change listener: old value, new value.
type PropertyListener<T> = dyn FnMut(&T, &T);

impl<T> Property<T> {
    /// Creates a property with no listeners.
    #[must_use]
    pub const fn new(value: T) -> Self {
        Self {
            value,
            listeners: Vec::new(),
        }
    }

    /// The current value.
    #[must_use]
    pub const fn get(&self) -> &T {
        &self.value
    }

    /// Consumes the property and returns its value.
    #[must_use]
    pub fn into_inner(self) -> T {
        self.value
    }

    /// Registers a listener called with `(old, new)` after every change.
    ///
    /// Listeners run synchronously on the writing thread, in registration order, after the value has been updated.
    pub fn subscribe(&mut self, listener: impl FnMut(&T, &T) + 'static) -> SubscriptionId {
        let id = SubscriptionId::new();
        self.listeners.push((id, Box::new(listener)));
        id
    }

    /// Removes a listener; returns whether it was registered.
    pub fn unsubscribe(&mut self, id: SubscriptionId) -> bool {
        let before = self.listeners.len();
        self.listeners.retain(|(listener_id, _)| *listener_id != id);
        self.listeners.len() != before
    }

    /// The number of registered listeners, for leak tests.
    #[must_use]
    pub fn listener_count(&self) -> usize {
        self.listeners.len()
    }

    /// Replaces the value without comparing or notifying anyone.
    ///
    /// Used only by constructors that need to seed state before anyone can observe it.
    pub fn replace_silently(&mut self, value: T) {
        self.value = value;
    }
}

impl<T: PartialEq> Property<T> {
    /// Sets the value, notifying listeners when it differs from the current one.
    ///
    /// Returns `true` when the value changed. Equal writes are dropped entirely, matching the
    /// `EqualityComparer<T>.Default` gate in a generated `ObservableProperty` setter.
    pub fn set(&mut self, value: T) -> bool {
        self.set_with_eq(value, T::eq)
    }
}

impl<T> Property<T> {
    /// Sets the value using a caller-supplied equality test.
    ///
    /// Needed for handle types where upstream compares by reference (`IMediaPlayer`, `MusicLibrary`): [`Arc`] has no
    /// `PartialEq` for `dyn` targets, so the caller passes [`same_arc`] (or [`same_handle`] for `Option<Arc<_>>`).
    pub fn set_with_eq(&mut self, value: T, eq: impl FnOnce(&T, &T) -> bool) -> bool {
        if eq(&self.value, &value) {
            return false;
        }

        let Self {
            value: slot,
            listeners,
        } = self;
        let old = std::mem::replace(slot, value);
        for (_, listener) in listeners.iter_mut() {
            listener(&old, slot);
        }
        true
    }
}

impl<T: std::fmt::Debug> std::fmt::Debug for Property<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Property")
            .field("value", &self.value)
            .field("listeners", &self.listeners.len())
            .finish()
    }
}

impl<T: Clone> Clone for Property<T> {
    /// Clones the value but not the listeners: a copy is a fresh, unobserved property.
    fn clone(&self) -> Self {
        Self::new(self.value.clone())
    }
}

/// Reference equality for two [`Arc`] handles, the port's `EqualityComparer<T>.Default` for a C# class.
#[must_use]
pub fn same_arc<T: ?Sized>(left: &Arc<T>, right: &Arc<T>) -> bool {
    Arc::ptr_eq(left, right)
}

/// Reference equality for two optional handles: two `None`s are equal, one `None` never is.
#[must_use]
pub fn same_handle<T: ?Sized>(left: &Option<Arc<T>>, right: &Option<Arc<T>>) -> bool {
    match (left, right) {
        (Some(left), Some(right)) => Arc::ptr_eq(left, right),
        (None, None) => true,
        _ => false,
    }
}

/// Broadcasts a context's property changes and setting changes.
///
/// A context without a messenger (unit tests, early startup) still notifies its local listeners; it just has nobody
/// to broadcast to. That is the same shape as `ObservableRecipient(messenger ?? WeakReferenceMessenger.Default)` with
/// an empty messenger.
#[derive(Clone)]
pub struct ContextNotifier {
    id: ContextId,
    bus: Option<Rc<MessageBus>>,
}

impl ContextNotifier {
    /// Creates a notifier for a context that may or may not be attached to a bus.
    #[must_use]
    pub fn new(bus: Option<Rc<MessageBus>>) -> Self {
        Self {
            id: ContextId::new(),
            bus,
        }
    }

    /// A notifier with no bus, for isolated tests.
    #[must_use]
    pub fn detached() -> Self {
        Self::new(None)
    }

    /// This context's id.
    #[must_use]
    pub const fn id(&self) -> ContextId {
        self.id
    }

    /// The bus, when one is attached.
    #[must_use]
    pub fn bus(&self) -> Option<&Rc<MessageBus>> {
        self.bus.as_ref()
    }

    /// Broadcasts `PropertyChangedMessage<T>` (`[NotifyPropertyChangedRecipients]`).
    pub fn property_changed<T: Clone + 'static>(&self, property: &'static str, old: T, new: T) {
        if let Some(bus) = &self.bus {
            bus.broadcast(PropertyChangedMessage::new(self.id, property, old, new));
        }
    }

    /// Broadcasts `PropertyChangedMessage<T>` and `SettingChangedMessage<C, T>`.
    ///
    /// Settings contexts always send both; `C` is the settings-context type and acts as the routing key, which is
    /// how upstream's `SettingChangedMessage<TSelf, TValue>` reaches only the handlers interested in that domain.
    pub fn setting_changed<C: 'static, T: Clone + 'static>(&self, property: &'static str, old: T, new: T) {
        let Some(bus) = &self.bus else {
            return;
        };
        bus.broadcast(PropertyChangedMessage::new(
            self.id,
            property,
            old.clone(),
            new.clone(),
        ));
        bus.broadcast(crate::messages::SettingChangedMessage::<C, T>::new(
            self.id, property, old, new,
        ));
    }
}

impl std::fmt::Debug for ContextNotifier {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ContextNotifier")
            .field("id", &self.id)
            .field("attached", &self.bus.is_some())
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[test]
    fn set_reports_change_and_notifies_with_old_and_new() {
        let mut property = Property::new(10);
        let seen = Rc::new(RefCell::new(Vec::new()));
        let log = Rc::clone(&seen);
        let id = property.subscribe(move |old, new| log.borrow_mut().push((*old, *new)));

        assert!(property.set(20));
        assert_eq!(property.get(), &20);
        assert_eq!(*seen.borrow(), [(10, 20)]);

        // A no-op write is not a change and not a notification.
        assert!(!property.set(20));
        assert_eq!(*seen.borrow(), [(10, 20)]);

        assert!(property.unsubscribe(id));
        assert!(!property.unsubscribe(id));
        assert!(property.set(30));
        assert_eq!(
            *seen.borrow(),
            [(10, 20)],
            "unsubscribed listeners are not called"
        );
    }

    #[test]
    fn listeners_run_in_registration_order() {
        let mut property = Property::new(0_u8);
        let order = Rc::new(RefCell::new(Vec::new()));
        let first = Rc::clone(&order);
        property.subscribe(move |_, new| first.borrow_mut().push(format!("first:{new}")));
        let second = Rc::clone(&order);
        property.subscribe(move |_, new| second.borrow_mut().push(format!("second:{new}")));

        property.set(1);
        assert_eq!(*order.borrow(), ["first:1", "second:1"]);
    }

    #[test]
    fn handle_equality_is_by_pointer_not_value() {
        let first = Arc::new(1_u32);
        let same = Arc::clone(&first);
        let other = Arc::new(1_u32);

        assert!(same_arc(&first, &same));
        assert!(
            !same_arc(&first, &other),
            "equal values are still different handles"
        );
        assert!(same_handle(&Some(Arc::clone(&first)), &Some(same)));
        assert!(!same_handle(&Some(Arc::clone(&first)), &Some(other)));
        assert!(same_handle::<u32>(&None, &None));
        assert!(!same_handle::<u32>(&None, &Some(Arc::new(2))));
    }

    #[test]
    fn set_with_eq_uses_the_supplied_comparison() {
        let first = Arc::new("a".to_string());
        let same = Arc::clone(&first);
        let equal_value = Arc::new("a".to_string());
        let mut property = Property::new(Some(first));

        assert!(!property.set_with_eq(Some(same), same_handle));
        assert!(property.set_with_eq(Some(equal_value), same_handle));
    }

    #[test]
    fn context_ids_are_unique_and_detached_notifiers_still_have_an_id() {
        let first = ContextId::new();
        let second = ContextId::new();
        assert_ne!(first, second);
        assert_eq!(first.get() + 1, second.get());

        let notifier = ContextNotifier::detached();
        assert!(notifier.bus().is_none());
        // No bus: broadcasting is a no-op, not a panic.
        notifier.property_changed("Value", 1_i32, 2_i32);
    }

    #[test]
    fn clone_drops_listeners() {
        let mut property = Property::new(1_i32);
        property.subscribe(|_, _| {});
        let copy = property.clone();
        assert_eq!(copy.get(), &1);
        assert_eq!(copy.listener_count(), 0);
        assert_eq!(property.listener_count(), 1);
    }

    #[test]
    fn property_changed_broadcasts_type_and_sender() {
        let bus = Rc::new(MessageBus::new());
        let notifier = ContextNotifier::new(Some(Rc::clone(&bus)));
        let received = Rc::new(std::cell::RefCell::new(Vec::new()));
        let recorder = Rc::clone(&received);
        let _subscription = bus.subscribe(move |message: &mut PropertyChangedMessage<i32>| {
            recorder.borrow_mut().push(message.clone());
        });

        notifier.property_changed("Value", 1, 2);

        let seen = received.borrow();
        assert_eq!(seen.len(), 1);
        assert_eq!(seen[0].sender, notifier.id());
        assert_eq!(seen[0].property, "Value");
        assert_eq!((seen[0].old, seen[0].new), (1, 2));
    }

    #[test]
    fn setting_changed_broadcasts_property_and_typed_setting_messages() {
        let bus = Rc::new(MessageBus::new());
        let notifier = ContextNotifier::new(Some(Rc::clone(&bus)));
        let properties = Rc::new(std::cell::RefCell::new(0_u32));
        let settings = Rc::new(std::cell::RefCell::new(0_u32));
        let property_counter = Rc::clone(&properties);
        let setting_counter = Rc::clone(&settings);
        let _a = bus.subscribe(move |_message: &mut PropertyChangedMessage<bool>| {
            *property_counter.borrow_mut() += 1;
        });
        let _b = bus.subscribe(
            move |_message: &mut crate::messages::SettingChangedMessage<DummyContext, bool>| {
                *setting_counter.borrow_mut() += 1;
            },
        );
        let _other_domain = bus.subscribe(
            |_message: &mut crate::messages::SettingChangedMessage<OtherContext, bool>| {
                panic!("wrong domain")
            },
        );

        notifier.setting_changed::<DummyContext, bool>("Flag", false, true);

        assert_eq!(*properties.borrow(), 1);
        assert_eq!(*settings.borrow(), 1);
    }

    struct DummyContext;
    struct OtherContext;
}
