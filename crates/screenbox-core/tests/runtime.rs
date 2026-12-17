//! Port of `Screenbox.Core.Tests/Services/ServiceHelpersTests.cs` plus the P1-B3 runtime tests.
//!
//! Upstream's three tests resolve the registration graph through `Microsoft.Extensions.DependencyInjection`
//! (`PopulateCoreServices` → `BuildServiceProvider` → `GetRequiredService`) and check the concrete types behind
//! `ISourceMetadataService`, `IPlaybackMetadataService`, `IMediaThumbnailService`, `ISubtitleService`,
//! `IMediaSourceFactory`, `PropertyViewModel` and `IPlaylistThumbnailService`. The port has no container and no
//! reflection: the graph is the explicit [`CORE_REGISTRATIONS`] table (asserted here one registration at a time) and
//! the live services are constructor-injected through [`AppServices`] (identity asserted with `Arc::ptr_eq`).
//!
//! The remaining tests drive [`Lifecycle`] over the in-memory doubles: startup order, step failure isolation,
//! `SuspendingMessage` drain, panic containment, telemetry opt-in, settings warm-up and the re-entrancy guards.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use screenbox_core::dispatch::{InlineDispatcher, QueueDispatcher};
use screenbox_core::enums::{MediaPlaybackType, PlayerAutoResizeOption};
use screenbox_core::messages::{SuspendingMessage, SuspendingTask};
use screenbox_core::messaging::{CollectionRequestMessage, MessageBus};
use screenbox_core::models::{
    MediaPlaybackProgress, MusicCacheRecordDto, PlaylistRecordDto, RecentEntryDto, VideoCacheRecordDto,
};
use screenbox_core::runtime::diagnostics::{NoopTelemetry, TELEMETRY_FLUSH_TIMEOUT, TelemetryService};
use screenbox_core::runtime::errors::{
    CRITICAL_ERROR, CriticalError, DatabaseError, FAILED_TO_INITIALIZE, LifecycleError, RegistryError,
    RuntimeError, UserMessage,
};
use screenbox_core::runtime::lifecycle::{Lifecycle, Phase, SettingsContexts};
use screenbox_core::runtime::registry::{
    AppServices, CONTEXT_COUNT, COORDINATOR_COUNT, CORE_REGISTRATIONS, FACTORY_COUNT, REGISTRATION_COUNT,
    SERVICE_COUNT, SINGLETON_VIEW_MODEL_COUNT, ServiceCategory, ServiceLifetime, VIEW_MODEL_COUNT,
    core_registration, validate_core_registrations,
};
use screenbox_core::services::DatabaseService;
use screenbox_core::state::{SettingsStorage, SettingsStorageExt};
use screenbox_core::testing::{MemoryDatabase, MemorySettingsStorage};
use screenbox_core::time::{DateTimeOffset, TimeSpan};

// ---------------------------------------------------------------------------
// Fakes
// ---------------------------------------------------------------------------

struct RecordingTelemetry {
    enabled: bool,
    flushes: Mutex<Vec<Duration>>,
}

impl RecordingTelemetry {
    fn new(enabled: bool) -> Self {
        Self {
            enabled,
            flushes: Mutex::new(Vec::new()),
        }
    }

    fn flushes(&self) -> Vec<Duration> {
        self.flushes.lock().expect("telemetry lock").clone()
    }
}

impl TelemetryService for RecordingTelemetry {
    fn is_enabled(&self) -> bool {
        self.enabled
    }

    fn flush(&self, timeout: Duration) {
        self.flushes.lock().expect("telemetry lock").push(timeout);
    }
}

fn build_services(
    telemetry: Arc<dyn TelemetryService>,
) -> (Arc<AppServices>, Arc<MemoryDatabase>, Arc<MemorySettingsStorage>) {
    let database = Arc::new(MemoryDatabase::new());
    let settings = Arc::new(MemorySettingsStorage::new());
    let services = AppServices::builder()
        .dispatcher(Arc::new(QueueDispatcher::detached()))
        .settings(Arc::clone(&settings) as Arc<dyn SettingsStorage + Send + Sync>)
        .database(Arc::clone(&database) as Arc<dyn DatabaseService>)
        .telemetry(telemetry)
        .build()
        .expect("all required services supplied");
    (Arc::new(services), database, settings)
}

// ---------------------------------------------------------------------------
// Registration graph (ServiceHelpersTests equivalent)
// ---------------------------------------------------------------------------

#[test]
fn registration_graph_matches_source_playback_metadata_and_thumbnail_services() {
    validate_core_registrations(CORE_REGISTRATIONS).expect("graph has the upstream shape");

    // Upstream test 1: ISourceMetadataService -> StorageMetadataService, IPlaybackMetadataService ->
    // VlcMetadataService, IMediaThumbnailService -> MediaThumbnailService, ISubtitleService -> SubtitleService,
    // IMediaSourceFactory -> MediaSourceFactory.
    let cases = [
        (
            "ISourceMetadataService",
            "StorageMetadataService",
            ServiceCategory::Service,
            ServiceLifetime::Singleton,
            "screenbox-media",
        ),
        (
            "IPlaybackMetadataService",
            "VlcMetadataService",
            ServiceCategory::Service,
            ServiceLifetime::Singleton,
            "screenbox-vlc",
        ),
        (
            "IMediaThumbnailService",
            "MediaThumbnailService",
            ServiceCategory::Service,
            ServiceLifetime::Singleton,
            "screenbox-media",
        ),
        (
            "ISubtitleService",
            "SubtitleService",
            ServiceCategory::Service,
            ServiceLifetime::Singleton,
            "screenbox-media",
        ),
        (
            "IMediaSourceFactory",
            "MediaSourceFactory",
            ServiceCategory::Factory,
            ServiceLifetime::Singleton,
            "screenbox-core",
        ),
    ];
    for (service, implementation, category, lifetime, owner) in cases {
        let registration = core_registration(service).unwrap_or_else(|| panic!("missing {service}"));
        assert_eq!(registration.implementation, Some(implementation), "{service}");
        assert_eq!(registration.category, category, "{service}");
        assert_eq!(registration.lifetime, lifetime, "{service}");
        assert_eq!(registration.owner, owner, "{service}");
    }
}

#[test]
fn registration_graph_resolves_property_view_model_and_playlist_thumbnail_service() {
    // Upstream tests 2 and 3: PropertyViewModel resolves as a transient view model; IPlaylistThumbnailService
    // resolves to PlaylistThumbnailService.
    let property = core_registration("PropertyViewModel").expect("PropertyViewModel registered");
    assert_eq!(property.category, ServiceCategory::ViewModel);
    assert_eq!(property.lifetime, ServiceLifetime::Transient);
    assert_eq!(property.implementation, None);

    let thumbnail = core_registration("IPlaylistThumbnailService").expect("playlist thumbnail service");
    assert_eq!(thumbnail.implementation, Some("PlaylistThumbnailService"));
    assert_eq!(thumbnail.lifetime, ServiceLifetime::Singleton);
    assert_eq!(thumbnail.owner, "screenbox-media");
}

#[test]
fn registration_graph_counts_match_service_helpers() {
    let count = |category: ServiceCategory, lifetime: Option<ServiceLifetime>| {
        CORE_REGISTRATIONS
            .iter()
            .filter(|r| r.category == category && lifetime.is_none_or(|wanted| r.lifetime == wanted))
            .count()
    };

    assert_eq!(CORE_REGISTRATIONS.len(), REGISTRATION_COUNT);
    assert_eq!(REGISTRATION_COUNT, 71);
    assert_eq!(count(ServiceCategory::ViewModel, None), VIEW_MODEL_COUNT);
    assert_eq!(VIEW_MODEL_COUNT, 33);
    assert_eq!(
        count(ServiceCategory::ViewModel, Some(ServiceLifetime::Singleton)),
        SINGLETON_VIEW_MODEL_COUNT
    );
    assert_eq!(
        count(ServiceCategory::ViewModel, Some(ServiceLifetime::Transient)),
        VIEW_MODEL_COUNT - SINGLETON_VIEW_MODEL_COUNT
    );
    assert_eq!(count(ServiceCategory::Factory, None), FACTORY_COUNT);
    assert_eq!(
        count(ServiceCategory::Factory, Some(ServiceLifetime::Singleton)),
        3
    );
    assert_eq!(
        count(ServiceCategory::Factory, Some(ServiceLifetime::Transient)),
        2
    );
    assert_eq!(count(ServiceCategory::Context, None), CONTEXT_COUNT);
    assert_eq!(
        count(ServiceCategory::Context, Some(ServiceLifetime::Singleton)),
        11
    );
    assert_eq!(count(ServiceCategory::Coordinator, None), COORDINATOR_COUNT);
    assert_eq!(
        count(ServiceCategory::Coordinator, Some(ServiceLifetime::Singleton)),
        5
    );
    assert_eq!(count(ServiceCategory::Service, None), SERVICE_COUNT);
    assert_eq!(
        count(ServiceCategory::Service, Some(ServiceLifetime::Singleton)),
        17
    );

    for singleton in ["CommonViewModel", "PlaybackSessionViewModel", "VolumeViewModel"] {
        assert_eq!(
            core_registration(singleton)
                .expect("singleton view model")
                .lifetime,
            ServiceLifetime::Singleton,
            "{singleton}"
        );
    }
    for transient in ["ArtistViewModelFactory", "AlbumViewModelFactory"] {
        assert_eq!(
            core_registration(transient).expect("transient factory").lifetime,
            ServiceLifetime::Transient,
            "{transient}"
        );
    }
}

#[test]
fn registration_validation_rejects_a_broken_graph() {
    let mut broken = CORE_REGISTRATIONS.to_vec();
    let player = broken
        .iter_mut()
        .find(|r| r.service == "PlayerContext")
        .expect("PlayerContext");
    player.lifetime = ServiceLifetime::Transient;
    assert!(matches!(
        validate_core_registrations(&broken),
        Err(RegistryError::InvalidRegistration { .. })
    ));

    let mut missing_impl = CORE_REGISTRATIONS.to_vec();
    let database = missing_impl
        .iter_mut()
        .find(|r| r.service == "IDatabaseService")
        .expect("IDatabaseService");
    database.implementation = None;
    assert!(matches!(
        validate_core_registrations(&missing_impl),
        Err(RegistryError::InvalidRegistration { .. })
    ));

    assert!(matches!(
        validate_core_registrations(&CORE_REGISTRATIONS[..5]),
        Err(RegistryError::GraphMismatch(_))
    ));
}

// ---------------------------------------------------------------------------
// AppServices builder
// ---------------------------------------------------------------------------

#[test]
fn builder_reports_every_missing_required_service() {
    let error = AppServices::builder().build().expect_err("nothing supplied");
    assert_eq!(
        error,
        RegistryError::MissingServices(vec!["dispatcher", "settings", "database"])
    );

    let error = AppServices::builder()
        .database(Arc::new(MemoryDatabase::new()))
        .build()
        .expect_err("dispatcher and settings still missing");
    assert_eq!(
        error,
        RegistryError::MissingServices(vec!["dispatcher", "settings"])
    );
}

#[test]
fn app_services_preserve_singleton_identity_and_default_telemetry_is_off() {
    let database = Arc::new(MemoryDatabase::new());
    let settings = Arc::new(MemorySettingsStorage::new());
    let database_handle: Arc<dyn DatabaseService> = Arc::clone(&database) as _;
    let settings_handle: Arc<dyn SettingsStorage + Send + Sync> = Arc::clone(&settings) as _;
    let services = AppServices::builder()
        .dispatcher(Arc::new(InlineDispatcher))
        .settings(Arc::clone(&settings_handle))
        .database(Arc::clone(&database_handle))
        .build()
        .expect("all required services supplied");

    assert!(Arc::ptr_eq(services.database(), &database_handle));
    assert!(Arc::ptr_eq(services.settings(), &settings_handle));

    // Telemetry defaults to NoopTelemetry: disabled, nothing to flush.
    assert!(!services.telemetry().is_enabled());
    assert!(!NoopTelemetry.is_enabled());
    services.telemetry().flush(Duration::ZERO);

    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<AppServices>();
}

// ---------------------------------------------------------------------------
// Lifecycle: startup, shutdown, re-entrancy
// ---------------------------------------------------------------------------

#[test]
fn lifecycle_starts_in_order_and_suspends_cleanly() {
    let telemetry = Arc::new(RecordingTelemetry::new(true));
    let (services, database, settings) = build_services(telemetry.clone());
    let bus = Rc::new(MessageBus::new());

    let saved = Arc::new(AtomicUsize::new(0));
    let _subscription = {
        let saved = Arc::clone(&saved);
        bus.subscribe::<SuspendingMessage>(move |message| {
            let saved = Arc::clone(&saved);
            message.add(SuspendingTask::new(move || {
                saved.fetch_add(1, Ordering::SeqCst);
            }));
        })
    };

    let mut lifecycle = Lifecycle::new(services, Rc::clone(&bus));
    let lifecycle_token = lifecycle.cancel_token();
    let order = Rc::new(RefCell::new(Vec::new()));
    for name in [
        "playback.init",
        "contexts.init",
        "coordinators.start",
        "background.loads",
    ] {
        let order = Rc::clone(&order);
        lifecycle.add_startup_step(name, move |_services, token| {
            assert!(token.is_active());
            order.borrow_mut().push(name);
            if name == "contexts.init" {
                Err(RuntimeError::Playback("no audio device".to_string()))
            } else {
                Ok(())
            }
        });
    }

    let joined = Rc::new(Cell::new(false));
    let joined_flag = Rc::clone(&joined);
    lifecycle.add_suspend_step("workers.join", move |_services| {
        joined_flag.set(true);
        Ok(())
    });

    // A write through the settings contexts lands in the shared storage.
    assert!(lifecycle.settings_mut().playback.set_volume(64));
    assert_eq!(settings.get_value("Values/Volume", 0_i32), 64);

    assert_eq!(lifecycle.phase(), Phase::Created);
    let report = lifecycle.start().expect("first start");
    assert_eq!(lifecycle.phase(), Phase::Running);
    assert_eq!(
        report
            .outcomes
            .iter()
            .map(|outcome| outcome.name)
            .collect::<Vec<_>>(),
        vec![
            "database.initialize",
            "settings.load",
            "playback.init",
            "contexts.init",
            "coordinators.start",
            "background.loads",
        ]
    );
    assert!(database.is_initialized());
    assert_eq!(report.failures().count(), 1);
    assert_eq!(
        report.failures().next().expect("one failure").name,
        "contexts.init"
    );
    assert!(report.had_failures());
    assert_eq!(
        *order.borrow(),
        vec![
            "playback.init",
            "contexts.init",
            "coordinators.start",
            "background.loads"
        ]
    );

    let shutdown = lifecycle.suspend().expect("suspend after start");
    assert_eq!(lifecycle.phase(), Phase::Stopped);
    assert!(shutdown.clean(), "unexpected failures: {:?}", shutdown.failures);
    assert_eq!(shutdown.suspended_tasks, 1);
    assert_eq!(saved.load(Ordering::SeqCst), 1);
    assert!(joined.get());
    assert!(lifecycle_token.is_cancelled());
    assert_eq!(database.checkpoint_count(), 1);
    assert_eq!(telemetry.flushes(), vec![TELEMETRY_FLUSH_TIMEOUT]);

    // Re-entrancy: a second suspend reports the same result and re-runs nothing.
    let again = lifecycle.suspend().expect("second suspend");
    assert_eq!(again.suspended_tasks, 1);
    assert_eq!(saved.load(Ordering::SeqCst), 1);
    assert_eq!(database.checkpoint_count(), 1);
    assert_eq!(telemetry.flushes().len(), 1);
}

#[test]
fn lifecycle_rejects_out_of_order_calls() {
    let (services, _database, _settings) = build_services(Arc::new(NoopTelemetry));
    let mut lifecycle = Lifecycle::new(services, Rc::new(MessageBus::new()));

    let error = lifecycle.suspend().expect_err("cannot suspend before start");
    assert_eq!(
        error,
        LifecycleError::WrongPhase {
            action: "suspend",
            phase: "created",
        }
    );

    lifecycle.start().expect("start");
    let error = lifecycle.start().expect_err("cannot start twice");
    assert_eq!(
        error,
        LifecycleError::WrongPhase {
            action: "start",
            phase: "running",
        }
    );

    lifecycle.suspend().expect("suspend");
    let error = lifecycle.start().expect_err("cannot restart after stop");
    assert_eq!(
        error,
        LifecycleError::WrongPhase {
            action: "start",
            phase: "stopped",
        }
    );
}

#[test]
fn disabled_telemetry_is_not_flushed_on_suspend() {
    let telemetry = Arc::new(RecordingTelemetry::new(false));
    let (services, database, _settings) = build_services(telemetry.clone());
    let mut lifecycle = Lifecycle::new(services, Rc::new(MessageBus::new()));
    lifecycle.start().expect("start");
    let report = lifecycle.suspend().expect("suspend");
    assert!(report.clean());
    assert!(telemetry.flushes().is_empty());
    assert_eq!(
        database.checkpoint_count(),
        1,
        "checkpoint runs regardless of telemetry"
    );
}

#[test]
fn suspend_records_a_panicking_task_and_runs_the_rest() {
    let (services, database, _settings) = build_services(Arc::new(NoopTelemetry));
    let bus = Rc::new(MessageBus::new());

    let _first = bus.subscribe::<SuspendingMessage>(|message| {
        message.add(SuspendingTask::new(|| panic!("save failed")));
    });
    let saved = Arc::new(AtomicBool::new(false));
    let saved_flag = Arc::clone(&saved);
    let _second = bus.subscribe::<SuspendingMessage>(move |message| {
        let saved = Arc::clone(&saved_flag);
        message.add(SuspendingTask::new(move || saved.store(true, Ordering::SeqCst)));
    });

    let mut lifecycle = Lifecycle::new(services, Rc::clone(&bus));
    lifecycle.start().expect("start");
    let report = lifecycle.suspend().expect("suspend");
    assert_eq!(report.suspended_tasks, 2);
    assert_eq!(report.failures.len(), 1, "{:?}", report.failures);
    assert!(report.failures[0].contains("save failed"));
    assert!(saved.load(Ordering::SeqCst), "the second task still runs");
    assert_eq!(database.checkpoint_count(), 1, "checkpoint still runs");
    assert!(!report.clean());
}

#[test]
fn suspend_step_panic_is_recorded_and_does_not_abort_the_drain() {
    let (services, _database, _settings) = build_services(Arc::new(NoopTelemetry));
    let bus = Rc::new(MessageBus::new());
    let saved = Arc::new(AtomicBool::new(false));
    let saved_flag = Arc::clone(&saved);
    let _subscription = bus.subscribe::<SuspendingMessage>(move |message| {
        let saved = Arc::clone(&saved_flag);
        message.add(SuspendingTask::new(move || saved.store(true, Ordering::SeqCst)));
    });

    let mut lifecycle = Lifecycle::new(services, Rc::clone(&bus));
    lifecycle.add_suspend_step("workers.join", |_services| panic!("join failed"));
    lifecycle.start().expect("start");
    let report = lifecycle.suspend().expect("suspend");
    assert_eq!(report.failures.len(), 1);
    assert!(report.failures[0].contains("join failed"));
    assert!(saved.load(Ordering::SeqCst));
    assert_eq!(report.suspended_tasks, 1);
}

// ---------------------------------------------------------------------------
// Settings contexts and memory database
// ---------------------------------------------------------------------------

#[test]
fn settings_contexts_share_one_storage_and_warm_all_keys() {
    let storage = MemorySettingsStorage::new();
    storage.set_value("Values/Volume", 42_i32);
    let shared: Arc<dyn SettingsStorage + Send + Sync> = Arc::new(storage.clone());
    let bus = Rc::new(MessageBus::new());

    let mut contexts = SettingsContexts::new(shared, Some(Rc::clone(&bus)));
    contexts.warm();

    assert_eq!(contexts.playback.volume(), 42);
    assert!(contexts.general.show_recent());
    assert_eq!(contexts.player.auto_resize(), PlayerAutoResizeOption::Never);
    assert_eq!(
        contexts.library.songs_sort_order(),
        screenbox_core::enums::SongSortOrder::Title
    );

    // Warm reads never persist defaults.
    assert!(!storage.contains("Values/SubtitleLanguage"));

    // Writes through any context land in the same store.
    assert!(contexts.library.set_use_indexer(false));
    assert!(!storage.get_value("Libraries/UseIndexer", true));

    // All four contexts share the bus: a change broadcasts on it.
    let seen = Rc::new(Cell::new(false));
    let seen_flag = Rc::clone(&seen);
    let _subscription =
        bus.subscribe::<screenbox_core::messages::SettingChangedMessage<
            screenbox_core::state::GeneralSettingsContext,
            bool,
        >>(move |_message| seen_flag.set(true));
    assert!(contexts.general.set_show_recent(false));
    assert!(seen.get());
}

#[test]
fn memory_database_round_trips_cache_progress_playlists_and_recents() {
    let db = MemoryDatabase::new();
    assert!(!db.is_initialized());
    db.initialize().expect("initialize");
    assert!(db.is_initialized());

    // Library cache: music and video snapshots are replaced wholesale.
    let folders = vec!["/home/user/Music".to_string()];
    let music = vec![MusicCacheRecordDto {
        path: "/home/user/Music/a.flac".to_string(),
        title: "Alpha".to_string(),
        artist: "Artist".to_string(),
        bitrate: 900,
        ..MusicCacheRecordDto::default()
    }];
    db.save_music_cache(&folders, &music).expect("save music");
    let loaded = db
        .load_library_cache(MediaPlaybackType::Music)
        .expect("load music");
    assert_eq!(loaded.folder_paths, folders);
    assert_eq!(loaded.records.len(), 1);
    assert_eq!(loaded.records[0].media_type, MediaPlaybackType::Music);
    assert_eq!(loaded.records[0].artist, "Artist");
    assert_eq!(loaded.records[0].bitrate, 900);

    let video = vec![VideoCacheRecordDto {
        path: "/home/user/Videos/b.mp4".to_string(),
        title: "Beta".to_string(),
        width: 1920,
        height: 1080,
        ..VideoCacheRecordDto::default()
    }];
    db.save_video_cache(&[], &video).expect("save video");
    let loaded_video = db
        .load_library_cache(MediaPlaybackType::Video)
        .expect("load video");
    assert!(loaded_video.folder_paths.is_empty());
    assert_eq!(loaded_video.records[0].width, 1920);
    assert_eq!(loaded_video.records[0].video_bitrate, 0);
    assert!(
        db.load_library_cache(MediaPlaybackType::Image)
            .expect("load image")
            .records
            .is_empty()
    );

    // Playback progress is replaced as a snapshot.
    let snapshot = vec![MediaPlaybackProgress::new(
        "/media/a.mp4",
        TimeSpan::from_secs(30),
    )];
    db.replace_playback_progress(&snapshot).expect("save progress");
    assert_eq!(db.load_playback_progress().expect("load progress"), snapshot);

    // Playlists: upsert, list newest-first, delete.
    let older = PlaylistRecordDto {
        id: "old".to_string(),
        display_name: "Older".to_string(),
        last_updated: DateTimeOffset::from_utc(100).expect("valid ticks"),
        items: Vec::new(),
    };
    let newer = PlaylistRecordDto {
        id: "new".to_string(),
        display_name: "Newer".to_string(),
        last_updated: DateTimeOffset::from_utc(200).expect("valid ticks"),
        items: Vec::new(),
    };
    db.save_playlist(&older).expect("save old");
    db.save_playlist(&newer).expect("save new");
    let listed: Vec<String> = db
        .list_playlists()
        .expect("list playlists")
        .into_iter()
        .map(|playlist| playlist.id)
        .collect();
    assert_eq!(listed, vec!["new", "old"]);
    assert_eq!(db.load_playlist("old").expect("load").expect("present"), older);
    assert!(db.load_playlist("missing").expect("load").is_none());
    db.delete_playlist("old").expect("delete");
    assert_eq!(db.playlist_count(), 1);

    // Recents: upsert replaces by id/replace id and prunes to the cap, newest first.
    let entry = |id: &str, source: &str, played: i64| RecentEntryDto {
        id: id.to_string(),
        kind: screenbox_core::enums::RecentItemKind::SingleMedia,
        source_id: source.to_string(),
        title: id.to_string(),
        last_played: DateTimeOffset::from_utc(played).expect("valid ticks"),
        ..RecentEntryDto::default()
    };
    db.upsert_recent_entry(&entry("a", "/a", 10), None, 100)
        .expect("upsert a");
    db.upsert_recent_entry(&entry("b", "/b", 20), None, 100)
        .expect("upsert b");
    db.upsert_recent_entry(&entry("c", "/c", 30), Some("a"), 100)
        .expect("replace a");
    let recent: Vec<String> = db
        .load_recent_entries(100)
        .expect("load recents")
        .into_iter()
        .map(|entry| entry.id)
        .collect();
    assert_eq!(recent, vec!["c", "b"]);
    assert_eq!(db.load_recent_entries(1).expect("load one").len(), 1);
    db.upsert_recent_entry(&entry("d", "/d", 40), None, 2)
        .expect("prune");
    assert_eq!(db.load_recent_entries(100).expect("load").len(), 2);
    db.delete_recent_entry("d").expect("delete recent");
    assert_eq!(db.load_recent_entries(100).expect("load").len(), 1);
    db.clear_recent_entries().expect("clear recents");
    assert!(db.load_recent_entries(100).expect("load").is_empty());

    assert_eq!(db.checkpoint_count(), 0);
    db.checkpoint().expect("checkpoint");
    assert_eq!(db.checkpoint_count(), 1);
}

// ---------------------------------------------------------------------------
// Error model
// ---------------------------------------------------------------------------

#[test]
fn critical_errors_and_runtime_errors_expose_resource_keys() {
    assert_eq!(CriticalError::NoRenderer.resource_key(), CRITICAL_ERROR);
    assert_eq!(
        CriticalError::LibVlcUnavailable("libvlc.so.5".to_string()).resource_key(),
        FAILED_TO_INITIALIZE
    );
    let error = RuntimeError::from(DatabaseError::Corrupt("bad header".to_string()));
    assert_eq!(error.resource_key(), CRITICAL_ERROR);
    assert_eq!(error.detail().as_deref(), Some("database is corrupt: bad header"));
    assert_eq!(RuntimeError::Cancelled.detail(), None);
}
