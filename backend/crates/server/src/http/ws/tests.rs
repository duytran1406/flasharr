//! End-to-end tests of `GET /api/ws` against a real server on an ephemeral port.

use std::{net::SocketAddr, sync::Arc, time::Duration};

use async_trait::async_trait;
use flasharr_core::{
    app::events::EventBus,
    domain::{
        acquisition::AcquisitionState,
        event::{DomainEvent, Topic},
        ids::AcquisitionId,
    },
};
use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::{
    connect_async,
    tungstenite::{client::IntoClientRequest, http::HeaderValue, Error as WsError, Message},
    MaybeTlsStream, WebSocketStream,
};

use super::WsSettings;
use crate::http::{
    api_router,
    auth_layer::{SessionUser, SessionValidator},
    state::AppState,
};

type Client = WebSocketStream<MaybeTlsStream<TcpStream>>;

struct AcceptToken;

#[async_trait]
impl SessionValidator for AcceptToken {
    async fn validate(&self, token: &str) -> Option<SessionUser> {
        (token == "good").then_some(SessionUser {
            user_id: 1,
            role: flasharr_core::ports::UserRole::Admin,
        })
    }
}

const COOKIE: &str = "flasharr_session=good";

fn fast_settings() -> WsSettings {
    WsSettings {
        tick: Duration::from_millis(30),
        ping_interval: Duration::from_secs(60),
        allowed_origins: vec!["https://app.example".into()],
        ..WsSettings::default()
    }
}

async fn start(bus: Arc<EventBus>, settings: WsSettings) -> (SocketAddr, AppState) {
    let state = AppState::new(Arc::new(AcceptToken), Vec::new())
        .with_events(bus)
        .with_ws(settings);
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let app = api_router(state.clone());
    tokio::spawn(async move { axum::serve(listener, app).await });
    (addr, state)
}

/// Connects, or returns the HTTP status the upgrade was refused with.
async fn connect(
    addr: SocketAddr,
    cookie: Option<&str>,
    origin: Option<&str>,
) -> Result<Client, u16> {
    let mut request = format!("ws://{addr}/api/ws").into_client_request().unwrap();
    if let Some(cookie) = cookie {
        let value = HeaderValue::from_str(cookie).unwrap();
        request.headers_mut().insert("cookie", value);
    }
    if let Some(origin) = origin {
        let value = HeaderValue::from_str(origin).unwrap();
        request.headers_mut().insert("origin", value);
    }
    match connect_async(request).await {
        Ok((client, _)) => Ok(client),
        Err(WsError::Http(response)) => Err(response.status().as_u16()),
        Err(other) => panic!("expected an HTTP refusal, got {other}"),
    }
}

/// The next JSON message, or `None` if nothing arrives within `wait`.
async fn recv_within(client: &mut Client, wait: Duration) -> Option<Value> {
    loop {
        let next = tokio::time::timeout(wait, client.next()).await.ok()??;
        match next.ok()? {
            Message::Text(text) => return serde_json::from_str(&text).ok(),
            Message::Close(_) => return Some(json!({"type": "__closed"})),
            _ => continue,
        }
    }
}

async fn recv(client: &mut Client) -> Value {
    recv_within(client, Duration::from_secs(3))
        .await
        .expect("a message within 3 seconds")
}

async fn send(client: &mut Client, message: Value) {
    client
        .send(Message::Text(message.to_string()))
        .await
        .unwrap();
}

async fn subscribe(client: &mut Client, topic: &str, after: Option<u64>) {
    let mut message = json!({"type": "subscribe", "topic": topic});
    if let Some(after) = after {
        message["after"] = json!(after);
    }
    send(client, message).await;
}

fn changed(id: &str) -> DomainEvent {
    DomainEvent::AcquisitionChanged {
        id: AcquisitionId::new(id).unwrap(),
        state: AcquisitionState::Downloading,
        progress: None,
        step_index: 0,
        step_total: 1,
        files: Vec::new(),
        fallback_reason: None,
    }
}

fn seqs(frame: &Value) -> Vec<u64> {
    frame["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item["seq"].as_u64().unwrap())
        .collect()
}

#[tokio::test]
async fn an_upgrade_without_a_session_is_refused() {
    let (addr, _) = start(Arc::new(EventBus::new(8, 8)), fast_settings()).await;
    for cookie in [None, Some("flasharr_session=bad")] {
        let status = connect(addr, cookie, None).await.unwrap_err();
        assert_eq!(status, 401, "{cookie:?}");
    }
}

#[tokio::test]
async fn a_foreign_origin_is_refused_and_own_or_configured_origins_are_accepted() {
    let (addr, _) = start(Arc::new(EventBus::new(8, 8)), fast_settings()).await;
    let status = connect(addr, Some(COOKIE), Some("http://evil.example"))
        .await
        .unwrap_err();
    assert_eq!(status, 403);
    let own = format!("http://{addr}");
    for origin in [own.as_str(), "https://app.example"] {
        assert!(
            connect(addr, Some(COOKIE), Some(origin)).await.is_ok(),
            "{origin}"
        );
    }
}

#[tokio::test]
async fn a_reconnect_gets_the_missed_events_in_order() {
    let bus = Arc::new(EventBus::new(16, 64));
    for id in ["a1", "a2", "a3"] {
        bus.publish(Topic::Acquisition, changed(id));
    }
    let (addr, _) = start(Arc::clone(&bus), fast_settings()).await;
    let mut client = connect(addr, Some(COOKIE), None).await.unwrap();
    subscribe(&mut client, "acquisition", Some(1)).await;
    assert_eq!(
        recv(&mut client).await,
        json!({"type": "subscribed", "topic": "acquisition", "latest": 3})
    );
    let replay = recv(&mut client).await;
    assert_eq!(replay["type"], "events");
    assert_eq!(seqs(&replay), vec![2, 3]);
    assert_eq!(replay["items"][0]["event"]["id"], "a2");
}

#[tokio::test]
async fn a_reconnect_past_the_kept_history_gets_resync() {
    let bus = Arc::new(EventBus::new(2, 64));
    for id in ["a1", "a2", "a3", "a4"] {
        bus.publish(Topic::Acquisition, changed(id));
    }
    let (addr, _) = start(Arc::clone(&bus), fast_settings()).await;
    let mut client = connect(addr, Some(COOKIE), None).await.unwrap();
    subscribe(&mut client, "acquisition", Some(1)).await;
    assert_eq!(recv(&mut client).await["type"], "subscribed");
    assert_eq!(
        recv(&mut client).await,
        json!({"type": "resync", "topic": "acquisition"})
    );
}

/// B-RT-01: many changes in one tick arrive as one frame; other topics get nothing.
#[tokio::test]
async fn changes_within_a_tick_arrive_as_one_frame_and_only_to_subscribers() {
    let bus = Arc::new(EventBus::new(256, 256));
    let (addr, _) = start(Arc::clone(&bus), fast_settings()).await;
    let mut watcher = connect(addr, Some(COOKIE), None).await.unwrap();
    let mut bystander = connect(addr, Some(COOKIE), None).await.unwrap();
    subscribe(&mut watcher, "acquisition", None).await;
    subscribe(&mut bystander, "settings", None).await;
    assert_eq!(recv(&mut watcher).await["type"], "subscribed");
    assert_eq!(recv(&mut bystander).await["type"], "subscribed");
    for n in 0..100 {
        bus.publish(Topic::Acquisition, changed(&format!("a{}", n % 10)));
    }
    let frame = recv(&mut watcher).await;
    assert_eq!(frame["type"], "events");
    assert_eq!(frame["latest"], 100);
    assert_eq!(seqs(&frame), (91..=100).collect::<Vec<_>>());
    assert_eq!(
        recv_within(&mut watcher, Duration::from_millis(150)).await,
        None
    );
    assert_eq!(
        recv_within(&mut bystander, Duration::from_millis(150)).await,
        None
    );
}

/// B-RT-03: one change produces exactly one event.
#[tokio::test]
async fn one_change_is_sent_exactly_once() {
    let bus = Arc::new(EventBus::new(16, 64));
    let (addr, _) = start(Arc::clone(&bus), fast_settings()).await;
    let mut client = connect(addr, Some(COOKIE), None).await.unwrap();
    subscribe(&mut client, "acquisition", None).await;
    assert_eq!(recv(&mut client).await["type"], "subscribed");
    bus.publish(Topic::Acquisition, changed("a1"));
    let frame = recv(&mut client).await;
    assert_eq!(seqs(&frame), vec![1]);
    assert_eq!(
        recv_within(&mut client, Duration::from_millis(200)).await,
        None
    );
}

/// B-RT-02: a socket that falls behind is told to resync, then receives new
/// events normally.
#[tokio::test]
async fn a_slow_socket_is_told_to_resync_and_publishers_never_wait() {
    // A live channel of 4: publishing 50 events without yielding overflows it.
    let bus = Arc::new(EventBus::new(256, 4));
    let (addr, _) = start(Arc::clone(&bus), fast_settings()).await;
    let mut client = connect(addr, Some(COOKIE), None).await.unwrap();
    subscribe(&mut client, "acquisition", None).await;
    assert_eq!(recv(&mut client).await["type"], "subscribed");
    for n in 0..50 {
        bus.publish(Topic::Acquisition, changed(&format!("a{n}")));
    }
    let mut saw_resync = false;
    while let Some(message) = recv_within(&mut client, Duration::from_millis(200)).await {
        saw_resync |= message == json!({"type": "resync", "topic": "acquisition"});
    }
    assert!(saw_resync, "the lagging socket was not told to resync");
    bus.publish(Topic::Acquisition, changed("after"));
    let frame = recv(&mut client).await;
    assert_eq!(seqs(&frame), vec![51]);
}

#[tokio::test]
async fn unknown_topics_and_bad_messages_get_an_error_and_the_socket_stays_open() {
    let (addr, _) = start(Arc::new(EventBus::new(8, 8)), fast_settings()).await;
    let mut client = connect(addr, Some(COOKIE), None).await.unwrap();
    subscribe(&mut client, "downloads", None).await;
    assert_eq!(recv(&mut client).await["type"], "error");
    client.send(Message::Text("not json".into())).await.unwrap();
    assert_eq!(recv(&mut client).await["type"], "error");
    subscribe(&mut client, "settings", None).await;
    assert_eq!(recv(&mut client).await["type"], "subscribed");
}

#[tokio::test]
async fn two_unanswered_pings_close_the_socket_and_answered_ones_keep_it() {
    let settings = WsSettings {
        ping_interval: Duration::from_millis(40),
        ..fast_settings()
    };
    let (addr, _) = start(Arc::new(EventBus::new(8, 8)), settings).await;
    let mut silent = connect(addr, Some(COOKIE), None).await.unwrap();
    assert_eq!(recv(&mut silent).await, json!({"type": "ping"}));
    assert_eq!(recv(&mut silent).await, json!({"type": "ping"}));
    assert_eq!(recv(&mut silent).await["type"], "__closed");

    let mut polite = connect(addr, Some(COOKIE), None).await.unwrap();
    for _ in 0..4 {
        assert_eq!(recv(&mut polite).await, json!({"type": "ping"}));
        send(&mut polite, json!({"type": "pong"})).await;
    }
}

#[tokio::test]
async fn shutdown_closes_open_sockets() {
    let (addr, state) = start(Arc::new(EventBus::new(8, 8)), fast_settings()).await;
    let mut client = connect(addr, Some(COOKIE), None).await.unwrap();
    subscribe(&mut client, "settings", None).await;
    assert_eq!(recv(&mut client).await["type"], "subscribed");
    assert_eq!(state.tasks.running(), 1);
    state.tasks.begin_shutdown();
    assert_eq!(recv(&mut client).await["type"], "__closed");
    assert!(state.tasks.shutdown(Duration::from_secs(3)).await);
}

#[test]
fn origin_rules() {
    use axum::http::{header, HeaderMap};

    let headers = |origin: Option<&str>| {
        let mut map = HeaderMap::new();
        map.insert(header::HOST, "flasharr.local:8484".parse().unwrap());
        if let Some(origin) = origin {
            map.insert(header::ORIGIN, origin.parse().unwrap());
        }
        map
    };
    let allowed = vec!["https://app.example".to_owned()];
    assert!(super::origin_allowed(&headers(None), &allowed));
    assert!(super::origin_allowed(
        &headers(Some("http://flasharr.local:8484")),
        &allowed
    ));
    assert!(super::origin_allowed(
        &headers(Some("https://FLASHARR.local:8484")),
        &allowed
    ));
    assert!(super::origin_allowed(
        &headers(Some("https://app.example")),
        &allowed
    ));
    assert!(!super::origin_allowed(
        &headers(Some("http://flasharr.local")),
        &allowed
    ));
    assert!(!super::origin_allowed(&headers(Some("null")), &allowed));
    assert!(!super::origin_allowed(
        &headers(Some("https://evil.example")),
        &allowed
    ));
}
