//! Application service orchestrating Dubarr V2 config, health cache,
//! 5-scope expansion, roster sync, and authenticated BFF proxying.

use std::{
    path::Path,
    sync::Arc,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use serde_json::{json, Value};
use tokio::sync::Mutex;

use super::{
    client::DubbingClient,
    expand::expand_scope,
    models::{
        DubbingBinaryResponse, DubbingConfigView, DubbingJsonResponse, DubbingMethod, DubbingScope,
        ExpandedDubbingScope, SyncRosterRequest, UpdateDubbingConfig, DUBBING_API_KEY_NAME,
        DUBBING_SECRET_SCOPE,
    },
    outbox::DubbingWebhookOutboxStore,
};
use crate::{
    app::{
        discovery::DiscoveryService,
        embedded_arr::{real_external_id, CatalogFile, CatalogMediaKind, EmbeddedCatalogStore},
        settings::{DubbingSettings, SettingsService},
    },
    domain::{
        media::{ExternalIds, MediaKind, MediaRef},
        CoreError,
    },
    ports::{CreditEntry, MediaCredits, Secret, SecretStore},
};

const HEALTH_CACHE_TTL: Duration = Duration::from_secs(15);
const HEALTH_TIMEOUT_MS: u64 = 5_000;
const HEALTH_FAILURE_THRESHOLD: u32 = 3;
const OUTBOX_MAX_ATTEMPTS: u32 = 10;
const OUTBOX_BASE_BACKOFF_MS: i64 = 5_000;
const OUTBOX_MAX_BACKOFF_MS: i64 = 3_600_000;

fn now_epoch_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn outbox_backoff_ms(attempts: u32) -> i64 {
    let shift = attempts.saturating_sub(1).min(8);
    let factor = 3_i64.saturating_pow(shift.min(6));
    OUTBOX_BASE_BACKOFF_MS
        .saturating_mul(factor)
        .min(OUTBOX_MAX_BACKOFF_MS)
}

#[derive(Debug, Default)]
struct HealthCacheState {
    cached: Option<(Instant, bool)>,
    consecutive_failures: u32,
}

impl HealthCacheState {
    fn record(&mut self, healthy: bool) -> bool {
        if healthy {
            self.consecutive_failures = 0;
            self.cached = Some((Instant::now(), true));
            true
        } else {
            self.consecutive_failures = self.consecutive_failures.saturating_add(1);
            if self.consecutive_failures >= HEALTH_FAILURE_THRESHOLD {
                self.cached = Some((Instant::now(), false));
                false
            } else {
                // Keep returning cached `true` until 3 consecutive failures occur.
                matches!(self.cached, Some((_, true)))
            }
        }
    }
}

/// Orchestrates all Flasharr V3 → Dubarr V2 BFF interactions.
pub struct DubbingService {
    settings: Arc<SettingsService>,
    secrets: Arc<dyn SecretStore>,
    catalog: Arc<dyn EmbeddedCatalogStore>,
    client: Arc<dyn DubbingClient>,
    discovery: Option<Arc<DiscoveryService>>,
    outbox: Option<Arc<dyn DubbingWebhookOutboxStore>>,
    health_cache: Mutex<HealthCacheState>,
    health_probe_lock: Mutex<()>,
}

impl DubbingService {
    pub fn new(
        settings: Arc<SettingsService>,
        secrets: Arc<dyn SecretStore>,
        catalog: Arc<dyn EmbeddedCatalogStore>,
        client: Arc<dyn DubbingClient>,
        discovery: Option<Arc<DiscoveryService>>,
    ) -> Self {
        Self {
            settings,
            secrets,
            catalog,
            client,
            discovery,
            outbox: None,
            health_cache: Mutex::new(HealthCacheState::default()),
            health_probe_lock: Mutex::new(()),
        }
    }

    /// Attaches a durable webhook outbox store for retrying failed Auto-Dub triggers.
    pub fn with_outbox(mut self, outbox: Arc<dyn DubbingWebhookOutboxStore>) -> Self {
        self.outbox = Some(outbox);
        self
    }

    /// Reads non-secret Dubarr settings plus whether `DUBBING_API_KEY` is stored.
    pub async fn get_config(&self) -> Result<DubbingConfigView, CoreError> {
        let cfg = self.settings.get::<DubbingSettings>().await?;
        let api_key_set = self
            .secrets
            .is_set(DUBBING_SECRET_SCOPE, DUBBING_API_KEY_NAME)
            .await?;
        Ok(config_view_from(cfg, api_key_set))
    }

    /// Returns `true` when post-import subtitle lookup may fall back to Dubarr.
    pub async fn auto_subtitle_fallback_enabled(&self) -> bool {
        self.settings
            .get::<DubbingSettings>()
            .await
            .map(|cfg| cfg.enabled && cfg.dubarr_auto_subtitle_fallback)
            .unwrap_or(false)
    }

    /// Updates Dubarr settings and optionally sets or deletes the secret key.
    pub async fn update_config(
        &self,
        input: UpdateDubbingConfig,
    ) -> Result<DubbingConfigView, CoreError> {
        let next = DubbingSettings {
            enabled: input.enabled,
            url: input.url.trim().trim_end_matches('/').to_owned(),
            default_model: input.default_model.trim().to_owned(),
            default_target_language: input.default_target_language.trim().to_owned(),
            default_mix_mode: input.default_mix_mode.trim().to_owned(),
            default_output_mode: input.default_output_mode.trim().to_owned(),
            auto_dub_enabled: input.auto_dub_enabled,
            dubarr_auto_subtitle_fallback: input.dubarr_auto_subtitle_fallback,
            auto_dub_auto_approve: input.auto_dub_auto_approve,
            auto_dub_max_unknown_bps: input.auto_dub_max_unknown_bps,
            auto_dub_budget_cap_cents: input.auto_dub_budget_cap_cents,
        };
        // Commit secret changes BEFORE saving settings / broadcasting SettingsChanged
        // so listeners (e.g. the SSE relay) always observe the new API key.
        if let Some(raw_key) = input.api_key {
            let trimmed = raw_key.trim();
            if trimmed.is_empty() {
                self.secrets
                    .delete(DUBBING_SECRET_SCOPE, DUBBING_API_KEY_NAME)
                    .await?;
            } else {
                self.secrets
                    .put(
                        DUBBING_SECRET_SCOPE,
                        DUBBING_API_KEY_NAME,
                        &Secret::new(trimmed.to_owned()),
                    )
                    .await?;
            }
        }
        let saved = self.settings.set(next).await?;
        self.invalidate_health_cache().await;
        let api_key_set = self
            .secrets
            .is_set(DUBBING_SECRET_SCOPE, DUBBING_API_KEY_NAME)
            .await?;
        Ok(config_view_from(saved, api_key_set))
    }

    /// Clears the cached capability health result and failure counter.
    pub async fn invalidate_health_cache(&self) {
        *self.health_cache.lock().await = HealthCacheState::default();
    }

    /// True when Dubarr is enabled, URL + API key are set, and health check succeeds (cached).
    /// Uses singleflight locking so concurrent callers share one probe and applies
    /// 3-consecutive-failure hysteresis before caching health as `false`.
    pub async fn is_capability_active(&self) -> bool {
        let Ok(cfg) = self.settings.get::<DubbingSettings>().await else {
            return false;
        };
        if !cfg.enabled || cfg.url.trim().is_empty() {
            return false;
        }
        let Ok(Some(key)) = self
            .secrets
            .get(DUBBING_SECRET_SCOPE, DUBBING_API_KEY_NAME)
            .await
        else {
            return false;
        };
        if let Some((checked_at, ok)) = self.health_cache.lock().await.cached {
            if checked_at.elapsed() < HEALTH_CACHE_TTL {
                return ok;
            }
        }
        let _probe_guard = self.health_probe_lock.lock().await;
        if let Some((checked_at, ok)) = self.health_cache.lock().await.cached {
            if checked_at.elapsed() < HEALTH_CACHE_TTL {
                return ok;
            }
        }
        let healthy = self
            .client
            .health(cfg.url.trim(), Some(&key), HEALTH_TIMEOUT_MS)
            .await
            .is_ok_and(|res| (200..300).contains(&res.status));
        self.health_cache.lock().await.record(healthy)
    }

    /// Calls Dubarr `GET /api/v1/health` (allowed even while `enabled == false` for Settings tests).
    pub async fn health(&self) -> Result<DubbingJsonResponse, CoreError> {
        let cfg = self.settings.get::<DubbingSettings>().await?;
        let url = cfg.url.trim();
        if url.is_empty() {
            return Err(CoreError::unavailable("Dubarr URL is not configured."));
        }
        let key = self
            .secrets
            .get(DUBBING_SECRET_SCOPE, DUBBING_API_KEY_NAME)
            .await?;
        let res = self
            .client
            .health(url, key.as_ref(), HEALTH_TIMEOUT_MS)
            .await?;
        let healthy = (200..300).contains(&res.status);
        let _ = self.health_cache.lock().await.record(healthy);
        Ok(res)
    }

    /// Strictly verifies the configured Dubarr API key via `GET /api/v1/auth/verify`
    /// (bypassing `ALLOW_UNAUTH_LAN` on Dubarr v7+), then fetches `GET /api/v1/health`.
    ///
    /// Fails fast on HTTP 401/403 so mismatched API keys never appear healthy in Settings.
    /// Older servers that return 404 on `/api/v1/auth/verify` fall back to `/api/v1/health`
    /// with `auth_verified: false` annotated on the JSON object response.
    pub async fn verify_connection(&self) -> Result<DubbingJsonResponse, CoreError> {
        let cfg = self.settings.get::<DubbingSettings>().await?;
        let url = cfg.url.trim().trim_end_matches('/');
        if url.is_empty() {
            return Err(CoreError::unavailable("Dubarr URL is not configured."));
        }
        let key = self
            .secrets
            .get(DUBBING_SECRET_SCOPE, DUBBING_API_KEY_NAME)
            .await?;
        let Some(key) = key else {
            return Ok(DubbingJsonResponse {
                status: 401,
                body: json!({
                    "detail": "Dubarr API key is not configured.",
                    "auth_verified": false,
                }),
            });
        };

        let verify = self
            .client
            .request_json(url, &key, DubbingMethod::Get, "/api/v1/auth/verify", None)
            .await?;

        let auth_verified = match verify.status {
            200..=299 => true,
            401 | 403 => {
                let _ = self.health_cache.lock().await.record(false);
                return Ok(verify);
            }
            404 => false,
            _ => {
                let _ = self.health_cache.lock().await.record(false);
                return Ok(verify);
            }
        };

        let mut health_res = self
            .client
            .health(url, Some(&key), HEALTH_TIMEOUT_MS)
            .await?;
        let healthy = (200..300).contains(&health_res.status);
        let _ = self.health_cache.lock().await.record(healthy);
        if let Some(obj) = health_res.body.as_object_mut() {
            obj.insert("auth_verified".to_owned(), json!(auth_verified));
            if !auth_verified {
                obj.insert(
                    "auth_note".to_owned(),
                    json!("Dubarr server does not expose /api/v1/auth/verify (HTTP 404); fell back to /api/v1/health."),
                );
            }
        }
        Ok(health_res)
    }

    /// Expands one of the 5 handover scopes from the embedded catalog.
    pub async fn expand_scope(
        &self,
        scope: DubbingScope,
        scope_ref: &str,
    ) -> Result<ExpandedDubbingScope, CoreError> {
        expand_scope(self.catalog.as_ref(), scope, scope_ref).await
    }

    /// Forwards an authenticated JSON request to Dubarr V2.
    pub async fn proxy_json(
        &self,
        method: DubbingMethod,
        path_and_query: &str,
        body: Option<Value>,
    ) -> Result<DubbingJsonResponse, CoreError> {
        let (url, key) = self.require_active_connection().await?;
        self.client
            .request_json(&url, &key, method, path_and_query, body)
            .await
    }

    /// Forwards an authenticated binary/text GET request to Dubarr V2.
    pub async fn proxy_bytes(
        &self,
        path_and_query: &str,
    ) -> Result<DubbingBinaryResponse, CoreError> {
        let (url, key) = self.require_active_connection().await?;
        self.client.request_bytes(&url, &key, path_and_query).await
    }

    /// Forwards an authenticated GET request expecting JSON and returns raw bytes
    /// without parsing into a `serde_json::Value` DOM.
    pub async fn proxy_raw_json(
        &self,
        path_and_query: &str,
    ) -> Result<DubbingBinaryResponse, CoreError> {
        let (url, key) = self.require_active_connection().await?;
        self.client
            .request_raw_json(&url, &key, path_and_query)
            .await
    }

    /// Validates `client_request_id` and safe `output_policy` defaults, then plans a Phase A batch.
    pub async fn plan_batch(&self, mut payload: Value) -> Result<DubbingJsonResponse, CoreError> {
        let Some(obj) = payload.as_object_mut() else {
            return Err(CoreError::invalid(
                "Batch plan payload must be a JSON object.",
            ));
        };
        let req_id_ok = obj
            .get("client_request_id")
            .and_then(Value::as_str)
            .is_some_and(|s| !s.trim().is_empty());
        if !req_id_ok {
            return Err(CoreError::invalid(
                "client_request_id is required for idempotent batch planning.",
            ));
        }
        enforce_safe_output_policy(obj);
        self.proxy_json(DubbingMethod::Post, "/api/v1/batches/plan", Some(payload))
            .await
    }

    /// Fetches TMDB credits via [`DiscoveryService`] and syncs them to Dubarr's roster endpoint.
    pub async fn sync_roster(
        &self,
        req: SyncRosterRequest,
    ) -> Result<DubbingJsonResponse, CoreError> {
        let discovery = self
            .discovery
            .as_ref()
            .ok_or_else(|| CoreError::unavailable("Discovery credits service is unavailable."))?;
        let credits = fetch_credits(discovery, &req).await?;
        let payload = json!({
            "source_ids": req.source_ids,
            "episode_credits": {
                "cast": credits.cast.iter().map(credit_entry_json).collect::<Vec<_>>(),
                "guest_stars": credits.guest_stars.iter().map(credit_entry_json).collect::<Vec<_>>(),
            },
            "season_aggregate_credits": {
                "season_aggregate_cast": credits.season_aggregate_cast.iter().map(credit_entry_json).collect::<Vec<_>>(),
            }
        });
        let path = format!("/api/v1/rosters/{}", req.scope_key);
        self.proxy_json(DubbingMethod::Put, &path, Some(payload))
            .await
    }

    /// Notifies Dubarr about newly imported media files when auto-dub is enabled.
    ///
    /// Skips cleanly when Dubarr or auto-dub is disabled or the API key is missing,
    /// enriches metadata from `self.catalog` (falling back to `canonical_path`),
    /// and logs warnings on upstream failure without failing the import.
    pub async fn notify_imported_media(
        &self,
        files: &[CatalogFile],
        was_upgrade: bool,
    ) -> Result<(), CoreError> {
        if files.is_empty() {
            return Ok(());
        }
        let cfg = self.settings.get::<DubbingSettings>().await?;
        if !cfg.enabled || !cfg.auto_dub_enabled {
            return Ok(());
        }
        let url = cfg.url.trim().trim_end_matches('/').to_owned();
        if url.is_empty() {
            return Ok(());
        }
        let Some(key) = self
            .secrets
            .get(DUBBING_SECRET_SCOPE, DUBBING_API_KEY_NAME)
            .await?
        else {
            return Ok(());
        };

        // Thin-payload contract: Dubarr V5.0.1 is the Single Source of Truth for all
        // pipeline settings (model, mix_mode, auto_approve, unknown_rate_threshold,
        // budget_cap_usd). Send only identity and idempotency metadata.
        for file in files {
            let enrichment = self.enrich_imported_file(file).await;
            let idempotency_key = format!("flasharr-import:{}:{}", file.id, file.size_bytes);
            let mut payload = json!({
                "canonical_path": file.absolute_path,
                "media_type": enrichment.media_type,
                "label": enrichment.label,
                "scope_key": enrichment.scope_key,
                "library_series_id": file.series_id,
                "library_movie_id": file.movie_id,
                "library_file_id": file.id,
                "tmdb_id": enrichment.tmdb_id,
                "tvdb_id": enrichment.tvdb_id,
                "season_number": enrichment.season_number,
                "episode_number": enrichment.episode_number,
                "was_upgrade": was_upgrade,
                "idempotency_key": idempotency_key,
            });
            if let Some(imdb) = enrichment.imdb_id.as_deref() {
                payload["imdb_id"] = json!(imdb);
            }

            let payload_json = serde_json::to_string(&payload).map_err(|err| {
                CoreError::permanent(format!("Failed serializing auto-dub webhook payload: {err}"))
            })?;
            let now_ms = now_epoch_ms();
            if let Some(outbox) = &self.outbox {
                if let Err(error) = outbox
                    .enqueue(&idempotency_key, &payload_json, now_ms)
                    .await
                {
                    tracing::warn!(file_id = file.id, %error, "failed enqueueing auto-dub webhook in outbox");
                }
            }

            match self
                .client
                .request_json(
                    &url,
                    &key,
                    DubbingMethod::Post,
                    "/api/v1/webhooks/flasharr/imported",
                    Some(payload),
                )
                .await
            {
                Ok(res) if (200..300).contains(&res.status) => {
                    if let Some(outbox) = &self.outbox {
                        let _ = outbox.mark_sent(&idempotency_key).await;
                    }
                    tracing::debug!(
                        file_id = file.id,
                        status = res.status,
                        "auto-dub webhook notified dubarr"
                    );
                }
                Ok(res) => {
                    let err_msg = format!("HTTP {}", res.status);
                    tracing::warn!(
                        file_id = file.id,
                        path = %file.absolute_path,
                        status = res.status,
                        "auto-dub webhook returned non-2xx status"
                    );
                    if let Some(outbox) = &self.outbox {
                        if let Ok(due) = outbox.list_due(now_ms, 50).await {
                            if let Some(row) = due.into_iter().find(|r| r.idempotency_key == idempotency_key) {
                                let attempts = row.attempts.saturating_add(1);
                                if (400..500).contains(&res.status) && res.status != 429 {
                                    let _ = outbox.mark_failed(row.id, attempts, &err_msg).await;
                                } else {
                                    let next_at = now_ms.saturating_add(outbox_backoff_ms(attempts));
                                    let _ = outbox.mark_retry(row.id, attempts, next_at, &err_msg).await;
                                }
                            }
                        }
                    }
                }
                Err(error) => {
                    let err_msg = error.to_string();
                    tracing::warn!(
                        file_id = file.id,
                        path = %file.absolute_path,
                        %error,
                        "auto-dub webhook notification failed"
                    );
                    if let Some(outbox) = &self.outbox {
                        if let Ok(due) = outbox.list_due(now_ms, 50).await {
                            if let Some(row) = due.into_iter().find(|r| r.idempotency_key == idempotency_key) {
                                let attempts = row.attempts.saturating_add(1);
                                let next_at = now_ms.saturating_add(outbox_backoff_ms(attempts));
                                let _ = outbox.mark_retry(row.id, attempts, next_at, &err_msg).await;
                            }
                        }
                    }
                }
            }
        }

        Ok(())
    }

    /// Dispatches due pending Auto-Dub webhooks from the durable outbox, reusing
    /// each row's original `idempotency_key` and applying exponential backoff.
    pub async fn dispatch_due_webhooks(&self, limit: usize) -> Result<usize, CoreError> {
        let Some(outbox) = &self.outbox else {
            return Ok(0);
        };
        let cfg = self.settings.get::<DubbingSettings>().await?;
        if !cfg.enabled || !cfg.auto_dub_enabled {
            return Ok(0);
        }
        let url = cfg.url.trim().trim_end_matches('/').to_owned();
        if url.is_empty() {
            return Ok(0);
        }
        let Some(key) = self
            .secrets
            .get(DUBBING_SECRET_SCOPE, DUBBING_API_KEY_NAME)
            .await?
        else {
            return Ok(0);
        };

        let now_ms = now_epoch_ms();
        let due = outbox.list_due(now_ms, limit).await?;
        let mut delivered = 0usize;
        for row in due {
            let payload: Value = match serde_json::from_str(&row.payload_json) {
                Ok(v) => v,
                Err(err) => {
                    outbox
                        .mark_failed(
                            row.id,
                            row.attempts.saturating_add(1),
                            &format!("invalid payload_json: {err}"),
                        )
                        .await?;
                    continue;
                }
            };
            match self
                .client
                .request_json(
                    &url,
                    &key,
                    DubbingMethod::Post,
                    "/api/v1/webhooks/flasharr/imported",
                    Some(payload),
                )
                .await
            {
                Ok(res) if (200..300).contains(&res.status) => {
                    outbox.mark_sent(&row.idempotency_key).await?;
                    delivered += 1;
                }
                Ok(res) => {
                    let attempts = row.attempts.saturating_add(1);
                    let err_msg = format!("HTTP {}", res.status);
                    let permanent_4xx = (400..500).contains(&res.status) && res.status != 429;
                    if permanent_4xx || attempts >= OUTBOX_MAX_ATTEMPTS {
                        outbox.mark_failed(row.id, attempts, &err_msg).await?;
                    } else {
                        let next_at = now_ms.saturating_add(outbox_backoff_ms(attempts));
                        outbox.mark_retry(row.id, attempts, next_at, &err_msg).await?;
                    }
                }
                Err(error) => {
                    let attempts = row.attempts.saturating_add(1);
                    let err_msg = error.to_string();
                    if attempts >= OUTBOX_MAX_ATTEMPTS {
                        outbox.mark_failed(row.id, attempts, &err_msg).await?;
                    } else {
                        let next_at = now_ms.saturating_add(outbox_backoff_ms(attempts));
                        outbox.mark_retry(row.id, attempts, next_at, &err_msg).await?;
                    }
                }
            }
        }
        Ok(delivered)
    }

    async fn enrich_imported_file(&self, file: &CatalogFile) -> ImportedFileEnrichment {
        if let Some(series_id) = file.series_id {
            let series = match self.catalog.get_series(series_id).await {
                Ok(s) => s,
                Err(error) => {
                    tracing::debug!(series_id, %error, "catalog series lookup failed during auto-dub enrichment");
                    None
                }
            };
            let episodes = match self.catalog.list_episodes(series_id).await {
                Ok(eps) => eps,
                Err(error) => {
                    tracing::debug!(series_id, %error, "catalog episode lookup failed during auto-dub enrichment");
                    Vec::new()
                }
            };
            let episode = episodes.into_iter().find(|ep| ep.file_id == Some(file.id));
            let tmdb_id = series.as_ref().and_then(|s| real_external_id(s.tmdb_id));
            let tvdb_id = series
                .as_ref()
                .and_then(|s| real_external_id(Some(s.tvdb_id)));
            let imdb_id = series
                .as_ref()
                .and_then(|s| s.imdb_id.as_deref())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned);
            let season_number = episode.as_ref().map(|ep| ep.season_number);
            let episode_number = episode.as_ref().map(|ep| ep.episode_number);
            let label = episode
                .as_ref()
                .map(|ep| format!("S{:02}E{:02}", ep.season_number, ep.episode_number))
                .or_else(|| {
                    series
                        .as_ref()
                        .map(|s| s.title.trim().to_owned())
                        .filter(|t| !t.is_empty())
                })
                .unwrap_or_else(|| fallback_file_label(file));
            return ImportedFileEnrichment {
                media_type: "episode",
                label,
                scope_key: super::models::canonical_scope_key("episode", tmdb_id.map(i64::from)),
                tmdb_id,
                tvdb_id,
                imdb_id,
                season_number,
                episode_number,
            };
        }

        if let Some(movie_id) = file.movie_id {
            let movie = match self.catalog.get_movie(movie_id).await {
                Ok(m) => m,
                Err(error) => {
                    tracing::debug!(movie_id, %error, "catalog movie lookup failed during auto-dub enrichment");
                    None
                }
            };
            let tmdb_id = movie
                .as_ref()
                .and_then(|m| real_external_id(Some(m.tmdb_id)));
            let imdb_id = movie
                .as_ref()
                .and_then(|m| m.imdb_id.as_deref())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned);
            let label = movie
                .as_ref()
                .map(|m| m.title.trim().to_owned())
                .filter(|t| !t.is_empty())
                .unwrap_or_else(|| fallback_file_label(file));
            return ImportedFileEnrichment {
                media_type: "movie",
                label,
                scope_key: super::models::canonical_scope_key("movie", tmdb_id.map(i64::from)),
                tmdb_id,
                tvdb_id: None,
                imdb_id,
                season_number: None,
                episode_number: None,
            };
        }

        ImportedFileEnrichment {
            media_type: if file.kind == CatalogMediaKind::Episode {
                "episode"
            } else {
                "movie"
            },
            label: fallback_file_label(file),
            scope_key: None,
            tmdb_id: None,
            tvdb_id: None,
            imdb_id: None,
            season_number: None,
            episode_number: None,
        }
    }

    async fn require_active_connection(&self) -> Result<(String, Secret), CoreError> {
        let cfg = self.settings.get::<DubbingSettings>().await?;
        if !cfg.enabled {
            return Err(CoreError::unavailable("Dubarr V2 integration is disabled."));
        }
        let url = cfg.url.trim().trim_end_matches('/').to_owned();
        if url.is_empty() {
            return Err(CoreError::unavailable("Dubarr URL is not configured."));
        }
        let key = self
            .secrets
            .get(DUBBING_SECRET_SCOPE, DUBBING_API_KEY_NAME)
            .await?
            .ok_or_else(|| CoreError::unavailable("Dubarr API key is not configured."))?;
        Ok((url, key))
    }
}

fn enforce_safe_output_policy(obj: &mut serde_json::Map<String, Value>) {
    let options = obj
        .entry("options")
        .or_insert_with(|| json!({}))
        .as_object_mut();
    let Some(options_map) = options else {
        return;
    };
    let policy = options_map
        .entry("output_policy")
        .or_insert_with(|| json!({}))
        .as_object_mut();
    let Some(policy_map) = policy else {
        return;
    };
    policy_map
        .entry("mode")
        .or_insert_with(|| json!("new_file"));
    policy_map
        .entry("auto_publish")
        .or_insert_with(|| json!(false));
}

async fn fetch_credits(
    discovery: &DiscoveryService,
    req: &SyncRosterRequest,
) -> Result<MediaCredits, CoreError> {
    if req.tmdb_id == 0 {
        return Err(CoreError::invalid("tmdb_id must be positive."));
    }
    let is_movie = req.media_type.eq_ignore_ascii_case("movie");
    let media = MediaRef {
        kind: if is_movie {
            MediaKind::Movie
        } else {
            MediaKind::Series
        },
        ids: ExternalIds {
            tmdb: Some(req.tmdb_id),
            tvdb: None,
            imdb: None,
        },
        title: String::new(),
        year: None,
    };
    if is_movie {
        discovery.movie_credits(&media).await
    } else if let (Some(season), Some(episode)) = (req.season_number, req.episode_number) {
        discovery.episode_credits(&media, season, episode).await
    } else if let Some(season) = req.season_number {
        discovery.season_credits(&media, season).await
    } else {
        Err(CoreError::invalid(
            "season_number is required to sync series credits.",
        ))
    }
}

fn credit_entry_json(entry: &CreditEntry) -> Value {
    json!({
        "person_id": entry.person_id,
        "name": entry.name,
        "character": entry.character,
        "roles": entry.roles.iter().map(|r| json!({
            "character": r.character,
            "episode_count": r.episode_count,
        })).collect::<Vec<_>>(),
        "order": entry.order,
        "episode_count": entry.episode_count,
        "known_for_department": entry.known_for_department,
        "credit_group": entry.credit_group,
        "source": entry.source,
        "profile_path": entry.profile_path,
        "character_image": entry.character_image,
        "gender": entry.gender,
        "appearance_verified": false,
    })
}

struct ImportedFileEnrichment {
    media_type: &'static str,
    label: String,
    scope_key: Option<String>,
    tmdb_id: Option<u32>,
    tvdb_id: Option<u32>,
    imdb_id: Option<String>,
    season_number: Option<u32>,
    episode_number: Option<u32>,
}

fn fallback_file_label(file: &CatalogFile) -> String {
    Path::new(&file.absolute_path)
        .file_stem()
        .or_else(|| Path::new(&file.relative_path).file_stem())
        .and_then(|s| s.to_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(file.absolute_path.as_str())
        .to_owned()
}

fn config_view_from(cfg: DubbingSettings, api_key_set: bool) -> DubbingConfigView {
    DubbingConfigView {
        enabled: cfg.enabled,
        url: cfg.url,
        default_model: cfg.default_model,
        default_target_language: cfg.default_target_language,
        default_mix_mode: cfg.default_mix_mode,
        default_output_mode: cfg.default_output_mode,
        auto_dub_enabled: cfg.auto_dub_enabled,
        dubarr_auto_subtitle_fallback: cfg.dubarr_auto_subtitle_fallback,
        auto_dub_auto_approve: cfg.auto_dub_auto_approve,
        auto_dub_max_unknown_bps: cfg.auto_dub_max_unknown_bps,
        auto_dub_budget_cap_cents: cfg.auto_dub_budget_cap_cents,
        api_key_set,
    }
}
