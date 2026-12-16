//! .NET time primitives, ported exactly.
//!
//! Upstream stores every duration and timestamp with .NET semantics, and both cross a persisted or serialized
//! boundary:
//!
//! - [`TimeSpan`] is a signed count of **100 ns ticks** (`TimeSpan.Ticks`). The SQLite schema stores durations as
//!   `*_ticks` integers (`media_records.duration_ticks`, `playback_progress.position_ticks`,
//!   `playlists.last_updated`), so the tick count is the wire format, not an implementation detail.
//! - [`DateTimeOffset`] is an instant (UTC ticks since `0001-01-01T00:00:00Z`) plus a UTC offset. The schema stores
//!   `DateTimeOffset.UtcTicks` (`date_added`, `last_played`, `last_updated`), and legacy playlist JSON stores the
//!   ISO 8601 string that `System.Text.Json` writes.
//!
//! Both types serialize to the exact strings `System.Text.Json` produces (the `"c"` constant format for
//! `TimeSpan`, ISO 8601 with the original offset for `DateTimeOffset`), so a playlist file written by the Windows
//! app imports unchanged and one written here can be read by it. Parsing is deliberately more lenient than
//! serialization: legacy files come from several app versions.
//!
//! Time zones are not modelled. [`DateTimeOffset::now`] returns UTC, and the offset field exists to preserve a
//! value that was read from somewhere else, not to compute local time. Local-time formatting is a UI concern.

mod date_time;
mod span;

pub use date_time::{DateTimeOffset, MAX_UTC_TICKS, MIN_OFFSET_MINUTES, UNIX_EPOCH_TICKS};
pub use span::{
    TICKS_PER_DAY, TICKS_PER_HOUR, TICKS_PER_MICROSECOND, TICKS_PER_MILLISECOND, TICKS_PER_MINUTE,
    TICKS_PER_SECOND, TimeSpan,
};
