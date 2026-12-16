//! Settings and window enums.

use super::int_enum::csharp_enum;

csharp_enum! {
    /// How the player window resizes to fit the media (`Screenbox.Core.Enums.PlayerAutoResizeOption`).
    ///
    /// Persisted as an integer settings value (`PlayerSettingsContext.AutoResize`, default `Never` = 2 — a
    /// non-zero default, so `Default` being the first variant must not be mistaken for the settings default).
    pub enum PlayerAutoResizeOption {
        /// Resize whenever the media changes.
        Always = 0,
        /// Resize once when the player launches.
        OnLaunch = 1,
        /// Never resize automatically.
        Never = 2,
    }
}

csharp_enum! {
    /// How video is upscaled to the window (`Screenbox.Core.Enums.VideoUpscaleOption`).
    ///
    /// Persisted as an integer settings value (`PlayerSettingsContext.VideoUpscale`, default `Linear` = 0).
    pub enum VideoUpscaleOption {
        /// Bilinear filtering.
        Linear = 0,
        /// Nearest neighbour.
        Point = 1,
        /// Lanczos-style super resolution (libvlc vout filter).
        Super = 2,
    }
}

csharp_enum! {
    /// How much of the player chrome is visible (`Screenbox.Core.Enums.PlayerVisibilityState`).
    pub enum PlayerVisibilityState {
        /// Full player controls visible.
        Visible = 0,
        /// Only essential controls visible.
        Minimal = 1,
        /// No chrome.
        Hidden = 2,
    }
}

csharp_enum! {
    /// The window presentation mode (`Screenbox.Core.Enums.WindowViewMode`).
    pub enum WindowViewMode {
        /// Normal window.
        Default = 0,
        /// Compact overlay.
        Compact = 1,
        /// Full screen.
        FullScreen = 2,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_defaults_are_not_all_zero() {
        // `PlayerSettingsContext` defaults `AutoResize` to `Never` (2) and `VideoUpscale` to `Linear` (0).
        // `Default` on the Rust enum is the first variant (Always / Linear); the settings layer must pass its own
        // default explicitly, which is why this is pinned here.
        assert_eq!(PlayerAutoResizeOption::Never.as_i32(), 2);
        assert_eq!(PlayerAutoResizeOption::default(), PlayerAutoResizeOption::Always);
        assert_eq!(VideoUpscaleOption::default(), VideoUpscaleOption::Linear);
        assert_eq!(VideoUpscaleOption::COUNT, 3);
    }

    #[test]
    fn window_states_follow_the_declaration() {
        assert_eq!(PlayerVisibilityState::Hidden.as_i32(), 2);
        assert_eq!(WindowViewMode::FullScreen.as_i32(), 2);
        assert_eq!(WindowViewMode::default(), WindowViewMode::Default);
    }
}
