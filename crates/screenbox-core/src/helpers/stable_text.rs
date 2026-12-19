//! Borrowed strings for view models whose text can change behind `&self`.
//!
//! Upstream view models are classes with `[ObservableProperty] string Name`, so `Name` returns a reference the caller
//! can hold for as long as the object lives. The port's canonical entities are shared as `Arc` and mutated through
//! interior mutability (`&self`), which rules out a plain `RwLock<String>` for anything whose accessor returns
//! `&str`: the borrow cannot outlive the lock guard.
//!
//! [`StableText`] therefore keeps the construction value in a `OnceLock<Box<str>>` and stores a *leaked* override
//! only after a real change. Creating a media view model allocates exactly one boxed string and leaks nothing; a
//! rename (a playlist name, a metadata title) leaks the new value, which is bounded by the number of renames — the
//! same lifetime a `&'static str` borrowed from a UI label would have.
//!
//! Equal writes are ignored, matching `SetProperty`'s `EqualityComparer<string>.Default` gate: a no-op write neither
//! leaks nor reports a change.

use std::fmt;
use std::sync::{OnceLock, PoisonError, RwLock};

/// A string that can be read as `&str` for the lifetime of the owner and replaced behind `&self`.
pub struct StableText {
    initial: OnceLock<Box<str>>,
    current: RwLock<Option<&'static str>>,
}

impl StableText {
    /// Creates the value with its construction text.
    #[must_use]
    pub fn new(text: impl Into<String>) -> Self {
        let initial = OnceLock::new();
        let _ = initial.set(text.into().into_boxed_str());
        Self {
            initial,
            current: RwLock::new(None),
        }
    }

    /// The current text, borrowed for as long as `self`.
    #[must_use]
    pub fn as_str(&self) -> &str {
        if let Some(value) = *self.current.read().unwrap_or_else(PoisonError::into_inner) {
            return value;
        }
        self.initial.get().map_or("", |text| text.as_ref())
    }

    /// Replaces the text; returns whether it changed.
    ///
    /// The new value is leaked so [`Self::as_str`] can keep returning `&str`. Writes that match the current text are
    /// ignored.
    pub fn set(&self, text: impl Into<String>) -> bool {
        let text = text.into();
        if self.as_str() == text {
            return false;
        }
        let leaked: &'static str = Box::leak(text.into_boxed_str());
        *self.current.write().unwrap_or_else(PoisonError::into_inner) = Some(leaked);
        true
    }

    /// The current text as an owned `String`.
    #[must_use]
    pub fn to_text(&self) -> String {
        self.as_str().to_string()
    }
}

impl Default for StableText {
    fn default() -> Self {
        Self::new("")
    }
}

impl fmt::Debug for StableText {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_tuple("StableText").field(&self.as_str()).finish()
    }
}

impl fmt::Display for StableText {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

impl From<&str> for StableText {
    fn from(text: &str) -> Self {
        Self::new(text)
    }
}

impl From<String> for StableText {
    fn from(text: String) -> Self {
        Self::new(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn construction_text_is_returned_without_leaking() {
        let text = StableText::new("Track");
        assert_eq!(text.as_str(), "Track");
        assert_eq!(text.to_text(), "Track");
        assert_eq!(text.to_string(), "Track");
        assert_eq!(StableText::default().as_str(), "");
    }

    #[test]
    fn equal_writes_are_ignored_and_different_writes_are_visible() {
        let text = StableText::new("A");
        assert!(!text.set("A"));
        assert_eq!(text.as_str(), "A");

        assert!(text.set("B"));
        assert_eq!(text.as_str(), "B");
        assert!(text.set(String::from("")));
        assert_eq!(text.as_str(), "");
    }

    #[test]
    fn references_stay_valid_across_writes() {
        let text = StableText::new("A");
        let first = text.as_str();
        text.set("B");
        // The old reference points at the leaked initial value and stays readable.
        assert_eq!(first, "A");
        assert_eq!(text.as_str(), "B");
    }
}
