//! Tracks and single-select track lists (`MediaTrack`, `AudioTrack`, `VideoTrack`, `SubtitleTrack`,
//! `SingleSelectTrackList<T>`, `ISubtitleTrackList`).
//!
//! Upstream splits a track into a WinRT base interface (`IMediaTrack`) and a `Screenbox.Core` class that adds the
//! language handling. The port keeps one flat struct per kind, because the WinRT half only ever contributed four
//! getters:
//!
//! | Upstream member | Port |
//! |---|---|
//! | `IMediaTrack.Id` | [`MediaTrack::id`] (`String`; the libvlc track id as text, `"-1"` for a pending external subtitle) |
//! | `IMediaTrack.Label` | [`MediaTrack::label`] (settable) |
//! | `IMediaTrack.Language` | [`MediaTrack::language`] (display name) |
//! | `IMediaTrack.LanguageTag` | [`MediaTrack::language_tag`] (BCP-47 tag, `""` when unknown) |
//! | `IMediaTrack.TrackKind` | [`MediaTrack::track_kind`] |
//!
//! # Label composition
//!
//! `MediaTrack` never shows the raw label when a language is known: `GetFullLabel` replaces an empty label with the
//! language name and appends the language in parentheses when both are present and differ
//! (`"Director commentary (English)"`). That rule is [`full_label`], and every constructor funnels through it, so a
//! track can never present two different labels for the same values.
//!
//! Language normalization is [`track_language`]: the raw value VLC reports
//! (`eng`) becomes a tag (`en`) and a display name (`English`); a value that is not a language at all becomes its
//! own display name with an empty tag.
//!
//! # Interior mutability
//!
//! Upstream's track list is a mutable C# object whose `SelectedIndex` property raises an event. The port exposes
//! the same object as a shared reference (`&SingleSelectTrackList<T>`): a playback item is held as
//! `Arc<dyn PlaybackItem>` and handed to the UI thread while libvlc's own threads may still append tracks and
//! rewrite the selected track's id. The list therefore guards its state with a mutex, and listeners run **after**
//! the lock is released so a listener may read the list or select another track without deadlocking.

use std::sync::{Arc, Mutex, PoisonError};

use crate::helpers::language::{TrackLanguage, track_language};
use crate::models::MediaFile;

/// What a track carries (`Windows.Media.Core.MediaTrackKind`).
///
/// Upstream takes the enum from WinRT. It is not persisted and never compared against a libvlc constant — the
/// backend maps libvlc's `TrackType` onto it — so only the three names matter; the discriminants follow the WinRT
/// declaration order.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum MediaTrackKind {
    /// An audio track.
    #[default]
    Audio = 0,
    /// A video track.
    Video = 1,
    /// A subtitle track (`TimedMetadata` in WinRT).
    TimedMetadata = 2,
}

impl MediaTrackKind {
    /// Every variant, in declaration order.
    pub const ALL: &'static [Self] = &[Self::Audio, Self::Video, Self::TimedMetadata];

    /// The number of variants.
    pub const COUNT: usize = Self::ALL.len();

    /// The WinRT integer value.
    #[must_use]
    pub const fn as_i32(self) -> i32 {
        self as i32
    }

    /// Decodes a WinRT integer value.
    #[must_use]
    pub const fn from_i32(value: i32) -> Option<Self> {
        match value {
            0 => Some(Self::Audio),
            1 => Some(Self::Video),
            2 => Some(Self::TimedMetadata),
            _ => None,
        }
    }

    /// The C# member name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Audio => "Audio",
            Self::Video => "Video",
            Self::TimedMetadata => "TimedMetadata",
        }
    }
}

/// Composes the label a track shows from its own label and its language name (`MediaTrack.GetFullLabel`).
///
/// - an empty label becomes the language, so a track with only `eng` shows `English`;
/// - both present and different becomes `"{label} ({language})"`;
/// - otherwise the label stands as written.
#[must_use]
pub fn full_label(label: &str, language: &str) -> String {
    if label.is_empty() {
        return language.to_string();
    }
    if !language.is_empty() && language != label {
        return format!("{label} ({language})");
    }
    label.to_string()
}

/// One selectable track (`MediaTrack` upstream).
///
/// The three concrete kinds ([`AudioTrack`], [`VideoTrack`], [`SubtitleTrack`]) are thin wrappers that fix
/// [`track_kind`](Self::track_kind) and, for audio and video, add a [`name`](AudioTrack::name); this struct holds
/// everything the UI binds to.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MediaTrack {
    /// The backend's track identifier as text (`Id`); `"-1"` marks an external subtitle that libvlc has not
    /// assigned an id to yet.
    pub id: String,
    /// The display label, already composed with the language (`Label`, settable upstream).
    pub label: String,
    /// The language display name (`Language`).
    language: String,
    /// The BCP-47 language tag (`LanguageTag`); empty when the raw value was not a language.
    language_tag: String,
    /// What this track carries (`TrackKind`).
    track_kind: MediaTrackKind,
}

impl MediaTrack {
    /// Creates a track from a raw language string (`MediaTrack(trackKind, id, label, language)`).
    ///
    /// The language is normalized first (`eng` → `en` / `English`), then [`full_label`] composes the label.
    /// `label` is the caller's label; the concrete track constructors pass their fallback name.
    #[must_use]
    pub fn new(track_kind: MediaTrackKind, id: impl Into<String>, label: &str, language: &str) -> Self {
        let TrackLanguage { tag, display_name } = track_language(language);
        Self {
            id: id.into(),
            label: full_label(label, &display_name),
            language: display_name,
            language_tag: tag,
            track_kind,
        }
    }

    /// The language display name (`Language`).
    #[must_use]
    pub fn language(&self) -> &str {
        &self.language
    }

    /// The BCP-47 language tag (`LanguageTag`), or `""` when the value was not a language.
    #[must_use]
    pub fn language_tag(&self) -> &str {
        &self.language_tag
    }

    /// What this track carries (`TrackKind`).
    #[must_use]
    pub fn track_kind(&self) -> MediaTrackKind {
        self.track_kind
    }

    /// The backend identifier (`Id`).
    #[must_use]
    pub fn id(&self) -> &str {
        &self.id
    }

    /// The display label (`Label`).
    #[must_use]
    pub fn label(&self) -> &str {
        &self.label
    }
}

impl std::fmt::Display for MediaTrack {
    /// The label, which is what every list control binds to.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.label)
    }
}

/// An audio track (`AudioTrack` upstream).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AudioTrack {
    /// The track itself.
    pub track: MediaTrack,
    /// The codec/format name VLC reports (`Name`).
    pub name: String,
}

impl AudioTrack {
    /// Creates an audio track (`new AudioTrack(id, name, label, language)`).
    ///
    /// `label` falls back to `name` when the caller has none (`base(MediaTrackKind.Audio, id, label ?? name,
    /// language)`); `None` and `Some("")` are different upstream (an empty label is composed with the language),
    /// which is why the fallback is an [`Option`].
    #[must_use]
    pub fn new(id: impl Into<String>, name: impl Into<String>, label: Option<&str>, language: &str) -> Self {
        let name = name.into();
        let label = label.unwrap_or(&name);
        Self {
            track: MediaTrack::new(MediaTrackKind::Audio, id, label, language),
            name,
        }
    }

    /// The codec/format name (`Name`).
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }
}

/// A video track (`VideoTrack` upstream).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VideoTrack {
    /// The track itself.
    pub track: MediaTrack,
    /// The codec/format name VLC reports (`Name`).
    pub name: String,
}

impl VideoTrack {
    /// Creates a video track (`new VideoTrack(id, name, label, language)`).
    #[must_use]
    pub fn new(id: impl Into<String>, name: impl Into<String>, label: Option<&str>, language: &str) -> Self {
        let name = name.into();
        let label = label.unwrap_or(&name);
        Self {
            track: MediaTrack::new(MediaTrackKind::Video, id, label, language),
            name,
        }
    }

    /// The codec/format name (`Name`).
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }
}

/// A subtitle track (`SubtitleTrack` upstream).
///
/// Every field defaults to empty, which is what an external subtitle not yet known to libvlc looks like
/// (`new SubtitleTrack("-1", file.Name)`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SubtitleTrack {
    /// The track itself; its kind is always [`MediaTrackKind::TimedMetadata`].
    pub track: MediaTrack,
}

impl SubtitleTrack {
    /// Creates a subtitle track (`new SubtitleTrack(id, label, language)`).
    ///
    /// The label is never `None` upstream (`label ?? string.Empty`), and an empty label is replaced by the language
    /// name on the way through [`full_label`].
    #[must_use]
    pub fn new(id: impl Into<String>, label: &str, language: &str) -> Self {
        Self {
            track: MediaTrack::new(MediaTrackKind::TimedMetadata, id, label, language),
        }
    }

    /// The track itself.
    #[must_use]
    pub fn track(&self) -> &MediaTrack {
        &self.track
    }
}

/// A listener for [`SingleSelectTrackList::set_selected_index`] changes.
///
/// Upstream is a `TypedEventHandler<ISingleSelectMediaTrackList, object?>` whose `args` is always `null`; the port
/// passes the new index instead, which is the only thing a recipient reads (`VlcMediaPlayer` forwards it, the
/// subtitle list maps it to an SPU id).
pub type SelectedIndexListener = Arc<dyn Fn(i32) + Send + Sync + 'static>;

struct TrackListInner<T> {
    tracks: Vec<T>,
    selected_index: i32,
    listeners: Vec<SelectedIndexListener>,
}

/// The base of a track list that has one selected entry (`SingleSelectTrackList<T>` upstream).
///
/// The selected index starts at `-1` ("no track selected") and the setter notifies listeners only when the value
/// actually changed. The list is shared and mutated through `&self`; see the module docs for why.
pub struct SingleSelectTrackList<T> {
    inner: Mutex<TrackListInner<T>>,
}

impl<T: std::fmt::Debug> std::fmt::Debug for SingleSelectTrackList<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let inner = self.lock();
        f.debug_struct("SingleSelectTrackList")
            .field("tracks", &inner.tracks)
            .field("selected_index", &inner.selected_index)
            .field("listeners", &inner.listeners.len())
            .finish()
    }
}

impl<T> Default for SingleSelectTrackList<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T> SingleSelectTrackList<T> {
    /// Creates an empty list with no selection (`new SingleSelectTrackList()`).
    #[must_use]
    pub fn new() -> Self {
        Self::with_tracks(Vec::new())
    }

    /// Creates a list from its tracks, with no selection.
    #[must_use]
    pub fn with_tracks(tracks: Vec<T>) -> Self {
        Self {
            inner: Mutex::new(TrackListInner {
                tracks,
                selected_index: -1,
                listeners: Vec::new(),
            }),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, TrackListInner<T>> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The number of tracks (`Count`).
    #[must_use]
    pub fn len(&self) -> usize {
        self.lock().tracks.len()
    }

    /// True when the list has no tracks (`Count == 0`).
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.lock().tracks.is_empty()
    }

    /// The selected index (`SelectedIndex`), or `-1` when nothing is selected.
    #[must_use]
    pub fn selected_index(&self) -> i32 {
        self.lock().selected_index
    }

    /// Sets the selected index, notifying listeners only when it actually changed (`SelectedIndex` setter).
    ///
    /// Returns whether the value changed. Every write — including the same value, or an out-of-range one — is
    /// stored as given, like the upstream field: the list never validates the index, and `-1` means "no track".
    pub fn set_selected_index(&self, index: i32) -> bool {
        let listeners = {
            let mut inner = self.lock();
            if index == inner.selected_index {
                return false;
            }
            inner.selected_index = index;
            inner.listeners.clone()
        };
        for listener in listeners {
            listener(index);
        }
        true
    }

    /// Registers a listener called with the new index after every real change
    /// (`SelectedIndexChanged += handler`).
    pub fn on_selected_index_changed(&self, listener: impl Fn(i32) + Send + Sync + 'static) {
        self.lock().listeners.push(Arc::new(listener));
    }

    /// Removes every listener, for teardown (`SelectedIndexChanged -= handler`).
    pub fn clear_selected_index_listeners(&self) {
        self.lock().listeners.clear();
    }

    /// Appends a track to the list (`TrackList.Add`).
    ///
    /// The backend's lists fill themselves from the parsed media; this is the seam they use, and it never changes
    /// the selection.
    pub fn push(&self, track: T) {
        self.lock().tracks.push(track);
    }

    /// Removes every track without touching the selection (`TrackList.Clear`).
    pub fn clear_tracks(&self) {
        self.lock().tracks.clear();
    }

    /// Re-reads the tracks from the media (`Refresh`).
    ///
    /// The base implementation is intentionally empty; `VlcAudioTrackList`/`VlcVideoTrackList` override it to
    /// re-read the media's track descriptions after a parse. It is a no-op here so a test double, or a list that is
    /// already current, does not have to care.
    pub fn refresh(&self) {}
}

impl<T: Clone> SingleSelectTrackList<T> {
    /// The track at `index` (`this[int]`), if the index is in range.
    #[must_use]
    pub fn get(&self, index: usize) -> Option<T> {
        self.lock().tracks.get(index).cloned()
    }

    /// The track at `index` where the index is a signed list index; `None` for a negative or out-of-range index.
    #[must_use]
    pub fn try_get(&self, index: i32) -> Option<T> {
        usize::try_from(index).ok().and_then(|index| self.get(index))
    }

    /// Every track, in list order (`IReadOnlyList<T>` materialised).
    #[must_use]
    pub fn to_vec(&self) -> Vec<T> {
        self.lock().tracks.clone()
    }

    /// Replaces every track without touching the selection (`TrackList.Clear` + add).
    pub fn replace_tracks(&self, tracks: Vec<T>) {
        self.lock().tracks = tracks;
    }
}

/// A subtitle list that can gain external subtitle files (`ISubtitleTrackList`).
///
/// Upstream adds only one capability to the single-select list: `AddExternalSubtitle(IStorageFile, bool select)`.
/// The port takes a [`MediaFile`] and splits the work in two, because the backend is the only thing that can hand
/// the file to libvlc:
///
/// - [`add_external_subtitle`](Self::add_external_subtitle) records the pending track (id `"-1"`) and selects it —
///   the engine-neutral half, which is all the UI and the tests need;
/// - the backend list overrides it to also register the file with the player, and calls
///   [`notify_track_added`](Self::notify_track_added) once libvlc assigns the real id.
pub trait SubtitleTrackList: Send + Sync + 'static {
    /// The underlying single-select list.
    fn tracks(&self) -> &SingleSelectTrackList<SubtitleTrack>;

    /// Adds an external subtitle (`AddExternalSubtitle(file, select)`).
    ///
    /// A file already present (same path, case-insensitive) is not added twice; when `select` is true the existing
    /// entry is selected instead. A new entry gets id `"-1"` and the file's name as its label, and is selected when
    /// `select` is true.
    fn add_external_subtitle(&self, file: &MediaFile, select: bool);

    /// Records that the engine assigned `track_id` to the selected pending track (`NotifyTrackAdded`).
    ///
    /// Upstream calls this when libvlc reports the SPU id for a subtitle the app added: the selected track still
    /// has the placeholder `"-1"` id, so it is rewritten in place.
    ///
    /// The id is text because libvlc 4.x ids are opaque strings (`"spu/4"`); 3.x's are decimal.
    fn notify_track_added(&self, track_id: &str);

    /// The pending external subtitles, in the order they were added.
    fn pending(&self) -> Vec<PendingSubtitle>;
}

/// An externally added subtitle whose libvlc id is not known yet (`LazySubtitleTrack`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingSubtitle {
    /// The file the user added.
    pub file: MediaFile,
    /// Index of its entry in the list.
    pub index: usize,
}

/// The engine-neutral implementation of [`SubtitleTrackList`] (upstream `VlcSubtitleTrackList` minus libvlc).
///
/// It keeps the pending external subtitles and the id rewriting, which is the whole behaviour of the upstream class
/// that is not libvlc calls; the backend wraps or replaces it to hand files to the player.
#[derive(Debug, Default)]
pub struct DefaultSubtitleTrackList {
    tracks: SingleSelectTrackList<SubtitleTrack>,
    pending: Mutex<Vec<PendingSubtitle>>,
}

impl DefaultSubtitleTrackList {
    /// Creates an empty list.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    fn pending_lock(&self) -> std::sync::MutexGuard<'_, Vec<PendingSubtitle>> {
        self.pending.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl SubtitleTrackList for DefaultSubtitleTrackList {
    fn tracks(&self) -> &SingleSelectTrackList<SubtitleTrack> {
        &self.tracks
    }

    fn add_external_subtitle(&self, file: &MediaFile, select: bool) {
        let existing = {
            let pending = self.pending_lock();
            pending
                .iter()
                .find(|pending| pending.file.path().eq_ignore_ascii_case(file.path()))
                .map(|pending| pending.index)
        };
        if let Some(index) = existing {
            if select {
                self.tracks.set_selected_index(i32::try_from(index).unwrap_or(-1));
            }
            return;
        }

        let index = self.tracks.len();
        self.tracks.push(SubtitleTrack::new("-1", file.name(), ""));
        self.pending_lock().push(PendingSubtitle {
            file: file.clone(),
            index,
        });

        if select {
            self.tracks.set_selected_index(i32::try_from(index).unwrap_or(-1));
        }
    }

    fn notify_track_added(&self, track_id: &str) {
        let selected = self.tracks.selected_index();
        let Some(index) = usize::try_from(selected).ok() else {
            return;
        };
        let current = self.tracks.get(index);
        let Some(current) = current else {
            return;
        };
        if current.track.id != "-1" {
            return;
        }
        let mut tracks = self.tracks.to_vec();
        if let Some(track) = tracks.get_mut(index) {
            track.track.id = track_id.to_owned();
            self.tracks.replace_tracks(tracks);
        }
    }

    fn pending(&self) -> Vec<PendingSubtitle> {
        self.pending_lock().clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_label_substitutes_the_language_and_parenthesizes_a_distinct_one() {
        // MediaTrack.GetFullLabel, verbatim.
        assert_eq!(full_label("", "English"), "English");
        assert_eq!(full_label("", ""), "");
        assert_eq!(full_label("Commentary", "English"), "Commentary (English)");
        assert_eq!(full_label("English", "English"), "English");
        assert_eq!(full_label("Commentary", ""), "Commentary");
    }

    #[test]
    fn a_track_normalizes_its_language_before_composing_the_label() {
        // `eng` converts to `en` and is named `English`; the label is composed from the display name.
        let track = MediaTrack::new(MediaTrackKind::Audio, "2", "", "eng");
        assert_eq!(track.language(), "English");
        assert_eq!(track.language_tag(), "en");
        assert_eq!(track.label(), "English");

        let labelled = AudioTrack::new("2", "AAC", Some("Director commentary"), "eng");
        assert_eq!(labelled.track.label(), "Director commentary (English)");
        assert_eq!(labelled.name(), "AAC");
        assert_eq!(labelled.track.track_kind(), MediaTrackKind::Audio);
    }

    #[test]
    fn a_free_form_language_is_its_own_name_and_has_no_tag() {
        let track = SubtitleTrack::new("1", "Forced", "Director commentary");
        assert_eq!(track.track.language(), "Director commentary");
        assert_eq!(track.track.language_tag(), "");
        assert_eq!(track.track.label(), "Forced (Director commentary)");
        assert_eq!(track.track.track_kind(), MediaTrackKind::TimedMetadata);
    }

    #[test]
    fn audio_and_video_tracks_fall_back_to_their_name_for_the_label() {
        // `AudioTrack(id, name)` passes `label ?? name`, so the codec name is the label.
        let audio = AudioTrack::new("1", "Opus", None, "");
        assert_eq!(audio.track.label(), "Opus");
        let video = VideoTrack::new("0", "H.264", Some(""), "");
        assert_eq!(video.track.label(), "", "an explicit empty label is kept");
        assert_eq!(video.name(), "H.264");
    }

    #[test]
    fn selecting_the_same_index_twice_notifies_once() {
        let list = SingleSelectTrackList::with_tracks(vec![
            AudioTrack::new("1", "Opus", None, "eng"),
            AudioTrack::new("2", "AAC", None, "jpn"),
        ]);
        assert_eq!(list.selected_index(), -1, "no selection by default");
        assert_eq!(list.len(), 2);
        assert_eq!(list.get(0).unwrap().track.id(), "1");

        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = Arc::clone(&seen);
        list.on_selected_index_changed(move |index| log.lock().unwrap().push(index));

        assert!(list.set_selected_index(0));
        assert!(!list.set_selected_index(0), "an equal write is dropped");
        assert!(list.set_selected_index(-1));
        assert_eq!(*seen.lock().unwrap(), [0, -1]);
    }

    #[test]
    fn a_listener_may_read_the_list_without_deadlocking() {
        let list = Arc::new(SingleSelectTrackList::with_tracks(vec![SubtitleTrack::new(
            "1", "English", "eng",
        )]));
        let seen = Arc::new(Mutex::new(None));
        let inner = Arc::clone(&list);
        let log = Arc::clone(&seen);
        list.on_selected_index_changed(move |index| {
            *log.lock().unwrap() = inner.get(index as usize).map(|track| track.track.label);
        });

        list.set_selected_index(0);
        assert_eq!(*seen.lock().unwrap(), Some("English".to_string()));
    }

    #[test]
    fn adding_an_external_subtitle_records_and_selects_it_once() {
        let list = DefaultSubtitleTrackList::new();
        let first = MediaFile::new("/media/film.srt");
        let second = MediaFile::new("/media/film.eng.srt");

        list.add_external_subtitle(&first, true);
        assert_eq!(list.tracks().len(), 1);
        assert_eq!(list.tracks().selected_index(), 0);
        assert_eq!(list.tracks().get(0).unwrap().track.id, "-1");
        assert_eq!(list.tracks().get(0).unwrap().track.label, "film.srt");

        // The same path again is not added twice, but selecting it is honoured.
        list.tracks().set_selected_index(-1);
        list.add_external_subtitle(&MediaFile::new("/MEDIA/Film.SRT"), true);
        assert_eq!(list.tracks().len(), 1);
        assert_eq!(list.tracks().selected_index(), 0);

        // A different file appends and becomes the selection.
        list.add_external_subtitle(&second, true);
        assert_eq!(list.tracks().len(), 2);
        assert_eq!(list.tracks().selected_index(), 1);
        assert_eq!(list.pending().len(), 2);
    }

    #[test]
    fn adding_without_selecting_leaves_the_selection_alone() {
        let list = DefaultSubtitleTrackList::new();
        list.add_external_subtitle(&MediaFile::new("/media/a.srt"), false);
        assert_eq!(list.tracks().len(), 1);
        assert_eq!(list.tracks().selected_index(), -1);
    }

    #[test]
    fn libvlc_assigns_the_id_to_the_selected_pending_track_only() {
        let list = DefaultSubtitleTrackList::new();
        list.add_external_subtitle(&MediaFile::new("/media/a.srt"), false);
        list.add_external_subtitle(&MediaFile::new("/media/b.srt"), true);

        list.notify_track_added("7");
        assert_eq!(list.tracks().get(1).unwrap().track.id, "7");
        assert_eq!(
            list.tracks().get(0).unwrap().track.id,
            "-1",
            "unselected track untouched"
        );

        // A second notification does not rewrite an id that is already real.
        list.notify_track_added("9");
        assert_eq!(list.tracks().get(1).unwrap().track.id, "7");
    }

    #[test]
    fn media_track_kind_pins_the_winrt_order() {
        assert_eq!(MediaTrackKind::Audio.as_i32(), 0);
        assert_eq!(MediaTrackKind::Video.as_i32(), 1);
        assert_eq!(MediaTrackKind::TimedMetadata.as_i32(), 2);
        assert_eq!(MediaTrackKind::COUNT, 3);
        assert_eq!(MediaTrackKind::from_i32(3), None);
        assert_eq!(MediaTrackKind::default(), MediaTrackKind::Audio);
    }

    #[test]
    fn refresh_is_a_no_op_on_the_base_list() {
        let list = SingleSelectTrackList::with_tracks(vec![SubtitleTrack::default()]);
        list.refresh();
        assert_eq!(list.len(), 1);
        assert_eq!(list.try_get(-1), None);
        assert!(list.get(5).is_none());
        list.clear_tracks();
        assert!(list.is_empty());
        assert!(list.get(0).is_none());
    }
}
