//! The explicit service registry: the runtime container and the upstream registration graph.
//!
//! Upstream builds a `Microsoft.Extensions.DependencyInjection` container in
//! `Screenbox.Core/Common/ServiceHelpers.cs:PopulateCoreServices` and resolves everything through a global
//! `Ioc.Default` locator. The port does neither: there is **no reflection and no global locator**. Dependencies are
//! constructor-injected, and the composition root (`screenbox-app`) assembles the typed [`AppServices`] value and
//! passes it (or individual `Arc<dyn Trait>` handles) to whoever needs it.
//!
//! # Two layers
//!
//! 1. **[`AppServices`] — the live runtime container.** It holds the `Send + Sync` services the runtime already
//!    has contracts for: clock, UI dispatcher, settings storage, database, telemetry. Later batches add typed
//!    fields as each service trait lands (P2 media services, P3 database/search, P4 playback, P5 coordinators);
//!    the builder and lifecycle stay the same.
//! 2. **[`CORE_REGISTRATIONS`] — the upstream registration graph as data.** All 71 registrations from
//!    `PopulateCoreServices` (30 transient + 3 singleton view models, 5 factories, 11 contexts, 5 coordinators,
//!    17 services), with their upstream lifetimes and the crate that will own the implementation. The table is a
//!    migration checklist and a parity contract: `validate_core_registrations` checks its shape, and tests assert
//!    it never drifts from upstream. It is **not** a locator — nothing resolves services through it.
//!
//! The UI-thread-confined state (the application contexts, which hold `Rc<MessageBus>`) is deliberately **not**
//! in [`AppServices`]: `AppServices` is `Send + Sync` so background work can share it, while contexts live in a
//! bundle created and destroyed on the UI thread (see [`lifecycle::SettingsContexts`](super::lifecycle::SettingsContexts)
//! and the architecture notes for P1-B3).

use std::collections::HashSet;
use std::sync::Arc;

use crate::dispatch::Dispatcher;
use crate::runtime::diagnostics::{NoopTelemetry, TelemetryService};
use crate::runtime::errors::RegistryError;
use crate::services::DatabaseService;
use crate::state::SettingsStorage;
use crate::state::timer::{Clock, SystemClock};

// ---------------------------------------------------------------------------
// Registration graph (upstream compatibility contract)
// ---------------------------------------------------------------------------

/// How long a registered service lives (`AddSingleton` / `AddTransient`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ServiceLifetime {
    /// One instance shared by every consumer.
    Singleton,
    /// A new instance per resolution.
    Transient,
}

impl ServiceLifetime {
    /// Lower-case name, used in diagnostics and tests.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Singleton => "singleton",
            Self::Transient => "transient",
        }
    }
}

/// The role a registered type plays in the app, grouped as `ServiceHelpers.cs` groups them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ServiceCategory {
    /// A view model from `Screenbox.Core/ViewModels` (UI-bound; ported in `screenbox-app`).
    ViewModel,
    /// A view-model or media-source factory.
    Factory,
    /// An observable context from `Screenbox.Core/Contexts`.
    Context,
    /// A coordinator, buffer manager or progress tracker.
    Coordinator,
    /// A service implementation.
    Service,
}

impl ServiceCategory {
    /// Lower-case name, used in diagnostics and tests.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ViewModel => "view model",
            Self::Factory => "factory",
            Self::Context => "context",
            Self::Coordinator => "coordinator",
            Self::Service => "service",
        }
    }
}

/// One registration from `PopulateCoreServices`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ServiceRegistration {
    /// The service/interface name as registered in C# (or the concrete type when there is no interface).
    pub service: &'static str,
    /// The concrete implementation type, when the registration maps an interface to an implementation.
    pub implementation: Option<&'static str>,
    /// The role.
    pub category: ServiceCategory,
    /// The upstream lifetime.
    pub lifetime: ServiceLifetime,
    /// The workspace crate that owns the implementation.
    pub owner: &'static str,
}

const fn view_model(name: &'static str, lifetime: ServiceLifetime) -> ServiceRegistration {
    ServiceRegistration {
        service: name,
        implementation: None,
        category: ServiceCategory::ViewModel,
        lifetime,
        owner: "screenbox-app",
    }
}

const fn factory(
    service: &'static str,
    implementation: Option<&'static str>,
    lifetime: ServiceLifetime,
    owner: &'static str,
) -> ServiceRegistration {
    ServiceRegistration {
        service,
        implementation,
        category: ServiceCategory::Factory,
        lifetime,
        owner,
    }
}

const fn context(name: &'static str) -> ServiceRegistration {
    ServiceRegistration {
        service: name,
        implementation: None,
        category: ServiceCategory::Context,
        lifetime: ServiceLifetime::Singleton,
        owner: "screenbox-core",
    }
}

const fn coordinator(
    service: &'static str,
    implementation: &'static str,
    owner: &'static str,
) -> ServiceRegistration {
    ServiceRegistration {
        service,
        implementation: Some(implementation),
        category: ServiceCategory::Coordinator,
        lifetime: ServiceLifetime::Singleton,
        owner,
    }
}

const fn service(
    service: &'static str,
    implementation: &'static str,
    owner: &'static str,
) -> ServiceRegistration {
    ServiceRegistration {
        service,
        implementation: Some(implementation),
        category: ServiceCategory::Service,
        lifetime: ServiceLifetime::Singleton,
        owner,
    }
}

use ServiceLifetime::{Singleton, Transient};

/// The 71 registrations from `Screenbox.Core/Common/ServiceHelpers.cs:PopulateCoreServices`, in source order.
///
/// Kept in C# order so a diff against the upstream file is a one-to-one walk. The `owner` is the crate that will
/// hold the implementation; P7-B1's production composition root builds the real graph from these slots.
pub const CORE_REGISTRATIONS: &[ServiceRegistration] = &[
    // View models (30 transient, 3 singleton).
    view_model("PlayerElementViewModel", Transient),
    view_model("PropertyViewModel", Transient),
    view_model("ChapterViewModel", Transient),
    view_model("CompositeTrackPickerViewModel", Transient),
    view_model("SeekBarViewModel", Transient),
    view_model("VideosPageViewModel", Transient),
    view_model("NetworkPageViewModel", Transient),
    view_model("FolderViewPageViewModel", Transient),
    view_model("FolderListViewPageViewModel", Transient),
    view_model("PlayerControlsViewModel", Transient),
    view_model("CastControlViewModel", Transient),
    view_model("PlayerPageViewModel", Transient),
    view_model("MainPageViewModel", Transient),
    view_model("PlayQueuePageViewModel", Transient),
    view_model("SettingsPageViewModel", Transient),
    view_model("PlayQueuePanelViewModel", Transient),
    view_model("AlbumDetailsPageViewModel", Transient),
    view_model("ArtistDetailsPageViewModel", Transient),
    view_model("PlaylistDetailsPageViewModel", Transient),
    view_model("SongsPageViewModel", Transient),
    view_model("AlbumsPageViewModel", Transient),
    view_model("ArtistsPageViewModel", Transient),
    view_model("AllVideosPageViewModel", Transient),
    view_model("MusicPageViewModel", Transient),
    view_model("SearchResultPageViewModel", Transient),
    view_model("NotificationViewModel", Transient),
    view_model("HomePageViewModel", Transient),
    view_model("PlaylistViewModel", Transient),
    view_model("PlaylistsPageViewModel", Transient),
    view_model("SelectionViewModel", Transient),
    view_model("CommonViewModel", Singleton),
    view_model("PlaybackSessionViewModel", Singleton),
    view_model("VolumeViewModel", Singleton),
    // Factories.
    factory(
        "IMediaSourceFactory",
        Some("MediaSourceFactory"),
        Singleton,
        "screenbox-core",
    ),
    factory("MediaViewModelFactory", None, Singleton, "screenbox-app"),
    factory("StorageItemViewModelFactory", None, Singleton, "screenbox-app"),
    factory("ArtistViewModelFactory", None, Transient, "screenbox-app"),
    factory("AlbumViewModelFactory", None, Transient, "screenbox-app"),
    // Contexts.
    context("PlayerContext"),
    context("PlaylistsContext"),
    context("RecentContext"),
    context("CastContext"),
    context("LibraryContext"),
    context("PlayQueueContext"),
    context("WindowContext"),
    context("PlayerSettingsContext"),
    context("LibrarySettingsContext"),
    context("PlaybackSettingsContext"),
    context("GeneralSettingsContext"),
    // Coordinators.
    coordinator("ILibraryCoordinator", "LibraryCoordinator", "screenbox-core"),
    coordinator("IPlayQueueCoordinator", "PlayQueueCoordinator", "screenbox-core"),
    coordinator(
        "IPlayQueueBufferManager",
        "PlayQueueBufferManager",
        "screenbox-core",
    ),
    coordinator(
        "IPlaybackProgressTracker",
        "PlaybackProgressTracker",
        "screenbox-core",
    ),
    coordinator(
        "IRecentMediaCoordinator",
        "RecentMediaCoordinator",
        "screenbox-core",
    ),
    // Services.
    service("ISettingsStorage", "SettingsStorage", "screenbox-core"),
    service("IDatabaseService", "DatabaseService", "screenbox-db"),
    service("IPlayerService", "PlayerService", "screenbox-vlc"),
    service("IFilesService", "FilesService", "screenbox-media"),
    service("ILibraryService", "LibraryService", "screenbox-core"),
    service("ISearchService", "SearchService", "screenbox-media"),
    service("IWindowService", "WindowService", "screenbox-app"),
    service("ICastService", "CastService", "screenbox-vlc"),
    service(
        "ISystemMediaTransportControlsService",
        "SystemMediaTransportControlsService",
        "screenbox-app",
    ),
    service(
        "IPlaybackControlService",
        "PlaybackControlService",
        "screenbox-core",
    ),
    service("IQueueService", "QueueService", "screenbox-core"),
    service("IPlaylistService", "PlaylistService", "screenbox-core"),
    service(
        "IPlaylistThumbnailService",
        "PlaylistThumbnailService",
        "screenbox-media",
    ),
    service(
        "ISourceMetadataService",
        "StorageMetadataService",
        "screenbox-media",
    ),
    service("IPlaybackMetadataService", "VlcMetadataService", "screenbox-vlc"),
    service(
        "IMediaThumbnailService",
        "MediaThumbnailService",
        "screenbox-media",
    ),
    service("ISubtitleService", "SubtitleService", "screenbox-media"),
];

/// Expected number of view-model registrations.
pub const VIEW_MODEL_COUNT: usize = 33;
/// Expected number of view models registered as singletons.
pub const SINGLETON_VIEW_MODEL_COUNT: usize = 3;
/// Expected number of factory registrations.
pub const FACTORY_COUNT: usize = 5;
/// Expected number of context registrations.
pub const CONTEXT_COUNT: usize = 11;
/// Expected number of coordinator registrations.
pub const COORDINATOR_COUNT: usize = 5;
/// Expected number of service registrations.
pub const SERVICE_COUNT: usize = 17;
/// Expected total number of registrations.
pub const REGISTRATION_COUNT: usize = 71;

/// Looks up a registration by its registered name (the C# service or concrete type).
#[must_use]
pub fn core_registration(name: &str) -> Option<&'static ServiceRegistration> {
    CORE_REGISTRATIONS
        .iter()
        .find(|registration| registration.service == name)
}

/// Validates the shape of a registration graph against the converted upstream invariants.
///
/// Checks: unique names, lifetimes that match each category's upstream rule, implementation presence (mapped
/// categories must name a concrete type; view models and contexts must not), a non-empty owner, and the exact
/// per-category counts.
pub fn validate_core_registrations(registrations: &[ServiceRegistration]) -> Result<(), RegistryError> {
    let mut seen = HashSet::with_capacity(registrations.len());
    for registration in registrations {
        let service = registration.service;
        if service.is_empty() {
            return Err(RegistryError::InvalidRegistration {
                service,
                problem: "empty name".to_string(),
            });
        }
        if !seen.insert(service) {
            return Err(RegistryError::InvalidRegistration {
                service,
                problem: "duplicate registration".to_string(),
            });
        }
        if registration.owner.is_empty() {
            return Err(RegistryError::InvalidRegistration {
                service,
                problem: "missing owner crate".to_string(),
            });
        }
        let must_map = matches!(
            registration.category,
            ServiceCategory::Coordinator | ServiceCategory::Service
        );
        let must_not_map = matches!(
            registration.category,
            ServiceCategory::ViewModel | ServiceCategory::Context
        );
        match (must_map, must_not_map, registration.implementation) {
            (true, _, None) => {
                return Err(RegistryError::InvalidRegistration {
                    service,
                    problem: format!(
                        "{} registration must name an implementation",
                        registration.category.as_str()
                    ),
                });
            }
            (_, true, Some(_)) => {
                return Err(RegistryError::InvalidRegistration {
                    service,
                    problem: format!(
                        "{} registration must not name an implementation",
                        registration.category.as_str()
                    ),
                });
            }
            (_, _, Some("")) => {
                return Err(RegistryError::InvalidRegistration {
                    service,
                    problem: "empty implementation type".to_string(),
                });
            }
            _ => {}
        }
        let must_be_singleton = matches!(
            registration.category,
            ServiceCategory::Context | ServiceCategory::Coordinator | ServiceCategory::Service
        );
        if must_be_singleton && registration.lifetime != ServiceLifetime::Singleton {
            return Err(RegistryError::InvalidRegistration {
                service,
                problem: format!(
                    "{} registration must be a singleton",
                    registration.category.as_str()
                ),
            });
        }
    }

    let count = |category: ServiceCategory, lifetime: Option<ServiceLifetime>| {
        registrations
            .iter()
            .filter(|r| r.category == category && lifetime.is_none_or(|wanted| r.lifetime == wanted))
            .count()
    };
    let mismatch = |what: &str, actual: usize, expected: usize| {
        if actual == expected {
            Ok(())
        } else {
            Err(RegistryError::GraphMismatch(format!(
                "{what}: expected {expected}, found {actual}"
            )))
        }
    };
    mismatch("total registrations", registrations.len(), REGISTRATION_COUNT)?;
    mismatch(
        "view models",
        count(ServiceCategory::ViewModel, None),
        VIEW_MODEL_COUNT,
    )?;
    mismatch(
        "singleton view models",
        count(ServiceCategory::ViewModel, Some(ServiceLifetime::Singleton)),
        SINGLETON_VIEW_MODEL_COUNT,
    )?;
    mismatch("factories", count(ServiceCategory::Factory, None), FACTORY_COUNT)?;
    mismatch("contexts", count(ServiceCategory::Context, None), CONTEXT_COUNT)?;
    mismatch(
        "coordinators",
        count(ServiceCategory::Coordinator, None),
        COORDINATOR_COUNT,
    )?;
    mismatch("services", count(ServiceCategory::Service, None), SERVICE_COUNT)?;
    Ok(())
}

// ---------------------------------------------------------------------------
// AppServices: the live runtime container
// ---------------------------------------------------------------------------

/// The `Send + Sync` runtime services shared across threads.
///
/// Constructed with [`AppServices::builder`] and shared as `Arc<AppServices>`; accessors return the trait object
/// references. Slots are only added when the corresponding contract exists, so every field is a real, injectable
/// dependency rather than a placeholder.
pub struct AppServices {
    clock: Arc<dyn Clock + Send + Sync>,
    dispatcher: Arc<dyn Dispatcher>,
    settings: Arc<dyn SettingsStorage + Send + Sync>,
    database: Arc<dyn DatabaseService>,
    telemetry: Arc<dyn TelemetryService>,
}

impl AppServices {
    /// Starts building a container with the defaults: [`SystemClock`] and disabled telemetry.
    #[must_use]
    pub fn builder() -> AppServicesBuilder {
        AppServicesBuilder::default()
    }

    /// The monotonic clock used by timers.
    #[must_use]
    pub fn clock(&self) -> &Arc<dyn Clock + Send + Sync> {
        &self.clock
    }

    /// The UI-thread dispatcher.
    #[must_use]
    pub fn dispatcher(&self) -> &Arc<dyn Dispatcher> {
        &self.dispatcher
    }

    /// The settings storage (`ISettingsStorage`).
    #[must_use]
    pub fn settings(&self) -> &Arc<dyn SettingsStorage + Send + Sync> {
        &self.settings
    }

    /// The database (`IDatabaseService`).
    #[must_use]
    pub fn database(&self) -> &Arc<dyn DatabaseService> {
        &self.database
    }

    /// The telemetry backend (`ITelemetryService`); disabled unless the composition root wired an enabled one.
    #[must_use]
    pub fn telemetry(&self) -> &Arc<dyn TelemetryService> {
        &self.telemetry
    }
}

impl std::fmt::Debug for AppServices {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AppServices")
            .field("telemetry_enabled", &self.telemetry.is_enabled())
            .finish_non_exhaustive()
    }
}

/// Builder for [`AppServices`].
#[derive(Default)]
pub struct AppServicesBuilder {
    clock: Option<Arc<dyn Clock + Send + Sync>>,
    dispatcher: Option<Arc<dyn Dispatcher>>,
    settings: Option<Arc<dyn SettingsStorage + Send + Sync>>,
    database: Option<Arc<dyn DatabaseService>>,
    telemetry: Option<Arc<dyn TelemetryService>>,
}

impl AppServicesBuilder {
    /// Overrides the clock (production: [`SystemClock`]; tests: a deterministic clock).
    #[must_use]
    pub fn clock(mut self, clock: Arc<dyn Clock + Send + Sync>) -> Self {
        self.clock = Some(clock);
        self
    }

    /// Supplies the UI-thread dispatcher (required).
    #[must_use]
    pub fn dispatcher(mut self, dispatcher: Arc<dyn Dispatcher>) -> Self {
        self.dispatcher = Some(dispatcher);
        self
    }

    /// Supplies the settings storage (required).
    #[must_use]
    pub fn settings(mut self, settings: Arc<dyn SettingsStorage + Send + Sync>) -> Self {
        self.settings = Some(settings);
        self
    }

    /// Supplies the database (required).
    #[must_use]
    pub fn database(mut self, database: Arc<dyn DatabaseService>) -> Self {
        self.database = Some(database);
        self
    }

    /// Supplies a telemetry backend. Defaults to [`NoopTelemetry`] (off).
    #[must_use]
    pub fn telemetry(mut self, telemetry: Arc<dyn TelemetryService>) -> Self {
        self.telemetry = Some(telemetry);
        self
    }

    /// Builds the container, reporting every missing required service at once.
    pub fn build(self) -> Result<AppServices, RegistryError> {
        let mut missing = Vec::new();
        if self.dispatcher.is_none() {
            missing.push("dispatcher");
        }
        if self.settings.is_none() {
            missing.push("settings");
        }
        if self.database.is_none() {
            missing.push("database");
        }
        if !missing.is_empty() {
            return Err(RegistryError::MissingServices(missing));
        }

        Ok(AppServices {
            clock: self.clock.unwrap_or_else(|| Arc::new(SystemClock::new())),
            dispatcher: self.dispatcher.expect("checked above"),
            settings: self.settings.expect("checked above"),
            database: self.database.expect("checked above"),
            telemetry: self.telemetry.unwrap_or_else(|| Arc::new(NoopTelemetry)),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn core_graph_is_valid() {
        validate_core_registrations(CORE_REGISTRATIONS).expect("upstream graph shape");
    }
}
