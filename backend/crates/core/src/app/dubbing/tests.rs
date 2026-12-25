use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use serde_json::{json, Value};

use super::*;
use crate::{
    app::{
        embedded_arr::{
            CatalogCollection, CatalogEpisode, CatalogFile, CatalogMediaKind, CatalogMovie,
            CatalogSeason, CatalogSeries, EmbeddedCatalogStore, FakeEmbeddedCatalogStore,
        },
        events::EventBus,
        settings::SettingsService,
    },
    domain::{CoreError, ErrorClass},
    ports::Secret,
    testing::{InMemorySecretStore, InMemorySettingsRepo},
};

struct RecordedCall {
    method: DubbingMethod,
    path: String,
    body: Option<Value>,
}

struct FakeDubbingClient {
    health_status: Mutex<u16>,
    json_status: Mutex<u16>,
    json_body: Mutex<Value>,
    calls: Mutex<Vec<RecordedCall>>,
}

impl FakeDubbingClient {
    fn new(health_status: u16) -> Self {
        Self {
            health_status: Mutex::new(health_status),
            json_status: Mutex::new(200),
            json_body: Mutex::new(json!({ "ok": true })),
            calls: Mutex::new(Vec::new()),
        }
    }
}

#[async_trait]
impl DubbingClient for FakeDubbingClient {
    async fn health(
        &self,
        _base_url: &str,
        _api_key: Option<&Secret>,
        _timeout_ms: u64,
    ) -> Result<DubbingJsonResponse, CoreError> {
        Ok(DubbingJsonResponse {
            status: *self.health_status.lock().unwrap(),
            body: json!({ "status": "ok" }),
        })
    }

    async fn request_json(
        &self,
        _base_url: &str,
        _api_key: &Secret,
        method: DubbingMethod,
        path_and_query: &str,
        body: Option<Value>,
    ) -> Result<DubbingJsonResponse, CoreError> {
        self.calls.lock().unwrap().push(RecordedCall {
            method,
            path: path_and_query.to_owned(),
            body,
        });
        Ok(DubbingJsonResponse {
            status: *self.json_status.lock().unwrap(),
            body: self.json_body.lock().unwrap().clone(),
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
            content_type: "audio/mpeg".to_owned(),
            bytes: vec![1, 2, 3],
        })
    }
}

async fn seeded_catalog() -> Arc<FakeEmbeddedCatalogStore> {
    let store = Arc::new(FakeEmbeddedCatalogStore::with_seeded_defaults());
    let movie = store
        .save_movie(
            &CatalogMovie {
                tmdb_id: 603,
                title: "The Matrix".to_owned(),
                root_folder_id: 1,
                folder_path: "/data/media/movies/The Matrix".to_owned(),
                quality_profile_id: 1,
                imdb_id: Some("tt0133093".to_owned()),
                ..CatalogMovie::default()
            },
            10,
        )
        .await
        .unwrap();
    store
        .register_movie_file(
            movie.id,
            &CatalogFile {
                kind: CatalogMediaKind::Movie,
                movie_id: Some(movie.id),
                relative_path: "The Matrix.mkv".to_owned(),
                absolute_path: "/data/media/movies/The Matrix/The Matrix.mkv".to_owned(),
                probed_json: json!({
                    "container": "matroska",
                    "audio_tracks": [{ "codec": "EAC3", "language": "eng", "title": "English" }],
                    "subtitle_tracks": [{ "codec": "SRT", "language": "eng" }]
                })
                .to_string(),
                ..CatalogFile::default()
            },
            true,
            10,
        )
        .await
        .unwrap();

    store
        .upsert_collection_by_tmdb(
            &CatalogCollection {
                tmdb_id: 2344,
                title: "The Matrix Collection".to_owned(),
                movie_ids: vec![movie.id],
                ..CatalogCollection::default()
            },
            10,
        )
        .await
        .unwrap();
    let col = store.list_collections().await.unwrap().remove(0);
    store
        .attach_collection_movies(col.id, &[movie.tmdb_id], 10)
        .await
        .unwrap();

    let series = store
        .insert_series(
            &CatalogSeries {
                tvdb_id: 346739,
                tmdb_id: Some(12225),
                imdb_id: Some("tt0436992".to_owned()),
                title: "Peppa Pig".to_owned(),
                root_folder_id: 1,
                folder_path: "/data/media/tv/Peppa Pig".to_owned(),
                quality_profile_id: 1,
                ..CatalogSeries::default()
            },
            &[CatalogSeason {
                season_number: 3,
                monitored: false,
                ..CatalogSeason::default()
            }],
            &[
                CatalogEpisode {
                    season_number: 3,
                    episode_number: 1,
                    title: "Work and Play".to_owned(),
                    ..CatalogEpisode::default()
                },
                CatalogEpisode {
                    season_number: 3,
                    episode_number: 2,
                    title: "The Rainbow".to_owned(),
                    ..CatalogEpisode::default()
                },
            ],
            10,
        )
        .await
        .unwrap();
    store
        .register_episode_file(
            series.id,
            &[(3, 1)],
            &CatalogFile {
                kind: CatalogMediaKind::Episode,
                series_id: Some(series.id),
                relative_path: "S03E01.mkv".to_owned(),
                absolute_path: "/data/media/tv/Peppa Pig/S03E01.mkv".to_owned(),
                probed_json: "{}".to_owned(),
                ..CatalogFile::default()
            },
            true,
            10,
        )
        .await
        .unwrap();
    store
        .register_episode_file(
            series.id,
            &[(3, 2)],
            &CatalogFile {
                kind: CatalogMediaKind::Episode,
                series_id: Some(series.id),
                relative_path: "S03E02.mkv".to_owned(),
                absolute_path: "/data/media/tv/Peppa Pig/S03E02.mkv".to_owned(),
                probed_json: "{}".to_owned(),
                ..CatalogFile::default()
            },
            true,
            10,
        )
        .await
        .unwrap();
    store
}

#[tokio::test]
async fn five_scope_expansion_keeps_ids_strictly_separated() {
    let catalog = seeded_catalog().await;
    let movie = catalog.list_movies().await.unwrap().remove(0);
    let series = catalog.list_series().await.unwrap().remove(0);
    let col = catalog.list_collections().await.unwrap().remove(0);
    let episodes = catalog.list_episodes(series.id).await.unwrap();
    let ep1_file_id = episodes[0].file_id.unwrap();

    // 1. movie
    let m = expand_scope(
        catalog.as_ref(),
        DubbingScope::Movie,
        &format!("movie:{}", movie.id),
    )
    .await
    .unwrap();
    assert_eq!(m.items.len(), 1);
    assert_eq!(m.items[0].library_movie_id, Some(movie.id));
    assert_eq!(m.items[0].tmdb_id, Some(603));
    assert_eq!(m.items[0].imdb_id.as_deref(), Some("tt0133093"));
    assert_eq!(m.items[0].audio_tracks.len(), 1);
    assert_eq!(m.items[0].subtitle_tracks.len(), 1);

    // 2. episode (both ep:<file_id> and tv:<series_id>:s03e01)
    let e_file = expand_scope(
        catalog.as_ref(),
        DubbingScope::Episode,
        &format!("ep:{ep1_file_id}"),
    )
    .await
    .unwrap();
    assert_eq!(e_file.items[0].library_series_id, Some(series.id));
    assert_eq!(e_file.items[0].library_file_id, ep1_file_id);
    assert_eq!(e_file.items[0].tmdb_id, Some(12225));
    assert_eq!(e_file.items[0].tvdb_id, Some(346739));
    assert_eq!(e_file.items[0].imdb_id.as_deref(), Some("tt0436992"));
    assert_eq!(e_file.items[0].season_number, Some(3));
    assert_eq!(e_file.items[0].episode_number, Some(1));

    let e_se = expand_scope(
        catalog.as_ref(),
        DubbingScope::Episode,
        &format!("tv:{}:s03e01", series.id),
    )
    .await
    .unwrap();
    assert_eq!(e_se.items[0].library_file_id, ep1_file_id);

    // 3. season
    let s = expand_scope(
        catalog.as_ref(),
        DubbingScope::Season,
        &format!("tv:{}:s03", series.id),
    )
    .await
    .unwrap();
    assert_eq!(s.items.len(), 2);
    assert_eq!(s.items[0].episode_number, Some(1));
    assert_eq!(s.items[1].episode_number, Some(2));

    // 4. series
    let tv = expand_scope(
        catalog.as_ref(),
        DubbingScope::Series,
        &format!("tv:{}", series.id),
    )
    .await
    .unwrap();
    assert_eq!(tv.items.len(), 2);

    // 5. collection
    let c = expand_scope(
        catalog.as_ref(),
        DubbingScope::Collection,
        &format!("col:{}", col.id),
    )
    .await
    .unwrap();
    assert_eq!(c.items.len(), 1);
    assert_eq!(c.items[0].library_movie_id, Some(movie.id));
}

#[tokio::test]
async fn config_never_returns_secret_and_capability_tracks_health() {
    let bus = Arc::new(EventBus::new(16, 16));
    let settings = Arc::new(
        SettingsService::new(Arc::new(InMemorySettingsRepo::new()), bus)
            .with_section::<crate::app::settings::DubbingSettings>(),
    );
    let secrets = Arc::new(InMemorySecretStore::new());
    let catalog = seeded_catalog().await;
    let client = Arc::new(FakeDubbingClient::new(200));
    let svc = DubbingService::new(settings, secrets, catalog, Arc::clone(&client) as _, None);

    assert!(!svc.is_capability_active().await);

    let view = svc
        .update_config(UpdateDubbingConfig {
            enabled: true,
            url: "http://192.168.1.200:8787/".to_owned(),
            default_model: "eleven_flash_v2_5".to_owned(),
            default_target_language: "vi".to_owned(),
            default_mix_mode: "demucs".to_owned(),
            default_output_mode: "new_file".to_owned(),
            api_key: Some("super-secret-dubarr-key".to_owned()),
            ..UpdateDubbingConfig::default()
        })
        .await
        .unwrap();
    assert!(view.api_key_set);
    assert_eq!(view.url, "http://192.168.1.200:8787");
    assert!(!serde_json::to_string(&view)
        .unwrap()
        .contains("super-secret-dubarr-key"));

    assert!(svc.is_capability_active().await);

    *client.health_status.lock().unwrap() = 503;
    svc.invalidate_health_cache().await;
    assert!(!svc.is_capability_active().await);
}

#[tokio::test]
async fn plan_batch_requires_client_request_id_and_enforces_safe_defaults() {
    let bus = Arc::new(EventBus::new(16, 16));
    let settings = Arc::new(
        SettingsService::new(Arc::new(InMemorySettingsRepo::new()), bus)
            .with_section::<crate::app::settings::DubbingSettings>(),
    );
    let secrets = Arc::new(InMemorySecretStore::new());
    let catalog = seeded_catalog().await;
    let client = Arc::new(FakeDubbingClient::new(200));
    let svc = DubbingService::new(settings, secrets, catalog, Arc::clone(&client) as _, None);
    svc.update_config(UpdateDubbingConfig {
        enabled: true,
        url: "http://192.168.1.200:8787".to_owned(),
        default_model: "eleven_flash_v2_5".to_owned(),
        default_target_language: "vi".to_owned(),
        default_mix_mode: "demucs".to_owned(),
        default_output_mode: "new_file".to_owned(),
        api_key: Some("k".to_owned()),
        ..UpdateDubbingConfig::default()
    })
    .await
    .unwrap();

    let err = svc
        .plan_batch(json!({ "scope": "movie" }))
        .await
        .unwrap_err();
    assert_eq!(err.class(), &ErrorClass::Invalid);

    *client.json_status.lock().unwrap() = 409;
    let res = svc
        .plan_batch(json!({
            "scope": "episode",
            "client_request_id": "req-1",
            "items": []
        }))
        .await
        .unwrap();
    assert_eq!(res.status, 409);

    let calls = client.calls.lock().unwrap();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].method, DubbingMethod::Post);
    assert_eq!(calls[0].path, "/api/v1/batches/plan");
    let sent = calls[0].body.as_ref().unwrap();
    assert_eq!(sent["options"]["output_policy"]["mode"], "new_file");
    assert_eq!(sent["options"]["output_policy"]["auto_publish"], false);
}

#[tokio::test]
async fn notify_imported_media_skips_when_disabled_or_missing_key() {
    let bus = Arc::new(EventBus::new(16, 16));
    let settings = Arc::new(
        SettingsService::new(Arc::new(InMemorySettingsRepo::new()), bus)
            .with_section::<crate::app::settings::DubbingSettings>(),
    );
    let secrets = Arc::new(InMemorySecretStore::new());
    let catalog = seeded_catalog().await;
    let client = Arc::new(FakeDubbingClient::new(200));
    let svc = DubbingService::new(
        settings,
        secrets,
        Arc::clone(&catalog) as _,
        Arc::clone(&client) as _,
        None,
    );

    let series = catalog.list_series().await.unwrap().remove(0);
    let ep_file = catalog
        .list_files_for_series(series.id)
        .await
        .unwrap()
        .remove(0);

    // 1. Both enabled=false and auto_dub_enabled=false -> no calls
    svc.notify_imported_media(std::slice::from_ref(&ep_file), false)
        .await
        .unwrap();
    assert!(client.calls.lock().unwrap().is_empty());

    // 2. enabled=true, auto_dub_enabled=false -> no calls
    svc.update_config(UpdateDubbingConfig {
        enabled: true,
        auto_dub_enabled: false,
        api_key: Some("k-test".to_owned()),
        ..UpdateDubbingConfig::default()
    })
    .await
    .unwrap();
    svc.notify_imported_media(std::slice::from_ref(&ep_file), false)
        .await
        .unwrap();
    assert!(client.calls.lock().unwrap().is_empty());

    // 3. enabled=true, auto_dub_enabled=true, missing API key -> no calls
    svc.update_config(UpdateDubbingConfig {
        enabled: true,
        auto_dub_enabled: true,
        api_key: Some("".to_owned()),
        ..UpdateDubbingConfig::default()
    })
    .await
    .unwrap();
    svc.notify_imported_media(&[ep_file], false).await.unwrap();
    assert!(client.calls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn notify_imported_media_enriches_episode_and_movie_with_idempotency_key() {
    let bus = Arc::new(EventBus::new(16, 16));
    let settings = Arc::new(
        SettingsService::new(Arc::new(InMemorySettingsRepo::new()), bus)
            .with_section::<crate::app::settings::DubbingSettings>(),
    );
    let secrets = Arc::new(InMemorySecretStore::new());
    let catalog = seeded_catalog().await;
    let client = Arc::new(FakeDubbingClient::new(200));
    let svc = DubbingService::new(
        settings,
        secrets,
        Arc::clone(&catalog) as _,
        Arc::clone(&client) as _,
        None,
    );

    svc.update_config(UpdateDubbingConfig {
        enabled: true,
        default_model: "eleven_v3".to_owned(),
        default_mix_mode: "demucs".to_owned(),
        auto_dub_enabled: true,
        auto_dub_auto_approve: true,
        auto_dub_max_unknown_bps: None,
        auto_dub_budget_cap_cents: Some(500),
        api_key: Some("k-test".to_owned()),
        ..UpdateDubbingConfig::default()
    })
    .await
    .unwrap();

    let series = catalog.list_series().await.unwrap().remove(0);
    let mut ep_file = catalog
        .list_files_for_series(series.id)
        .await
        .unwrap()
        .remove(0);
    ep_file.size_bytes = 123_456;

    let movie = catalog.list_movies().await.unwrap().remove(0);
    let mut movie_file = catalog
        .list_files_for_movie(movie.id)
        .await
        .unwrap()
        .remove(0);
    movie_file.size_bytes = 654_321;

    svc.notify_imported_media(&[ep_file.clone(), movie_file.clone()], true)
        .await
        .unwrap();

    let calls = client.calls.lock().unwrap();
    assert_eq!(calls.len(), 2);

    assert_eq!(calls[0].method, DubbingMethod::Post);
    assert_eq!(calls[0].path, "/api/v1/webhooks/flasharr/imported");
    let ep_body = calls[0].body.as_ref().unwrap();
    assert_eq!(ep_body["canonical_path"], ep_file.absolute_path);
    assert_eq!(ep_body["media_type"], "episode");
    assert_eq!(ep_body["label"], "S03E01");
    assert_eq!(ep_body["scope_key"], "tmdb:tv:12225");
    assert_eq!(ep_body["library_series_id"], series.id);
    assert_eq!(ep_body["library_file_id"], ep_file.id);
    assert_eq!(ep_body["tmdb_id"], 12225);
    assert_eq!(ep_body["tvdb_id"], 346739);
    assert_eq!(ep_body["imdb_id"], "tt0436992");
    assert_eq!(ep_body["season_number"], 3);
    assert_eq!(ep_body["episode_number"], 1);
    assert_eq!(ep_body["was_upgrade"], true);
    // Thin-payload contract: pipeline settings must NOT be sent on the webhook.
    assert!(ep_body.get("auto_approve").is_none());
    assert!(ep_body.get("unknown_rate_threshold").is_none());
    assert!(ep_body.get("budget_cap_usd").is_none());
    assert!(ep_body.get("model").is_none());
    assert!(ep_body.get("mix_mode").is_none());
    assert_eq!(
        ep_body["idempotency_key"],
        format!("flasharr-import:{}:123456", ep_file.id)
    );

    let mv_body = calls[1].body.as_ref().unwrap();
    assert_eq!(mv_body["canonical_path"], movie_file.absolute_path);
    assert_eq!(mv_body["media_type"], "movie");
    assert_eq!(mv_body["label"], "The Matrix");
    assert_eq!(mv_body["scope_key"], "tmdb:movie:603");
    assert_eq!(mv_body["library_movie_id"], movie.id);
    assert_eq!(mv_body["tmdb_id"], 603);
    assert_eq!(mv_body["imdb_id"], "tt0133093");
    assert!(mv_body.get("auto_approve").is_none());
    assert!(mv_body.get("unknown_rate_threshold").is_none());
    assert!(mv_body.get("budget_cap_usd").is_none());
    assert!(mv_body.get("model").is_none());
    assert!(mv_body.get("mix_mode").is_none());
    assert_eq!(
        mv_body["idempotency_key"],
        format!("flasharr-import:{}:654321", movie_file.id)
    );
}

#[tokio::test]
async fn notify_imported_media_falls_back_to_canonical_path_and_ignores_upstream_errors() {
    let bus = Arc::new(EventBus::new(16, 16));
    let settings = Arc::new(
        SettingsService::new(Arc::new(InMemorySettingsRepo::new()), bus)
            .with_section::<crate::app::settings::DubbingSettings>(),
    );
    let secrets = Arc::new(InMemorySecretStore::new());
    let catalog = seeded_catalog().await;
    let client = Arc::new(FakeDubbingClient::new(200));
    *client.json_status.lock().unwrap() = 502;
    let svc = DubbingService::new(settings, secrets, catalog, Arc::clone(&client) as _, None);

    svc.update_config(UpdateDubbingConfig {
        enabled: true,
        auto_dub_enabled: true,
        api_key: Some("k-test".to_owned()),
        ..UpdateDubbingConfig::default()
    })
    .await
    .unwrap();

    let orphan_file = CatalogFile {
        id: 999,
        kind: CatalogMediaKind::Episode,
        series_id: Some(888_888),
        relative_path: "Season 01/Show - S01E05.mkv".to_owned(),
        absolute_path: "/data/media/tv/Show/Season 01/Show - S01E05.mkv".to_owned(),
        size_bytes: 42_000,
        ..CatalogFile::default()
    };

    svc.notify_imported_media(&[orphan_file], false)
        .await
        .unwrap();

    let calls = client.calls.lock().unwrap();
    assert_eq!(calls.len(), 1);
    let body = calls[0].body.as_ref().unwrap();
    assert_eq!(
        body["canonical_path"],
        "/data/media/tv/Show/Season 01/Show - S01E05.mkv"
    );
    assert_eq!(body["media_type"], "episode");
    assert_eq!(body["label"], "Show - S01E05");
    assert!(body["tmdb_id"].is_null());
    assert_eq!(body["idempotency_key"], "flasharr-import:999:42000");
}

#[tokio::test]
async fn notify_imported_media_omits_legacy_pipeline_settings_even_when_configured() {
    let bus = Arc::new(EventBus::new(16, 16));
    let settings = Arc::new(
        SettingsService::new(Arc::new(InMemorySettingsRepo::new()), bus)
            .with_section::<crate::app::settings::DubbingSettings>(),
    );
    let secrets = Arc::new(InMemorySecretStore::new());
    let catalog = seeded_catalog().await;
    let client = Arc::new(FakeDubbingClient::new(200));
    let svc = DubbingService::new(
        settings,
        secrets,
        Arc::clone(&catalog) as _,
        Arc::clone(&client) as _,
        None,
    );

    svc.update_config(UpdateDubbingConfig {
        enabled: true,
        auto_dub_enabled: true,
        default_model: "eleven_v3".to_owned(),
        default_mix_mode: "ducking".to_owned(),
        auto_dub_auto_approve: false,
        auto_dub_max_unknown_bps: Some(500),
        auto_dub_budget_cap_cents: Some(500),
        api_key: Some("k-test".to_owned()),
        ..UpdateDubbingConfig::default()
    })
    .await
    .unwrap();

    let series = catalog.list_series().await.unwrap().remove(0);
    let ep_file = catalog
        .list_files_for_series(series.id)
        .await
        .unwrap()
        .remove(0);

    svc.notify_imported_media(&[ep_file], false).await.unwrap();

    let calls = client.calls.lock().unwrap();
    assert_eq!(calls.len(), 1);
    let body = calls[0].body.as_ref().unwrap();
    assert!(body.get("model").is_none());
    assert!(body.get("mix_mode").is_none());
    assert!(body.get("auto_approve").is_none());
    assert!(body.get("unknown_rate_threshold").is_none());
    assert!(body.get("budget_cap_usd").is_none());
}
