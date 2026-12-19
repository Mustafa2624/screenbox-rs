//! Display-sleep inhibitor equivalent to upstream's WinRT `DisplayRequest`.
//!
//! Upstream's `Screenbox.Core.Helpers.DisplayRequestTracker` keeps a refcount of active playback display
//! requests and calls `DisplayRequest.RequestActive`/`RequestRelease` only when the count crosses zero.
//! On Linux the same contract is provided through the desktop session bus:
//!
//! 1. **`org.freedesktop.ScreenSaver`** at `/org/freedesktop/ScreenSaver`:
//!    `Inhibit(s app, s reason) -> u cookie` / `UnInhibit(u cookie)`.
//! 2. **`org.gnome.SessionManager`** at `/org/gnome/SessionManager`:
//!    `Inhibit(s app, u app_id, u xid, s reason, u flags) -> u cookie` / `Uninhibit(u cookie)`.
//!
//! The freedesktop service is preferred; if it is absent or refuses, the GNOME session manager is tried. Both
//! services are session-scoped and synchronous calls are acceptable on the player control path (play, pause,
//! stop, drop), which is where [`DisplayRequestTracker::request_active`]/[`DisplayRequestTracker::request_release`]
//! are called. Errors are logged and swallowed, matching upstream's best-effort behaviour: a missing screen saver
//! must never stop playback.
//!
//! `request_active`/`request_release` are reference-counted: the inhibitor is acquired on the first active request
//! (`0 -> 1`) and released on the last release (`1 -> 0`). Dropping the tracker releases any held inhibitor.

// The tracker is delivered and tested here in P4-B5; the player page (P7-B10) is the first caller, so until then the
// whole module is unreachable from `main` and would trip `dead_code` in the binary target.
#![allow(dead_code)]

use std::sync::{Mutex, PoisonError};

use tracing::{debug, warn};
use zbus::blocking::Connection;

/// Application name sent with `Inhibit`.
const APP_NAME: &str = "ScreenBox";
/// Application id sent to the GNOME session manager.
const APP_ID: &str = "screenbox";
/// Human-readable reason shown by desktop inhibitors.
const INHIBIT_REASON: &str = "ScreenBox is playing media";

const SCREENSAVER_DEST: &str = "org.freedesktop.ScreenSaver";
const SCREENSAVER_PATH: &str = "/org/freedesktop/ScreenSaver";
const SCREENSAVER_IFACE: &str = "org.freedesktop.ScreenSaver";

const GNOME_DEST: &str = "org.gnome.SessionManager";
const GNOME_PATH: &str = "/org/gnome/SessionManager";
const GNOME_IFACE: &str = "org.gnome.SessionManager";

/// Cookie returned by the service that granted the inhibitor, together with the service flavour.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Inhibitor {
    ScreenSaver(u32),
    Gnome(u32),
}

impl Inhibitor {
    const fn cookie(self) -> u32 {
        match self {
            Self::ScreenSaver(cookie) | Self::Gnome(cookie) => cookie,
        }
    }
}

/// Mutable bookkeeping guarded by a mutex so shared trackers stay sound.
#[derive(Debug, Default)]
struct Inner {
    requests: u32,
    inhibitor: Option<Inhibitor>,
}

/// Reference-counted display-sleep inhibitor backed by the desktop session bus.
///
/// This is the Linux counterpart of upstream's `DisplayRequestTracker`. Network or D-Bus calls happen while
/// holding the internal lock, so callers must not call back into the tracker from a signal handler; ordinary
/// playback control calls are fine.
#[derive(Debug)]
pub struct DisplayRequestTracker {
    connection: Option<Connection>,
    inner: Mutex<Inner>,
}

impl Default for DisplayRequestTracker {
    fn default() -> Self {
        Self::new()
    }
}

impl DisplayRequestTracker {
    /// Creates a tracker connected to the user's session bus.
    ///
    /// If no session bus is reachable the tracker still counts requests correctly and simply never acquires an
    /// inhibitor.
    #[must_use]
    pub fn new() -> Self {
        let connection = match Connection::session() {
            Ok(connection) => Some(connection),
            Err(error) => {
                debug!(%error, "session bus unavailable; display inhibitor will be a no-op");
                None
            }
        };
        Self::from_connection(connection)
    }

    /// Creates a tracker that sends its D-Bus requests over the given connection.
    ///
    /// Used by tests and callers that already own a session-bus connection.
    #[must_use]
    pub fn with_connection(connection: Connection) -> Self {
        Self::from_connection(Some(connection))
    }

    fn from_connection(connection: Option<Connection>) -> Self {
        Self {
            connection,
            inner: Mutex::new(Inner::default()),
        }
    }

    fn lock_inner(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Adds one display request; acquires the inhibitor when going from zero to one active request.
    ///
    /// A failed D-Bus call is logged and ignored; the request count still increases so the matching
    /// [`Self::request_release`] keeps the refcount balanced.
    pub fn request_active(&self) {
        let mut inner = self.lock_inner();
        inner.requests = inner.requests.saturating_add(1);
        if inner.requests == 1
            && inner.inhibitor.is_none()
            && let Some(connection) = &self.connection
        {
            inner.inhibitor = acquire(connection);
        }
    }

    /// Removes one display request; releases the inhibitor when the active count reaches zero.
    ///
    /// Extra releases beyond the active count are ignored.
    pub fn request_release(&self) {
        let mut inner = self.lock_inner();
        if inner.requests == 0 {
            return;
        }
        inner.requests -= 1;
        if inner.requests == 0
            && let Some(inhibitor) = inner.inhibitor.take()
            && let Some(connection) = &self.connection
        {
            release(connection, inhibitor);
        }
    }

    /// Whether at least one display request is active.
    #[must_use]
    pub fn is_active(&self) -> bool {
        self.lock_inner().requests > 0
    }

    /// Number of outstanding [`Self::request_active`] calls.
    #[must_use]
    pub fn active_requests(&self) -> u32 {
        self.lock_inner().requests
    }

    /// The cookie currently held from the desktop inhibitor, if any.
    ///
    /// Exposed mainly for diagnostics and tests; the service flavour is intentionally not part of the public
    /// contract.
    #[must_use]
    pub fn held_cookie(&self) -> Option<u32> {
        self.lock_inner().inhibitor.map(Inhibitor::cookie)
    }
}

impl Drop for DisplayRequestTracker {
    fn drop(&mut self) {
        let mut inner = self.lock_inner();
        inner.requests = 0;
        if let Some(inhibitor) = inner.inhibitor.take()
            && let Some(connection) = &self.connection
        {
            release(connection, inhibitor);
        }
    }
}

/// Tries the freedesktop ScreenSaver service first, then the GNOME session manager.
fn acquire(connection: &Connection) -> Option<Inhibitor> {
    match inhibit_screensaver(connection) {
        Ok(cookie) => return Some(Inhibitor::ScreenSaver(cookie)),
        Err(error) => {
            debug!(%error, "org.freedesktop.ScreenSaver inhibit unavailable; trying GNOME session manager");
        }
    }
    match inhibit_gnome(connection) {
        Ok(cookie) => Some(Inhibitor::Gnome(cookie)),
        Err(error) => {
            warn!(%error, "could not acquire a display inhibitor from the session bus");
            None
        }
    }
}

fn inhibit_screensaver(connection: &Connection) -> zbus::Result<u32> {
    let reply = connection.call_method(
        Some(SCREENSAVER_DEST),
        SCREENSAVER_PATH,
        Some(SCREENSAVER_IFACE),
        "Inhibit",
        &(APP_NAME, INHIBIT_REASON),
    )?;
    let cookie: u32 = reply.body().deserialize()?;
    if cookie == 0 {
        return Err(zbus::Error::Failure(
            "org.freedesktop.ScreenSaver.Inhibit returned cookie 0".into(),
        ));
    }
    Ok(cookie)
}

fn inhibit_gnome(connection: &Connection) -> zbus::Result<u32> {
    let reply = connection.call_method(
        Some(GNOME_DEST),
        GNOME_PATH,
        Some(GNOME_IFACE),
        "Inhibit",
        &(APP_NAME, APP_ID, 0u32, INHIBIT_REASON, 0u32),
    )?;
    let cookie: u32 = reply.body().deserialize()?;
    if cookie == 0 {
        return Err(zbus::Error::Failure(
            "org.gnome.SessionManager.Inhibit returned cookie 0".into(),
        ));
    }
    Ok(cookie)
}

fn release(connection: &Connection, inhibitor: Inhibitor) {
    let result = match inhibitor {
        Inhibitor::ScreenSaver(cookie) => connection.call_method(
            Some(SCREENSAVER_DEST),
            SCREENSAVER_PATH,
            Some(SCREENSAVER_IFACE),
            "UnInhibit",
            &(cookie,),
        ),
        Inhibitor::Gnome(cookie) => connection.call_method(
            Some(GNOME_DEST),
            GNOME_PATH,
            Some(GNOME_IFACE),
            "Uninhibit",
            &(cookie,),
        ),
    };
    if let Err(error) = result {
        debug!(%error, "releasing display inhibitor failed");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};
    use std::process::{Child, Command, Stdio};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    #[derive(Default)]
    struct MockState {
        inhibit_calls: Vec<Vec<String>>,
        uninhibit_calls: Vec<u32>,
        next_cookie: u32,
    }

    fn next_cookie(state: &mut MockState) -> u32 {
        state.next_cookie += 1;
        state.next_cookie
    }

    struct MockScreenSaver {
        state: Arc<Mutex<MockState>>,
    }

    #[zbus::interface(name = "org.freedesktop.ScreenSaver")]
    impl MockScreenSaver {
        fn inhibit(&self, app: String, reason: String) -> u32 {
            let mut state = self.state.lock().expect("mock state lock");
            state.inhibit_calls.push(vec![app, reason]);
            next_cookie(&mut state)
        }

        fn un_inhibit(&self, cookie: u32) {
            let mut state = self.state.lock().expect("mock state lock");
            state.uninhibit_calls.push(cookie);
        }
    }

    struct MockGnomeSessionManager {
        state: Arc<Mutex<MockState>>,
    }

    #[zbus::interface(name = "org.gnome.SessionManager")]
    impl MockGnomeSessionManager {
        #[allow(clippy::too_many_arguments)]
        fn inhibit(&self, app: String, app_id: String, xid: u32, reason: String, flags: u32) -> u32 {
            let mut state = self.state.lock().expect("mock state lock");
            state
                .inhibit_calls
                .push(vec![app, app_id, xid.to_string(), reason, flags.to_string()]);
            next_cookie(&mut state)
        }

        fn uninhibit(&self, cookie: u32) {
            let mut state = self.state.lock().expect("mock state lock");
            state.uninhibit_calls.push(cookie);
        }
    }

    /// Private `dbus-daemon --session` child used by the mock service tests.
    struct TestBus {
        child: Child,
        address: String,
        available: AtomicBool,
    }

    impl TestBus {
        fn start() -> Option<Self> {
            let mut child = match Command::new("dbus-daemon")
                .args(["--session", "--print-address=1", "--nofork"])
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()
            {
                Ok(child) => child,
                Err(error) => {
                    eprintln!("skipping D-Bus test: dbus-daemon not available: {error}");
                    return None;
                }
            };
            let stdout = child.stdout.take()?;
            let mut reader = BufReader::new(stdout);
            let mut address = String::new();
            if reader.read_line(&mut address).is_err() || address.trim().is_empty() {
                let _ = child.kill();
                let _ = child.wait();
                eprintln!("skipping D-Bus test: dbus-daemon did not print an address");
                return None;
            }
            Some(Self {
                child,
                address: address.trim().to_owned(),
                available: AtomicBool::new(true),
            })
        }

        fn address(&self) -> &str {
            &self.address
        }

        fn is_available(&self) -> bool {
            self.available.load(Ordering::Relaxed)
        }

        fn client(&self) -> Connection {
            zbus::blocking::connection::Builder::address(self.address())
                .expect("valid private bus address")
                .build()
                .expect("client connection to private bus")
        }

        fn serve_screensaver(&self, state: Arc<Mutex<MockState>>) -> Connection {
            let iface = MockScreenSaver { state };
            zbus::blocking::connection::Builder::address(self.address())
                .expect("valid private bus address")
                .serve_at(SCREENSAVER_PATH, iface)
                .expect("serve ScreenSaver interface")
                .name(SCREENSAVER_DEST)
                .expect("request ScreenSaver name")
                .build()
                .expect("service connection to private bus")
        }

        fn serve_gnome(&self, state: Arc<Mutex<MockState>>) -> Connection {
            let iface = MockGnomeSessionManager { state };
            zbus::blocking::connection::Builder::address(self.address())
                .expect("valid private bus address")
                .serve_at(GNOME_PATH, iface)
                .expect("serve GNOME session manager interface")
                .name(GNOME_DEST)
                .expect("request GNOME session manager name")
                .build()
                .expect("service connection to private bus")
        }
    }

    impl Drop for TestBus {
        fn drop(&mut self) {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }

    #[test]
    fn screen_saver_inhibitor_is_refcounted_and_released() {
        let Some(bus) = TestBus::start() else {
            return;
        };
        assert!(bus.is_available());
        let state = Arc::new(Mutex::new(MockState::default()));
        let _service = bus.serve_screensaver(Arc::clone(&state));
        let tracker = DisplayRequestTracker::with_connection(bus.client());

        assert!(!tracker.is_active());
        tracker.request_release();
        assert!(!tracker.is_active());

        tracker.request_active();
        tracker.request_active();
        assert!(tracker.is_active());
        assert_eq!(tracker.active_requests(), 2);
        assert_eq!(tracker.held_cookie(), Some(1));
        {
            let state = state.lock().expect("mock state lock");
            assert_eq!(state.inhibit_calls.len(), 1);
            assert_eq!(state.inhibit_calls[0][0], APP_NAME);
            assert_eq!(state.inhibit_calls[0][1], INHIBIT_REASON);
            assert!(state.uninhibit_calls.is_empty());
        }

        tracker.request_release();
        assert!(tracker.is_active());
        assert_eq!(tracker.active_requests(), 1);
        assert_eq!(state.lock().expect("mock state lock").uninhibit_calls.len(), 0);

        tracker.request_release();
        assert!(!tracker.is_active());
        assert_eq!(tracker.held_cookie(), None);
        assert_eq!(state.lock().expect("mock state lock").uninhibit_calls, vec![1]);

        // Extra release is a no-op and does not call UnInhibit again.
        tracker.request_release();
        assert_eq!(state.lock().expect("mock state lock").uninhibit_calls, vec![1]);

        // A new active cycle acquires a fresh cookie; dropping releases it.
        tracker.request_active();
        assert_eq!(tracker.held_cookie(), Some(2));
        assert_eq!(state.lock().expect("mock state lock").inhibit_calls.len(), 2);
        drop(tracker);
        assert_eq!(state.lock().expect("mock state lock").uninhibit_calls, vec![1, 2]);
    }

    #[test]
    fn falls_back_to_gnome_session_manager_when_screen_saver_is_absent() {
        let Some(bus) = TestBus::start() else {
            return;
        };
        let state = Arc::new(Mutex::new(MockState::default()));
        let _service = bus.serve_gnome(Arc::clone(&state));
        let tracker = DisplayRequestTracker::with_connection(bus.client());

        tracker.request_active();
        assert!(tracker.is_active());
        assert_eq!(tracker.held_cookie(), Some(1));
        {
            let state = state.lock().expect("mock state lock");
            assert_eq!(state.inhibit_calls.len(), 1);
            let call = &state.inhibit_calls[0];
            assert_eq!(call[0], APP_NAME);
            assert_eq!(call[1], APP_ID);
            assert_eq!(call[2], "0");
            assert_eq!(call[3], INHIBIT_REASON);
            assert_eq!(call[4], "0");
        }

        tracker.request_release();
        assert!(!tracker.is_active());
        assert_eq!(state.lock().expect("mock state lock").uninhibit_calls, vec![1]);
    }

    #[test]
    fn screensaver_is_preferred_when_both_services_are_present() {
        let Some(bus) = TestBus::start() else {
            return;
        };
        let ss_state = Arc::new(Mutex::new(MockState::default()));
        let gnome_state = Arc::new(Mutex::new(MockState::default()));
        let _ss_service = bus.serve_screensaver(Arc::clone(&ss_state));
        let _gnome_service = bus.serve_gnome(Arc::clone(&gnome_state));
        let tracker = DisplayRequestTracker::with_connection(bus.client());

        tracker.request_active();
        tracker.request_release();
        assert_eq!(ss_state.lock().expect("mock state lock").inhibit_calls.len(), 1);
        assert_eq!(ss_state.lock().expect("mock state lock").uninhibit_calls, vec![1]);
        assert!(
            gnome_state
                .lock()
                .expect("mock state lock")
                .inhibit_calls
                .is_empty()
        );
        assert!(
            gnome_state
                .lock()
                .expect("mock state lock")
                .uninhibit_calls
                .is_empty()
        );
    }

    #[test]
    fn tracker_without_a_connection_still_counts_requests() {
        let tracker = DisplayRequestTracker::from_connection(None);
        assert!(!tracker.is_active());
        tracker.request_active();
        assert!(tracker.is_active());
        assert_eq!(tracker.active_requests(), 1);
        assert_eq!(tracker.held_cookie(), None);
        tracker.request_release();
        assert!(!tracker.is_active());
        tracker.request_release();
        assert_eq!(tracker.active_requests(), 0);
    }
}
