//! The synchronous UI dispatcher abstraction.
//!
//! Upstream marshals work onto the UI thread with `Windows.System.DispatcherQueue`: `TryEnqueue` posts a
//! `DispatcherQueueHandler`, and the extension method `TryExecuteOrEnqueue` runs the handler inline when the caller
//! is already on the UI thread. ADR-0003 constrains that queue to **synchronous UI state marshalling** — nothing
//! awaits, and no background thread blocks on the UI thread.
//!
//! The port keeps both operations:
//!
//! - [`Dispatcher::try_enqueue`] posts a closure to run on the UI thread later (the winit user-event proxy in
//!   `screenbox-app`, P7-B1).
//! - [`DispatcherExt::try_execute_or_enqueue`] is the `TryExecuteOrEnqueue` extension: run inline if the caller is on
//!   the UI thread, otherwise enqueue.
//!
//! # Sync-only API
//!
//! A closure handed to the dispatcher is `FnOnce() + 'static` — a plain synchronous call, not a future. There is no
//! `async` variant to call by accident: background operations that need to await live in coordinator/service futures,
//! and only their *state updates* come through here. (This is the plan's "no `async` closure accepted by the
//! dispatcher API" gate, and it is a property of the signature, not a convention.)
//!
//! # Threading
//!
//! Enqueued closures are `Send` because they cross from a worker thread to the UI thread. Results of the work can be
//! handed back through a channel the caller owns (e.g. `std::sync::mpsc`), which keeps the dispatcher free of any
//! future or response type.
//!
//! [`TestDispatcher`] is the deterministic queue for tests: nothing runs until its `run_pending` is called, so
//! ordering, nesting, cancellation and "deferred until idle" behaviour are exact.
//!
//! [`TestDispatcher`]: crate::testing::TestDispatcher

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

/// A handle to the UI thread's work queue.
///
/// Concrete dispatchers are cheap to clone and every clone refers to the same queue; the trait itself is not
/// `Clone` so it can be held as `Arc<dyn Dispatcher>` in [`AppServices`](crate::runtime::registry::AppServices).
/// Implementations must be safe to call from any thread.
pub trait Dispatcher: Send + Sync + 'static {
    /// Posts `work` to run on the UI thread.
    ///
    /// Returns `false` when the queue no longer accepts work (the UI thread has shut down), which is upstream
    /// `TryEnqueue`'s return value.
    fn try_enqueue(&self, work: Box<dyn FnOnce() + Send + 'static>) -> bool;

    /// Whether the calling thread is the dispatcher's thread (`DispatcherQueue.HasThreadAccess`).
    fn has_thread_access(&self) -> bool;
}

/// The `DispatcherQueueExtensions.TryExecuteOrEnqueue` extension: run `work` inline when the caller is on the
/// dispatcher's thread, otherwise enqueue it.
///
/// A separate trait because the generic `work` parameter would stop [`Dispatcher`] from being dyn-compatible; it is
/// blanket-implemented for every dispatcher, including `dyn Dispatcher`.
pub trait DispatcherExt {
    /// Runs `work` now if the caller is on the dispatcher's thread, otherwise enqueues it.
    ///
    /// Returns `false` only when the work had to be enqueued and the queue rejected it.
    fn try_execute_or_enqueue(&self, work: impl FnOnce() + Send + 'static) -> bool;
}

impl<T: Dispatcher + ?Sized> DispatcherExt for T {
    fn try_execute_or_enqueue(&self, work: impl FnOnce() + Send + 'static) -> bool {
        if self.has_thread_access() {
            work();
            true
        } else {
            self.try_enqueue(Box::new(work))
        }
    }
}

/// A dispatcher that has been shut down: nothing is accepted and nothing runs.
///
/// Useful as the "UI thread is gone" state during teardown, when a late worker thread still tries to post an update.
#[derive(Clone, Debug, Default)]
pub struct ClosedDispatcher;

impl Dispatcher for ClosedDispatcher {
    fn try_enqueue(&self, _work: Box<dyn FnOnce() + Send + 'static>) -> bool {
        false
    }

    fn has_thread_access(&self) -> bool {
        false
    }
}

/// The channel the winit event loop drives in `screenbox-app` (P7-B1).
///
/// The UI loop holds the receiver side: each poll drains the queue and runs the closures on the UI thread. This type
/// is the sender half; it is what worker threads clone to post state updates. It is deliberately tiny so the UI
/// crate never needs a dependency on `screenbox-core`: `screenbox-app` wraps its `EventLoopProxy` in a type that
/// implements [`Dispatcher`].
///
/// `has_thread_access` is supplied by the owner (a thread id captured when the loop started), so
/// `try_execute_or_enqueue` runs inline on the UI thread exactly like the WinRT extension.
#[derive(Clone)]
pub struct ThreadDispatcher {
    /// The thread the UI loop runs on.
    ui_thread: std::thread::ThreadId,
    /// `false` once the UI loop has exited.
    open: Arc<AtomicBool>,
    /// The post operation. Returns `false` when the loop is gone.
    post: Arc<Post>,
}

/// The post operation a [`ThreadDispatcher`] hands closures to.
type Post = dyn Fn(Box<dyn FnOnce() + Send + 'static>) -> bool + Send + Sync + 'static;

impl ThreadDispatcher {
    /// Builds a dispatcher bound to the calling thread.
    ///
    /// `post` must arrange for the closure to run on that thread and return `false` if it no longer can.
    /// The dispatcher closes itself when [`close`](Self::close) is called or when the returned guard is dropped.
    #[must_use]
    pub fn new(
        post: impl Fn(Box<dyn FnOnce() + Send + 'static>) -> bool + Send + Sync + 'static,
    ) -> (Self, DispatcherGuard) {
        let open = Arc::new(AtomicBool::new(true));
        let dispatcher = Self {
            ui_thread: std::thread::current().id(),
            open: Arc::clone(&open),
            post: Arc::new(post),
        };
        (dispatcher, DispatcherGuard { open })
    }

    /// Marks the UI loop as gone; later posts are rejected.
    pub fn close(&self) {
        self.open.store(false, Ordering::Release);
    }
}

impl Dispatcher for ThreadDispatcher {
    fn try_enqueue(&self, work: Box<dyn FnOnce() + Send + 'static>) -> bool {
        if !self.open.load(Ordering::Acquire) {
            return false;
        }
        (self.post)(work)
    }

    fn has_thread_access(&self) -> bool {
        std::thread::current().id() == self.ui_thread
    }
}

/// Keeps a [`ThreadDispatcher`] open; dropping it closes the dispatcher.
pub struct DispatcherGuard {
    open: Arc<AtomicBool>,
}

impl DispatcherGuard {
    /// Closes the dispatcher now.
    pub fn close(&self) {
        self.open.store(false, Ordering::Release);
    }
}

impl Drop for DispatcherGuard {
    fn drop(&mut self) {
        self.open.store(false, Ordering::Release);
    }
}

impl std::fmt::Debug for ThreadDispatcher {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ThreadDispatcher")
            .field("ui_thread", &self.ui_thread)
            .field("open", &self.open.load(Ordering::Relaxed))
            .finish_non_exhaustive()
    }
}

/// A dispatcher that runs every closure inline on the calling thread.
///
/// For code paths that have no UI thread (headless tests of a coordinator that only uses the dispatcher to hop
/// threads) and as the default before a shell exists. It is honest about what it is: `has_thread_access` is always
/// `true`, so `try_execute_or_enqueue` runs immediately.
#[derive(Clone, Copy, Debug, Default)]
pub struct InlineDispatcher;

impl Dispatcher for InlineDispatcher {
    fn try_enqueue(&self, work: Box<dyn FnOnce() + Send + 'static>) -> bool {
        work();
        true
    }

    fn has_thread_access(&self) -> bool {
        true
    }
}

/// A shared queue behind a dispatcher, exposed for the app's event-loop integration and tests.
///
/// The UI loop calls [`drain`](Self::drain) to run everything currently queued. Closures enqueued *by* a closure are
/// appended and run in the same drain, in FIFO order — the same "nested invoke runs after the current one, not
/// recursively" rule as `TryEnqueue`.
#[derive(Clone, Default)]
pub struct QueueDispatcher {
    queue: Arc<Mutex<QueueState>>,
    ui_thread: Option<std::thread::ThreadId>,
}

#[derive(Default)]
struct QueueState {
    pending: std::collections::VecDeque<Box<dyn FnOnce() + Send + 'static>>,
    closed: bool,
}

impl QueueDispatcher {
    /// Creates an open dispatcher that considers the calling thread the UI thread.
    #[must_use]
    pub fn on_current_thread() -> Self {
        Self {
            queue: Arc::new(Mutex::new(QueueState::default())),
            ui_thread: Some(std::thread::current().id()),
        }
    }

    /// Creates a dispatcher with no owning thread; `has_thread_access` is then always `false`, so every
    /// `try_execute_or_enqueue` enqueues.
    #[must_use]
    pub fn detached() -> Self {
        Self::default()
    }

    /// Runs queued closures in FIFO order until the queue is empty.
    ///
    /// Returns how many closures ran. A closure that panics propagates the panic; the remaining closures stay queued.
    pub fn drain(&self) -> usize {
        let mut ran = 0;
        loop {
            let next = {
                let mut state = lock(&self.queue);
                state.pending.pop_front()
            };
            let Some(work) = next else {
                break;
            };
            work();
            ran += 1;
        }
        ran
    }

    /// The number of closures waiting to run.
    #[must_use]
    pub fn pending_count(&self) -> usize {
        lock(&self.queue).pending.len()
    }

    /// Stops accepting work; already-queued closures can still be drained.
    pub fn close(&self) {
        lock(&self.queue).closed = true;
    }
}

impl Dispatcher for QueueDispatcher {
    fn try_enqueue(&self, work: Box<dyn FnOnce() + Send + 'static>) -> bool {
        let mut state = lock(&self.queue);
        if state.closed {
            return false;
        }
        state.pending.push_back(work);
        true
    }

    fn has_thread_access(&self) -> bool {
        self.ui_thread == Some(std::thread::current().id())
    }
}

impl std::fmt::Debug for QueueDispatcher {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let state = lock(&self.queue);
        f.debug_struct("QueueDispatcher")
            .field("pending", &state.pending.len())
            .field("closed", &state.closed)
            .finish()
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    #[test]
    fn queue_runs_closures_in_fifo_order() {
        let dispatcher = QueueDispatcher::detached();
        let log = Arc::new(Mutex::new(Vec::new()));
        for index in 0..3_u8 {
            let log = Arc::clone(&log);
            assert!(dispatcher.try_enqueue(Box::new(move || lock(&log).push(index))));
        }
        assert_eq!(dispatcher.pending_count(), 3);
        assert_eq!(lock(&log).len(), 0, "nothing runs until drained");
        assert_eq!(dispatcher.drain(), 3);
        assert_eq!(*lock(&log), [0, 1, 2]);
        assert_eq!(dispatcher.drain(), 0);
    }

    #[test]
    fn closures_enqueued_during_drain_run_after_the_current_one() {
        let dispatcher = QueueDispatcher::detached();
        let log = Arc::new(Mutex::new(Vec::new()));

        let outer_log = Arc::clone(&log);
        let nested = dispatcher.clone();
        dispatcher
            .try_enqueue(Box::new(move || {
                lock(&outer_log).push("outer-start");
                let inner_log = Arc::clone(&outer_log);
                nested.try_enqueue(Box::new(move || lock(&inner_log).push("nested")));
                lock(&outer_log).push("outer-end");
            }))
            .then_some(())
            .expect("queue open");

        assert_eq!(dispatcher.drain(), 2);
        assert_eq!(*lock(&log), ["outer-start", "outer-end", "nested"]);
    }

    #[test]
    fn execute_or_enqueue_runs_inline_only_with_thread_access() {
        let ui = QueueDispatcher::on_current_thread();
        let hits = Arc::new(AtomicUsize::new(0));
        let counter = Arc::clone(&hits);
        assert!(ui.try_execute_or_enqueue(move || {
            counter.fetch_add(1, Ordering::Relaxed);
        }));
        assert_eq!(hits.load(Ordering::Relaxed), 1, "inline on the UI thread");
        assert_eq!(ui.pending_count(), 0);

        // From another thread, `has_thread_access` is false, so the same call enqueues.
        let remote = ui.clone();
        let remote_hits = Arc::clone(&hits);
        std::thread::spawn(move || {
            remote.try_execute_or_enqueue(move || {
                remote_hits.fetch_add(1, Ordering::Relaxed);
            });
        })
        .join()
        .expect("thread joins");
        assert_eq!(hits.load(Ordering::Relaxed), 1, "not run from the worker thread");
        assert_eq!(ui.pending_count(), 1);
        ui.drain();
        assert_eq!(hits.load(Ordering::Relaxed), 2);
    }

    #[test]
    fn closed_dispatcher_rejects_work() {
        let dispatcher = QueueDispatcher::detached();
        dispatcher.close();
        assert!(!dispatcher.try_enqueue(Box::new(|| {})));
        assert!(!dispatcher.try_execute_or_enqueue(|| {}));
        assert_eq!(dispatcher.pending_count(), 0);

        let closed = ClosedDispatcher;
        assert!(!closed.try_enqueue(Box::new(|| {})));
        assert!(!closed.try_execute_or_enqueue(|| {}));
    }

    #[test]
    fn thread_dispatcher_closes_with_its_guard() {
        let (dispatcher, guard) = ThreadDispatcher::new(|work| {
            work();
            true
        });
        assert!(dispatcher.has_thread_access());
        let ran = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&ran);
        assert!(dispatcher.try_enqueue(Box::new(move || flag.store(true, Ordering::Relaxed))));
        assert!(ran.load(Ordering::Relaxed));

        guard.close();
        assert!(!dispatcher.try_enqueue(Box::new(|| {})));
    }

    #[test]
    fn inline_dispatcher_runs_immediately() {
        let dispatcher = InlineDispatcher;
        let hits = Arc::new(AtomicUsize::new(0));
        let counter = Arc::clone(&hits);
        assert!(dispatcher.try_execute_or_enqueue(move || {
            counter.fetch_add(1, Ordering::Relaxed);
        }));
        assert_eq!(hits.load(Ordering::Relaxed), 1);
    }
}
