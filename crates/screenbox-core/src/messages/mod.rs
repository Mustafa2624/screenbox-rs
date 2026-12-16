//! Message types, ported 1:1 from `Screenbox.Core/Messages/` (33 files, 34 message types).
//!
//! The plan said "33 message types"; the source has 33 *files* and 34 message types, because
//! `QueuePlaybackStateChangedMessage.cs` declares both `QueuePlaybackStateChangedMessage` and
//! `QueuePlaybackStateRequestMessage` (plus the `QueuePlaybackState` record they share). That correction is recorded
//! in `context/architecture.md` and `context/batch-log.md`.
//!
//! # Payload inversion
//!
//! Several messages carry a view-model or platform handle that does not exist in the domain layer yet. Rather than
//! stub them, each is generic or replaced by the data its receiver actually reads:
//!
//! | Message | Upstream payload | Port payload |
//! |---|---|---|
//! | `PlayMediaMessage<M>` | `MediaViewModel` | `Arc<M>`, `M` bound in P5-B3 |
//! | `SetQueueMessage<S>` | `QueueSession` | `QueueSession<S>` (already in `models`) |
//! | `QueueCurrentItemChangedMessage<S>` | `MediaViewModel?` + `StorageFileQueryResult?` | `Option<Arc<S>>` + `Option<Arc<dyn NeighboringFilesQuery>>` |
//! | `QueueRequestMessage<S>` / `QueuePlaybackStateRequestMessage<M>` | `QueueSession` / `MediaViewModel?` | generic over the slot / media type |
//! | `DragDropMessage` | `DataPackageView` | file paths + optional link, built by the platform layer |
//! | `NotificationMessage` | `ICommand?` | `Arc<dyn Fn() + Send + Sync>` |
//! | `PlayerOsdUpdateMessage` | `object?` | [`OsdValue`] (none / text / number / integer) |
//! | `SuspendingMessage` | `Task` | [`SuspendingTask`] (boxed synchronous save) |
//! | `SettingChangedMessage<C, T>` | `TContext Context` | `ContextId` + `C` as the routing marker |
//! | `ChangeAspectRatioMessage` | `Windows.Foundation.Size` | [`Size`](crate::models::Size) |
//!
//! # Inventory
//!
//! | Kind | Messages |
//! |---|---|
//! | value-changed (`ValueChangedMessage<T>`) | `ChangeAspectRatioMessage`, `PlayMediaMessage`, `PlayerControlsVisibilityChangedMessage`, `RepeatModeChangedMessage`, `SetQueueMessage`, `TimeChangeOverrideMessage`, `QueueCurrentItemChangedMessage` |
//! | request (`RequestMessage<T>`) | `ChangePlaybackRateRequestMessage`, `ChangeTimeRequestMessage`, `ChangeVolumeRequestMessage`, `NavigationViewDisplayModeRequestMessage`, `QueueRequestMessage`, `QueuePlaybackStateRequestMessage` |
//! | async request (`AsyncRequestMessage<T>`) | `LoginDialogRequestMessage`, `QuestionDialogRequestMessage` |
//! | collection request (`CollectionRequestMessage<T>`) | `SuspendingMessage` |
//! | plain broadcast | `ClearQueueMessage`, `CloseNotificationMessage`, `CriticalErrorMessage`, `DragDropMessage`, `NotificationMessage`, `OverrideControlsHideDelayMessage`, `PlayerOsdUpdateMessage`, `QueueCanNavigateChangedMessage`, `QueuePlaybackStateChangedMessage`, `QueueSessionStartedMessage`, `RefreshFolderMessage`, `ResetPlaybackSessionMessage`, `SettingChangedMessage`, `TogglePlayerVisibilityMessage`, `TogglePlayPauseMessage`, `TrackNavigationMessage`, `UpdateMediaOptionsMessage`, `VisualizerChangedMessage` |
//!
//! `PropertyChangedMessage<T>` — the 19th plain broadcast upstream — lives in [`crate::messaging`] next to the bus,
//! because it is the message the context primitives emit rather than one application code sends by hand.

mod dialog;
mod notification;
mod plain;
mod request;
mod suspending;
mod value;

pub use dialog::{
    LoginDialogRequestMessage, LoginDialogResult, QuestionDialogRequestMessage, QuestionDialogResult,
};
pub use notification::{NotificationAction, NotificationMessage, OsdValue, PlayerOsdUpdateMessage};
pub use plain::{
    ClearQueueMessage, CloseNotificationMessage, CriticalErrorMessage, DragDropMessage,
    OverrideControlsHideDelayMessage, QueueCanNavigateChangedMessage, QueuePlaybackStateChangedMessage,
    QueueSessionStartedMessage, RefreshFolderMessage, ResetPlaybackSessionMessage, TogglePlayPauseMessage,
    TogglePlayerVisibilityMessage, TrackNavigationMessage, UpdateMediaOptionsMessage,
    VisualizerChangedMessage,
};
pub use request::{
    ChangePlaybackRateRequestMessage, ChangeTimeRequestMessage, ChangeVolumeRequestMessage,
    NavigationViewDisplayModeRequestMessage, QueuePlaybackState, QueuePlaybackStateRequestMessage,
    QueueRequestMessage,
};
pub use suspending::{SuspendingMessage, SuspendingTask};
pub use value::{
    ChangeAspectRatioMessage, PlayMediaMessage, PlayerControlsVisibilityChangedMessage,
    QueueCurrentItemChangedMessage, RepeatModeChangedMessage, SetQueueMessage, TimeChangeOverrideMessage,
};

use crate::state::ContextId;

/// Reports that one setting changed, scoped to the settings context that owns it
/// (`SettingChangedMessage<TContext, TValue>`).
///
/// This is the typed counterpart of `PropertyChangedMessage<T>`: it exists so a recipient can subscribe to
/// *only* the setting domain it cares about. `SettingChangedMessage<PlayerSettingsContext, bool>` and
/// `SettingChangedMessage<LibrarySettingsContext, bool>` are different types even though both carry a `bool`, and the
/// bus routes on the type — which is exactly how upstream avoids every `bool`-valued setting waking every `bool`
/// recipient.
///
/// `C` is the settings-context type as a routing marker; the instance is identified by [`context`](Self::context),
/// a [`ContextId`], because the message must not borrow the context.
#[derive(Debug, PartialEq, Eq)]
pub struct SettingChangedMessage<C, T> {
    /// The settings context that owns the setting.
    pub context: ContextId,
    /// The C# property name.
    pub property_name: &'static str,
    /// The value before the change.
    pub old_value: T,
    /// The value after the change.
    pub new_value: T,
    /// The routing marker.
    marker: core::marker::PhantomData<fn() -> C>,
}

impl<C, T: Clone> Clone for SettingChangedMessage<C, T> {
    /// Clones the payload. The context type is only a routing marker and need not be `Clone`.
    fn clone(&self) -> Self {
        Self {
            context: self.context,
            property_name: self.property_name,
            old_value: self.old_value.clone(),
            new_value: self.new_value.clone(),
            marker: core::marker::PhantomData,
        }
    }
}

impl<C, T> SettingChangedMessage<C, T> {
    /// Creates the message (`new SettingChangedMessage<TSelf, TValue>(context, propertyName, old, new)`).
    #[must_use]
    pub const fn new(context: ContextId, property_name: &'static str, old_value: T, new_value: T) -> Self {
        Self {
            context,
            property_name,
            old_value,
            new_value,
            marker: core::marker::PhantomData,
        }
    }
}
