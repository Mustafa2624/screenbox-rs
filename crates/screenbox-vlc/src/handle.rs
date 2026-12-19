//! Safe RAII wrappers over libvlc handles, and the event bridge between the two ABIs.
//!
//! [`Instance`], [`Media`] and [`MediaPlayer`] each own one libvlc object and release it in `Drop`. No raw pointer
//! escapes the crate: the `pub(crate)` accessors exist only so the sibling `player` module can build the
//! engine-neutral contracts on top.
//!
//! # Threading
//!
//! * Every handle here is **`Send + Sync`**. libvlc's objects are reference-counted and documented as callable from
//!   any thread (`libvlc_media_*` and `libvlc_media_player_*` take their own locks); each wrapper owns exactly one
//!   reference and releases it once, in `Drop`, so a handle may be moved or shared freely. This is what lets
//!   [`crate::player`] satisfy the engine-neutral contracts, whose playback item is `Send + Sync` and whose player is
//!   `Box<dyn MediaPlayer>` (`'static`).
//! * Event callbacks arrive on **libvlc's own threads**, never on the thread that called [`MediaPlayer::play`].
//!   [`EventHandler`] is therefore `Send + Sync`, and a handler must not assume it runs on the UI thread.
//! * **Never call [`MediaPlayer::stop`], [`MediaPlayer::play`] or a replay from inside a callback** (ADR-0003).
//!   3.x dispatches events while holding the player's event-manager lock, so a synchronous `stop` from the callback
//!   deadlocks. Offload to another thread first.
//!
//! # Time units
//!
//! Every time value in this module's public API is in **microseconds**, whatever the backend. 3.x reports
//! milliseconds and 4.x microseconds; conversion happens once, at the boundary, and the negative "unknown"
//! sentinel (`-1`) is preserved unchanged (see [`TimeUnit::to_micros_opt`]).

use core::ffi::{c_char, c_int, c_uint, c_void};
use core::ptr::NonNull;
use std::any::Any;
use std::ffi::CString;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use crate::abi::types::{
    LibvlcEvent, LibvlcEventManager, LibvlcInstance, LibvlcMedia, LibvlcMediaList, LibvlcMediaPlayer,
    LibvlcRdDescription, LibvlcRendererDiscoverer, LibvlcRendererItem, LibvlcVideoCleanupCb,
    LibvlcVideoDisplayCb, LibvlcVideoFormatCb, LibvlcVideoLockCb, LibvlcVideoUnlockCb, MediaPlayerCbsV4,
    RendererDiscovererCbsV4, event,
};
use crate::abi::{Backend, TimeUnit};
use crate::loader::{Argv, Libvlc};

/// Errors from creating or driving libvlc objects.
#[derive(Debug, thiserror::Error)]
pub enum HandleError {
    /// `libvlc_new` returned NULL (out of memory, or a fatal argument error).
    #[error("libvlc_new failed (see libvlc's log output for the reason)")]
    InstanceCreation,

    /// A path, MRL or option could not be represented as a C string (it contained a NUL byte).
    #[error("argument contains an interior NUL byte and cannot be passed to libvlc")]
    InteriorNul,

    /// `libvlc_media_new_path` / `libvlc_media_new_location` returned NULL.
    #[error("libvlc could not create a media descriptor for {0}")]
    MediaCreation(String),

    /// `libvlc_media_player_new` returned NULL.
    #[error("libvlc could not create a media player")]
    PlayerCreation,

    /// A libvlc call reported failure.
    #[error("{operation} failed with code {code}")]
    Call {
        /// The libvlc function that failed.
        operation: &'static str,
        /// Its return value.
        code: i32,
    },

    /// `libvlc_event_attach` returned non-zero.
    #[error("libvlc_event_attach({event}) failed with code {code}")]
    EventAttach {
        /// The event name.
        event: &'static str,
        /// Its return value.
        code: i32,
    },
}

/// The player state, normalised across both ABIs.
///
/// 3.x has a deprecated `Buffering` state and a distinct `Ended`; 4.x removed both and reports natural end as
/// `Stopped` plus a `media_stopping(eos)` callback. [`PlayerEvent::EndReached`] is therefore the reliable "played to
/// the end" signal on both backends.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PlayerState {
    /// Nothing loaded yet.
    NothingSpecial,
    /// Opening the media.
    Opening,
    /// Decoding and playing.
    Playing,
    /// Paused.
    Paused,
    /// Stopped, either by request or because the media ended.
    Stopped,
    /// An error occurred.
    Error,
    /// 3.x only: the deprecated buffering state.
    Buffering,
}

impl PlayerState {
    /// Map a raw `libvlc_state_t` for the given backend.
    #[must_use]
    pub const fn from_raw(backend: Backend, raw: c_int) -> Self {
        use crate::abi::types::state;
        match backend {
            Backend::Vlc3 => match raw {
                state::V3_NOTHING_SPECIAL => Self::NothingSpecial,
                state::V3_OPENING => Self::Opening,
                state::V3_BUFFERING => Self::Buffering,
                state::V3_PLAYING => Self::Playing,
                state::V3_PAUSED => Self::Paused,
                // `Ended` maps to `Stopped`: the distinct "played to the end" signal is `PlayerEvent::EndReached`.
                state::V3_STOPPED | state::V3_ENDED => Self::Stopped,
                state::V3_ERROR => Self::Error,
                _ => Self::NothingSpecial,
            },
            Backend::Vlc4 => match raw {
                state::V4_NOTHING_SPECIAL => Self::NothingSpecial,
                state::V4_OPENING => Self::Opening,
                state::V4_PLAYING => Self::Playing,
                state::V4_PAUSED => Self::Paused,
                // `Stopping` is the transition into `Stopped`.
                state::V4_STOPPED | state::V4_STOPPING => Self::Stopped,
                state::V4_ERROR => Self::Error,
                _ => Self::NothingSpecial,
            },
        }
    }
}

/// An event delivered from a libvlc thread.
///
/// Time values are in **microseconds**. Events may arrive concurrently and are not ordered relative to the thread
/// that started playback.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum PlayerEvent {
    /// The media started opening.
    Opening,
    /// Decoding and playback started.
    Playing,
    /// Playback paused.
    Paused,
    /// Playback stopped, by request or after the end.
    Stopped,
    /// The media reached its natural end. 3.x emits this *before* [`PlayerEvent::Stopped`].
    EndReached,
    /// libvlc reported an error (unreadable file, no decoder, …).
    EncounteredError,
    /// Buffering progress, 0.0–1.0.
    Buffering(f32),
    /// Playback position advanced (libvlc's `TimeChanged`).
    TimeChanged {
        /// Current position, in microseconds.
        time_us: i64,
    },
    /// Playback position advanced as a fraction of the length (libvlc's `PositionChanged`).
    ///
    /// Separate from [`PlayerEvent::TimeChanged`] because libvlc reports them as two events and upstream only
    /// consumes the former; a consumer that wants both must not treat one as the other.
    PositionChanged {
        /// Position as a fraction of the length, 0.0–1.0.
        position: f64,
    },
    /// The media length became known or changed.
    LengthChanged {
        /// Length in microseconds; negative when unknown.
        length_us: i64,
    },
    /// The media became seekable or unseekable.
    SeekableChanged(bool),
    /// The media became pausable or unpausable.
    PausableChanged(bool),
    /// Volume changed; 1.0 is 100 %.
    VolumeChanged(f32),
    /// Mute state changed.
    MutedChanged(bool),
    /// The audio output device changed; `None` when libvlc reports an empty device.
    AudioDeviceChanged(Option<String>),
    /// The current chapter changed.
    ChapterChanged(i32),
    /// The current title changed.
    TitleChanged(i32),
    /// A different media became current.
    MediaChanged,
    /// An elementary stream was added.
    EsAdded {
        /// `libvlc_track_type_t`: 0 audio, 1 video, 2 text.
        kind: i32,
        /// Stream id. Numeric on 3.x, opaque on 4.x, so it is kept as text.
        id: String,
    },
    /// An elementary stream was removed.
    EsDeleted {
        /// `libvlc_track_type_t`.
        kind: i32,
        /// Stream id; see [`PlayerEvent::EsAdded`].
        id: String,
    },
    /// An elementary stream was selected.
    EsSelected {
        /// `libvlc_track_type_t`.
        kind: i32,
        /// Stream id; see [`PlayerEvent::EsAdded`]. `"-1"` means nothing is selected.
        id: String,
    },
    /// A video output appeared or disappeared; the value is the active vout count.
    Vout(u32),
    /// A snapshot was written to this path.
    SnapshotTaken(PathBuf),
    /// The current media finished parsing (4.x callback).
    MediaParsed,
    /// Metadata of the current media changed.
    MediaMetaChanged,
    /// The current media gained sub-items.
    SubItemsChanged,
    /// Playback rate changed.
    RateChanged(f32),
}

/// A callback invoked for every player event.
///
/// `Send + Sync` because libvlc calls it from its own threads; `Fn` because several events can be in flight at once.
pub type EventHandler = Arc<dyn Fn(PlayerEvent) + Send + Sync>;

/// Payload handed to libvlc as the callback userdata.
///
/// A single allocation shared by every attachment. libvlc never frees it; the owning [`MediaPlayer`] does, after
/// every attachment is gone.
struct EventSink {
    handler: EventHandler,
}

impl EventSink {
    /// Borrow the sink from the opaque pointer libvlc hands back.
    ///
    /// # Safety
    ///
    /// `data` must be the pointer registered for this player, and the owning [`MediaPlayer`] must still be alive.
    unsafe fn from_opaque<'a>(data: *mut c_void) -> Option<&'a Self> {
        if data.is_null() {
            return None;
        }
        // SAFETY: the caller guarantees this is the pointer we registered, which points at a live `EventSink`.
        Some(unsafe { &*(data.cast::<Self>()) })
    }

    /// Dispatch one event, swallowing a panic so it cannot unwind into C.
    fn dispatch(&self, event: PlayerEvent) {
        let handler = Arc::clone(&self.handler);
        // A panic inside user code must not cross the FFI boundary: unwinding through C frames is undefined
        // behaviour, so it is caught here and the event is dropped.
        if catch_unwind(AssertUnwindSafe(move || handler(event))).is_err() {
            tracing::error!(
                target: "screenbox_vlc::handle",
                "panic in libvlc event handler; event dropped"
            );
        }
    }
}

/// A libvlc instance (`libvlc_instance_t`).
///
/// Created from the process-wide [`Libvlc`] and released in `Drop`. Held as an `Arc` because every media and player
/// keeps its own reference to it (libvlc requires the instance to outlive them); the instance is released when the
/// last handle drops.
pub struct Instance {
    lib: &'static Libvlc,
    raw: NonNull<LibvlcInstance>,
}

// SAFETY: libvlc objects are reference-counted and internally locked; every wrapper owns one reference and releases
// it exactly once, so a handle can be shared across threads. The one rule that remains is ADR-0003's: never call
// `play`/`stop` from inside an event callback (it would deadlock on libvlc's own lock), which is a calling
// convention, not a `Send`/`Sync` constraint.
unsafe impl Send for Instance {}
// SAFETY: see the `Send` impl above; all mutating entry points are `&self` and delegate to thread-safe libvlc calls.
unsafe impl Sync for Instance {}

impl std::fmt::Debug for Instance {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Instance")
            .field("backend", &self.lib.backend())
            .field("version", &self.lib.version())
            .finish_non_exhaustive()
    }
}

impl Instance {
    /// Create an instance with libvlc command-line arguments (`--no-video-title-show`, `--verbose=1`, …).
    ///
    /// The arguments are the ones upstream builds in `PlayerService` (P4-B4). An empty slice is valid and gives
    /// libvlc's defaults.
    ///
    /// # Errors
    ///
    /// [`HandleError::InstanceCreation`] when libvlc refuses to initialise.
    pub fn new(lib: &'static Libvlc, args: &[String]) -> Result<Arc<Self>, HandleError> {
        let argv = Argv::new(args);
        let argc = c_int::try_from(argv.len()).unwrap_or(c_int::MAX);

        // SAFETY: `argv` owns the `CString`s and keeps them alive for the duration of the call, and its pointer
        // array is NULL-terminated as libvlc requires. libvlc copies whatever it needs.
        let raw = unsafe {
            match lib.backend() {
                Backend::Vlc3 => {
                    (lib.v3().expect("v3 backend has a v3 table").libvlc_new)(argc, argv.as_ptr())
                }
                Backend::Vlc4 => {
                    (lib.v4().expect("v4 backend has a v4 table").libvlc_new)(argc, argv.as_ptr())
                }
            }
        };

        NonNull::new(raw)
            .map(|raw| Arc::new(Self { lib, raw }))
            .ok_or(HandleError::InstanceCreation)
    }

    /// The runtime this instance belongs to.
    #[must_use]
    pub fn lib(&self) -> &'static Libvlc {
        self.lib
    }

    /// The ABI in use.
    #[must_use]
    pub fn backend(&self) -> Backend {
        self.lib.backend()
    }

    /// The raw instance pointer, for the sibling `player` module.
    pub(crate) fn as_ptr(&self) -> *mut LibvlcInstance {
        self.raw.as_ptr()
    }

    /// Create a media descriptor for a local file path.
    ///
    /// Creating a descriptor does not touch the filesystem; parsing happens on play or through the parse API.
    ///
    /// # Errors
    ///
    /// [`HandleError::InteriorNul`] or [`HandleError::MediaCreation`].
    pub fn media_from_path(self: &Arc<Self>, path: &Path) -> Result<Media, HandleError> {
        let c_path =
            CString::new(path.as_os_str().as_encoded_bytes()).map_err(|_| HandleError::InteriorNul)?;

        // SAFETY: `c_path` is a valid NUL-terminated string that outlives the call. 4.x takes no instance, 3.x
        // does; the tables encode the difference.
        let raw = unsafe {
            match self.lib.backend() {
                Backend::Vlc3 => {
                    (self.lib.v3().expect("v3 table").libvlc_media_new_path)(self.as_ptr(), c_path.as_ptr())
                }
                Backend::Vlc4 => (self.lib.v4().expect("v4 table").libvlc_media_new_path)(c_path.as_ptr()),
            }
        };

        NonNull::new(raw)
            .map(|raw| Media {
                lib: self.lib,
                raw,
                instance: Arc::clone(self),
            })
            .ok_or_else(|| HandleError::MediaCreation(path.display().to_string()))
    }

    /// Create a media descriptor for an MRL (`file://`, `http://`, …).
    ///
    /// # Errors
    ///
    /// [`HandleError::InteriorNul`] or [`HandleError::MediaCreation`].
    pub fn media_from_location(self: &Arc<Self>, mrl: &str) -> Result<Media, HandleError> {
        let c_mrl = CString::new(mrl).map_err(|_| HandleError::InteriorNul)?;

        // SAFETY: `c_mrl` is a valid NUL-terminated string that outlives the call.
        let raw = unsafe {
            match self.lib.backend() {
                Backend::Vlc3 => (self.lib.v3().expect("v3 table").libvlc_media_new_location)(
                    self.as_ptr(),
                    c_mrl.as_ptr(),
                ),
                Backend::Vlc4 => (self.lib.v4().expect("v4 table").libvlc_media_new_location)(c_mrl.as_ptr()),
            }
        };

        NonNull::new(raw)
            .map(|raw| Media {
                lib: self.lib,
                raw,
                instance: Arc::clone(self),
            })
            .ok_or_else(|| HandleError::MediaCreation(mrl.to_owned()))
    }

    /// Create a media player bound to this instance, without event subscription.
    ///
    /// # Errors
    ///
    /// [`HandleError::PlayerCreation`].
    pub fn player(self: &Arc<Self>) -> Result<MediaPlayer, HandleError> {
        MediaPlayer::new(self, None)
    }

    /// Create a media player that reports every event to `handler`.
    ///
    /// # Errors
    ///
    /// [`HandleError::PlayerCreation`] or [`HandleError::EventAttach`] (3.x, when an event cannot be subscribed).
    pub fn player_with_handler(self: &Arc<Self>, handler: EventHandler) -> Result<MediaPlayer, HandleError> {
        MediaPlayer::new(self, Some(handler))
    }
}

impl Drop for Instance {
    fn drop(&mut self) {
        // SAFETY: `raw` came from `libvlc_new` and has not been released; no `Media`/`MediaPlayer` can outlive this
        // value because they borrow it. `libvlc_release` only decrements the reference count.
        unsafe {
            match self.lib.backend() {
                Backend::Vlc3 => {
                    (self.lib.v3().expect("v3 table").libvlc_release)(self.raw.as_ptr());
                }
                Backend::Vlc4 => {
                    (self.lib.v4().expect("v4 table").libvlc_release)(self.raw.as_ptr());
                }
            }
        }
    }
}

/// A libvlc media descriptor (`libvlc_media_t`).
///
/// Released in `Drop`. Holds a reference to its [`Instance`] so the instance outlives every descriptor created from
/// it, and so [`Media::subitems`] can create descriptors for the children.
pub struct Media {
    lib: &'static Libvlc,
    raw: NonNull<LibvlcMedia>,
    instance: Arc<Instance>,
}

// SAFETY: libvlc media objects are reference-counted and thread-safe; see the module docs.
unsafe impl Send for Media {}
// SAFETY: see the `Send` impl above.
unsafe impl Sync for Media {}

impl std::fmt::Debug for Media {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Media")
            .field("mrl", &self.mrl())
            .finish_non_exhaustive()
    }
}

impl Media {
    /// The raw media pointer, for the sibling `player` module.
    pub(crate) fn as_ptr(&self) -> *mut LibvlcMedia {
        self.raw.as_ptr()
    }

    /// Add a per-media option (`no-audio`, `start-time=30`, …).
    ///
    /// The option string uses libvlc's own grammar: `key=value` with no leading `:` or `--`. Upstream splits a user
    /// setting into individual options with `screenbox_core::helpers::args` before calling this.
    pub fn add_option(&self, option: &str) {
        let Ok(c_option) = CString::new(option) else {
            tracing::warn!(
                target: "screenbox_vlc::handle",
                "dropping media option containing an interior NUL"
            );
            return;
        };
        // SAFETY: `c_option` outlives the call and the media is alive.
        unsafe {
            match self.lib.backend() {
                Backend::Vlc3 => (self.lib.v3().expect("v3 table").libvlc_media_add_option)(
                    self.as_ptr(),
                    c_option.as_ptr(),
                ),
                Backend::Vlc4 => (self.lib.v4().expect("v4 table").libvlc_media_add_option)(
                    self.as_ptr(),
                    c_option.as_ptr(),
                ),
            }
        }
    }

    /// The media's MRL, or an empty string when libvlc has none.
    ///
    /// libvlc returns an allocated string that must be freed with `libvlc_free`; that happens here, so callers get
    /// a plain `String`.
    #[must_use]
    pub fn mrl(&self) -> String {
        // SAFETY: the media is alive and the call returns either NULL or a libvlc-allocated string.
        unsafe {
            let raw = match self.lib.backend() {
                Backend::Vlc3 => (self.lib.v3().expect("v3 table").libvlc_media_get_mrl)(self.as_ptr()),
                Backend::Vlc4 => (self.lib.v4().expect("v4 table").libvlc_media_get_mrl)(self.as_ptr()),
            };
            if raw.is_null() {
                return String::new();
            }
            let value = std::ffi::CStr::from_ptr(raw).to_string_lossy().into_owned();
            self.free_c_string(raw);
            value
        }
    }

    /// Read one metadata field, or `None` when libvlc has no value.
    ///
    /// Metadata is only populated after the media has been parsed or played; P4-B4 reads it for playback info.
    #[must_use]
    pub fn meta(&self, meta: c_int) -> Option<String> {
        // SAFETY: the media is alive; libvlc returns NULL or a libvlc-allocated string.
        unsafe {
            let raw = match self.lib.backend() {
                Backend::Vlc3 => {
                    (self.lib.v3().expect("v3 table").libvlc_media_get_meta)(self.as_ptr(), meta)
                }
                Backend::Vlc4 => {
                    (self.lib.v4().expect("v4 table").libvlc_media_get_meta)(self.as_ptr(), meta)
                }
            };
            if raw.is_null() {
                return None;
            }
            let value = std::ffi::CStr::from_ptr(raw).to_string_lossy().into_owned();
            self.free_c_string(raw);
            Some(value)
        }
    }

    /// The media duration in **microseconds**, or a negative value when unknown.
    #[must_use]
    pub fn duration_us(&self) -> i64 {
        // SAFETY: the media is alive; the call has no preconditions beyond that.
        let raw = unsafe {
            match self.lib.backend() {
                Backend::Vlc3 => (self.lib.v3().expect("v3 table").libvlc_media_get_duration)(self.as_ptr()),
                Backend::Vlc4 => (self.lib.v4().expect("v4 table").libvlc_media_get_duration)(self.as_ptr()),
            }
        };
        self.lib.backend().time_unit().to_micros_opt(raw).unwrap_or(raw)
    }

    /// Whether libvlc has finished parsing the media (`Media.IsParsed`).
    #[must_use]
    pub fn is_parsed(&self) -> bool {
        // SAFETY: the media is alive.
        unsafe {
            match self.lib.backend() {
                Backend::Vlc3 => {
                    (self.lib.v3().expect("v3 table").libvlc_media_is_parsed)(self.as_ptr()) != 0
                }
                Backend::Vlc4 => (self.lib.v4().expect("v4 table").libvlc_media_is_parsed)(self.as_ptr()),
            }
        }
    }

    /// The libvlc parsed status (`Media.ParsedStatus`), or `None` on 4.x which has no status query.
    ///
    /// 3.x values are in [`crate::abi::types::parsed_status`] (`DONE` = 4).
    #[must_use]
    pub fn parsed_status(&self) -> Option<c_int> {
        match self.lib.backend() {
            Backend::Vlc3 => {
                // SAFETY: the media is alive.
                Some(unsafe {
                    (self.lib.v3().expect("v3 table").libvlc_media_get_parsed_status)(self.as_ptr())
                })
            }
            Backend::Vlc4 => None,
        }
    }

    /// The media's playback state (`Media.State`), normalised; `None` on 4.x, which dropped the query.
    #[must_use]
    pub fn state(&self) -> Option<PlayerState> {
        match self.lib.backend() {
            // SAFETY: the media is alive.
            Backend::Vlc3 => {
                let raw = unsafe { (self.lib.v3().expect("v3 table").libvlc_media_get_state)(self.as_ptr()) };
                Some(PlayerState::from_raw(Backend::Vlc3, raw))
            }
            Backend::Vlc4 => None,
        }
    }

    /// Whether the media is already parsed, in the sense upstream's `CheckParsed` uses.
    ///
    /// `IsParsed || ParsedStatus != 0 || State == Playing` (`VlcMediaExtensions.cs:242`): a media that is playing
    /// has its tracks, even if the parse status was never updated.
    #[must_use]
    pub fn check_parsed(&self) -> bool {
        self.is_parsed()
            || self.parsed_status().is_some_and(|status| status != 0)
            || self.state() == Some(PlayerState::Playing)
    }

    /// Start parsing the media in the background.
    ///
    /// 3.x calls `libvlc_media_parse_with_options` with the network flag and `timeout_ms`; 4.x has no synchronous
    /// parse call in the declared table, so this is a no-op there and callers rely on [`Media::is_parsed`] (playing
    /// the media also parses it). Returns `true` when libvlc accepted the request.
    pub fn parse_async(&self, timeout_ms: i32) -> bool {
        use crate::abi::types::parse_flag;
        match self.lib.backend() {
            // SAFETY: the media is alive and the timeout is a plain value.
            Backend::Vlc3 => unsafe {
                (self.lib.v3().expect("v3 table").libvlc_media_parse_with_options)(
                    self.as_ptr(),
                    parse_flag::NETWORK,
                    timeout_ms,
                ) == 0
            },
            Backend::Vlc4 => false,
        }
    }

    /// The media's sub-item list (`Media.SubItems`), retained; `None` when there is none.
    ///
    /// The caller owns the list and must release it with [`MediaList`].
    #[must_use]
    pub fn subitems(&self) -> Option<MediaList> {
        // SAFETY: the media is alive; libvlc returns NULL or a retained media list.
        let raw = unsafe {
            match self.lib.backend() {
                Backend::Vlc3 => (self.lib.v3().expect("v3 table").libvlc_media_subitems)(self.as_ptr()),
                Backend::Vlc4 => (self.lib.v4().expect("v4 table").libvlc_media_subitems)(self.as_ptr()),
            }
        };
        NonNull::new(raw).map(|raw| MediaList {
            lib: self.lib,
            raw,
            instance: Arc::clone(&self.instance),
        })
    }

    /// The tracks libvlc reports for this media, normalised across both ABIs.
    ///
    /// 3.x reads `libvlc_media_tracks_get`; 4.x reads one `libvlc_media_get_tracklist` per track type. Returns an
    /// empty vector when nothing is parsed yet or the query fails.
    #[must_use]
    pub fn tracks(&self) -> Vec<VlcTrackInfo> {
        match self.lib.backend() {
            Backend::Vlc3 => self.tracks_v3(),
            Backend::Vlc4 => self.tracks_v4(),
        }
    }

    fn tracks_v3(&self) -> Vec<VlcTrackInfo> {
        use crate::abi::types::MediaTrackV3;

        let mut raw: *mut *mut MediaTrackV3 = std::ptr::null_mut();
        // SAFETY: the media is alive and `raw` is a valid out-parameter.
        let count = unsafe {
            (self.lib.v3().expect("v3 table").libvlc_media_tracks_get)(self.as_ptr(), &raw mut raw)
        };
        if count == 0 || raw.is_null() {
            return Vec::new();
        }

        let mut tracks = Vec::with_capacity(count as usize);
        for index in 0..count as usize {
            // SAFETY: libvlc returned `count` valid track pointers in a `count`-length array.
            let track = unsafe { *raw.add(index) };
            if track.is_null() {
                continue;
            }
            // SAFETY: the track pointer is valid for the duration of the batch.
            let track = unsafe { &*track };
            tracks.push(VlcTrackInfo::from_v3(track));
        }

        // SAFETY: `raw` came from `libvlc_media_tracks_get` with `count` entries and has not been released.
        unsafe {
            (self.lib.v3().expect("v3 table").libvlc_media_tracks_release)(raw, count);
        }
        tracks
    }

    fn tracks_v4(&self) -> Vec<VlcTrackInfo> {
        use crate::abi::types::track_type;

        let api = self.lib.v4().expect("v4 table");
        let mut tracks = Vec::new();
        for kind in [track_type::AUDIO, track_type::VIDEO, track_type::TEXT] {
            // SAFETY: the media is alive; the returned track list is owned by the caller.
            let list = unsafe { (api.libvlc_media_get_tracklist)(self.as_ptr(), kind) };
            let Some(list) = NonNull::new(list) else {
                continue;
            };
            // SAFETY: `list` is a valid track list for the duration of this loop.
            let count = unsafe { (api.libvlc_media_tracklist_count)(list.as_ptr()) };
            for index in 0..count {
                // SAFETY: `index < count`; the returned track is borrowed from the list.
                let track = unsafe { (api.libvlc_media_tracklist_at)(list.as_ptr(), index) };
                let Some(track) = NonNull::new(track) else {
                    continue;
                };
                // SAFETY: the track is live while the list is alive.
                let track = unsafe { &*track.as_ptr() };
                tracks.push(VlcTrackInfo::from_v4(track));
            }
            // SAFETY: `list` came from `libvlc_media_get_tracklist` and is released exactly once here.
            unsafe { (api.libvlc_media_tracklist_delete)(list.as_ptr()) };
        }
        tracks
    }

    /// Hand a libvlc-allocated `char *` back to `libvlc_free`.
    ///
    /// # Safety
    ///
    /// `ptr` must be a non-NULL string allocated by libvlc for this process and not freed yet.
    unsafe fn free_c_string(&self, ptr: *mut c_char) {
        // SAFETY: the caller guarantees the pointer came from libvlc's allocator and is still live.
        unsafe {
            match self.lib.backend() {
                Backend::Vlc3 => (self.lib.v3().expect("v3 table").libvlc_free)(ptr.cast()),
                Backend::Vlc4 => (self.lib.v4().expect("v4 table").libvlc_free)(ptr.cast()),
            }
        }
    }
}

impl Drop for Media {
    fn drop(&mut self) {
        // SAFETY: `raw` came from `libvlc_media_new_*` and has not been released. The player retains its own
        // reference when it is given a media, so dropping the descriptor first is safe.
        unsafe {
            match self.lib.backend() {
                Backend::Vlc3 => {
                    (self.lib.v3().expect("v3 table").libvlc_media_release)(self.raw.as_ptr());
                }
                Backend::Vlc4 => {
                    (self.lib.v4().expect("v4 table").libvlc_media_release)(self.raw.as_ptr());
                }
            }
        }
    }
}

/// One track as libvlc reports it, normalised across both ABIs.
///
/// 3.x fills `i_id` and no stable string id; 4.x adds `psz_id`. [`id`](Self::id) therefore prefers the 4.x string
/// id and falls back to the numeric one, which is the value the track-list wrappers put in `MediaTrack::id`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct VlcTrackInfo {
    /// `libvlc_track_type_t`: 0 audio, 1 video, 2 text.
    pub kind: i32,
    /// The numeric track id (`i_id`), the value 3.x `set_track`/`set_spu` take.
    pub numeric_id: i32,
    /// The stable string id (4.x `psz_id`), when the backend has one.
    pub string_id: Option<String>,
    /// Human-readable description, when the container has one.
    pub description: Option<String>,
    /// ISO-639 language code, when the container has one.
    pub language: Option<String>,
    /// Bitrate in bits per second, `0` when unknown (`i_bitrate`).
    pub bitrate: u32,
    /// Frame width in pixels for a video track, `0` otherwise (`Data.Video.Width`).
    pub width: u32,
    /// Frame height in pixels for a video track, `0` otherwise (`Data.Video.Height`).
    pub height: u32,
}

impl VlcTrackInfo {
    /// The id as text, preferring the 4.x string id.
    #[must_use]
    pub fn id(&self) -> String {
        self.string_id
            .clone()
            .unwrap_or_else(|| self.numeric_id.to_string())
    }

    /// The name a track list shows: description, then language, then the numeric id.
    #[must_use]
    pub fn display_name(&self) -> String {
        self.description
            .clone()
            .or_else(|| self.language.clone())
            .unwrap_or_else(|| self.numeric_id.to_string())
    }

    /// The language as the track models expect it (`Language ?? ""`).
    #[must_use]
    pub fn language_or_empty(&self) -> String {
        self.language.clone().unwrap_or_default()
    }

    fn from_v3(track: &crate::abi::types::MediaTrackV3) -> Self {
        use crate::abi::types::{VideoTrackInfo, track_type};

        // SAFETY: libvlc owns the strings for as long as the track batch is alive, which is the caller's scope.
        let description = unsafe { c_string_opt(track.psz_description) };
        // SAFETY: as above.
        let language = unsafe { c_string_opt(track.psz_language) };
        let (width, height) = if track.i_type == track_type::VIDEO {
            // SAFETY: `i_type == VIDEO` selects `.video` in the union; libvlc owns the video track for the same
            // scope as the track itself. The pointer may still be NULL for a malformed track.
            let video = unsafe { track.u.video as *const VideoTrackInfo };
            // SAFETY: non-null and aligned after the cast above; read only within the caller's scope.
            if let Some(video) = unsafe { video.as_ref() } {
                (video.i_width, video.i_height)
            } else {
                (0, 0)
            }
        } else {
            (0, 0)
        };
        Self {
            kind: track.i_type,
            numeric_id: track.i_id,
            string_id: None,
            description,
            language,
            bitrate: track.i_bitrate,
            width,
            height,
        }
    }

    fn from_v4(track: &crate::abi::types::MediaTrackV4) -> Self {
        use crate::abi::types::{VideoTrackInfoV4, track_type};

        // SAFETY: the track is borrowed from a live track list for the caller's scope.
        let description = unsafe { c_string_opt(track.psz_description) };
        // SAFETY: as above.
        let language = unsafe { c_string_opt(track.psz_language) };
        // SAFETY: as above.
        let string_id = unsafe { c_string_opt(track.psz_id.cast_mut()) };
        let (width, height) = if track.i_type == track_type::VIDEO {
            // SAFETY: `i_type == VIDEO` selects `.video` in the union; 4.x stores a `VideoTrackInfoV4` there and
            // the pointer is valid for the track list's lifetime. Guard against NULL.
            let video = unsafe { track.u.video.cast::<VideoTrackInfoV4>() };
            // SAFETY: non-null and aligned after the cast above; read only within the caller's scope.
            if let Some(video) = unsafe { video.as_ref() } {
                (video.i_width, video.i_height)
            } else {
                (0, 0)
            }
        } else {
            (0, 0)
        };
        Self {
            kind: track.i_type,
            numeric_id: track.i_id,
            string_id,
            description,
            language,
            bitrate: track.i_bitrate,
            width,
            height,
        }
    }
}

/// A libvlc media list (`libvlc_media_list_t`), released in `Drop`.
///
/// Only the read side the port needs is wrapped: a count and indexed access, which is how
/// `VlcPlaybackItem::expand_sub_items` walks `Media.SubItems`.
pub struct MediaList {
    lib: &'static Libvlc,
    raw: NonNull<LibvlcMediaList>,
    instance: Arc<Instance>,
}

// SAFETY: libvlc media lists are reference-counted and thread-safe; see the module docs.
unsafe impl Send for MediaList {}
// SAFETY: see the `Send` impl above.
unsafe impl Sync for MediaList {}

impl std::fmt::Debug for MediaList {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MediaList").field("count", &self.len()).finish()
    }
}

impl MediaList {
    /// The number of items in the list.
    #[must_use]
    pub fn len(&self) -> usize {
        // SAFETY: the list is alive.
        let count = unsafe {
            match self.lib.backend() {
                Backend::Vlc3 => {
                    (self.lib.v3().expect("v3 table").libvlc_media_list_count)(self.raw.as_ptr())
                }
                Backend::Vlc4 => {
                    (self.lib.v4().expect("v4 table").libvlc_media_list_count)(self.raw.as_ptr())
                }
            }
        };
        usize::try_from(count).unwrap_or(0)
    }

    /// True when the list is empty.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The media at `index`, retained; `None` when the index is out of range.
    #[must_use]
    pub fn get(&self, index: usize) -> Option<Media> {
        let Ok(position) = c_int::try_from(index) else {
            return None;
        };
        // SAFETY: the list is alive; libvlc returns NULL or a retained media.
        let raw = unsafe {
            match self.lib.backend() {
                Backend::Vlc3 => (self.lib.v3().expect("v3 table").libvlc_media_list_item_at_index)(
                    self.raw.as_ptr(),
                    position,
                ),
                Backend::Vlc4 => (self.lib.v4().expect("v4 table").libvlc_media_list_item_at_index)(
                    self.raw.as_ptr(),
                    position,
                ),
            }
        };
        NonNull::new(raw).map(|raw| Media {
            lib: self.lib,
            raw,
            instance: Arc::clone(&self.instance),
        })
    }
}

impl Drop for MediaList {
    fn drop(&mut self) {
        // SAFETY: `raw` came from `libvlc_media_subitems` (which retains) and has not been released.
        unsafe {
            match self.lib.backend() {
                Backend::Vlc3 => {
                    (self.lib.v3().expect("v3 table").libvlc_media_list_release)(self.raw.as_ptr());
                }
                Backend::Vlc4 => {
                    (self.lib.v4().expect("v4 table").libvlc_media_list_release)(self.raw.as_ptr());
                }
            }
        }
    }
}

/// State kept alive for as long as a 3.x player exists.
struct V3State {
    /// The player's event manager, owned by the player.
    manager: *mut LibvlcEventManager,
    /// The userdata every callback receives.
    sink: NonNull<EventSink>,
    /// Events that were attached successfully, so `Drop` detaches exactly those.
    attached: Vec<(c_int, &'static str)>,
}

/// State kept alive for as long as a 4.x player exists.
///
/// The callback struct is passed by pointer to `libvlc_media_player_new` and must not move or be freed until the
/// player is destroyed, so it lives in a `Box` owned by [`MediaPlayer`] and its address is taken only after boxing.
struct V4State {
    /// The struct libvlc reads.
    cbs: MediaPlayerCbsV4,
    /// The userdata every callback receives.
    sink: EventSink,
}

/// A libvlc media player (`libvlc_media_player_t`).
///
/// Owns a reference to its [`Instance`], so the player is `'static` and can be boxed as `Box<dyn MediaPlayer>`.
/// `Send + Sync`; see the module docs for the one calling rule that remains (never `play`/`stop` from inside a
/// callback, ADR-0003).
pub struct MediaPlayer {
    lib: &'static Libvlc,
    raw: NonNull<LibvlcMediaPlayer>,
    /// Keeps the instance alive for as long as the player exists (libvlc requires it).
    instance: Arc<Instance>,
    /// 4.x callback state; `None` on 3.x.
    v4: Option<Box<V4State>>,
    /// 3.x event state; `None` on 4.x or when no handler was installed.
    v3: Option<V3State>,
    /// Keeps the vmem callback state alive until libvlc has finished with the player (dropped after release).
    vmem_keepalive: Mutex<Option<Arc<dyn Any + Send + Sync>>>,
}

// SAFETY: libvlc media players are reference-counted and thread-safe; each wrapper owns one reference released in
// `Drop`. Calling `play`/`stop` from inside an event callback is forbidden by ADR-0003 but that is a deadlock
// hazard of libvlc's own lock, not a data race, so it does not make the handle `!Send`/`!Sync`.
unsafe impl Send for MediaPlayer {}
// SAFETY: see the `Send` impl above.
unsafe impl Sync for MediaPlayer {}

impl std::fmt::Debug for MediaPlayer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MediaPlayer")
            .field("backend", &self.lib.backend())
            .field("state", &self.state())
            .finish_non_exhaustive()
    }
}

impl MediaPlayer {
    /// Create a player, optionally subscribing to every event.
    fn new(instance: &Arc<Instance>, handler: Option<EventHandler>) -> Result<Self, HandleError> {
        let lib = instance.lib;

        match lib.backend() {
            Backend::Vlc3 => {
                // SAFETY: the instance is alive and the player retains a reference to it.
                let raw = unsafe { (lib.v3().expect("v3 table").libvlc_media_player_new)(instance.as_ptr()) };
                let raw = NonNull::new(raw).ok_or(HandleError::PlayerCreation)?;
                let mut player = Self {
                    lib,
                    raw,
                    instance: Arc::clone(instance),
                    v4: None,
                    v3: None,
                    vmem_keepalive: Mutex::new(None),
                };
                // 3.x has no constructor callbacks: the event manager is populated after creation.
                if let Some(handler) = handler {
                    player.attach_v3_events(EventSink { handler })?;
                }
                Ok(player)
            }
            Backend::Vlc4 => {
                let boxed = Box::new(V4State {
                    cbs: v4_callbacks(),
                    // With no handler the callbacks still fire; the no-op keeps the code path uniform.
                    sink: EventSink {
                        handler: handler.unwrap_or_else(|| Arc::new(|_| {})),
                    },
                });
                // The box is heap-allocated, so both pointers below stay valid after the box moves into the player.
                let cbs_ptr: *const MediaPlayerCbsV4 = &boxed.cbs;
                let opaque = std::ptr::from_ref(&boxed.sink).cast_mut().cast::<c_void>();

                // SAFETY: the instance is alive; `cbs_ptr` and `opaque` point into `boxed`, whose address is stable
                // for as long as the player exists (the box is moved, not reallocated). libvlc requires both to
                // stay alive until the player is released, which `Drop` guarantees.
                let raw = unsafe {
                    (lib.v4().expect("v4 table").libvlc_media_player_new)(instance.as_ptr(), cbs_ptr, opaque)
                };
                let raw = NonNull::new(raw).ok_or(HandleError::PlayerCreation)?;
                Ok(Self {
                    lib,
                    raw,
                    instance: Arc::clone(instance),
                    v4: Some(boxed),
                    v3: None,
                    vmem_keepalive: Mutex::new(None),
                })
            }
        }
    }

    /// Subscribe to every event in [`crate::abi::types::event`].
    fn attach_v3_events(&mut self, sink: EventSink) -> Result<(), HandleError> {
        let api = self.lib.v3().expect("v3 table");

        // SAFETY: the player is alive; `libvlc_media_player_event_manager` returns a pointer owned by the player.
        let manager = unsafe { (api.libvlc_media_player_event_manager)(self.raw.as_ptr()) };
        if manager.is_null() {
            return Err(HandleError::EventAttach {
                event: "libvlc_media_player_event_manager",
                code: -1,
            });
        }

        // The sink is leaked into a stable allocation owned by the player and freed in `Drop` after detaching.
        let sink = NonNull::new(Box::into_raw(Box::new(sink))).expect("box pointer is non-null");
        let mut attached = Vec::with_capacity(V3_EVENTS.len());

        for (kind, name) in V3_EVENTS {
            // SAFETY: `manager` belongs to the player, `on_v3_event` has the `libvlc_callback_t` signature, and the
            // sink stays alive until every event is detached in `Drop`.
            let rc =
                unsafe { (api.libvlc_event_attach)(manager, *kind, Some(on_v3_event), sink.as_ptr().cast()) };
            if rc != 0 {
                // Roll back: `libvlc_event_detach` aborts when the listener is not registered, so only the
                // successfully attached events may be detached.
                for (kind, _) in &attached {
                    // SAFETY: this triple was attached above and is being detached for the first time.
                    unsafe {
                        (api.libvlc_event_detach)(manager, *kind, Some(on_v3_event), sink.as_ptr().cast());
                    }
                }
                // SAFETY: no callback can reach the sink any more, and it came from `Box::into_raw` above.
                unsafe { drop(Box::from_raw(sink.as_ptr())) };
                return Err(HandleError::EventAttach {
                    event: name,
                    code: rc,
                });
            }
            attached.push((*kind, *name));
        }

        self.v3 = Some(V3State {
            manager,
            sink,
            attached,
        });
        Ok(())
    }

    /// The raw player pointer, for the sibling `player` module.
    pub(crate) fn as_ptr(&self) -> *mut LibvlcMediaPlayer {
        self.raw.as_ptr()
    }

    /// The ABI in use.
    #[must_use]
    pub fn backend(&self) -> Backend {
        self.lib.backend()
    }

    /// The runtime this player belongs to.
    #[must_use]
    pub fn lib(&self) -> &'static Libvlc {
        self.lib
    }

    /// Keeps `context` alive until libvlc is done with this player, so vmem callbacks can borrow it.
    ///
    /// Returns `false` when a context is already installed: one video-output bridge per player.
    pub(crate) fn keep_vmem_context(&self, context: Arc<dyn Any + Send + Sync>) -> bool {
        let mut slot = self
            .vmem_keepalive
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if slot.is_some() {
            return false;
        }
        *slot = Some(context);
        true
    }

    /// Install the vmem picture callbacks (`libvlc_video_set_callbacks`).
    ///
    /// `opaque` must stay valid until the player is released; [`Self::keep_vmem_context`] is how the output bridge
    /// guarantees that.
    pub(crate) fn set_vmem_callbacks(
        &self,
        lock: LibvlcVideoLockCb,
        unlock: Option<LibvlcVideoUnlockCb>,
        display: Option<LibvlcVideoDisplayCb>,
        opaque: *mut c_void,
    ) {
        // SAFETY: the player is alive and `opaque` is kept alive by the context installed via
        // `keep_vmem_context` until after `Drop` releases the player.
        unsafe {
            match self.lib.backend() {
                Backend::Vlc3 => (self.lib.v3().expect("v3 table").libvlc_video_set_callbacks)(
                    self.as_ptr(),
                    Some(lock),
                    unlock,
                    display,
                    opaque,
                ),
                Backend::Vlc4 => (self.lib.v4().expect("v4 table").libvlc_video_set_callbacks)(
                    self.as_ptr(),
                    Some(lock),
                    unlock,
                    display,
                    opaque,
                ),
            }
        }
    }

    /// Install the vmem format negotiation callbacks (`libvlc_video_set_format_callbacks`).
    pub(crate) fn set_vmem_format_callbacks(
        &self,
        setup: LibvlcVideoFormatCb,
        cleanup: Option<LibvlcVideoCleanupCb>,
    ) {
        // SAFETY: the player is alive; both function pointers remain valid for the process lifetime and the same
        // opaque pointer given to `set_vmem_callbacks` is used implicitly by libvlc for the format callbacks.
        unsafe {
            match self.lib.backend() {
                Backend::Vlc3 => {
                    (self.lib.v3().expect("v3 table").libvlc_video_set_format_callbacks)(
                        self.as_ptr(),
                        Some(setup),
                        cleanup,
                    );
                }
                Backend::Vlc4 => {
                    (self.lib.v4().expect("v4 table").libvlc_video_set_format_callbacks)(
                        self.as_ptr(),
                        Some(setup),
                        cleanup,
                    );
                }
            }
        }
    }

    /// Embed the video output in the X11 window `drawable`, or pass `0` to detach
    /// (`libvlc_media_player_set_xwindow`).
    pub fn set_xwindow(&self, drawable: u32) {
        // SAFETY: the player is alive; libvlc only stores the XID and opens its own X11 connection when the vout
        // starts.
        unsafe {
            match self.lib.backend() {
                Backend::Vlc3 => {
                    (self.lib.v3().expect("v3 table").libvlc_media_player_set_xwindow)(
                        self.as_ptr(),
                        drawable,
                    );
                }
                Backend::Vlc4 => {
                    (self.lib.v4().expect("v4 table").libvlc_media_player_set_xwindow)(
                        self.as_ptr(),
                        drawable,
                    );
                }
            }
        }
    }

    /// The X11 window id last given to libvlc, or `0` when none is set
    /// (`libvlc_media_player_get_xwindow`).
    #[must_use]
    pub fn xwindow(&self) -> u32 {
        // SAFETY: the player is alive and the call returns a plain integer.
        unsafe {
            match self.lib.backend() {
                Backend::Vlc3 => {
                    (self.lib.v3().expect("v3 table").libvlc_media_player_get_xwindow)(self.as_ptr())
                }
                Backend::Vlc4 => {
                    (self.lib.v4().expect("v4 table").libvlc_media_player_get_xwindow)(self.as_ptr())
                }
            }
        }
    }

    /// Replace the media the player will play.
    pub fn set_media(&self, media: &Media) {
        // SAFETY: both objects are alive; libvlc retains the media itself.
        unsafe {
            match self.lib.backend() {
                Backend::Vlc3 => (self.lib.v3().expect("v3 table").libvlc_media_player_set_media)(
                    self.as_ptr(),
                    media.as_ptr(),
                ),
                Backend::Vlc4 => (self.lib.v4().expect("v4 table").libvlc_media_player_set_media)(
                    self.as_ptr(),
                    media.as_ptr(),
                ),
            }
        }
    }

    /// Start or resume playback.
    ///
    /// # Errors
    ///
    /// [`HandleError::Call`] when libvlc refuses to start (usually a missing plugin).
    ///
    /// # Deadlock
    ///
    /// Never call this from an event handler (ADR-0003).
    pub fn play(&self) -> Result<(), HandleError> {
        // SAFETY: the player is alive; `play` starts its worker thread.
        let rc = unsafe {
            match self.lib.backend() {
                Backend::Vlc3 => (self.lib.v3().expect("v3 table").libvlc_media_player_play)(self.as_ptr()),
                Backend::Vlc4 => (self.lib.v4().expect("v4 table").libvlc_media_player_play)(self.as_ptr()),
            }
        };
        if rc == 0 {
            Ok(())
        } else {
            Err(HandleError::Call {
                operation: "libvlc_media_player_play",
                code: rc,
            })
        }
    }

    /// Wait until 4.x's asynchronous `stop` has actually finished.
    ///
    /// `libvlc_media_player_stop_async` only schedules the stop; libvlc's own documentation says to wait for the
    /// `Stopped` state before assuming the input and decoder threads are gone. Releasing the player before that
    /// tears down libvlc's decoder threads underneath it (observed as a segfault inside `faad`/`soxr`). 3.x's
    /// `stop` is synchronous, so this is a no-op there.
    ///
    /// The wait is bounded: a player that never reports `Stopped` is left to libvlc rather than hanging teardown.
    pub fn wait_for_stopped(&self) {
        if self.lib.backend() != Backend::Vlc4 {
            return;
        }
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while std::time::Instant::now() < deadline {
            if matches!(
                self.state(),
                PlayerState::Stopped | PlayerState::NothingSpecial | PlayerState::Error
            ) {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }
    /// Toggle pause.
    pub fn pause(&self) {
        // SAFETY: the player is alive.
        unsafe {
            match self.lib.backend() {
                Backend::Vlc3 => {
                    (self.lib.v3().expect("v3 table").libvlc_media_player_pause)(self.as_ptr());
                }
                Backend::Vlc4 => {
                    (self.lib.v4().expect("v4 table").libvlc_media_player_pause)(self.as_ptr());
                }
            }
        }
    }

    /// Set the pause state explicitly (`true` pauses).
    pub fn set_pause(&self, paused: bool) {
        let value = c_int::from(paused);
        // SAFETY: the player is alive.
        unsafe {
            match self.lib.backend() {
                Backend::Vlc3 => {
                    (self.lib.v3().expect("v3 table").libvlc_media_player_set_pause)(self.as_ptr(), value);
                }
                Backend::Vlc4 => {
                    (self.lib.v4().expect("v4 table").libvlc_media_player_set_pause)(self.as_ptr(), value);
                }
            }
        }
    }

    /// Stop playback.
    ///
    /// 3.x `stop` is synchronous and blocks until the input thread is gone; 4.x only schedules the stop
    /// (`stop_async`). **Never call this from an event handler** — see the module docs.
    ///
    /// # Errors
    ///
    /// [`HandleError::Call`] when 4.x refuses to schedule the stop.
    pub fn stop(&self) -> Result<(), HandleError> {
        // SAFETY: the player is alive.
        unsafe {
            match self.lib.backend() {
                Backend::Vlc3 => {
                    (self.lib.v3().expect("v3 table").libvlc_media_player_stop)(self.as_ptr());
                    Ok(())
                }
                Backend::Vlc4 => {
                    let rc = (self.lib.v4().expect("v4 table").libvlc_media_player_stop_async)(self.as_ptr());
                    if rc == 0 {
                        Ok(())
                    } else {
                        Err(HandleError::Call {
                            operation: "libvlc_media_player_stop_async",
                            code: rc,
                        })
                    }
                }
            }
        }
    }

    /// The current state.
    #[must_use]
    pub fn state(&self) -> PlayerState {
        // SAFETY: the player is alive.
        let raw = unsafe {
            match self.lib.backend() {
                Backend::Vlc3 => {
                    (self.lib.v3().expect("v3 table").libvlc_media_player_get_state)(self.as_ptr())
                }
                Backend::Vlc4 => {
                    (self.lib.v4().expect("v4 table").libvlc_media_player_get_state)(self.as_ptr())
                }
            }
        };
        PlayerState::from_raw(self.lib.backend(), raw)
    }

    /// Current position in **microseconds**, or a negative value when unknown.
    #[must_use]
    pub fn time_us(&self) -> i64 {
        // SAFETY: the player is alive.
        let raw = unsafe {
            match self.lib.backend() {
                Backend::Vlc3 => {
                    (self.lib.v3().expect("v3 table").libvlc_media_player_get_time)(self.as_ptr())
                }
                Backend::Vlc4 => {
                    (self.lib.v4().expect("v4 table").libvlc_media_player_get_time)(self.as_ptr())
                }
            }
        };
        to_micros_or_sentinel(self.lib.backend().time_unit(), raw)
    }

    /// Seek to `time_us` microseconds.
    ///
    /// # Errors
    ///
    /// [`HandleError::Call`] when 4.x rejects the seek. 3.x `set_time` has no return value.
    pub fn set_time_us(&self, time_us: i64) -> Result<(), HandleError> {
        // µs → ms is a division, so it cannot overflow; rounding towards zero is what libvlc expects.
        let raw = self.lib.backend().time_unit().from_micros(time_us);
        // SAFETY: the player is alive.
        unsafe {
            match self.lib.backend() {
                Backend::Vlc3 => {
                    (self.lib.v3().expect("v3 table").libvlc_media_player_set_time)(self.as_ptr(), raw);
                    Ok(())
                }
                Backend::Vlc4 => {
                    // `b_fast = false`: seek accurately rather than dropping frames.
                    let rc = (self.lib.v4().expect("v4 table").libvlc_media_player_set_time)(
                        self.as_ptr(),
                        raw,
                        false,
                    );
                    if rc == 0 {
                        Ok(())
                    } else {
                        Err(HandleError::Call {
                            operation: "libvlc_media_player_set_time",
                            code: rc,
                        })
                    }
                }
            }
        }
    }

    /// Media length in **microseconds**, or a negative value when unknown.
    #[must_use]
    pub fn length_us(&self) -> i64 {
        // SAFETY: the player is alive.
        let raw = unsafe {
            match self.lib.backend() {
                Backend::Vlc3 => {
                    (self.lib.v3().expect("v3 table").libvlc_media_player_get_length)(self.as_ptr())
                }
                Backend::Vlc4 => {
                    (self.lib.v4().expect("v4 table").libvlc_media_player_get_length)(self.as_ptr())
                }
            }
        };
        to_micros_or_sentinel(self.lib.backend().time_unit(), raw)
    }

    /// Playback position as a fraction, 0.0–1.0.
    #[must_use]
    pub fn position(&self) -> f64 {
        // SAFETY: the player is alive.
        unsafe {
            match self.lib.backend() {
                Backend::Vlc3 => f64::from((self
                    .lib
                    .v3()
                    .expect("v3 table")
                    .libvlc_media_player_get_position)(
                    self.as_ptr()
                )),
                Backend::Vlc4 => {
                    (self.lib.v4().expect("v4 table").libvlc_media_player_get_position)(self.as_ptr())
                }
            }
        }
    }

    /// Seek to a fraction of the media, 0.0–1.0.
    ///
    /// # Errors
    ///
    /// [`HandleError::Call`] when 4.x rejects the seek. 3.x `set_position` has no return value.
    pub fn set_position(&self, position: f64) -> Result<(), HandleError> {
        // SAFETY: the player is alive.
        unsafe {
            match self.lib.backend() {
                Backend::Vlc3 => {
                    (self.lib.v3().expect("v3 table").libvlc_media_player_set_position)(
                        self.as_ptr(),
                        position as f32,
                    );
                    Ok(())
                }
                Backend::Vlc4 => {
                    let rc = (self.lib.v4().expect("v4 table").libvlc_media_player_set_position)(
                        self.as_ptr(),
                        position,
                        false,
                    );
                    if rc == 0 {
                        Ok(())
                    } else {
                        Err(HandleError::Call {
                            operation: "libvlc_media_player_set_position",
                            code: rc,
                        })
                    }
                }
            }
        }
    }

    /// Playback rate; 1.0 is normal speed.
    #[must_use]
    pub fn rate(&self) -> f32 {
        // SAFETY: the player is alive.
        unsafe {
            match self.lib.backend() {
                Backend::Vlc3 => {
                    (self.lib.v3().expect("v3 table").libvlc_media_player_get_rate)(self.as_ptr())
                }
                Backend::Vlc4 => {
                    (self.lib.v4().expect("v4 table").libvlc_media_player_get_rate)(self.as_ptr())
                }
            }
        }
    }

    /// Set the playback rate.
    ///
    /// # Errors
    ///
    /// [`HandleError::Call`] when libvlc rejects the rate.
    pub fn set_rate(&self, rate: f32) -> Result<(), HandleError> {
        // SAFETY: the player is alive.
        let rc = unsafe {
            match self.lib.backend() {
                Backend::Vlc3 => {
                    (self.lib.v3().expect("v3 table").libvlc_media_player_set_rate)(self.as_ptr(), rate)
                }
                Backend::Vlc4 => {
                    (self.lib.v4().expect("v4 table").libvlc_media_player_set_rate)(self.as_ptr(), rate)
                }
            }
        };
        if rc == 0 {
            Ok(())
        } else {
            Err(HandleError::Call {
                operation: "libvlc_media_player_set_rate",
                code: rc,
            })
        }
    }

    /// Whether the current media can be seeked.
    #[must_use]
    pub fn is_seekable(&self) -> bool {
        // SAFETY: the player is alive.
        unsafe {
            match self.lib.backend() {
                Backend::Vlc3 => {
                    (self.lib.v3().expect("v3 table").libvlc_media_player_is_seekable)(self.as_ptr()) != 0
                }
                Backend::Vlc4 => {
                    (self.lib.v4().expect("v4 table").libvlc_media_player_is_seekable)(self.as_ptr())
                }
            }
        }
    }

    /// Whether the current media can be paused.
    #[must_use]
    pub fn can_pause(&self) -> bool {
        // SAFETY: the player is alive.
        unsafe {
            match self.lib.backend() {
                Backend::Vlc3 => {
                    (self.lib.v3().expect("v3 table").libvlc_media_player_can_pause)(self.as_ptr()) != 0
                }
                Backend::Vlc4 => {
                    (self.lib.v4().expect("v4 table").libvlc_media_player_can_pause)(self.as_ptr())
                }
            }
        }
    }

    /// The number of video outputs, which is non-zero only while a video track is playing.
    #[must_use]
    pub fn has_vout(&self) -> u32 {
        // SAFETY: the player is alive.
        unsafe {
            match self.lib.backend() {
                Backend::Vlc3 => {
                    (self.lib.v3().expect("v3 table").libvlc_media_player_has_vout)(self.as_ptr())
                }
                Backend::Vlc4 => {
                    (self.lib.v4().expect("v4 table").libvlc_media_player_has_vout)(self.as_ptr())
                }
            }
        }
    }

    /// Current volume as a percentage, 0–200; a negative value means "no audio output".
    #[must_use]
    pub fn volume(&self) -> i32 {
        // SAFETY: the player is alive.
        unsafe {
            match self.lib.backend() {
                Backend::Vlc3 => (self.lib.v3().expect("v3 table").libvlc_audio_get_volume)(self.as_ptr()),
                Backend::Vlc4 => (self.lib.v4().expect("v4 table").libvlc_audio_get_volume)(self.as_ptr()),
            }
        }
    }

    /// Set the volume as a percentage, 0–200.
    ///
    /// # Errors
    ///
    /// [`HandleError::Call`] when libvlc rejects the value (typically because there is no audio output).
    pub fn set_volume(&self, volume: i32) -> Result<(), HandleError> {
        // SAFETY: the player is alive.
        let rc = unsafe {
            match self.lib.backend() {
                Backend::Vlc3 => {
                    (self.lib.v3().expect("v3 table").libvlc_audio_set_volume)(self.as_ptr(), volume)
                }
                Backend::Vlc4 => {
                    (self.lib.v4().expect("v4 table").libvlc_audio_set_volume)(self.as_ptr(), volume)
                }
            }
        };
        if rc == 0 {
            Ok(())
        } else {
            Err(HandleError::Call {
                operation: "libvlc_audio_set_volume",
                code: rc,
            })
        }
    }

    /// Whether audio is muted.
    #[must_use]
    pub fn is_muted(&self) -> bool {
        // SAFETY: the player is alive.
        unsafe {
            match self.lib.backend() {
                Backend::Vlc3 => (self.lib.v3().expect("v3 table").libvlc_audio_get_mute)(self.as_ptr()) != 0,
                Backend::Vlc4 => (self.lib.v4().expect("v4 table").libvlc_audio_get_mute)(self.as_ptr()) != 0,
            }
        }
    }

    /// Mute or unmute.
    pub fn set_muted(&self, muted: bool) {
        let value = c_int::from(muted);
        // SAFETY: the player is alive.
        unsafe {
            match self.lib.backend() {
                Backend::Vlc3 => {
                    (self.lib.v3().expect("v3 table").libvlc_audio_set_mute)(self.as_ptr(), value);
                }
                Backend::Vlc4 => {
                    (self.lib.v4().expect("v4 table").libvlc_audio_set_mute)(self.as_ptr(), value);
                }
            }
        }
    }

    /// Subtitle delay in **microseconds**.
    #[must_use]
    pub fn subtitle_delay_us(&self) -> i64 {
        // SAFETY: the player is alive.
        unsafe {
            match self.lib.backend() {
                Backend::Vlc3 => (self.lib.v3().expect("v3 table").libvlc_video_get_spu_delay)(self.as_ptr()),
                Backend::Vlc4 => (self.lib.v4().expect("v4 table").libvlc_video_get_spu_delay)(self.as_ptr()),
            }
        }
    }

    /// Set the subtitle delay in **microseconds**.
    ///
    /// # Errors
    ///
    /// [`HandleError::Call`] when libvlc rejects the value.
    pub fn set_subtitle_delay_us(&self, delay_us: i64) -> Result<(), HandleError> {
        // SAFETY: the player is alive.
        let rc = unsafe {
            match self.lib.backend() {
                Backend::Vlc3 => {
                    (self.lib.v3().expect("v3 table").libvlc_video_set_spu_delay)(self.as_ptr(), delay_us)
                }
                Backend::Vlc4 => {
                    (self.lib.v4().expect("v4 table").libvlc_video_set_spu_delay)(self.as_ptr(), delay_us)
                }
            }
        };
        if rc == 0 {
            Ok(())
        } else {
            Err(HandleError::Call {
                operation: "libvlc_video_set_spu_delay",
                code: rc,
            })
        }
    }

    /// Audio delay in **microseconds**.
    #[must_use]
    pub fn audio_delay_us(&self) -> i64 {
        // SAFETY: the player is alive.
        unsafe {
            match self.lib.backend() {
                Backend::Vlc3 => (self.lib.v3().expect("v3 table").libvlc_audio_get_delay)(self.as_ptr()),
                Backend::Vlc4 => (self.lib.v4().expect("v4 table").libvlc_audio_get_delay)(self.as_ptr()),
            }
        }
    }

    /// Set the audio delay in **microseconds**.
    ///
    /// # Errors
    ///
    /// [`HandleError::Call`] when libvlc rejects the value.
    pub fn set_audio_delay_us(&self, delay_us: i64) -> Result<(), HandleError> {
        // SAFETY: the player is alive.
        let rc = unsafe {
            match self.lib.backend() {
                Backend::Vlc3 => {
                    (self.lib.v3().expect("v3 table").libvlc_audio_set_delay)(self.as_ptr(), delay_us)
                }
                Backend::Vlc4 => {
                    (self.lib.v4().expect("v4 table").libvlc_audio_set_delay)(self.as_ptr(), delay_us)
                }
            }
        };
        if rc == 0 {
            Ok(())
        } else {
            Err(HandleError::Call {
                operation: "libvlc_audio_set_delay",
                code: rc,
            })
        }
    }

    /// The video dimensions in pixels, or `None` while no video output exists.
    #[must_use]
    pub fn video_size(&self) -> Option<(u32, u32)> {
        let mut width: c_uint = 0;
        let mut height: c_uint = 0;
        // SAFETY: the player is alive and both out-parameters are valid for writes.
        let rc = unsafe {
            match self.lib.backend() {
                Backend::Vlc3 => (self.lib.v3().expect("v3 table").libvlc_video_get_size)(
                    self.as_ptr(),
                    0,
                    &raw mut width,
                    &raw mut height,
                ),
                Backend::Vlc4 => (self.lib.v4().expect("v4 table").libvlc_video_get_size)(
                    self.as_ptr(),
                    0,
                    &raw mut width,
                    &raw mut height,
                ),
            }
        };
        (rc == 0 && width > 0 && height > 0).then_some((width, height))
    }

    /// Write a snapshot of the current video frame to `path`.
    ///
    /// Requires a real video output: with `--vout=dummy` libvlc fails with "no video" (see `context/playback.md`).
    ///
    /// # Errors
    ///
    /// [`HandleError::InteriorNul`] or [`HandleError::Call`].
    pub fn take_snapshot(&self, path: &Path, width: u32, height: u32) -> Result<(), HandleError> {
        let c_path =
            CString::new(path.as_os_str().as_encoded_bytes()).map_err(|_| HandleError::InteriorNul)?;
        // SAFETY: the player is alive and `c_path` outlives the call.
        let rc = unsafe {
            match self.lib.backend() {
                Backend::Vlc3 => (self.lib.v3().expect("v3 table").libvlc_video_take_snapshot)(
                    self.as_ptr(),
                    0,
                    c_path.as_ptr(),
                    width,
                    height,
                ),
                Backend::Vlc4 => (self.lib.v4().expect("v4 table").libvlc_video_take_snapshot)(
                    self.as_ptr(),
                    0,
                    c_path.as_ptr(),
                    width,
                    height,
                ),
            }
        };
        if rc == 0 {
            Ok(())
        } else {
            Err(HandleError::Call {
                operation: "libvlc_video_take_snapshot",
                code: rc,
            })
        }
    }

    /// Set the video aspect ratio (`"16:9"`, or an empty string to reset).
    pub fn set_aspect_ratio(&self, aspect: &str) {
        let Ok(c_aspect) = CString::new(aspect) else {
            return;
        };
        // SAFETY: the player is alive and `c_aspect` outlives the call.
        unsafe {
            match self.lib.backend() {
                Backend::Vlc3 => (self.lib.v3().expect("v3 table").libvlc_video_set_aspect_ratio)(
                    self.as_ptr(),
                    c_aspect.as_ptr(),
                ),
                Backend::Vlc4 => (self.lib.v4().expect("v4 table").libvlc_video_set_aspect_ratio)(
                    self.as_ptr(),
                    c_aspect.as_ptr(),
                ),
            }
        }
    }

    /// Set the video crop geometry (`"640x480"`, or an empty string to reset).
    ///
    /// 4.x has no `libvlc_video_set_crop_geometry`; it exposes `set_crop_ratio` / `set_crop_window` /
    /// `set_crop_border` instead, and `WxH` is expressed as `set_crop_window(0, 0, W, H)`. An aspect-ratio style
    /// geometry (`"16:9"`) has no 4.x equivalent and is reported as unsupported.
    ///
    /// # Errors
    ///
    /// [`HandleError::InteriorNul`] or [`HandleError::Call`] on 4.x when the geometry cannot be expressed; never
    /// on 3.x.
    pub fn set_crop_geometry(&self, geometry: &str) -> Result<(), HandleError> {
        match self.lib.backend() {
            Backend::Vlc3 => {
                let Ok(c_geometry) = CString::new(geometry) else {
                    return Err(HandleError::InteriorNul);
                };
                // SAFETY: the player is alive and `c_geometry` outlives the call.
                unsafe {
                    (self.lib.v3().expect("v3 table").libvlc_video_set_crop_geometry)(
                        self.as_ptr(),
                        c_geometry.as_ptr(),
                    );
                }
                Ok(())
            }
            Backend::Vlc4 => {
                let api = self.lib.v4().expect("v4 table");
                if geometry.is_empty() {
                    // SAFETY: the player is alive; a zero window means "no crop".
                    unsafe { (api.libvlc_video_set_crop_window)(self.as_ptr(), 0, 0, 0, 0) };
                    return Ok(());
                }
                let Some((width, height)) = parse_pixel_geometry(geometry) else {
                    return Err(HandleError::Call {
                        operation: "libvlc_video_set_crop_window",
                        code: -1,
                    });
                };
                // SAFETY: the player is alive.
                unsafe {
                    (api.libvlc_video_set_crop_window)(self.as_ptr(), 0, 0, width, height);
                }
                Ok(())
            }
        }
    }

    /// The current chapter index.
    #[must_use]
    pub fn chapter(&self) -> i32 {
        // SAFETY: the player is alive.
        unsafe {
            match self.lib.backend() {
                Backend::Vlc3 => {
                    (self.lib.v3().expect("v3 table").libvlc_media_player_get_chapter)(self.as_ptr())
                }
                Backend::Vlc4 => {
                    (self.lib.v4().expect("v4 table").libvlc_media_player_get_chapter)(self.as_ptr())
                }
            }
        }
    }

    /// Seek to a chapter index.
    pub fn set_chapter(&self, chapter: i32) {
        // SAFETY: the player is alive.
        unsafe {
            match self.lib.backend() {
                Backend::Vlc3 => {
                    (self.lib.v3().expect("v3 table").libvlc_media_player_set_chapter)(
                        self.as_ptr(),
                        chapter,
                    );
                }
                Backend::Vlc4 => {
                    (self.lib.v4().expect("v4 table").libvlc_media_player_set_chapter)(
                        self.as_ptr(),
                        chapter,
                    );
                }
            }
        }
    }

    /// The number of chapters in the current title, or -1 when unknown.
    #[must_use]
    pub fn chapter_count(&self) -> i32 {
        // SAFETY: the player is alive.
        unsafe {
            match self.lib.backend() {
                Backend::Vlc3 => (self
                    .lib
                    .v3()
                    .expect("v3 table")
                    .libvlc_media_player_get_chapter_count)(self.as_ptr()),
                Backend::Vlc4 => (self
                    .lib
                    .v4()
                    .expect("v4 table")
                    .libvlc_media_player_get_chapter_count)(self.as_ptr()),
            }
        }
    }

    /// The number of chapters in `title`, or -1 when unknown.
    #[must_use]
    pub fn chapter_count_for_title(&self, title: i32) -> i32 {
        // SAFETY: the player is alive.
        unsafe {
            match self.lib.backend() {
                Backend::Vlc3 => (self
                    .lib
                    .v3()
                    .expect("v3 table")
                    .libvlc_media_player_get_chapter_count_for_title)(
                    self.as_ptr(), title
                ),
                Backend::Vlc4 => (self
                    .lib
                    .v4()
                    .expect("v4 table")
                    .libvlc_media_player_get_chapter_count_for_title)(
                    self.as_ptr(), title
                ),
            }
        }
    }

    /// Advance to the next chapter.
    pub fn next_chapter(&self) {
        // SAFETY: the player is alive.
        unsafe {
            match self.lib.backend() {
                Backend::Vlc3 => {
                    (self.lib.v3().expect("v3 table").libvlc_media_player_next_chapter)(self.as_ptr());
                }
                Backend::Vlc4 => {
                    (self.lib.v4().expect("v4 table").libvlc_media_player_next_chapter)(self.as_ptr());
                }
            }
        }
    }

    /// Go back to the previous chapter.
    pub fn previous_chapter(&self) {
        // SAFETY: the player is alive.
        unsafe {
            match self.lib.backend() {
                Backend::Vlc3 => {
                    (self
                        .lib
                        .v3()
                        .expect("v3 table")
                        .libvlc_media_player_previous_chapter)(self.as_ptr());
                }
                Backend::Vlc4 => {
                    (self
                        .lib
                        .v4()
                        .expect("v4 table")
                        .libvlc_media_player_previous_chapter)(self.as_ptr());
                }
            }
        }
    }

    /// The current title index.
    #[must_use]
    pub fn title(&self) -> i32 {
        // SAFETY: the player is alive.
        unsafe {
            match self.lib.backend() {
                Backend::Vlc3 => {
                    (self.lib.v3().expect("v3 table").libvlc_media_player_get_title)(self.as_ptr())
                }
                Backend::Vlc4 => {
                    (self.lib.v4().expect("v4 table").libvlc_media_player_get_title)(self.as_ptr())
                }
            }
        }
    }

    /// The number of titles, or -1 when unknown.
    #[must_use]
    pub fn title_count(&self) -> i32 {
        // SAFETY: the player is alive.
        unsafe {
            match self.lib.backend() {
                Backend::Vlc3 => (self
                    .lib
                    .v3()
                    .expect("v3 table")
                    .libvlc_media_player_get_title_count)(self.as_ptr()),
                Backend::Vlc4 => (self
                    .lib
                    .v4()
                    .expect("v4 table")
                    .libvlc_media_player_get_title_count)(self.as_ptr()),
            }
        }
    }

    /// Display the current title over the video for `timeout_ms` milliseconds.
    pub fn set_video_title_display(&self, position: c_int, timeout_ms: u32) {
        // SAFETY: the player is alive.
        unsafe {
            match self.lib.backend() {
                Backend::Vlc3 => (self
                    .lib
                    .v3()
                    .expect("v3 table")
                    .libvlc_media_player_set_video_title_display)(
                    self.as_ptr(), position, timeout_ms
                ),
                Backend::Vlc4 => (self
                    .lib
                    .v4()
                    .expect("v4 table")
                    .libvlc_media_player_set_video_title_display)(
                    self.as_ptr(), position, timeout_ms
                ),
            }
        }
    }

    /// Step one frame forward. Requires a paused video output.
    pub fn next_frame(&self) {
        // SAFETY: the player is alive.
        unsafe {
            match self.lib.backend() {
                Backend::Vlc3 => {
                    (self.lib.v3().expect("v3 table").libvlc_media_player_next_frame)(self.as_ptr());
                }
                Backend::Vlc4 => {
                    (self.lib.v4().expect("v4 table").libvlc_media_player_next_frame)(self.as_ptr());
                }
            }
        }
    }

    /// Step one frame backward (4.x only; 3.x has no such call).
    ///
    /// # Errors
    ///
    /// [`HandleError::Call`] when running on 3.x.
    pub fn previous_frame(&self) -> Result<(), HandleError> {
        match self.lib.backend() {
            Backend::Vlc3 => Err(HandleError::Call {
                operation: "libvlc_media_player_previous_frame (not in 3.x)",
                code: -1,
            }),
            Backend::Vlc4 => {
                // SAFETY: the player is alive.
                unsafe {
                    (self
                        .lib
                        .v4()
                        .expect("v4 table")
                        .libvlc_media_player_previous_frame)(self.as_ptr());
                }
                Ok(())
            }
        }
    }

    /// Add a subtitle or audio slave (`file:///…` MRL), optionally selecting it immediately.
    ///
    /// # Errors
    ///
    /// [`HandleError::InteriorNul`] or [`HandleError::Call`].
    pub fn add_slave(&self, kind: c_int, mrl: &str, select: bool) -> Result<(), HandleError> {
        let c_mrl = CString::new(mrl).map_err(|_| HandleError::InteriorNul)?;
        // SAFETY: the player is alive and `c_mrl` outlives the call.
        let rc = unsafe {
            match self.lib.backend() {
                Backend::Vlc3 => (self.lib.v3().expect("v3 table").libvlc_media_player_add_slave)(
                    self.as_ptr(),
                    kind,
                    c_mrl.as_ptr(),
                    select,
                ),
                Backend::Vlc4 => (self.lib.v4().expect("v4 table").libvlc_media_player_add_slave)(
                    self.as_ptr(),
                    kind,
                    c_mrl.as_ptr(),
                    select,
                ),
            }
        };
        if rc == 0 {
            Ok(())
        } else {
            Err(HandleError::Call {
                operation: "libvlc_media_player_add_slave",
                code: rc,
            })
        }
    }

    /// Current 4.x selected track, retained; `None` on 3.x or when nothing is selected.
    ///
    /// The caller becomes the owner of the returned track and must release it with
    /// [`MediaPlayer::release_track`]. This is the 4.x replacement for 3.x's `get_track` /
    /// `get_spu` integer ids.
    ///
    /// # Errors
    ///
    /// [`HandleError::Call`] on 3.x.
    pub fn selected_track(
        &self,
        kind: c_int,
    ) -> Result<Option<NonNull<crate::abi::types::MediaTrackV4>>, HandleError> {
        match self.lib.backend() {
            Backend::Vlc3 => Err(HandleError::Call {
                operation: "libvlc_media_player_get_selected_track (not in 3.x)",
                code: -1,
            }),
            Backend::Vlc4 => {
                // SAFETY: the player is alive.
                let raw = unsafe {
                    (self
                        .lib
                        .v4()
                        .expect("v4 table")
                        .libvlc_media_player_get_selected_track)(self.as_ptr(), kind)
                };
                Ok(NonNull::new(raw))
            }
        }
    }

    /// Release a track returned by [`MediaPlayer::selected_track`] or
    /// [`MediaPlayer::track_from_id`]. No-op on 3.x, whose track APIs do not hand out references.
    pub fn release_track(&self, track: NonNull<crate::abi::types::MediaTrackV4>) {
        if let Some(api) = self.lib.v4() {
            // SAFETY: the caller owns the reference and releases it exactly once.
            unsafe { (api.libvlc_media_track_release)(track.as_ptr()) };
        }
    }

    /// Look up a 4.x track by its libvlc id, retained; `None` on 3.x or when the id is unknown.
    ///
    /// As with [`MediaPlayer::selected_track`], release the result with [`MediaPlayer::release_track`].
    ///
    /// # Errors
    ///
    /// [`HandleError::InteriorNul`] or [`HandleError::Call`] on 3.x.
    pub fn track_from_id(
        &self,
        id: &str,
    ) -> Result<Option<NonNull<crate::abi::types::MediaTrackV4>>, HandleError> {
        match self.lib.backend() {
            Backend::Vlc3 => Err(HandleError::Call {
                operation: "libvlc_media_player_get_track_from_id (not in 3.x)",
                code: -1,
            }),
            Backend::Vlc4 => {
                let c_id = CString::new(id).map_err(|_| HandleError::InteriorNul)?;
                // SAFETY: the player is alive and `c_id` outlives the call.
                let raw = unsafe {
                    (self
                        .lib
                        .v4()
                        .expect("v4 table")
                        .libvlc_media_player_get_track_from_id)(
                        self.as_ptr(), c_id.as_ptr()
                    )
                };
                Ok(NonNull::new(raw))
            }
        }
    }

    /// Select a 4.x track (as returned by [`MediaPlayer::selected_track`]).
    ///
    /// # Errors
    ///
    /// [`HandleError::Call`] on 3.x.
    pub fn select_track(&self, track: NonNull<crate::abi::types::MediaTrackV4>) -> Result<(), HandleError> {
        match self.lib.backend() {
            Backend::Vlc3 => Err(HandleError::Call {
                operation: "libvlc_media_player_select_track (not in 3.x)",
                code: -1,
            }),
            Backend::Vlc4 => {
                // SAFETY: the player is alive and the track reference is live for the duration of the call.
                unsafe {
                    (self.lib.v4().expect("v4 table").libvlc_media_player_select_track)(
                        self.as_ptr(),
                        track.as_ptr(),
                    );
                }
                Ok(())
            }
        }
    }

    /// Disable all 4.x tracks of one type (0 audio, 1 video, 2 text).
    ///
    /// # Errors
    ///
    /// [`HandleError::Call`] on 3.x.
    pub fn unselect_track_type(&self, kind: c_int) -> Result<(), HandleError> {
        match self.lib.backend() {
            Backend::Vlc3 => Err(HandleError::Call {
                operation: "libvlc_media_player_unselect_track_type (not in 3.x)",
                code: -1,
            }),
            Backend::Vlc4 => {
                // SAFETY: the player is alive.
                unsafe {
                    (self
                        .lib
                        .v4()
                        .expect("v4 table")
                        .libvlc_media_player_unselect_track_type)(self.as_ptr(), kind);
                }
                Ok(())
            }
        }
    }

    /// The media currently set on the player, retained; `None` when nothing is set.
    ///
    /// Both backends' `libvlc_media_player_get_media` retain the returned descriptor, so the caller owns the
    /// [`Media`] and releases it in `Drop`.
    #[must_use]
    pub fn media(&self) -> Option<Media> {
        // SAFETY: the player is alive; libvlc returns NULL or a retained media descriptor.
        let raw = unsafe {
            match self.lib.backend() {
                Backend::Vlc3 => {
                    (self.lib.v3().expect("v3 table").libvlc_media_player_get_media)(self.as_ptr())
                }
                Backend::Vlc4 => {
                    (self.lib.v4().expect("v4 table").libvlc_media_player_get_media)(self.as_ptr())
                }
            }
        };
        NonNull::new(raw).map(|raw| Media {
            lib: self.lib,
            raw,
            instance: Arc::clone(&self.instance),
        })
    }

    /// The full chapter descriptions of one title (`FullChapterDescriptions(title)`), normalised to milliseconds.
    ///
    /// 3.x reports milliseconds and 4.x microseconds; both are converted here so the caller always sees
    /// [`ChapterDescription`](screenbox_core::models::ChapterDescription) units. Returns an empty vector when the
    /// title has no chapters.
    #[must_use]
    pub fn full_chapter_descriptions(&self, title: i32) -> Vec<screenbox_core::models::ChapterDescription> {
        use crate::abi::types::ChapterDescription as RawChapter;

        let unit = self.lib.backend().time_unit();
        let mut raw: *mut *mut RawChapter = std::ptr::null_mut();
        // SAFETY: the player is alive and `raw` is a valid out-parameter.
        let count = unsafe {
            match self.lib.backend() {
                Backend::Vlc3 => (self
                    .lib
                    .v3()
                    .expect("v3 table")
                    .libvlc_media_player_get_full_chapter_descriptions)(
                    self.as_ptr(), title, &raw mut raw
                ),
                Backend::Vlc4 => (self
                    .lib
                    .v4()
                    .expect("v4 table")
                    .libvlc_media_player_get_full_chapter_descriptions)(
                    self.as_ptr(), title, &raw mut raw
                ),
            }
        };
        if count <= 0 || raw.is_null() {
            return Vec::new();
        }

        let mut chapters = Vec::with_capacity(count as usize);
        for index in 0..count as usize {
            // SAFETY: libvlc returned `count` valid chapter pointers.
            let chapter = unsafe { *raw.add(index) };
            if chapter.is_null() {
                continue;
            }
            // SAFETY: the chapter entry is valid for the duration of the batch.
            let chapter = unsafe { &*chapter };
            // SAFETY: libvlc owns the name string for the duration of the batch.
            let name = unsafe { c_string_opt(chapter.psz_name) };
            chapters.push(screenbox_core::models::ChapterDescription::new(
                unit.to_millis(chapter.i_time_offset),
                unit.to_millis(chapter.i_duration),
                name,
            ));
        }

        // SAFETY: `raw` came from the matching getter and has not been released.
        unsafe {
            match self.lib.backend() {
                Backend::Vlc3 => (self
                    .lib
                    .v3()
                    .expect("v3 table")
                    .libvlc_chapter_descriptions_release)(
                    raw, u32::try_from(count).unwrap_or(0)
                ),
                Backend::Vlc4 => (self
                    .lib
                    .v4()
                    .expect("v4 table")
                    .libvlc_chapter_descriptions_release)(
                    raw, u32::try_from(count).unwrap_or(0)
                ),
            }
        }
        chapters
    }

    /// The full title descriptions (`FullTitleDescriptions`), each with its duration normalised to milliseconds.
    ///
    /// Returns `(duration_ms, name)` pairs in title order; an empty vector when the media has no titles.
    #[must_use]
    pub fn full_title_descriptions(&self) -> Vec<(i64, Option<String>)> {
        use crate::abi::types::TitleDescription as RawTitle;

        let unit = self.lib.backend().time_unit();
        let mut raw: *mut *mut RawTitle = std::ptr::null_mut();
        // SAFETY: the player is alive and `raw` is a valid out-parameter.
        let count = unsafe {
            match self.lib.backend() {
                Backend::Vlc3 => (self
                    .lib
                    .v3()
                    .expect("v3 table")
                    .libvlc_media_player_get_full_title_descriptions)(
                    self.as_ptr(), &raw mut raw
                ),
                Backend::Vlc4 => (self
                    .lib
                    .v4()
                    .expect("v4 table")
                    .libvlc_media_player_get_full_title_descriptions)(
                    self.as_ptr(), &raw mut raw
                ),
            }
        };
        if count <= 0 || raw.is_null() {
            return Vec::new();
        }

        let mut titles = Vec::with_capacity(count as usize);
        for index in 0..count as usize {
            // SAFETY: libvlc returned `count` valid title pointers.
            let title = unsafe { *raw.add(index) };
            if title.is_null() {
                continue;
            }
            // SAFETY: the title entry is valid for the duration of the batch.
            let title = unsafe { &*title };
            // SAFETY: libvlc owns the name string for the duration of the batch.
            let name = unsafe { c_string_opt(title.psz_name) };
            titles.push((unit.to_millis(title.i_duration), name));
        }

        // SAFETY: `raw` came from the matching getter and has not been released.
        unsafe {
            match self.lib.backend() {
                Backend::Vlc3 => (self.lib.v3().expect("v3 table").libvlc_title_descriptions_release)(
                    raw,
                    u32::try_from(count).unwrap_or(0),
                ),
                Backend::Vlc4 => (self.lib.v4().expect("v4 table").libvlc_title_descriptions_release)(
                    raw,
                    u32::try_from(count).unwrap_or(0),
                ),
            }
        }
        titles
    }

    /// Select an audio track by its libvlc id; `-1` disables audio.
    ///
    /// 3.x calls `libvlc_audio_set_track`; 4.x looks the id up with `libvlc_media_player_get_track_from_id` and
    /// calls `select_track`, or `unselect_track_type` for `-1`.
    pub fn set_audio_track(&self, track_id: &str) {
        match self.lib.backend() {
            Backend::Vlc3 => {
                let id = parse_v3_track_id(track_id);
                // SAFETY: the player is alive.
                unsafe {
                    (self.lib.v3().expect("v3 table").libvlc_audio_set_track)(self.as_ptr(), id);
                }
            }
            Backend::Vlc4 => self.select_v4_track_by_id(track_id, crate::abi::types::track_type::AUDIO),
        }
    }

    /// Select a video track by its libvlc id; `-1` disables video.
    ///
    /// 3.x calls `libvlc_video_set_track`; 4.x uses `libvlc_media_player_get_track_from_id` + `select_track`.
    pub fn set_video_track(&self, track_id: &str) {
        match self.lib.backend() {
            Backend::Vlc3 => {
                let id = parse_v3_track_id(track_id);
                // SAFETY: the player is alive.
                unsafe {
                    (self.lib.v3().expect("v3 table").libvlc_video_set_track)(self.as_ptr(), id);
                }
            }
            Backend::Vlc4 => self.select_v4_track_by_id(track_id, crate::abi::types::track_type::VIDEO),
        }
    }

    /// Select a subtitle track (SPU) by its libvlc id; `-1` disables subtitles.
    ///
    /// 3.x calls `libvlc_video_set_spu`; 4.x uses `libvlc_media_player_get_track_from_id` + `select_track`.
    pub fn set_spu(&self, spu: &str) {
        match self.lib.backend() {
            Backend::Vlc3 => {
                let id = parse_v3_track_id(spu);
                // SAFETY: the player is alive.
                unsafe {
                    (self.lib.v3().expect("v3 table").libvlc_video_set_spu)(self.as_ptr(), id);
                }
            }
            Backend::Vlc4 => self.select_v4_track_by_id(spu, crate::abi::types::track_type::TEXT),
        }
    }

    /// The number of subtitle (SPU) tracks the player reports, 3.x only (`VlcPlayer.SpuCount`).
    ///
    /// On 4.x the count comes from [`MediaPlayer::selected_track`]'s replacement APIs; this returns `0` when the
    /// query is unavailable.
    #[must_use]
    pub fn spu_count(&self) -> i32 {
        match self.lib.backend() {
            // SAFETY: the player is alive.
            Backend::Vlc3 => unsafe {
                (self.lib.v3().expect("v3 table").libvlc_video_get_spu_count)(self.as_ptr())
            },
            Backend::Vlc4 => 0,
        }
    }

    /// The 4.x track selection shared by audio/video/SPU: look up the id and select it, or unselect the type.
    fn select_v4_track_by_id(&self, track_id: &str, kind: c_int) {
        let api = self.lib.v4().expect("v4 table");
        if track_id.is_empty() || track_id == "-1" {
            // SAFETY: the player is alive; unselecting a type has no sub-object.
            unsafe { (api.libvlc_media_player_unselect_track_type)(self.as_ptr(), kind) };
            return;
        }
        let Ok(c_id) = CString::new(track_id) else {
            return;
        };
        // SAFETY: the player is alive and `c_id` outlives the call; the returned track is retained.
        let raw = unsafe { (api.libvlc_media_player_get_track_from_id)(self.as_ptr(), c_id.as_ptr()) };
        let Some(track) = NonNull::new(raw) else {
            return;
        };
        // SAFETY: the player is alive and the track reference is live for the duration of the call.
        unsafe {
            (api.libvlc_media_player_select_track)(self.as_ptr(), track.as_ptr());
            (api.libvlc_media_track_release)(track.as_ptr());
        }
    }

    /// The currently selected audio output device (`VlcPlayer.OutputDevice`), or `None` when none is active.
    #[must_use]
    pub fn output_device(&self) -> Option<String> {
        // SAFETY: the player is alive; libvlc returns NULL or a libvlc-allocated string that must be freed.
        unsafe {
            let raw = match self.lib.backend() {
                Backend::Vlc3 => {
                    (self.lib.v3().expect("v3 table").libvlc_audio_output_device_get)(self.as_ptr())
                }
                Backend::Vlc4 => {
                    (self.lib.v4().expect("v4 table").libvlc_audio_output_device_get)(self.as_ptr())
                }
            };
            if raw.is_null() {
                return None;
            }
            let value = std::ffi::CStr::from_ptr(raw).to_string_lossy().into_owned();
            // SAFETY: `raw` came from libvlc's allocator and has not been freed.
            match self.lib.backend() {
                Backend::Vlc3 => (self.lib.v3().expect("v3 table").libvlc_free)(raw.cast()),
                Backend::Vlc4 => (self.lib.v4().expect("v4 table").libvlc_free)(raw.cast()),
            }
            Some(value)
        }
    }

    /// Select an audio output device by its identifier (`VlcPlayer.SetOutputDevice`).
    ///
    /// 3.x takes the module name as a separate argument (`None` lets libvlc pick); 4.x takes only the id.
    pub fn set_output_device(&self, device_id: &str) {
        let Ok(c_device) = CString::new(device_id) else {
            return;
        };
        // SAFETY: the player is alive and `c_device` outlives the call.
        unsafe {
            match self.lib.backend() {
                Backend::Vlc3 => (self.lib.v3().expect("v3 table").libvlc_audio_output_device_set)(
                    self.as_ptr(),
                    std::ptr::null(),
                    c_device.as_ptr(),
                ),
                Backend::Vlc4 => {
                    (self.lib.v4().expect("v4 table").libvlc_audio_output_device_set)(
                        self.as_ptr(),
                        c_device.as_ptr(),
                    );
                }
            }
        }
    }

    /// Selects or clears the cast renderer (`VlcPlayer.SetRenderer`).
    ///
    /// `None` clears the active renderer. Returns `true` when libvlc accepted the call. The renderer item must
    /// stay alive for the call; libvlc retains whatever it needs.
    #[must_use]
    pub fn set_renderer(&self, renderer: Option<&RendererItem>) -> bool {
        let raw = renderer.map_or(std::ptr::null_mut(), RendererItem::as_ptr);
        // SAFETY: the player is alive and `renderer` (when present) outlives the call.
        let rc = unsafe {
            match self.lib.backend() {
                Backend::Vlc3 => {
                    (self.lib.v3().expect("v3 table").libvlc_media_player_set_renderer)(self.as_ptr(), raw)
                }
                Backend::Vlc4 => {
                    (self.lib.v4().expect("v4 table").libvlc_media_player_set_renderer)(self.as_ptr(), raw)
                }
            }
        };
        rc == 0
    }

    /// Whether 3.x reports playback will start (`VlcPlayer.WillPlay`), false on 4.x.
    #[must_use]
    pub fn will_play(&self) -> bool {
        match self.lib.backend() {
            // SAFETY: the player is alive.
            Backend::Vlc3 => unsafe {
                (self.lib.v3().expect("v3 table").libvlc_media_player_will_play)(self.as_ptr()) != 0
            },
            Backend::Vlc4 => false,
        }
    }
}

impl Drop for MediaPlayer {
    fn drop(&mut self) {
        match self.lib.backend() {
            Backend::Vlc3 => {
                if let Some(v3) = self.v3.take() {
                    let api = self.lib.v3().expect("v3 table");
                    for (kind, _) in v3.attached {
                        // SAFETY: this exact triple was attached in `attach_v3_events` and is detached once here.
                        // `libvlc_event_detach` aborts when it cannot find the listener, so only attached events
                        // are passed.
                        unsafe {
                            (api.libvlc_event_detach)(
                                v3.manager,
                                kind,
                                Some(on_v3_event),
                                v3.sink.as_ptr().cast(),
                            );
                        }
                    }
                    // SAFETY: no listener can reach the sink now; it came from `Box::into_raw`.
                    unsafe { drop(Box::from_raw(v3.sink.as_ptr())) };
                }
                // SAFETY: `raw` came from `libvlc_media_player_new` and has not been released. Detaching events
                // first is required because the event manager dies with the player.
                unsafe {
                    (self.lib.v3().expect("v3 table").libvlc_media_player_release)(self.raw.as_ptr());
                }
            }
            Backend::Vlc4 => {
                // SAFETY: `raw` came from `libvlc_media_player_new` and has not been released. libvlc's destroy path
                // detaches its callbacks from the player, so the callback struct may be dropped after this call.
                unsafe {
                    (self.lib.v4().expect("v4 table").libvlc_media_player_release)(self.raw.as_ptr());
                }
                // `v4` is dropped here, after the player no longer references it.
                drop(self.v4.take());
            }
        }
    }
}

/// A held reference to a discovered renderer (`libvlc_renderer_item_t`).
///
/// libvlc only lends the pointer to discovery callbacks (`libvlc_RendererDiscovererItemAdded`/`Deleted`). Holding
/// it (`libvlc_renderer_item_hold` on 3.x, `libvlc_renderer_item_retain` on 4.x) keeps it alive after the callback
/// returns; clones take another reference and `Drop` releases one. Descriptions are read through libvlc on demand.
pub struct RendererItem {
    lib: &'static Libvlc,
    raw: NonNull<LibvlcRendererItem>,
}

// SAFETY: renderer items are reference-counted libvlc objects; every wrapper owns one reference released once.
unsafe impl Send for RendererItem {}
// SAFETY: see the `Send` impl above; all methods take `&self` and delegate to thread-safe libvlc calls.
unsafe impl Sync for RendererItem {}

impl std::fmt::Debug for RendererItem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RendererItem")
            .field("name", &self.name())
            .field("type", &self.renderer_type())
            .field("flags", &self.flags())
            .finish_non_exhaustive()
    }
}

impl Clone for RendererItem {
    fn clone(&self) -> Self {
        // SAFETY: `self.raw` is a live renderer item; hold/retain returns a new owned reference.
        let held = unsafe {
            match self.lib.backend() {
                Backend::Vlc3 => {
                    (self.lib.v3().expect("v3 table").libvlc_renderer_item_hold)(self.raw.as_ptr())
                }
                Backend::Vlc4 => {
                    (self.lib.v4().expect("v4 table").libvlc_renderer_item_retain)(self.raw.as_ptr())
                }
            }
        };
        Self {
            lib: self.lib,
            raw: NonNull::new(held).expect("libvlc_renderer_item hold returned NULL"),
        }
    }
}

impl Drop for RendererItem {
    fn drop(&mut self) {
        // SAFETY: `raw` holds one reference obtained from hold/retain or from_callback and not released yet.
        unsafe {
            match self.lib.backend() {
                Backend::Vlc3 => {
                    (self.lib.v3().expect("v3 table").libvlc_renderer_item_release)(self.raw.as_ptr())
                }
                Backend::Vlc4 => {
                    (self.lib.v4().expect("v4 table").libvlc_renderer_item_release)(self.raw.as_ptr())
                }
            }
        }
    }
}

impl RendererItem {
    /// Takes an owned reference to the item a discovery callback just handed over.
    ///
    /// # Safety
    ///
    /// `raw` must be NULL or a live `libvlc_renderer_item_t` owned by `lib` for the duration of the call.
    unsafe fn from_callback(lib: &'static Libvlc, raw: *mut LibvlcRendererItem) -> Option<Self> {
        let raw = NonNull::new(raw)?;
        // SAFETY: guaranteed by the caller; hold/retain returns a new reference to the same live item.
        let held = unsafe {
            match lib.backend() {
                Backend::Vlc3 => (lib.v3().expect("v3 table").libvlc_renderer_item_hold)(raw.as_ptr()),
                Backend::Vlc4 => (lib.v4().expect("v4 table").libvlc_renderer_item_retain)(raw.as_ptr()),
            }
        };
        NonNull::new(held).map(|raw| Self { lib, raw })
    }

    /// The raw pointer, for pointer comparison and for [`MediaPlayer::set_renderer`].
    pub(crate) fn as_ptr(&self) -> *mut LibvlcRendererItem {
        self.raw.as_ptr()
    }

    /// The renderer's human-readable name (`RendererItem.Name`), empty when libvlc has none.
    #[must_use]
    pub fn name(&self) -> String {
        // SAFETY: `raw` is a live renderer item; libvlc returns a borrowed string valid while the item lives.
        let ptr = unsafe {
            match self.lib.backend() {
                Backend::Vlc3 => {
                    (self.lib.v3().expect("v3 table").libvlc_renderer_item_name)(self.raw.as_ptr())
                }
                Backend::Vlc4 => {
                    (self.lib.v4().expect("v4 table").libvlc_renderer_item_name)(self.raw.as_ptr())
                }
            }
        };
        // SAFETY: as above; NULL is handled by `c_string_opt`.
        unsafe { c_string_opt(ptr) }.unwrap_or_default()
    }

    /// The renderer type reported by the discoverer (`RendererItem.Type`), e.g. `"chromecast"`.
    #[must_use]
    pub fn renderer_type(&self) -> String {
        // SAFETY: `raw` is a live renderer item; libvlc returns a borrowed string valid while the item lives.
        let ptr = unsafe {
            match self.lib.backend() {
                Backend::Vlc3 => {
                    (self.lib.v3().expect("v3 table").libvlc_renderer_item_type)(self.raw.as_ptr())
                }
                Backend::Vlc4 => {
                    (self.lib.v4().expect("v4 table").libvlc_renderer_item_type)(self.raw.as_ptr())
                }
            }
        };
        // SAFETY: as above; NULL is handled by `c_string_opt`.
        unsafe { c_string_opt(ptr) }.unwrap_or_default()
    }

    /// The renderer's icon URI (`RendererItem.IconUri`), `None` when the discoverer supplies none.
    #[must_use]
    pub fn icon_uri(&self) -> Option<String> {
        // SAFETY: `raw` is a live renderer item; libvlc returns a borrowed string valid while the item lives.
        let ptr = unsafe {
            match self.lib.backend() {
                Backend::Vlc3 => {
                    (self.lib.v3().expect("v3 table").libvlc_renderer_item_icon_uri)(self.raw.as_ptr())
                }
                Backend::Vlc4 => {
                    (self.lib.v4().expect("v4 table").libvlc_renderer_item_icon_uri)(self.raw.as_ptr())
                }
            }
        };
        // SAFETY: as above; NULL is handled by `c_string_opt`.
        unsafe { c_string_opt(ptr) }
    }

    /// The capability bitmask (`libvlc_renderer_item_flags`).
    #[must_use]
    pub fn flags(&self) -> c_int {
        // SAFETY: `raw` is a live renderer item.
        unsafe {
            match self.lib.backend() {
                Backend::Vlc3 => {
                    (self.lib.v3().expect("v3 table").libvlc_renderer_item_flags)(self.raw.as_ptr())
                }
                Backend::Vlc4 => {
                    (self.lib.v4().expect("v4 table").libvlc_renderer_item_flags)(self.raw.as_ptr())
                }
            }
        }
    }

    /// Whether the renderer can play audio (`LIBVLC_RENDERER_CAN_AUDIO`).
    #[must_use]
    pub fn can_render_audio(&self) -> bool {
        self.flags() & 0x0001 != 0
    }

    /// Whether the renderer can render video (`LIBVLC_RENDERER_CAN_VIDEO`).
    #[must_use]
    pub fn can_render_video(&self) -> bool {
        self.flags() & 0x0002 != 0
    }
}

/// One event from a [`RendererDiscoverer`].
#[derive(Debug)]
pub enum RendererDiscovererEvent {
    /// A renderer appeared on the network.
    ItemAdded(RendererItem),
    /// A renderer disappeared; its pointer equals the one previously added.
    ItemRemoved(RendererItem),
}

/// Receives [`RendererDiscovererEvent`]s on libvlc's discovery thread.
pub type RendererDiscovererHandler = Arc<dyn Fn(RendererDiscovererEvent) + Send + Sync>;

/// Payload handed to libvlc as the discoverer callback user-data.
struct RendererSink {
    lib: &'static Libvlc,
    handler: RendererDiscovererHandler,
}

impl RendererSink {
    /// Borrow the sink from the opaque pointer libvlc hands back.
    ///
    /// # Safety
    ///
    /// `data` must be the pointer registered for this discoverer, and the owning [`RendererDiscoverer`] must still
    /// be alive.
    unsafe fn from_opaque<'a>(data: *mut c_void) -> Option<&'a Self> {
        if data.is_null() {
            return None;
        }
        // SAFETY: the caller guarantees this is the pointer we registered, pointing at a live `RendererSink`.
        Some(unsafe { &*(data.cast::<Self>()) })
    }

    /// Dispatch one event, swallowing a panic so it cannot unwind into C.
    fn dispatch(&self, event: RendererDiscovererEvent) {
        let handler = Arc::clone(&self.handler);
        if catch_unwind(AssertUnwindSafe(move || handler(event))).is_err() {
            tracing::error!(
                target: "screenbox_vlc::handle",
                "panic in libvlc renderer discoverer handler; event dropped"
            );
        }
    }
}

/// State kept alive for a 3.x renderer discoverer.
struct V3DiscovererState {
    /// The discoverer's event manager, owned by the discoverer.
    manager: *mut LibvlcEventManager,
    /// The userdata every callback receives.
    sink: NonNull<RendererSink>,
    /// Events attached successfully, detached in `Drop`.
    attached: Vec<(c_int, &'static str)>,
}

/// State kept alive for a 4.x renderer discoverer.
struct V4DiscovererState {
    /// The callback struct libvlc reads for as long as the discoverer lives.
    cbs: RendererDiscovererCbsV4,
    /// The userdata every callback receives.
    sink: RendererSink,
}

/// A renderer discoverer (`libvlc_renderer_discoverer_t`).
///
/// 3.x wires its callbacks through the discoverer's event manager; 4.x passes a callback struct to
/// `libvlc_renderer_discoverer_new`. Both are released in `Drop` (`_release` on 3.x, `_destroy` on 4.x). The
/// handler runs on libvlc's discovery thread and must not call back into libvlc's player.
pub struct RendererDiscoverer {
    lib: &'static Libvlc,
    raw: NonNull<LibvlcRendererDiscoverer>,
    /// Keeps the instance alive for as long as the discoverer exists.
    _instance: Arc<Instance>,
    /// 3.x event state; `None` on 4.x.
    v3: Option<V3DiscovererState>,
    /// 4.x callback state; `None` on 3.x.
    v4: Option<Box<V4DiscovererState>>,
}

// SAFETY: libvlc renderer discoverers are reference-counted and internally locked; every wrapper owns one reference
// released once in `Drop`.
unsafe impl Send for RendererDiscoverer {}
// SAFETY: see the `Send` impl above.
unsafe impl Sync for RendererDiscoverer {}

impl std::fmt::Debug for RendererDiscoverer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RendererDiscoverer")
            .field("backend", &self.lib.backend())
            .finish_non_exhaustive()
    }
}

impl RendererDiscoverer {
    /// Creates a discoverer for the named service (`libvlc_renderer_discoverer_new`).
    ///
    /// Returns `None` when the name contains a NUL, libvlc refuses the service, or the 3.x event handlers cannot
    /// be attached. Use [`renderer_discoverer_descriptions`] to get valid names for this runtime.
    #[must_use]
    pub fn new(instance: &Arc<Instance>, name: &str, handler: RendererDiscovererHandler) -> Option<Self> {
        let Ok(c_name) = CString::new(name) else {
            return None;
        };
        let lib = instance.lib;

        match lib.backend() {
            Backend::Vlc3 => {
                let api = lib.v3().expect("v3 table");
                // SAFETY: the instance is alive and `c_name` is a valid NUL-terminated string for the call.
                let raw = unsafe { (api.libvlc_renderer_discoverer_new)(instance.as_ptr(), c_name.as_ptr()) };
                let raw = NonNull::new(raw)?;
                // SAFETY: the discoverer is alive; the event manager is owned by it.
                let manager = unsafe { (api.libvlc_renderer_discoverer_event_manager)(raw.as_ptr()) };
                if manager.is_null() {
                    // SAFETY: `raw` was just created and is not exposed; release it on this failure path.
                    unsafe { (api.libvlc_renderer_discoverer_release)(raw.as_ptr()) };
                    return None;
                }

                let sink = NonNull::new(Box::into_raw(Box::new(RendererSink { lib, handler })))
                    .expect("box pointer is non-null");
                let mut attached = Vec::with_capacity(2);
                let events = [
                    (
                        event::RENDERER_DISCOVERER_ITEM_ADDED,
                        "RendererDiscovererItemAdded",
                    ),
                    (
                        event::RENDERER_DISCOVERER_ITEM_DELETED,
                        "RendererDiscovererItemDeleted",
                    ),
                ];
                for (kind, event_name) in events {
                    // SAFETY: `manager` belongs to the discoverer, the callback has libvlc's signature, and the
                    // sink stays alive until every attachment is detached in `Drop`.
                    let rc = unsafe {
                        (api.libvlc_event_attach)(
                            manager,
                            kind,
                            Some(on_v3_renderer_event),
                            sink.as_ptr().cast(),
                        )
                    };
                    if rc != 0 {
                        for (previous, _) in &attached {
                            // SAFETY: this pair was attached above and is detached for the first time.
                            unsafe {
                                (api.libvlc_event_detach)(
                                    manager,
                                    *previous,
                                    Some(on_v3_renderer_event),
                                    sink.as_ptr().cast(),
                                );
                            }
                        }
                        // SAFETY: no callback can reach the sink any more; it came from `Box::into_raw`.
                        unsafe { drop(Box::from_raw(sink.as_ptr())) };
                        // SAFETY: `raw` has not been exposed; release it on this failure path.
                        unsafe { (api.libvlc_renderer_discoverer_release)(raw.as_ptr()) };
                        return None;
                    }
                    attached.push((kind, event_name));
                }

                Some(Self {
                    lib,
                    raw,
                    _instance: Arc::clone(instance),
                    v3: Some(V3DiscovererState {
                        manager,
                        sink,
                        attached,
                    }),
                    v4: None,
                })
            }
            Backend::Vlc4 => {
                let api = lib.v4().expect("v4 table");
                let boxed = Box::new(V4DiscovererState {
                    cbs: renderer_discoverer_cbs_v4(),
                    sink: RendererSink { lib, handler },
                });
                let cbs_ptr: *const RendererDiscovererCbsV4 = &boxed.cbs;
                let opaque = std::ptr::from_ref(&boxed.sink).cast_mut().cast::<c_void>();
                // SAFETY: the instance and `c_name` are valid for the call; `cbs_ptr` and `opaque` point into
                // `boxed`, whose heap address stays valid until `Drop` destroys the discoverer first.
                let raw = unsafe {
                    (api.libvlc_renderer_discoverer_new)(instance.as_ptr(), c_name.as_ptr(), cbs_ptr, opaque)
                };
                let raw = NonNull::new(raw)?;
                Some(Self {
                    lib,
                    raw,
                    _instance: Arc::clone(instance),
                    v3: None,
                    v4: Some(boxed),
                })
            }
        }
    }

    /// Starts discovery (`libvlc_renderer_discoverer_start`); `true` when libvlc accepted.
    #[must_use]
    pub fn start(&self) -> bool {
        // SAFETY: `raw` is a live discoverer owned by this wrapper.
        let rc = unsafe {
            match self.lib.backend() {
                Backend::Vlc3 => {
                    (self.lib.v3().expect("v3 table").libvlc_renderer_discoverer_start)(self.raw.as_ptr())
                }
                Backend::Vlc4 => {
                    (self.lib.v4().expect("v4 table").libvlc_renderer_discoverer_start)(self.raw.as_ptr())
                }
            }
        };
        rc == 0
    }

    /// Stops discovery (`libvlc_renderer_discoverer_stop`). Idempotent in practice; no events follow.
    pub fn stop(&self) {
        // SAFETY: `raw` is a live discoverer owned by this wrapper.
        unsafe {
            match self.lib.backend() {
                Backend::Vlc3 => {
                    (self.lib.v3().expect("v3 table").libvlc_renderer_discoverer_stop)(self.raw.as_ptr())
                }
                Backend::Vlc4 => {
                    (self.lib.v4().expect("v4 table").libvlc_renderer_discoverer_stop)(self.raw.as_ptr())
                }
            }
        }
    }
}

impl Drop for RendererDiscoverer {
    fn drop(&mut self) {
        match self.lib.backend() {
            Backend::Vlc3 => {
                if let Some(v3) = self.v3.take() {
                    let api = self.lib.v3().expect("v3 table");
                    for (kind, _) in v3.attached {
                        // SAFETY: this exact triple was attached in `new` and is detached once here.
                        unsafe {
                            (api.libvlc_event_detach)(
                                v3.manager,
                                kind,
                                Some(on_v3_renderer_event),
                                v3.sink.as_ptr().cast(),
                            );
                        }
                    }
                    // SAFETY: no listener can reach the sink now; it came from `Box::into_raw`.
                    unsafe { drop(Box::from_raw(v3.sink.as_ptr())) };
                }
                // SAFETY: `raw` came from `libvlc_renderer_discoverer_new` and has not been released.
                unsafe {
                    (self
                        .lib
                        .v3()
                        .expect("v3 table")
                        .libvlc_renderer_discoverer_release)(self.raw.as_ptr());
                }
            }
            Backend::Vlc4 => {
                // SAFETY: `raw` came from `libvlc_renderer_discoverer_new` and has not been destroyed. The
                // callback struct may be dropped after this call returns.
                unsafe {
                    (self
                        .lib
                        .v4()
                        .expect("v4 table")
                        .libvlc_renderer_discoverer_destroy)(self.raw.as_ptr());
                }
                drop(self.v4.take());
            }
        }
    }
}

/// One renderer discoverer service reported by the runtime (`libvlc_rd_description_t`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RendererDiscovererDescription {
    /// Service name to pass to [`RendererDiscoverer::new`].
    pub name: String,
    /// Human-readable service name.
    pub long_name: String,
}

/// Lists the renderer discoverer services this runtime ships (`libvlc_renderer_discoverer_list_get`).
///
/// VLC 3.0.24 on the reference machine ships none (no renderer discovery plugins), so this returns an empty
/// vector there; VLC 4 lists `upnp_renderer` and `avahi_renderer` entries.
#[must_use]
pub fn renderer_discoverer_descriptions(instance: &Instance) -> Vec<RendererDiscovererDescription> {
    let lib = instance.lib;
    let mut raw: *mut *mut LibvlcRdDescription = std::ptr::null_mut();
    // SAFETY: the instance is alive and `raw` is a valid out-parameter.
    let count = unsafe {
        match lib.backend() {
            Backend::Vlc3 => (lib.v3().expect("v3 table").libvlc_renderer_discoverer_list_get)(
                instance.as_ptr(),
                &raw mut raw,
            ),
            Backend::Vlc4 => (lib.v4().expect("v4 table").libvlc_renderer_discoverer_list_get)(
                instance.as_ptr(),
                &raw mut raw,
            ),
        }
    };
    if raw.is_null() {
        return Vec::new();
    }

    let mut descriptions = Vec::with_capacity(count);
    for index in 0..count {
        // SAFETY: `raw` is an array of `count` pointers allocated by libvlc's list_get.
        let entry = unsafe { *raw.add(index) };
        // SAFETY: each entry is NULL or valid for the lifetime of the array.
        let Some(entry) = (unsafe { entry.as_ref() }) else {
            continue;
        };
        // SAFETY: the description strings are valid while the array is alive; NULL is handled by c_string_opt.
        let name = unsafe { c_string_opt(entry.psz_name) }.unwrap_or_default();
        // SAFETY: as above.
        let long_name = unsafe { c_string_opt(entry.psz_longname) }.unwrap_or_default();
        descriptions.push(RendererDiscovererDescription { name, long_name });
    }

    // SAFETY: `raw` came from the matching list_get and is released exactly once with its count.
    unsafe {
        match lib.backend() {
            Backend::Vlc3 => {
                (lib.v3()
                    .expect("v3 table")
                    .libvlc_renderer_discoverer_list_release)(raw, count);
            }
            Backend::Vlc4 => {
                (lib.v4()
                    .expect("v4 table")
                    .libvlc_renderer_discoverer_list_release)(raw, count);
            }
        }
    }
    descriptions
}

/// The 4.x renderer discoverer callbacks: both `ItemAdded` and `ItemRemoved` must be non-NULL (VLC's own
/// `on_item_added` is mandatory, `on_item_removed` optional).
fn renderer_discoverer_cbs_v4() -> RendererDiscovererCbsV4 {
    RendererDiscovererCbsV4 {
        version: 0,
        on_item_added: Some(on_v4_renderer_item_added),
        on_item_removed: Some(on_v4_renderer_item_removed),
    }
}

/// 4.x `on_item_added`: takes an owned reference and forwards it.
///
/// # Safety
///
/// When `item` is non-NULL, `opaque` must be the `RendererSink` registered for a live discoverer, and `item` must
/// be a live `libvlc_renderer_item_t` for the duration of the call.
unsafe extern "C" fn on_v4_renderer_item_added(opaque: *mut c_void, item: *mut LibvlcRendererItem) {
    if item.is_null() {
        return;
    }
    // SAFETY: guaranteed by the caller when the item is non-NULL.
    let Some(sink) = (unsafe { RendererSink::from_opaque(opaque) }) else {
        return;
    };
    // SAFETY: `item` is non-NULL and live for the call per the contract above.
    let Some(item) = (unsafe { RendererItem::from_callback(sink.lib, item) }) else {
        return;
    };
    sink.dispatch(RendererDiscovererEvent::ItemAdded(item));
}

/// 4.x `on_item_removed`: takes an owned reference and forwards it.
///
/// # Safety
///
/// Same as [`on_v4_renderer_item_added`].
unsafe extern "C" fn on_v4_renderer_item_removed(opaque: *mut c_void, item: *mut LibvlcRendererItem) {
    if item.is_null() {
        return;
    }
    // SAFETY: guaranteed by the caller when the item is non-NULL.
    let Some(sink) = (unsafe { RendererSink::from_opaque(opaque) }) else {
        return;
    };
    // SAFETY: `item` is non-NULL and live for the call per the contract above.
    let Some(item) = (unsafe { RendererItem::from_callback(sink.lib, item) }) else {
        return;
    };
    sink.dispatch(RendererDiscovererEvent::ItemRemoved(item));
}

/// 3.x renderer discoverer event callback: maps `ItemAdded`/`ItemDeleted` to the shared event.
///
/// # Safety
///
/// `event` must be NULL or a valid `libvlc_event_t`; when its type is a renderer event, `data` must be the
/// `RendererSink` registered for a live discoverer.
unsafe extern "C" fn on_v3_renderer_event(event: *const LibvlcEvent, data: *mut c_void) {
    // SAFETY: guaranteed by the caller; NULL is tolerated for robustness.
    let Some(event) = (unsafe { event.as_ref() }) else {
        return;
    };
    // SAFETY: `type_` selects which union member is valid; only the two renderer members are read.
    let (added, raw_item) = unsafe {
        match event.type_ {
            event::RENDERER_DISCOVERER_ITEM_ADDED => (true, event.u.renderer_discoverer_item_added.item),
            event::RENDERER_DISCOVERER_ITEM_DELETED => (false, event.u.renderer_discoverer_item_deleted.item),
            _ => return,
        }
    };
    if raw_item.is_null() {
        return;
    }
    // SAFETY: guaranteed by the caller for a renderer event.
    let Some(sink) = (unsafe { RendererSink::from_opaque(data) }) else {
        return;
    };
    // SAFETY: `raw_item` is non-NULL and live for the callback's duration.
    let Some(item) = (unsafe { RendererItem::from_callback(sink.lib, raw_item) }) else {
        return;
    };
    sink.dispatch(if added {
        RendererDiscovererEvent::ItemAdded(item)
    } else {
        RendererDiscovererEvent::ItemRemoved(item)
    });
}

/// Convert a raw libvlc time into microseconds, preserving any negative "unknown" sentinel.
const fn to_micros_or_sentinel(unit: TimeUnit, raw: i64) -> i64 {
    if raw < 0 { raw } else { unit.to_micros(raw) }
}

/// Parse a `"WxH"` geometry string.
fn parse_pixel_geometry(geometry: &str) -> Option<(u32, u32)> {
    let (width, height) = geometry.split_once('x')?;
    Some((width.trim().parse().ok()?, height.trim().parse().ok()?))
}

/// Every event a 3.x player subscribes to, with its name for diagnostics.
///
/// This is the full list upstream `VlcMediaPlayer.cs` handles plus the events the state machine needs to observe
/// (`Vout`, `SnapshotTaken`, `MediaChanged`). Attaching all of them is cheap: libvlc stores one listener record per
/// entry.
static V3_EVENTS: &[(c_int, &str)] = &[
    (event::MEDIA_PLAYER_MEDIA_CHANGED, "MediaPlayerMediaChanged"),
    (event::MEDIA_PLAYER_OPENING, "MediaPlayerOpening"),
    (event::MEDIA_PLAYER_BUFFERING, "MediaPlayerBuffering"),
    (event::MEDIA_PLAYER_PLAYING, "MediaPlayerPlaying"),
    (event::MEDIA_PLAYER_PAUSED, "MediaPlayerPaused"),
    (event::MEDIA_PLAYER_STOPPED, "MediaPlayerStopped"),
    (event::MEDIA_PLAYER_END_REACHED, "MediaPlayerEndReached"),
    (
        event::MEDIA_PLAYER_ENCOUNTERED_ERROR,
        "MediaPlayerEncounteredError",
    ),
    (event::MEDIA_PLAYER_TIME_CHANGED, "MediaPlayerTimeChanged"),
    (event::MEDIA_PLAYER_POSITION_CHANGED, "MediaPlayerPositionChanged"),
    (event::MEDIA_PLAYER_SEEKABLE_CHANGED, "MediaPlayerSeekableChanged"),
    (event::MEDIA_PLAYER_PAUSABLE_CHANGED, "MediaPlayerPausableChanged"),
    (event::MEDIA_PLAYER_TITLE_CHANGED, "MediaPlayerTitleChanged"),
    (event::MEDIA_PLAYER_SNAPSHOT_TAKEN, "MediaPlayerSnapshotTaken"),
    (event::MEDIA_PLAYER_LENGTH_CHANGED, "MediaPlayerLengthChanged"),
    (event::MEDIA_PLAYER_VOUT, "MediaPlayerVout"),
    (event::MEDIA_PLAYER_ES_ADDED, "MediaPlayerESAdded"),
    (event::MEDIA_PLAYER_ES_DELETED, "MediaPlayerESDeleted"),
    (event::MEDIA_PLAYER_ES_SELECTED, "MediaPlayerESSelected"),
    (event::MEDIA_PLAYER_MUTED, "MediaPlayerMuted"),
    (event::MEDIA_PLAYER_UNMUTED, "MediaPlayerUnmuted"),
    (event::MEDIA_PLAYER_AUDIO_VOLUME, "MediaPlayerAudioVolume"),
    (event::MEDIA_PLAYER_AUDIO_DEVICE, "MediaPlayerAudioDevice"),
    (event::MEDIA_PLAYER_CHAPTER_CHANGED, "MediaPlayerChapterChanged"),
];

/// 3.x event callback. Dispatches on the event type and copies the payload out of the union.
///
/// # Safety
///
/// `event` must point at a `libvlc_event_t` libvlc just produced, and `data` must be the `EventSink` registered for
/// the emitting player, which must still be alive.
unsafe extern "C" fn on_v3_event(event: *const LibvlcEvent, data: *mut c_void) {
    // SAFETY: the caller guarantees both pointers; reading them is the whole contract of `libvlc_callback_t`.
    let Some(sink) = (unsafe { EventSink::from_opaque(data) }) else {
        return;
    };
    let Some(event) = (unsafe { event.as_ref() }) else {
        return;
    };

    // SAFETY: `type_` selects which union member is valid; each arm reads only that member.
    let mapped = unsafe {
        match event.type_ {
            event::MEDIA_PLAYER_OPENING => PlayerEvent::Opening,
            event::MEDIA_PLAYER_PLAYING => PlayerEvent::Playing,
            event::MEDIA_PLAYER_PAUSED => PlayerEvent::Paused,
            event::MEDIA_PLAYER_STOPPED => PlayerEvent::Stopped,
            event::MEDIA_PLAYER_END_REACHED => PlayerEvent::EndReached,
            event::MEDIA_PLAYER_ENCOUNTERED_ERROR => PlayerEvent::EncounteredError,
            event::MEDIA_PLAYER_BUFFERING => {
                // 3.x reports a percentage (0–100), 4.x a fraction (0–1); the port exposes 0.0–1.0 everywhere.
                PlayerEvent::Buffering(event.u.media_player_buffering.new_cache / 100.0)
            }
            event::MEDIA_PLAYER_TIME_CHANGED => {
                let time_ms = event.u.media_player_time_changed.new_time;
                PlayerEvent::TimeChanged {
                    time_us: to_micros_or_sentinel(TimeUnit::Milliseconds, time_ms),
                }
            }
            event::MEDIA_PLAYER_POSITION_CHANGED => PlayerEvent::PositionChanged {
                position: f64::from(event.u.media_player_position_changed.new_position),
            },
            event::MEDIA_PLAYER_LENGTH_CHANGED => PlayerEvent::LengthChanged {
                length_us: to_micros_or_sentinel(
                    TimeUnit::Milliseconds,
                    event.u.media_player_length_changed.new_time,
                ),
            },
            event::MEDIA_PLAYER_SEEKABLE_CHANGED => {
                PlayerEvent::SeekableChanged(event.u.media_player_seekable_changed.new_value != 0)
            }
            event::MEDIA_PLAYER_PAUSABLE_CHANGED => {
                PlayerEvent::PausableChanged(event.u.media_player_pausable_changed.new_value != 0)
            }
            event::MEDIA_PLAYER_VOUT => {
                PlayerEvent::Vout(u32::try_from(event.u.media_player_vout.new_value).unwrap_or(0))
            }
            event::MEDIA_PLAYER_AUDIO_VOLUME => {
                PlayerEvent::VolumeChanged(event.u.media_player_audio_volume.volume)
            }
            event::MEDIA_PLAYER_MUTED => PlayerEvent::MutedChanged(true),
            event::MEDIA_PLAYER_UNMUTED => PlayerEvent::MutedChanged(false),
            event::MEDIA_PLAYER_AUDIO_DEVICE => {
                PlayerEvent::AudioDeviceChanged(c_string_opt(event.u.media_player_audio_device.device))
            }
            event::MEDIA_PLAYER_CHAPTER_CHANGED => {
                PlayerEvent::ChapterChanged(event.u.media_player_chapter_changed.new_index)
            }
            event::MEDIA_PLAYER_TITLE_CHANGED => {
                PlayerEvent::TitleChanged(event.u.media_player_title_changed.new_index)
            }
            event::MEDIA_PLAYER_MEDIA_CHANGED => PlayerEvent::MediaChanged,
            event::MEDIA_PLAYER_ES_ADDED => PlayerEvent::EsAdded {
                kind: event.u.media_player_es_changed.i_type,
                id: event.u.media_player_es_changed.i_id.to_string(),
            },
            event::MEDIA_PLAYER_ES_DELETED => PlayerEvent::EsDeleted {
                kind: event.u.media_player_es_changed.i_type,
                id: event.u.media_player_es_changed.i_id.to_string(),
            },
            event::MEDIA_PLAYER_ES_SELECTED => PlayerEvent::EsSelected {
                kind: event.u.media_player_es_changed.i_type,
                id: event.u.media_player_es_changed.i_id.to_string(),
            },
            event::MEDIA_PLAYER_SNAPSHOT_TAKEN => PlayerEvent::SnapshotTaken(PathBuf::from(
                c_string_opt(event.u.media_player_snapshot_taken.psz_filename).unwrap_or_default(),
            )),
            // Everything else is attached for completeness but has no consumer yet.
            _ => return,
        }
    };

    sink.dispatch(mapped);
}

/// A track id as 3.x's `set_track`/`set_spu` take it: a number, or `-1` for "off".
///
/// 4.x ids are opaque strings (`"spu/4"`), so the shared event carries text; 3.x's are numeric and only ever
/// travel as text here. Anything unparseable means "off", which is what a stale id should do.
fn parse_v3_track_id(track_id: &str) -> i32 {
    track_id.parse().unwrap_or(-1)
}

/// Copy a `const char *` into an owned `String`, treating NULL as absent.
///
/// # Safety
///
/// `ptr` must be NULL or a valid NUL-terminated string that stays alive for the duration of the call.
pub(crate) unsafe fn c_string_opt(ptr: *const c_char) -> Option<String> {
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

/// The 4.x callback table, with every callback the port consumes filled in.
fn v4_callbacks() -> MediaPlayerCbsV4 {
    MediaPlayerCbsV4 {
        on_media_changed: Some(on_v4_media_changed),
        on_media_stopping: Some(on_v4_media_stopping),
        on_state_changed: Some(on_v4_state_changed),
        on_buffering_changed: Some(on_v4_buffering_changed),
        on_rate_changed: Some(on_v4_rate_changed),
        on_position_changed: Some(on_v4_position_changed),
        on_length_changed: Some(on_v4_length_changed),
        on_screenshot_taken: Some(on_v4_screenshot_taken),
        on_media_parsed: Some(on_v4_media_parsed),
        on_media_meta_changed: Some(on_v4_media_meta_changed),
        on_media_subitems_changed: Some(on_v4_media_subitems_changed),
        on_vout_changed: Some(on_v4_vout_changed),
        on_audio_volume_changed: Some(on_v4_audio_volume_changed),
        on_audio_mute_changed: Some(on_v4_audio_mute_changed),
        on_audio_device_changed: Some(on_v4_audio_device_changed),
        on_capabilities_changed: Some(on_v4_capabilities_changed),
        on_track_list_changed: Some(on_v4_track_list_changed),
        on_track_selection_changed: Some(on_v4_track_selection_changed),
        on_chapter_selection_changed: Some(on_v4_chapter_selection_changed),
        ..MediaPlayerCbsV4::empty()
    }
}

/// 4.x `on_state_changed`: maps the 4.x state enum onto the shared events.
///
/// # Safety
///
/// `opaque` must be the `EventSink` registered for the player, which must still be alive.
unsafe extern "C" fn on_v4_state_changed(opaque: *mut c_void, state: c_int) {
    // SAFETY: guaranteed by the caller.
    let Some(sink) = (unsafe { EventSink::from_opaque(opaque) }) else {
        return;
    };
    use crate::abi::types::state as s;
    let event = match state {
        s::V4_OPENING => PlayerEvent::Opening,
        s::V4_PLAYING => PlayerEvent::Playing,
        s::V4_PAUSED => PlayerEvent::Paused,
        s::V4_STOPPED | s::V4_STOPPING => PlayerEvent::Stopped,
        s::V4_ERROR => PlayerEvent::EncounteredError,
        _ => return,
    };
    sink.dispatch(event);
}

/// 4.x `on_media_stopping`: the only place 4.x reports a natural end of stream.
///
/// # Safety
///
/// `opaque` must be the `EventSink` registered for the player, which must still be alive.
unsafe extern "C" fn on_v4_media_stopping(opaque: *mut c_void, _media: *mut LibvlcMedia, reason: c_int) {
    // SAFETY: guaranteed by the caller.
    let Some(sink) = (unsafe { EventSink::from_opaque(opaque) }) else {
        return;
    };
    match reason {
        // `libvlc_stopping_reason_eos`
        1 => sink.dispatch(PlayerEvent::EndReached),
        // `libvlc_stopping_reason_error`
        0 => sink.dispatch(PlayerEvent::EncounteredError),
        // `libvlc_stopping_reason_user` — the caller asked for the stop; the state callback reports it.
        _ => {}
    }
}

/// 4.x `on_media_changed`.
///
/// # Safety
///
/// `opaque` must be the `EventSink` registered for the player, which must still be alive.
unsafe extern "C" fn on_v4_media_changed(opaque: *mut c_void, _media: *mut LibvlcMedia) {
    // SAFETY: guaranteed by the caller.
    if let Some(sink) = unsafe { EventSink::from_opaque(opaque) } {
        sink.dispatch(PlayerEvent::MediaChanged);
    }
}

/// 4.x `on_buffering_changed`.
///
/// # Safety
///
/// `opaque` must be the `EventSink` registered for the player, which must still be alive.
unsafe extern "C" fn on_v4_buffering_changed(opaque: *mut c_void, value: f32) {
    // SAFETY: guaranteed by the caller.
    if let Some(sink) = unsafe { EventSink::from_opaque(opaque) } {
        sink.dispatch(PlayerEvent::Buffering(value));
    }
}

/// 4.x `on_rate_changed`.
///
/// # Safety
///
/// `opaque` must be the `EventSink` registered for the player, which must still be alive.
unsafe extern "C" fn on_v4_rate_changed(opaque: *mut c_void, rate: f32) {
    // SAFETY: guaranteed by the caller.
    if let Some(sink) = unsafe { EventSink::from_opaque(opaque) } {
        sink.dispatch(PlayerEvent::RateChanged(rate));
    }
}

/// 4.x `on_position_changed`; the time argument is in **microseconds**.
///
/// # Safety
///
/// `opaque` must be the `EventSink` registered for the player, which must still be alive.
unsafe extern "C" fn on_v4_position_changed(opaque: *mut c_void, time_us: i64, position: f64) {
    // SAFETY: guaranteed by the caller.
    if let Some(sink) = unsafe { EventSink::from_opaque(opaque) } {
        // 4.x folds both values into one callback; re-emit them as the two events 3.x produces so consumers see one
        // shape regardless of backend.
        sink.dispatch(PlayerEvent::TimeChanged { time_us });
        sink.dispatch(PlayerEvent::PositionChanged { position });
    }
}

/// 4.x `on_length_changed`; the length argument is in **microseconds**.
///
/// # Safety
///
/// `opaque` must be the `EventSink` registered for the player, which must still be alive.
unsafe extern "C" fn on_v4_length_changed(opaque: *mut c_void, length_us: i64) {
    // SAFETY: guaranteed by the caller.
    if let Some(sink) = unsafe { EventSink::from_opaque(opaque) } {
        sink.dispatch(PlayerEvent::LengthChanged { length_us });
    }
}

/// 4.x `on_screenshot_taken`.
///
/// # Safety
///
/// `opaque` must be the `EventSink` registered for the player, which must still be alive.
unsafe extern "C" fn on_v4_screenshot_taken(opaque: *mut c_void, path: *const c_char) {
    // SAFETY: guaranteed by the caller; libvlc passes a valid string for the duration of the call.
    let Some(sink) = (unsafe { EventSink::from_opaque(opaque) }) else {
        return;
    };
    // SAFETY: as above.
    let path = unsafe { c_string_opt(path) }.unwrap_or_default();
    sink.dispatch(PlayerEvent::SnapshotTaken(PathBuf::from(path)));
}

/// 4.x `on_media_parsed`.
///
/// # Safety
///
/// `opaque` must be the `EventSink` registered for the player, which must still be alive.
unsafe extern "C" fn on_v4_media_parsed(opaque: *mut c_void, _media: *mut LibvlcMedia) {
    // SAFETY: guaranteed by the caller.
    if let Some(sink) = unsafe { EventSink::from_opaque(opaque) } {
        sink.dispatch(PlayerEvent::MediaParsed);
    }
}

/// 4.x `on_media_meta_changed`.
///
/// # Safety
///
/// `opaque` must be the `EventSink` registered for the player, which must still be alive.
unsafe extern "C" fn on_v4_media_meta_changed(opaque: *mut c_void, _media: *mut LibvlcMedia) {
    // SAFETY: guaranteed by the caller.
    if let Some(sink) = unsafe { EventSink::from_opaque(opaque) } {
        sink.dispatch(PlayerEvent::MediaMetaChanged);
    }
}

/// 4.x `on_media_subitems_changed`.
///
/// # Safety
///
/// `opaque` must be the `EventSink` registered for the player, which must still be alive.
unsafe extern "C" fn on_v4_media_subitems_changed(opaque: *mut c_void, _media: *mut LibvlcMedia) {
    // SAFETY: guaranteed by the caller.
    if let Some(sink) = unsafe { EventSink::from_opaque(opaque) } {
        sink.dispatch(PlayerEvent::SubItemsChanged);
    }
}

/// 4.x `on_vout_changed`.
///
/// # Safety
///
/// `opaque` must be the `EventSink` registered for the player, which must still be alive.
unsafe extern "C" fn on_v4_vout_changed(opaque: *mut c_void, count: c_uint) {
    // SAFETY: guaranteed by the caller.
    if let Some(sink) = unsafe { EventSink::from_opaque(opaque) } {
        sink.dispatch(PlayerEvent::Vout(count));
    }
}

/// 4.x `on_audio_volume_changed`.
///
/// # Safety
///
/// `opaque` must be the `EventSink` registered for the player, which must still be alive.
unsafe extern "C" fn on_v4_audio_volume_changed(opaque: *mut c_void, volume: f32) {
    // SAFETY: guaranteed by the caller.
    if let Some(sink) = unsafe { EventSink::from_opaque(opaque) } {
        sink.dispatch(PlayerEvent::VolumeChanged(volume));
    }
}

/// 4.x `on_audio_mute_changed`.
///
/// # Safety
///
/// `opaque` must be the `EventSink` registered for the player, which must still be alive.
unsafe extern "C" fn on_v4_audio_mute_changed(opaque: *mut c_void, muted: bool) {
    // SAFETY: guaranteed by the caller.
    if let Some(sink) = unsafe { EventSink::from_opaque(opaque) } {
        sink.dispatch(PlayerEvent::MutedChanged(muted));
    }
}

/// 4.x `on_capabilities_changed`: where 4.x reports seek/pause/rate availability.
///
/// 3.x has dedicated `SeekableChanged`/`PausableChanged` events; 4.x folded them into one capability bitmask, so
/// the port re-emits both shapes from here to keep the shared event table identical across backends.
///
/// # Safety
///
/// `opaque` must be the `EventSink` registered for the player, which must still be alive.
unsafe extern "C" fn on_v4_capabilities_changed(opaque: *mut c_void, old_caps: c_int, new_caps: c_int) {
    // SAFETY: guaranteed by the caller.
    let Some(sink) = (unsafe { EventSink::from_opaque(opaque) }) else {
        return;
    };
    if old_caps == new_caps {
        return;
    }
    use crate::abi::types::capability as c;
    if (old_caps & c::SEEK) != (new_caps & c::SEEK) {
        sink.dispatch(PlayerEvent::SeekableChanged(new_caps & c::SEEK != 0));
    }
    if (old_caps & c::PAUSE) != (new_caps & c::PAUSE) {
        sink.dispatch(PlayerEvent::PausableChanged(new_caps & c::PAUSE != 0));
    }
}

/// 4.x `on_track_list_changed`: a track was added, removed or updated.
///
/// Upstream listens to 3.x's `ESAdded`/`ESDeleted`; this is the 4.x spelling of the same thing. The id is passed
/// through as text because 4.x ids are opaque (`"spu/4"`).
///
/// # Safety
///
/// `opaque` must be the `EventSink` registered for the player, which must still be alive, and `id` must be NULL or
/// a valid NUL-terminated string for the duration of the call.
unsafe extern "C" fn on_v4_track_list_changed(
    opaque: *mut c_void,
    action: c_int,
    kind: c_int,
    id: *const c_char,
) {
    // SAFETY: guaranteed by the caller.
    let Some(sink) = (unsafe { EventSink::from_opaque(opaque) }) else {
        return;
    };
    // SAFETY: as documented above.
    let Some(id) = (unsafe { c_string_opt(id) }) else {
        return;
    };
    use crate::abi::types::list_action;
    let event = match action {
        list_action::ADDED => PlayerEvent::EsAdded { kind, id },
        list_action::REMOVED => PlayerEvent::EsDeleted { kind, id },
        // `libvlc_list_action_updated`: the track description changed, not the set of tracks.
        _ => return,
    };
    sink.dispatch(event);
}

/// 4.x `on_track_selection_changed`: a track was selected or unselected.
///
/// # Safety
///
/// `opaque` must be the `EventSink` registered for the player, which must still be alive, and both id pointers must
/// be NULL or valid NUL-terminated strings for the duration of the call.
unsafe extern "C" fn on_v4_track_selection_changed(
    opaque: *mut c_void,
    kind: c_int,
    unselected_id: *const c_char,
    selected_id: *const c_char,
) {
    // SAFETY: guaranteed by the caller.
    let Some(sink) = (unsafe { EventSink::from_opaque(opaque) }) else {
        return;
    };
    // SAFETY: as documented above. A NULL selection means the type is now off, which is `"-1"` in the shared shape.
    let selected = unsafe { c_string_opt(selected_id) }.unwrap_or_else(|| "-1".to_owned());
    let _ = unsafe { c_string_opt(unselected_id) };
    sink.dispatch(PlayerEvent::EsSelected { kind, id: selected });
}

/// 4.x `on_chapter_selection_changed`: the 4.x spelling of 3.x's `ChapterChanged`.
///
/// # Safety
///
/// `opaque` must be the `EventSink` registered for the player, which must still be alive. The description pointers
/// are only valid inside the call and are not retained here.
unsafe extern "C" fn on_v4_chapter_selection_changed(
    opaque: *mut c_void,
    _title: *const crate::abi::types::TitleDescription,
    _title_idx: c_uint,
    _chapter: *const crate::abi::types::ChapterDescription,
    chapter_idx: c_uint,
) {
    // SAFETY: guaranteed by the caller.
    if let Some(sink) = unsafe { EventSink::from_opaque(opaque) } {
        sink.dispatch(PlayerEvent::ChapterChanged(
            i32::try_from(chapter_idx).unwrap_or(-1),
        ));
    }
}

/// 4.x `on_audio_device_changed`.
///
/// # Safety
///
/// `opaque` must be the `EventSink` registered for the player, which must still be alive.
unsafe extern "C" fn on_v4_audio_device_changed(opaque: *mut c_void, device: *const c_char) {
    // SAFETY: guaranteed by the caller; libvlc passes a valid string for the duration of the call.
    let Some(sink) = (unsafe { EventSink::from_opaque(opaque) }) else {
        return;
    };
    // SAFETY: as above.
    let device = unsafe { c_string_opt(device) };
    sink.dispatch(PlayerEvent::AudioDeviceChanged(device));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_v4_renderer_callback_table_fills_both_callbacks() {
        let cbs = renderer_discoverer_cbs_v4();
        assert_eq!(cbs.version, 0);
        assert!(cbs.on_item_added.is_some(), "on_item_added is mandatory in 4.x");
        assert!(cbs.on_item_removed.is_some());
    }

    #[test]
    fn v4_renderer_callbacks_ignore_null_items() {
        // A NULL item is ignored before the opaque pointer or libvlc is touched, so passing NULL for both is sound
        // even without a live discoverer.
        // SAFETY: the callback contract only requires `opaque` to reference a live sink when `item` is non-NULL.
        unsafe {
            on_v4_renderer_item_added(std::ptr::null_mut(), std::ptr::null_mut());
            on_v4_renderer_item_removed(std::ptr::null_mut(), std::ptr::null_mut());
        }
    }

    #[test]
    fn v3_renderer_callback_ignores_null_event_and_irrelevant_events() {
        // SAFETY: a NULL event pointer is tolerated; an event with another type returns before reading the union.
        let irrelevant = LibvlcEvent {
            type_: 0,
            p_obj: std::ptr::null_mut(),
            u: crate::abi::types::LibvlcEventUnion {
                media_player_buffering: crate::abi::types::MediaPlayerBuffering { new_cache: 0.0 },
            },
        };
        unsafe {
            on_v3_renderer_event(std::ptr::null(), std::ptr::null_mut());
            on_v3_renderer_event(&raw const irrelevant, std::ptr::null_mut());
        }
    }
}
