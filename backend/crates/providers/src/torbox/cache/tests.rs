//! Tests of the TorBox cache checker (B-TOR-10: batching).
#![allow(clippy::unwrap_used)]

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use axum::{
    body::Body,
    response::{IntoResponse, Response},
    routing::post,
    Router,
};
use flasharr_core::{
    domain::{ids::ProviderId, info_hash::InfoHash, ErrorClass},
    ports::{CacheChecker, Secret},
};
use tokio::net::TcpListener;

use super::{TorBoxCache, BATCH_SIZE};
use crate::torbox::client::TorBoxClient;

fn hash(byte: u8) -> InfoHash {
    InfoHash::parse(&format!("{byte:02x}").repeat(20)).unwrap()
}

async fn serve(router: Router) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move {
        axum::serve(listener, router).await.unwrap();
    });
    for _ in 0..20 {
        if reqwest::get(format!("{base}/ping")).await.is_err() {
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        } else {
            break;
        }
    }
    base
}

fn cache_for(base: &str) -> TorBoxCache {
    let client = Arc::new(TorBoxClient::with_base(base, Secret::new("KEYTEST")).unwrap());
    TorBoxCache::new(ProviderId::new("torbox").unwrap(), client)
}

#[test]
fn max_batch_is_the_documented_size() {
    assert_eq!(BATCH_SIZE, 100);
}

#[tokio::test]
async fn a_hit_becomes_a_cached_status() {
    // One hash in the answer: one `cached: true`.
    let router = Router::new().route(
        "/torrents/checkcached",
        post(|body: String| async move {
            let _ = body;
            let value = serde_json::json!({
                "success": true,
                "data": { "0000000000000000000000000000000000000000": true }
            });
            (
                [("content-type", "application/json")],
                Body::from(value.to_string()),
            )
                .into_response()
        }),
    );
    let base = serve(router).await;
    let cache = cache_for(&base);
    let statuses = cache.check(&[hash(0)]).await.unwrap();
    assert_eq!(statuses.len(), 1);
    assert!(statuses[0].cached);
}

#[tokio::test]
async fn a_miss_is_absent_from_the_answer() {
    // TorBox sends `false` for a miss; the checker reports nothing for it.
    let router = Router::new().route(
        "/torrents/checkcached",
        post(|_body: String| async {
            json_response(
                r#"{"success":true,"data":{"0000000000000000000000000000000000000000":false}}"#,
            )
        }),
    );
    let base = serve(router).await;
    let cache = cache_for(&base);
    assert!(cache.check(&[hash(0)]).await.unwrap().is_empty());
}

#[tokio::test]
async fn one_thousand_hashes_are_sent_in_batches_of_max_batch() {
    // B-TOR-10: 1,000 hashes arrive as 10 calls of at most 100 hashes.
    let calls = Arc::new(AtomicUsize::new(0));
    let largest = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&calls);
    let largest_ref = Arc::clone(&largest);
    let router = Router::new().route(
        "/torrents/checkcached",
        post(move |body: String| {
            let counter = Arc::clone(&counter);
            let largest_ref = Arc::clone(&largest_ref);
            async move {
                counter.fetch_add(1, Ordering::SeqCst);
                let parsed: serde_json::Value = serde_json::from_str(&body).unwrap();
                let count = parsed["hashes"].as_array().map_or(0, Vec::len);
                largest_ref.fetch_max(count, Ordering::SeqCst);
                json_response(r#"{"success":true,"data":{}}"#)
            }
        }),
    );
    let base = serve(router).await;
    let cache = cache_for(&base);
    // 1,000 hashes, batched by the caller the way the search fan-out batches.
    let hashes: Vec<InfoHash> = (0..1000u32)
        .map(|index| {
            let hex = format!("{index:040x}");
            InfoHash::parse(&hex).unwrap()
        })
        .collect();
    for batch in hashes.chunks(cache.max_batch()) {
        cache.check(batch).await.unwrap();
    }
    assert_eq!(
        calls.load(Ordering::SeqCst),
        10,
        "1,000 hashes = 10 batches"
    );
    assert!(
        largest.load(Ordering::SeqCst) <= BATCH_SIZE,
        "no call may exceed the batch size"
    );
}

#[tokio::test]
async fn a_checker_failure_is_an_error_the_search_skips() {
    let router = Router::new().route(
        "/torrents/checkcached",
        post(|| async { axum::http::StatusCode::INTERNAL_SERVER_ERROR.into_response() }),
    );
    let base = serve(router).await;
    let cache = cache_for(&base);
    let error = cache.check(&[hash(0)]).await.unwrap_err();
    assert!(
        matches!(
            error.class(),
            ErrorClass::Unavailable | ErrorClass::Transient
        ),
        "a failing check must be skip-able, got {:?}",
        error.class()
    );
}

fn json_response(body: &'static str) -> Response {
    ([("content-type", "application/json")], Body::from(body)).into_response()
}

#[tokio::test]
async fn cached_pack_returns_verified_primary_media_files() {
    let hash_hex = "2a614c42af1a7809cc73a60c1e267a75b3bd671c";
    let router = Router::new().route(
        "/torrents/checkcached",
        post(move |_body: String| async move {
            json_response(
                r#"{"success":true,"data":{"2a614c42af1a7809cc73a60c1e267a75b3bd671c":{"hash":"2a614c42af1a7809cc73a60c1e267a75b3bd671c","name":"Spidey S01","size":2000,"files":[{"name":"Spidey S01/Spidey.S01E01.mkv","size":1000},{"name":"Spidey S01/sample.mkv","size":100}]}}}"#,
            )
        }),
    );
    let base = serve(router).await;
    let cache = cache_for(&base);
    let statuses = cache
        .check(&[InfoHash::parse(hash_hex).unwrap()])
        .await
        .unwrap();
    assert_eq!(statuses.len(), 1);
    assert!(statuses[0].cached);
    assert_eq!(statuses[0].files.len(), 1);
    assert_eq!(statuses[0].files[0].season, Some(1));
    assert_eq!(statuses[0].files[0].episodes, vec![1]);
    assert_eq!(statuses[0].files[0].file_id, None);
}
