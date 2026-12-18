//! Chapter loading and storage (`VlcChapterList`).
//!
//! Two halves, as upstream: reading the descriptions out of libvlc, and holding the resulting cues on the playback
//! item so the seek bar can read them.
//!
//! # Why the cues are leaked once per load
//!
//! [`PlaybackItem::chapters`](screenbox_core::playback::PlaybackItem::chapters) returns `&[ChapterCue]`, borrowed
//! from the item, and the cues are replaced every time libvlc reports a length. A `Mutex<Vec<ChapterCue>>` cannot
//! hand out such a borrow: the guard would have to outlive the call. The item therefore stores a `&'static
//! [ChapterCue]` — one `Box<[ChapterCue]>` per load, deliberately leaked — and reads the pointer out of the mutex.
//! Loads happen a handful of times per item (on length change and on play), so the leak is bounded and tiny, and it
//! buys a sound, `unsafe`-free `&[ChapterCue]` with the lifetime the trait demands. [`ChapterList::snapshot`] gives
//! callers that want ownership a copy without leaking anything.

use std::sync::{Mutex, MutexGuard, PoisonError};

use screenbox_core::models::{ChapterCue, ChapterDescription};
use screenbox_core::time::TimeSpan;

use crate::handle::MediaPlayer;

use super::vlc_media;

/// The chapter cues of one playback item (`VlcChapterList`).
///
/// Always holds a slice; the empty list is the `'static` empty slice, so no load is needed before reading.
#[derive(Debug)]
pub struct ChapterList {
    cues: Mutex<&'static [ChapterCue]>,
}

impl Default for ChapterList {
    fn default() -> Self {
        Self::empty()
    }
}

impl ChapterList {
    /// An empty list.
    #[must_use]
    pub fn empty() -> Self {
        Self {
            cues: Mutex::new(&[]),
        }
    }

    fn lock(&self) -> MutexGuard<'_, &'static [ChapterCue]> {
        self.cues.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The cues, in playback order.
    ///
    /// The returned slice is `'static`: the allocation behind it is never freed, so a reader that keeps it while a
    /// load replaces the list still sees valid memory (the old generation).
    #[must_use]
    pub fn as_slice(&self) -> &'static [ChapterCue] {
        *self.lock()
    }

    /// The number of cues (`Count`).
    #[must_use]
    pub fn len(&self) -> usize {
        self.as_slice().len()
    }

    /// True when there are no cues.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.as_slice().is_empty()
    }

    /// The cue at `index`, if it is in range.
    #[must_use]
    pub fn get(&self, index: i32) -> Option<ChapterCue> {
        usize::try_from(index)
            .ok()
            .and_then(|index| self.as_slice().get(index))
            .cloned()
    }

    /// The first cue (`_chapters.FirstOrDefault()`).
    #[must_use]
    pub fn first(&self) -> Option<ChapterCue> {
        self.as_slice().first().cloned()
    }

    /// Replaces every cue, leaking the new allocation (see the module docs).
    pub fn replace(&self, cues: Vec<ChapterCue>) {
        let leaked: &'static [ChapterCue] = Box::leak(cues.into_boxed_slice());
        *self.lock() = leaked;
    }

    /// A copy of the cues, for callers that want ownership.
    #[must_use]
    pub fn snapshot(&self) -> Vec<ChapterCue> {
        self.as_slice().to_vec()
    }
}

/// Reads every chapter description libvlc reports for the current media (`VlcChapterList.Load`).
///
/// Upstream concatenates `FullChapterDescriptions(i)` over `0..TitleCount` when `ChapterCount > 0`, and otherwise
/// asks for the current title's chapters only. Both calls go through
/// [`crate::handle::MediaPlayer::full_chapter_descriptions`], which normalises 3.x milliseconds and 4.x
/// microseconds.
#[must_use]
pub fn descriptions(player: &MediaPlayer) -> Vec<ChapterDescription> {
    if player.chapter_count() > 0 {
        let mut all = Vec::new();
        for title in 0..player.title_count() {
            all.extend(player.full_chapter_descriptions(title));
        }
        all
    } else {
        player.full_chapter_descriptions(-1)
    }
}

/// Loads the cues for the current media, converted and sanitized against `natural_duration`
/// (`VlcChapterList.Load`).
///
/// `natural_duration` is the media's length, which the caller has just read from the player; passing
/// [`TimeSpan::ZERO`] when it is not known yet gives zero-length trailing chapters, which is what upstream does.
#[must_use]
pub fn load(player: &MediaPlayer, natural_duration: TimeSpan) -> Vec<ChapterCue> {
    let descriptions = descriptions(player);
    if descriptions.is_empty() {
        return Vec::new();
    }
    screenbox_core::helpers::chapter::from_vlc_descriptions(&descriptions, natural_duration)
}

/// Loads the cues into `list`, returning the first cue so the player can make it current.
///
/// This is `VlcChapterList.Load(vlcPlayer)` minus the identity check: the caller only ever passes its own item.
pub fn load_into(list: &ChapterList, player: &MediaPlayer, natural_duration: TimeSpan) -> Option<ChapterCue> {
    let cues = load(player, natural_duration);
    list.replace(cues);
    list.first()
}

/// The MRL of a media, percent-encoded as a `file://` URI when it is a plain path.
///
/// Used by the item's sub-item expansion, where libvlc has already produced an MRL and no encoding is needed; the
/// helper exists so a path that arrives without a scheme still becomes a valid location.
#[must_use]
pub fn sub_item_mrl(mrl: &str) -> String {
    if mrl.contains("://") {
        mrl.to_owned()
    } else {
        vlc_media::file_mrl(mrl)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_list_reports_nothing() {
        let list = ChapterList::empty();
        assert!(list.is_empty());
        assert_eq!(list.len(), 0);
        assert!(list.first().is_none());
        assert!(list.get(0).is_none());
        assert!(list.snapshot().is_empty());
    }

    #[test]
    fn a_load_replaces_the_previous_cues() {
        let list = ChapterList::empty();
        list.replace(vec![
            ChapterCue::new("Intro", TimeSpan::from_secs(0), TimeSpan::from_secs(10)),
            ChapterCue::new("Main", TimeSpan::from_secs(10), TimeSpan::from_secs(60)),
        ]);
        assert_eq!(list.len(), 2);
        assert_eq!(list.first().unwrap().title, "Intro");
        assert_eq!(list.get(1).unwrap().title, "Main");
        assert!(list.get(2).is_none());
        assert!(list.get(-1).is_none());

        list.replace(vec![ChapterCue::new(
            "Only",
            TimeSpan::ZERO,
            TimeSpan::from_secs(5),
        )]);
        assert_eq!(list.len(), 1);
        assert_eq!(list.first().unwrap().title, "Only");
    }

    #[test]
    fn a_slice_taken_before_a_load_stays_valid() {
        let list = ChapterList::empty();
        list.replace(vec![ChapterCue::new(
            "First",
            TimeSpan::ZERO,
            TimeSpan::from_secs(1),
        )]);
        let before = list.as_slice();
        list.replace(vec![ChapterCue::new(
            "Second",
            TimeSpan::ZERO,
            TimeSpan::from_secs(2),
        )]);
        // The old generation is still readable: it was leaked, not freed.
        assert_eq!(before.len(), 1);
        assert_eq!(before[0].title, "First");
        assert_eq!(list.first().unwrap().title, "Second");
    }

    #[test]
    fn a_scheme_is_not_double_encoded() {
        assert_eq!(sub_item_mrl("file:///tmp/a.mp4"), "file:///tmp/a.mp4");
        assert_eq!(sub_item_mrl("http://host/a.mp4"), "http://host/a.mp4");
        assert_eq!(sub_item_mrl("/tmp/a.mp4"), "file:///tmp/a.mp4");
    }
}
