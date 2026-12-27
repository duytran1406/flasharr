//! Embedded Bazarr-lite HTTP API routes (`KR4.2`, `KR4.3`, `adr/0020`).
//!
//! Routes (all authenticated behind `require_session`, never in `PUBLIC_ROUTES`):
//! - `GET  /api/subtitles/file/:file_id`  inspect embedded media tracks + stored subtitles
//! - `POST /api/subtitles/search`         interactive multi-provider search & deterministic scoring
//! - `POST /api/subtitles/download`       download, validate, normalize UTF-8 & write sidecar
//! - `POST /api/subtitles/auto/:file_id`  embedded-first check + auto-fetch missing `vi`/`en` sidecars

use std::{path::Path, sync::Arc};

use axum::{body::Bytes, extract::State, Json};
use flasharr_core::{
    app::{
        embedded_arr::{CatalogEpisode, CatalogFile, EmbeddedCatalogStore},
        subtitles::{DubarrSubtitleProvider, EnsureSubtitlesOptions, SubtitleService},
    },
    domain::{
        media::{ExternalIds, MediaKind, MediaRef},
        media_probe::{self, MediaProbeReport},
        CoreError,
    },
    ports::{
        subtitles::{
            normalize_subtitle_languages, SidecarWriter, StagingSidecarWriter, SubtitleCandidate,
            SubtitleCatalogStore, SubtitleLang, SubtitleProvider, SubtitleQuery,
        },
        Clock, FileOps,
    },
};
use flasharr_providers::subtitles::{subtitle_provider_from_instance, PodnapisiClient};
use flasharr_store::{SqliteEmbeddedLibraryRepo, Store};

use crate::{
    bootstrap::system::SystemClock,
    http::{
        dto::subtitles::{
            FileMediaTracksResponse, SubtitleAutoRequest, SubtitleCandidateDto,
            SubtitleDownloadRequest, SubtitleEnsureOutcomeDto, SubtitleRecordDto,
            SubtitleSearchRequest,
        },
        error::ApiError,
        extract::{ApiJson, ApiPath},
        state::AppState,
    },
    infra::RealFileOps,
};

/// Shared Embedded Bazarr-lite dependencies attached to [`AppState::subtitles`].
#[derive(Clone)]
pub struct SubtitleServices {
    pub catalog: Arc<dyn EmbeddedCatalogStore>,
    pub subtitle_store: Arc<dyn SubtitleCatalogStore>,
    pub files: Arc<dyn FileOps>,
    pub sidecar_writer: Arc<dyn SidecarWriter>,
    pub clock: Arc<dyn Clock>,
    /// Optional explicit providers (e.g. unit-test fakes) queried alongside `Registry`.
    pub providers: Vec<Arc<dyn SubtitleProvider>>,
    /// Built-in zero-API-key fallback provider ([`PodnapisiClient`]) used when no
    /// `subtitle_provider` plugin instances are configured in `Registry`.
    pub fallback_provider: Option<Arc<dyn SubtitleProvider>>,
}

impl SubtitleServices {
    /// Builds [`SubtitleServices`] with [`StagingSidecarWriter`] and the built-in
    /// zero-key [`PodnapisiClient`] fallback.
    pub fn new(
        catalog: Arc<dyn EmbeddedCatalogStore>,
        subtitle_store: Arc<dyn SubtitleCatalogStore>,
        files: Arc<dyn FileOps>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        let fallback_provider = PodnapisiClient::default_client()
            .ok()
            .map(|client| Arc::new(client) as Arc<dyn SubtitleProvider>);
        Self {
            catalog,
            subtitle_store,
            files,
            sidecar_writer: Arc::new(StagingSidecarWriter),
            clock,
            providers: Vec::new(),
            fallback_provider,
        }
    }

    /// Builds [`SubtitleServices`] backed by a shared [`SqliteEmbeddedLibraryRepo`].
    pub fn from_sqlite(
        repo: Arc<SqliteEmbeddedLibraryRepo>,
        files: Arc<dyn FileOps>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        let catalog: Arc<dyn EmbeddedCatalogStore> = Arc::clone(&repo) as _;
        let subtitle_store: Arc<dyn SubtitleCatalogStore> = repo;
        Self::new(catalog, subtitle_store, files, clock)
    }

    /// Production convenience constructor from an open SQLite [`Store`],
    /// [`RealFileOps`], and [`SystemClock`].
    pub fn from_store(store: &Store) -> Self {
        let repo = Arc::new(SqliteEmbeddedLibraryRepo::new(store.clone()));
        Self::from_sqlite(repo, Arc::new(RealFileOps), Arc::new(SystemClock))
    }

    /// Overrides the [`SidecarWriter`] implementation (e.g. for in-memory unit tests).
    #[must_use]
    pub fn with_sidecar_writer(mut self, writer: Arc<dyn SidecarWriter>) -> Self {
        self.sidecar_writer = writer;
        self
    }

    /// Attaches explicit [`SubtitleProvider`] instances queried alongside `Registry`.
    #[must_use]
    pub fn with_providers(mut self, providers: Vec<Arc<dyn SubtitleProvider>>) -> Self {
        self.providers = providers;
        self
    }

    /// Overrides or disables (`None`) the zero-key fallback [`SubtitleProvider`].
    #[must_use]
    pub fn with_fallback_provider(mut self, fallback: Option<Arc<dyn SubtitleProvider>>) -> Self {
        self.fallback_provider = fallback;
        self
    }
}

/// Resolves active [`SubtitleProvider`] instances from `Registry`
/// (`PluginInstance::extensions["subtitle_provider"]`), appends explicit
/// [`SubtitleServices::providers`], and falls back to the zero-key
/// [`PodnapisiClient`] when no subtitle plugins are configured.
pub fn resolve_subtitle_providers(
    state: &AppState,
    sub: &SubtitleServices,
) -> Vec<Arc<dyn SubtitleProvider>> {
    let mut active: Vec<Arc<dyn SubtitleProvider>> = state
        .config
        .as_ref()
        .map(|cfg| {
            cfg.registry
                .instances()
                .iter()
                .filter_map(|live| subtitle_provider_from_instance(&live.instance))
                .collect()
        })
        .unwrap_or_default();

    active.extend(sub.providers.iter().cloned());

    if active.is_empty() {
        if let Some(fallback) = &sub.fallback_provider {
            active.push(Arc::clone(fallback));
        }
    }
    if let Some(dubbing) = &state.dubbing {
        active.push(Arc::new(DubarrSubtitleProvider::new(Arc::clone(dubbing))));
    }
    active
}

fn build_subtitle_service(state: &AppState, sub: &SubtitleServices) -> SubtitleService {
    let providers = resolve_subtitle_providers(state, sub);
    SubtitleService::new(
        Arc::clone(&sub.catalog),
        Arc::clone(&sub.files),
        providers,
        Arc::clone(&sub.clock),
    )
    .with_subtitle_store(Arc::clone(&sub.subtitle_store))
    .with_sidecar_writer(Arc::clone(&sub.sidecar_writer))
}

/// `GET /api/subtitles/file/:file_id`: returns parsed `probed_json` media tracks
/// plus stored `library_subtitles` sidecar and embedded rows.
pub async fn file_tracks(
    State(state): State<AppState>,
    ApiPath(file_id): ApiPath<i64>,
) -> Result<Json<FileMediaTracksResponse>, ApiError> {
    let sub = state.subtitles()?;
    let file = sub
        .catalog
        .get_file(file_id)
        .await?
        .ok_or_else(|| CoreError::not_found(format!("Catalog file {file_id} not found.")))?;
    let probe = load_file_probe(&file).await;
    let subtitles = sub.subtitle_store.list_subtitles_for_file(file_id).await?;
    Ok(Json(FileMediaTracksResponse {
        file_id: file.id,
        relative_path: file.relative_path,
        size_bytes: file.size_bytes,
        quality_name: file.quality_name,
        probe: probe.into(),
        subtitles: subtitles.into_iter().map(SubtitleRecordDto::from).collect(),
    }))
}

/// `POST /api/subtitles/search`: interactive subtitle search across active
/// `Registry` providers (or built-in zero-key `PodnapisiClient` fallback).
pub async fn search(
    State(state): State<AppState>,
    ApiJson(req): ApiJson<SubtitleSearchRequest>,
) -> Result<Json<Vec<SubtitleCandidateDto>>, ApiError> {
    let sub = state.subtitles()?;
    let service = build_subtitle_service(&state, sub);
    let query = build_search_query(sub, &service, &req).await?;
    let excluded = req.exclude_providers.as_deref().unwrap_or(&[]);
    let scored = service
        .search_candidates_with_exclusions(&query, excluded)
        .await?;
    Ok(Json(
        scored.into_iter().map(SubtitleCandidateDto::from).collect(),
    ))
}

/// `POST /api/subtitles/download`: downloads a chosen candidate, normalizes UTF-8,
/// writes `<video_stem>.<lang>.<ext>`, persists in `library_subtitles`, and returns
/// [`SubtitleRecordDto`].
pub async fn download(
    State(state): State<AppState>,
    ApiJson(req): ApiJson<SubtitleDownloadRequest>,
) -> Result<Json<SubtitleRecordDto>, ApiError> {
    let sub = state.subtitles()?;
    let candidate = candidate_from_download_request(&req)?;
    let service = build_subtitle_service(&state, sub);
    let record = service.download_candidate(req.file_id, &candidate).await?;
    Ok(Json(SubtitleRecordDto::from(record)))
}

/// `POST /api/subtitles/auto/:file_id`: checks embedded MKV/MP4 tracks and existing
/// sidecars first (unless `force == true`), then auto-downloads missing `vi`/`en`
/// sidecars and returns per-language [`SubtitleEnsureOutcomeDto`]s.
pub async fn auto_ensure(
    State(state): State<AppState>,
    ApiPath(file_id): ApiPath<i64>,
    body: Bytes,
) -> Result<Json<Vec<SubtitleEnsureOutcomeDto>>, ApiError> {
    let req = parse_optional_auto_request(&body)?;
    let sub = state.subtitles()?;
    let languages = match req.languages {
        Some(raw) if !raw.is_empty() => resolve_requested_languages(&raw)?,
        _ => SubtitleLang::default_codes(),
    };
    let options = EnsureSubtitlesOptions {
        languages,
        include_hearing_impaired: req.include_hearing_impaired.unwrap_or(false),
        force: req.force.unwrap_or(false),
        probe_override: None,
    };
    let service = build_subtitle_service(&state, sub);
    let report = service.ensure_subtitles_for_file(file_id, &options).await?;
    Ok(Json(
        report
            .outcomes
            .into_iter()
            .map(SubtitleEnsureOutcomeDto::from)
            .collect(),
    ))
}

async fn load_file_probe(file: &CatalogFile) -> MediaProbeReport {
    let raw = file.probed_json.trim();
    if !raw.is_empty() && raw != "{}" {
        if let Ok(parsed) = serde_json::from_str::<MediaProbeReport>(raw) {
            return parsed;
        }
    }
    if file.absolute_path.trim().is_empty() {
        return MediaProbeReport::default();
    }
    let path = file.absolute_path.clone();
    tokio::task::spawn_blocking(move || media_probe::probe_path(Path::new(&path)).ok())
        .await
        .ok()
        .flatten()
        .unwrap_or_default()
}

fn parse_optional_auto_request(body: &Bytes) -> Result<SubtitleAutoRequest, ApiError> {
    let trimmed = trim_ascii_whitespace(body);
    if trimmed.is_empty() {
        return Ok(SubtitleAutoRequest::default());
    }
    serde_json::from_slice::<SubtitleAutoRequest>(trimmed)
        .map_err(|err| ApiError::bad_request(format!("Invalid JSON body: {err}")))
}

fn trim_ascii_whitespace(bytes: &[u8]) -> &[u8] {
    let start = bytes
        .iter()
        .position(|b| !b.is_ascii_whitespace())
        .unwrap_or(bytes.len());
    let end = bytes
        .iter()
        .rposition(|b| !b.is_ascii_whitespace())
        .map_or(start, |idx| idx + 1);
    &bytes[start..end]
}

fn resolve_requested_languages(requested: &[String]) -> Result<Vec<String>, CoreError> {
    if requested.is_empty() {
        return Ok(SubtitleLang::default_codes());
    }
    let normalized = normalize_subtitle_languages(requested);
    if normalized.is_empty() {
        return Err(CoreError::invalid(
            "No valid ISO subtitle language codes were provided.",
        ));
    }
    Ok(normalized)
}

async fn build_search_query(
    sub: &SubtitleServices,
    service: &SubtitleService,
    req: &SubtitleSearchRequest,
) -> Result<SubtitleQuery, CoreError> {
    let languages = resolve_requested_languages(&req.languages)?;
    let include_hi = req.include_hearing_impaired.unwrap_or(false);

    if let Some(file_id) = req.file_id {
        let (_, mut query) = service
            .build_query_for_file(file_id, &languages, include_hi)
            .await?;
        if let Some(season) = req.season {
            query.season = Some(season);
        }
        if let Some(episode) = req.episode {
            query.episode = Some(episode);
        }
        return Ok(query);
    }
    if let Some(movie_id) = req.movie_id {
        return build_movie_search_query(sub, movie_id, languages, include_hi).await;
    }
    if let Some(series_id) = req.series_id {
        return build_series_search_query(
            sub,
            series_id,
            req.season,
            req.episode,
            languages,
            include_hi,
        )
        .await;
    }
    Err(CoreError::invalid(
        "Subtitle search requires one of file_id, movie_id, or series_id.",
    ))
}

async fn build_movie_search_query(
    sub: &SubtitleServices,
    movie_id: i64,
    languages: Vec<String>,
    include_hearing_impaired: bool,
) -> Result<SubtitleQuery, CoreError> {
    let movie = sub
        .catalog
        .get_movie(movie_id)
        .await?
        .ok_or_else(|| CoreError::not_found(format!("Catalog movie {movie_id} not found.")))?;
    let files = sub.catalog.list_files_for_movie(movie_id).await?;
    let (release_name, file_size_bytes) = file_hint(files.first());
    let video_path = files.first().map(|f| f.absolute_path.clone());
    let tmdb_id = Some(movie.tmdb_id).filter(|&id| id > 0);
    let imdb_id = movie.imdb_id.clone();

    Ok(SubtitleQuery {
        media: MediaRef {
            kind: MediaKind::Movie,
            ids: ExternalIds {
                tmdb: tmdb_id,
                tvdb: None,
                imdb: imdb_id.clone(),
            },
            title: movie.title.clone(),
            year: movie.year,
        },
        title: movie.title,
        year: movie.year,
        imdb_id,
        tmdb_id,
        season: None,
        episode: None,
        release_name,
        file_size_bytes,
        languages,
        include_hearing_impaired,
        video_path,
    })
}

async fn build_series_search_query(
    sub: &SubtitleServices,
    series_id: i64,
    season: Option<u32>,
    episode: Option<u32>,
    languages: Vec<String>,
    include_hearing_impaired: bool,
) -> Result<SubtitleQuery, CoreError> {
    let series =
        sub.catalog.get_series(series_id).await?.ok_or_else(|| {
            CoreError::not_found(format!("Catalog series {series_id} not found."))
        })?;
    let matched_file = find_episode_file(sub, series_id, season, episode).await?;
    let (release_name, file_size_bytes) = file_hint(matched_file.as_ref());
    let video_path = matched_file.as_ref().map(|f| f.absolute_path.clone());
    let tvdb_id = Some(series.tvdb_id).filter(|&id| id > 0);
    let imdb_id = series.imdb_id.clone();

    Ok(SubtitleQuery {
        media: MediaRef {
            kind: MediaKind::Series,
            ids: ExternalIds {
                tmdb: series.tmdb_id,
                tvdb: tvdb_id,
                imdb: imdb_id.clone(),
            },
            title: series.title.clone(),
            year: series.year,
        },
        title: series.title,
        year: series.year,
        imdb_id,
        tmdb_id: series.tmdb_id,
        season,
        episode,
        release_name,
        file_size_bytes,
        languages,
        include_hearing_impaired,
        video_path,
    })
}

async fn find_episode_file(
    sub: &SubtitleServices,
    series_id: i64,
    season: Option<u32>,
    episode: Option<u32>,
) -> Result<Option<CatalogFile>, CoreError> {
    let (Some(s), Some(e)) = (season, episode) else {
        return Ok(None);
    };
    let episodes: Vec<CatalogEpisode> = sub.catalog.list_episodes(series_id).await?;
    let Some(file_id) = episodes
        .into_iter()
        .find(|ep| ep.season_number == s && ep.episode_number == e)
        .and_then(|ep| ep.file_id)
    else {
        return Ok(None);
    };
    sub.catalog.get_file(file_id).await
}

fn file_hint(file: Option<&CatalogFile>) -> (Option<String>, Option<u64>) {
    let Some(f) = file else {
        return (None, None);
    };
    let release = f
        .original_release
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .or_else(|| {
            Path::new(&f.absolute_path)
                .file_stem()
                .and_then(|s| s.to_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
        });
    let size = u64::try_from(f.size_bytes).ok().filter(|&s| s > 0);
    (release, size)
}

fn candidate_from_download_request(
    req: &SubtitleDownloadRequest,
) -> Result<SubtitleCandidate, CoreError> {
    let provider = req.provider.trim();
    if provider.is_empty() {
        return Err(CoreError::invalid("provider must not be empty."));
    }
    let download_id = req.download_id.trim();
    if download_id.is_empty() {
        return Err(CoreError::invalid("download_id must not be empty."));
    }
    let language = req.language.trim();
    if language.is_empty() {
        return Err(CoreError::invalid("language must not be empty."));
    }
    let format = req
        .format
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("srt")
        .to_owned();
    let release_name = req
        .release_name
        .as_deref()
        .map(str::trim)
        .unwrap_or("")
        .to_owned();

    Ok(SubtitleCandidate {
        provider: provider.to_owned(),
        download_id: download_id.to_owned(),
        language: language.to_owned(),
        release_name,
        format,
        hearing_impaired: req.hearing_impaired.unwrap_or(false),
        forced: req.forced.unwrap_or(false),
        download_count: req.download_count.unwrap_or(0),
        hash_matched: req.hash_matched.unwrap_or(false),
    })
}

#[cfg(test)]
mod tests {
    use std::{path::PathBuf, sync::Arc};

    use async_trait::async_trait;
    use axum::{
        body::{to_bytes, Body},
        http::{header, Method, Request, StatusCode},
        routing::get,
        Router,
    };
    use flasharr_core::{
        app::{
            embedded_arr::{
                CatalogEpisode, CatalogFile, CatalogMediaKind, CatalogMovie, CatalogSeason,
                CatalogSeries, EmbeddedCatalogStore,
            },
            events::EventBus,
            plugins::{
                HealthMonitor, InstanceConfig, PluginDescriptor, PluginFactory, PluginInstance,
                PluginService, PluginServiceParts,
            },
            registry::Registry,
            settings::SettingsService,
        },
        domain::{
            media_probe::{
                AudioTrackInfo, ContainerFormat, MediaProbeReport, SubtitleTrackInfo,
                VideoTrackInfo,
            },
            time::Timestamp,
            CoreError,
        },
        ports::{
            subtitles::{
                testing_fakes::FakeSubtitleProvider, CatalogSubtitleRecord, SubtitleCandidate,
                SubtitleCatalogStore, SubtitlePayload, SubtitleProvider,
                SUBTITLE_PROVIDER_EXTENSION,
            },
            LibraryKind, PluginInstanceRecord, PluginInstanceRepo, ProviderHealth, ProviderStatus,
        },
        testing::FakeClock,
    };
    use flasharr_providers::subtitles::{podnapisi_descriptor, PodnapisiClient};
    use flasharr_store::{
        SecretKey, SqliteEmbeddedLibraryRepo, SqlitePluginInstanceRepo, SqliteSecretStore,
        SqliteSettingsRepo, Store,
    };
    use serde::de::DeserializeOwned;
    use serde_json::{json, Value};
    use tempfile::TempDir;
    use tower::ServiceExt;

    use super::*;
    use crate::{
        bootstrap::system::RandomIds,
        http::{
            api_router,
            auth_layer::{SessionUser, SessionValidator},
            dto::subtitles::ContainerFormatDto,
            routes::testing as route_testing,
            state::{ConfigServices, EVENT_CHANNEL_CAPACITY, EVENT_RING_CAPACITY},
        },
    };

    const VALID_COOKIE: &str = "flasharr_session=valid-test-token";

    struct AcceptTestSession;

    #[async_trait]
    impl SessionValidator for AcceptTestSession {
        async fn validate(&self, token: &str) -> Option<SessionUser> {
            (token == "valid-test-token").then_some(SessionUser {
                user_id: 1,
                role: flasharr_core::ports::UserRole::Admin,
            })
        }
    }

    struct AlwaysHealthy;

    #[async_trait]
    impl ProviderHealth for AlwaysHealthy {
        async fn check(&self) -> ProviderStatus {
            ProviderStatus {
                healthy: true,
                message: "ok".to_owned(),
                latency_ms: Some(1),
            }
        }
    }

    struct StaticSubtitleFactory {
        provider: Arc<dyn SubtitleProvider>,
    }

    impl PluginFactory for StaticSubtitleFactory {
        fn build(&self, _config: &InstanceConfig) -> Result<PluginInstance, CoreError> {
            let mut instance = PluginInstance::health_only(Arc::new(AlwaysHealthy));
            let ext: Arc<dyn SubtitleProvider> = Arc::clone(&self.provider);
            instance
                .extensions
                .insert(SUBTITLE_PROVIDER_EXTENSION.to_owned(), Arc::new(ext));
            Ok(instance)
        }
    }

    struct TestHarness {
        _dir: TempDir,
        movies_dir: PathBuf,
        tv_dir: PathBuf,
        store: Store,
        catalog: Arc<dyn EmbeddedCatalogStore>,
        subtitle_store: Arc<dyn SubtitleCatalogStore>,
        state: AppState,
    }

    async fn build_harness(
        descriptors: Vec<PluginDescriptor>,
        fallback: Option<Arc<dyn SubtitleProvider>>,
    ) -> TestHarness {
        let dir = TempDir::new().unwrap();
        let movies_dir = dir.path().join("movies");
        let tv_dir = dir.path().join("tv");
        std::fs::create_dir_all(&movies_dir).unwrap();
        std::fs::create_dir_all(&tv_dir).unwrap();

        let store = Store::open(dir.path()).await.unwrap();
        let key = SecretKey::load(dir.path()).unwrap();
        let clock = Arc::new(FakeClock::new(Timestamp(1_700_000_000_000)));
        let config = build_test_config(&store, key, descriptors, Arc::clone(&clock)).await;
        let repo = Arc::new(SqliteEmbeddedLibraryRepo::new(store.clone()));
        let catalog: Arc<dyn EmbeddedCatalogStore> = Arc::clone(&repo) as _;
        let subtitle_store: Arc<dyn SubtitleCatalogStore> = Arc::clone(&repo) as _;
        let sub_services = Arc::new(
            SubtitleServices::from_sqlite(repo, Arc::new(RealFileOps), clock)
                .with_fallback_provider(fallback),
        );
        let state = AppState::new(Arc::new(AcceptTestSession), Vec::new())
            .with_config(config)
            .with_subtitles(sub_services);

        TestHarness {
            _dir: dir,
            movies_dir,
            tv_dir,
            store,
            catalog,
            subtitle_store,
            state,
        }
    }

    async fn build_test_config(
        store: &Store,
        key: SecretKey,
        descriptors: Vec<PluginDescriptor>,
        clock: Arc<FakeClock>,
    ) -> Arc<ConfigServices> {
        let bus = Arc::new(EventBus::new(EVENT_RING_CAPACITY, EVENT_CHANNEL_CAPACITY));
        let instance_repo = Arc::new(SqlitePluginInstanceRepo::new(store.clone()));
        let secrets = Arc::new(SqliteSecretStore::new(store.clone(), key));
        let registry = Arc::new(Registry::new(
            descriptors,
            Arc::clone(&instance_repo) as _,
            Arc::clone(&secrets) as _,
        ));
        let health = Arc::new(HealthMonitor::new(
            Arc::clone(&registry),
            Arc::clone(&bus),
            Arc::clone(&clock) as _,
        ));
        let plugins = Arc::new(PluginService::new(PluginServiceParts {
            registry: Arc::clone(&registry),
            repo: instance_repo,
            secrets: Arc::clone(&secrets) as _,
            bus: Arc::clone(&bus),
            clock: clock as _,
            ids: Arc::new(RandomIds),
            health: Arc::clone(&health),
        }));
        let settings = Arc::new(SettingsService::new(
            Arc::new(SqliteSettingsRepo::new(store.clone())),
            Arc::clone(&bus),
        ));
        Arc::new(ConfigServices {
            settings,
            plugins,
            health,
            secrets: secrets as _,
            bus,
            registry,
        })
    }

    async fn seed_movie_file(
        harness: &TestHarness,
        probe: &MediaProbeReport,
        release_name: &str,
    ) -> (CatalogMovie, CatalogFile, PathBuf) {
        let rf = harness
            .catalog
            .add_root_folder(
                LibraryKind::Radarr,
                &harness.movies_dir.to_string_lossy(),
                1_000,
            )
            .await
            .unwrap();
        let movie_folder = harness.movies_dir.join("Inception (2010)");
        std::fs::create_dir_all(&movie_folder).unwrap();
        let video_path = movie_folder.join("Inception (2010).mkv");
        std::fs::write(&video_path, b"synthetic-mkv-placeholder").unwrap();

        let movie = harness
            .catalog
            .save_movie(
                &CatalogMovie {
                    tmdb_id: 27_205,
                    imdb_id: Some("tt1375666".to_owned()),
                    title: "Inception".to_owned(),
                    title_folded: "inception".to_owned(),
                    year: Some(2010),
                    status: "released".to_owned(),
                    minimum_availability: "released".to_owned(),
                    root_folder_id: rf.id,
                    folder_path: movie_folder.to_string_lossy().into_owned(),
                    quality_profile_id: 1,
                    monitored: true,
                    ..CatalogMovie::default()
                },
                1_000,
            )
            .await
            .unwrap();

        let swap = harness
            .catalog
            .register_movie_file(
                movie.id,
                &CatalogFile {
                    kind: CatalogMediaKind::Movie,
                    relative_path: "Inception (2010).mkv".to_owned(),
                    absolute_path: video_path.to_string_lossy().into_owned(),
                    size_bytes: 2_500_000_000,
                    quality_name: "BluRay-2160p".to_owned(),
                    quality_score: 170,
                    original_release: Some(release_name.to_owned()),
                    placed_kind: "hardlink".to_owned(),
                    probed_json: serde_json::to_string(probe).unwrap(),
                    ..CatalogFile::default()
                },
                true,
                1_000,
            )
            .await
            .unwrap();
        (movie, swap.stored, video_path)
    }

    async fn register_fake_subtitle_plugin(harness: &TestHarness, plugin_id: &'static str) {
        let plugin_repo = SqlitePluginInstanceRepo::new(harness.store.clone());
        PluginInstanceRepo::upsert(
            &plugin_repo,
            &PluginInstanceRecord {
                id: format!("{plugin_id}-inst-1"),
                plugin: plugin_id.to_owned(),
                name: format!("Test {plugin_id}"),
                enabled: true,
                settings_json: "{}".to_owned(),
                created_at: Timestamp(1_000),
                updated_at: Timestamp(1_000),
            },
        )
        .await
        .unwrap();
        harness
            .state
            .config
            .as_ref()
            .unwrap()
            .registry
            .load_all()
            .await
            .unwrap();
    }

    fn fake_provider_descriptor(
        plugin: &'static str,
        provider: Arc<FakeSubtitleProvider>,
    ) -> PluginDescriptor {
        PluginDescriptor {
            plugin,
            name: "Fake Subtitle Provider",
            ports: Vec::new(),
            fields: Vec::new(),
            factory: Arc::new(StaticSubtitleFactory { provider }),
        }
    }

    async fn authed_json<T: DeserializeOwned>(
        state: AppState,
        method: Method,
        uri: &str,
        payload: Option<Value>,
    ) -> (StatusCode, T) {
        let mut builder = Request::builder()
            .method(method)
            .uri(uri)
            .header(header::COOKIE, VALID_COOKIE);
        let body = match payload {
            Some(val) => {
                builder = builder.header(header::CONTENT_TYPE, "application/json");
                Body::from(serde_json::to_vec(&val).unwrap())
            }
            None => Body::empty(),
        };
        let response = api_router(state)
            .oneshot(builder.body(body).unwrap())
            .await
            .unwrap();
        let status = response.status();
        let bytes = to_bytes(response.into_body(), 1024 * 1024).await.unwrap();
        let parsed = serde_json::from_slice::<T>(&bytes).unwrap_or_else(|err| {
            panic!(
                "failed decoding response ({status}): {err}; body={}",
                String::from_utf8_lossy(&bytes)
            )
        });
        (status, parsed)
    }

    fn sample_dolby_vision_probe() -> MediaProbeReport {
        MediaProbeReport {
            container: ContainerFormat::Matroska,
            video_tracks: vec![VideoTrackInfo {
                codec: "HEVC".to_owned(),
                width: 3840,
                height: 2160,
                hdr_hint: Some("DolbyVision".to_owned()),
            }],
            audio_tracks: vec![AudioTrackInfo {
                codec: "TrueHD".to_owned(),
                channels: Some(8),
                language: Some("eng".to_owned()),
                title: Some("English Atmos 7.1".to_owned()),
            }],
            subtitle_tracks: vec![SubtitleTrackInfo {
                codec: "SRT".to_owned(),
                language: Some("eng".to_owned()),
                title: Some("English".to_owned()),
                forced: false,
                hearing_impaired: false,
            }],
        }
    }

    #[tokio::test]
    async fn auth_guard_rejects_unauthenticated_calls_on_all_four_subtitle_routes() {
        let cases = [
            (Method::GET, "/api/subtitles/file/1"),
            (Method::POST, "/api/subtitles/search"),
            (Method::POST, "/api/subtitles/download"),
            (Method::POST, "/api/subtitles/auto/1"),
        ];
        for (method, path) in cases {
            let (status, body) = route_testing::call(method.clone(), path).await;
            assert_eq!(status, StatusCode::UNAUTHORIZED, "{method} {path}");
            assert_eq!(
                body["error"]["code"], "session_required",
                "{method} {path} must require authentication"
            );
        }
    }

    #[tokio::test]
    async fn get_file_tracks_returns_parsed_media_probe_and_stored_subtitles() {
        let harness = build_harness(Vec::new(), None).await;
        let probe = sample_dolby_vision_probe();
        let (_, file, video_path) = seed_movie_file(
            &harness,
            &probe,
            "Inception.2010.2160p.BluRay.HEVC-FRAMeSToR",
        )
        .await;
        let sidecar_path = video_path.with_file_name("Inception (2010).vi.srt");
        harness
            .subtitle_store
            .upsert_subtitle(
                &CatalogSubtitleRecord {
                    id: 0,
                    file_id: file.id,
                    language: "vi".to_owned(),
                    format: "srt".to_owned(),
                    path: Some(sidecar_path.to_string_lossy().into_owned()),
                    provider: Some("subdl".to_owned()),
                    score: 175,
                    hearing_impaired: false,
                    forced: false,
                    created_at: 2_000,
                },
                2_000,
            )
            .await
            .unwrap();

        let (status, resp): (_, FileMediaTracksResponse) = authed_json(
            harness.state.clone(),
            Method::GET,
            &format!("/api/subtitles/file/{}", file.id),
            None,
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(resp.file_id, file.id);
        assert_eq!(resp.probe.container, ContainerFormatDto::Matroska);
        assert_eq!(resp.probe.video_tracks[0].codec, "HEVC");
        assert_eq!(
            resp.probe.video_tracks[0].hdr_hint.as_deref(),
            Some("DolbyVision")
        );
        assert_eq!(resp.probe.audio_tracks[0].channels, Some(8));
        assert_eq!(
            resp.probe.subtitle_tracks[0].language.as_deref(),
            Some("eng")
        );
        assert_eq!(resp.subtitles.len(), 2);
        assert!(resp
            .subtitles
            .iter()
            .any(|s| s.language == "en" && s.format == "embedded"));
        assert!(resp.subtitles.iter().any(|s| s.language == "vi"
            && s.format == "srt"
            && s.provider.as_deref() == Some("subdl")));

        let (missing_status, missing_err): (_, Value) = authed_json(
            harness.state,
            Method::GET,
            "/api/subtitles/file/99999",
            None,
        )
        .await;
        assert_eq!(missing_status, StatusCode::NOT_FOUND);
        assert_eq!(missing_err["error"]["code"], "not_found");
    }

    #[tokio::test]
    async fn post_search_queries_registry_plugin_by_file_movie_and_series() {
        let fake = Arc::new(FakeSubtitleProvider::new("subdl"));
        fake.add_candidate(SubtitleCandidate {
            provider: "subdl".to_owned(),
            download_id: "vi-best".to_owned(),
            language: "Vietnamese".to_owned(),
            release_name: "Inception.2010.2160p.BluRay.HEVC-FRAMeSToR".to_owned(),
            format: "srt".to_owned(),
            hearing_impaired: false,
            forced: false,
            download_count: 1_500,
            hash_matched: true,
        });
        fake.add_candidate(SubtitleCandidate {
            provider: "subdl".to_owned(),
            download_id: "en-web".to_owned(),
            language: "eng".to_owned(),
            release_name: "Inception.2010.1080p.WEB-DL".to_owned(),
            format: "srt".to_owned(),
            hearing_impaired: false,
            forced: false,
            download_count: 200,
            hash_matched: false,
        });

        let harness = build_harness(
            vec![fake_provider_descriptor("subdl", Arc::clone(&fake))],
            None,
        )
        .await;
        register_fake_subtitle_plugin(&harness, "subdl").await;

        let (movie, file, _) = seed_movie_file(
            &harness,
            &MediaProbeReport::default(),
            "Inception.2010.2160p.BluRay.HEVC-FRAMeSToR",
        )
        .await;

        let (status, by_file): (_, Vec<SubtitleCandidateDto>) = authed_json(
            harness.state.clone(),
            Method::POST,
            "/api/subtitles/search",
            Some(json!({ "file_id": file.id })),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(by_file.len(), 2);
        assert_eq!(by_file[0].download_id, "vi-best");
        assert_eq!(by_file[0].language, "vi");
        assert_eq!(by_file[0].provider, "subdl");
        assert!(by_file[0].score > by_file[1].score);
        assert_eq!(
            fake.search_queries()[0].languages,
            vec!["vi".to_owned(), "en".to_owned()]
        );

        let (movie_status, by_movie): (_, Vec<SubtitleCandidateDto>) = authed_json(
            harness.state.clone(),
            Method::POST,
            "/api/subtitles/search",
            Some(json!({ "movie_id": movie.id, "languages": ["vi"] })),
        )
        .await;
        assert_eq!(movie_status, StatusCode::OK);
        assert_eq!(by_movie.len(), 1);
        assert_eq!(by_movie[0].language, "vi");

        seed_and_assert_series_search(&harness, &fake).await;
    }

    async fn seed_and_assert_series_search(
        harness: &TestHarness,
        fake: &Arc<FakeSubtitleProvider>,
    ) {
        fake.add_candidate(SubtitleCandidate {
            provider: "subdl".to_owned(),
            download_id: "ep-vi-s01e02".to_owned(),
            language: "vi".to_owned(),
            release_name: "Severance.S01E02.1080p.WEB-DL-NTb".to_owned(),
            format: "srt".to_owned(),
            hearing_impaired: false,
            forced: false,
            download_count: 800,
            hash_matched: false,
        });
        let rf = harness
            .catalog
            .add_root_folder(
                LibraryKind::Sonarr,
                &harness.tv_dir.to_string_lossy(),
                1_000,
            )
            .await
            .unwrap();
        let series = harness
            .catalog
            .insert_series(
                &CatalogSeries {
                    tvdb_id: 371_980,
                    tmdb_id: Some(95_396),
                    title: "Severance".to_owned(),
                    title_folded: "severance".to_owned(),
                    year: Some(2022),
                    series_type: "standard".to_owned(),
                    status: "continuing".to_owned(),
                    root_folder_id: rf.id,
                    folder_path: harness.tv_dir.join("Severance").to_string_lossy().into(),
                    season_folder: true,
                    quality_profile_id: 1,
                    monitored: true,
                    ..CatalogSeries::default()
                },
                &[CatalogSeason {
                    series_id: 0,
                    season_number: 1,
                    monitored: true,
                    ..CatalogSeason::default()
                }],
                &[CatalogEpisode {
                    season_number: 1,
                    episode_number: 2,
                    title: "Half Loop".to_owned(),
                    monitored: true,
                    ..CatalogEpisode::default()
                }],
                1_000,
            )
            .await
            .unwrap();

        let (status, by_series): (_, Vec<SubtitleCandidateDto>) = authed_json(
            harness.state.clone(),
            Method::POST,
            "/api/subtitles/search",
            Some(json!({
                "series_id": series.id,
                "season": 1,
                "episode": 2,
                "languages": ["vi"]
            })),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert!(by_series.iter().any(|c| c.download_id == "ep-vi-s01e02"));
    }

    #[tokio::test]
    async fn post_search_falls_back_to_zero_key_podnapisi_when_no_plugins_configured() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base_url = format!("http://{}", listener.local_addr().unwrap());
        let xml = r#"<?xml version="1.0" encoding="utf-8"?>
            <results>
                <subtitle>
                    <pid>pod-vi-101</pid>
                    <title>Inception</title>
                    <year>2010</year>
                    <release>Inception.2010.2160p.BluRay.HEVC-FRAMeSToR</release>
                    <languageName>Vietnamese</languageName>
                    <flags></flags>
                    <downloads>950</downloads>
                </subtitle>
            </results>"#;
        let app = Router::new().route("/subtitles/search/old", get(move || async move { xml }));
        tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });

        let fallback =
            Arc::new(PodnapisiClient::new(&base_url).unwrap()) as Arc<dyn SubtitleProvider>;
        let harness = build_harness(vec![podnapisi_descriptor()], Some(fallback)).await;
        let (_, file, _) = seed_movie_file(
            &harness,
            &MediaProbeReport::default(),
            "Inception.2010.2160p.BluRay.HEVC-FRAMeSToR",
        )
        .await;

        let (status, candidates): (_, Vec<SubtitleCandidateDto>) = authed_json(
            harness.state,
            Method::POST,
            "/api/subtitles/search",
            Some(json!({ "file_id": file.id })),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(candidates.len(), 1);
        assert_eq!(candidates[0].provider, "podnapisi");
        assert_eq!(candidates[0].download_id, "pod-vi-101");
        assert_eq!(candidates[0].language, "vi");
    }

    #[tokio::test]
    async fn post_download_writes_utf8_vietnamese_sidecar_and_persists_sqlite_record() {
        let fake = Arc::new(FakeSubtitleProvider::new("subdl"));
        let bom_crlf_vi_srt =
            "\u{FEFF}1\r\n00:00:01,000 --> 00:00:04,000\r\nXin chào thế giới! Giấc mơ trong mơ.\r\n";
        fake.add_payload(
            "dl-vi-77",
            SubtitlePayload {
                format: "srt".to_owned(),
                bytes: bom_crlf_vi_srt.as_bytes().to_vec(),
            },
        );

        let harness = build_harness(
            vec![fake_provider_descriptor("subdl", Arc::clone(&fake))],
            None,
        )
        .await;
        register_fake_subtitle_plugin(&harness, "subdl").await;
        let (_, file, video_path) = seed_movie_file(
            &harness,
            &MediaProbeReport::default(),
            "Inception.2010.2160p.BluRay.HEVC",
        )
        .await;

        let (status, record): (_, SubtitleRecordDto) = authed_json(
            harness.state.clone(),
            Method::POST,
            "/api/subtitles/download",
            Some(json!({
                "file_id": file.id,
                "provider": "subdl",
                "download_id": "dl-vi-77",
                "language": "vi",
                "hearing_impaired": false
            })),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert!(record.id > 0);
        assert_eq!(record.file_id, file.id);
        assert_eq!(record.language, "vi");
        assert_eq!(record.format, "srt");
        assert_eq!(record.provider.as_deref(), Some("subdl"));

        let expected_sidecar = video_path.with_file_name("Inception (2010).vi.srt");
        assert_eq!(
            record.path.as_deref(),
            Some(expected_sidecar.to_string_lossy().as_ref())
        );
        let written = std::fs::read_to_string(&expected_sidecar).unwrap();
        assert!(!written.starts_with('\u{FEFF}'));
        assert!(!written.contains('\r'));
        assert!(written.contains("Xin chào thế giới! Giấc mơ trong mơ."));

        let stored = harness
            .subtitle_store
            .list_subtitles_for_file(file.id)
            .await
            .unwrap();
        assert_eq!(stored.len(), 1);
        assert_eq!(stored[0].id, record.id);
    }

    fn seed_opensubtitles_fake() -> Arc<FakeSubtitleProvider> {
        let fake = Arc::new(FakeSubtitleProvider::new("opensubtitles"));
        for (dl_id, lang, count, text) in [
            ("os-vi-1", "vi", 500, "Phụ đề tiếng Việt."),
            ("os-en-1", "en", 900, "Forced replacement English."),
        ] {
            fake.add_candidate(SubtitleCandidate {
                provider: "opensubtitles".to_owned(),
                download_id: dl_id.to_owned(),
                language: lang.to_owned(),
                release_name: "Inception.2010.2160p.BluRay.HEVC".to_owned(),
                format: "srt".to_owned(),
                hearing_impaired: false,
                forced: false,
                download_count: count,
                hash_matched: true,
            });
            fake.add_payload(
                dl_id,
                SubtitlePayload {
                    format: "srt".to_owned(),
                    bytes: format!("1\n00:00:01,000 --> 00:00:03,000\n{text}\n").into_bytes(),
                },
            );
        }
        fake
    }

    #[tokio::test]
    async fn post_auto_skips_embedded_track_unless_forced_and_downloads_missing_sidecar() {
        let fake = seed_opensubtitles_fake();
        let harness = build_harness(
            vec![fake_provider_descriptor("opensubtitles", Arc::clone(&fake))],
            None,
        )
        .await;
        register_fake_subtitle_plugin(&harness, "opensubtitles").await;

        let probe_with_embedded_en = MediaProbeReport {
            container: ContainerFormat::Matroska,
            video_tracks: Vec::new(),
            audio_tracks: Vec::new(),
            subtitle_tracks: vec![SubtitleTrackInfo {
                codec: "SRT".to_owned(),
                language: Some("eng".to_owned()),
                title: Some("English".to_owned()),
                forced: false,
                hearing_impaired: false,
            }],
        };
        let (_, file, video_path) = seed_movie_file(
            &harness,
            &probe_with_embedded_en,
            "Inception.2010.2160p.BluRay.HEVC",
        )
        .await;

        let (status, outcomes): (_, Vec<SubtitleEnsureOutcomeDto>) = authed_json(
            harness.state.clone(),
            Method::POST,
            &format!("/api/subtitles/auto/{}", file.id),
            None,
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(outcomes.len(), 2);
        assert!(matches!(
            &outcomes[0],
            SubtitleEnsureOutcomeDto::Downloaded { language, provider, .. }
            if language == "vi" && provider == "opensubtitles"
        ));
        assert_eq!(
            outcomes[1],
            SubtitleEnsureOutcomeDto::AlreadyEmbedded {
                language: "en".to_owned()
            }
        );
        assert_eq!(fake.downloaded_ids(), vec!["os-vi-1".to_owned()]);
        assert!(video_path
            .with_file_name("Inception (2010).vi.srt")
            .exists());
        assert!(!video_path
            .with_file_name("Inception (2010).en.srt")
            .exists());

        let (force_status, forced): (_, Vec<SubtitleEnsureOutcomeDto>) = authed_json(
            harness.state,
            Method::POST,
            &format!("/api/subtitles/auto/{}", file.id),
            Some(json!({ "languages": ["en"], "force": true })),
        )
        .await;
        assert_eq!(force_status, StatusCode::OK);
        assert_eq!(forced.len(), 1);
        assert!(matches!(
            &forced[0],
            SubtitleEnsureOutcomeDto::Downloaded { language, .. } if language == "en"
        ));
        assert!(video_path
            .with_file_name("Inception (2010).en.srt")
            .exists());
    }
}
