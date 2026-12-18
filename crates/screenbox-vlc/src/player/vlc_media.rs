//! Media-level helpers: track enumeration, parsing, and sub-item expansion.
//!
//! Everything here works on a [`Media`] handle and returns plain, `Send` data, so the item and the track lists never
//! hold a libvlc object beyond the call that produced it.
//!
//! # Parsing, and why it polls
//!
//! Upstream waits on `Media.ParsedChanged`, an event 3.x exposes through the media event manager. The port does not
//! subscribe to it: 4.x removed the media event manager in favour of the `libvlc_parser` API, which the symbol tables
//! here do not declare, and one code path for both backends is worth more than the few microseconds a poll costs.
//! [`wait_for_parsed`] therefore polls [`Media::check_parsed`] every [`POLL_INTERVAL`] until the deadline or the
//! cancellation token, which is the state upstream's event-driven wait ends in.

use std::fmt::Write as _;
use std::thread;
use std::time::{Duration, Instant};

use screenbox_core::helpers::CancellationToken;
use screenbox_core::time::TimeSpan;

use crate::handle::{Media, VlcTrackInfo};

/// How long a parse wait sleeps between polls of the media's parsed state.
pub const POLL_INTERVAL: Duration = Duration::from_millis(10);

/// The tracks of one `libvlc_track_type_t` kind (`0` audio, `1` video, `2` text).
///
/// Returns an empty vector when the media is not parsed yet, which is what upstream's empty `Media.Tracks` array
/// looks like.
#[must_use]
pub fn tracks(media: &Media, kind: i32) -> Vec<VlcTrackInfo> {
    media
        .tracks()
        .into_iter()
        .filter(|track| track.kind == kind)
        .collect()
}

/// Starts an asynchronous parse with the network flag (`ParseAsync`'s `Parse(ParseNetwork, timeout)`).
///
/// Returns `true` when libvlc accepted the request. 4.x has no equivalent call in the declared tables (it parses
/// through `libvlc_parser`), so this returns `false` there and the caller falls back to waiting for playback to
/// parse the media.
pub fn parse(media: &Media, timeout: TimeSpan) -> bool {
    if media.check_parsed() {
        return true;
    }
    let timeout_ms = i32::try_from(timeout.as_millis()).unwrap_or(i32::MAX);
    media.parse_async(timeout_ms)
}

/// Waits until the media is parsed, the timeout expires, or `token` is cancelled (`WaitForParsed`).
///
/// Returns `true` when the media is parsed. A zero or negative timeout means "no timeout": every caller passes a
/// real timeout, and treating zero as "give up immediately" would make the helper useless.
#[must_use]
pub fn wait_for_parsed(media: &Media, timeout: TimeSpan, token: &CancellationToken) -> bool {
    if media.check_parsed() {
        return true;
    }

    let budget = timeout.to_duration().filter(|budget| !budget.is_zero());
    let started = Instant::now();
    loop {
        if media.check_parsed() {
            return true;
        }
        if token.is_cancelled() {
            return false;
        }
        if let Some(budget) = budget
            && started.elapsed() >= budget
        {
            return media.check_parsed();
        }
        thread::sleep(POLL_INTERVAL);
    }
}

/// Parses if needed and then waits, which is upstream's `ParseAsync` followed by its status re-check.
#[must_use]
pub fn parse_and_wait(media: &Media, timeout: TimeSpan, token: &CancellationToken) -> bool {
    if !media.check_parsed() {
        let _ = parse(media, timeout);
    }
    wait_for_parsed(media, timeout, token)
}

/// Builds a `file://` MRL for a local path.
///
/// Upstream builds `"winrt://" + FutureAccessList.Add(file)`; Linux has no access broker, so the path is turned into
/// a percent-encoded `file:` URI, which is what libvlc's file access expects. Everything outside the unreserved set
/// is escaped, so spaces, `#` and non-ASCII bytes survive.
#[must_use]
pub fn file_mrl(path: &str) -> String {
    let mut mrl = String::with_capacity(path.len() + 8);
    mrl.push_str("file://");
    for byte in path.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'/' | b'-' | b'_' | b'.' | b'~' | b':' => {
                mrl.push(char::from(byte));
            }
            _ => {
                // Writing into a `String` cannot fail.
                let _ = write!(mrl, "%{byte:02X}");
            }
        }
    }
    mrl
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plain_path_becomes_a_file_uri() {
        assert_eq!(
            file_mrl("/home/user/media/clip.mp4"),
            "file:///home/user/media/clip.mp4"
        );
    }

    #[test]
    fn spaces_and_reserved_characters_are_escaped() {
        assert_eq!(file_mrl("/tmp/a b#c.srt"), "file:///tmp/a%20b%23c.srt");
        assert_eq!(file_mrl("/tmp/ünïcode.srt"), "file:///tmp/%C3%BCn%C3%AFcode.srt");
    }

    #[test]
    fn the_poll_interval_is_short_enough_to_be_invisible() {
        assert!(POLL_INTERVAL <= Duration::from_millis(50));
    }
}
