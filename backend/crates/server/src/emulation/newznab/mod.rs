//! Newznab indexer emulation (spec `emulation.md`, task M5-3).
//!
//! Routes:
//! - `GET /newznab/api` and `GET /api/indexer` (E1 — two mounts of one router).
//! - `GET /newznab/api/download?fcode=…&apikey=…` or `?info_hash=…&apikey=…`.
//!
//! Authenticated by API key (middleware in the parent module; E3-E7 fixes).
//! Session-based login is allowed alongside the key (E3).
//!
//! No port changes are needed: the `SearchService` and `MetadataProvider` are
//! frozen ports. A persistent candidate-reference store (E48) is needed for
//! the fake-NZB download link but is not a port because the references are
//! opaque to Sonarr/Radarr and session-owned (the M5-4 SABnzbd task decodes
//! them). It is defined here as a trait, resolved by an in-memory store in this
//! module, and handed to the search handler.

pub mod auth;
pub mod caps;
pub mod categories;
pub mod ids;
pub mod nzb;
pub mod params;
pub mod search;
pub mod xml;

use axum::{
    extract::{Query, Request, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::get,
    Router,
};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex, PoisonError},
    time::Duration,
};
use tokio::time::sleep;
use tracing::warn;

use self::{
    auth::{check_key, presented_key, AuthFailure, MISMATCH_DELAY},
    caps::CAPS_XML,
    params::NewznabParams,
    search::{handle_search, SearchDeps},
    xml::{build_error, error_codes},
};

use crate::http::state::AppState;
use flasharr_core::app::settings::GeneralSettings;

/// Stores candidate references from the search handler for the download endpoint.
///
/// Session-scoped: the reference is an opaque string that the SABnzbd emulation
/// (M5-4) decodes later. The store is bounded by capacity and time per spec
/// `emulation.md` rule 2.12 (50,000 entries, 30 minutes).
pub trait RefIssuer: Send + Sync {
    /// Stores a fake NZB and returns its opaque reference.
    fn issue(&self, nzb: nzb::FakeNzb) -> String;
    /// Resolves a reference back to a fake NZB, or `None` when it expired.
    fn resolve(&self, reference: &str) -> Option<nzb::FakeNzb>;
}

/// An in-memory reference store with bounded capacity and TTL.
pub struct InMemoryRefStore {
    inner: Mutex<RefStoreInner>,
}

struct RefStoreInner {
    map: HashMap<String, (nzb::FakeNzb, std::time::Instant)>,
    counter: u64,
}

impl InMemoryRefStore {
    pub fn new() -> Self {
        Self {
            inner: Mutex::new(RefStoreInner {
                map: HashMap::new(),
                counter: 0,
            }),
        }
    }
}

impl RefIssuer for InMemoryRefStore {
    fn issue(&self, nzb: nzb::FakeNzb) -> String {
        let mut inner = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
        inner.counter = inner.counter.wrapping_add(1);
        let reference = format!("nzb-ref-{:016x}", inner.counter);
        inner
            .map
            .insert(reference.clone(), (nzb, std::time::Instant::now()));
        // Prune old entries when the map grows large
        if inner.map.len() > 50_000 {
            inner
                .map
                .retain(|_, (_, ts)| ts.elapsed() < Duration::from_secs(30 * 60));
        }
        reference
    }

    fn resolve(&self, reference: &str) -> Option<nzb::FakeNzb> {
        let inner = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
        let (nzb, ts) = inner.map.get(reference)?;
        (ts.elapsed() < Duration::from_secs(30 * 60)).then(|| nzb.clone())
    }
}

impl Default for InMemoryRefStore {
    fn default() -> Self {
        Self::new()
    }
}

/// What the router needs to operate. The host passes this to `newznab_router`.
pub struct NewznabDeps {
    pub search: SearchDeps,
    pub refs: Arc<dyn RefIssuer>,
    pub api_key: String,
}

/// `GET /newznab/api` and `GET /api/indexer`: every function dispatched by `t=`.
///
/// The key comes from the request and is checked against the auth service, so
/// the same key the SABnzbd side accepts works here (E4). The search runs on the
/// state's own service and metadata providers.
pub async fn live_get(
    State(state): State<AppState>,
    headers: HeaderMap,
    request: Request,
) -> Response {
    let query = request.uri().query();
    let params = NewznabParams::from_query(query);
    let Some(presented) = presented_key_or_none(&state, &headers, query).await else {
        return missing_key_response().await;
    };
    match params.t.as_ref() {
        Some(params::TValue::Caps) => caps_response(),
        Some(params::TValue::Search)
        | Some(params::TValue::TvSearch)
        | Some(params::TValue::Movie) => {
            let Some(search) = live_search_deps(&state, &presented).await else {
                return error_response(
                    StatusCode::SERVICE_UNAVAILABLE,
                    error_codes::MISSING_PARAMETER,
                    "Search is not available in this build.",
                )
                .await;
            };
            match handle_search(&params, &search).await {
                Ok(xml) => xml_response(xml),
                Err(err) => error_response(StatusCode::BAD_REQUEST, err.code, err.message).await,
            }
        }
        Some(params::TValue::Unknown(name)) => {
            error_response(
                StatusCode::BAD_REQUEST,
                error_codes::UNKNOWN_FUNCTION,
                format!("Unknown function (t={name})"),
            )
            .await
        }
        None => {
            error_response(
                StatusCode::BAD_REQUEST,
                error_codes::MISSING_PARAMETER,
                "Missing required parameter: t",
            )
            .await
        }
    }
}

pub async fn live_download(
    State(state): State<AppState>,
    Query(raw): Query<HashMap<String, String>>,
    headers: HeaderMap,
    request: Request,
) -> Response {
    if presented_key_or_none(&state, &headers, request.uri().query())
        .await
        .is_none()
    {
        return missing_key_response().await;
    }
    download_response(&raw, request.uri().query())
}

/// The key the request presented, when the auth service accepts it.
///
/// Reusing the presented key keeps the secret out of this module: the links it
/// builds carry the same key the client sent, which is the one it will send back.
async fn presented_key_or_none(
    state: &AppState,
    headers: &HeaderMap,
    query: Option<&str>,
) -> Option<String> {
    let candidate = crate::http::auth_adapters::api_key_from(headers, query)?;
    let auth = state.auth().ok()?;
    auth.check_api_key(&candidate)
        .await
        .ok()?
        .then_some(candidate)
}

async fn missing_key_response() -> Response {
    sleep(MISMATCH_DELAY).await;
    error_response(
        StatusCode::UNAUTHORIZED,
        error_codes::BAD_API_KEY,
        "Incorrect API key",
    )
    .await
}

/// The search dependency of a live request, or `None` when this build has none.
async fn live_search_deps(state: &AppState, api_key: &str) -> Option<SearchDeps> {
    let service = state.searches().ok()?;
    let config = state.config.as_ref();
    let metadata = config.map_or_else(Vec::new, |config| config.registry.metadata_providers());
    let host = match config {
        Some(config) => match config.settings.get::<GeneralSettings>().await {
            Ok(general) => general
                .public_url
                .unwrap_or_else(|| "localhost:8484".to_owned()),
            Err(_) => "localhost:8484".to_owned(),
        },
        None => "localhost:8484".to_owned(),
    };
    Some(SearchDeps {
        service: Arc::clone(service),
        metadata,
        host,
        api_key: api_key.to_owned(),
    })
}

/// Every `tracker=` value of a query string, in order and decoded.
fn tracker_params(query: Option<&str>) -> Vec<String> {
    let mut trackers = Vec::new();
    for pair in query.unwrap_or("").split('&') {
        if let Some(value) = pair.strip_prefix("tracker=") {
            let decoded = params::decode_component(value);
            if !decoded.is_empty() {
                trackers.push(decoded);
            }
        }
    }
    trackers
}

/// The Newznab router: `GET /` (all functions dispatched by `t=`) and
/// `GET /download` (E1).
pub fn newznab_router(deps: Arc<NewznabDeps>) -> Router {
    Router::new()
        .route("/", get(handle_get))
        .route("/download", get(handle_download))
        .with_state(deps)
}

/// Checks the API key. Returns `Some(error_response)` when rejected.
async fn check_auth(headers: &HeaderMap, query: Option<&str>, api_key: &str) -> Option<Response> {
    let presented = presented_key(headers, query);
    match check_key(presented.as_ref(), api_key) {
        Ok(()) => None,
        Err(AuthFailure::Missing) => Some(
            error_response(
                StatusCode::UNAUTHORIZED,
                error_codes::BAD_API_KEY,
                "Missing API key",
            )
            .await,
        ),
        Err(AuthFailure::Mismatch) => {
            sleep(MISMATCH_DELAY).await;
            Some(
                error_response(
                    StatusCode::UNAUTHORIZED,
                    error_codes::BAD_API_KEY,
                    "Incorrect API key",
                )
                .await,
            )
        }
    }
}

/// `GET /newznab/api` — dispatches to caps, search, tvsearch, or movie by `t=`.
async fn handle_get(
    State(deps): State<Arc<NewznabDeps>>,
    Query(_raw): Query<HashMap<String, String>>,
    headers: HeaderMap,
    request: Request,
) -> Response {
    let query = request.uri().query();
    let params = NewznabParams::from_query(query);

    if let Some(err) = check_auth(&headers, query, &deps.api_key).await {
        return err;
    }

    match params.t.as_ref() {
        Some(params::TValue::Caps) => caps_response(),
        Some(params::TValue::Search)
        | Some(params::TValue::TvSearch)
        | Some(params::TValue::Movie) => {
            // X8: the request shape without its key or urls, so a client's
            // real probe is visible in the log.
            search::log_request(&params);
            match handle_search(&params, &deps.search).await {
                Ok(xml) => xml_response(xml),
                Err(err) => error_response(StatusCode::BAD_REQUEST, err.code, err.message).await,
            }
        }
        Some(params::TValue::Unknown(name)) => {
            error_response(
                StatusCode::BAD_REQUEST,
                error_codes::UNKNOWN_FUNCTION,
                format!("Unknown function (t={name})"),
            )
            .await
        }
        None => {
            error_response(
                StatusCode::BAD_REQUEST,
                error_codes::MISSING_PARAMETER,
                "Missing required parameter: t",
            )
            .await
        }
    }
}

/// `GET /newznab/api/download?fcode=…&apikey=…` or `?info_hash=…&apikey=…`.
async fn handle_download(
    State(deps): State<Arc<NewznabDeps>>,
    Query(raw): Query<HashMap<String, String>>,
    headers: HeaderMap,
    request: Request,
) -> Response {
    let query = request.uri().query();

    // E39 fix: check the key here too
    if check_auth(&headers, query, &deps.api_key).await.is_some() {
        sleep(MISMATCH_DELAY).await;
        return (
            StatusCode::UNAUTHORIZED,
            [("Content-Type", "text/plain")],
            "Unauthorized",
        )
            .into_response();
    }

    download_response(&raw, request.uri().query())
}

fn download_response(raw: &HashMap<String, String>, query: Option<&str>) -> Response {
    // E39: exactly one source is required
    let fcode = raw.get("fcode").map(|s| s.as_str());
    let hash = raw.get("info_hash").map(|s| s.as_str());
    let prowlarr_ref = raw.get("prowlarr_ref").map(|s| s.as_str());

    let nzb = match (fcode, hash, prowlarr_ref) {
        (Some(fc), None, None) if !fc.is_empty() => nzb::FakeNzb {
            source: nzb::NzbSource::Fshare(format!("https://www.fshare.vn/file/{fc}")),
            tmdb_id: raw.get("tmdb_id").cloned(),
            tvdb_id: raw.get("tvdb_id").cloned(),
            title: raw.get("title").cloned(),
            media_type: raw.get("media_type").cloned(),
            season: raw.get("season").and_then(|s| s.parse().ok()),
            episode: raw.get("episode").and_then(|s| s.parse().ok()),
            category: raw.get("cat").cloned(),
            trackers: Vec::new(),
        },
        (None, Some(h), None) if !h.is_empty() => {
            if let Some(normalized) = normalize_hash(h) {
                nzb::FakeNzb {
                    source: nzb::NzbSource::Torrent(normalized),
                    tmdb_id: raw.get("tmdb_id").cloned(),
                    tvdb_id: raw.get("tvdb_id").cloned(),
                    title: raw.get("title").cloned(),
                    media_type: raw.get("media_type").cloned(),
                    season: raw.get("season").and_then(|s| s.parse().ok()),
                    episode: raw.get("episode").and_then(|s| s.parse().ok()),
                    category: raw.get("cat").cloned(),
                    // B-EMU-20: the candidate's trackers, so the client ends
                    // up with them. Read from the raw query because a tracker
                    // may be given many times and a map keeps only one.
                    trackers: tracker_params(query),
                }
            } else {
                return (
                    StatusCode::BAD_REQUEST,
                    [("Content-Type", "text/plain")],
                    "Invalid hash",
                )
                    .into_response();
            }
        }
        (None, None, Some(reference)) if nzb::is_prowlarr_reference(reference) => nzb::FakeNzb {
            source: nzb::NzbSource::ProwlarrRef(reference.to_owned()),
            tmdb_id: raw.get("tmdb_id").cloned(),
            tvdb_id: raw.get("tvdb_id").cloned(),
            title: raw.get("title").cloned(),
            media_type: raw.get("media_type").cloned(),
            season: raw.get("season").and_then(|s| s.parse().ok()),
            episode: raw.get("episode").and_then(|s| s.parse().ok()),
            category: raw.get("cat").cloned(),
            trackers: tracker_params(query),
        },
        _ => {
            return (
                StatusCode::BAD_REQUEST,
                [("Content-Type", "text/plain")],
                "Invalid acquisition source",
            )
                .into_response();
        }
    };

    let Some(encoded) = nzb.encode() else {
        warn!("failed to encode fake NZB");
        return (
            StatusCode::BAD_REQUEST,
            [("Content-Type", "text/plain")],
            "Encoding failed",
        )
            .into_response();
    };

    let filename = match &nzb.source {
        nzb::NzbSource::Fshare(url) => {
            let code = url.rsplit('/').next().unwrap_or("download");
            format!("{code}.nzb")
        }
        nzb::NzbSource::Torrent(hash) => {
            format!("{hash}.nzb")
        }
        nzb::NzbSource::ProwlarrRef(reference) => {
            format!("prowlarr-{reference}.nzb")
        }
    };

    (
        StatusCode::OK,
        [
            ("Content-Type", "application/x-nzb"),
            (
                "Content-Disposition",
                &format!("attachment; filename=\"{filename}\""),
            ),
        ],
        encoded,
    )
        .into_response()
}

/// Normalizes a hash to 40-hex lowercase.
fn normalize_hash(value: &str) -> Option<String> {
    let value = value.trim();
    (value.len() == 40 && value.bytes().all(|b| b.is_ascii_hexdigit()))
        .then(|| value.to_ascii_lowercase())
}

fn caps_response() -> Response {
    xml_response(CAPS_XML.to_owned())
}

fn xml_response(body: String) -> Response {
    let trimmed = body.trim().to_owned();
    (
        StatusCode::OK,
        [("Content-Type", "application/xml; charset=utf-8")],
        trimmed,
    )
        .into_response()
}

async fn error_response(status: StatusCode, code: u32, message: impl Into<String>) -> Response {
    let xml = build_error(code, &message.into());
    (
        status,
        [("Content-Type", "application/xml; charset=utf-8")],
        xml.trim().to_owned(),
    )
        .into_response()
}

#[cfg(test)]
#[path = "router_tests.rs"]
mod tests;
