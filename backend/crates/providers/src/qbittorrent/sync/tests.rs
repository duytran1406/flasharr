//! Tests for the sync/poller logic (B-TOR-15, B-TOR-16).
#![allow(clippy::unwrap_used)]

use std::{
    net::SocketAddr,
    sync::{
        atomic::{AtomicU32, Ordering},
        Arc,
    },
    time::Duration,
};

use axum::{
    extract::Query,
    http::StatusCode,
    response::IntoResponse,
    routing::{get, post},
    Router,
};
use serde::Deserialize;
use tokio::net::TcpListener;
use tokio::sync::Mutex;
use tokio_util::sync::CancellationToken;

use flasharr_core::{domain::ids::ClientId, ports::Secret};

use crate::qbittorrent::{
    client::QBitClient,
    mirror::Mirror,
    sync::{Intervals, QBitSync},
};

// ---- helpers ---------------------------------------------------------------

async fn ok_login() -> impl IntoResponse {
    (
        StatusCode::OK,
        [(axum::http::header::SET_COOKIE, "SID=test; Path=/")],
        "Ok.",
    )
}

async fn start_server(router: Router) -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    addr
}

fn sync_server(full_body: &'static str) -> Router {
    Router::new()
        .route("/api/v2/auth/login", post(ok_login))
        .route(
            "/api/v2/sync/maindata",
            get(move || async move {
                (
                    StatusCode::OK,
                    axum::Json(serde_json::from_str::<serde_json::Value>(full_body).unwrap()),
                )
                    .into_response()
            }),
        )
        .route(
            "/api/v2/transfer/info",
            get(|| async {
                axum::Json(serde_json::json!({
                    "dl_info_speed": 1024,
                    "connection_status": "connected"
                }))
                .into_response()
            }),
        )
}

fn make_syncer(addr: SocketAddr) -> Arc<QBitSync> {
    let base = format!("http://{}:{}", addr.ip(), addr.port());
    let client = Arc::new(QBitClient::new(&base, "admin", Secret::new("pw")).unwrap());
    let mirror = Arc::new(Mutex::new(Mirror::new(ClientId::new("qbit-test").unwrap())));
    Arc::new(QBitSync::new(
        client,
        mirror,
        Intervals::new(Duration::from_millis(10), Duration::from_millis(10)),
    ))
}

// ---- tests -----------------------------------------------------------------

/// B-TOR-16: a steady-state poll calls only `sync/maindata`.
#[tokio::test]
async fn one_poll_calls_only_maindata() {
    let sync_count = Arc::new(AtomicU32::new(0));
    let sc = sync_count.clone();
    let app = Router::new()
        .route("/api/v2/auth/login", post(ok_login))
        .route(
            "/api/v2/sync/maindata",
            get(move || {
                let sc = sc.clone();
                async move {
                    sc.fetch_add(1, Ordering::SeqCst);
                    axum::Json(serde_json::json!({
                        "rid": 1,
                        "full_update": true,
                        "torrents": {}
                    }))
                    .into_response()
                }
            }),
        )
        .route(
            "/api/v2/transfer/info",
            get(|| async { axum::Json(serde_json::json!({})).into_response() }),
        );
    let addr = start_server(app).await;
    let syncer = make_syncer(addr);
    syncer.poll_once().await.unwrap();
    assert_eq!(
        sync_count.load(Ordering::SeqCst),
        1,
        "exactly one maindata call"
    );
}

/// B-TOR-16: `rid` increments each call; version endpoints never called here.
#[tokio::test]
async fn rid_advances_between_polls() {
    #[derive(Deserialize)]
    struct Params {
        rid: i64,
    }
    let last_rid = Arc::new(AtomicU32::new(999));
    let lr = last_rid.clone();
    let app = Router::new()
        .route("/api/v2/auth/login", post(ok_login))
        .route(
            "/api/v2/sync/maindata",
            get(move |Query(p): Query<Params>| {
                let lr = lr.clone();
                async move {
                    lr.store(p.rid as u32, Ordering::SeqCst);
                    axum::Json(serde_json::json!({ "rid": p.rid + 1, "full_update": p.rid == 0 }))
                        .into_response()
                }
            }),
        )
        .route(
            "/api/v2/transfer/info",
            get(|| async { axum::Json(serde_json::json!({})).into_response() }),
        );
    let addr = start_server(app).await;
    let syncer = make_syncer(addr);
    // First poll: rid=0 (full sync).
    syncer.poll_once().await.unwrap();
    assert_eq!(last_rid.load(Ordering::SeqCst), 0, "first poll sends rid=0");
    // Second poll: rid=1.
    syncer.poll_once().await.unwrap();
    assert_eq!(
        last_rid.load(Ordering::SeqCst),
        1,
        "second poll advances rid"
    );
}

/// After a failed poll the rid resets to 0 (full sync on reconnect).
#[tokio::test]
async fn failed_poll_resets_rid() {
    let call_count = Arc::new(AtomicU32::new(0));
    let cc = call_count.clone();
    let last_rid = Arc::new(AtomicU32::new(999));
    let lr = last_rid.clone();
    let app = Router::new()
        .route("/api/v2/auth/login", post(ok_login))
        .route(
            "/api/v2/sync/maindata",
            get(move |Query(p): Query<Params>| {
                let cc = cc.clone();
                let lr = lr.clone();
                async move {
                    let n = cc.fetch_add(1, Ordering::SeqCst);
                    lr.store(p.rid as u32, Ordering::SeqCst);
                    if n == 1 {
                        // Second call fails.
                        StatusCode::INTERNAL_SERVER_ERROR.into_response()
                    } else {
                        axum::Json(
                            serde_json::json!({ "rid": p.rid + 1, "full_update": p.rid == 0 }),
                        )
                        .into_response()
                    }
                }
            }),
        )
        .route(
            "/api/v2/transfer/info",
            get(|| async { axum::Json(serde_json::json!({})).into_response() }),
        );
    let addr = start_server(app).await;
    let syncer = make_syncer(addr);
    syncer.poll_once().await.unwrap(); // poll 1: ok, rid → 1
    syncer.poll_once().await.unwrap_err(); // poll 2: fails, rid reset
    syncer.poll_once().await.unwrap(); // poll 3: full sync, rid=0 again
    assert_eq!(
        last_rid.load(Ordering::SeqCst),
        0,
        "third poll must reset rid=0"
    );
}

/// B-TOR-15: two independent instances; one failing does not affect the other.
/// This test just verifies that two `QBitSync` instances operate independently.
#[tokio::test]
async fn two_instances_are_independent() {
    let good_app = sync_server(r#"{"rid":1,"full_update":true,"torrents":{}}"#);
    let good_addr = start_server(good_app).await;

    let bad_app = Router::new()
        .route("/api/v2/auth/login", post(ok_login))
        .route(
            "/api/v2/sync/maindata",
            get(|| async { StatusCode::SERVICE_UNAVAILABLE.into_response() }),
        )
        .route(
            "/api/v2/transfer/info",
            get(|| async { axum::Json(serde_json::json!({})).into_response() }),
        );
    let bad_addr = start_server(bad_app).await;

    let good = make_syncer(good_addr);
    let bad = make_syncer(bad_addr);

    // The bad one fails; the good one must still produce a result.
    bad.poll_once().await.unwrap_err();
    good.poll_once().await.unwrap();
}

/// `poke()` causes the loop to poll immediately (observable via shutdown).
#[tokio::test]
async fn poke_triggers_immediate_poll() {
    let count = Arc::new(AtomicU32::new(0));
    let c = count.clone();
    let app = Router::new()
        .route("/api/v2/auth/login", post(ok_login))
        .route(
            "/api/v2/sync/maindata",
            get(move || {
                let c = c.clone();
                async move {
                    c.fetch_add(1, Ordering::SeqCst);
                    axum::Json(serde_json::json!({ "rid": 1, "full_update": true })).into_response()
                }
            }),
        )
        .route(
            "/api/v2/transfer/info",
            get(|| async { axum::Json(serde_json::json!({})).into_response() }),
        );
    let addr = start_server(app).await;
    // Use a very long idle interval so the loop only polls when poked.
    let base = format!("http://{}:{}", addr.ip(), addr.port());
    let client = Arc::new(QBitClient::new(&base, "admin", Secret::new("pw")).unwrap());
    let mirror = Arc::new(Mutex::new(Mirror::new(ClientId::new("qbit-poke").unwrap())));
    let syncer = Arc::new(QBitSync::new(
        client,
        mirror,
        Intervals::new(Duration::from_secs(600), Duration::from_secs(600)),
    ));
    let cancel = CancellationToken::new();
    let syncer2 = Arc::clone(&syncer);
    let cancel2 = cancel.clone();
    let handle = tokio::spawn(async move { syncer2.run(cancel2).await });
    // Wait for the initial poll to complete.
    tokio::time::sleep(Duration::from_millis(200)).await;
    let before = count.load(Ordering::SeqCst);
    // Poke it.
    syncer.poke();
    tokio::time::sleep(Duration::from_millis(200)).await;
    let after = count.load(Ordering::SeqCst);
    cancel.cancel();
    handle.await.unwrap().unwrap();
    assert!(after > before, "poke must trigger at least one extra poll");
}

/// Interval switches to active when active_count > 0.
#[test]
fn interval_selection_prefers_active_when_there_are_items() {
    let intervals = Intervals::new(Duration::from_secs(5), Duration::from_secs(30));
    assert_eq!(intervals.choose(0, 0), Duration::from_secs(30));
    assert_eq!(intervals.choose(1, 0), Duration::from_secs(5));
    assert_eq!(intervals.choose(0, 1), Duration::from_secs(5));
}

#[derive(Deserialize)]
struct Params {
    rid: i64,
}

#[tokio::test]
async fn completion_waits_for_verified_files_and_retries_without_a_new_delta() {
    use crate::qbittorrent::models::TorrentFile;
    use flasharr_core::ports::{ClientEvent, ClientItemState};
    let calls = Arc::new(AtomicU32::new(0));
    let count = calls.clone();
    let app = sync_server(r#"{"rid":2,"torrents":{"aaa":{"name":"Custom title","content_path":"/downloads/Pack","state":"stalledUP","progress":1.0,"tags":"flasharr:one"}}}"#)
        .route("/api/v2/torrents/files", get(move || {
            let n = count.fetch_add(1, Ordering::SeqCst);
            async move {
                if n == 0 {
                    return StatusCode::SERVICE_UNAVAILABLE.into_response();
                }
                axum::Json(serde_json::json!([
                    {"name":"Pack/S02E13.avi","index":0,"size":100,"progress":1.0,"priority":1},
                    {"name":"Pack/skip.avi","index":1,"size":100,"progress":0.0,"priority":0}
                ])).into_response()
            }
        }));
    let syncer = make_syncer(start_server(app).await);
    let mut events = syncer.events.subscribe();
    {
        let mut mirror = syncer.mirror.lock().await;
        mirror.apply(
            serde_json::from_str(
                r#"{"rid":1,"torrents":{"aaa":{"state":"downloading","tags":"flasharr:one"}}}"#,
            )
            .unwrap(),
        );
        mirror.set_files(
            "aaa",
            Mirror::files_to_snapshots(
                "Pack",
                &[TorrentFile {
                    name: "Pack/S02E13.avi".into(),
                    size: 100,
                    priority: 1,
                    progress: 0.87,
                    ..Default::default()
                }],
            ),
        );
    }
    *syncer.cleaner.lock().await = super::QBitCleaner::new(super::QBitCleanupPolicy {
        malware_guard_enabled: false,
        ..Default::default()
    });
    syncer.poll_once().await.unwrap();
    assert_eq!(
        syncer.snapshot().await[0].state,
        ClientItemState::Downloading
    );
    syncer.poll_once().await.unwrap();
    let item = &syncer.snapshot().await[0];
    assert_eq!(item.state, ClientItemState::Finished);
    assert_eq!(item.files[0].name, "S02E13.avi");
    assert_eq!(item.files[0].done_bytes, 100);
    assert!(!item.files[1].selected);
    let mut finished = 0;
    while let Ok(ClientEvent::Changed(item)) = events.try_recv() {
        if item.state == ClientItemState::Finished {
            finished += 1;
            assert!(item.files[0].ready);
        }
    }
    assert_eq!(finished, 1);
    syncer.poll_once().await.unwrap();
    assert_eq!(calls.load(Ordering::SeqCst), 2);
}
