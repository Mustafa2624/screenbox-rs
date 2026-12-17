//! The relaunch prompt rule (`SettingsPageViewModel.CheckForRelaunch`).
//!
//! Four settings cannot be applied to a running process: the UI language (resources are loaded at startup), the
//! video upscaling mode (the libvlc vout filter is chosen when the player is created), advanced mode and the global
//! libvlc arguments (libvlc is created once with them). The settings page compares the values it saw when it opened
//! against the current ones and shows a relaunch banner.
//!
//! The rule is value-dependent, which is why it is code and not a flag on a key: turning advanced mode **on** asks
//! for a relaunch only when arguments are actually set, turning it **off** asks when arguments were set or were just
//! removed, and editing arguments asks only while advanced mode is on. Ported literally, including that asymmetry —
//! it is the upstream behaviour users see, and it is covered by the tests.
//!
//! The initial snapshot is captured once per process (`_initialValues ??= …` upstream), so opening the settings
//! page a second time does not reset the baseline: a change made in the first visit still prompts in the second.

/// The four settings the relaunch rule reads.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RelaunchSnapshot {
    /// `General/Language`.
    pub language: String,
    /// `Advanced/IsEnabled`.
    pub advanced_mode: bool,
    /// `Advanced/VideoUpscale`, as its persisted integer.
    pub video_upscale: i32,
    /// `Values/GlobalArguments`.
    pub global_arguments: String,
}

impl RelaunchSnapshot {
    /// Captures the values the prompt is measured against.
    #[must_use]
    pub fn capture(
        language: impl Into<String>,
        advanced_mode: bool,
        video_upscale: i32,
        global_arguments: impl Into<String>,
    ) -> Self {
        Self {
            language: language.into(),
            advanced_mode,
            video_upscale,
            global_arguments: global_arguments.into(),
        }
    }

    /// Whether the settings page should ask the user to relaunch, given the current values.
    ///
    /// ```rust
    /// use screenbox_core::settings::RelaunchSnapshot;
    ///
    /// let initial = RelaunchSnapshot::capture("", false, 0, "");
    /// let unchanged = initial.clone();
    /// assert!(!initial.relaunch_required(&unchanged));
    ///
    /// // Turning advanced mode on with no arguments is not enough to need a relaunch.
    /// let advanced_only = RelaunchSnapshot::capture("", true, 0, "");
    /// assert!(!initial.relaunch_required(&advanced_only));
    ///
    /// // A language change always does.
    /// let translated = RelaunchSnapshot::capture("fr-FR", false, 0, "");
    /// assert!(initial.relaunch_required(&translated));
    /// ```
    #[must_use]
    pub fn relaunch_required(&self, current: &Self) -> bool {
        let upscaling_changed = self.video_upscale != current.video_upscale;
        let language_changed = self.language != current.language;
        let arguments_changed = self.global_arguments != current.global_arguments;
        let mode_changed = self.advanced_mode != current.advanced_mode;
        let has_arguments = !current.global_arguments.is_empty();

        // Advanced mode on, with arguments set: libvlc needs them from the start.
        let when_on = mode_changed && current.advanced_mode && has_arguments;
        // Advanced mode off: anything that leaves a different argument set behind needs a restart.
        let when_off = mode_changed
            && !current.advanced_mode
            && ((!has_arguments && arguments_changed) || has_arguments);
        // Arguments edited while advanced mode is on.
        let when_on_and_changed = current.advanced_mode && arguments_changed;

        upscaling_changed || language_changed || when_on || when_off || when_on_and_changed
    }
}
