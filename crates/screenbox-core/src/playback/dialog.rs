//! The engine-neutral half of the libvlc dialog bridge (`VlcDialogHandler`, minus libvlc).
//!
//! LibVLC reports three kinds of dialog through callbacks on its own threads: an error message, a login prompt
//! and a question. `VlcDialogHandler` forwards each one as a message on the app's messenger and — for the two
//! interactive kinds — waits for the view layer's answer. The port splits that class in two:
//!
//! | Upstream member | Port |
//! |---|---|
//! | `Attach(LibVLC)` (registers the callbacks on a libvlc instance) | P4-B3 (`screenbox-vlc`) |
//! | `DisplayErrorMessage(title, text)` → `HandleError` | [`handle_error`] |
//! | `HandleLoginAsync(title, text, defaultUsername, askStore, postLogin, dismiss, token)` | [`handle_login_async`] |
//! | `HandleQuestionAsync(title, text, cancelText, first, second, postAction, dismiss, token)` | [`handle_question_async`] |
//! | `SendDialogRequestAsync<TMessage, TResponse>` | [`send_dialog_request`] |
//! | `DisplayProgress` / `UpdateProgress` | not ported: intentional no-ops upstream, no message behind them |
//! | `TryDismiss(dismiss)` | a plain call: see "Deviations" |
//!
//! # How a reply is modelled
//!
//! Upstream awaits a `Task<TResponse>`: the recipient calls `msg.Reply(task)` and awaiting that task can throw
//! `OperationCanceledException` (the dialog was cancelled) or any other exception (the recipient reported a
//! failure, as `VlcDialogHandlerTests` does with `Task.FromException`). The port's [`ReplySlot`](crate::messaging::ReplySlot) only ever holds
//! a value, so "the wait failed" and "the wait was cancelled" cannot be expressed in the reply type itself.
//!
//! They are expressed by the caller instead: [`send_dialog_request`] takes a `wait` closure that receives the
//! [`AsyncRequestHandle`] and returns a [`DialogReply<T>`] — the three ways upstream's `await` can finish, plus
//! the case where nobody claimed the request. Tests script that closure; P4-B3's libvlc bridge blocks on the
//! slot and maps its timeout/cancellation onto the same enum. The decision logic after the reply is here, once,
//! so the C# tests' four outcomes (answer / no recipient / recipient failed / cancelled) are all reachable
//! without a libvlc instance.
//!
//! # Cancellation order
//!
//! Upstream checks the token three times, and each check has a different consequence:
//!
//! 1. before sending: no message goes out and no callback runs (`HandleQuestionAsync` cancelled before the
//!    dialog is claimed sends nothing);
//! 2. after the wait fails: the `dismiss` callback is skipped when the failure was a cancellation;
//! 3. after a reply arrived: `onResponse` is skipped and nothing is dismissed — the dialog is already gone.
//!
//! A cancellation while waiting surfaces as `OperationCanceledException`, which is [`DialogReply::Cancelled`] and
//! returns without dismissing (upstream's `catch (OperationCanceledException) { return; }`).
//!
//! # Deviations
//!
//! - **`TryDismiss`.** Upstream wraps `dismiss()` in `try/catch` because a WinRT `Dialog.Dismiss()` can throw. Rust
//!   closures return `()`, so the helper has nothing to catch and the callback is called directly.
//! - **No blocking inside these functions.** The upstream method is `async` and runs its continuation on whatever
//!   context awaits the task; the port's functions are synchronous and run the callbacks on the calling thread.
//!   P4-B3 is responsible for calling them on the thread that owns the player and the bus (the UI thread), since
//!   the libvlc callback arrives on a native thread.
//! - **`DisplayProgress`/`UpdateProgress`** are intentionally not ported: upstream returns `Task.CompletedTask`
//!   and never touches the dialog, so there is no behaviour to keep.

use crate::enums::{NotificationKind, NotificationLevel};
use crate::helpers::CancellationToken;
use crate::messages::{
    LoginDialogRequestMessage, LoginDialogResult, NotificationMessage, QuestionDialogRequestMessage,
    QuestionDialogResult,
};
use crate::messaging::{AsyncRequestHandle, MessageBus};

/// How waiting for a dialog answer finished (`await request.Response` upstream).
///
/// `T` is the message's reply type. [`Answered`](Self::Answered) carries the value; the other three correspond to
/// the ways the `await` does not produce one, which upstream distinguishes by which `catch` clause catches them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DialogReply<T> {
    /// A recipient answered; the inner value is the reply (for a login dialog, `None` means "dismissed").
    Answered(T),
    /// Nobody claimed the request (`!AsyncRequestMessage.HasReceivedResponse`); the `wait` closure is never called
    /// in this case.
    Unclaimed,
    /// The wait failed with an error (`await request.Response` threw something other than
    /// `OperationCanceledException`); the reply is unusable.
    Failed,
    /// The wait was cancelled (`OperationCanceledException`).
    Cancelled,
}

/// Publishes a libvlc error dialog as an error notification (`HandleError`).
///
/// The notification is `NotificationLevel::Error` with `NotificationKind::None` (not `MediaLoadFailed`: it is the
/// engine's own error dialog, not the media-loading path), title `title ?? ""` and message `text ?? ""`.
pub fn handle_error(messages: &MessageBus, title: Option<&str>, text: Option<&str>) {
    let message = NotificationMessage::new(NotificationLevel::Error, NotificationKind::None)
        .title(title.unwrap_or_default())
        .message(text.unwrap_or_default());
    messages.broadcast(message);
}

/// The text of a libvlc login dialog (`DisplayLoginDialog`'s parameters).
#[derive(Clone, Copy, Debug, Default)]
pub struct LoginPrompt<'a> {
    /// Dialog title.
    pub title: Option<&'a str>,
    /// Dialog body text.
    pub text: Option<&'a str>,
    /// Pre-filled username.
    pub default_username: Option<&'a str>,
    /// Whether the dialog offers a "store credential" checkbox.
    pub ask_store_credential: bool,
}

impl<'a> LoginPrompt<'a> {
    /// Creates a prompt with no title, text or default username and no store checkbox.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            title: None,
            text: None,
            default_username: None,
            ask_store_credential: false,
        }
    }
}

/// The text of a libvlc question dialog (`DisplayQuestionDialog`'s parameters).
///
/// `DialogQuestionType` is not carried: upstream's handler ignores it and the button labels decide what the UI
/// shows.
#[derive(Clone, Copy, Debug, Default)]
pub struct QuestionPrompt<'a> {
    /// Dialog title.
    pub title: Option<&'a str>,
    /// Dialog body text.
    pub text: Option<&'a str>,
    /// Label of the cancel button.
    pub cancel_text: Option<&'a str>,
    /// Label of the primary action button.
    pub primary_action_text: Option<&'a str>,
    /// Label of the secondary action button.
    pub secondary_action_text: Option<&'a str>,
}

impl<'a> QuestionPrompt<'a> {
    /// Creates a prompt with no texts.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            title: None,
            text: None,
            cancel_text: None,
            primary_action_text: None,
            secondary_action_text: None,
        }
    }
}

/// Asks the view layer for login credentials and routes the answer to libvlc's callbacks (`HandleLoginAsync`).
///
/// Broadcasts a [`LoginDialogRequestMessage`] and then:
///
/// - the token was already cancelled → nothing is sent and no callback runs;
/// - no recipient claimed the message → `dismiss()`;
/// - `Answered(Some(credentials))` → `post_login(username, password, store_credential)`;
/// - `Answered(None)` (the dialog was dismissed) → `dismiss()`;
/// - `Failed` → `dismiss()`, unless the token was cancelled in the meantime;
/// - `Cancelled` → nothing;
/// - `Answered` but the token was cancelled while waiting → nothing.
///
/// The `wait` closure is only called when a recipient claimed the request.
pub fn handle_login_async<W>(
    messages: &MessageBus,
    prompt: LoginPrompt<'_>,
    post_login: impl FnOnce(Option<String>, String, bool),
    dismiss: impl Fn(),
    token: &CancellationToken,
    wait: W,
) where
    W: FnOnce(AsyncRequestHandle<Option<LoginDialogResult>>) -> DialogReply<Option<LoginDialogResult>>,
{
    let request = LoginDialogRequestMessage::new(
        prompt.title.map(str::to_string),
        prompt.text.map(str::to_string),
        prompt.default_username.map(str::to_string),
        prompt.ask_store_credential,
        token.clone(),
    );
    send_dialog_request(
        || messages.send_async_request(request),
        wait,
        token,
        "login",
        |credentials| match credentials {
            Some(login) => post_login(login.username, login.password, login.store_credential),
            None => dismiss(),
        },
        &dismiss,
    );
}

/// Asks the view layer a question and routes the answer to libvlc's callbacks (`HandleQuestionAsync`).
///
/// Broadcasts a [`QuestionDialogRequestMessage`] and then:
///
/// - `Answered(Primary)` → `post_action(1)` (`dialog.PostAction(1)`);
/// - `Answered(Secondary)` → `post_action(2)`;
/// - `Answered(None)` → `dismiss()`;
/// - the token was cancelled, or the wait was cancelled → neither callback runs;
/// - no recipient claimed the request, or the wait failed (with a live token) → `dismiss()`.
///
/// The same [`send_dialog_request`] rules as [`handle_login_async`] apply to the order of the token checks.
pub fn handle_question_async<W>(
    messages: &MessageBus,
    prompt: QuestionPrompt<'_>,
    post_action: impl FnOnce(i32),
    dismiss: impl Fn(),
    token: &CancellationToken,
    wait: W,
) where
    W: FnOnce(AsyncRequestHandle<QuestionDialogResult>) -> DialogReply<QuestionDialogResult>,
{
    let request = QuestionDialogRequestMessage::new(
        prompt.title.map(str::to_string),
        prompt.text.map(str::to_string),
        prompt.cancel_text.map(str::to_string),
        prompt.primary_action_text.map(str::to_string),
        prompt.secondary_action_text.map(str::to_string),
        token.clone(),
    );
    send_dialog_request(
        || messages.send_async_request(request),
        wait,
        token,
        "question",
        |result| match result {
            QuestionDialogResult::Primary => post_action(1),
            QuestionDialogResult::Secondary => post_action(2),
            QuestionDialogResult::None => dismiss(),
        },
        &dismiss,
    );
}

/// The body of `VlcDialogHandler.SendDialogRequestAsync`: sends one async request and applies the reply.
///
/// `send` builds the message and hands it to the bus, returning the handle. `wait` is only invoked when a
/// recipient claimed the request; it produces the [`DialogReply`]. `on_response` handles an answered reply that
/// arrived before cancellation; `dismiss` is the libvlc callback for "the user is not going to answer".
/// `dialog_kind` only appears in the warning log when the wait failed.
pub fn send_dialog_request<T, S, W, R, D>(
    send: S,
    wait: W,
    token: &CancellationToken,
    dialog_kind: &'static str,
    on_response: R,
    dismiss: D,
) where
    T: Send + 'static,
    S: FnOnce() -> AsyncRequestHandle<T>,
    W: FnOnce(AsyncRequestHandle<T>) -> DialogReply<T>,
    R: FnOnce(T),
    D: Fn(),
{
    // Check 1: the request was cancelled before the dialog could be shown.
    if token.is_cancelled() {
        return;
    }

    let handle = send();
    let reply = if handle.is_claimed() {
        wait(handle)
    } else {
        DialogReply::Unclaimed
    };

    let response = match reply {
        // `catch (OperationCanceledException) { return; }`
        DialogReply::Cancelled => return,
        // `catch (Exception ex) { LogWarning(...); if (!token.IsCancellationRequested) TryDismiss(dismiss); }`
        DialogReply::Failed => {
            tracing::warn!(kind = dialog_kind, "Failed to display VLC dialog.");
            if !token.is_cancelled() {
                dismiss();
            }
            return;
        }
        // `if (!request.HasReceivedResponse) { TryDismiss(dismiss); return; }`
        DialogReply::Unclaimed => {
            dismiss();
            return;
        }
        DialogReply::Answered(response) => response,
    };

    // Check 3: cancelled while the reply was in flight.
    if token.is_cancelled() {
        return;
    }

    on_response(response);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::messages::LoginDialogResult;
    use std::cell::RefCell;
    use std::rc::Rc;

    #[test]
    fn an_error_becomes_a_titled_error_notification() {
        let bus = MessageBus::new();
        let seen = Rc::new(RefCell::new(Vec::new()));
        let log = Rc::clone(&seen);
        let _subscription = bus.subscribe(move |message: &mut NotificationMessage| {
            log.borrow_mut().push(message.clone());
        });

        handle_error(&bus, Some("Playback error"), Some("Unable to open stream"));
        handle_error(&bus, None, None);

        let seen = seen.borrow();
        assert_eq!(seen.len(), 2);
        assert_eq!(seen[0].level, NotificationLevel::Error);
        assert_eq!(seen[0].kind, NotificationKind::None);
        assert_eq!(seen[0].title.as_deref(), Some("Playback error"));
        assert_eq!(seen[0].message.as_deref(), Some("Unable to open stream"));
        assert_eq!(seen[1].title.as_deref(), Some(""));
        assert_eq!(seen[1].message.as_deref(), Some(""));
    }

    #[test]
    fn an_already_cancelled_request_sends_nothing_and_runs_no_callback() {
        let bus = MessageBus::new();
        let token = CancellationToken::cancelled();
        let posted = Rc::new(RefCell::new(false));
        let dismissed = Rc::new(RefCell::new(false));

        let posted_in = Rc::clone(&posted);
        let dismissed_in = Rc::clone(&dismissed);
        handle_question_async(
            &bus,
            QuestionPrompt {
                title: Some("Question"),
                text: Some("Fix index?"),
                cancel_text: Some("Cancel"),
                primary_action_text: Some("Fix"),
                secondary_action_text: None,
            },
            move |_| *posted_in.borrow_mut() = true,
            move || *dismissed_in.borrow_mut() = true,
            &token,
            |_| panic!("the wait must not run for a cancelled request"),
        );

        assert!(!*posted.borrow());
        assert!(!*dismissed.borrow());
        assert_eq!(bus.registration_count(), 0);
    }

    #[test]
    fn a_claimed_request_replies_with_credentials() {
        use crate::messaging::AsyncRequestMessage;

        let bus = MessageBus::new();
        let _subscription = bus.subscribe(|message: &mut LoginDialogRequestMessage| {
            message.reply(Some(LoginDialogResult::new(Some("alice".into()), "secret", true)));
        });

        let posted = Rc::new(RefCell::new(None));
        let dismissed = Rc::new(RefCell::new(false));
        let posted_in = Rc::clone(&posted);
        let dismissed_in = Rc::clone(&dismissed);
        handle_login_async(
            &bus,
            LoginPrompt {
                title: Some("Login"),
                text: Some("Enter credentials"),
                default_username: Some("defaultUser"),
                ask_store_credential: true,
            },
            move |username, password, store| {
                *posted_in.borrow_mut() = Some((username, password, store));
            },
            move || *dismissed_in.borrow_mut() = true,
            &CancellationToken::new(),
            |handle| DialogReply::Answered(handle.try_take().expect("the slot holds the answer")),
        );

        assert_eq!(
            *posted.borrow(),
            Some((Some("alice".to_string()), "secret".to_string(), true))
        );
        assert!(!*dismissed.borrow());
    }

    #[test]
    fn no_claimed_recipient_dismisses_without_waiting() {
        let bus = MessageBus::new();
        let dismissed = Rc::new(RefCell::new(false));
        let dismissed_in = Rc::clone(&dismissed);

        handle_login_async(
            &bus,
            LoginPrompt {
                title: Some("Login"),
                ..LoginPrompt::new()
            },
            |_, _, _| panic!("nothing to post to"),
            move || *dismissed_in.borrow_mut() = true,
            &CancellationToken::new(),
            |_| panic!("an unclaimed request is not waited on"),
        );

        assert!(*dismissed.borrow());
    }

    #[test]
    fn a_request_cancelled_while_waiting_neither_posts_nor_dismisses() {
        let bus = MessageBus::new();
        let token = CancellationToken::new();
        // A recipient must claim the request, otherwise the handler takes the "nobody claimed" path.
        let _subscription = bus.subscribe(|message: &mut QuestionDialogRequestMessage| {
            use crate::messaging::AsyncRequestMessage;
            message.claim();
        });

        let posted = Rc::new(RefCell::new(false));
        let dismissed = Rc::new(RefCell::new(false));
        let posted_in = Rc::clone(&posted);
        let dismissed_in = Rc::clone(&dismissed);
        handle_question_async(
            &bus,
            QuestionPrompt {
                title: Some("Question"),
                text: Some("Fix index?"),
                cancel_text: Some("Cancel"),
                primary_action_text: Some("Fix"),
                secondary_action_text: None,
            },
            move |_| *posted_in.borrow_mut() = true,
            move || *dismissed_in.borrow_mut() = true,
            &token,
            |handle| {
                // The recipient gives up: the cancellation is what surfaces from the wait.
                token.cancel();
                let _ = handle;
                DialogReply::Cancelled
            },
        );

        assert!(!*posted.borrow());
        assert!(!*dismissed.borrow());
    }
}
