//! Plugin types, configured instances and health (`adr/0007`).
//!
//! - `GET /api/plugins`: plugin types with their settings form.
//! - `GET`, `POST /api/plugin-instances`; `GET`, `PUT`, `DELETE /api/plugin-instances/{id}`.
//! - `POST /api/plugin-instances/{id}/test`: run one health check now.
//! - `POST /api/plugins/{plugin}/test`: check settings that are not saved yet.
//! - `POST /api/plugins/stremio/manifest`: fetch & preview rich Stremio manifest metadata.
//! - `POST /api/plugin-instances/{id}/stremio-sync`: re-fetch a saved Stremio add-on's
//!   live manifest using its encrypted `install_url` and persist enriched metadata.
//! - `GET /api/providers/status`: every instance with its last check. The
//!   checks run on the server on a schedule; this only reads their results.

use std::collections::HashMap;

use axum::{Json, extract::State, http::StatusCode};
use flasharr_core::{app::plugins::InstanceInput, domain::CoreError, ports::PluginInstanceRecord};
use flasharr_providers::stremio::{
    self, INSTALL_URL_SECRET, MAX_ADDONS, PRIORITY_SETTING, StremioSettings,
    manifest::parse_install_url,
};
use serde_json::Value;

use crate::http::{
    dto::plugins::{
        CreatePluginInstance, HealthCheckDto, InspectStremioManifestRequest, PluginDto,
        PluginInstanceDto, ProviderStatusDto, StremioManifestPreviewDto, StremioSyncResponseDto,
        TestPluginSettings, UpdatePluginInstance,
    },
    error::{ApiError, ErrorCode},
    extract::{ApiJson, ApiPath},
    state::{AppState, ConfigServices},
};

/// Every plugin type of this build.
pub async fn list_plugins(State(state): State<AppState>) -> Result<Json<Vec<PluginDto>>, ApiError> {
    let registry = state.config()?.plugins.registry();
    Ok(Json(registry.descriptors().map(PluginDto::from).collect()))
}

/// Every configured instance.
pub async fn list_instances(
    State(state): State<AppState>,
) -> Result<Json<Vec<PluginInstanceDto>>, ApiError> {
    let views = state.config()?.plugins.list().await?;
    Ok(Json(
        views.into_iter().map(PluginInstanceDto::from).collect(),
    ))
}

/// Creates an instance.
pub async fn create_instance(
    State(state): State<AppState>,
    ApiJson(mut body): ApiJson<CreatePluginInstance>,
) -> Result<(StatusCode, Json<PluginInstanceDto>), ApiError> {
    let config = state.config()?;
    if body.plugin == stremio::PLUGIN {
        enforce_stremio_create_constraints(config, &mut body).await?;
    }
    let input = InstanceInput {
        name: body.name,
        enabled: body.enabled,
        settings: body.settings,
        secrets: body.secrets,
    };
    validate_stream_input(config, &body.plugin, None, &input).await?;
    let view = config.plugins.create(&body.plugin, input).await?;
    Ok((StatusCode::CREATED, Json(view.into())))
}

/// Normalizes a new Stremio instance's `install_url` secret (`stremio://` -> `https://`),
/// enforces the 16-addon ceiling, and rejects exact duplicate `install_url`s with `409 Conflict`.
async fn enforce_stremio_create_constraints(
    config: &ConfigServices,
    body: &mut CreatePluginInstance,
) -> Result<(), ApiError> {
    let raw_url = body
        .secrets
        .get(INSTALL_URL_SECRET)
        .and_then(|opt| opt.as_deref())
        .unwrap_or("")
        .trim();
    if raw_url.is_empty() {
        return Ok(());
    }
    let normalized = parse_install_url(raw_url)?.to_string();
    body.secrets
        .insert(INSTALL_URL_SECRET.to_owned(), Some(normalized.clone()));

    let existing = config.plugins.list().await?;
    let stremio_views: Vec<_> = existing
        .into_iter()
        .filter(|view| view.plugin == stremio::PLUGIN)
        .collect();
    if stremio_views.len() >= MAX_ADDONS {
        return Err(CoreError::invalid(format!(
            "At most {MAX_ADDONS} Stremio add-ons can be installed."
        ))
        .into());
    }
    for view in stremio_views {
        let record = view_to_record(&view);
        if let Ok(cfg) = config.registry.config_for(&record).await {
            if let Ok(secret) = cfg.secret(INSTALL_URL_SECRET) {
                let saved_norm = parse_install_url(secret.expose())
                    .map(|u| u.to_string())
                    .unwrap_or_else(|_| secret.expose().to_owned());
                if saved_norm == normalized {
                    return Err(ApiError::new(
                        ErrorCode::Conflict,
                        "This Stremio add-on URL is already installed.",
                    ));
                }
            }
        }
    }
    Ok(())
}

/// Validate new source factories before persisting settings or changing encrypted secrets.
async fn validate_stream_input(
    config: &ConfigServices,
    plugin: &str,
    id: Option<&str>,
    input: &InstanceInput,
) -> Result<(), ApiError> {
    if !matches!(plugin, "web_stream" | "nuvio" | "youtube") {
        return Ok(());
    }
    let descriptor = config.registry.descriptor(plugin)?;
    let mut secrets = std::collections::HashMap::new();
    for spec in descriptor.fields.iter().filter(|spec| spec.secret) {
        let value = match input.secrets.get(spec.name) {
            Some(value) => value
                .as_ref()
                .filter(|value| !value.trim().is_empty())
                .map(|value| flasharr_core::ports::Secret::new(value.clone())),
            None => match id {
                Some(id) => config.secrets.get(id, spec.name).await?,
                None => None,
            },
        };
        if let Some(value) = value {
            secrets.insert(spec.name.to_owned(), value);
        }
    }
    descriptor
        .factory
        .build(&flasharr_core::app::plugins::InstanceConfig {
            id: id.unwrap_or("unsaved").to_owned(),
            name: input.name.clone(),
            settings: input.settings.clone(),
            secrets,
        })?;
    Ok(())
}

/// One instance.
pub async fn get_instance(
    State(state): State<AppState>,
    ApiPath(id): ApiPath<String>,
) -> Result<Json<PluginInstanceDto>, ApiError> {
    let view = state.config()?.plugins.get(&id).await?;
    Ok(Json(view.into()))
}

/// Replaces an instance's name, enabled flag and settings; changes the secrets it names.
pub async fn update_instance(
    State(state): State<AppState>,
    ApiPath(id): ApiPath<String>,
    ApiJson(body): ApiJson<UpdatePluginInstance>,
) -> Result<Json<PluginInstanceDto>, ApiError> {
    let input = InstanceInput {
        name: body.name,
        enabled: body.enabled,
        settings: body.settings,
        secrets: body.secrets,
    };
    let config = state.config()?;
    let existing = config.plugins.get(&id).await?;
    validate_stream_input(config, &existing.plugin, Some(&id), &input).await?;
    let view = config.plugins.update(&id, input).await?;
    Ok(Json(view.into()))
}

/// Deletes an instance and its secrets.
pub async fn delete_instance(
    State(state): State<AppState>,
    ApiPath(id): ApiPath<String>,
) -> Result<StatusCode, ApiError> {
    state.config()?.plugins.delete(&id).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Runs one health check of a stored instance now.
pub async fn test_instance(
    State(state): State<AppState>,
    ApiPath(id): ApiPath<String>,
) -> Result<Json<HealthCheckDto>, ApiError> {
    let status = state.config()?.plugins.test(&id).await?;
    Ok(Json(status.into()))
}

/// Checks settings that are not saved yet.
pub async fn test_unsaved(
    State(state): State<AppState>,
    ApiPath(plugin): ApiPath<String>,
    ApiJson(body): ApiJson<TestPluginSettings>,
) -> Result<Json<HealthCheckDto>, ApiError> {
    let status = state
        .config()?
        .plugins
        .test_unsaved(&plugin, body.settings, body.secrets)
        .await?;
    Ok(Json(status.into()))
}

/// Fetches and validates a Stremio manifest (`https://` or `stremio://`) through
/// Flasharr's SSRF-guarded HTTP client without saving an instance yet.
pub async fn inspect_stremio_manifest(
    State(state): State<AppState>,
    ApiJson(body): ApiJson<InspectStremioManifestRequest>,
) -> Result<Json<StremioManifestPreviewDto>, ApiError> {
    // Ensure plugin services are available on this server build.
    let _ = state.config()?;
    let (settings, latency_ms) = stremio::fetch_and_inspect_manifest(&body.install_url).await?;
    Ok(Json(StremioManifestPreviewDto::from_settings(
        settings, latency_ms,
    )))
}

/// Re-fetches a stored Stremio add-on's live manifest using its server-side
/// encrypted `install_url` secret, persists the enriched manifest metadata onto
/// `instance.name` and `instance.settings`, and returns both the updated instance
/// and manifest preview without ever exposing the secret URL.
pub async fn sync_stremio_instance(
    State(state): State<AppState>,
    ApiPath(id): ApiPath<String>,
) -> Result<Json<StremioSyncResponseDto>, ApiError> {
    let config = state.config()?;
    let synced = sync_stremio_with(config, &id, |url| async move {
        stremio::fetch_and_inspect_manifest(&url).await
    })
    .await?;
    Ok(Json(synced))
}

async fn sync_stremio_with<F, Fut>(
    config: &ConfigServices,
    id: &str,
    inspector: F,
) -> Result<StremioSyncResponseDto, CoreError>
where
    F: FnOnce(String) -> Fut,
    Fut: std::future::Future<Output = Result<(StremioSettings, u64), CoreError>>,
{
    let view = config.plugins.get(id).await?;
    if view.plugin != stremio::PLUGIN {
        return Err(CoreError::invalid(
            "Plugin instance is not a Stremio add-on.",
        ));
    }

    let record = view_to_record(&view);
    let instance_cfg = config.registry.config_for(&record).await?;
    let install_url = instance_cfg.secret(INSTALL_URL_SECRET)?.expose().to_owned();

    let (settings, latency_ms) = inspector(install_url).await?;
    let mut merged_settings = settings.to_settings_map();
    if let Some(priority) = view.settings.get(PRIORITY_SETTING).cloned() {
        merged_settings.insert(PRIORITY_SETTING.to_owned(), priority);
    }

    let updated = config
        .plugins
        .update(
            id,
            InstanceInput {
                name: settings.name.clone(),
                enabled: view.enabled,
                settings: merged_settings,
                secrets: HashMap::new(),
            },
        )
        .await?;

    Ok(StremioSyncResponseDto {
        instance: updated.into(),
        manifest: StremioManifestPreviewDto::from_settings(settings, latency_ms),
    })
}

fn view_to_record(view: &flasharr_core::app::plugins::InstanceView) -> PluginInstanceRecord {
    PluginInstanceRecord {
        id: view.id.clone(),
        plugin: view.plugin.clone(),
        name: view.name.clone(),
        enabled: view.enabled,
        settings_json: Value::Object(view.settings.clone()).to_string(),
        created_at: view.created_at,
        updated_at: view.updated_at,
    }
}

/// Every instance with the result of its last scheduled or requested check.
pub async fn provider_statuses(
    State(state): State<AppState>,
) -> Result<Json<Vec<ProviderStatusDto>>, ApiError> {
    let statuses = state.config()?.plugins.statuses().await?;
    Ok(Json(
        statuses.into_iter().map(ProviderStatusDto::from).collect(),
    ))
}

#[cfg(test)]
mod tests {
    use std::{sync::Arc, time::Duration};

    use axum::{
        Router,
        body::{Body, to_bytes},
        http::{Method, Request, StatusCode, header},
        routing::get,
    };
    use flasharr_providers::stremio::client::StremioClient;
    use flasharr_store::SecretKey;
    use serde_json::{Value, json};
    use tokio::net::TcpListener;
    use tower::ServiceExt;

    use super::*;
    use crate::{
        bootstrap::wiring::config_services,
        http::{
            api_router,
            auth_layer::{SESSION_COOKIE, SessionUser, SessionValidator},
        },
    };

    struct AcceptAll;

    #[async_trait::async_trait]
    impl SessionValidator for AcceptAll {
        async fn validate(&self, _token: &str) -> Option<SessionUser> {
            Some(SessionUser {
                user_id: 1,
                role: flasharr_core::ports::UserRole::Admin,
            })
        }
    }

    async fn authed_call(
        state: &AppState,
        method: Method,
        path: &str,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let req = Request::builder()
            .method(method)
            .uri(path)
            .header(header::COOKIE, format!("{SESSION_COOKIE}=ok"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(body.map_or_else(Body::empty, |v| Body::from(v.to_string())))
            .unwrap();
        let resp = api_router(state.clone()).oneshot(req).await.unwrap();
        let status = resp.status();
        let bytes = to_bytes(resp.into_body(), 1024 * 1024).await.unwrap();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }

    #[tokio::test]
    async fn inspect_manifest_endpoint_rejects_non_https_and_private_ips() {
        let dir = tempfile::tempdir().unwrap();
        let services = Arc::new(
            config_services(dir.path(), SecretKey::from_bytes([9; 32]), true)
                .await
                .unwrap(),
        );
        let state = AppState::new(Arc::new(AcceptAll), Vec::new()).with_config(services);

        for bad in [
            "http://torrentio.strem.fun/manifest.json",
            "https://127.0.0.1/manifest.json",
            "https://192.168.1.50/manifest.json",
            "not-a-url",
        ] {
            let (status, body) = authed_call(
                &state,
                Method::POST,
                "/api/plugins/stremio/manifest",
                Some(json!({ "install_url": bad })),
            )
            .await;
            assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{bad}: {body}");
        }
    }

    #[tokio::test]
    async fn duplicate_stremio_install_url_returns_conflict_and_normalizes_stremio_scheme() {
        let dir = tempfile::tempdir().unwrap();
        let services = Arc::new(
            config_services(dir.path(), SecretKey::from_bytes([5; 32]), true)
                .await
                .unwrap(),
        );
        let state = AppState::new(Arc::new(AcceptAll), Vec::new()).with_config(services);

        let create_body = json!({
            "plugin": "stremio",
            "name": "Torrentio",
            "enabled": true,
            "settings": {
                "manifest_id": "com.stremio.torrentio.addon",
                "name": "Torrentio"
            },
            "secrets": {
                "install_url": "stremio://torrentio.strem.fun/torbox=SECRET_KEY_ABC/manifest.json"
            }
        });
        let (status, created) = authed_call(
            &state,
            Method::POST,
            "/api/plugin-instances",
            Some(create_body),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED, "{created}");
        assert!(!created.to_string().contains("SECRET_KEY_ABC"));

        // Installing the exact same URL (even with https:// scheme) returns 409 Conflict.
        let dup_body = json!({
            "plugin": "stremio",
            "name": "Torrentio",
            "enabled": true,
            "settings": {
                "manifest_id": "com.stremio.torrentio.addon",
                "name": "Torrentio"
            },
            "secrets": {
                "install_url": "https://torrentio.strem.fun/torbox=SECRET_KEY_ABC"
            }
        });
        let (dup_status, dup_resp) = authed_call(
            &state,
            Method::POST,
            "/api/plugin-instances",
            Some(dup_body),
        )
        .await;
        assert_eq!(dup_status, StatusCode::CONFLICT, "{dup_resp}");
    }

    #[tokio::test]
    async fn sync_stremio_enriches_legacy_addon_from_encrypted_url_without_leaking_secrets() {
        let fake_manifest = json!({
            "id": "com.stremio.torrentio.addon",
            "name": "Torrentio",
            "version": "0.0.15",
            "description": "Provides torrent streams from scraped torrent providers.",
            "logo": "https://torrentio.strem.fun/images/logo_v1.png",
            "resources": [
                "catalog",
                {
                    "name": "stream",
                    "types": ["movie", "series", "anime"],
                    "idPrefixes": ["tt", "kitsu"]
                }
            ],
            "types": ["movie", "series"],
            "catalogs": [{ "type": "anime", "id": "top" }],
            "behaviorHints": {
                "configurable": true,
                "configurationRequired": false
            }
        });

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let payload = fake_manifest.to_string();
        tokio::spawn(async move {
            let app = Router::new().route(
                "/torbox=ULTRA_SECRET_TOKEN_777/manifest.json",
                get(move || {
                    let body = payload.clone();
                    async move { ([("content-type", "application/json")], body) }
                }),
            );
            let _ = axum::serve(listener, app).await;
        });

        let dir = tempfile::tempdir().unwrap();
        let services = Arc::new(
            config_services(dir.path(), SecretKey::from_bytes([3; 32]), true)
                .await
                .unwrap(),
        );
        let state =
            AppState::new(Arc::new(AcceptAll), Vec::new()).with_config(Arc::clone(&services));

        // Simulate a legacy pre-fix addon saved with origin as name and no rich metadata,
        // Note: store https:// URL initially, or test sync_stremio_with against the local fake server!
        let legacy = json!({
            "plugin": "stremio",
            "name": "https://torrentio.strem.fun",
            "enabled": true,
            "settings": {
                "manifest_id": "https://torrentio.strem.fun",
                "name": "https://torrentio.strem.fun",
                "priority": 2
            },
            "secrets": {
                "install_url": "https://torrentio.strem.fun/torbox=ULTRA_SECRET_TOKEN_777/manifest.json"
            }
        });
        let (status, created) =
            authed_call(&state, Method::POST, "/api/plugin-instances", Some(legacy)).await;
        assert_eq!(status, StatusCode::CREATED);
        let id = created["id"].as_str().unwrap().to_owned();

        // Sync against our local fake addon server while verifying secret handling.
        let loopback_url = format!(
            "http://127.0.0.1:{}/torbox=ULTRA_SECRET_TOKEN_777/manifest.json",
            addr.port()
        );
        let synced = sync_stremio_with(&services, &id, |stored_secret| async move {
            assert_eq!(
                stored_secret,
                "https://torrentio.strem.fun/torbox=ULTRA_SECRET_TOKEN_777/manifest.json"
            );
            let client = StremioClient::for_test(Duration::from_secs(5));
            let (mut settings, latency) =
                stremio::inspect_loopback_manifest_for_test(&loopback_url, &client).await?;
            // Mirror production host naming for assertion clarity.
            settings.transport_host = "torrentio.strem.fun".into();
            settings.configure_url = Some("https://torrentio.strem.fun/configure".into());
            Ok((settings, latency))
        })
        .await
        .unwrap();

        let wire = serde_json::to_string(&synced).unwrap();
        assert!(
            !wire.contains("ULTRA_SECRET_TOKEN_777"),
            "leaked secret in sync response: {wire}"
        );
        assert_eq!(synced.instance.name, "Torrentio");
        assert_eq!(synced.manifest.manifest_id, "com.stremio.torrentio.addon");
        assert_eq!(synced.manifest.version.as_deref(), Some("0.0.15"));
        assert_eq!(synced.manifest.resources, vec!["catalog", "stream"]);
        assert_eq!(synced.manifest.types, vec!["movie", "series", "anime"]);
        assert_eq!(synced.manifest.id_prefixes, vec!["tt", "kitsu"]);
        assert_eq!(synced.manifest.catalog_count, 1);
        assert!(synced.manifest.configurable);
        assert!(synced.manifest.has_custom_config);
        assert_eq!(
            synced.instance.settings.get("priority"),
            Some(&json!(2)),
            "existing priority setting must survive sync"
        );

        // Reload via GET /api/plugin-instances and confirm rich metadata persisted in SQLite.
        let (list_status, list) =
            authed_call(&state, Method::GET, "/api/plugin-instances", None).await;
        assert_eq!(list_status, StatusCode::OK);
        assert!(!list.to_string().contains("ULTRA_SECRET_TOKEN_777"));
        assert_eq!(list[0]["name"], "Torrentio");
        assert_eq!(list[0]["settings"]["version"], "0.0.15");
        assert_eq!(list[0]["settings"]["has_custom_config"], true);
    }
}

#[cfg(test)]
mod stream_integration {
    use crate::{
        bootstrap::wiring::config_services,
        http::{
            api_router,
            auth_layer::{SESSION_COOKIE, SessionUser, SessionValidator},
            state::AppState,
        },
    };
    use axum::{
        body::{Body, to_bytes},
        http::{Request, StatusCode, header},
    };
    use serde_json::{Value, json};
    use std::sync::Arc;
    use tower::ServiceExt;
    struct Owner;
    #[async_trait::async_trait]
    impl SessionValidator for Owner {
        async fn validate(&self, _: &str) -> Option<SessionUser> {
            Some(SessionUser {
                user_id: 1,
                role: flasharr_core::ports::UserRole::Admin,
            })
        }
    }
    async fn call(
        state: &AppState,
        method: &str,
        path: &str,
        body: Value,
        auth: bool,
    ) -> Result<(StatusCode, Value), Box<dyn std::error::Error>> {
        let mut request = Request::builder()
            .method(method)
            .uri(path)
            .header(header::CONTENT_TYPE, "application/json");
        if auth {
            request = request.header(header::COOKIE, format!("{SESSION_COOKIE}=owner"));
        }
        let response = api_router(state.clone())
            .oneshot(request.body(Body::from(body.to_string()))?)
            .await?;
        let status = response.status();
        let bytes = to_bytes(response.into_body(), 1024 * 1024).await?;
        let value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        Ok((status, value))
    }
    fn assert_ciphertext(dir: &std::path::Path) -> Result<(), Box<dyn std::error::Error>> {
        for file in std::fs::read_dir(dir)? {
            let path = file?.path();
            if path.is_file() {
                assert!(
                    !std::fs::read(path)?
                        .windows(b"synthetic-key".len())
                        .any(|w| w == b"synthetic-key")
                );
            }
        }
        Ok(())
    }
    async fn assert_official_embed(state: &AppState) -> Result<(), Box<dyn std::error::Error>> {
        let (status, playback) = call(
            state,
            "POST",
            "/api/sources/materialize",
            json!({"video_id":"AbC012_-xyz"}),
            true,
        )
        .await?;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            playback["embed_url"],
            "https://www.youtube.com/embed/AbC012_-xyz"
        );
        Ok(())
    }
    async fn assert_legacy_materialize(state: &AppState) -> Result<(), Box<dyn std::error::Error>> {
        let legacy =
            json!({"materialize_id":"old-handle","refresh_handle":null,"egress_proxy_url":null});
        let decoded: crate::http::dto::sources::MaterializeRequestDto =
            serde_json::from_value(legacy.clone())?;
        assert_eq!(decoded.materialize_id.as_deref(), Some("old-handle"));
        let (status, _) = call(state, "POST", "/api/sources/materialize", legacy, true).await?;
        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
        Ok(())
    }
    #[tokio::test]
    async fn official_routes_require_auth_in_real_router() -> Result<(), Box<dyn std::error::Error>>
    {
        let state = AppState::new(Arc::new(crate::http::auth_layer::RejectAllSessions), vec![]);
        for (method, path, body) in [
            ("GET", "/api/youtube/search?q=example", Value::Null),
            ("GET", "/api/youtube/video/AbC012_-xyz", Value::Null),
            ("GET", "/api/youtube/transcript/AbC012_-xyz", Value::Null),
            ("POST", "/api/youtube/test", json!({})),
            (
                "POST",
                "/api/sources/materialize",
                json!({"video_id":"AbC012_-xyz"}),
            ),
        ] {
            assert_eq!(
                call(&state, method, path, body, false).await?.0,
                StatusCode::UNAUTHORIZED
            );
        }
        Ok(())
    }
    #[tokio::test]
    async fn invalid_source_settings_never_persist() -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        let config = Arc::new(
            config_services(
                dir.path(),
                flasharr_store::SecretKey::from_bytes([8; 32]),
                false,
            )
            .await?,
        );
        let state = AppState::new(Arc::new(Owner), vec![]).with_config(config.clone());
        for (plugin, settings) in [
            ("web_stream", json!({"base_url":"https://127.0.0.1/api"})),
            (
                "nuvio",
                json!({"manifest_url":"http://example.com/manifest.json"}),
            ),
        ] {
            let (status, response) = call(&state,"POST","/api/plugin-instances",json!({"plugin":plugin,"name":"Invalid","enabled":true,"settings":settings,"secrets":{}}),true).await?;
            assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
            assert!(!response.to_string().contains("synthetic-key"));
        }
        assert!(config.plugins.list().await?.is_empty());
        assert!(config.registry.instances().is_empty());
        Ok(())
    }
    #[tokio::test]
    async fn encrypted_youtube_crud_hot_reload_auth_and_legacy_materialize()
    -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        let config = Arc::new(
            config_services(
                dir.path(),
                flasharr_store::SecretKey::from_bytes([7; 32]),
                false,
            )
            .await?,
        );
        let state = AppState::new(Arc::new(Owner), vec![]).with_config(config.clone());
        let payload = json!({"plugin":"youtube","name":"Official","enabled":true,"settings":{},"secrets":{"api_key":"synthetic-key-one"}});
        assert_eq!(
            call(
                &state,
                "POST",
                "/api/plugin-instances",
                payload.clone(),
                false
            )
            .await?
            .0,
            StatusCode::UNAUTHORIZED
        );
        let (status, created) =
            call(&state, "POST", "/api/plugin-instances", payload, true).await?;
        assert_eq!(status, StatusCode::CREATED);
        assert!(!created.to_string().contains("synthetic-key"));
        let id = created["id"].as_str().ok_or("missing id")?;
        assert_eq!(
            config
                .secrets
                .get(id, "api_key")
                .await?
                .ok_or("missing secret")?
                .expose(),
            "synthetic-key-one"
        );
        let old =
            super::super::youtube::provider(&state).map_err(|error| error.message().to_owned())?;
        let path = format!("/api/plugin-instances/{id}");
        let update = json!({"name":"Rotated","enabled":true,"settings":{},"secrets":{"api_key":"synthetic-key-two"}});
        let (status, updated) = call(&state, "PUT", &path, update, true).await?;
        assert_eq!(status, StatusCode::OK);
        assert!(!updated.to_string().contains("synthetic-key"));
        assert_eq!(
            config
                .secrets
                .get(id, "api_key")
                .await?
                .ok_or("missing rotated key")?
                .expose(),
            "synthetic-key-two"
        );
        let fresh =
            super::super::youtube::provider(&state).map_err(|error| error.message().to_owned())?;
        assert!(!Arc::ptr_eq(&old, &fresh));
        assert_official_embed(&state).await?;
        assert_legacy_materialize(&state).await?;
        let (status, listed) =
            call(&state, "GET", "/api/plugin-instances", Value::Null, true).await?;
        assert_eq!(status, StatusCode::OK);
        assert!(!listed.to_string().contains("synthetic-key"));
        assert_ciphertext(dir.path())?;
        call(&state, "DELETE", &path, Value::Null, true).await?;
        assert!(config.secrets.get(id, "api_key").await?.is_none());
        assert!(super::super::youtube::provider(&state).is_err());
        assert_ciphertext(dir.path())?;
        Ok(())
    }
}

#[cfg(test)]
mod stream_factory_integration {
    use crate::bootstrap::wiring::config_services;
    use flasharr_core::app::plugins::InstanceInput;
    use serde_json::json;
    use std::{collections::HashMap, sync::Arc};
    #[tokio::test]
    async fn web_nuvio_secret_merge_search_reload_and_redaction()
    -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        let config = config_services(
            dir.path(),
            flasharr_store::SecretKey::from_bytes([6; 32]),
            false,
        )
        .await?;
        let settings = serde_json::from_value(
            json!({"preset":"generic","base_url":"https://example.com/api","mirror_urls":"[]","timeout_ms":1000,"remote_manifest_url":null}),
        )?;
        let mut input = InstanceInput {
            name: "Web".into(),
            enabled: true,
            settings,
            secrets: HashMap::from([
                (
                    "headers".into(),
                    Some("{\"Authorization\":\"synthetic-token\"}".into()),
                ),
                ("aes_key".into(), Some("00".repeat(32))),
            ]),
        };
        let created = config.plugins.create("web_stream", input.clone()).await?;
        assert!(!format!("{created:?}").contains("synthetic-token"));
        let old = config
            .registry
            .instance(&created.id)
            .ok_or("missing web")?
            .instance
            .search
            .ok_or("missing search")?;
        assert_eq!(config.registry.search_sources().len(), 1);
        input.name = "Changed".into();
        input.secrets.clear();
        config.plugins.update(&created.id, input.clone()).await?;
        let new = config
            .registry
            .instance(&created.id)
            .ok_or("missing reloaded web")?
            .instance
            .search
            .ok_or("missing search")?;
        assert!(!Arc::ptr_eq(&old, &new));
        assert!(config.secrets.is_set(&created.id, "headers").await?);
        input.secrets.insert("headers".into(), None);
        input.secrets.insert("aes_key".into(), None);
        config.plugins.update(&created.id, input).await?;
        assert!(!config.secrets.is_set(&created.id, "headers").await?);
        config.plugins.delete(&created.id).await?;
        assert!(config.registry.search_sources().is_empty());
        let nuvio = InstanceInput {
            name: "Nuvio".into(),
            enabled: true,
            settings: serde_json::from_value(
                json!({"manifest_url":"https://example.com/manifest.json"}),
            )?,
            secrets: HashMap::new(),
        };
        let installed = config.plugins.create("nuvio", nuvio).await?;
        assert_eq!(config.registry.search_sources().len(), 1);
        config.plugins.delete(&installed.id).await?;
        assert!(config.registry.search_sources().is_empty());
        Ok(())
    }
}
