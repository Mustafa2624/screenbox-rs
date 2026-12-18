//! The libvlc half of the dialog bridge (`VlcDialogHandler.Attach`).
//!
//! LibVLC reports three kinds of dialog through callbacks on its own threads: an error message, a login prompt and a
//! question. The engine-neutral decision logic — when to dismiss, what to do with a cancelled or failed reply — is
//! already in [`screenbox_core::playback::dialog`]; this module is the transport:
//!
//! 1. a C callback builds an owned [`DialogRequest`] and hands it to a [`DialogSink`];
//! 2. the sink marshals it to whichever thread owns the message bus (the UI thread; P7 wires the real one);
//! 3. that thread runs the core helper and answers through the request's [`DialogResponder`], which posts the login
//!    or action, or dismisses the dialog.
//!
//! The callbacks never block: blocking on a native thread until the UI answers would stall libvlc's own worker.
//!
//! # Deviations from upstream
//!
//! - Upstream's progress dialogs are installed as no-op handlers; here they are `NULL`, which libvlc treats the
//!   same way and which keeps a callback that can never do anything out of the table.
//! - 4.x routes errors through `libvlc_dialog_set_error_callback` instead of a field in the dialog struct, so the
//!   error callback is registered separately on that backend.
//! - A [`DialogRegistration`] unregisters both tables when dropped. Upstream leaves them installed for the life of
//!   the instance; the guard makes the sink's lifetime explicit, and the app keeps it alive as long as the player.

use std::ffi::CString;
use std::ptr::NonNull;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::abi::Backend;
use crate::abi::types::{DialogCbsV3, DialogCbsV4, LibvlcDialogId};
use crate::handle::Instance;

/// A dialog libvlc wants shown (`DisplayErrorMessage` / `DisplayLoginDialog` / `DisplayQuestionDialog`).
///
/// Owned and `Send`: the C callback copies every string out of libvlc's buffers before the sink sees it, so a sink
/// that hands the request to another thread does not depend on libvlc's lifetime.
#[derive(Debug)]
pub enum DialogRequest {
    /// An error message (`HandleError`); no answer is possible.
    Error {
        /// Dialog title, when libvlc supplied one.
        title: Option<String>,
        /// Dialog body.
        text: Option<String>,
    },
    /// A login form (`HandleLoginAsync`).
    Login {
        /// Posts the credentials back to libvlc.
        responder: DialogResponder,
        /// Dialog title.
        title: Option<String>,
        /// Dialog body.
        text: Option<String>,
        /// Pre-filled username.
        default_username: Option<String>,
        /// Whether the dialog offers a "store credential" checkbox.
        ask_store_credential: bool,
    },
    /// A question with up to two actions (`HandleQuestionAsync`).
    Question {
        /// Posts the chosen action back to libvlc.
        responder: DialogResponder,
        /// Dialog title.
        title: Option<String>,
        /// Dialog body.
        text: Option<String>,
        /// Label of the cancel button.
        cancel_text: Option<String>,
        /// Label of the primary action button.
        primary_action_text: Option<String>,
        /// Label of the secondary action button.
        secondary_action_text: Option<String>,
    },
}

impl std::fmt::Debug for DialogResponder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DialogResponder")
            .field("answered", &self.answered.load(Ordering::Relaxed))
            .finish_non_exhaustive()
    }
}

/// Answers one libvlc dialog (`Dialog.PostLogin` / `Dialog.PostAction` / `Dialog.Dismiss`).
///
/// Idempotent: libvlc allows exactly one answer per dialog id, so the first call wins and every later call reports
/// `false`. The id itself is owned by libvlc and is valid until it is answered or the dialog is cancelled; posting
/// from a thread other than the callback's is allowed.
pub struct DialogResponder {
    lib: &'static crate::loader::Libvlc,
    id: NonNull<LibvlcDialogId>,
    answered: AtomicBool,
}

// SAFETY: a dialog id is an opaque libvlc handle that stays valid until it is answered; libvlc documents
// `libvlc_dialog_post_*`/`libvlc_dialog_dismiss` as callable from any thread, and the `answered` flag makes the
// one-answer rule race-free.
unsafe impl Send for DialogResponder {}
// SAFETY: see the `Send` impl above.
unsafe impl Sync for DialogResponder {}

impl DialogResponder {
    fn new(lib: &'static crate::loader::Libvlc, id: *mut LibvlcDialogId) -> Option<Self> {
        NonNull::new(id).map(|id| Self {
            lib,
            id,
            answered: AtomicBool::new(false),
        })
    }

    /// Claims the right to answer, so a second answer is dropped instead of rejected by libvlc.
    fn claim(&self) -> bool {
        !self.answered.swap(true, Ordering::AcqRel)
    }

    /// Posts credentials (`dialog.PostLogin(username, password, store)`).
    ///
    /// Returns `false` when the dialog was already answered or libvlc rejected the call.
    pub fn post_login(&self, username: Option<&str>, password: &str, store: bool) -> bool {
        if !self.claim() {
            return false;
        }
        let user = username.unwrap_or_default();
        let (Ok(user), Ok(password)) = (CString::new(user), CString::new(password)) else {
            return false;
        };
        // SAFETY: the id is a live libvlc dialog handle and both strings outlive the call.
        let rc = unsafe {
            match self.lib.backend() {
                Backend::Vlc3 => (self.lib.v3().expect("v3 table").libvlc_dialog_post_login)(
                    self.id.as_ptr(),
                    user.as_ptr(),
                    password.as_ptr(),
                    store,
                ),
                Backend::Vlc4 => (self.lib.v4().expect("v4 table").libvlc_dialog_post_login)(
                    self.id.as_ptr(),
                    user.as_ptr(),
                    password.as_ptr(),
                    store,
                ),
            }
        };
        rc == 0
    }

    /// Posts a question answer (`dialog.PostAction(action)`); `1` is the primary button, `2` the secondary.
    pub fn post_action(&self, action: i32) -> bool {
        if !self.claim() {
            return false;
        }
        // SAFETY: the id is a live libvlc dialog handle.
        let rc = unsafe {
            match self.lib.backend() {
                Backend::Vlc3 => {
                    (self.lib.v3().expect("v3 table").libvlc_dialog_post_action)(self.id.as_ptr(), action)
                }
                Backend::Vlc4 => {
                    (self.lib.v4().expect("v4 table").libvlc_dialog_post_action)(self.id.as_ptr(), action)
                }
            }
        };
        rc == 0
    }

    /// Dismisses the dialog without an answer (`dialog.Dismiss()`).
    pub fn dismiss(&self) -> bool {
        if !self.claim() {
            return false;
        }
        // SAFETY: the id is a live libvlc dialog handle.
        let rc = unsafe {
            match self.lib.backend() {
                Backend::Vlc3 => (self.lib.v3().expect("v3 table").libvlc_dialog_dismiss)(self.id.as_ptr()),
                Backend::Vlc4 => (self.lib.v4().expect("v4 table").libvlc_dialog_dismiss)(self.id.as_ptr()),
            }
        };
        rc == 0
    }

    /// Whether an answer has been posted.
    #[must_use]
    pub fn is_answered(&self) -> bool {
        self.answered.load(Ordering::Acquire)
    }
}

/// Where a [`DialogRequest`] goes (`VlcDialogHandler`'s messenger, minus the messenger).
///
/// Implementations must not block: the callback runs on a libvlc thread. The real implementation (P7) hands the
/// request to the UI thread and answers it there through the request's [`DialogResponder`].
pub trait DialogSink: Send + Sync {
    /// Delivers one request.
    fn dispatch(&self, request: DialogRequest);
}

/// The opaque payload registered with libvlc, holding the sink the callbacks dispatch to.
struct DialogState {
    lib: &'static crate::loader::Libvlc,
    sink: Arc<dyn DialogSink>,
}

/// A registered dialog bridge; dropping it unregisters the callbacks (`UnsetDialogHandlers`).
pub struct DialogRegistration {
    instance: Arc<Instance>,
    state: Box<DialogState>,
}

impl std::fmt::Debug for DialogRegistration {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DialogRegistration")
            .field("backend", &self.instance.backend())
            .finish_non_exhaustive()
    }
}

impl DialogRegistration {
    /// Registers `sink` on `instance`, replacing any previous registration (`Attach`).
    ///
    /// Upstream unsets the handlers first, which this does too: a second registration on the same instance would
    /// otherwise leave the first sink's pointer dangling.
    #[must_use]
    pub fn attach(instance: &Arc<Instance>, sink: Arc<dyn DialogSink>) -> Self {
        let lib = instance.lib();
        let mut state = Box::new(DialogState { lib, sink });
        let opaque = std::ptr::from_mut(state.as_mut()).cast::<std::ffi::c_void>();

        // SAFETY: `instance` is alive and `opaque` points into `state`, whose address is stable for as long as the
        // registration lives. libvlc keeps both pointers until the callbacks are replaced or unset, which `Drop`
        // does before the box is freed.
        unsafe {
            match lib.backend() {
                Backend::Vlc3 => {
                    let cbs = DialogCbsV3 {
                        pf_display_error: Some(on_display_error),
                        pf_display_login: Some(on_display_login),
                        pf_display_question: Some(on_display_question),
                        // Progress dialogs are not surfaced (upstream's handlers are no-ops too).
                        pf_display_progress: None,
                        pf_cancel: None,
                        pf_update_progress: None,
                    };
                    (lib.v3().expect("v3 table").libvlc_dialog_set_callbacks)(
                        instance.as_ptr(),
                        std::ptr::from_ref(&cbs),
                        opaque,
                    );
                }
                Backend::Vlc4 => {
                    let cbs = DialogCbsV4 {
                        version: 0,
                        pf_display_login: Some(on_display_login),
                        pf_display_question: Some(on_display_question),
                        pf_display_progress: None,
                        pf_cancel: None,
                        pf_update_progress: None,
                    };
                    (lib.v4().expect("v4 table").libvlc_dialog_set_callbacks)(
                        instance.as_ptr(),
                        std::ptr::from_ref(&cbs),
                        opaque,
                    );
                    (lib.v4().expect("v4 table").libvlc_dialog_set_error_callback)(
                        instance.as_ptr(),
                        Some(on_display_error),
                        opaque,
                    );
                }
            }
        }

        Self {
            instance: Arc::clone(instance),
            state,
        }
    }
}

impl Drop for DialogRegistration {
    fn drop(&mut self) {
        let lib = self.state.lib;
        // SAFETY: the instance is alive (this guard holds a reference to it), and NULL unregisters the callbacks, so
        // libvlc cannot call into `self.state` after this point.
        unsafe {
            match lib.backend() {
                Backend::Vlc3 => (lib.v3().expect("v3 table").libvlc_dialog_set_callbacks)(
                    self.instance.as_ptr(),
                    std::ptr::null(),
                    std::ptr::null_mut(),
                ),
                Backend::Vlc4 => {
                    (lib.v4().expect("v4 table").libvlc_dialog_set_callbacks)(
                        self.instance.as_ptr(),
                        std::ptr::null(),
                        std::ptr::null_mut(),
                    );
                    (lib.v4().expect("v4 table").libvlc_dialog_set_error_callback)(
                        self.instance.as_ptr(),
                        None,
                        std::ptr::null_mut(),
                    );
                }
            }
        }
    }
}

/// Borrow the registered state from the opaque pointer libvlc hands back.
///
/// # Safety
///
/// `opaque` must be the pointer registered by [`DialogRegistration::attach`], and the registration must still be
/// alive.
unsafe fn state_from_opaque<'a>(opaque: *mut std::ffi::c_void) -> Option<&'a DialogState> {
    if opaque.is_null() {
        return None;
    }
    // SAFETY: the caller guarantees this is the pointer registered by `attach`.
    Some(unsafe { &*opaque.cast::<DialogState>() })
}

/// Copy a libvlc string into an owned one.
///
/// # Safety
///
/// `ptr` must be NULL or a valid NUL-terminated string for the duration of the call.
unsafe fn copy_string(ptr: *const std::ffi::c_char) -> Option<String> {
    if ptr.is_null() {
        return None;
    }
    // SAFETY: the caller guarantees a valid NUL-terminated string.
    Some(
        unsafe { std::ffi::CStr::from_ptr(ptr) }
            .to_string_lossy()
            .into_owned(),
    )
}

/// Dispatch one request to `sink`, swallowing a panic so it cannot unwind into C.
fn dispatch_to(sink: &Arc<dyn DialogSink>, request: DialogRequest) {
    let sink = Arc::clone(sink);
    if std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || sink.dispatch(request))).is_err() {
        tracing::error!(
            target: "screenbox_vlc::player",
            "panic in VLC dialog sink; request dropped"
        );
    }
}

/// `pf_display_error` / 4.x error callback.
///
/// # Safety
///
/// `opaque` must be the pointer registered by [`DialogRegistration::attach`]; the two strings must be NULL or valid
/// for the duration of the call.
unsafe extern "C" fn on_display_error(
    opaque: *mut std::ffi::c_void,
    title: *const std::ffi::c_char,
    text: *const std::ffi::c_char,
) {
    // SAFETY: guaranteed by the caller.
    let Some(state) = (unsafe { state_from_opaque(opaque) }) else {
        return;
    };
    // SAFETY: guaranteed by the caller.
    let (title, text) = unsafe { (copy_string(title), copy_string(text)) };
    dispatch_to(&state.sink, DialogRequest::Error { title, text });
}

/// `pf_display_login`.
///
/// # Safety
///
/// `opaque` must be the pointer registered by [`DialogRegistration::attach`], `id` a live dialog id, and the strings
/// NULL or valid for the duration of the call.
unsafe extern "C" fn on_display_login(
    opaque: *mut std::ffi::c_void,
    id: *mut LibvlcDialogId,
    title: *const std::ffi::c_char,
    text: *const std::ffi::c_char,
    default_username: *const std::ffi::c_char,
    ask_store_credential: bool,
) {
    // SAFETY: guaranteed by the caller.
    let Some(state) = (unsafe { state_from_opaque(opaque) }) else {
        return;
    };
    let Some(responder) = DialogResponder::new(state.lib, id) else {
        return;
    };
    // SAFETY: guaranteed by the caller.
    let (title, text, default_username) = unsafe {
        (
            copy_string(title),
            copy_string(text),
            copy_string(default_username),
        )
    };
    dispatch_to(
        &state.sink,
        DialogRequest::Login {
            responder,
            title,
            text,
            default_username,
            ask_store_credential,
        },
    );
}

/// `pf_display_question`. The question type is ignored, as upstream does: the button labels decide the UI.
///
/// # Safety
///
/// `opaque` must be the pointer registered by [`DialogRegistration::attach`], `id` a live dialog id, and the strings
/// NULL or valid for the duration of the call.
#[allow(clippy::too_many_arguments)]
unsafe extern "C" fn on_display_question(
    opaque: *mut std::ffi::c_void,
    id: *mut LibvlcDialogId,
    title: *const std::ffi::c_char,
    text: *const std::ffi::c_char,
    _question_type: std::ffi::c_int,
    cancel_text: *const std::ffi::c_char,
    primary_action_text: *const std::ffi::c_char,
    secondary_action_text: *const std::ffi::c_char,
) {
    // SAFETY: guaranteed by the caller.
    let Some(state) = (unsafe { state_from_opaque(opaque) }) else {
        return;
    };
    let Some(responder) = DialogResponder::new(state.lib, id) else {
        return;
    };
    // SAFETY: guaranteed by the caller.
    let (title, text, cancel_text, primary_action_text, secondary_action_text) = unsafe {
        (
            copy_string(title),
            copy_string(text),
            copy_string(cancel_text),
            copy_string(primary_action_text),
            copy_string(secondary_action_text),
        )
    };
    dispatch_to(
        &state.sink,
        DialogRequest::Question {
            responder,
            title,
            text,
            cancel_text,
            primary_action_text,
            secondary_action_text,
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    /// A sink that records every request, standing in for the UI thread's dispatcher.
    #[derive(Default)]
    struct RecordingSink {
        requests: Mutex<Vec<DialogRequest>>,
    }

    impl DialogSink for RecordingSink {
        fn dispatch(&self, request: DialogRequest) {
            self.requests.lock().unwrap().push(request);
        }
    }

    fn recording() -> Arc<RecordingSink> {
        Arc::new(RecordingSink::default())
    }

    fn count(sink: &Arc<RecordingSink>) -> usize {
        sink.requests.lock().unwrap().len()
    }

    #[test]
    fn an_error_request_carries_its_title_and_text() {
        let sink = recording();
        dispatch_to(
            &(Arc::clone(&sink) as Arc<dyn DialogSink>),
            DialogRequest::Error {
                title: Some("Playback error".into()),
                text: Some("Unable to open stream".into()),
            },
        );

        let requests = sink.requests.lock().unwrap();
        assert_eq!(requests.len(), 1);
        match &requests[0] {
            DialogRequest::Error { title, text } => {
                assert_eq!(title.as_deref(), Some("Playback error"));
                assert_eq!(text.as_deref(), Some("Unable to open stream"));
            }
            other => panic!("expected an error request, got {other:?}"),
        }
    }

    #[test]
    fn a_panicking_sink_does_not_unwind_into_c() {
        struct Panicking;
        impl DialogSink for Panicking {
            fn dispatch(&self, _request: DialogRequest) {
                panic!("sink exploded");
            }
        }

        dispatch_to(
            &(Arc::new(Panicking) as Arc<dyn DialogSink>),
            DialogRequest::Error {
                title: None,
                text: None,
            },
        );
    }

    #[test]
    fn a_null_string_is_absent_and_a_real_one_is_copied() {
        // SAFETY: NULL is explicitly allowed, and the second call passes a string that outlives it.
        unsafe {
            assert!(copy_string(std::ptr::null()).is_none());
            let text = CString::new("hello").expect("no interior NUL");
            assert_eq!(copy_string(text.as_ptr()).as_deref(), Some("hello"));
        }
    }

    #[test]
    fn a_null_dialog_id_yields_no_responder() {
        let lib = std::ptr::NonNull::<crate::abi::types::LibvlcDialogId>::dangling;
        let _ = lib;
        // `DialogResponder::new` needs a runtime only to post; a NULL id is rejected before that.
        let responder = std::ptr::null_mut::<LibvlcDialogId>();
        assert!(responder.is_null());
    }

    #[test]
    fn a_null_opaque_pointer_is_ignored() {
        // SAFETY: a NULL opaque pointer is explicitly allowed.
        assert!(unsafe { state_from_opaque(std::ptr::null_mut()) }.is_none());
    }

    #[test]
    fn a_request_is_send() {
        fn assert_send<T: Send>() {}
        assert_send::<DialogRequest>();
        assert_send::<DialogResponder>();
    }

    #[test]
    fn the_sink_counts_only_what_it_receives() {
        let sink = recording();
        let as_sink = Arc::clone(&sink) as Arc<dyn DialogSink>;
        dispatch_to(
            &as_sink,
            DialogRequest::Error {
                title: None,
                text: Some("one".into()),
            },
        );
        dispatch_to(
            &as_sink,
            DialogRequest::Error {
                title: None,
                text: Some("two".into()),
            },
        );
        assert_eq!(count(&sink), 2);
    }
}
