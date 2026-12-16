//! Typed message bus.
//!
//! Upstream uses `CommunityToolkit.Mvvm`'s `WeakReferenceMessenger`: recipients register by message type, `Send`
//! dispatches synchronously to every recipient, and the return value of `Send` is the message itself — which is how
//! request messages hand their reply back (`messenger.Send(new QueueRequestMessage())` returns the message whose
//! `Response` the caller reads).
//!
//! The port keeps that model with four kinds of message, because upstream's four base classes behave differently and
//! collapsing them would lose a distinction the call sites depend on:
//!
//! | Upstream base | Port trait | Send returns |
//! |---|---|---|
//! | `ValueChangedMessage<T>` | plain [`Message`] with a `value` field | the recipient count |
//! | `RequestMessage<T>` | [`RequestMessage`] | `Option<T>` |
//! | `AsyncRequestMessage<T>` | [`AsyncRequestMessage`] | an [`AsyncRequestHandle`] |
//! | `CollectionRequestMessage<T>` | [`CollectionRequestMessage`] | `Vec<T>` |
//!
//! Three deliberate differences from `WeakReferenceMessenger`:
//!
//! - **Registration is a guard, not a weak reference.** C# recipients are objects and the messenger keeps them
//!   weakly; Rust closures have no identity to hold weakly. [`Subscription`] unregisters on drop, so a recipient's
//!   lifetime still bounds its registration — the same guarantee, made explicit in the type.
//! - **Dispatch order is registration order, across all recipients of a type.** `WeakReferenceMessenger` promises
//!   nothing. Upstream code does not depend on an order, but a deterministic one makes tests readable.
//! - **Handlers may send further messages.** The registry is not borrowed while a handler runs, so a handler can
//!   broadcast (a context write inside a handler is the normal case). Re-entering *the same* handler would panic
//!   (`RefCell`), where upstream would recurse forever; nothing upstream does that.
//!
//! # Threading
//!
//! The bus is **confined to one thread** (the UI thread) and is deliberately not `Send`/`Sync`. That is what lets a
//! message carry a non-`Send` payload — a `MediaViewModel`, a play-queue slot, an `Arc<dyn IMediaPlayer>` — which is
//! unavoidable once view models exist, because their observable properties are `&mut self` state (ADR-R4
//! single-writer contexts).
//!
//! Work on background threads therefore never touches the bus directly: it hands a `Send` closure to the
//! [`Dispatcher`](crate::dispatch::Dispatcher), which the UI loop runs, and the closure broadcasts from there. That is
//! the same hop upstream performs with `DispatcherQueue.TryEnqueue`.
//!
//! The one piece that does cross threads is the answer to an async request: [`ReplySlot`] is `Send`/`Sync` for `Send`
//! replies, so a dialog can be shown on the UI thread while the requesting background thread blocks in
//! [`AsyncRequestHandle::wait_timeout`].

use std::any::{Any, TypeId};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::{Rc, Weak};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use crate::state::ContextId;

/// Marker for a type that can travel on the bus.
///
/// Blanket-implemented for every `'static` type: the message *type* is the routing key, so there is nothing else to
/// declare. A consequence is that any value can be broadcast; the bus cannot tell a message from a stray integer, and
/// neither can `WeakReferenceMessenger`.
pub trait Message: 'static {}

impl<T: 'static> Message for T {}

/// A `PropertyChangedMessage<T>` from `CommunityToolkit.Mvvm.Messaging.Messages`.
///
/// Sent when a context property marked `[NotifyPropertyChangedRecipients]` changes. Upstream's `Sender` is the context
/// object; the port uses its [`ContextId`], because a message must not borrow the context and the identity is all a
/// recipient needs (it is compared, never dereferenced).
///
/// Local observers that want the context itself do not use this message — they subscribe to the property directly
/// (`Property::subscribe`), which is what `context.PropertyChanged += …` does upstream.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PropertyChangedMessage<T> {
    /// The context that owns the property.
    pub sender: ContextId,
    /// The C# property name (`"Music"`, `"ViewMode"`, …).
    pub property: &'static str,
    /// The value before the change.
    pub old: T,
    /// The value after the change.
    pub new: T,
}

impl<T> PropertyChangedMessage<T> {
    /// Creates a message from its parts.
    #[must_use]
    pub const fn new(sender: ContextId, property: &'static str, old: T, new: T) -> Self {
        Self {
            sender,
            property,
            old,
            new,
        }
    }
}

/// A message whose recipient computes one answer (`RequestMessage<T>`).
///
/// The recipient calls [`RequestMessage::set_response`]; the bus returns it. A request nobody answered yields
/// `None`, which is upstream's `HasReceivedResponse == false`.
pub trait RequestMessage: Message {
    /// The reply type.
    type Response;

    /// Stores the reply. A second reply overwrites the first, like `RequestMessage<T>.Reply`.
    fn set_response(&mut self, value: Self::Response);

    /// Takes the stored reply, if any.
    fn take_response(&mut self) -> Option<Self::Response>;
}

/// A message whose recipient answers later (`AsyncRequestMessage<T>`).
///
/// Upstream's `Reply(Task<T>)` both claims the request and supplies the eventual value. The port splits those:
/// [`claim`](Self::claim) marks "a recipient will answer", and the answer arrives through the [`ReplySlot`] —
/// either immediately via [`reply`](Self::reply) or out of band from the UI, which holds a clone of the slot.
/// Splitting them is what lets `VlcDialogHandler`'s `if (!request.HasReceivedResponse) dismiss()` still mean
/// "nobody is going to show a dialog".
pub trait AsyncRequestMessage: Message {
    /// The reply type.
    type Response: Send + 'static;

    /// Marks that a recipient has taken responsibility for answering.
    fn claim(&mut self);

    /// Supplies the answer.
    fn reply(&mut self, value: Self::Response);

    /// The shared reply slot, for recipients that answer out of band.
    fn slot(&self) -> &ReplySlot<Self::Response>;
}

/// A message that collects one item per recipient (`CollectionRequestMessage<T>`).
pub trait CollectionRequestMessage: Message {
    /// What each recipient contributes.
    type Item;

    /// Records one recipient's contribution.
    fn add(&mut self, item: Self::Item);

    /// The collected contributions, in registration order.
    fn into_items(self) -> Vec<Self::Item>;
}

/// The answer slot of an [`AsyncRequestMessage`].
///
/// Cloning shares the slot, so a recipient can hand a clone to the UI thread and reply from there. `T` is stored
/// behind a `Mutex` and a waiting caller parks on a `Condvar`; there is no async runtime involved, which is why the
/// waiting API is `wait_timeout` rather than `await`.
#[derive(Debug)]
pub struct ReplySlot<T> {
    state: Arc<ReplyState<T>>,
}

#[derive(Debug)]
struct ReplyState<T> {
    claimed: AtomicBool,
    value: Mutex<Option<T>>,
    ready: Condvar,
}

impl<T> Clone for ReplySlot<T> {
    fn clone(&self) -> Self {
        Self {
            state: Arc::clone(&self.state),
        }
    }
}

impl<T> ReplySlot<T> {
    /// Creates an empty slot.
    #[must_use]
    pub fn new() -> Self {
        Self {
            state: Arc::new(ReplyState {
                claimed: AtomicBool::new(false),
                value: Mutex::new(None),
                ready: Condvar::new(),
            }),
        }
    }

    /// Marks that some recipient will answer.
    pub fn claim(&self) {
        self.state.claimed.store(true, Ordering::Release);
    }

    /// Whether any recipient has claimed the request (upstream `HasReceivedResponse`).
    #[must_use]
    pub fn is_claimed(&self) -> bool {
        self.state.claimed.load(Ordering::Acquire)
    }

    /// Stores the answer and wakes any waiter.
    ///
    /// Claiming is implicit: a recipient that answers has obviously taken the request.
    pub fn reply(&self, value: T) {
        self.claim();
        let mut slot = lock(&self.state.value);
        *slot = Some(value);
        drop(slot);
        self.state.ready.notify_all();
    }

    /// Takes the answer if it has already arrived.
    pub fn try_take(&self) -> Option<T> {
        lock(&self.state.value).take()
    }

    /// Whether an answer is available.
    #[must_use]
    pub fn is_answered(&self) -> bool {
        lock(&self.state.value).is_some()
    }

    /// Waits up to `timeout` for the answer, consuming it.
    ///
    /// `None` means "no answer within the timeout", never "answered with nothing": `T` may itself be an `Option`.
    pub fn wait_timeout(&self, timeout: Duration) -> Option<T> {
        let deadline = Instant::now() + timeout;
        let mut slot = lock(&self.state.value);
        loop {
            if let Some(value) = slot.take() {
                return Some(value);
            }
            let now = Instant::now();
            if now >= deadline {
                return None;
            }
            let (guard, _) = self
                .state
                .ready
                .wait_timeout(slot, deadline - now)
                .unwrap_or_else(PoisonError::into_inner);
            slot = guard;
        }
    }
}

impl<T> Default for ReplySlot<T> {
    fn default() -> Self {
        Self::new()
    }
}

/// What [`MessageBus::send_async_request`] returns.
///
/// Mirrors upstream's use: check [`is_claimed`](Self::is_claimed) to know whether anyone will answer, then wait for
/// the value. Dropping the handle leaves the slot alive while a recipient still holds a clone.
#[derive(Debug)]
pub struct AsyncRequestHandle<T> {
    slot: ReplySlot<T>,
}

impl<T> AsyncRequestHandle<T> {
    /// Whether a recipient claimed the request.
    #[must_use]
    pub fn is_claimed(&self) -> bool {
        self.slot.is_claimed()
    }

    /// Whether the answer is already available.
    #[must_use]
    pub fn is_answered(&self) -> bool {
        self.slot.is_answered()
    }

    /// Takes the answer if it has already arrived.
    pub fn try_take(&self) -> Option<T> {
        self.slot.try_take()
    }

    /// Waits up to `timeout` for the answer.
    pub fn wait_timeout(&self, timeout: Duration) -> Option<T> {
        self.slot.wait_timeout(timeout)
    }

    /// The underlying slot, for callers that keep listening after the handle is dropped.
    #[must_use]
    pub fn slot(&self) -> &ReplySlot<T> {
        &self.slot
    }
}

/// A registered handler.
///
/// `Rc<RefCell<…>>` rather than `Arc<Mutex<…>>`: the bus is thread-confined, so the shared handle only needs to
/// survive the registry borrow being released before dispatch. `RefCell` also turns accidental same-handler
/// re-entrancy into a panic instead of a deadlock.
type ErasedHandler<'a> = dyn FnMut(&mut dyn Any) + 'a;
type Handler = Rc<RefCell<Box<ErasedHandler<'static>>>>;

struct Entry {
    id: u64,
    handler: Handler,
}

#[derive(Default)]
struct Registry {
    handlers: HashMap<TypeId, Vec<Entry>>,
    next_id: u64,
}

/// A typed, synchronous message bus.
///
/// One per application (wired in P1-B3), shared as `Rc<MessageBus>`. Recipients register with
/// [`subscribe`](Self::subscribe) and keep the returned [`Subscription`]; dropping it unregisters.
#[derive(Default)]
pub struct MessageBus {
    /// Shared with subscriptions, so a `Subscription` can unregister without a back-pointer to the bus.
    registry: Rc<RefCell<Registry>>,
}

impl MessageBus {
    /// Creates an empty bus.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a handler for `M` and returns its subscription guard.
    ///
    /// The handler runs for every `M` sent after registration, in registration order. It may send further messages,
    /// including messages of its own type.
    pub fn subscribe<M: Message>(&self, mut handler: impl FnMut(&mut M) + 'static) -> Subscription {
        let mut registry = self.registry.borrow_mut();
        registry.next_id += 1;
        let id = registry.next_id;
        let wrapped: Box<ErasedHandler<'static>> = Box::new(move |any: &mut dyn Any| {
            // The bus only ever dispatches a handler with the type it was registered under.
            if let Some(message) = any.downcast_mut::<M>() {
                handler(message);
            }
        });
        registry
            .handlers
            .entry(TypeId::of::<M>())
            .or_default()
            .push(Entry {
                id,
                handler: Rc::new(RefCell::new(wrapped)),
            });
        drop(registry);

        Subscription {
            registry: Rc::downgrade(&self.registry),
            message: TypeId::of::<M>(),
            id,
        }
    }

    /// Sends `message` to every recipient of its type.
    ///
    /// Returns how many recipients ran, which is what tests assert on; production callers ignore it.
    pub fn broadcast<M: Message>(&self, mut message: M) -> usize {
        let handlers = self.handlers_for(TypeId::of::<M>());
        for handler in &handlers {
            invoke(handler, &mut message);
        }
        handlers.len()
    }

    /// Sends a request and returns the recipient's answer, if any.
    pub fn send_request<M: RequestMessage>(&self, mut message: M) -> Option<M::Response> {
        let handlers = self.handlers_for(TypeId::of::<M>());
        for handler in &handlers {
            invoke(handler, &mut message);
        }
        message.take_response()
    }

    /// Sends an async request and returns its handle.
    ///
    /// The slot is cloned out before dispatch so the handle outlives the message value.
    pub fn send_async_request<M: AsyncRequestMessage>(
        &self,
        mut message: M,
    ) -> AsyncRequestHandle<M::Response> {
        let slot = message.slot().clone();
        let handlers = self.handlers_for(TypeId::of::<M>());
        for handler in &handlers {
            invoke(handler, &mut message);
        }
        AsyncRequestHandle { slot }
    }

    /// Sends a collection request and returns every contribution, in registration order.
    pub fn send_collection<M: CollectionRequestMessage>(&self, mut message: M) -> Vec<M::Item> {
        let handlers = self.handlers_for(TypeId::of::<M>());
        for handler in &handlers {
            invoke(handler, &mut message);
        }
        message.into_items()
    }

    /// The number of handlers registered for `M`.
    #[must_use]
    pub fn recipient_count<M: Message>(&self) -> usize {
        self.registry
            .borrow()
            .handlers
            .get(&TypeId::of::<M>())
            .map_or(0, Vec::len)
    }

    /// The total number of registrations across every message type, for leak tests.
    #[must_use]
    pub fn registration_count(&self) -> usize {
        self.registry.borrow().handlers.values().map(Vec::len).sum()
    }

    /// A `'static` sender that does not keep the bus alive.
    ///
    /// A handler that re-sends messages should capture this rather than an `Rc<MessageBus>`: the bus owns the
    /// handlers, so a handler holding a strong `Rc` to its own bus would leak the pair.
    #[must_use]
    pub fn sender(self: &Rc<Self>) -> MessageSender {
        MessageSender(Rc::downgrade(self))
    }

    fn handlers_for(&self, message: TypeId) -> Vec<Handler> {
        self.registry
            .borrow()
            .handlers
            .get(&message)
            .map(|entries| entries.iter().map(|entry| Rc::clone(&entry.handler)).collect())
            .unwrap_or_default()
    }
}

/// A `'static` handle that sends messages without owning the bus.
#[derive(Clone, Debug)]
pub struct MessageSender(Weak<MessageBus>);

impl MessageSender {
    /// Sends a message; a no-op once the bus is gone.
    pub fn broadcast<M: Message>(&self, message: M) -> usize {
        self.0.upgrade().map_or(0, |bus| bus.broadcast(message))
    }

    /// Sends a request; `None` once the bus is gone.
    pub fn send_request<M: RequestMessage>(&self, message: M) -> Option<M::Response> {
        self.0.upgrade().and_then(|bus| bus.send_request(message))
    }

    /// Sends an async request; an unanswered handle once the bus is gone.
    pub fn send_async_request<M: AsyncRequestMessage>(&self, message: M) -> AsyncRequestHandle<M::Response> {
        match self.0.upgrade() {
            Some(bus) => bus.send_async_request(message),
            None => AsyncRequestHandle {
                slot: message.slot().clone(),
            },
        }
    }

    /// Whether the bus is still alive.
    #[must_use]
    pub fn is_connected(&self) -> bool {
        self.0.strong_count() > 0
    }
}

/// A registration guard: dropping it unregisters the handler.
///
/// Holding the guard in the recipient's struct is what bounds the registration by the recipient's lifetime.
#[derive(Debug)]
pub struct Subscription {
    registry: Weak<RefCell<Registry>>,
    message: TypeId,
    id: u64,
}

impl Subscription {
    /// Unregisters now instead of at drop.
    pub fn unsubscribe(self) {
        // `Drop` does the work; this exists so call sites can be explicit about intent.
    }
}

impl Drop for Subscription {
    fn drop(&mut self) {
        let Some(registry) = self.registry.upgrade() else {
            return;
        };
        // `try_borrow_mut`: a subscription dropped from inside a handler still runs while dispatch holds no
        // registry borrow, but a subscription dropped by a *registry* callback must not panic.
        let Ok(mut registry) = registry.try_borrow_mut() else {
            return;
        };
        if let Some(entries) = registry.handlers.get_mut(&self.message) {
            entries.retain(|entry| entry.id != self.id);
            if entries.is_empty() {
                registry.handlers.remove(&self.message);
            }
        }
    }
}

impl std::fmt::Debug for MessageBus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let registry = self.registry.borrow();
        f.debug_struct("MessageBus")
            .field("message_types", &registry.handlers.len())
            .field(
                "registrations",
                &registry.handlers.values().map(Vec::len).sum::<usize>(),
            )
            .finish()
    }
}

/// Locks a mutex, recovering from poisoning.
///
/// A panicking waiter or replier must not permanently disable a reply slot (there is no equivalent failure mode in
/// `WeakReferenceMessenger`, which has no lock). Recovering keeps later waits working; panicking on every subsequent
/// call would turn one bug into a dead application.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn invoke<M: Message>(handler: &Handler, message: &mut M) {
    let mut guard = handler.borrow_mut();
    let callback: &mut ErasedHandler<'static> = &mut **guard;
    callback(message);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    #[test]
    fn broadcast_reaches_every_recipient_in_registration_order() {
        let bus = MessageBus::new();
        let order = Rc::new(RefCell::new(Vec::new()));

        let first = Rc::clone(&order);
        let _one =
            bus.subscribe(move |message: &mut u32| first.borrow_mut().push(format!("first:{message}")));
        let second = Rc::clone(&order);
        let _two =
            bus.subscribe(move |message: &mut u32| second.borrow_mut().push(format!("second:{message}")));

        assert_eq!(bus.broadcast(7_u32), 2);
        assert_eq!(*order.borrow(), ["first:7", "second:7"]);
        assert_eq!(bus.recipient_count::<u32>(), 2);
    }

    #[test]
    fn only_recipients_of_the_sent_type_run() {
        let bus = MessageBus::new();
        let hits = Arc::new(AtomicUsize::new(0));
        let counter = Arc::clone(&hits);
        let _subscription = bus.subscribe(move |_: &mut String| {
            counter.fetch_add(1, Ordering::Relaxed);
        });

        assert_eq!(bus.broadcast(1_u8), 0, "no u8 recipients");
        assert_eq!(bus.broadcast("text".to_string()), 1);
        assert_eq!(hits.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn dropping_the_subscription_unregisters() {
        let bus = MessageBus::new();
        let hits = Arc::new(AtomicUsize::new(0));
        let counter = Arc::clone(&hits);
        let subscription = bus.subscribe(move |_: &mut u32| {
            counter.fetch_add(1, Ordering::Relaxed);
        });

        assert_eq!(bus.broadcast(1_u32), 1);
        drop(subscription);
        assert_eq!(bus.broadcast(2_u32), 0);
        assert_eq!(hits.load(Ordering::Relaxed), 1);
        assert_eq!(bus.registration_count(), 0);
    }

    #[test]
    fn unsubscribe_is_explicit_and_idempotent_with_drop() {
        let bus = MessageBus::new();
        let subscription = bus.subscribe(|_: &mut u32| {});
        assert_eq!(bus.registration_count(), 1);
        subscription.unsubscribe();
        assert_eq!(bus.registration_count(), 0);
    }

    /// A minimal request message, since the real ones live in `crate::messages`.
    struct PingRequest {
        payload: u8,
        response: Option<u16>,
    }

    impl RequestMessage for PingRequest {
        type Response = u16;

        fn set_response(&mut self, value: Self::Response) {
            self.response = Some(value);
        }

        fn take_response(&mut self) -> Option<Self::Response> {
            self.response.take()
        }
    }

    #[test]
    fn request_returns_the_recipients_answer_or_none() {
        let bus = MessageBus::new();
        let _subscription = bus.subscribe(|request: &mut PingRequest| {
            request.set_response(u16::from(request.payload) * 2);
        });

        let answer = bus.send_request(PingRequest {
            payload: 21,
            response: None,
        });
        assert_eq!(answer, Some(42));

        // An unanswered request is `None`, which is upstream's `HasReceivedResponse == false`.
        let lonely = MessageBus::new().send_request(PingRequest {
            payload: 1,
            response: None,
        });
        assert_eq!(lonely, None);
    }

    struct DialogRequest {
        slot: ReplySlot<String>,
    }

    impl AsyncRequestMessage for DialogRequest {
        type Response = String;

        fn claim(&mut self) {
            self.slot.claim();
        }

        fn reply(&mut self, value: Self::Response) {
            self.slot.reply(value);
        }

        fn slot(&self) -> &ReplySlot<Self::Response> {
            &self.slot
        }
    }

    #[test]
    fn async_request_can_be_answered_inline() {
        let bus = MessageBus::new();
        let _subscription = bus.subscribe(|request: &mut DialogRequest| {
            request.reply("typed".to_string());
        });

        let handle = bus.send_async_request(DialogRequest {
            slot: ReplySlot::new(),
        });
        assert!(handle.is_claimed());
        assert!(handle.is_answered());
        assert_eq!(handle.try_take().as_deref(), Some("typed"));
    }

    #[test]
    fn async_request_can_be_answered_out_of_band() {
        let bus = MessageBus::new();
        // A recipient that claims now and answers later, like a dialog on the UI thread. The slot is `Send`, so the
        // answer may come from another thread even though the bus itself is confined.
        let _subscription = bus.subscribe(|request: &mut DialogRequest| {
            // Claim on the UI thread, as a dialog that opened would, then answer from wherever the user clicks.
            request.claim();
            let slot = request.slot().clone();
            std::thread::spawn(move || slot.reply("from the UI".to_string()));
        });

        let handle = bus.send_async_request(DialogRequest {
            slot: ReplySlot::new(),
        });
        assert!(handle.is_claimed());
        assert_eq!(
            handle.wait_timeout(Duration::from_secs(5)).as_deref(),
            Some("from the UI")
        );
    }

    #[test]
    fn unclaimed_async_request_times_out() {
        let bus = MessageBus::new();
        let handle = bus.send_async_request(DialogRequest {
            slot: ReplySlot::new(),
        });
        assert!(!handle.is_claimed(), "nobody registered");
        assert_eq!(handle.wait_timeout(Duration::from_millis(20)), None);
    }

    struct SuspendRequest {
        tasks: Vec<u32>,
    }

    impl CollectionRequestMessage for SuspendRequest {
        type Item = u32;

        fn add(&mut self, item: Self::Item) {
            self.tasks.push(item);
        }

        fn into_items(self) -> Vec<Self::Item> {
            self.tasks
        }
    }

    #[test]
    fn collection_request_collects_one_item_per_recipient() {
        let bus = MessageBus::new();
        let _a = bus.subscribe(|request: &mut SuspendRequest| request.add(1));
        let _b = bus.subscribe(|request: &mut SuspendRequest| request.add(2));

        assert_eq!(bus.send_collection(SuspendRequest { tasks: Vec::new() }), [1, 2]);
    }

    #[test]
    fn handlers_can_send_other_messages() {
        let bus = Rc::new(MessageBus::new());
        let seen = Rc::new(RefCell::new(Vec::new()));

        // A handler that broadcasts on the same bus: the registry must not be borrowed during dispatch.
        let sender = bus.sender();
        let _outer = bus.subscribe(move |value: &mut u32| {
            sender.broadcast(format!("relayed {value}"));
        });
        let recorder = Rc::clone(&seen);
        let _inner = bus.subscribe(move |text: &mut String| recorder.borrow_mut().push(text.clone()));

        bus.broadcast(5_u32);
        assert_eq!(*seen.borrow(), ["relayed 5"]);
    }

    #[test]
    fn sender_stops_working_when_the_bus_is_dropped() {
        let bus = Rc::new(MessageBus::new());
        let sender = bus.sender();
        assert!(sender.is_connected());
        assert_eq!(sender.broadcast(1_u8), 0);

        drop(bus);
        assert!(!sender.is_connected());
        assert_eq!(sender.broadcast(2_u8), 0, "a dead bus is a no-op, not a panic");
    }

    #[test]
    fn a_panicking_handler_does_not_disable_the_bus() {
        let bus = MessageBus::new();
        let hits = Arc::new(AtomicUsize::new(0));
        let counter = Arc::clone(&hits);
        let _ok = bus.subscribe(move |_: &mut u32| {
            counter.fetch_add(1, Ordering::Relaxed);
        });
        let armed = Rc::new(std::cell::Cell::new(true));
        let trigger = Rc::clone(&armed);
        let _boom = bus.subscribe(move |_: &mut u32| {
            if trigger.replace(false) {
                panic!("handler bug");
            }
        });

        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| bus.broadcast(1_u32)));
        assert!(result.is_err(), "the panic still propagates to the sender");

        // Later sends work: the handler borrows were released during unwinding. The second recipient was not
        // reached on the panicking send, so it runs once on the next one.
        assert_eq!(bus.broadcast(2_u32), 2);
        assert_eq!(hits.load(Ordering::Relaxed), 2);
    }

    #[test]
    fn reply_slot_clone_shares_the_answer() {
        let slot = ReplySlot::new();
        let clone = slot.clone();
        slot.reply(9_u8);
        assert_eq!(clone.try_take(), Some(9));
        assert_eq!(slot.try_take(), None, "the answer is consumed once");
    }
}
