//! Cooperative cancellation.
//!
//! Upstream passes `CancellationToken` (the BCL type) through dialog requests, queue creation and library
//! refresh. The port needs the same "one flag, many observers" semantics but nothing else from the BCL type:
//! the async waiting that `CancellationToken.Register` exists for belongs to the app layer (P7-B1), which can
//! poll [`CancellationToken::is_cancelled`] or bridge to a tokio `Notify`.
//!
//! Clones share the flag, so cancelling one handle cancels all of them — the .NET behaviour.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// A cloneable cancellation flag.
#[derive(Clone, Debug, Default)]
pub struct CancellationToken {
    cancelled: Arc<AtomicBool>,
}

impl CancellationToken {
    /// A token that is not cancelled.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// A token that is already cancelled, for call sites that abort immediately.
    #[must_use]
    pub fn cancelled() -> Self {
        let token = Self::new();
        token.cancel();
        token
    }

    /// Cancels every clone of this token. Idempotent.
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Release);
    }

    /// Whether [`Self::cancel`] has been called on any clone.
    #[must_use]
    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Acquire)
    }

    /// True when the token is still live; the usual guard clause.
    #[must_use]
    pub fn is_active(&self) -> bool {
        !self.is_cancelled()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cancelling_one_clone_cancels_all_of_them() {
        let token = CancellationToken::new();
        let observer = token.clone();
        assert!(token.is_active());
        assert!(!observer.is_cancelled());

        token.cancel();
        assert!(observer.is_cancelled(), "clones share the flag");
        assert!(token.is_cancelled());

        // Idempotent.
        observer.cancel();
        assert!(observer.is_cancelled());
    }

    #[test]
    fn cancelled_constructor_starts_cancelled() {
        assert!(CancellationToken::cancelled().is_cancelled());
        assert!(!CancellationToken::default().is_cancelled());
    }
}
