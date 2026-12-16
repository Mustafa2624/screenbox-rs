//! Deterministic test doubles.
//!
//! The port has three pieces of ambient state that tests must control instead of waiting on: time, the UI thread's
//! work queue, and settings storage. Each has a real implementation elsewhere (a monotonic clock, the winit event
//! loop, a JSON file) and a double here.
//!
//! | Real type | Test double | What it makes deterministic |
//! |---|---|---|
//! | [`SystemClock`](crate::state::SystemClock) | [`TestClock`] | timer firing: time moves only when the test says so |
//! | [`QueueDispatcher`](crate::dispatch::QueueDispatcher) / `ThreadDispatcher` | [`TestDispatcher`] | ordering and nesting: nothing runs until the test drains |
//! | JSON settings store (P3-B3) | [`MemorySettingsStorage`] | settings round-trips without touching disk |
//!
//! The doubles are deliberately in the library rather than behind `#[cfg(test)]`: integration tests in other crates
//! (and the app's own headless tests) need them, and `cfg(test)` would hide them.

use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::{Arc, Mutex, PoisonError, RwLock};

use crate::dispatch::Dispatcher;
use crate::state::SettingsStorage;
use crate::state::timer::{Clock, TimerQueue};
use crate::time::TimeSpan;

// ---------------------------------------------------------------------------
// TestClock
// ---------------------------------------------------------------------------

/// A clock whose time only moves when the test moves it.
///
/// It is an [`Rc`] handle to a nanosecond counter, so cloning it shares the time. [`queue`](Self::queue) builds a
/// [`TimerQueue`] driven by it; [`advance_and_poll`](Self::advance_and_poll) moves time forward and fires the timers
/// that became due, which is the whole of "let a second pass" in a test.
///
/// ```ignore
/// let clock = TestClock::new();
/// let queue = clock.queue();
/// let timer = queue.create_timer();
/// timer.start(TimeSpan::from_secs(1));
/// assert_eq!(clock.advance_and_poll(&queue, TimeSpan::from_millis(999)), 0);
/// assert_eq!(clock.advance_and_poll(&queue, TimeSpan::from_millis(1)), 1);
/// ```
#[derive(Clone, Debug, Default)]
pub struct TestClock {
    now_nanos: Rc<Cell<u128>>,
}

impl TestClock {
    /// Creates a clock at time zero.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates a clock already at `now`.
    #[must_use]
    pub fn at(now: TimeSpan) -> Self {
        let clock = Self::new();
        clock.set(now);
        clock
    }

    /// The current time in nanoseconds.
    #[must_use]
    pub fn now_nanos(&self) -> u128 {
        self.now_nanos.get()
    }

    /// The current time as a [`TimeSpan`].
    #[must_use]
    pub fn now(&self) -> TimeSpan {
        TimeSpan::from_ticks(i64::try_from(self.now_nanos() / 100).unwrap_or(i64::MAX))
    }

    /// Sets the time. Going backwards is allowed (a test may want to check that a timer does not fire early).
    pub fn set(&self, now: TimeSpan) {
        self.now_nanos.set(ticks_to_nanos(now.ticks()));
    }

    /// Sets the time from raw nanoseconds.
    pub fn set_nanos(&self, nanos: u128) {
        self.now_nanos.set(nanos);
    }

    /// Moves time forward by `by`, returning the new time.
    ///
    /// Does not poll any timer queue: a test that only wants a deadline recorded should not also fire timers.
    pub fn advance(&self, by: TimeSpan) -> u128 {
        let next = self.now_nanos().saturating_add(ticks_to_nanos(by.ticks()));
        self.now_nanos.set(next);
        next
    }

    /// A timer queue driven by this clock.
    #[must_use]
    pub fn queue(&self) -> TimerQueue {
        let clock = self.clone();
        TimerQueue::with_now(Box::new(move || clock.now_nanos()))
    }

    /// Moves time forward by `by` and fires the timers that became due, returning how many ran.
    pub fn advance_and_poll(&self, queue: &TimerQueue, by: TimeSpan) -> usize {
        let now = self.advance(by);
        queue.poll_until(now)
    }
}

impl Clock for TestClock {
    fn now_nanos(&self) -> u128 {
        self.now_nanos.get()
    }
}

/// 100 ns ticks to nanoseconds; a negative span contributes zero.
fn ticks_to_nanos(ticks: i64) -> u128 {
    u128::try_from(ticks.max(0)).unwrap_or(0).saturating_mul(100)
}

// ---------------------------------------------------------------------------
// TestDispatcher
// ---------------------------------------------------------------------------

/// A dispatcher that queues work until the test runs it.
///
/// Ordering, nesting and "deferred until idle" behaviour are exact: [`run_pending`](Self::run_pending) pops one
/// closure at a time and runs it, so a closure that enqueues another sees it run afterwards, in FIFO order.
///
/// [`has_thread_access`](Dispatcher::has_thread_access) is `true` by default (the test *is* the UI thread), so
/// `try_execute_or_enqueue` runs inline. Use [`detached`](Self::detached) to model a background thread, where the
/// same call enqueues.
#[derive(Clone)]
pub struct TestDispatcher {
    queue: Arc<Mutex<WorkQueue>>,
    has_thread_access: bool,
}

/// Closures waiting for [`TestDispatcher::run_pending`].
type WorkQueue = Vec<Box<dyn FnOnce() + Send + 'static>>;

impl Default for TestDispatcher {
    fn default() -> Self {
        Self::new()
    }
}

impl TestDispatcher {
    /// Creates a dispatcher that considers the current thread the UI thread.
    #[must_use]
    pub fn new() -> Self {
        Self {
            queue: Arc::new(Mutex::new(Vec::new())),
            has_thread_access: true,
        }
    }

    /// Creates a dispatcher that does not consider the current thread the UI thread, so
    /// `try_execute_or_enqueue` enqueues.
    #[must_use]
    pub fn detached() -> Self {
        Self {
            queue: Arc::new(Mutex::new(Vec::new())),
            has_thread_access: false,
        }
    }

    /// The number of closures waiting to run.
    #[must_use]
    pub fn pending_count(&self) -> usize {
        lock(&self.queue).len()
    }

    /// True when nothing is queued.
    #[must_use]
    pub fn is_idle(&self) -> bool {
        self.pending_count() == 0
    }

    /// Runs every queued closure, including ones they enqueue while running; returns how many ran.
    pub fn run_pending(&self) -> usize {
        let mut ran = 0;
        loop {
            let next = {
                let mut queue = lock(&self.queue);
                if queue.is_empty() {
                    None
                } else {
                    Some(queue.remove(0))
                }
            };
            let Some(work) = next else {
                break;
            };
            work();
            ran += 1;
        }
        ran
    }

    /// Runs exactly one queued closure; returns whether there was one.
    pub fn run_next(&self) -> bool {
        let next = {
            let mut queue = lock(&self.queue);
            if queue.is_empty() {
                None
            } else {
                Some(queue.remove(0))
            }
        };
        match next {
            Some(work) => {
                work();
                true
            }
            None => false,
        }
    }

    /// Discards every queued closure without running it; returns how many were dropped.
    pub fn clear(&self) -> usize {
        let mut queue = lock(&self.queue);
        let dropped = queue.len();
        queue.clear();
        dropped
    }
}

impl Dispatcher for TestDispatcher {
    fn try_enqueue(&self, work: Box<dyn FnOnce() + Send + 'static>) -> bool {
        lock(&self.queue).push(work);
        true
    }

    fn has_thread_access(&self) -> bool {
        self.has_thread_access
    }
}

impl std::fmt::Debug for TestDispatcher {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TestDispatcher")
            .field("pending", &self.pending_count())
            .field("has_thread_access", &self.has_thread_access)
            .finish()
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

// ---------------------------------------------------------------------------
// MemorySettingsStorage
// ---------------------------------------------------------------------------

/// Settings storage kept in memory, shared between clones (`MemorySettingsStorage` upstream).
///
/// Reads return the stored value only when it is the requested type; a missing key *or* a value stored under a
/// different type yields the caller's default. That is upstream's `value is T typedValue` rule, and it is what the
/// settings-context tests exercise.
#[derive(Clone, Default)]
pub struct MemorySettingsStorage {
    values: Arc<RwLock<HashMap<String, StoredValue>>>,
}

type StoredValue = Box<dyn std::any::Any + Send + Sync>;

impl MemorySettingsStorage {
    /// Creates empty storage.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The number of stored keys.
    #[must_use]
    pub fn len(&self) -> usize {
        read(&self.values).len()
    }

    /// True when nothing is stored.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Whether `key` is present, whatever its type.
    #[must_use]
    pub fn contains(&self, key: &str) -> bool {
        read(&self.values).contains_key(key)
    }

    /// Removes `key`; returns whether it was present.
    pub fn remove(&self, key: &str) -> bool {
        write(&self.values).remove(key).is_some()
    }

    /// Removes every key.
    pub fn clear(&self) {
        write(&self.values).clear();
    }
}

impl SettingsStorage for MemorySettingsStorage {
    fn get_stored(&self, key: &str) -> Option<StoredValue> {
        // `Any` values are not `Clone`, so the value is rebuilt from the concrete type. Only the types settings use
        // can be stored, so this is exhaustive in practice; an unknown type reads as absent.
        let values = read(&self.values);
        let stored = values.get(key)?;
        clone_stored(stored.as_ref())
    }

    fn set_stored(&self, key: &str, value: StoredValue) {
        write(&self.values).insert(key.to_string(), value);
    }
}

/// Clones a stored value by re-boxing the concrete type.
fn clone_stored(value: &(dyn std::any::Any + Send + Sync)) -> Option<StoredValue> {
    if let Some(value) = value.downcast_ref::<bool>() {
        return Some(Box::new(*value));
    }
    if let Some(value) = value.downcast_ref::<i32>() {
        return Some(Box::new(*value));
    }
    if let Some(value) = value.downcast_ref::<f64>() {
        return Some(Box::new(*value));
    }
    if let Some(value) = value.downcast_ref::<String>() {
        return Some(Box::new(value.clone()));
    }
    None
}

fn read<T>(lock: &RwLock<T>) -> std::sync::RwLockReadGuard<'_, T> {
    lock.read().unwrap_or_else(PoisonError::into_inner)
}

fn write<T>(lock: &RwLock<T>) -> std::sync::RwLockWriteGuard<'_, T> {
    lock.write().unwrap_or_else(PoisonError::into_inner)
}

impl std::fmt::Debug for MemorySettingsStorage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MemorySettingsStorage")
            .field("keys", &self.len())
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::SettingsStorageExt;

    #[test]
    fn test_clock_advances_only_on_command() {
        let clock = TestClock::new();
        assert_eq!(clock.now_nanos(), 0);
        clock.advance(TimeSpan::from_millis(1500));
        assert_eq!(clock.now_nanos(), 1_500_000_000);
        assert_eq!(
            clock.now(),
            TimeSpan::from_millis(1500),
            "TimeSpan is ticks, so 1500 ms round-trips"
        );
        clock.set(TimeSpan::from_secs(2));
        assert_eq!(clock.now_nanos(), 2_000_000_000);
    }

    #[test]
    fn advance_and_poll_fires_due_timers_exactly() {
        let clock = TestClock::new();
        let queue = clock.queue();
        let timer = queue.create_timer();
        let hits = Rc::new(Cell::new(0_u32));
        timer.set_callback({
            let hits = Rc::clone(&hits);
            move || hits.set(hits.get() + 1)
        });
        timer.start(TimeSpan::from_secs(1));

        assert_eq!(clock.advance_and_poll(&queue, TimeSpan::from_millis(999)), 0);
        assert_eq!(hits.get(), 0);
        assert_eq!(clock.advance_and_poll(&queue, TimeSpan::from_millis(1)), 1);
        assert_eq!(hits.get(), 1);
    }

    #[test]
    fn test_dispatcher_queues_until_run_and_runs_nested_work_after() {
        let dispatcher = TestDispatcher::new();
        let log = Arc::new(Mutex::new(Vec::new()));

        let outer_log = Arc::clone(&log);
        let nested = dispatcher.clone();
        assert!(dispatcher.try_enqueue(Box::new(move || {
            lock(&outer_log).push("outer");
            let inner_log = Arc::clone(&outer_log);
            nested.try_enqueue(Box::new(move || lock(&inner_log).push("nested")));
        })));
        assert_eq!(dispatcher.pending_count(), 1);
        assert!(lock(&log).is_empty());

        assert_eq!(dispatcher.run_pending(), 2);
        assert_eq!(*lock(&log), ["outer", "nested"]);
        assert!(dispatcher.is_idle());
    }

    #[test]
    fn detached_dispatcher_enqueues_instead_of_running_inline() {
        let dispatcher = TestDispatcher::detached();
        let ran = Arc::new(Mutex::new(false));
        let flag = Arc::clone(&ran);
        assert!(dispatcher.try_execute_or_enqueue(move || *lock(&flag) = true));
        assert!(!*lock(&ran));
        assert_eq!(dispatcher.pending_count(), 1);
        dispatcher.run_pending();
        assert!(*lock(&ran));
    }

    #[test]
    fn attached_dispatcher_runs_inline() {
        let dispatcher = TestDispatcher::new();
        let ran = Arc::new(Mutex::new(false));
        let flag = Arc::clone(&ran);
        dispatcher.try_execute_or_enqueue(move || *lock(&flag) = true);
        assert!(*lock(&ran));
        assert!(dispatcher.is_idle());
    }

    #[test]
    fn run_next_and_clear_are_exact() {
        let dispatcher = TestDispatcher::new();
        let log = Arc::new(Mutex::new(Vec::new()));
        for label in 0..3_u8 {
            let log = Arc::clone(&log);
            dispatcher.try_enqueue(Box::new(move || lock(&log).push(label)));
        }
        assert!(dispatcher.run_next());
        assert_eq!(*lock(&log), [0]);
        assert_eq!(dispatcher.clear(), 2);
        assert!(!dispatcher.run_next());
    }

    #[test]
    fn memory_storage_returns_default_for_missing_and_mistyped_keys() {
        let storage = MemorySettingsStorage::new();
        assert_eq!(storage.get_value("missing", 7_i32), 7);

        storage.set_value("flag", true);
        assert!(storage.get_value("flag", false));
        assert_eq!(storage.get_value("flag", 0_i32), 0, "stored as bool, read as int");
        assert!(storage.contains("flag"));
        assert_eq!(storage.len(), 1);

        storage.set_value("flag", 3_i32);
        assert_eq!(storage.get_value("flag", 0_i32), 3);
        assert!(
            storage.get_value("flag", true),
            "stored as int 3, read as bool: not a bool, so the default"
        );

        assert!(storage.remove("flag"));
        assert!(!storage.remove("flag"));
        assert!(storage.is_empty());
    }

    #[test]
    fn memory_storage_is_shared_between_clones() {
        let storage = MemorySettingsStorage::new();
        let clone = storage.clone();
        storage.set_value("volume", 42_i32);
        assert_eq!(clone.get_value("volume", 0_i32), 42);
        clone.clear();
        assert!(storage.is_empty());
    }
}
