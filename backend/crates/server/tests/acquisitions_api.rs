//! The acquisitions API end to end: a real store, the real engine and a local
//! file host, driven only through HTTP and the WebSocket feed.
//!
//! Proves what the unit tests cannot: creating over `POST /api/acquisitions`
//! from a pasted link, the answer shapes, the conflict codes, and a completed
//! download announced on topic `acquisition` (`ACCEPTANCE.md` B-RT-04, B-RT-11,
//! B-ACQ-09 at the server).

// Clippy's "allowed in tests" setting does not reach the helpers of an
// integration-test crate.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::{
    net::SocketAddr,
    sync::{
        atomic::{AtomicU32, Ordering},
        Arc,
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use async_trait::async_trait;
use axum::{
    body::{to_bytes, Body},
    extract::State,
    http::{header, Method, Request, StatusCode},
    routing::get,
    Router,
};
use flasharr_core::{
    app::{
        acquisition::{AcquisitionService, PipelineConfig, PipelineParts, Supervisor},
        events::EventBus,
    },
    domain::{
        ids::{ClientId, ProviderId},
        locator::{Locator, SensitiveUrl},
        time::Timestamp,
    },
    ports::{Clock, DirectLink, LinkResolver, ResolveOutcome},
    testing::{FakeLinkResolver, FixedProviders},
};
use flasharr_engine::{DownloadSettings, Engine, EngineConfig, ResolverLookup};
use flasharr_server::http::{
    api_router,
    auth_layer::{SessionUser, SessionValidator, SESSION_COOKIE},
    state::AppState,
    ws::WsSettings,
};
use flasharr_store::{SqliteAcquisitionRepo, Store};
use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use tokio_tungstenite::{
    connect_async,
    tungstenite::{client::IntoClientRequest, http::HeaderValue, Message},
    MaybeTlsStream, WebSocketStream,
};
use tokio_util::sync::CancellationToken;
use tower::ServiceExt;

// ---- a local file host -------------------------------------------------------

#[derive(Clone)]
struct Host {
    content: Arc<Vec<u8>>,
}

async fn serve_file(State(host): State<Host>) -> axum::response::Response {
    let mut response = axum::response::Response::new(Body::from((*host.content).clone()));
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_TYPE, "video/x-matroska".parse().unwrap());
    headers.insert(
        header::CONTENT_LENGTH,
        host.content.len().to_string().parse().unwrap(),
    );
    response
}

/// A host whose `movie.mkv` starts like a Matroska file, so the engine's
/// content check accepts it.
async fn start_host() -> SocketAddr {
    let mut content = vec![0x1A, 0x45, 0xDF, 0xA3];
    content.extend((0..400_000).map(|index| (index % 251) as u8));
    let host = Host {
        content: Arc::new(content),
    };
    let app = Router::new()
        .route("/movie.mkv", get(serve_file))
        .with_state(host);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    addr
}

// ---- the process -------------------------------------------------------------

struct WallClock;

impl Clock for WallClock {
    fn now(&self) -> Timestamp {
        let elapsed = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
        Timestamp(i64::try_from(elapsed.as_millis()).unwrap())
    }
}

struct Counter(AtomicU32);

impl flasharr_core::ports::IdGenerator for Counter {
    fn new_id(&self) -> String {
        format!("acq{}", self.0.fetch_add(1, Ordering::SeqCst) + 1)
    }
}

struct AcceptAll;

#[async_trait]
impl SessionValidator for AcceptAll {
    async fn validate(&self, _token: &str) -> Option<SessionUser> {
        Some(SessionUser {
            user_id: 1,
            role: flasharr_core::ports::UserRole::Admin,
        })
    }
}

/// One running server: a real store, engine and supervisor behind the router.
struct Process {
    addr: SocketAddr,
    state: AppState,
    stop: CancellationToken,
    tasks: Vec<tokio::task::JoinHandle<()>>,
}

impl Process {
    async fn start(store: &Store, root: &std::path::Path, host: SocketAddr) -> Self {
        // Files only: a folder link is a folder to every resolver that takes it,
        // so the fake claims files the way a host plugin does.
        let resolver = Arc::new(
            FakeLinkResolver::new(ProviderId::new("host-1").unwrap())
                .with_handles(|locator| {
                    matches!(locator, Locator::HostedFile { url } if url.expose().contains("host.example"))
                }),
        );
        resolver
            .resolves
            .set_default(Ok(ResolveOutcome::Ready(vec![DirectLink {
                url: SensitiveUrl::new(format!("http://{host}/movie.mkv")),
                file_name: "movie.mkv".to_owned(),
                size_bytes: None,
                expires_at: None,
                reusable: false,
                checksum: None,
                headers: Vec::new(),
                stream_kind: flasharr_core::ports::DirectLinkKind::File,
            }])));
        let for_engine = Arc::clone(&resolver);
        let lookup: ResolverLookup =
            Arc::new(move |_| Some(for_engine.clone() as Arc<dyn LinkResolver>));
        let engine = Engine::new(
            ClientId::new("engine").unwrap(),
            EngineConfig {
                progress_interval: Duration::from_millis(50),
                ..EngineConfig::default()
            },
            lookup,
        )
        .unwrap();
        engine.apply_settings(&DownloadSettings {
            download_root: root.display().to_string(),
            max_concurrent: 2,
            ..DownloadSettings::default()
        });

        let bus = Arc::new(EventBus::new(256, 256));
        let parts = PipelineParts {
            repo: Arc::new(SqliteAcquisitionRepo::new(store.clone())),
            providers: Arc::new(FixedProviders::new(
                vec![resolver as Arc<dyn LinkResolver>],
                vec![engine.clone() as Arc<dyn flasharr_core::ports::DownloadClient>],
            )),
            placement: Arc::new(flasharr_core::app::acquisition::KeepInDownloadFolder),
            bus: Arc::clone(&bus),
            clock: Arc::new(WallClock),
            import: None,
        };
        let supervisor = Supervisor::new(
            parts,
            PipelineConfig {
                tick: Duration::from_millis(50),
                progress_flush: Duration::from_millis(200),
                ..PipelineConfig::default()
            },
        );
        let service = Arc::new(AcquisitionService::new(
            Arc::clone(&supervisor),
            Arc::new(Counter(AtomicU32::new(0))),
        ));

        let stop = CancellationToken::new();
        let tasks = vec![
            tokio::spawn(Arc::clone(&supervisor).run(stop.clone().cancelled_owned())),
            tokio::spawn(Arc::clone(&engine).run_ticker(stop.clone())),
        ];

        let state = AppState::new(Arc::new(AcceptAll), vec!["acquisitions".to_owned()])
            .with_events(bus)
            .with_acquisitions(service)
            .with_ws(WsSettings::default());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let app = api_router(state.clone());
        tokio::spawn(async move { axum::serve(listener, app).await });
        Self {
            addr,
            state,
            stop,
            tasks,
        }
    }

    async fn call(&self, method: Method, path: &str, body: Option<Value>) -> (StatusCode, Value) {
        let request = Request::builder()
            .method(method)
            .uri(path)
            .header(header::COOKIE, format!("{SESSION_COOKIE}=ok"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(body.map_or_else(Body::empty, |value| Body::from(value.to_string())))
            .unwrap();
        let response = api_router(self.state.clone())
            .oneshot(request)
            .await
            .unwrap();
        let status = response.status();
        let bytes = to_bytes(response.into_body(), 1024 * 1024).await.unwrap();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }

    async fn stop(self) {
        self.stop.cancel();
        for task in self.tasks {
            task.await.unwrap();
        }
    }
}

type Client = WebSocketStream<MaybeTlsStream<tokio::net::TcpStream>>;

async fn connect(addr: SocketAddr) -> Client {
    let mut request = format!("ws://{addr}/api/ws").into_client_request().unwrap();
    request.headers_mut().insert(
        "cookie",
        HeaderValue::from_str("flasharr_session=ok").unwrap(),
    );
    let (client, _) = connect_async(request).await.unwrap();
    client
}

fn link() -> &'static str {
    "https://host.example/file/ABC123"
}

// ---- the tests ---------------------------------------------------------------

#[tokio::test]
async fn a_link_created_over_the_api_downloads_and_announces_completion() {
    let host = start_host().await;
    let data = tempfile::tempdir().unwrap();
    let downloads = tempfile::tempdir().unwrap();
    let store = Store::open(data.path()).await.unwrap();
    let process = Process::start(&store, downloads.path(), host).await;

    let mut socket = connect(process.addr).await;
    socket
        .send(Message::Text(
            json!({"type": "subscribe", "topic": "acquisition"}).to_string(),
        ))
        .await
        .unwrap();
    let subscribed = recv(&mut socket).await;
    assert_eq!(subscribed["type"], "subscribed", "{subscribed}");

    let (status, created) = process
        .call(
            Method::POST,
            "/api/acquisitions",
            Some(json!({ "url": link() })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    let id = created["id"].as_str().unwrap().to_owned();
    assert_eq!(created["origin"], "ui");
    assert_eq!(created["state"], "queued");
    assert!(
        !created.to_string().contains("ABC123"),
        "the link leaked: {created}"
    );
    assert_eq!(created["source"]["kind"], "hosted_file");
    assert_eq!(created["source"]["display"], "https://host.example/…");

    // The download finishes, and the socket hears it on topic `acquisition`.
    let mut seen_completed = false;
    for _ in 0..200 {
        let message = recv(&mut socket).await;
        if let Some(items) = message["items"].as_array() {
            for item in items {
                let event = &item["event"];
                if event["id"] == id.as_str() && event["state"] == "completed" {
                    seen_completed = true;
                }
            }
        }
        if seen_completed {
            break;
        }
    }
    assert!(seen_completed, "the completed event arrived");

    let (status, detail) = process
        .call(Method::GET, &format!("/api/acquisitions/{id}"), None)
        .await;
    assert_eq!(status, StatusCode::OK, "{detail}");
    assert_eq!(detail["state"], "completed");
    assert_eq!(detail["files"][0]["name"], "movie.mkv");
    // Placement here keeps files in the download folder (`KeepInDownloadFolder`),
    // so no library path is recorded; the file itself is on disk.
    assert!(detail["files"][0]["placed_path"].is_null(), "{detail}");
    assert_eq!(detail["progress"]["percent"], 100.0);

    // A finished download cannot be paused: a conflict, with the state.
    let (status, refused) = process
        .call(
            Method::POST,
            &format!("/api/acquisitions/{id}/pause"),
            Some(json!({})),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT, "{refused}");
    assert_eq!(refused["error"]["details"]["state"], "completed");
    process.stop().await;
}

#[tokio::test]
async fn the_list_pages_filters_and_removes_without_a_reload() {
    let host = start_host().await;
    let data = tempfile::tempdir().unwrap();
    let downloads = tempfile::tempdir().unwrap();
    let store = Store::open(data.path()).await.unwrap();
    let process = Process::start(&store, downloads.path(), host).await;

    let mut ids = Vec::new();
    for i in 0..3 {
        let (status, created) = process
            .call(
                Method::POST,
                "/api/acquisitions",
                Some(json!({ "url": format!("https://host.example/file/ABC{i}") })),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{created}");
        ids.push(created["id"].as_str().unwrap().to_owned());
    }

    // Newest first, with a cursor that walks the list.
    let (status, page) = process
        .call(Method::GET, "/api/acquisitions?limit=2", None)
        .await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert_eq!(page["items"].as_array().unwrap().len(), 2);
    let cursor = page["next_cursor"].as_str().unwrap().to_owned();
    assert_eq!(page["items"][0]["id"], ids[2].as_str());

    let (_, next) = process
        .call(
            Method::GET,
            &format!("/api/acquisitions?limit=2&cursor={cursor}"),
            None,
        )
        .await;
    assert_eq!(next["items"].as_array().unwrap().len(), 1);
    assert_eq!(next["items"][0]["id"], ids[0].as_str());
    assert!(next["next_cursor"].is_null());

    // Only the one sort exists; anything else is a 422.
    let (status, refused) = process
        .call(Method::GET, "/api/acquisitions?sort=title", None)
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{refused}");
    assert_eq!(refused["error"]["code"], "invalid");

    // A state filter that names no state is a 422.
    let (status, refused) = process
        .call(Method::GET, "/api/acquisitions?state=nope", None)
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{refused}");

    // Removing answers 204, and the row is gone.
    let (status, removed) = process
        .call(
            Method::DELETE,
            &format!("/api/acquisitions/{}", ids[1]),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "remove answered {removed}");
    let (status, _) = process
        .call(Method::GET, &format!("/api/acquisitions/{}", ids[1]), None)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // A batch answers per item; a missing one is a 404 for that item only.
    let body = json!({
        "action": "remove",
        "ids": [ids[0], "nope", ids[0]],
    });
    let (status, batch) = process
        .call(Method::POST, "/api/acquisitions/batch", Some(body))
        .await;
    assert_eq!(status, StatusCode::OK, "{batch}");
    let results = batch["results"].as_array().unwrap();
    // The repeated id is handled once.
    assert_eq!(results.len(), 2, "{batch}");
    assert_eq!(results[0]["ok"], true);
    assert_eq!(results[1]["ok"], false);
    assert_eq!(results[1]["error"]["code"], "not_found");
    process.stop().await;
}

#[tokio::test]
async fn every_acquisitions_route_needs_a_session() {
    let state = AppState::new(
        Arc::new(flasharr_server::http::auth_layer::RejectAllSessions),
        vec![],
    );
    for (method, path) in [
        (Method::GET, "/api/acquisitions"),
        (Method::POST, "/api/acquisitions"),
        (Method::POST, "/api/acquisitions/batch"),
        (Method::GET, "/api/acquisitions/x"),
        (Method::DELETE, "/api/acquisitions/x"),
        (Method::POST, "/api/acquisitions/x/pause"),
        (Method::POST, "/api/acquisitions/x/resume"),
        (Method::POST, "/api/acquisitions/x/cancel"),
        (Method::POST, "/api/acquisitions/x/retry"),
        (Method::POST, "/api/acquisitions/x/retry-placement"),
        (Method::POST, "/api/acquisitions/x/files/retry-import"),
    ] {
        let request = Request::builder()
            .method(method.clone())
            .uri(path)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from("{}"))
            .unwrap();
        let response = api_router(state.clone()).oneshot(request).await.unwrap();
        assert_eq!(
            response.status(),
            StatusCode::UNAUTHORIZED,
            "{method} {path} answered without a session"
        );
    }
}

#[tokio::test]
async fn a_duplicate_link_and_a_link_nobody_handles_are_refused_by_code() {
    let host = start_host().await;
    let data = tempfile::tempdir().unwrap();
    let downloads = tempfile::tempdir().unwrap();
    let store = Store::open(data.path()).await.unwrap();
    let process = Process::start(&store, downloads.path(), host).await;

    let (status, created) = process
        .call(
            Method::POST,
            "/api/acquisitions",
            Some(json!({ "url": link() })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    let id = created["id"].as_str().unwrap().to_owned();

    // The same link again is a conflict that names the existing acquisition.
    let (status, duplicate) = process
        .call(
            Method::POST,
            "/api/acquisitions",
            Some(json!({ "url": link() })),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT, "{duplicate}");
    assert_eq!(duplicate["error"]["code"], "conflict");
    assert_eq!(duplicate["error"]["details"]["existing_id"], id);

    // A link nobody handles is a 422 naming the host only.
    let (status, unsupported) = process
        .call(
            Method::POST,
            "/api/acquisitions",
            Some(json!({ "url": "https://unknown.example/x?token=SECRET" })),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{unsupported}");
    assert_eq!(unsupported["error"]["code"], "unsupported_link");
    assert!(!unsupported.to_string().contains("SECRET"), "{unsupported}");
    process.stop().await;
}

#[tokio::test]
async fn batch_identity_round_trips_and_filters_the_list() {
    let host = start_host().await;
    let data = tempfile::tempdir().unwrap();
    let downloads = tempfile::tempdir().unwrap();
    let store = Store::open(data.path()).await.unwrap();
    let process = Process::start(&store, downloads.path(), host).await;

    // Creating with a batch identity returns both fields (ADR 0017).
    let (status, created) = process
        .call(
            Method::POST,
            "/api/acquisitions",
            Some(json!({
                "url": "https://host.example/file/BATCH1",
                "batch_id": "batch-x",
                "batch_name": "Breaking Bad S01",
            })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    assert_eq!(created["batch_id"], "batch-x");
    assert_eq!(created["batch_name"], "Breaking Bad S01");

    // A single-title grab leaves both absent.
    let (status, plain) = process
        .call(
            Method::POST,
            "/api/acquisitions",
            Some(json!({ "url": "https://host.example/file/BATCH2" })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{plain}");
    assert!(plain["batch_id"].is_null(), "{plain}");
    assert!(plain["batch_name"].is_null(), "{plain}");

    // `?batch=` narrows to one batch; absent means all rows.
    let (status, batched) = process
        .call(Method::GET, "/api/acquisitions?batch=batch-x", None)
        .await;
    assert_eq!(status, StatusCode::OK, "{batched}");
    let items = batched["items"].as_array().unwrap();
    assert_eq!(items.len(), 1, "{batched}");
    assert_eq!(items[0]["batch_id"], "batch-x");
    let (status, all) = process.call(Method::GET, "/api/acquisitions", None).await;
    assert_eq!(status, StatusCode::OK, "{all}");
    assert_eq!(all["items"].as_array().unwrap().len(), 2, "{all}");

    // A batch name without a batch id is refused as invalid.
    let (status, refused) = process
        .call(
            Method::POST,
            "/api/acquisitions",
            Some(json!({
                "url": "https://host.example/file/BATCH3",
                "batch_name": "Breaking Bad S01",
            })),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{refused}");
    assert_eq!(refused["error"]["code"], "invalid");
    process.stop().await;
}

#[tokio::test]
async fn file_retry_rejects_invalid_names_and_never_creates_a_download() {
    let host = start_host().await;
    let data = tempfile::tempdir().unwrap();
    let downloads = tempfile::tempdir().unwrap();
    let store = Store::open(data.path()).await.unwrap();
    let process = Process::start(&store, downloads.path(), host).await;
    for name in ["".to_owned(), "\0".to_owned(), "x".repeat(4097)] {
        let (status, body) = process
            .call(
                Method::POST,
                "/api/acquisitions/missing/files/retry-import",
                Some(json!({"name": name})),
            )
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
        assert_eq!(body["error"]["code"], "invalid");
    }
    let (status, body) = process
        .call(
            Method::POST,
            "/api/acquisitions/missing/files/retry-import",
            Some(json!({"name": "S01E01.mkv"})),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
    let (_, list) = process.call(Method::GET, "/api/acquisitions", None).await;
    assert!(list["items"].as_array().unwrap().is_empty(), "{list}");
    process.stop().await;
}

/// The next JSON frame within three seconds.
async fn recv(client: &mut Client) -> Value {
    loop {
        let next = tokio::time::timeout(Duration::from_secs(3), client.next())
            .await
            .expect("a message within 3 seconds")
            .expect("the socket stays open")
            .expect("a frame");
        if let Message::Text(text) = next {
            return serde_json::from_str(&text).unwrap();
        }
    }
}

#[tokio::test]
async fn evaluate_and_resolve_conflicts_end_to_end_with_viewer_rbac() {
    use flasharr_core::{
        app::{
            import::{FixedConfig, Placement, PlacementConfig},
            settings::LibrarySettings,
        },
        domain::{
            acquisition::{Acquisition, AcquisitionFile, AcquisitionState, Origin},
            ids::AcquisitionId,
            media::{ExternalIds, MediaKind, MediaRef, Target},
            plan::{Executor, Plan, StepStatus, Transport},
        },
        ports::{AcquisitionRepo, LinkKind, UserRole},
    };
    use flasharr_server::infra::RealFileOps;

    struct RoleSessions;
    #[async_trait]
    impl SessionValidator for RoleSessions {
        async fn validate(&self, token: &str) -> Option<SessionUser> {
            match token {
                "admin" => Some(SessionUser {
                    user_id: 1,
                    role: UserRole::Admin,
                }),
                "viewer" => Some(SessionUser {
                    user_id: 2,
                    role: UserRole::Viewer,
                }),
                _ => None,
            }
        }
    }

    let data = tempfile::tempdir().unwrap();
    let downloads = tempfile::tempdir().unwrap();
    let movies = tempfile::tempdir().unwrap();
    let store = Store::open(data.path()).await.unwrap();
    let acq_repo = Arc::new(SqliteAcquisitionRepo::new(store.clone()));

    let incoming_name = "Film.2000.1080p.WEB-DL.mkv";
    let dl_dir = downloads.path().join("eval1");
    std::fs::create_dir_all(&dl_dir).unwrap();
    let dl_file = dl_dir.join(incoming_name);
    std::fs::write(&dl_file, b"new-1080p-bytes-payload").unwrap();

    let lib_dir = movies.path().join("Film (2000)");
    std::fs::create_dir_all(&lib_dir).unwrap();
    let target_file = lib_dir.join("Film (2000).mkv");
    std::fs::write(&target_file, b"old-720p").unwrap();

    let mut plan = Plan::new(vec![Executor::Engine {
        client: ClientId::new("engine").unwrap(),
        resolver: ProviderId::new("host-1").unwrap(),
        transport: Transport::Http,
    }])
    .unwrap();
    plan.current_mut().unwrap().status = StepStatus::Done;
    plan.current_mut().unwrap().content_path = Some(dl_dir.display().to_string());
    plan.post_mut().placement = StepStatus::Failed {
        reason: format!("{} already exists.", target_file.display()),
    };

    let acq = Acquisition {
        id: AcquisitionId::new("eval1").unwrap(),
        origin: Origin::Ui,
        title: incoming_name.to_owned(),
        media: Some(MediaRef {
            kind: MediaKind::Movie,
            ids: ExternalIds {
                tmdb: Some(603),
                tvdb: None,
                imdb: None,
            },
            title: "Film".into(),
            year: Some(2000),
        }),
        target: Some(Target::Movie),
        locator: Locator::HostedFile {
            url: SensitiveUrl::new("https://host.example/file/eval1"),
        },
        state: AcquisitionState::Failed,
        progress: None,
        files: vec![AcquisitionFile {
            name: incoming_name.to_owned(),
            size_bytes: Some(23),
            placed_path: None,
            tracking: None,
        }],
        plan,
        error: Some(flasharr_core::domain::CoreError::invalid(format!(
            "{} already exists.",
            target_file.display()
        ))),
        created_at: Timestamp(1_000),
        updated_at: Timestamp(2_000),
        batch_id: None,
        batch_name: None,
    };
    acq_repo.insert(&acq).await.unwrap();

    let placement = Arc::new(Placement::new(
        Arc::new(RealFileOps),
        Arc::new(FixedConfig(PlacementConfig {
            download_root: downloads.path().to_path_buf(),
            library: LibrarySettings {
                movies_root: movies.path().display().to_string(),
                series_root: String::new(),
                link_kind: LinkKind::Move,
                symlink_real_base: None,
                auto_grab_enabled: false,
            },
        })),
    ));

    let bus = Arc::new(EventBus::new(64, 64));
    let supervisor = Supervisor::new(
        PipelineParts {
            repo: acq_repo,
            providers: Arc::new(FixedProviders::new(vec![], vec![])),
            placement: Arc::clone(&placement)
                as Arc<dyn flasharr_core::app::acquisition::PlacementStep>,
            bus: Arc::clone(&bus),
            clock: Arc::new(WallClock),
            import: None,
        },
        PipelineConfig {
            tick: Duration::from_millis(50),
            ..PipelineConfig::default()
        },
    );
    let service = Arc::new(AcquisitionService::new(
        Arc::clone(&supervisor),
        Arc::new(Counter(AtomicU32::new(0))),
    ));
    let stop = CancellationToken::new();
    let runner = tokio::spawn(Arc::clone(&supervisor).run(stop.clone().cancelled_owned()));
    let state = AppState::new(Arc::new(RoleSessions), vec!["acquisitions".into()])
        .with_events(bus)
        .with_acquisitions(service)
        .with_placement(placement);

    let call = |method: Method, path: &str, cookie: &str, body: Option<Value>| {
        let state = state.clone();
        let path = path.to_owned();
        let cookie = cookie.to_owned();
        async move {
            let req = Request::builder()
                .method(method)
                .uri(&path)
                .header(header::COOKIE, format!("{SESSION_COOKIE}={cookie}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(body.map_or_else(Body::empty, |v| Body::from(v.to_string())))
                .unwrap();
            let resp = api_router(state).oneshot(req).await.unwrap();
            let status = resp.status();
            let bytes = to_bytes(resp.into_body(), 1024 * 1024).await.unwrap();
            (status, serde_json::from_slice::<Value>(&bytes).unwrap_or(Value::Null))
        }
    };

    // 1. Viewer can inspect evaluation.
    let (status, eval) = call(Method::GET, "/api/acquisitions/eval1/evaluate", "viewer", None).await;
    assert_eq!(status, StatusCode::OK, "{eval}");
    assert_eq!(eval["can_resolve"], true);
    assert_eq!(eval["conflicts"].as_array().unwrap().len(), 1);
    assert_eq!(eval["conflicts"][0]["source_exists"], true);
    assert_eq!(eval["conflicts"][0]["existing"]["size_bytes"], 8);
    assert_eq!(eval["conflicts"][0]["incoming"]["size_bytes"], 23);

    // 2. Viewer cannot mutate / resolve conflict.
    let (status, _) = call(
        Method::POST,
        "/api/acquisitions/eval1/evaluate/resolve",
        "viewer",
        Some(json!({ "decisions": [{ "file_name": incoming_name, "action": "overwrite" }] })),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // 3. Admin resolves conflict with overwrite -> replaces target and completes.
    let (status, resolved) = call(
        Method::POST,
        "/api/acquisitions/eval1/evaluate/resolve",
        "admin",
        Some(json!({ "decisions": [{ "file_name": incoming_name, "action": "overwrite" }] })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{resolved}");
    assert_eq!(resolved["needs_evaluation"], false);

    let mut final_state = String::new();
    for _ in 0..40 {
        let (_, item) = call(Method::GET, "/api/acquisitions/eval1", "admin", None).await;
        final_state = item["state"].as_str().unwrap_or("").to_owned();
        if final_state == "completed" {
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    assert_eq!(final_state, "completed");
    assert_eq!(std::fs::read(&target_file).unwrap(), b"new-1080p-bytes-payload");
    assert!(!dl_file.exists());

    stop.cancel();
    runner.await.unwrap();
}

#[tokio::test]
async fn deleting_failed_or_completed_engine_acquisition_removes_staging_storage() {
    use flasharr_core::{
        app::import::{FixedConfig, Placement, PlacementConfig},
        app::settings::LibrarySettings,
        domain::{
            acquisition::{Acquisition, AcquisitionFile, AcquisitionState, Origin},
            ids::AcquisitionId,
            plan::{Executor, Plan, StepStatus, Transport},
        },
        ports::{AcquisitionRepo, LinkKind},
    };
    use flasharr_server::infra::RealFileOps;

    let data = tempfile::tempdir().unwrap();
    let downloads = tempfile::tempdir().unwrap();
    let movies = tempfile::tempdir().unwrap();
    let store = Store::open(data.path()).await.unwrap();
    let acq_repo = Arc::new(SqliteAcquisitionRepo::new(store.clone()));

    let engine = Engine::new(
        ClientId::new("engine").unwrap(),
        EngineConfig::default(),
        Arc::new(|_| None),
    )
    .unwrap();
    engine.apply_settings(&DownloadSettings {
        download_root: downloads.path().display().to_string(),
        ..DownloadSettings::default()
    });

    // 1. Failed acquisition whose job is NOT in Engine RAM (simulates post-restart).
    let failed_dir = downloads.path().join("del_fail");
    std::fs::create_dir_all(failed_dir.join(".unpacked")).unwrap();
    std::fs::write(failed_dir.join("movie.mkv"), b"failed-bytes").unwrap();
    std::fs::write(failed_dir.join(".unpacked/extra.srt"), b"sub").unwrap();
    let mut failed_plan = Plan::new(vec![Executor::Engine {
        client: ClientId::new("engine").unwrap(),
        resolver: ProviderId::new("host-1").unwrap(),
        transport: Transport::Http,
    }])
    .unwrap();
    failed_plan.current_mut().unwrap().status = StepStatus::Done;
    let failed_acq = Acquisition {
        id: AcquisitionId::new("del_fail").unwrap(),
        origin: Origin::Ui,
        title: "Failed.mkv".into(),
        media: None,
        target: None,
        locator: Locator::HostedFile {
            url: SensitiveUrl::new("https://host.example/file/del_fail"),
        },
        state: AcquisitionState::Failed,
        progress: None,
        files: vec![],
        plan: failed_plan,
        error: None,
        created_at: Timestamp(1_000),
        updated_at: Timestamp(1_000),
        batch_id: None,
        batch_name: None,
    };
    acq_repo.insert(&failed_acq).await.unwrap();

    // 2. Completed acquisition with a hardlinked Library file.
    let done_dir = downloads.path().join("del_done");
    std::fs::create_dir_all(&done_dir).unwrap();
    let done_staging = done_dir.join("Done.mkv");
    std::fs::write(&done_staging, b"done-bytes").unwrap();
    let lib_file = movies.path().join("Done.mkv");
    std::fs::hard_link(&done_staging, &lib_file).unwrap();
    let mut done_plan = Plan::new(vec![Executor::Engine {
        client: ClientId::new("engine").unwrap(),
        resolver: ProviderId::new("host-1").unwrap(),
        transport: Transport::NativeTorrent,
    }])
    .unwrap();
    done_plan.current_mut().unwrap().status = StepStatus::Done;
    let done_acq = Acquisition {
        id: AcquisitionId::new("del_done").unwrap(),
        origin: Origin::Ui,
        title: "Done.mkv".into(),
        media: None,
        target: None,
        locator: Locator::HostedFile {
            url: SensitiveUrl::new("https://host.example/file/del_done"),
        },
        state: AcquisitionState::Completed,
        progress: None,
        files: vec![AcquisitionFile {
            name: "Done.mkv".into(),
            size_bytes: Some(10),
            placed_path: Some(lib_file.display().to_string()),
            tracking: None,
        }],
        plan: done_plan,
        error: None,
        created_at: Timestamp(2_000),
        updated_at: Timestamp(2_000),
        batch_id: None,
        batch_name: None,
    };
    acq_repo.insert(&done_acq).await.unwrap();

    let placement = Arc::new(Placement::new(
        Arc::new(RealFileOps),
        Arc::new(FixedConfig(PlacementConfig {
            download_root: downloads.path().to_path_buf(),
            library: LibrarySettings {
                movies_root: movies.path().display().to_string(),
                series_root: String::new(),
                link_kind: LinkKind::Hardlink,
                symlink_real_base: None,
                auto_grab_enabled: false,
            },
        })),
    ));
    let bus = Arc::new(EventBus::new(32, 32));
    let supervisor = Supervisor::new(
        PipelineParts {
            repo: acq_repo,
            providers: Arc::new(FixedProviders::new(
                vec![],
                vec![engine as Arc<dyn flasharr_core::ports::DownloadClient>],
            )),
            placement: Arc::clone(&placement)
                as Arc<dyn flasharr_core::app::acquisition::PlacementStep>,
            bus: Arc::clone(&bus),
            clock: Arc::new(WallClock),
            import: None,
        },
        PipelineConfig::default(),
    );
    let service = Arc::new(AcquisitionService::new(
        supervisor,
        Arc::new(Counter(AtomicU32::new(0))),
    ));
    let state = AppState::new(Arc::new(AcceptAll), vec!["acquisitions".into()])
        .with_events(bus)
        .with_acquisitions(service)
        .with_placement(placement);

    let del = |path: String| {
        let state = state.clone();
        async move {
            let req = Request::builder()
                .method(Method::DELETE)
                .uri(&path)
                .header(header::COOKIE, format!("{SESSION_COOKIE}=ok"))
                .body(Body::empty())
                .unwrap();
            api_router(state).oneshot(req).await.unwrap().status()
        }
    };

    assert_eq!(del("/api/acquisitions/del_fail".into()).await, StatusCode::NO_CONTENT);
    assert!(!failed_dir.exists(), "failed download staging folder must be removed");

    assert_eq!(del("/api/acquisitions/del_done".into()).await, StatusCode::NO_CONTENT);
    assert!(!done_dir.exists(), "completed download staging folder must be removed");
    assert_eq!(std::fs::read(&lib_file).unwrap(), b"done-bytes", "Library file must remain intact");
}
