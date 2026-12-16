//! WinRT enums that the port keeps because their values cross a boundary.
//!
//! None of these three are declared under `Screenbox.Core/Enums/` upstream — they come from WinUI/WinRT — but they
//! are stored in settings (`ElementTheme`, `MediaPlaybackAutoRepeatMode`), carried by messages
//! (`MediaPlaybackAutoRepeatMode`, `NavigationViewDisplayMode`) or both. The port cannot reference WinRT, so they
//! are redeclared here with their exact WinRT discriminants.
//!
//! All three are contiguous from zero and are persisted as integers by `SettingsContextBase.Set<TEnum>`, which is
//! why they use [`csharp_enum!`](super::int_enum::csharp_enum) like the app's own enums.

use super::int_enum::csharp_enum;

csharp_enum! {
    /// The requested application theme (`Windows.UI.Xaml.ElementTheme`).
    ///
    /// Persisted as an integer settings value under `General/Theme`; `Default` means "follow the system theme" and
    /// is also the first member, so [`Default`](std::default::Default) and the settings default agree here.
    pub enum ElementTheme {
        /// Follow the system theme.
        Default = 0,
        /// Force the light theme.
        Light = 1,
        /// Force the dark theme.
        Dark = 2,
    }
}

csharp_enum! {
    /// How the play queue repeats (`Windows.Media.MediaPlaybackAutoRepeatMode`).
    ///
    /// Persisted as an integer settings value under `Values/RepeatMode`, and carried by
    /// [`RepeatModeChangedMessage`](crate::messages::RepeatModeChangedMessage) and the play-queue context.
    pub enum MediaPlaybackAutoRepeatMode {
        /// Stop after the current item.
        None = 0,
        /// Repeat the current item.
        Track = 1,
        /// Repeat the whole queue.
        List = 2,
    }
}

csharp_enum! {
    /// How much of a `NavigationView` is expanded (`Windows.UI.Xaml.Controls.NavigationViewDisplayMode`).
    ///
    /// The player page asks the shell for its current mode with
    /// [`NavigationViewDisplayModeRequestMessage`](crate::messages::NavigationViewDisplayModeRequestMessage) and
    /// reacts to changes through `PropertyChangedMessage<NavigationViewDisplayMode>`.
    pub enum NavigationViewDisplayMode {
        /// Only the menu button is shown.
        Minimal = 0,
        /// Icons are shown without labels.
        Compact = 1,
        /// Icons and labels are shown.
        Expanded = 2,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn system_enums_keep_their_winrt_values() {
        // These values are written to `settings.json`; a reordering would silently change a user's theme.
        assert_eq!(ElementTheme::Default.as_i32(), 0);
        assert_eq!(ElementTheme::Light.as_i32(), 1);
        assert_eq!(ElementTheme::Dark.as_i32(), 2);
        assert_eq!(MediaPlaybackAutoRepeatMode::None.as_i32(), 0);
        assert_eq!(MediaPlaybackAutoRepeatMode::Track.as_i32(), 1);
        assert_eq!(MediaPlaybackAutoRepeatMode::List.as_i32(), 2);
        assert_eq!(NavigationViewDisplayMode::Minimal.as_i32(), 0);
        assert_eq!(NavigationViewDisplayMode::Compact.as_i32(), 1);
        assert_eq!(NavigationViewDisplayMode::Expanded.as_i32(), 2);
    }

    #[test]
    fn unknown_persisted_integers_are_rejected() {
        assert_eq!(ElementTheme::from_i32(3), None);
        assert_eq!(MediaPlaybackAutoRepeatMode::from_i32(3), None);
        assert_eq!(NavigationViewDisplayMode::from_i32(3), None);
    }
}
