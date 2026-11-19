// Test code: the workspace lints allow these only inside #[test] functions,
// not in the helpers and the fake server this test binary shares.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! A local stand-in for a Prowlarr server, answering with the recorded
//! fixtures. Tests read what each request carried, so the "exactly one
//! request per lane" rule (B-SRCH-04) is checked against what really arrived.

use std::{
    collections::HashMap,
    net::SocketAddr,
    sync::{Arc, Mutex},
};

use axum::{
    extract::Query,
    http::{header, HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::get,
    Router,
};
use serde_json::json;
use tokio::net::TcpListener;

const INDEXERS: &str = include_str!("../fixtures/prowlarr/indexers.json");
const TVSEARCH_EPISODE: &str = include_str!("../fixtures/prowlarr/search_tvsearch_episode.json");
const TVSEARCH_SEASON: &str = include_str!("../fixtures/prowlarr/search_tvsearch_season.json");
const TVSEARCH_XML: &str = include_str!("../fixtures/prowlarr/search_tvsearch_xml.xml");
const AGGREGATE: &str = include_str!("../fixtures/prowlarr/aggregate.json");
const TORRENT: &[u8] = include_bytes!("../fixtures/prowlarr/example.torrent");

/// The API key the fake accepts; it never appears in a fixture.
pub const API_KEY: &str = "PROWLARR-KEY-FOR-TESTS";

/// One request the fake saw.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Seen {
    pub path: String,
    pub query: Vec<(String, String)>,
    pub api_key: Option<String>,
}

#[derive(Clone, Default)]
pub struct Fake {
    /// What each `/api/v1/search` request was shaped like, in order.
    pub searches: Arc<Mutex<Vec<Seen>>>,
    /// What each `/api/v1/indexer` request was shaped like.
    pub indexer_lists: Arc<Mutex<usize>>,
    /// Whether search answers should be Torznab XML.
    pub xml: Arc<Mutex<bool>>,
    /// When set, a download url answers `301 Location:` this magnet instead of
    /// the `.torrent` body — the shape a Newznab-style indexer has, which gives
    /// Prowlarr no info hash (B-EMU-NEW-1).
    pub magnet_redirect: Arc<Mutex<Option<String>>>,
}

impl Fake {
    /// The search requests, deduplicated.
    pub fn search_requests(&self) -> Vec<Seen> {
        self.searches
            .lock()
            .map(|list| list.clone())
            .unwrap_or_default()
    }

    /// The count of identical search requests (path + query).
    pub fn duplicate_searches(&self) -> usize {
        let mut seen: HashMap<String, usize> = HashMap::new();
        for request in self.search_requests() {
            let key = format!("{}?{}", request.path, Self::sorted_query(&request));
            *seen.entry(key).or_default() += 1;
        }
        seen.values().filter(|count| **count > 1).count()
    }

    /// How many search requests carried one pair.
    pub fn count_pair(&self, key: &str, value: &str) -> usize {
        self.search_requests()
            .iter()
            .filter(|request| {
                request.query.iter().any(|(request_key, request_value)| {
                    request_key == key && request_value == value
                })
            })
            .count()
    }

    /// Whether every request carried the API key header.
    pub fn all_keyed(&self) -> bool {
        self.search_requests()
            .iter()
            .all(|request| request.api_key.as_deref() == Some(API_KEY))
    }

    /// The query of a request, sorted, for comparing two requests.
    fn sorted_query(request: &Seen) -> String {
        let mut pairs = request.query.clone();
        pairs.sort();
        pairs
            .iter()
            .map(|(key, value)| format!("{key}={value}"))
            .collect::<Vec<_>>()
            .join("&")
    }
}

/// Starts the fake on an ephemeral port; returns its base URL and handle.
pub async fn start() -> (String, Fake) {
    let fake = Fake::default();
    let app = Router::new()
        .route("/api/v1/indexer", get(indexer))
        .route("/api/v1/search", get(search))
        .route("/api/v1/system/status", get(status))
        .route("/download", get(download))
        .with_state(fake.clone());
    let listener = TcpListener::bind(SocketAddr::from(([127, 0, 0, 1], 0)))
        .await
        .unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (format!("http://{address}"), fake)
}

fn keyed(headers: &HeaderMap) -> Option<String> {
    headers
        .get("X-Api-Key")
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned)
}

fn json_fixture(text: &str) -> Response {
    (
        [(header::CONTENT_TYPE, "application/json")],
        text.to_owned(),
    )
        .into_response()
}

fn xml_fixture(text: &str) -> Response {
    ([(header::CONTENT_TYPE, "application/xml")], text.to_owned()).into_response()
}

async fn indexer(state: axum::extract::State<Fake>, headers: HeaderMap) -> Response {
    *state.indexer_lists.lock().unwrap() += 1;
    if keyed(&headers).as_deref() != Some(API_KEY) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    json_fixture(INDEXERS)
}

async fn search(
    state: axum::extract::State<Fake>,
    headers: HeaderMap,
    Query(query): Query<Vec<(String, String)>>,
) -> Response {
    if keyed(&headers).as_deref() != Some(API_KEY) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    state.searches.lock().unwrap().push(Seen {
        path: "/api/v1/search".to_owned(),
        query: query.clone(),
        api_key: keyed(&headers),
    });
    let field = |name: &str| {
        query
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.to_owned())
    };
    if *state.xml.lock().unwrap() {
        return xml_fixture(TVSEARCH_XML);
    }
    let search_type = field("type").unwrap_or_default();
    let episode = query
        .iter()
        .any(|(key, value)| key == "episode" && value == "3");
    match search_type.as_str() {
        "tvsearch" if episode => json_fixture(TVSEARCH_EPISODE),
        "tvsearch" => json_fixture(TVSEARCH_SEASON),
        _ => json_fixture(AGGREGATE),
    }
}

async fn status(state: axum::extract::State<Fake>) -> Response {
    let _ = state;
    json_fixture(&json!({"version": "1.0.0"}).to_string())
}

async fn download(
    state: axum::extract::State<Fake>,
    headers: HeaderMap,
    Query(query): Query<Vec<(String, String)>>,
) -> Response {
    if keyed(&headers).is_none()
        && !query
            .iter()
            .any(|(key, value)| key == "apikey" && value == API_KEY)
    {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let location = state
        .magnet_redirect
        .lock()
        .ok()
        .and_then(|redirect| redirect.clone());
    if let Some(location) = location {
        return (
            StatusCode::MOVED_PERMANENTLY,
            [(header::LOCATION, location)],
        )
            .into_response();
    }
    let _ = state;
    (
        [(header::CONTENT_TYPE, "application/x-bittorrent")],
        TORRENT.to_vec(),
    )
        .into_response()
}
