//! A local stand-in for a Sonarr or Radarr server, mounted under `/sonarr`
//! so the tests prove the client preserves a base path.
//!
//! No network: it binds an ephemeral port on 127.0.0.1.

#![allow(dead_code)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::{
    net::SocketAddr,
    sync::{Arc, Mutex},
};

use axum::{
    body::Bytes,
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
    Router,
};
use serde_json::Value;
use tokio::net::TcpListener;

const SERIES_BY_TVDB: &str = include_str!("../fixtures/arr/series_by_tvdb.json");
const MOVIE_BY_TMDB: &str = include_str!("../fixtures/arr/movie_by_tmdb.json");
const COMMAND_ACCEPTED: &str = include_str!("../fixtures/arr/command_accepted.json");
const COMMAND_COMPLETED: &str = include_str!("../fixtures/arr/command_completed.json");
const COMMAND_QUEUED: &str = include_str!("../fixtures/arr/command_queued.json");
const COMMAND_FAILED: &str = include_str!("../fixtures/arr/command_failed.json");
const STATUS_SONARR: &str = include_str!("../fixtures/arr/system_status_sonarr.json");
const STATUS_RADARR: &str = include_str!("../fixtures/arr/system_status_radarr.json");

/// The API key the fake accepts; it never appears in a fixture.
pub const API_KEY: &str = "ARR-KEY-FOR-TESTS";

/// One request the fake saw.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Seen {
    pub method: String,
    pub path: String,
    pub query: Vec<(String, String)>,
    pub api_key: Option<String>,
    pub body: Option<Value>,
}

#[derive(Clone, Default)]
pub struct Fake {
    /// Every request in order.
    pub requests: Arc<Mutex<Vec<Seen>>>,
    /// Force a status for the next `series`/`movie` lookup.
    pub force_status: Arc<Mutex<Option<u16>>>,
    /// Force a raw body for `command/{id}`, to test malformed responses.
    pub force_command_body: Arc<Mutex<Option<String>>>,
    /// Force a status for `command` (POST) responses.
    pub force_command_status: Arc<Mutex<Option<u16>>>,
    /// The body `movie/{id}` answers with; `None` uses the built-in one.
    pub movie_body: Arc<Mutex<Option<String>>>,
    /// The body `episode?seriesId=…` answers with; `None` uses the built-in one.
    pub episode_body: Arc<Mutex<Option<String>>>,
    /// The body `history?…` answers with; `None` answers an empty page.
    pub history_body: Arc<Mutex<Option<String>>>,
}

impl Fake {
    pub fn requests(&self) -> Vec<Seen> {
        self.requests
            .lock()
            .map(|list| list.clone())
            .unwrap_or_default()
    }

    pub fn last(&self) -> Option<Seen> {
        self.requests().into_iter().last()
    }

    pub fn set_force_status(&self, status: u16) {
        *self.force_status.lock().unwrap() = Some(status);
    }

    pub fn set_command_body(&self, body: &str) {
        *self.force_command_body.lock().unwrap() = Some(body.to_owned());
    }

    pub fn set_command_status(&self, status: u16) {
        *self.force_command_status.lock().unwrap() = Some(status);
    }

    pub fn set_movie_body(&self, body: &str) {
        *self.movie_body.lock().unwrap() = Some(body.to_owned());
    }

    pub fn set_episode_body(&self, body: &str) {
        *self.episode_body.lock().unwrap() = Some(body.to_owned());
    }

    pub fn set_history_body(&self, body: &str) {
        *self.history_body.lock().unwrap() = Some(body.to_owned());
    }

    /// The paths asked for, in order.
    pub fn paths(&self) -> Vec<String> {
        self.requests().into_iter().map(|seen| seen.path).collect()
    }
}

/// Starts the fake under `/sonarr` on an ephemeral port; returns base URL and handle.
pub async fn start_sonarr() -> (String, Fake) {
    let fake = Fake::default();
    let app = sonarr_routes().with_state(fake.clone());
    let listener = TcpListener::bind(SocketAddr::from(([127, 0, 0, 1], 0)))
        .await
        .unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (format!("http://{address}/sonarr"), fake)
}

/// Starts the fake under `/radarr` on an ephemeral port; returns base URL and handle.
pub async fn start_radarr() -> (String, Fake) {
    let fake = Fake::default();
    let app = radarr_routes().with_state(fake.clone());
    let listener = TcpListener::bind(SocketAddr::from(([127, 0, 0, 1], 0)))
        .await
        .unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (format!("http://{address}/radarr"), fake)
}

fn sonarr_routes() -> Router<Fake> {
    Router::new()
        .route("/sonarr/api/v3/series", get(series_by_tvdb))
        .route("/sonarr/api/v3/series/:id", get(series_by_id))
        .route("/sonarr/api/v3/episode", get(episodes))
        .route("/sonarr/api/v3/history", get(history))
        .route("/sonarr/api/v3/command", post(post_command))
        .route("/sonarr/api/v3/command/:id", get(command_status))
        .route("/sonarr/api/v3/system/status", get(system_status_sonarr))
}

fn radarr_routes() -> Router<Fake> {
    Router::new()
        .route("/radarr/api/v3/movie", get(movie_by_tmdb))
        .route("/radarr/api/v3/movie/:id", get(movie_by_id))
        .route("/radarr/api/v3/history", get(history))
        .route("/radarr/api/v3/command", post(post_command))
        .route("/radarr/api/v3/command/:id", get(command_status))
        .route("/radarr/api/v3/system/status", get(system_status_radarr))
}

fn record(
    state: &Fake,
    method: &str,
    path: &str,
    headers: &HeaderMap,
    query: Vec<(String, String)>,
    body: Option<Value>,
) {
    let api_key = headers
        .get("X-Api-Key")
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned);
    state.requests.lock().unwrap().push(Seen {
        method: method.to_owned(),
        path: path.to_owned(),
        query,
        api_key,
        body,
    });
}

fn keyed(headers: &HeaderMap) -> bool {
    headers
        .get("X-Api-Key")
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| value == API_KEY)
}

fn json_fixture(text: &str) -> Response {
    (
        [(axum::http::header::CONTENT_TYPE, "application/json")],
        text.to_owned(),
    )
        .into_response()
}

async fn series_by_tvdb(
    State(state): State<Fake>,
    headers: HeaderMap,
    Query(query): Query<Vec<(String, String)>>,
) -> Response {
    record(
        &state,
        "GET",
        "/sonarr/api/v3/series",
        &headers,
        query.clone(),
        None,
    );
    if let Some(status) = *state.force_status.lock().unwrap() {
        return StatusCode::from_u16(status)
            .unwrap_or(StatusCode::INTERNAL_SERVER_ERROR)
            .into_response();
    }
    if !keyed(&headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let requested = query
        .iter()
        .find(|(key, _)| key == "tvdbId")
        .map(|(_, value)| value.as_str());
    if requested == Some("999") {
        json_fixture(SERIES_BY_TVDB)
    } else {
        json_fixture("[]")
    }
}

async fn series_by_id(
    Path(id): Path<i64>,
    State(state): State<Fake>,
    headers: HeaderMap,
) -> Response {
    record(
        &state,
        "GET",
        &format!("/sonarr/api/v3/series/{id}"),
        &headers,
        Vec::new(),
        None,
    );
    if id == 42 {
        json_fixture(
            r#"{"id":42,"monitored":true,"statistics":{"episodeFileCount":3},"path":"/tv/Example Show"}"#,
        )
    } else {
        StatusCode::NOT_FOUND.into_response()
    }
}

async fn movie_by_tmdb(
    State(state): State<Fake>,
    headers: HeaderMap,
    Query(query): Query<Vec<(String, String)>>,
) -> Response {
    record(
        &state,
        "GET",
        "/radarr/api/v3/movie",
        &headers,
        query.clone(),
        None,
    );
    if let Some(status) = *state.force_status.lock().unwrap() {
        return StatusCode::from_u16(status)
            .unwrap_or(StatusCode::INTERNAL_SERVER_ERROR)
            .into_response();
    }
    if !keyed(&headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let requested = query
        .iter()
        .find(|(key, _)| key == "tmdbId")
        .map(|(_, value)| value.as_str());
    if requested == Some("550") {
        json_fixture(MOVIE_BY_TMDB)
    } else {
        json_fixture("[]")
    }
}

async fn movie_by_id(
    Path(id): Path<i64>,
    State(state): State<Fake>,
    headers: HeaderMap,
) -> Response {
    record(
        &state,
        "GET",
        &format!("/radarr/api/v3/movie/{id}"),
        &headers,
        Vec::new(),
        None,
    );
    if let Some(body) = state.movie_body.lock().unwrap().clone() {
        return json_fixture(&body);
    }
    if id == 77 {
        json_fixture(
            r#"{"id":77,"monitored":true,"hasFile":false,"path":"/movies/Example Movie","movieFile":null}"#,
        )
    } else {
        StatusCode::NOT_FOUND.into_response()
    }
}

async fn post_command(State(state): State<Fake>, headers: HeaderMap, body: Bytes) -> Response {
    let parsed = serde_json::from_slice::<Value>(&body).ok();
    record(
        &state,
        "POST",
        "/sonarr/api/v3/command",
        &headers,
        Vec::new(),
        parsed,
    );
    if !keyed(&headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    if let Some(status) = *state.force_command_status.lock().unwrap() {
        return StatusCode::from_u16(status)
            .unwrap_or(StatusCode::INTERNAL_SERVER_ERROR)
            .into_response();
    }
    json_fixture(COMMAND_ACCEPTED)
}

async fn command_status(
    Path(id): Path<i64>,
    State(state): State<Fake>,
    headers: HeaderMap,
) -> Response {
    record(
        &state,
        "GET",
        &format!("/sonarr/api/v3/command/{id}"),
        &headers,
        Vec::new(),
        None,
    );
    if !keyed(&headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    if let Some(body) = state.force_command_body.lock().unwrap().clone() {
        return json_fixture(&body);
    }
    match id {
        123 => json_fixture(COMMAND_COMPLETED),
        124 => json_fixture(COMMAND_QUEUED),
        125 => json_fixture(COMMAND_FAILED),
        // An unknown status value exercises the Unknown -> error path.
        126 => json_fixture(r#"{"id":126,"name":"RescanSeries","status":"pendingz"}"#),
        // A body missing `id` exercises the malformed-response path.
        127 => json_fixture(r#"{"name":"RescanSeries","status":"queued"}"#),
        _ => StatusCode::NOT_FOUND.into_response(),
    }
}

/// `GET /api/v3/episode?seriesId=…`.
async fn episodes(
    State(state): State<Fake>,
    headers: HeaderMap,
    Query(query): Query<Vec<(String, String)>>,
) -> Response {
    record(
        &state,
        "GET",
        "/sonarr/api/v3/episode",
        &headers,
        query,
        None,
    );
    if !keyed(&headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    match state.episode_body.lock().unwrap().clone() {
        Some(body) => json_fixture(&body),
        None => json_fixture("[]"),
    }
}

/// `GET /api/v3/history?…`.
async fn history(
    State(state): State<Fake>,
    headers: HeaderMap,
    Query(query): Query<Vec<(String, String)>>,
) -> Response {
    record(
        &state,
        "GET",
        "/sonarr/api/v3/history",
        &headers,
        query,
        None,
    );
    if !keyed(&headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    match state.history_body.lock().unwrap().clone() {
        Some(body) => json_fixture(&body),
        None => json_fixture(r#"{"page":1,"pageSize":50,"records":[]}"#),
    }
}

async fn system_status_sonarr(State(state): State<Fake>, headers: HeaderMap) -> Response {
    record(
        &state,
        "GET",
        "/sonarr/api/v3/system/status",
        &headers,
        Vec::new(),
        None,
    );
    if !keyed(&headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    json_fixture(STATUS_SONARR)
}

async fn system_status_radarr(State(state): State<Fake>, headers: HeaderMap) -> Response {
    record(
        &state,
        "GET",
        "/radarr/api/v3/system/status",
        &headers,
        Vec::new(),
        None,
    );
    if !keyed(&headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    json_fixture(STATUS_RADARR)
}
