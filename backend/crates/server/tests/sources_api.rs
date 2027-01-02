//! Integration tests for Phase 1 telemetry and Phase 2 S2S source API (ADR-0021).

use std::sync::Arc;

use axum::{
    body::{to_bytes, Body},
    http::{header, Method, Request, StatusCode},
};
use flasharr_core::{
    app::{
        acquisition::planner::plan_for,
        plugins::{InstanceConfig, PluginDescriptor, PluginFactory, PluginInstance, PortKind},
        registry::Registry,
        sources::{DirectEgressInfo, NoLocalSources, SourceLookupService},
    },
    domain::{
        ids::{ProviderId, SourceId},
        locator::{Locator, SensitiveUrl, StreamFormat, StreamHeader},
        CoreError, Timestamp,
    },
    ports::{
        PluginInstanceRecord, PluginInstanceRepo, RawCandidate, SearchCaps, SearchQuery,
        SearchSource,
    },
    testing::{
        FakeProviderHealth, FixedProviders, InMemoryPluginInstanceRepo, InMemorySecretStore,
        SequentialIds,
    },
};
use flasharr_server::http::{
    api_router,
    auth_layer::{SessionUser, SessionValidator},
    state::AppState,
};
use serde_json::{json, Value};
use tower::ServiceExt;

struct AlwaysAuth;

#[async_trait::async_trait]
impl SessionValidator for AlwaysAuth {
    async fn validate(&self, token: &str) -> Option<SessionUser> {
        (token == "ok-token").then_some(SessionUser {
            user_id: 1,
            role: flasharr_core::ports::UserRole::Admin,
        })
    }
}

struct MockStreamSource;

#[async_trait::async_trait]
impl SearchSource for MockStreamSource {
    fn id(&self) -> SourceId {
        match SourceId::new("mock-stremio") {
            Ok(id) => id,
            Err(e) => unreachable!("static valid id: {e}"),
        }
    }

    fn capabilities(&self) -> SearchCaps {
        SearchCaps {
            movies: true,
            ..SearchCaps::default()
        }
    }

    async fn search(&self, _query: &SearchQuery) -> Result<Vec<RawCandidate>, CoreError> {
        Ok(vec![RawCandidate {
            name: "Inception 1080p HLS".to_owned(),
            file_name: None,
            size_bytes: None,
            locator: Locator::Stream {
                url: SensitiveUrl::new("https://secret-cdn.example/master.m3u8?tok=XYZ"),
                format: StreamFormat::Hls,
                is_hls: true,
                is_dash: false,
                required_headers: vec![StreamHeader {
                    name: "Referer".to_owned(),
                    value: "https://addon.example/".to_owned(),
                }],
                ip_bound: true,
                source_id: None,
                stream_label: None,
            },
            info_hash: None,
            seeders: None,
            origin_label: Some("MovieBox".to_owned()),
            cache_hint: None,
            files: Vec::new(),
        }])
    }
}

struct MockFactory;

impl PluginFactory for MockFactory {
    fn build(&self, _config: &InstanceConfig) -> Result<PluginInstance, CoreError> {
        let mut inst = PluginInstance::health_only(Arc::new(FakeProviderHealth::new()));
        inst.search = Some(Arc::new(MockStreamSource));
        Ok(inst)
    }
}

async fn build_state() -> AppState {
    let repo = Arc::new(InMemoryPluginInstanceRepo::default());
    let _ = repo
        .upsert(&PluginInstanceRecord {
            created_at: Timestamp(1),
            id: "mock-stremio".to_owned(),
            plugin: "stremio".to_owned(),
            name: "Mock Stremio".to_owned(),
            enabled: true,
            settings_json: "{}".to_owned(),
            updated_at: Timestamp(1),
        })
        .await;
    let secrets = Arc::new(InMemorySecretStore::default());
    let desc = PluginDescriptor {
        plugin: "stremio",
        name: "Mock Stremio",
        ports: vec![PortKind::SearchSource],
        fields: vec![],
        factory: Arc::new(MockFactory),
    };
    let reg = Arc::new(Registry::new(vec![desc], repo, secrets));
    let _ = reg.load_all().await;
    let svc = Arc::new(SourceLookupService::new(
        reg,
        Arc::new(NoLocalSources),
        Arc::new(DirectEgressInfo),
        Arc::new(SequentialIds::new("src")),
    ));
    AppState::new(Arc::new(AlwaysAuth), vec![]).with_sources(svc)
}

async fn send(
    state: AppState,
    method: Method,
    uri: &str,
    auth: bool,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let mut builder = Request::builder().method(method).uri(uri);
    if auth {
        builder = builder.header(header::COOKIE, "flasharr_session=ok-token");
    }
    let req_body = match body {
        Some(v) => {
            builder = builder.header(header::CONTENT_TYPE, "application/json");
            Body::from(v.to_string())
        }
        None => Body::empty(),
    };
    let resp = api_router(state)
        .oneshot(match builder.body(req_body) {
            Ok(r) => r,
            Err(e) => {
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    json!({ "err": e.to_string() }),
                )
            }
        })
        .await
        .unwrap_or_else(|_| unreachable!());
    let status = resp.status();
    let bytes = to_bytes(resp.into_body(), 1024 * 1024)
        .await
        .unwrap_or_default();
    let json = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    (status, json)
}

#[tokio::test]
async fn sources_and_telemetry_require_authentication() {
    let state = build_state().await;
    for (method, uri) in [
        (
            Method::GET,
            "/api/sources/lookup?kind=movie&imdb_id=tt1375666",
        ),
        (Method::POST, "/api/sources/materialize"),
        (Method::GET, "/api/system/telemetry"),
    ] {
        let (status, _) = send(state.clone(), method, uri, false, None).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{uri}");
    }
}

#[tokio::test]
async fn lookup_withholds_secret_url_and_materialize_returns_it() {
    let state = build_state().await;
    let (status, lookup) = send(
        state.clone(),
        Method::GET,
        "/api/sources/lookup?kind=movie&imdb_id=tt1375666&mode=fast",
        true,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let raw = lookup.to_string();
    assert!(!raw.contains("secret-cdn.example"));
    assert!(!raw.contains("tok=XYZ"));
    let handle = lookup["sources"][0]["materialize_id"]
        .as_str()
        .unwrap_or_default()
        .to_owned();
    assert!(!handle.is_empty());

    let (m_status, mat) = send(
        state.clone(),
        Method::POST,
        "/api/sources/materialize",
        true,
        Some(json!({ "materialize_id": handle })),
    )
    .await;
    assert_eq!(m_status, StatusCode::OK);
    assert_eq!(mat["is_hls"], true);
    assert_eq!(mat["egress_tag"], "direct");
    assert_eq!(mat["url"], "https://secret-cdn.example/master.m3u8?tok=XYZ");

    let refresh = mat["refresh_handle"]
        .as_str()
        .unwrap_or_default()
        .to_owned();
    assert!(!refresh.is_empty());
    let (r_status, remat) = send(
        state,
        Method::POST,
        "/api/sources/materialize",
        true,
        Some(json!({ "refresh_handle": refresh })),
    )
    .await;
    assert_eq!(r_status, StatusCode::OK);
    assert_eq!(
        remat["url"],
        "https://secret-cdn.example/master.m3u8?tok=XYZ"
    );
}

#[tokio::test]
async fn telemetry_endpoint_returns_expected_shape() {
    let state = build_state().await;
    let (status, body) = send(state, Method::GET, "/api/system/telemetry", true, None).await;
    assert_eq!(status, StatusCode::OK);
    assert!(body["providers"].is_array());
    assert!(body["hosts"].is_array());
    assert!(body["egress_tag"].is_string());
}

#[test]
fn acquisition_planner_rejects_locator_dash_stream() {
    let providers = FixedProviders::new(vec![], vec![]);
    let locator = Locator::Stream {
        url: SensitiveUrl::new("https://cdn.example/manifest.mpd"),
        format: StreamFormat::Dash,
        is_hls: false,
        is_dash: true,
        required_headers: Vec::new(),
        ip_bound: true,
        source_id: None,
        stream_label: None,
    };
    let res = plan_for(
        &locator,
        Some(&ProviderId::new("torbox").unwrap()),
        &providers,
    );
    assert!(res.is_err());
}
