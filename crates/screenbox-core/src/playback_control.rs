//! Playback navigation over a queue session (`PlaybackControlService`).
//!
//! Upstream's service is stateless: "next", "previous" and "what happens when the current item ends" are
//! answers computed from a [`QueueSession`] and the active repeat mode. The one operation with external state
//! is single-file navigation into a neighboring folder, where the coordinator resolves the current file and
//! parses the file it lands on into a fresh queue. The port keeps the pure rules here and exposes the neighbour
//! rebuild through [`NeighboringQueueParser`], which the coordinator (P4-B6) implements over `QueueService`.
//!
//! The rules are ported one-for-one from upstream's `PlaybackControlService.cs` and covered by its
//! `PlaybackControlServiceTests`: an empty queue can never advance, a single item advances only with a
//! neighboring-file query or list repeat, a multi-item queue ignores the neighboring-file query at the list
//! end, and `previous` is allowed whenever something is selected (restarting the item is the player's job).

use std::sync::Arc;

use crate::enums::MediaPlaybackAutoRepeatMode;
use crate::models::{MediaFile, PlaybackNavigationResult, QueueSession, QueueSlot};
use crate::services::files::{next_supported_file, previous_supported_file};

/// Turns a neighboring file into the queue session the coordinator would navigate into.
///
/// Upstream calls `IQueueService.ParseQueueAsync(file)` and builds a new `QueueSession` from its result; P4-B6
/// owns the real implementation, so navigation logic depends on this seam instead. Returning `None` models a
/// parse failure (upstream's `ParseQueueAsync` returning an empty session has no current item).
pub trait NeighboringQueueParser<S: QueueSlot> {
    /// Parses `file` into the session holding it and any neighbors the container format expands to.
    fn parse_queue(&self, file: &MediaFile) -> Option<QueueSession<S>>;
}

/// Computes queue navigation (`PlaybackControlService`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PlaybackControlService;

impl PlaybackControlService {
    /// Creates the stateless service.
    #[must_use]
    pub const fn new() -> Self {
        Self
    }

    /// Whether "next" is available (`CanNext`).
    ///
    /// False for an empty queue or one with no current item. List repeat makes any non-empty selected queue
    /// advanceable; a single-item queue otherwise relies on a neighboring-file query; a multi-item queue is
    /// bounded by its last item regardless of the query.
    #[must_use]
    pub fn can_next<S: QueueSlot>(
        &self,
        session: &QueueSession<S>,
        repeat_mode: MediaPlaybackAutoRepeatMode,
    ) -> bool {
        let len = session.items().len();
        if len == 0 || session.current_index() < 0 {
            return false;
        }
        if repeat_mode == MediaPlaybackAutoRepeatMode::List {
            return true;
        }
        if len == 1 && session.neighboring_files_query().is_some() {
            return true;
        }
        i32::try_from(len).is_ok_and(|count| session.current_index() < count - 1)
    }

    /// Whether "previous" is available (`CanPrevious`).
    ///
    /// The repeat mode is ignored: with a single selected item libvlc restarts it, which is still "previous".
    #[must_use]
    pub fn can_previous<S: QueueSlot>(&self, session: &QueueSession<S>) -> bool {
        !session.is_empty() && session.current_index() >= 0
    }

    /// What to play when the current item reaches its end (`HandleMediaEnded`).
    ///
    /// List repeat wraps from the last item to the first; track repeat is left to the engine and yields `None`;
    /// every other mode advances normally when there is more than one item.
    #[must_use]
    pub fn handle_media_ended<S: QueueSlot>(
        &self,
        session: &QueueSession<S>,
        repeat_mode: MediaPlaybackAutoRepeatMode,
    ) -> Option<PlaybackNavigationResult<S>> {
        let len = session.items().len();
        if repeat_mode == MediaPlaybackAutoRepeatMode::List
            && len > 0
            && session.current_index() == i32::try_from(len).unwrap_or(i32::MAX) - 1
        {
            return session
                .items()
                .first()
                .map(|item| PlaybackNavigationResult::new(Arc::clone(item)));
        }
        match repeat_mode {
            // Track repeat is handled by the media player itself.
            MediaPlaybackAutoRepeatMode::Track => None,
            _ if len > 1 => self.get_next(session, repeat_mode),
            _ => None,
        }
    }

    /// The next item without touching neighboring files (`GetNext`).
    ///
    /// Returns the following item, wraps to the first under list repeat, and otherwise `None` at the list end.
    #[must_use]
    pub fn get_next<S: QueueSlot>(
        &self,
        session: &QueueSession<S>,
        repeat_mode: MediaPlaybackAutoRepeatMode,
    ) -> Option<PlaybackNavigationResult<S>> {
        if session.is_empty() || session.current_item().is_none() {
            return None;
        }
        if let Ok(position) = usize::try_from(session.current_index())
            && position + 1 < session.items().len()
        {
            let next = session.items().get(position + 1)?;
            return Some(PlaybackNavigationResult::new(Arc::clone(next)));
        }
        if repeat_mode == MediaPlaybackAutoRepeatMode::List {
            return session
                .items()
                .first()
                .map(|item| PlaybackNavigationResult::new(Arc::clone(item)));
        }
        None
    }

    /// The previous item without touching neighboring files (`GetPrevious`).
    ///
    /// Returns the preceding item, wraps to the last under list repeat, and otherwise `None` at the start.
    #[must_use]
    pub fn get_previous<S: QueueSlot>(
        &self,
        session: &QueueSession<S>,
        repeat_mode: MediaPlaybackAutoRepeatMode,
    ) -> Option<PlaybackNavigationResult<S>> {
        if session.is_empty() || session.current_item().is_none() {
            return None;
        }
        if let Ok(position) = usize::try_from(session.current_index())
            && position >= 1
        {
            let previous = session.items().get(position - 1)?;
            return Some(PlaybackNavigationResult::new(Arc::clone(previous)));
        }
        if repeat_mode == MediaPlaybackAutoRepeatMode::List {
            return session
                .items()
                .last()
                .map(|item| PlaybackNavigationResult::new(Arc::clone(item)));
        }
        None
    }

    /// Whether "next" can navigate by parsing the next neighboring file (`GetNextAsync`'s neighbor branch).
    ///
    /// `current_file` is the file resolved from the current item's source by the caller (`FilesService`); pass
    /// `None` when the source is not file-backed or cannot be resolved, which makes the neighbor branch yield
    /// `None` exactly like upstream's `ResolveFileAsync` returning null.
    #[must_use]
    pub fn get_next_async<S: QueueSlot>(
        &self,
        session: &QueueSession<S>,
        repeat_mode: MediaPlaybackAutoRepeatMode,
        current_file: Option<&MediaFile>,
        parser: &dyn NeighboringQueueParser<S>,
    ) -> Option<PlaybackNavigationResult<S>> {
        if session.items().len() == 1 && session.neighboring_files_query().is_some() {
            return self.get_next_neighboring(session, current_file?, parser);
        }
        self.get_next(session, repeat_mode)
    }

    /// Whether "previous" can navigate by parsing the previous neighboring file (`GetPreviousAsync`'s branch).
    #[must_use]
    pub fn get_previous_async<S: QueueSlot>(
        &self,
        session: &QueueSession<S>,
        repeat_mode: MediaPlaybackAutoRepeatMode,
        current_file: Option<&MediaFile>,
        parser: &dyn NeighboringQueueParser<S>,
    ) -> Option<PlaybackNavigationResult<S>> {
        if session.items().len() == 1 && session.neighboring_files_query().is_some() {
            return self.get_previous_neighboring(session, current_file?, parser);
        }
        self.get_previous(session, repeat_mode)
    }

    /// Navigates to the next supported file in the session's neighboring folder (`GetNeighboringNextAsync`).
    ///
    /// The parsed queue replaces the single-item session while inheriting its session-scoped state; the parsed
    /// session's own identifier becomes the new session's id.
    #[must_use]
    pub fn get_next_neighboring<S: QueueSlot>(
        &self,
        session: &QueueSession<S>,
        current_file: &MediaFile,
        parser: &dyn NeighboringQueueParser<S>,
    ) -> Option<PlaybackNavigationResult<S>> {
        let query = session.neighboring_files_query()?;
        let next_file = next_supported_file(current_file, query.as_ref())?;
        self.rebuild_queue(session, &next_file, parser)
    }

    /// Navigates to the previous supported file in the session's neighboring folder
    /// (`GetNeighboringPreviousAsync`).
    #[must_use]
    pub fn get_previous_neighboring<S: QueueSlot>(
        &self,
        session: &QueueSession<S>,
        current_file: &MediaFile,
        parser: &dyn NeighboringQueueParser<S>,
    ) -> Option<PlaybackNavigationResult<S>> {
        let query = session.neighboring_files_query()?;
        let previous_file = previous_supported_file(current_file, query.as_ref())?;
        self.rebuild_queue(session, &previous_file, parser)
    }

    /// Parses `file` and builds `new QueueSession(result.CurrentIndex, result.Items, session)`.
    fn rebuild_queue<S: QueueSlot>(
        &self,
        session: &QueueSession<S>,
        file: &MediaFile,
        parser: &dyn NeighboringQueueParser<S>,
    ) -> Option<PlaybackNavigationResult<S>> {
        let parsed = parser.parse_queue(file)?;
        let mut new_queue =
            QueueSession::with_current_index(parsed.current_index(), parsed.items().to_vec(), Some(session));
        new_queue.set_session_id(parsed.session_id());
        let next_item = Arc::clone(new_queue.current_item()?);
        Some(PlaybackNavigationResult::with_queue(new_queue, next_item))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::models::{MediaSlot, NeighboringFilesQuery, SessionId};

    type Slot = MediaSlot<String>;

    fn slot(name: &str) -> Arc<Slot> {
        Arc::new(MediaSlot::new(Arc::new(name.to_string()), None))
    }

    #[derive(Debug)]
    struct TestQuery {
        files: Vec<MediaFile>,
    }

    impl TestQuery {
        fn query(files: &[&str]) -> Arc<dyn NeighboringFilesQuery> {
            Arc::new(Self {
                files: files.iter().map(|path| MediaFile::new(*path)).collect(),
            })
        }
    }

    impl NeighboringFilesQuery for TestQuery {
        fn index_of(&self, file: &MediaFile) -> Option<usize> {
            self.files.iter().position(|candidate| candidate == file)
        }

        fn len(&self) -> usize {
            self.files.len()
        }

        fn files_in_range(&self, start: usize, end: usize) -> Vec<MediaFile> {
            let end = end.min(self.files.len());
            if start >= end {
                return Vec::new();
            }
            self.files[start..end].to_vec()
        }
    }

    struct FakeParser {
        session: Option<QueueSession<Slot>>,
    }

    impl NeighboringQueueParser<Slot> for FakeParser {
        fn parse_queue(&self, _file: &MediaFile) -> Option<QueueSession<Slot>> {
            self.session.clone()
        }
    }

    fn next_name(result: &PlaybackNavigationResult<Slot>) -> &str {
        result.next_item().media().as_str()
    }

    #[test]
    fn can_next_empty_queue_session_returns_false() {
        let service = PlaybackControlService::new();
        let mut queue = QueueSession::<Slot>::default();
        assert!(!service.can_next(&queue, MediaPlaybackAutoRepeatMode::None));
        assert!(!service.can_next(&queue, MediaPlaybackAutoRepeatMode::List));
        queue.set_neighboring_files_query(Some(TestQuery::query(&["/m/song1.mp3"])));
        assert!(!service.can_next(&queue, MediaPlaybackAutoRepeatMode::None));
    }

    #[test]
    fn can_next_no_current_item_returns_false() {
        let service = PlaybackControlService::new();
        let mut queue = QueueSession::new(vec![slot("song1")], None);
        queue.set_neighboring_files_query(Some(TestQuery::query(&["/m/song1.mp3"])));
        assert_eq!(queue.current_index(), -1);
        assert!(!service.can_next(&queue, MediaPlaybackAutoRepeatMode::None));
        assert!(!service.can_next(&queue, MediaPlaybackAutoRepeatMode::List));
    }

    #[test]
    fn can_next_single_item_requires_neighbor_or_list_repeat() {
        let service = PlaybackControlService::new();
        let item = slot("song1");
        let mut queue = QueueSession::single(Arc::clone(&item), None);

        assert!(!service.can_next(&queue, MediaPlaybackAutoRepeatMode::None));
        assert!(service.can_next(&queue, MediaPlaybackAutoRepeatMode::List));

        queue.set_neighboring_files_query(Some(TestQuery::query(&["/m/song1.mp3"])));
        assert!(service.can_next(&queue, MediaPlaybackAutoRepeatMode::None));
    }

    #[test]
    fn can_next_multi_item_disables_at_end_regardless_of_neighbor_query() {
        let service = PlaybackControlService::new();
        let mut queue = QueueSession::with_current_index(0, vec![slot("song1"), slot("song2")], None);
        assert!(service.can_next(&queue, MediaPlaybackAutoRepeatMode::None));

        queue.set_current_index(1);
        assert!(!service.can_next(&queue, MediaPlaybackAutoRepeatMode::None));

        queue.set_neighboring_files_query(Some(TestQuery::query(&["/m/song2.mp3"])));
        assert!(!service.can_next(&queue, MediaPlaybackAutoRepeatMode::None));
        assert!(service.can_next(&queue, MediaPlaybackAutoRepeatMode::List));
    }

    #[test]
    fn can_previous_checks_queue_session_is_non_empty() {
        let service = PlaybackControlService::new();
        let empty = QueueSession::<Slot>::default();
        assert!(!service.can_previous(&empty));

        let queue = QueueSession::single(slot("song1"), None);
        assert!(service.can_previous(&queue));

        let mut no_current = QueueSession::new(vec![slot("song1")], None);
        no_current.set_current_index(-1);
        assert!(!service.can_previous(&no_current));
    }

    #[test]
    fn get_next_multi_item_queue_session_navigates_to_next_item() {
        let service = PlaybackControlService::new();
        let mut queue = QueueSession::with_current_index(0, vec![slot("song1"), slot("song2")], None);
        let result = service
            .get_next(&queue, MediaPlaybackAutoRepeatMode::None)
            .expect("next item");
        assert_eq!(next_name(&result), "song2");
        assert!(result.updated_queue().is_none());

        // At the end with no repeat there is no next item.
        queue.set_current_index(1);
        assert!(
            service
                .get_next(&queue, MediaPlaybackAutoRepeatMode::None)
                .is_none()
        );

        // List repeat wraps to the first item.
        let wrapped = service
            .get_next(&queue, MediaPlaybackAutoRepeatMode::List)
            .expect("wrapped");
        assert_eq!(next_name(&wrapped), "song1");
    }

    #[test]
    fn get_previous_multi_item_queue_session_navigates_to_previous_item() {
        let service = PlaybackControlService::new();
        let mut queue = QueueSession::with_current_index(1, vec![slot("song1"), slot("song2")], None);
        let result = service
            .get_previous(&queue, MediaPlaybackAutoRepeatMode::None)
            .expect("previous item");
        assert_eq!(next_name(&result), "song1");

        // At the start with no repeat there is no previous item; list repeat wraps to the last.
        queue.set_current_index(0);
        assert!(
            service
                .get_previous(&queue, MediaPlaybackAutoRepeatMode::None)
                .is_none()
        );
        let wrapped = service
            .get_previous(&queue, MediaPlaybackAutoRepeatMode::List)
            .expect("wrapped");
        assert_eq!(next_name(&wrapped), "song2");
    }

    #[test]
    fn an_empty_or_unselected_queue_has_no_previous_or_next() {
        let service = PlaybackControlService::new();
        let empty = QueueSession::<Slot>::default();
        assert!(
            service
                .get_next(&empty, MediaPlaybackAutoRepeatMode::List)
                .is_none()
        );
        assert!(
            service
                .get_previous(&empty, MediaPlaybackAutoRepeatMode::List)
                .is_none()
        );

        let mut unselected = QueueSession::new(vec![slot("song1"), slot("song2")], None);
        assert!(
            service
                .get_next(&unselected, MediaPlaybackAutoRepeatMode::List)
                .is_none()
        );
        assert!(
            service
                .get_previous(&unselected, MediaPlaybackAutoRepeatMode::List)
                .is_none()
        );
        // An index past the end is no current item either.
        unselected.set_current_index(5);
        assert!(
            service
                .get_next(&unselected, MediaPlaybackAutoRepeatMode::List)
                .is_none()
        );
        assert!(
            service
                .get_previous(&unselected, MediaPlaybackAutoRepeatMode::List)
                .is_none()
        );
    }

    #[test]
    fn media_ended_advances_only_multi_item_queues_without_list_repeat() {
        let service = PlaybackControlService::new();
        let mut queue = QueueSession::with_current_index(0, vec![slot("song1"), slot("song2")], None);

        // Default mode on a multi-item queue advances to the next item.
        let next = service
            .handle_media_ended(&queue, MediaPlaybackAutoRepeatMode::None)
            .expect("next");
        assert_eq!(next_name(&next), "song2");

        // At the last item with list repeat it wraps to the first item.
        queue.set_current_index(1);
        let wrapped = service
            .handle_media_ended(&queue, MediaPlaybackAutoRepeatMode::List)
            .expect("wrapped");
        assert_eq!(next_name(&wrapped), "song1");

        // Track repeat is the engine's job in both modes.
        assert!(
            service
                .handle_media_ended(&queue, MediaPlaybackAutoRepeatMode::Track)
                .is_none()
        );

        // A single item ends unless list repeat wraps it to itself.
        let single = QueueSession::single(slot("song1"), None);
        assert!(
            service
                .handle_media_ended(&single, MediaPlaybackAutoRepeatMode::None)
                .is_none()
        );
        let repeated = service
            .handle_media_ended(&single, MediaPlaybackAutoRepeatMode::List)
            .expect("wrapped single item");
        assert_eq!(next_name(&repeated), "song1");
    }

    #[test]
    fn async_navigation_uses_the_neighbor_branch_only_for_single_item_queries() {
        let service = PlaybackControlService::new();
        let query = TestQuery::query(&["/m/a.mp3", "/m/b.mp3", "/m/c.mp3"]);
        let current = MediaFile::new("/m/a.mp3");

        let mut single = QueueSession::single(slot("a"), None);
        single.set_neighboring_files_query(Some(Arc::clone(&query)));

        let parsed_id = SessionId::new();
        let parsed = {
            let mut session = QueueSession::with_current_index(1, vec![slot("b1"), slot("b2")], None);
            session.set_session_id(parsed_id);
            session
        };
        let parser = FakeParser {
            session: Some(parsed),
        };

        // No resolved file: the neighbor branch yields null like upstream's ResolveFileAsync failure.
        assert!(
            service
                .get_next_async(&single, MediaPlaybackAutoRepeatMode::None, None, &parser)
                .is_none()
        );

        let result = service
            .get_next_async(
                &single,
                MediaPlaybackAutoRepeatMode::None,
                Some(&current),
                &parser,
            )
            .expect("navigated into the next file's queue");
        assert_eq!(next_name(&result), "b2");
        let rebuilt = result.updated_queue().expect("rebuilt queue");
        assert_eq!(rebuilt.items().len(), 2);
        assert_eq!(rebuilt.current_index(), 1);
        assert_eq!(rebuilt.session_id(), parsed_id);
        assert!(rebuilt.neighboring_files_query().is_some());

        // Previous walks the other way: from `/m/b.mp3` to `/m/a.mp3`.
        let middle = MediaFile::new("/m/b.mp3");
        let back = service
            .get_previous_async(&single, MediaPlaybackAutoRepeatMode::None, Some(&middle), &parser)
            .expect("navigated into the previous file's queue");
        assert_eq!(next_name(&back), "b2");

        // Multi-item sessions ignore the neighbor query and use the pure rule.
        let mut multi = QueueSession::with_current_index(0, vec![slot("a"), slot("b")], None);
        multi.set_neighboring_files_query(Some(query));
        let pure = service
            .get_next_async(&multi, MediaPlaybackAutoRepeatMode::None, None, &parser)
            .expect("pure next");
        assert_eq!(next_name(&pure), "b");
        assert!(pure.updated_queue().is_none());
    }

    #[test]
    fn neighbor_navigation_without_a_next_file_or_parse_result_yields_none() {
        let service = PlaybackControlService::new();
        let query = TestQuery::query(&["/m/a.mp3"]);
        let mut single = QueueSession::single(slot("a"), None);
        single.set_neighboring_files_query(Some(query));
        let parser = FakeParser { session: None };

        // At the last (only) file there is no next supported file.
        let current = MediaFile::new("/m/a.mp3");
        assert!(service.get_next_neighboring(&single, &current, &parser).is_none());
        // Parsing failure propagates as None.
        let other_query = TestQuery::query(&["/m/a.mp3", "/m/b.mp3"]);
        single.set_neighboring_files_query(Some(other_query));
        assert!(service.get_next_neighboring(&single, &current, &parser).is_none());
    }
}
