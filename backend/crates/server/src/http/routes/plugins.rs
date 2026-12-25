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

use axum::{extract::State, http::StatusCode, Json};
use flasharr_core::{app::plugins::InstanceInput, domain::CoreError, ports::PluginInstanceRecord};
use flasharr_providers::stremio::{
    self, manifest::parse_install_url, StremioSettings, INSTALL_URL_SECRET, MAX_ADDONS,
    PRIORITY_SETTING,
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
    let view = state.config()?.plugins.update(&id, input).await?;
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
        body::{to_bytes, Body},
        http::{header, Method, Request, StatusCode},
        routing::get,
        Router,
    };
    use flasharr_providers::stremio::client::StremioClient;
    use flasharr_store::SecretKey;
    use serde_json::{json, Value};
    use tokio::net::TcpListener;
    use tower::ServiceExt;

    use super::*;
    use crate::{
        bootstrap::wiring::config_services,
        http::{
            api_router,
            auth_layer::{SessionUser, SessionValidator, SESSION_COOKIE},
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
