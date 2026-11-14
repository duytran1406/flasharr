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
        Some(SessionUser { user_id: 1 })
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
