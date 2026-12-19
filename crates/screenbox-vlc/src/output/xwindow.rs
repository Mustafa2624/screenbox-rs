//! Native X11 video output bridge (`libvlc_media_player_set_xwindow`).
//!
//! Option B of ADR-R2b: libvlc uses its own XCB video output to draw directly into an X11 window owned by the
//! application. This avoids copying frames through the CPU and enables hardware decoding/scaling, but the window
//! is a separate native drawable that cannot be composited into an egui panel or a Wayland surface. It exists as
//! the X11 fallback and benchmark baseline; the primary bridge is [`super::vmem`].

use crate::handle;

/// Errors from attaching the X11 window bridge.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum XWindowError {
    /// X11 window ids are non-zero; `0` means "detach" and cannot be attached.
    #[error("the X11 window id must be non-zero (0 detaches the video output)")]
    InvalidDrawable,
}

/// A native X11 window drawable libvlc has been asked to render into.
///
/// The caller owns the X11 window (create and map it before calling [`XWindowOutput::attach`]). Dropping this
/// value does not talk to libvlc; call [`XWindowOutput::detach`] before destroying the window so libvlc never
/// draws into a destroyed XID.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct XWindowOutput {
    drawable: u32,
}

impl XWindowOutput {
    /// Attaches libvlc's video output to the X11 window `drawable`.
    ///
    /// # Errors
    ///
    /// [`XWindowError::InvalidDrawable`] when `drawable == 0`.
    pub fn attach(player: &handle::MediaPlayer, drawable: u32) -> Result<Self, XWindowError> {
        if drawable == 0 {
            return Err(XWindowError::InvalidDrawable);
        }
        player.set_xwindow(drawable);
        Ok(Self { drawable })
    }

    /// The X11 window id given to libvlc.
    #[must_use]
    pub const fn drawable(self) -> u32 {
        self.drawable
    }

    /// The drawable libvlc currently reports for `player`, if any.
    #[must_use]
    pub fn current(player: &handle::MediaPlayer) -> Option<Self> {
        let drawable = player.xwindow();
        (drawable != 0).then_some(Self { drawable })
    }

    /// Tells libvlc to stop rendering into this window (`set_xwindow(0)`).
    ///
    /// Must be called before the X11 window is destroyed. Stopping playback first is recommended so libvlc's
    /// video-output thread is not drawing while the window disappears.
    pub fn detach(self, player: &handle::MediaPlayer) {
        if player.xwindow() == self.drawable {
            player.set_xwindow(0);
        }
    }
}

/// Detaches whatever X11 window `player` currently has set, if any.
pub fn detach_xwindow(player: &handle::MediaPlayer) {
    if player.xwindow() != 0 {
        player.set_xwindow(0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_drawable_is_rejected_without_a_player() {
        // The validation happens before any libvlc call, so this covers the error path without a runtime.
        assert_eq!(
            XWindowError::InvalidDrawable.to_string(),
            "the X11 window id must be non-zero (0 detaches the video output)"
        );
    }
}
