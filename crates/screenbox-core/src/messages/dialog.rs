//! Async request messages: the sender asks the view layer for a dialog result (`AsyncRequestMessage<T>` upstream).
//!
//! These cross a thread boundary in a way the other messages do not. A coordinator running on a background thread
//! asks for a login dialog; the UI thread shows it and answers. The message itself still travels on the
//! thread-confined bus (the request is dispatched from the UI thread), but the *answer* arrives through a
//! [`ReplySlot`], which is `Send` when the answer is, so the asking thread can block on it.
//!
//! The cancellation token is the upstream one: a request that was cancelled before the dialog opened must be
//! dismissed rather than shown.

use crate::helpers::CancellationToken;
use crate::messaging::ReplySlot;

/// The credentials a user submitted to a login dialog
/// (`readonly record struct LoginDialogResult(string? Username, string Password, bool StoreCredential)`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoginDialogResult {
    /// The username; `None` when the dialog has no username field.
    pub username: Option<String>,
    /// The password.
    pub password: String,
    /// Whether the user asked to store the credential.
    pub store_credential: bool,
}

impl LoginDialogResult {
    /// Creates the result (`new LoginDialogResult(username, password, storeCredential)`).
    #[must_use]
    pub fn new(username: Option<String>, password: impl Into<String>, store_credential: bool) -> Self {
        Self {
            username,
            password: password.into(),
            store_credential,
        }
    }
}

/// Asks the view layer for credentials (`LoginDialogRequestMessage`).
///
/// The reply is `Some(LoginDialogResult)` when the user submitted, `None` when the dialog was dismissed — the
/// outer `Option` is upstream's `AsyncRequestMessage<LoginDialogResult?>`.
#[derive(Debug)]
pub struct LoginDialogRequestMessage {
    /// Dialog title.
    pub title: Option<String>,
    /// Dialog body text.
    pub text: Option<String>,
    /// Pre-filled username.
    pub default_username: Option<String>,
    /// Whether the dialog offers a "store credential" checkbox.
    pub ask_store_credential: bool,
    /// Cancels the request while the dialog is queued.
    pub cancellation_token: CancellationToken,
    slot: ReplySlot<Option<LoginDialogResult>>,
}

impl LoginDialogRequestMessage {
    /// Creates the request.
    #[must_use]
    pub fn new(
        title: Option<String>,
        text: Option<String>,
        default_username: Option<String>,
        ask_store_credential: bool,
        cancellation_token: CancellationToken,
    ) -> Self {
        Self {
            title,
            text,
            default_username,
            ask_store_credential,
            cancellation_token,
            slot: ReplySlot::new(),
        }
    }
}

/// Which button the user pressed in a question dialog (`QuestionDialogResult` upstream).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum QuestionDialogResult {
    /// The dialog was dismissed.
    #[default]
    None = 0,
    /// The primary action was chosen.
    Primary = 1,
    /// The secondary action was chosen.
    Secondary = 2,
}

/// Asks the view layer to show a question (`QuestionDialogRequestMessage`).
///
/// The reply is always a [`QuestionDialogResult`]; a dismissed dialog answers [`QuestionDialogResult::None`]
/// rather than failing, because the caller's next step is the same either way.
#[derive(Debug)]
pub struct QuestionDialogRequestMessage {
    /// Dialog title.
    pub title: Option<String>,
    /// Dialog body text.
    pub text: Option<String>,
    /// Label of the cancel button.
    pub cancel_text: Option<String>,
    /// Label of the primary action button.
    pub primary_action_text: Option<String>,
    /// Label of the secondary action button.
    pub secondary_action_text: Option<String>,
    /// Cancels the request while the dialog is queued.
    pub cancellation_token: CancellationToken,
    slot: ReplySlot<QuestionDialogResult>,
}

impl QuestionDialogRequestMessage {
    /// Creates the request.
    #[must_use]
    pub fn new(
        title: Option<String>,
        text: Option<String>,
        cancel_text: Option<String>,
        primary_action_text: Option<String>,
        secondary_action_text: Option<String>,
        cancellation_token: CancellationToken,
    ) -> Self {
        Self {
            title,
            text,
            cancel_text,
            primary_action_text,
            secondary_action_text,
            cancellation_token,
            slot: ReplySlot::new(),
        }
    }
}

impl crate::messaging::AsyncRequestMessage for LoginDialogRequestMessage {
    type Response = Option<LoginDialogResult>;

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

impl crate::messaging::AsyncRequestMessage for QuestionDialogRequestMessage {
    type Response = QuestionDialogResult;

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
