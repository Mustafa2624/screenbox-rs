//! Clocks and timers (`DispatcherQueueTimer` + `Debounce` upstream).
//!
//! Upstream timers are all created with `DispatcherQueue.CreateTimer()` and run on the UI thread. Two usage patterns
//! appear, and both are API here:
//!
//! - **A repeating, restartable timer.** `IsRepeating` selects whether a tick reschedules it. `Start()` restarts from
//!   now, `Stop()` cancels, `IsRunning` answers whether it is armed.
//! - **Debounce.** `timer.Debounce(action, delay[, restart = false])` (a CommunityToolkit.WinUI extension) sets the
//!   interval, arms the timer, and replaces the callback — each call pushes the deadline out, so only the last call
//!   in a burst fires. `restart: true` means a firing timer whose tick is in progress is restarted rather than
//!   allowed to finish.
//!
//! Although WinRT timers tick on the UI thread, the debounced work includes waiting for async operations. The port
//! therefore makes the timer **owned and driven by a caller** rather than by a background thread:
//!
//! - A [`Clock`] supplies the current time. Production uses [`SystemClock`]; tests use
//!   [`TestClock`](crate::testing::TestClock), whose `advance` runs due timers deterministically — no sleeping, no
//!   wall-clock assertions.
//! - [`Timer`] is a plain handle over the clock plus a callback. It is generic over the clock only at the
//!   [`TimerQueue`] boundary; see below.
//!
//! # How a timer fires
//!
//! [`TimerQueue`] owns the [`Clock`] and every [`Timer`] created from it. It is a small deterministic scheduler: the
//! UI loop (or the test) calls [`TimerQueue::poll`] whenever time has advanced; due timers fire in deadline order,
//! then registration order. A timer callback can start, stop or debounce other timers — the queue is not borrowed
//! while callbacks run, and timers created or disarmed by a callback take effect immediately.
//!
//! The timer types are thread-confined like the bus and contexts (callbacks are `FnMut` closures over UI state).
//! A background thread that wants a timer posts a closure through the [`Dispatcher`](crate::dispatch::Dispatcher).
//!
//! # `Timeout.InfiniteTimeSpan`
//!
//! `TimeSpan::INFINITE` (-1 ms) is the sentinel for "never fires again": starting a timer with it arms nothing
//! (`DispatcherQueueTimer` accepts it as "disabled"). It is not an error.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;
use std::time::Instant;

use crate::time::TimeSpan;

/// A source of the current time.
///
/// The only thing a timer needs from time. A fake clock advances on command; see
/// [`TestClock`](crate::testing::TestClock).
pub trait Clock {
    /// Nanoseconds since an arbitrary origin, monotonic.
    fn now_nanos(&self) -> u128;
}

/// The real monotonic clock.
///
/// `Instant` has no process-wide zero; each `SystemClock` anchors to the instant it was created. Only differences
/// between readings of the same clock are used, so the anchor does not matter.
#[derive(Clone, Copy, Debug)]
pub struct SystemClock {
    origin: Instant,
}

impl SystemClock {
    /// Creates a clock anchored at the current instant.
    #[must_use]
    pub fn new() -> Self {
        Self {
            origin: Instant::now(),
        }
    }
}

impl Default for SystemClock {
    fn default() -> Self {
        Self::new()
    }
}

impl Clock for SystemClock {
    fn now_nanos(&self) -> u128 {
        self.origin.elapsed().as_nanos()
    }
}

/// A one-shot or repeating callback bound to a deadline (upstream `DispatcherQueueTimer`).
///
/// Created through [`TimerQueue::create_timer`]; see the module docs for the semantics.
pub struct Timer {
    shared: Rc<RefCell<TimerShared>>,
    queue: TimerQueue,
}

struct TimerShared {
    id: u64,
    is_repeating: bool,
    callback: Option<Box<dyn FnMut()>>,
    deadline: Option<u128>,
    interval_nanos: u128,
}

/// The clock and the timers created from it.
///
/// Cloning shares the same scheduler.
#[derive(Clone)]
pub struct TimerQueue {
    inner: Rc<RefCell<QueueInner>>,
}

struct QueueInner {
    now_nanos: Box<dyn Fn() -> u128>,
    next_id: u64,
    /// Timers by id. Weak, so the queue does not keep an otherwise-unowned timer alive: dropping the last
    /// [`Timer`] handle unregisters it.
    timers: BTreeMap<u64, std::rc::Weak<RefCell<TimerShared>>>,
    /// Armed deadlines, by `(deadline, timer_id)`. A timer can appear at most once.
    armed: BTreeMap<(u128, u64), ()>,
}

impl TimerQueue {
    /// Creates a queue driven by a real monotonic clock.
    #[must_use]
    pub fn system() -> Self {
        Self::with_clock(SystemClock::new())
    }

    /// Creates a queue driven by a clock.
    #[must_use]
    pub fn with_clock(clock: impl Clock + 'static) -> Self {
        Self::with_now(Box::new(move || clock.now_nanos()))
    }

    /// Creates a queue driven by a caller-supplied nanosecond clock.
    ///
    /// The closure is asked for "now" on every `start`/`poll`, so a fake clock is just an `Rc<Cell<u128>>`. The
    /// testing module wraps this in `TestClock`.
    #[must_use]
    pub fn with_now(now_nanos: Box<dyn Fn() -> u128>) -> Self {
        Self {
            inner: Rc::new(RefCell::new(QueueInner {
                now_nanos,
                next_id: 0,
                timers: BTreeMap::new(),
                armed: BTreeMap::new(),
            })),
        }
    }

    /// Creates a timer belonging to this queue.
    ///
    /// The timer is not armed until [`Timer::start`] or [`Timer::debounce`].
    #[must_use]
    pub fn create_timer(&self) -> Timer {
        let mut inner = self.inner.borrow_mut();
        inner.next_id += 1;
        let id = inner.next_id;
        let shared = Rc::new(RefCell::new(TimerShared {
            id,
            is_repeating: false,
            callback: None,
            deadline: None,
            interval_nanos: 0,
        }));
        inner.timers.insert(id, Rc::downgrade(&shared));
        drop(inner);
        Timer {
            shared,
            queue: self.clone(),
        }
    }

    /// The current time in nanoseconds, from the queue's clock.
    #[must_use]
    pub fn now_nanos(&self) -> u128 {
        (self.inner.borrow().now_nanos)()
    }

    /// Fires every timer due at or before `now`, in `(deadline, creation order)` order.
    ///
    /// A repeating timer is re-armed at `deadline + interval` (not `now + interval`) so it does not drift when polls
    /// are late, matching `DispatcherQueueTimer`. A callback that stops, restarts or debounces a timer takes effect
    /// immediately: a timer disarmed by an earlier callback does not fire, and one armed by a callback with a
    /// deadline at or before `now` fires in the same poll.
    ///
    /// Returns how many callbacks ran.
    pub fn poll(&self) -> usize {
        let now = self.now_nanos();
        self.poll_until(now)
    }

    /// Fires every timer due at or before `now`.
    pub fn poll_until(&self, now: u128) -> usize {
        let mut ran = 0;
        loop {
            // Pop the earliest deadline. If it is still the deadline of a live, armed timer, run it.
            let Some((timer, deadline)) = self.pop_due(now) else {
                break;
            };

            // Decide the next deadline and take the callback out, so the callback can call back into its own timer.
            // The timer is not borrowed while `arm` touches the queue index.
            let (mut callback, rearm) = {
                let mut shared = timer.borrow_mut();
                let callback = shared.callback.take();
                let rearm = if shared.deadline == Some(deadline) {
                    if shared.is_repeating {
                        let next = deadline.saturating_add(shared.interval_nanos);
                        shared.deadline = Some(next);
                        Some(next)
                    } else {
                        shared.deadline = None;
                        None
                    }
                } else {
                    None
                };
                (callback, rearm)
            };
            if let Some(next) = rearm {
                let id = timer.borrow().id;
                self.inner.borrow_mut().armed.insert((next, id), ());
            }

            if let Some(mut user_callback) = callback.take() {
                ran += 1;
                user_callback();
                // Put the callback back only if nothing replaced or cleared it while it ran. The check is done on
                // the timer's own state, so a callback that calls `debounce`/`set_callback` keeps the new callback.
                let mut shared = timer.borrow_mut();
                if shared.callback.is_none() && shared.deadline.is_some() {
                    shared.callback = Some(user_callback);
                }
            }

            // A repeating timer rearmed at or before `now` fires again on the next iteration; progress is guaranteed
            // because every real interval is at least 100 ns (see `wake_delay_nanos`).
        }
        ran
    }

    /// Pops the earliest armed deadline `<= now` whose timer still has that deadline, and returns it.
    fn pop_due(&self, now: u128) -> Option<(Rc<RefCell<TimerShared>>, u128)> {
        let mut inner = self.inner.borrow_mut();
        while let Some((&(deadline, id), ())) = inner.armed.first_key_value() {
            if deadline > now {
                return None;
            }
            inner.armed.remove(&(deadline, id));
            let Some(timer) = inner.timers.get(&id).and_then(std::rc::Weak::upgrade) else {
                inner.timers.remove(&id);
                continue;
            };
            if timer.borrow().deadline == Some(deadline) {
                return Some((timer, deadline));
            }
        }
        None
    }

    /// Whether any timer is armed.
    #[must_use]
    pub fn has_armed_timers(&self) -> bool {
        !self.inner.borrow().armed.is_empty()
    }

    /// Removes a timer from the queue. Later calls on the handle are no-ops.
    pub fn remove(&self, timer: &Timer) {
        let id = timer.shared.borrow().id;
        let mut inner = self.inner.borrow_mut();
        if let Some(shared) = inner.timers.remove(&id).and_then(|weak| weak.upgrade()) {
            let mut shared = shared.borrow_mut();
            shared.deadline = None;
            shared.callback = None;
        }
        inner.armed.retain(|&(_, armed_id), ()| armed_id != id);
    }
}

impl Timer {
    /// Whether this timer is repeating (`IsRepeating`, default `true`).
    #[must_use]
    pub fn is_repeating(&self) -> bool {
        self.shared.borrow().is_repeating
    }

    /// Sets whether a tick reschedules the timer (`IsRepeating = …`).
    ///
    /// Changing it while armed affects the next firing: an armed repeating timer that becomes one-shot fires once
    /// and stops; a one-shot that becomes repeating repeats from the next `start`.
    pub fn set_is_repeating(&self, is_repeating: bool) {
        self.shared.borrow_mut().is_repeating = is_repeating;
    }

    /// Whether the timer is armed (`IsRunning`).
    #[must_use]
    pub fn is_running(&self) -> bool {
        self.shared.borrow().deadline.is_some()
    }

    /// The armed deadline in nanoseconds since the queue's clock origin, if armed.
    #[must_use]
    pub fn deadline_nanos(&self) -> Option<u128> {
        self.shared.borrow().deadline
    }

    /// The callback, replaced by [`debounce`](Self::debounce).
    ///
    /// For `DispatcherQueueTimer.Tick`, upstream subscribes once and changes only the interval; the port's `start`
    /// uses whatever callback was last set, so this setter is how that pattern is written.
    pub fn set_callback(&self, callback: impl FnMut() + 'static) {
        self.shared.borrow_mut().callback = Some(Box::new(callback));
    }

    /// Arms the timer with `interval`, keeping the callback (`Timer.Interval = …; Timer.Start()`).
    ///
    /// Starting an already-running timer restarts it from now (`DispatcherQueueTimer.Start` stops and starts).
    /// [`TimeSpan::INFINITE`], zero or negative intervals disarm the timer without error.
    pub fn start(&self, interval: TimeSpan) {
        let Some(interval_nanos) = wake_delay_nanos(interval) else {
            self.stop();
            return;
        };
        let now = self.queue.now_nanos();
        {
            let mut shared = self.shared.borrow_mut();
            shared.interval_nanos = interval_nanos;
            shared.deadline = Some(now.saturating_add(interval_nanos));
        }
        let deadline = now.saturating_add(interval_nanos);
        let id = self.shared.borrow().id;
        let mut inner = self.queue.inner.borrow_mut();
        inner.armed.retain(|&(_, armed_id), ()| armed_id != id);
        inner.armed.insert((deadline, id), ());
    }

    /// Disarms the timer (`Stop()`). The callback is kept.
    pub fn stop(&self) {
        let id = self.shared.borrow().id;
        self.shared.borrow_mut().deadline = None;
        let mut inner = self.queue.inner.borrow_mut();
        inner.armed.retain(|&(_, armed_id), ()| armed_id != id);
    }

    /// Replaces the callback, arms the timer and pushes its deadline out to now + delay.
    ///
    /// Each call in a burst resets both the callback and the interval, so only the last one fires.
    /// With `restart == false` and the timer already running, the existing deadline moves out to `now + delay`;
    /// with `restart == true` the deadline is recomputed and a tick already in progress is interrupted at its next
    /// boundary. (In the port's scheduler no tick is ever "in progress" while another call runs — callbacks are not
    /// re-entered — so `restart` only affects whether an *already elapsed* deadline still fires; it never does.)
    pub fn debounce(&self, callback: impl FnMut() + 'static, delay: TimeSpan, restart: bool) {
        {
            let mut shared = self.shared.borrow_mut();
            shared.callback = Some(Box::new(callback));
        }
        if restart {
            self.stop();
        }
        self.start(delay);
    }
}

impl Drop for Timer {
    fn drop(&mut self) {
        // The last handle to this timer going away disarms it so the queue does not keep a dead callback alive.
        if Rc::strong_count(&self.shared) == 1 {
            let id = self.shared.borrow().id;
            let mut inner = self.queue.inner.borrow_mut();
            inner.timers.remove(&id);
            inner.armed.retain(|&(_, armed_id), ()| armed_id != id);
        }
    }
}

impl std::fmt::Debug for Timer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let shared = self.shared.borrow();
        f.debug_struct("Timer")
            .field("id", &shared.id)
            .field("is_repeating", &shared.is_repeating)
            .field("deadline_nanos", &shared.deadline)
            .finish_non_exhaustive()
    }
}

impl std::fmt::Debug for TimerQueue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let inner = self.inner.borrow();
        f.debug_struct("TimerQueue")
            .field("timers", &inner.timers.len())
            .field("armed", &inner.armed.len())
            .finish_non_exhaustive()
    }
}

/// How long after `now` a timer with this interval should fire.
///
/// `None` (no arming) for the infinite sentinel, zero and negative spans — a `DispatcherQueueTimer` with a
/// non-positive interval never ticks, and `Timeout.InfiniteTimeSpan` means "disabled". The smallest real interval is
/// one tick (100 ns) so a repeating timer always makes progress.
fn wake_delay_nanos(interval: TimeSpan) -> Option<u128> {
    if interval.is_infinite() || interval.ticks() <= 0 {
        return None;
    }
    let nanos = u128::try_from(interval.ticks()).ok()?.checked_mul(100)?;
    Some(nanos.max(100))
}

impl Timer {
    /// A second handle to the same timer.
    ///
    /// Needed for a callback that acts on its own timer (stops it, debounces it): the closure captures the clone
    /// while the caller keeps the original. Dropping every handle unregisters the timer.
    #[must_use]
    pub fn clone_handle(&self) -> Timer {
        Timer {
            shared: Rc::clone(&self.shared),
            queue: self.queue.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    /// A tiny manual clock: `*clock + queue` together are the `TestClock`.
    fn test_queue() -> (Rc<Cell<u128>>, TimerQueue) {
        let now = Rc::new(Cell::new(0_u128));
        let clock = Rc::clone(&now);
        let queue = TimerQueue::with_now(Box::new(move || clock.get()));
        (now, queue)
    }

    #[test]
    fn one_shot_timer_fires_once_at_its_deadline() {
        let (now, queue) = test_queue();
        let timer = queue.create_timer();
        let hits = Rc::new(Cell::new(0_u32));
        let counter = Rc::clone(&hits);
        timer.debounce(
            move || counter.set(counter.get() + 1),
            TimeSpan::from_millis(100),
            false,
        );
        assert!(timer.is_running());

        assert_eq!(queue.poll_until(99_000_000), 0, "just before the deadline");
        assert_eq!(hits.get(), 0);

        now.set(100_000_000);
        assert_eq!(queue.poll(), 1);
        assert_eq!(hits.get(), 1);
        assert!(!timer.is_running(), "one-shot disarms after firing");
        assert_eq!(queue.poll_until(1_000_000_000), 0);
        assert_eq!(hits.get(), 1);
    }

    #[test]
    fn repeating_timer_reschedules_without_drift() {
        let (now, queue) = test_queue();
        let timer = queue.create_timer();
        let hits = Rc::new(Cell::new(0_u32));
        let counter = Rc::clone(&hits);
        timer.set_is_repeating(true);
        timer.set_callback(move || counter.set(counter.get() + 1));
        timer.start(TimeSpan::from_millis(10));

        now.set(10_000_000);
        assert_eq!(queue.poll(), 1);
        // The next deadline is 20 ms, not now+10 ms; a late poll still fires at 20 ms, 30 ms, …
        now.set(35_000_000);
        assert_eq!(queue.poll(), 2, "20 and 30 fired; 40 is still ahead");
        assert_eq!(hits.get(), 3);
        assert_eq!(timer.deadline_nanos(), Some(40_000_000));
    }

    #[test]
    fn debounce_coalesces_a_burst_to_the_last_call() {
        let (now, queue) = test_queue();
        let timer = queue.create_timer();
        let fired = Rc::new(RefCell::new(Vec::new()));
        for label in 0..3_u32 {
            let fired = Rc::clone(&fired);
            timer.debounce(
                move || fired.borrow_mut().push(label),
                TimeSpan::from_millis(50),
                false,
            );
            now.set(now.get() + 30_000_000);
            assert_eq!(queue.poll(), 0, "each call pushes the deadline out");
        }
        // Last call was at 60 ms; deadline is 110 ms.
        now.set(110_000_000);
        assert_eq!(queue.poll(), 1);
        assert_eq!(*fired.borrow(), [2]);
    }

    #[test]
    fn stop_disarms_and_restart_rearms() {
        let (now, queue) = test_queue();
        let timer = queue.create_timer();
        let hits = Rc::new(Cell::new(0_u32));
        timer.debounce(
            {
                let hits = Rc::clone(&hits);
                move || hits.set(hits.get() + 1)
            },
            TimeSpan::from_millis(10),
            false,
        );
        timer.stop();
        assert!(!timer.is_running());
        now.set(1_000_000_000);
        assert_eq!(queue.poll(), 0);
        assert_eq!(hits.get(), 0);

        // `restart: true` after a stop works the same as the first arm.
        let hits2 = Rc::clone(&hits);
        timer.debounce(
            move || hits2.set(hits2.get() + 10),
            TimeSpan::from_millis(10),
            true,
        );
        now.set(1_010_000_000);
        assert_eq!(queue.poll(), 1);
        assert_eq!(hits.get(), 10);
    }

    #[test]
    fn infinite_zero_and_negative_intervals_never_arm() {
        let (_now, queue) = test_queue();
        let timer = queue.create_timer();
        let hits = Rc::new(Cell::new(0_u32));
        timer.set_callback({
            let hits = Rc::clone(&hits);
            move || hits.set(hits.get() + 1)
        });
        for interval in [TimeSpan::INFINITE, TimeSpan::ZERO, TimeSpan::from_millis(-5)] {
            timer.start(interval);
            assert!(!timer.is_running(), "{interval:?} must not arm");
        }
        assert_eq!(queue.poll_until(u128::MAX), 0);
        assert_eq!(hits.get(), 0);
    }

    #[test]
    fn deadline_order_then_creation_order() {
        let (now, queue) = test_queue();
        let log = Rc::new(RefCell::new(Vec::new()));
        let first = queue.create_timer();
        let second = queue.create_timer();
        let third = queue.create_timer();
        for (timer, label, delay) in [(&first, "a@20", 20), (&second, "b@10", 10), (&third, "c@20", 20)] {
            let log = Rc::clone(&log);
            timer.debounce(
                move || log.borrow_mut().push(label),
                TimeSpan::from_millis(delay),
                false,
            );
        }
        now.set(20_000_000);
        assert_eq!(queue.poll(), 3);
        assert_eq!(*log.borrow(), ["b@10", "a@20", "c@20"]);
    }

    #[test]
    fn a_callback_can_arm_and_stop_other_timers() {
        let (now, queue) = test_queue();
        let log = Rc::new(RefCell::new(Vec::new()));
        let outer = queue.create_timer();
        let inner = queue.create_timer();
        let inner_for_cb = inner.clone_handle();
        let log_inner = Rc::clone(&log);
        inner.set_callback(move || log_inner.borrow_mut().push("inner"));
        let log_outer = Rc::clone(&log);
        outer.debounce(
            move || {
                log_outer.borrow_mut().push("outer");
                inner_for_cb.start(TimeSpan::from_millis(5));
            },
            TimeSpan::from_millis(10),
            false,
        );
        now.set(10_000_000);
        assert_eq!(queue.poll_until(10_000_000), 1);
        assert_eq!(*log.borrow(), ["outer"]);
        assert_eq!(
            queue.poll_until(15_000_000),
            1,
            "inner armed at 10 ms with a 5 ms interval fires at 15 ms"
        );
        assert_eq!(*log.borrow(), ["outer", "inner"]);
    }

    #[test]
    fn callback_replacing_or_stopping_its_own_timer_keeps_working() {
        let (now, queue) = test_queue();
        let timer = queue.create_timer();
        let hits = Rc::new(Cell::new(0_u32));
        timer.set_is_repeating(true);
        {
            let hits = Rc::clone(&hits);
            let timer_for_cb = timer.clone_handle();
            timer.set_callback(move || {
                let count = hits.get() + 1;
                hits.set(count);
                if count == 2 {
                    timer_for_cb.stop();
                }
            });
        }
        timer.start(TimeSpan::from_millis(10));
        now.set(10_000_000);
        assert_eq!(queue.poll(), 1);
        now.set(20_000_000);
        assert_eq!(queue.poll(), 1);
        assert_eq!(hits.get(), 2);
        assert!(!timer.is_running(), "the callback stopped itself");
        now.set(30_000_000);
        assert_eq!(queue.poll(), 0);
        assert_eq!(hits.get(), 2);
    }

    #[test]
    fn dropping_the_last_handle_disarms_the_timer() {
        let (_now, queue) = test_queue();
        let timer = queue.create_timer();
        let hits = Rc::new(Cell::new(0_u32));
        timer.debounce(
            {
                let hits = Rc::clone(&hits);
                move || hits.set(hits.get() + 1)
            },
            TimeSpan::from_millis(10),
            false,
        );
        assert!(queue.has_armed_timers());
        drop(timer);
        assert!(!queue.has_armed_timers());
        assert_eq!(queue.poll_until(1_000_000_000), 0);
        assert_eq!(hits.get(), 0);
    }
}
