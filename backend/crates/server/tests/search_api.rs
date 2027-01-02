//! The search API end to end (`ACCEPTANCE.md` B-SRCH-02, A-M3-6, M3-8).
//!
//! Proves the routes wire the search service and the WebSocket feed replays
//! results for late subscribers.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::{net::SocketAddr, sync::Arc, time::Duration};

use async_trait::async_trait;
use axum::{
    body::{to_bytes, Body},
    http::{header, Method, Request, StatusCode},
};
use flasharr_core::{
    app::{events::EventBus, search::SearchService},
    domain::ids::SourceId,
    ports::{IdGenerator, RawCandidate, SearchSource},
    testing::{FakeSearchSource, SequentialIds},
};
use flasharr_server::http::{
    api_router,
    auth_layer::{SessionUser, SessionValidator, SESSION_COOKIE},
    state::AppState,
};
use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use tokio::time::{sleep, timeout};
use tokio_tungstenite::{
    connect_async,
    tungstenite::{client::IntoClientRequest, http::HeaderValue, Message},
    MaybeTlsStream, WebSocketStream,
};
use tower::ServiceExt;

// ---- a trivial session validator ---------------------------------------------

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

// ---- test state and server ---------------------------------------------------

fn movie_query() -> Value {
    json!({
        "media": {
            "type": "movie",
            "title": "Inception",
            "year": 2010
        },
        "target": {
            "kind": "movie"
        }
    })
}

async fn state_and_server() -> (AppState, SocketAddr) {
    let bus = Arc::new(EventBus::new(256, 256));
    let source = FakeSearchSource::new(SourceId::new("fake").unwrap());
    source.results.push(Ok(vec![RawCandidate {
        name: "Inception 2010 1080p".to_owned(),
        file_name: None,
        locator: flasharr_core::domain::locator::Locator::Torrent {
            info_hash: None,
            source: flasharr_core::domain::locator::TorrentSource::Magnet {
                uri: flasharr_core::domain::locator::SensitiveUrl::new("magnet:?xt=urn:btih:abc"),
            },
        },
        size_bytes: Some(1_000_000),
        info_hash: None,
        seeders: Some(5),
        origin_label: None,
        cache_hint: None,
        files: Vec::new(),
    }]));
    let service = Arc::new(SearchService::new(
        vec![Arc::new(source) as Arc<dyn SearchSource>],
        Vec::new(),
        Arc::clone(&bus),
        Arc::new(SequentialIds::new("s")) as Arc<dyn IdGenerator>,
    ));
    let state = AppState::new(Arc::new(AcceptAll), vec!["search".to_owned()])
        .with_events(bus)
        .with_searches(service);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let app = api_router(state.clone());
    tokio::spawn(async move { axum::serve(listener, app).await });
    (state, addr)
}

async fn call(
    state: &AppState,
    method: Method,
    uri: &str,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let body = body.map(|v| Body::from(v.to_string())).unwrap_or_default();
    let request = Request::builder()
        .method(method)
        .uri(uri)
        .header(header::COOKIE, format!("{SESSION_COOKIE}=test"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(body)
        .unwrap();
    let response = api_router(state.clone()).oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), 1024 * 1024).await.unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

type Socket = WebSocketStream<MaybeTlsStream<tokio::net::TcpStream>>;

async fn connect_ws(addr: SocketAddr) -> Socket {
    let url = format!("ws://{addr}/api/ws");
    let mut request = url.into_client_request().unwrap();
    request.headers_mut().insert(
        header::COOKIE,
        HeaderValue::from_str(&format!("{SESSION_COOKIE}=test")).unwrap(),
    );
    let (socket, _) = connect_async(request).await.unwrap();
    socket
}

async fn send_json(socket: &mut Socket, value: Value) {
    socket.send(Message::Text(value.to_string())).await.unwrap();
}

async fn recv_json(socket: &mut Socket) -> Value {
    match timeout(Duration::from_secs(5), socket.next()).await {
        Ok(Some(Ok(Message::Text(text)))) => serde_json::from_str(&text).unwrap(),
        Ok(Some(Ok(other))) => panic!("expected text, got {other:?}"),
        Ok(Some(Err(e))) => panic!("websocket error: {e}"),
        Ok(None) => panic!("websocket closed"),
        Err(_) => panic!("timeout waiting for message"),
    }
}

// ---- the tests ---------------------------------------------------------------

#[tokio::test]
async fn late_subscriber_replays_earlier_events() {
    let (state, addr) = state_and_server().await;

    // Start a search.
    let (status, body) = call(&state, Method::POST, "/api/searches", Some(movie_query())).await;
    if status != StatusCode::CREATED {
        panic!("expected 201, got {status}: {body}");
    }
    let id = body["id"].as_str().unwrap();
    let topic = body["topic"].as_str().unwrap();

    // Wait long enough for the fake source to finish and publish results.
    sleep(Duration::from_millis(200)).await;

    // Now subscribe: the socket should replay what was published before.
    let mut socket = connect_ws(addr).await;
    send_json(
        &mut socket,
        json!({"type": "subscribe", "topic": topic, "after": 0}),
    )
    .await;

    // First message: subscribed.
    let msg = recv_json(&mut socket).await;
    assert_eq!(msg["type"], "subscribed");
    assert_eq!(msg["topic"], topic);

    // Second message: events, containing the replayed results.
    let msg = recv_json(&mut socket).await;
    assert_eq!(msg["type"], "events");
    assert_eq!(msg["topic"], topic);
    let items = msg["items"].as_array().unwrap();
    assert!(!items.is_empty(), "replay should contain events");

    // Status should show the session finished.
    let (status, body) = call(&state, Method::GET, &format!("/api/searches/{id}"), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["state"], "finished");
}

#[tokio::test]
async fn grab_of_unknown_candidate_is_404() {
    let (state, _addr) = state_and_server().await;

    let (status, body) = call(&state, Method::POST, "/api/searches", Some(movie_query())).await;
    assert_eq!(status, StatusCode::CREATED);
    let id = body["id"].as_str().unwrap();

    // Wait for the search to finish.
    sleep(Duration::from_millis(200)).await;

    let grab_body = json!({ "candidate": "does-not-exist" });
    let (status, body) = call(
        &state,
        Method::POST,
        &format!("/api/searches/{id}/grab"),
        Some(grab_body),
    )
    .await;

    assert_eq!(status, StatusCode::NOT_FOUND);
    assert!(body["error"]["message"]
        .as_str()
        .unwrap()
        .contains("no such result"));
}

#[tokio::test]
async fn session_nobody_subscribes_to_is_cancelled_after_grace_period() {
    let (state, _addr) = state_and_server().await;

    // Use a source that takes a long time.
    let bus = state.events.clone();
    let source = FakeSearchSource::new(SourceId::new("slow").unwrap());
    source.set_delay(Some(Duration::from_secs(30)));
    let service = Arc::new(SearchService::new(
        vec![Arc::new(source) as Arc<dyn SearchSource>],
        Vec::new(),
        Arc::clone(&bus),
        Arc::new(SequentialIds::new("s")) as Arc<dyn IdGenerator>,
    ));
    let state_slow = state.clone().with_searches(service);

    let (status, body) = call(
        &state_slow,
        Method::POST,
        "/api/searches",
        Some(movie_query()),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let id = body["id"].as_str().unwrap();

    // Wait longer than NO_SUBSCRIBER_GRACE (10s).
    sleep(Duration::from_secs(11)).await;

    // The session should be cancelled: status should 404.
    let (status, _body) = call(
        &state_slow,
        Method::GET,
        &format!("/api/searches/{id}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn page_reload_keeps_a_subscribed_search_alive_across_the_grace_period() {
    let (state, addr) = state_and_server().await;
    let source = Arc::new(FakeSearchSource::new(SourceId::new("slow-reload").unwrap()));
    source.set_delay(Some(Duration::from_secs(30)));
    let service = SearchService::new(
        vec![source.clone()],
        Vec::new(),
        Arc::clone(&state.events),
        Arc::new(SequentialIds::new("reload")),
    );
    let state = state.with_searches(Arc::new(service));
    let (status, first) = call(&state, Method::POST, "/api/searches", Some(movie_query())).await;
    assert_eq!(status, StatusCode::CREATED);
    let mut socket = connect_ws(addr).await;
    send_json(
        &mut socket,
        json!({"type":"subscribe", "topic":first["topic"]}),
    )
    .await;
    assert_eq!(recv_json(&mut socket).await["type"], "subscribed");
    socket.close(None).await.unwrap();

    // The browser has lost its local state and the original socket.
    sleep(Duration::from_secs(11)).await;
    let (status, resumed) = call(&state, Method::POST, "/api/searches", Some(movie_query())).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(resumed["id"], first["id"]);
    assert_eq!(resumed["resumed"], true);
    assert_eq!(source.calls.count(), 1);
    let path = format!("/api/searches/{}", first["id"].as_str().unwrap());
    assert_eq!(
        call(&state, Method::DELETE, &path, None).await.0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        call(&state, Method::GET, &path, None).await.0,
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn grab_correlates_movie_collections_and_tv_series_episode_targets() {
    use flasharr_core::{
        app::acquisition::{
            AcquisitionService, KeepInDownloadFolder, PipelineConfig, PipelineParts, Supervisor,
        },
        domain::{
            ids::{ClientId, ProviderId},
            media::{ExternalIds, MediaKind, MediaRef},
            time::Timestamp,
        },
        ports::{
            metadata::CollectionRef, AcquisitionRepo, Clock, DownloadClient, LinkResolver,
            MediaDetails, MetadataProvider,
        },
        testing::{
            FakeClock, FakeDownloadClient, FakeLinkResolver, FakeMetadataProvider, FixedProviders,
            InMemoryAcquisitionRepo,
        },
    };

    let bus = Arc::new(EventBus::new(256, 256));

    // 1) Search source scripted for Movie Collection part + TV Series episode
    let source = FakeSearchSource::new(SourceId::new("fshare-fake").unwrap());
    source.results.push(Ok(vec![RawCandidate {
        name: "The.Witch.Part.1.The.Subversion.2018.1080p.BluRay.x265.mkv".to_owned(),
        file_name: None,
        locator: flasharr_core::domain::locator::Locator::HostedFile {
            url: flasharr_core::domain::locator::SensitiveUrl::new(
                "https://fshare.vn/file/WITCH2018",
            ),
        },
        size_bytes: Some(8_000_000_000),
        info_hash: None,
        seeders: None,
        origin_label: None,
        cache_hint: None,
        files: Vec::new(),
    }]));
    source.results.push(Ok(vec![RawCandidate {
        name: "Severance.S01E03.In.Perpetuity.2160p.ATVP.WEB-DL.x265.mkv".to_owned(),
        file_name: None,
        locator: flasharr_core::domain::locator::Locator::HostedFile {
            url: flasharr_core::domain::locator::SensitiveUrl::new("https://fshare.vn/file/SEV103"),
        },
        size_bytes: Some(4_500_000_000),
        info_hash: None,
        seeders: None,
        origin_label: None,
        cache_hint: None,
        files: Vec::new(),
    }]));

    // 2) Metadata provider returning `belongs_to_collection = The Witch Collection`
    let metadata = Arc::new(FakeMetadataProvider::new());
    metadata.details.push(Ok(MediaDetails {
        media: MediaRef {
            kind: MediaKind::Movie,
            ids: ExternalIds {
                tmdb: Some(523849),
                tvdb: None,
                imdb: None,
            },
            title: "The Witch: Part 1 - The Subversion".to_owned(),
            year: Some(2018),
        },
        belongs_to_collection: Some(CollectionRef {
            id: 974787,
            name: Some("The Witch Collection".to_owned()),
            poster: None,
            backdrop: None,
        }),
        ..MediaDetails::default()
    }));

    let search_service = Arc::new(
        SearchService::new(
            vec![Arc::new(source) as Arc<dyn SearchSource>],
            Vec::new(),
            Arc::clone(&bus),
            Arc::new(SequentialIds::new("s-")) as Arc<dyn IdGenerator>,
        )
        .with_metadata(vec![metadata as Arc<dyn MetadataProvider>]),
    );

    // 3) Minimal in-memory AcquisitionService so `/api/searches/:id/grab` creates real acquisitions
    let resolver =
        FakeLinkResolver::new(ProviderId::new("fshare-1").unwrap()).with_handles(|loc| {
            matches!(
                loc,
                flasharr_core::domain::locator::Locator::HostedFile { .. }
            )
        });
    let client = FakeDownloadClient::new(ClientId::new("engine").unwrap());
    let providers = FixedProviders::new(
        vec![Arc::new(resolver) as Arc<dyn LinkResolver>],
        vec![Arc::new(client) as Arc<dyn DownloadClient>],
    );
    let repo = Arc::new(InMemoryAcquisitionRepo::new()) as Arc<dyn AcquisitionRepo>;
    let clock = Arc::new(FakeClock::new(Timestamp(1_700_000_000_000))) as Arc<dyn Clock>;
    let supervisor = Supervisor::new(
        PipelineParts {
            repo,
            providers: Arc::new(providers),
            placement: Arc::new(KeepInDownloadFolder),
            bus: Arc::clone(&bus),
            clock,
            import: None,
        },
        PipelineConfig::default(),
    );
    let acquisitions = Arc::new(AcquisitionService::new(
        supervisor,
        Arc::new(SequentialIds::new("acq-")) as Arc<dyn IdGenerator>,
    ));

    let movies = Arc::new(flasharr_core::testing::FakeLibraryManager::new(
        flasharr_core::ports::LibraryKind::Radarr,
    ));
    let series = Arc::new(flasharr_core::testing::FakeLibraryManager::new(
        flasharr_core::ports::LibraryKind::Sonarr,
    ));
    let state = AppState::new(
        Arc::new(AcceptAll),
        vec!["search".to_owned(), "downloads".to_owned()],
    )
    .with_events(bus)
    .with_searches(search_service)
    .with_acquisitions(acquisitions)
    .with_library_managers(vec![movies.clone(), series.clone()]);

    // Grab 1: Movie in "The Witch Collection"
    let (status, started) = call(
        &state,
        Method::POST,
        "/api/searches",
        Some(json!({
            "media": {
                "type": "movie",
                "tmdb": 523849,
                "title": "The Witch: Part 1 - The Subversion",
                "year": 2018
            },
            "target": { "kind": "movie" }
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{started}");
    let witch_sid = started["id"].as_str().unwrap();
    sleep(Duration::from_millis(120)).await;
    let (_, snap) = call(
        &state,
        Method::GET,
        &format!("/api/searches/{witch_sid}"),
        None,
    )
    .await;
    let witch_cand = snap["rows"][0]["candidates"][0].as_str().unwrap();

    // Missing manager, lookup failure, add failure: never enqueue a title.
    let no_manager = state.clone().with_library_managers(vec![]);
    let (status, error) = call(
        &no_manager,
        Method::POST,
        &format!("/api/searches/{witch_sid}/grab"),
        Some(json!({"candidate": witch_cand})),
    )
    .await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{error}");
    for lookup_failure in [true, false] {
        let failure = flasharr_core::domain::CoreError::unavailable("Library offline");
        if lookup_failure {
            movies.lookups.push(Err(failure));
        } else {
            movies.adds.push(Err(failure));
        }
        let (status, error) = call(
            &state,
            Method::POST,
            &format!("/api/searches/{witch_sid}/grab"),
            Some(json!({"candidate": witch_cand})),
        )
        .await;
        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{error}");
        assert!(error["error"]["message"]
            .as_str()
            .unwrap()
            .contains("no download was queued"));
        let (_, page) = call(&state, Method::GET, "/api/acquisitions", None).await;
        assert_eq!(page["items"].as_array().unwrap().len(), 0, "{page}");
    }
    movies.add_calls.clear();

    let (grab_status, grabbed) = call(
        &state,
        Method::POST,
        &format!("/api/searches/{witch_sid}/grab"),
        Some(json!({ "candidate": witch_cand })),
    )
    .await;
    assert_eq!(grab_status, StatusCode::CREATED, "{grabbed}");
    let (_, options) = movies.add_calls.last().unwrap();
    assert_eq!(options.monitored, Some(false));
    assert_eq!(options.search_on_add, Some(false));
    assert_eq!(movies.add_calls.count(), 1);
    assert_eq!(
        grabbed["acquisition"]["batch_id"],
        "media:collection:974787"
    );
    assert_eq!(grabbed["acquisition"]["batch_name"], "The Witch Collection");
    assert_eq!(grabbed["acquisition"]["tmdb_id"], 523849);
    assert_eq!(grabbed["acquisition"]["media_ref"]["collection_id"], 974787);
    assert_eq!(
        grabbed["acquisition"]["media_ref"]["collection_name"],
        "The Witch Collection"
    );

    // Grab 2: TV Series "Severance" season search -> grabbing single episode S01E03
    let (status, tv_started) = call(
        &state,
        Method::POST,
        "/api/searches",
        Some(json!({
            "media": {
                "type": "series",
                "tmdb": 95396,
                "tvdb": 371980,
                "title": "Severance",
                "year": 2022
            },
            "target": { "kind": "season", "season": 1 }
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{tv_started}");
    let tv_sid = tv_started["id"].as_str().unwrap();
    sleep(Duration::from_millis(120)).await;
    let (_, tv_snap) = call(
        &state,
        Method::GET,
        &format!("/api/searches/{tv_sid}"),
        None,
    )
    .await;
    let tv_cand = tv_snap["rows"][0]["candidates"][0].as_str().unwrap();

    for invalid in [
        json!({ "candidate": tv_cand, "target": { "kind": "season", "season": 3 } }),
        json!({ "candidate": tv_cand, "selected_files": ["Season 3/E03.mkv"] }),
    ] {
        let (status, error) = call(
            &state,
            Method::POST,
            &format!("/api/searches/{tv_sid}/grab"),
            Some(invalid),
        )
        .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{error}");
        assert_eq!(series.add_calls.count(), 0);
    }

    let (tv_grab_status, tv_grabbed) = call(
        &state,
        Method::POST,
        &format!("/api/searches/{tv_sid}/grab"),
        Some(json!({ "candidate": tv_cand })),
    )
    .await;
    assert_eq!(tv_grab_status, StatusCode::CREATED, "{tv_grabbed}");
    assert_eq!(tv_grabbed["acquisition"]["batch_id"], "media:tv:371980");
    assert_eq!(tv_grabbed["acquisition"]["batch_name"], "Severance");
    assert_eq!(tv_grabbed["acquisition"]["tvdb_id"], 371980);
    assert_eq!(
        tv_grabbed["acquisition"]["target"],
        json!({ "kind": "episode", "season": 1, "episode": 3 })
    );
    assert_eq!(series.add_calls.count(), 1);
    assert_eq!(series.add_calls.last().unwrap().1.monitored, Some(false));

    // Existing title: simultaneous grabs reuse it without changing configuration.
    use flasharr_core::ports::{AddOptions, LibraryManager};
    let tracked_media = movies.lookup_calls.last().unwrap();
    let existing = movies
        .add(
            &tracked_media,
            &AddOptions {
                monitored: Some(true),
                ..AddOptions::default()
            },
        )
        .await
        .unwrap();
    movies.add_calls.clear();
    movies.lookups.set_default(Ok(Some(existing.clone())));
    let grab_uri = format!("/api/searches/{witch_sid}/grab");
    let grab_body = json!({"candidate": witch_cand});
    let (a, b) = tokio::join!(
        call(&state, Method::POST, &grab_uri, Some(grab_body.clone())),
        call(&state, Method::POST, &grab_uri, Some(grab_body))
    );
    assert_eq!(a.0, StatusCode::OK, "{}", a.1);
    assert_eq!(b.0, StatusCode::OK, "{}", b.1);
    assert_eq!(movies.add_calls.count(), 0);
    assert_eq!(movies.update_calls.count(), 0);

    // Concurrent absent-title grabs add only once, then reuse the tracked entry.
    movies.lookups.push(Ok(None));
    movies.lookups.push(Ok(Some(existing.clone())));
    let (a, b) = tokio::join!(
        call(
            &state,
            Method::POST,
            &grab_uri,
            Some(json!({"candidate": witch_cand}))
        ),
        call(
            &state,
            Method::POST,
            &grab_uri,
            Some(json!({"candidate": witch_cand}))
        )
    );
    assert_eq!(a.0, StatusCode::OK, "{}", a.1);
    assert_eq!(b.0, StatusCode::OK, "{}", b.1);
    assert_eq!(movies.add_calls.count(), 1);

    // Managers must not correlate a grab with a different title.
    let mut wrong = existing.clone();
    wrong.tmdb_id = Some(999999);
    for lookup_mismatch in [true, false] {
        if lookup_mismatch {
            movies.lookups.push(Ok(Some(wrong.clone())));
        } else {
            movies.lookups.push(Ok(None));
            movies.adds.push(Ok(wrong.clone()));
        }
        let (status, error) = call(&state, Method::POST, "/api/acquisitions",
            Some(json!({"url": "https://fshare.vn/file/MISMATCH", "media": {"type": "movie", "tmdb": 523849, "title": "The Witch"}, "target": {"kind": "movie"}}))).await;
        assert_eq!(status, StatusCode::CONFLICT, "{error}");
        assert!(error["error"]["message"]
            .as_str()
            .unwrap()
            .contains("different title"));
    }

    // A tracked series remains usable when search supplies TMDB but no TVDB.
    let existing_series = series
        .add(&tracked_media, &AddOptions::default())
        .await
        .unwrap();
    series.lookups.push(Ok(Some(existing_series.clone())));
    series.add_calls.clear();
    let (status, created) = call(&state, Method::POST, "/api/acquisitions",
        Some(json!({"url": "https://fshare.vn/file/TMDBSERIES", "media": {"type": "series", "tmdb": 95396, "title": "Severance"}, "target": {"kind": "season", "season": 1}}))).await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    assert_eq!(series.add_calls.count(), 0);
    // New TMDB-only titles let the manager resolve the canonical TVDB ID.
    let mut resolved_series = existing_series;
    resolved_series.tmdb_id = Some(95396);
    resolved_series.tvdb_id = Some(371980);
    series.adds.push(Ok(resolved_series));
    let (status, created) = call(&state, Method::POST, "/api/acquisitions",
        Some(json!({"url": "https://fshare.vn/file/RESOLVE_TVDB", "media": {"type": "series", "tmdb": 95396, "title": "Severance"}, "target": {"kind": "season", "season": 1}}))).await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    assert_eq!(series.add_calls.count(), 1);
    series
        .adds
        .push(Err(flasharr_core::domain::CoreError::invalid(
            "Cannot resolve TVDB ID",
        )));
    let (status, error) = call(&state, Method::POST, "/api/acquisitions",
        Some(json!({"url": "https://fshare.vn/file/NEEDS_TVDB", "media": {"type": "series", "tmdb": 95396, "title": "Severance"}, "target": {"kind": "season", "season": 1}}))).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{error}");
    assert!(error["error"]["message"].as_str().unwrap().contains("TVDB"));

    // Typed pasted links obey tracking; raw unclassified intake stays supported.
    let typed = json!({"url": "https://fshare.vn/file/TYPED", "media": {"type": "movie", "tmdb": 523849, "title": "The Witch"}, "target": {"kind": "movie"}});
    let (status, error) = call(
        &no_manager,
        Method::POST,
        "/api/acquisitions",
        Some(typed.clone()),
    )
    .await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{error}");
    let (status, created) = call(
        &state,
        Method::POST,
        "/api/acquisitions",
        Some(typed.clone()),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    let mut unidentified = typed;
    unidentified["media"]
        .as_object_mut()
        .unwrap()
        .remove("tmdb");
    let (status, error) = call(
        &state,
        Method::POST,
        "/api/acquisitions",
        Some(unidentified),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{error}");
    assert!(error["error"]["message"].as_str().unwrap().contains("TMDB"));
    let (status, raw) = call(
        &no_manager,
        Method::POST,
        "/api/acquisitions",
        Some(json!({"url": "https://fshare.vn/file/RAW"})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{raw}");
}

#[tokio::test]
async fn warm_cache_resumes_inflight_and_caches_finished_and_evicts_on_force_refresh() {
    let bus = Arc::new(EventBus::new(256, 256));
    let source = Arc::new(FakeSearchSource::new(SourceId::new("slow-cache").unwrap()));
    source.set_delay(Some(Duration::from_millis(250)));
    source.results.push(Ok(vec![RawCandidate {
        name: "Inception 2010 1080p".to_owned(),
        file_name: None,
        locator: flasharr_core::domain::locator::Locator::Torrent {
            info_hash: None,
            source: flasharr_core::domain::locator::TorrentSource::Magnet {
                uri: flasharr_core::domain::locator::SensitiveUrl::new("magnet:?xt=urn:btih:abc"),
            },
        },
        size_bytes: Some(1_000_000),
        info_hash: None,
        seeders: Some(5),
        origin_label: None,
        cache_hint: None,
        files: Vec::new(),
    }]));
    let service = Arc::new(SearchService::new(
        vec![Arc::clone(&source) as Arc<dyn SearchSource>],
        Vec::new(),
        Arc::clone(&bus),
        Arc::new(SequentialIds::new("wc")) as Arc<dyn IdGenerator>,
    ));
    let state = AppState::new(Arc::new(AcceptAll), vec!["search".to_owned()])
        .with_events(bus)
        .with_searches(service);

    // First POST starts a new search (201).
    let (status, first) = call(&state, Method::POST, "/api/searches", Some(movie_query())).await;
    assert_eq!(status, StatusCode::CREATED, "{first}");
    let first_id = first["id"].as_str().unwrap().to_owned();
    assert_eq!(first["cached"], false);
    assert_eq!(first["resumed"], false);

    // Repeating while in-flight resumes the same session (200).
    let (status, resumed) = call(&state, Method::POST, "/api/searches", Some(movie_query())).await;
    assert_eq!(status, StatusCode::OK, "{resumed}");
    assert_eq!(resumed["id"], first_id);
    assert_eq!(resumed["resumed"], true);
    assert_eq!(resumed["cached"], false);

    // Wait for completion.
    sleep(Duration::from_millis(350)).await;
    assert_eq!(source.calls.count(), 1);

    // Repeating after completion serves from warm cache (200).
    let (status, cached) = call(&state, Method::POST, "/api/searches", Some(movie_query())).await;
    assert_eq!(status, StatusCode::OK, "{cached}");
    assert_eq!(cached["id"], first_id);
    assert_eq!(cached["cached"], true);
    assert_eq!(cached["resumed"], false);
    assert!(cached["cached_age_secs"].is_u64());
    assert_eq!(source.calls.count(), 1);

    let (status, snap) = call(
        &state,
        Method::GET,
        &format!("/api/searches/{first_id}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(snap["state"], "finished");
    assert_eq!(snap["rows"].as_array().unwrap().len(), 1);

    // force_refresh bypasses and evicts the old cached session (201).
    let mut refresh = movie_query();
    refresh["force_refresh"] = json!(true);
    source.set_delay(Some(Duration::from_millis(10)));
    let (status, fresh) = call(&state, Method::POST, "/api/searches", Some(refresh)).await;
    assert_eq!(status, StatusCode::CREATED, "{fresh}");
    assert_ne!(fresh["id"], first_id);
    assert_eq!(fresh["cached"], false);
    assert_eq!(fresh["resumed"], false);

    let (old_status, _) = call(
        &state,
        Method::GET,
        &format!("/api/searches/{first_id}"),
        None,
    )
    .await;
    assert_eq!(old_status, StatusCode::NOT_FOUND);
    sleep(Duration::from_millis(100)).await;
    assert_eq!(source.calls.count(), 2);
}
