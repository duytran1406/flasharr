//! Composition-root adapters and [`TaskSupervisor`] wiring for Milestone 4's
//! [`EmbeddedArrScheduler`] (`KR4.1`, `KR4.2`).

use std::sync::{Arc, OnceLock, Weak};

use async_trait::async_trait;
use flasharr_core::{
    app::{
        acquisition::AcquisitionService,
        dubbing::DubbingService,
        embedded_arr::{
            AcquisitionGrabSubmitter, EmbeddedArrScheduler, EmbeddedAutomationTrigger,
            EmbeddedCatalogStore, PostImportContext, PostImportHook, RawRssItem, RssFeedPoller,
            RssSeenStore,
        },
        registry::Registry,
        subtitles::{DubarrSubtitleProvider, EnsureSubtitlesOptions, SubtitleService},
    },
    domain::{media::MediaRef, CoreError},
    ports::{
        subtitles::{SubtitleCatalogStore, SubtitleProvider},
        AcquisitionRepo, CatalogIndex, CommandTicket, LibraryKind, ScheduledTask, SearchTarget,
    },
};
use flasharr_providers::{
    mediaserver::{registered_notifiers, MediaServerUpdate},
    subtitles::subtitle_provider_from_instance,
    torznab::{RssFeedItem, TorznabRssReader},
    trackers_anime::{AnimeRssItem, AnimeRssReader, ANIME_RSS_EXTENSION_KEY},
};
use flasharr_store::{SqliteCatalogIndex, SqliteEmbeddedLibraryRepo};

use super::{system::SystemClock, tasks::TaskSupervisor};
use crate::{
    http::{
        routes::{catalog::CatalogSyncListener, subtitles::SubtitleServices},
        state::ConfigServices,
    },
    infra::RealFileOps,
};

/// Weak reference bridge allowing [`EmbeddedLibraryManager`] and [`CatalogServices`]
/// to invoke [`EmbeddedArrScheduler`] without `Arc` reference cycles.
#[derive(Default)]
pub struct SchedulerAutomationBridge {
    scheduler: OnceLock<Weak<EmbeddedArrScheduler>>,
}

impl SchedulerAutomationBridge {
    pub fn bind(&self, scheduler: &Arc<EmbeddedArrScheduler>) {
        let _ = self.scheduler.set(Arc::downgrade(scheduler));
    }

    fn upgrade(&self) -> Option<Arc<EmbeddedArrScheduler>> {
        self.scheduler.get().and_then(Weak::upgrade)
    }
}

#[async_trait]
impl EmbeddedAutomationTrigger for SchedulerAutomationBridge {
    async fn trigger_search(
        &self,
        kind: LibraryKind,
        library_id: i64,
        media: &MediaRef,
        target: &SearchTarget,
    ) -> Result<CommandTicket, CoreError> {
        match self.upgrade() {
            Some(sched) => sched.trigger_search(kind, library_id, media, target).await,
            None => Ok(CommandTicket(format!(
                "embedded:{}:search:unbound",
                kind.path()
            ))),
        }
    }

    async fn trigger_search_missing(
        &self,
        kind: LibraryKind,
        cutoff: bool,
    ) -> Result<CommandTicket, CoreError> {
        match self.upgrade() {
            Some(sched) => sched.trigger_search_missing(kind, cutoff).await,
            None => Ok(CommandTicket(format!(
                "embedded:{}:search_missing:unbound",
                kind.path()
            ))),
        }
    }

    async fn trigger_task(
        &self,
        kind: LibraryKind,
        task_name: &str,
    ) -> Result<CommandTicket, CoreError> {
        match self.upgrade() {
            Some(sched) => sched.trigger_task(kind, task_name).await,
            None => Ok(CommandTicket(format!(
                "embedded:{}:{task_name}:unbound",
                kind.path()
            ))),
        }
    }

    async fn trigger_grab_held(
        &self,
        kind: LibraryKind,
        wanted_job_id: i64,
    ) -> Result<(), CoreError> {
        if let Some(sched) = self.upgrade() {
            sched.trigger_grab_held(kind, wanted_job_id).await?;
        }
        Ok(())
    }

    fn scheduled_tasks(&self) -> Option<Vec<ScheduledTask>> {
        self.upgrade().map(|sched| sched.tasks())
    }
}

#[async_trait]
impl CatalogSyncListener for SchedulerAutomationBridge {
    async fn on_catalog_synced(&self) {
        if let Some(sched) = self.upgrade() {
            if let Err(error) = sched.on_catalog_synced().await {
                tracing::warn!(%error, "embedded-arr Fshare catalog delta sweep failed");
            }
        }
    }
}

/// Polls every live `torznab_rss` and `anime_tracker_rss` extension in [`Registry`].
pub struct RegistryRssPoller {
    registry: Arc<Registry>,
}

impl RegistryRssPoller {
    pub fn new(registry: Arc<Registry>) -> Self {
        Self { registry }
    }
}

#[async_trait]
impl RssFeedPoller for RegistryRssPoller {
    async fn poll_feeds(&self) -> Result<Vec<RawRssItem>, CoreError> {
        let mut items = Vec::new();
        for live in self.registry.instances() {
            if let Some(torznab) = TorznabRssReader::from_instance(&live.instance) {
                match torznab.fetch_rss_feed().await {
                    Ok(feed) => items.extend(
                        feed.into_iter()
                            .map(|entry| map_torznab_rss_item(&live.id, &live.name, entry)),
                    ),
                    Err(error) => {
                        tracing::warn!(
                            instance = %live.id,
                            name = %live.name,
                            %error,
                            "torznab RSS poll failed"
                        );
                    }
                }
            } else if let Some(anime) = extract_anime_rss(&live.instance) {
                match anime.fetch_rss().await {
                    Ok(feed) => items.extend(
                        feed.into_iter()
                            .map(|entry| map_anime_rss_item(&live.id, &live.name, entry)),
                    ),
                    Err(error) => {
                        tracing::warn!(
                            instance = %live.id,
                            name = %live.name,
                            %error,
                            "anime tracker RSS poll failed"
                        );
                    }
                }
            }
        }
        Ok(items)
    }
}

fn extract_anime_rss(
    instance: &flasharr_core::app::plugins::PluginInstance,
) -> Option<Arc<AnimeRssReader>> {
    instance
        .extensions
        .get(ANIME_RSS_EXTENSION_KEY)
        .and_then(|ext| Arc::clone(ext).downcast::<AnimeRssReader>().ok())
}

fn map_torznab_rss_item(source_id: &str, source_name: &str, entry: RssFeedItem) -> RawRssItem {
    let mut item = RawRssItem::new(source_id.to_owned(), entry.guid, entry.title, entry.locator);
    item.size_bytes = entry.size_bytes;
    item.seeders = entry.seeders;
    if let Some(hash) = entry.info_hash {
        item.info_hash = Some(hash);
    }
    item.imdb_id = entry.imdb_id;
    item.tmdb_id = entry.tmdb_id;
    item.tvdb_id = entry.tvdb_id;
    item.origin_label = entry.indexer_name.or_else(|| Some(source_name.to_owned()));
    item
}

fn map_anime_rss_item(source_id: &str, source_name: &str, entry: AnimeRssItem) -> RawRssItem {
    let guid = entry.guid.unwrap_or_default();
    let mut item = RawRssItem::new(source_id.to_owned(), guid, entry.title, entry.locator);
    item.size_bytes = entry.size_bytes;
    item.seeders = entry.seeders;
    if let Some(hash) = entry.info_hash {
        item.info_hash = Some(hash);
    }
    item.origin_label = entry.origin_label.or_else(|| Some(source_name.to_owned()));
    item
}

/// Dynamic post-import hook resolving live [`Registry`] subtitle providers (falling
/// back to zero-key Podnapisi) and Jellyfin/Emby media-server notifiers on each import.
pub struct RegistryPostImportHook {
    registry: Arc<Registry>,
    subtitles: Arc<SubtitleServices>,
    dubbing: Option<Arc<DubbingService>>,
}

impl RegistryPostImportHook {
    pub fn new(registry: Arc<Registry>, subtitles: Arc<SubtitleServices>) -> Self {
        Self {
            registry,
            subtitles,
            dubbing: None,
        }
    }

    #[must_use]
    pub fn with_dubbing(mut self, dubbing: Option<Arc<DubbingService>>) -> Self {
        self.dubbing = dubbing;
        self
    }

    fn resolve_subtitle_providers(&self, include_dubarr: bool) -> Vec<Arc<dyn SubtitleProvider>> {
        let mut active: Vec<Arc<dyn SubtitleProvider>> = self
            .registry
            .instances()
            .iter()
            .filter_map(|live| subtitle_provider_from_instance(&live.instance))
            .collect();
        active.extend(self.subtitles.providers.iter().cloned());
        if active.is_empty() {
            if let Some(fallback) = &self.subtitles.fallback_provider {
                active.push(Arc::clone(fallback));
            }
        }
        if include_dubarr {
            if let Some(dubbing) = &self.dubbing {
                active.push(Arc::new(DubarrSubtitleProvider::new(Arc::clone(dubbing))));
            }
        }
        active
    }

    async fn ensure_subtitles(&self, ctx: &PostImportContext) {
        if ctx.languages.is_empty() || ctx.files.is_empty() {
            return;
        }
        let include_dubarr = match &self.dubbing {
            Some(dubbing) => dubbing.auto_subtitle_fallback_enabled().await,
            None => false,
        };
        let providers = self.resolve_subtitle_providers(include_dubarr);
        if providers.is_empty() {
            return;
        }
        let service = SubtitleService::new(
            Arc::clone(&self.subtitles.catalog),
            Arc::clone(&self.subtitles.files),
            providers,
            Arc::clone(&self.subtitles.clock),
        )
        .with_subtitle_store(Arc::clone(&self.subtitles.subtitle_store))
        .with_sidecar_writer(Arc::clone(&self.subtitles.sidecar_writer));
        let opts = EnsureSubtitlesOptions {
            languages: ctx.languages.clone(),
            include_hearing_impaired: false,
            force: false,
            probe_override: None,
        };
        for file in &ctx.files {
            if let Err(error) = service.ensure_subtitles_for_file(file.id, &opts).await {
                tracing::warn!(file_id = file.id, %error, "post-import subtitle ensure failed");
            }
        }
    }

    async fn notify_media_servers(&self, ctx: &PostImportContext) {
        if ctx.files.is_empty() {
            return;
        }
        let notifiers = registered_notifiers(&self.registry);
        if notifiers.is_empty() {
            return;
        }
        let mut updates = Vec::new();
        for file in &ctx.files {
            if ctx.was_upgrade {
                if file.series_id.is_some() {
                    updates.extend(MediaServerUpdate::series_upgraded(
                        None,
                        &file.absolute_path,
                    ));
                } else {
                    updates.extend(MediaServerUpdate::movie_upgraded(None, &file.absolute_path));
                }
            } else if file.series_id.is_some() {
                updates.push(MediaServerUpdate::series_created(&file.absolute_path));
            } else {
                updates.push(MediaServerUpdate::movie_created(&file.absolute_path));
            }
        }
        for client in notifiers {
            if let Err(error) = client.notify_media_updated(&updates).await {
                tracing::warn!(%error, "post-import media server notification failed");
            }
        }
    }

    async fn notify_dubbing(&self, ctx: &PostImportContext) {
        if ctx.files.is_empty() {
            return;
        }
        let Some(dubbing) = &self.dubbing else {
            return;
        };
        if let Err(error) = dubbing
            .notify_imported_media(&ctx.files, ctx.was_upgrade)
            .await
        {
            tracing::warn!(%error, "post-import auto-dub notification failed");
        }
    }
}

#[async_trait]
impl PostImportHook for RegistryPostImportHook {
    async fn on_imported(&self, ctx: &PostImportContext) -> Result<(), CoreError> {
        self.ensure_subtitles(ctx).await;
        self.notify_dubbing(ctx).await;
        self.notify_media_servers(ctx).await;
        Ok(())
    }
}

/// Dependencies required to construct and supervise [`EmbeddedArrScheduler`].
pub struct EmbeddedSchedulerDeps {
    pub repo: Arc<SqliteEmbeddedLibraryRepo>,
    pub acq_repo: Arc<dyn AcquisitionRepo>,
    pub acquisitions: Arc<AcquisitionService>,
    pub catalog_index: Arc<SqliteCatalogIndex>,
    pub services: Arc<ConfigServices>,
    pub subtitles: Arc<SubtitleServices>,
    pub dubbing: Option<Arc<DubbingService>>,
    pub managers: Vec<Arc<dyn flasharr_core::ports::LibraryManager>>,
    pub store: flasharr_store::Store,
    pub secret_key: flasharr_store::SecretKey,
}

/// Builds [`EmbeddedArrScheduler`] and spawns all 5 supervised automation loops:
/// `embedded-arr-gates`, `embedded-arr-rss`, `embedded-arr-wanted`,
/// `embedded-arr-refresh`, and `embedded-arr-events`.
pub fn start_embedded_scheduler(
    supervisor: &TaskSupervisor,
    deps: EmbeddedSchedulerDeps,
) -> Arc<EmbeddedArrScheduler> {
    let store: Arc<dyn EmbeddedCatalogStore> = Arc::clone(&deps.repo) as _;
    let subtitle_store: Arc<dyn SubtitleCatalogStore> = Arc::clone(&deps.repo) as _;
    let rss_seen: Arc<dyn RssSeenStore> = deps.repo;
    let alert_services = Arc::clone(&deps.services);
    let alert_acquisitions = Arc::clone(&deps.acq_repo);
    let list_services = Arc::clone(&deps.services);
    let list_managers = deps.managers;
    let list_store = deps.store;
    let list_secret_key = deps.secret_key;
    let rss_poller = Arc::new(RegistryRssPoller::new(Arc::clone(&deps.services.registry)));
    let post_import = Arc::new(
        RegistryPostImportHook::new(Arc::clone(&deps.services.registry), deps.subtitles)
            .with_dubbing(deps.dubbing),
    );
    let grab_submitter = Arc::new(AcquisitionGrabSubmitter::new(deps.acquisitions));
    let scheduler = Arc::new(
        EmbeddedArrScheduler::new(store, Arc::new(SystemClock))
            .with_subtitle_store(subtitle_store)
            .with_event_bus(Arc::clone(&deps.services.bus))
            .with_acquisitions_repo(deps.acq_repo)
            .with_file_ops(Arc::new(RealFileOps))
            .with_catalog_index(deps.catalog_index as Arc<dyn CatalogIndex>)
            .with_rss_poller(rss_poller)
            .with_rss_seen_store(rss_seen)
            .with_grab_submitter(grab_submitter)
            .with_post_import_hook(post_import)
            .with_registry(Arc::clone(&deps.services.registry))
            .with_settings(Arc::clone(&deps.services.settings)),
    );
    let gates = Arc::clone(&scheduler);
    supervisor.spawn("embedded-arr-gates", move |token| async move {
        gates.run_gates_loop(token.cancelled_owned()).await;
        Ok(())
    });
    let rss = Arc::clone(&scheduler);
    supervisor.spawn("embedded-arr-rss", move |token| async move {
        rss.run_rss_loop(token.cancelled_owned()).await;
        Ok(())
    });
    let wanted = Arc::clone(&scheduler);
    supervisor.spawn("embedded-arr-wanted", move |token| async move {
        wanted.run_wanted_loop(token.cancelled_owned()).await;
        Ok(())
    });
    let refresh = Arc::clone(&scheduler);
    supervisor.spawn("embedded-arr-refresh", move |token| async move {
        let list_token = token.clone();
        tokio::join!(
            refresh.run_metadata_refresh_loop(token.cancelled_owned()),
            super::p0_tasks::run_outside_lists_loop(
                list_token,
                list_services,
                list_managers,
                list_store,
                list_secret_key,
            ),
        );
        Ok(())
    });
    let events = Arc::clone(&scheduler);
    supervisor.spawn("embedded-arr-events", move |token| async move {
        let alert_token = token.clone();
        tokio::join!(
            events.run_acquisition_event_loop(token.cancelled_owned()),
            super::p0_tasks::run_alert_dispatcher_loop(
                alert_token,
                alert_services,
                alert_acquisitions,
            ),
        );
        Ok(())
    });
    scheduler
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use flasharr_core::{
        app::{
            dubbing::{
                DubbingBinaryResponse, DubbingClient, DubbingJsonResponse, DubbingMethod,
                DubbingService, UpdateDubbingConfig,
            },
            embedded_arr::{CatalogFile, CatalogMediaKind, CatalogMovie},
            events::EventBus,
            settings::{DubbingSettings, SettingsService},
        },
        domain::ids::AcquisitionId,
        ports::{
            subtitles::{SubtitleCandidate, SubtitlePayload, SubtitleProvider, SubtitleQuery},
            Secret,
        },
        testing::{InMemoryPluginInstanceRepo, InMemorySecretStore, InMemorySettingsRepo},
    };
    use flasharr_store::Store;

    use super::*;

    struct OrderedSubProvider {
        events: Arc<Mutex<Vec<&'static str>>>,
    }

    #[async_trait]
    impl SubtitleProvider for OrderedSubProvider {
        fn id(&self) -> &'static str {
            "ordered-mock-sub"
        }

        async fn search(
            &self,
            _query: &SubtitleQuery,
        ) -> Result<Vec<SubtitleCandidate>, CoreError> {
            self.events.lock().unwrap().push("subtitles");
            Ok(Vec::new())
        }

        async fn download(&self, _download_id: &str) -> Result<SubtitlePayload, CoreError> {
            Ok(SubtitlePayload {
                format: "srt".to_owned(),
                bytes: Vec::new(),
            })
        }
    }

    struct OrderedDubClient {
        events: Arc<Mutex<Vec<&'static str>>>,
    }

    #[async_trait]
    impl DubbingClient for OrderedDubClient {
        async fn health(
            &self,
            _base_url: &str,
            _api_key: Option<&Secret>,
            _timeout_ms: u64,
        ) -> Result<DubbingJsonResponse, CoreError> {
            Ok(DubbingJsonResponse {
                status: 200,
                body: serde_json::json!({ "status": "ok" }),
            })
        }

        async fn request_json(
            &self,
            _base_url: &str,
            _api_key: &Secret,
            _method: DubbingMethod,
            _path_and_query: &str,
            _body: Option<serde_json::Value>,
        ) -> Result<DubbingJsonResponse, CoreError> {
            self.events.lock().unwrap().push("dubbing");
            Ok(DubbingJsonResponse {
                status: 200,
                body: serde_json::json!({ "status": "queued" }),
            })
        }

        async fn request_bytes(
            &self,
            _base_url: &str,
            _api_key: &Secret,
            _path_and_query: &str,
        ) -> Result<DubbingBinaryResponse, CoreError> {
            Ok(DubbingBinaryResponse {
                status: 200,
                content_type: "application/octet-stream".to_owned(),
                bytes: Vec::new(),
            })
        }
    }

    #[tokio::test]
    async fn post_import_hook_runs_dubbing_after_subtitles() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path()).await.unwrap();
        let repo = Arc::new(SqliteEmbeddedLibraryRepo::new(store));
        let root_folder = EmbeddedCatalogStore::add_root_folder(
            repo.as_ref(),
            LibraryKind::Radarr,
            &dir.path().display().to_string(),
            1,
        )
        .await
        .unwrap();
        let quality_profile =
            EmbeddedCatalogStore::list_quality_profiles(repo.as_ref(), LibraryKind::Radarr)
                .await
                .unwrap()
                .remove(0);
        let movie = repo
            .save_movie(
                &CatalogMovie {
                    tmdb_id: 603,
                    title: "The Matrix".to_owned(),
                    root_folder_id: root_folder.id,
                    folder_path: dir.path().display().to_string(),
                    quality_profile_id: quality_profile.id,
                    ..CatalogMovie::default()
                },
                1,
            )
            .await
            .unwrap();
        let video_path = dir.path().join("The Matrix.mkv");
        let file = repo
            .register_movie_file(
                movie.id,
                &CatalogFile {
                    kind: CatalogMediaKind::Movie,
                    movie_id: Some(movie.id),
                    relative_path: "The Matrix.mkv".to_owned(),
                    absolute_path: video_path.display().to_string(),
                    size_bytes: 1024,
                    probed_json: "{}".to_owned(),
                    ..CatalogFile::default()
                },
                true,
                1,
            )
            .await
            .unwrap()
            .stored;

        let events = Arc::new(Mutex::new(Vec::new()));
        let mut subtitles = SubtitleServices::from_sqlite(
            Arc::clone(&repo),
            Arc::new(RealFileOps),
            Arc::new(SystemClock),
        );
        subtitles.providers = vec![Arc::new(OrderedSubProvider {
            events: Arc::clone(&events),
        })];
        subtitles.fallback_provider = None;

        let bus = Arc::new(EventBus::new(16, 16));
        let settings = Arc::new(
            SettingsService::new(Arc::new(InMemorySettingsRepo::new()), bus)
                .with_section::<DubbingSettings>(),
        );
        let secrets = Arc::new(InMemorySecretStore::new());
        let dubbing = Arc::new(DubbingService::new(
            settings,
            Arc::clone(&secrets) as Arc<dyn flasharr_core::ports::SecretStore>,
            repo as Arc<dyn EmbeddedCatalogStore>,
            Arc::new(OrderedDubClient {
                events: Arc::clone(&events),
            }),
            None,
        ));
        dubbing
            .update_config(UpdateDubbingConfig {
                enabled: true,
                auto_dub_enabled: true,
                api_key: Some("k-test".to_owned()),
                ..UpdateDubbingConfig::default()
            })
            .await
            .unwrap();

        let registry = Arc::new(Registry::new(
            Vec::new(),
            Arc::new(InMemoryPluginInstanceRepo::new()),
            secrets,
        ));
        let hook =
            RegistryPostImportHook::new(registry, Arc::new(subtitles)).with_dubbing(Some(dubbing));
        let ctx = PostImportContext {
            acquisition_id: AcquisitionId::new("acq-1").unwrap(),
            files: vec![file],
            languages: vec!["vi".to_owned()],
            was_upgrade: false,
        };
        hook.on_imported(&ctx).await.unwrap();

        assert_eq!(*events.lock().unwrap(), vec!["subtitles", "dubbing"]);
        // Default dubarr_auto_subtitle_fallback is false -> DubarrSubtitleProvider omitted on post-import.
        assert_eq!(hook.resolve_subtitle_providers(false).len(), 1);
        assert_eq!(hook.resolve_subtitle_providers(true).len(), 2);
    }
}
