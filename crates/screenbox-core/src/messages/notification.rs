//! The notification and on-screen-display messages.
//!
//! Both are plain broadcasts with several optional fields, so they are ported as builders with named setters
//! instead of a long constructor. Upstream uses object-initialiser syntax for the OSD flags
//! (`new PlayerOsdUpdateMessage(kind, value) { HasBadge = true, HasMessage = true }`) and fluent `SetDuration`
//! for both; the port keeps `with_badge()`/`with_message()`/`with_duration()` returning `self`.

use crate::enums::{NotificationKind, NotificationLevel, PlaybackCommandKind};
use crate::time::TimeSpan;

/// The action a [`NotificationMessage`] offers.
///
/// Upstream holds an `ICommand` (a `RelayCommand`, usually), which the UI binds to a button. The port cannot name a
/// WinUI command, and the action is always "run this closure", so it stores an opaque callback. It is boxed `Send +
/// Sync` because a notification may outlive the thread that raised it (the toast is dismissed on the UI thread).
#[derive(Clone)]
pub struct NotificationAction {
    /// Button label (`ActionContent`).
    pub content: String,
    /// What the button does (`ActionCommand.Execute`).
    pub command: std::sync::Arc<dyn Fn() + Send + Sync + 'static>,
}

impl std::fmt::Debug for NotificationAction {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NotificationAction")
            .field("content", &self.content)
            .finish_non_exhaustive()
    }
}

/// A payload for the application-wide notification system (`NotificationMessage`).
///
/// The message is mutated by the view model that receives it (upstream sets `Title`, `Message`, `ActionCommand`, … on
/// the message after construction), which is why the fields are `pub` and the constructor takes only the two required
/// values. `kind` selects the icon and the localized text template; `level` selects the colour and the lifetime.
#[derive(Debug, Clone)]
pub struct NotificationMessage {
    /// Severity (`Level`).
    pub level: NotificationLevel,
    /// What the notification is about (`Kind`, default [`NotificationKind::None`]).
    pub kind: NotificationKind,
    /// Title (`Title`).
    pub title: Option<String>,
    /// Body text (`Message`).
    pub message: Option<String>,
    /// A numeric value for a progress indicator (`NumericValue`).
    pub numeric_value: Option<f64>,
    /// Optional action button (`ActionContent` + `ActionCommand`).
    pub action: Option<NotificationAction>,
    /// Overrides the level's default display duration (`DurationOverride`).
    pub duration_override: Option<TimeSpan>,
}

impl NotificationMessage {
    /// Creates a notification with the two required values (`new NotificationMessage(level, kind)`).
    #[must_use]
    pub const fn new(level: NotificationLevel, kind: NotificationKind) -> Self {
        Self {
            level,
            kind,
            title: None,
            message: None,
            numeric_value: None,
            action: None,
            duration_override: None,
        }
    }

    /// Creates a notification with a body text, the common case
    /// (`new NotificationMessage(level, kind, message: text)`).
    #[must_use]
    pub fn with_text(level: NotificationLevel, kind: NotificationKind, message: impl Into<String>) -> Self {
        Self {
            message: Some(message.into()),
            ..Self::new(level, kind)
        }
    }

    /// Sets the title (`Title = …`).
    #[must_use]
    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    /// Sets the body text (`Message = …`).
    #[must_use]
    pub fn message(mut self, message: impl Into<String>) -> Self {
        self.message = Some(message.into());
        self
    }

    /// Sets the numeric value (`NumericValue = …`).
    #[must_use]
    pub const fn numeric_value(mut self, value: f64) -> Self {
        self.numeric_value = Some(value);
        self
    }

    /// Adds an action button (`ActionContent = …; ActionCommand = …`).
    #[must_use]
    pub fn action(mut self, content: impl Into<String>, command: impl Fn() + Send + Sync + 'static) -> Self {
        self.action = Some(NotificationAction {
            content: content.into(),
            command: std::sync::Arc::new(command),
        });
        self
    }

    /// Overrides the display duration (`SetDuration(duration)`).
    #[must_use]
    pub const fn with_duration(mut self, duration: TimeSpan) -> Self {
        self.duration_override = Some(duration);
        self
    }
}

/// The payload an OSD message carries (`PlayerOsdUpdateMessage.Value`, an `object?` upstream).
///
/// Upstream reads the value with `is`-pattern matching in `GetMessageText`/`GlyphConverter`, so the only thing that
/// matters is which of the three shapes it is: a pre-formatted string (position, subtitle label, aspect ratio), a
/// `double` (volume, rate, scale) or an `int` (volume). The port makes that explicit instead of carrying an
/// `Any`-boxed value the UI would have to downcast.
#[derive(Debug, Clone, PartialEq)]
pub enum OsdValue {
    /// No value (`null`); the OSD shows only the badge.
    None,
    /// A pre-formatted string.
    Text(String),
    /// A floating-point value (volume, playback rate, scale factor).
    Number(f64),
    /// An integer value (volume).
    Integer(i32),
}

impl OsdValue {
    /// The value as text, for a label: strings pass through, numbers use the shortest round-trip form.
    #[must_use]
    pub fn as_text(&self) -> String {
        match self {
            Self::None => String::new(),
            Self::Text(text) => text.clone(),
            Self::Number(number) => format!("{number}"),
            Self::Integer(integer) => integer.to_string(),
        }
    }
}

impl From<&str> for OsdValue {
    fn from(value: &str) -> Self {
        Self::Text(value.to_string())
    }
}

impl From<String> for OsdValue {
    fn from(value: String) -> Self {
        Self::Text(value)
    }
}

impl From<f64> for OsdValue {
    fn from(value: f64) -> Self {
        Self::Number(value)
    }
}

impl From<i32> for OsdValue {
    fn from(value: i32) -> Self {
        Self::Integer(value)
    }
}

/// An update for the player's on-screen display and badge (`PlayerOsdUpdateMessage`).
///
/// `duration` defaults to one second; `Timeout.InfiniteTimeSpan` (see [`TimeSpan::INFINITE`]) keeps the message up
/// until the next update, which is how the "held play/pause = 2× speed" hint stays visible.
#[derive(Debug, Clone, PartialEq)]
pub struct PlayerOsdUpdateMessage {
    /// The command being announced (`Kind`).
    pub kind: PlaybackCommandKind,
    /// The payload to display (`Value`).
    pub value: OsdValue,
    /// How long to show it (`Duration`, default 1 s).
    pub duration: TimeSpan,
    /// Whether to show the text message (`HasMessage`).
    pub has_message: bool,
    /// Whether to show the badge (`HasBadge`).
    pub has_badge: bool,
}

impl PlayerOsdUpdateMessage {
    /// Creates the message (`new PlayerOsdUpdateMessage(kind, value)`).
    #[must_use]
    pub fn new(kind: PlaybackCommandKind, value: impl Into<OsdValue>) -> Self {
        Self {
            kind,
            value: value.into(),
            duration: TimeSpan::from_secs(1),
            has_message: false,
            has_badge: false,
        }
    }

    /// Shows the badge (`ShowBadge()`).
    #[must_use]
    pub const fn with_badge(mut self) -> Self {
        self.has_badge = true;
        self
    }

    /// Shows the text message (`ShowMessage()`).
    #[must_use]
    pub const fn with_message(mut self) -> Self {
        self.has_message = true;
        self
    }

    /// Sets the display duration (`SetDuration(duration)`).
    #[must_use]
    pub const fn with_duration(mut self, duration: TimeSpan) -> Self {
        self.duration = duration;
        self
    }
}
