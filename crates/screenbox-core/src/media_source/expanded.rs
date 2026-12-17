use std::sync::Arc;

use crate::time::TimeSpan;

use super::MediaSource;

/// A child media source produced by expanding a playlist or container (`ExpandedMediaItem`).
///
/// The upstream record is `(IMediaSource Source, string? Title = null, TimeSpan? Duration = null)`; the field
/// names here are the snake_case equivalents.
#[derive(Clone, Debug)]
pub struct ExpandedMediaItem {
    /// The child source, already created through the factory for the resolved path or URI.
    pub source: Arc<dyn MediaSource>,
    /// A pre-parsed title (for example from `#EXTINF`), when the playlist supplied one.
    pub title: Option<String>,
    /// A pre-parsed duration (for example from `#EXTINF`), when the playlist supplied a positive one.
    pub duration: Option<TimeSpan>,
}

impl ExpandedMediaItem {
    /// Creates an item from its source and optional pre-parsed metadata.
    #[must_use]
    pub fn new(source: Arc<dyn MediaSource>, title: Option<String>, duration: Option<TimeSpan>) -> Self {
        Self {
            source,
            title,
            duration,
        }
    }
}

impl PartialEq for ExpandedMediaItem {
    /// Record equality with upstream C# semantics: the source compares by reference (`Arc::ptr_eq`), the
    /// optional title and duration by value.
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.source, &other.source)
            && self.title == other.title
            && self.duration == other.duration
    }
}

impl Eq for ExpandedMediaItem {}
