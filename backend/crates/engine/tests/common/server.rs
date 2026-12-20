//! A local HTTP server whose behaviour is chosen by the first path segment:
//!
//! - `/file/<name>`: honours `Range`.
//! - `/norange/<name>`: ignores `Range`, always 200 with the whole file.
//! - `/cut/<name>`: the first request breaks off after half the file; later
//!   requests honour `Range`.
//! - `/stall/<name>`: the first request sends a third and then nothing; later
//!   requests honour `Range`.
//! - `/expire/<token>/<name>`: 403 unless the token is valid; the first request
//!   with `t1` breaks off after half and invalidates `t1`. `t2` is always valid.
//! - `/status/<code>/<name>`: always that status.
//! - `/html/<name>`: 200 with an HTML error page.
//! - `/range416/<name>`: 416 for any `Range`, otherwise the whole file.
//! - `/slow/<name>`: honours `Range`, sends 1 KiB every 5 ms and counts the
//!   downloads running at once.
//! - `/short/<name>`: the first request sends half without a length and ends
//!   normally; later requests honour `Range`.
//! - `/shortonce/<name>`: the first request is like `/short`; later requests 404.
//! - `/smaller/<name>`: 200 with the first 1,500 bytes and a matching length.

use std::{
    collections::HashSet,
    io,
    net::SocketAddr,
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc, Mutex,
    },
    time::Duration,
};

use axum::{
    body::{Body, Bytes},
    http::{header, HeaderMap, StatusCode, Uri},
    response::Response,
    Router,
};
use futures_util::{stream, StreamExt};

/// The test file: a Matroska signature followed by deterministic bytes.
pub fn file_bytes(len: usize) -> Vec<u8> {
    let mut bytes: Vec<u8> = (0..len).map(|i| (i * 31 % 251) as u8).collect();
    bytes[..4].copy_from_slice(&[0x1A, 0x45, 0xDF, 0xA3]);
    bytes
}

pub const FILE_LEN: usize = 64 * 1024;
pub const TEST_ETAG: &str = "\"flasharr-test-etag\"";

/// One request as the server saw it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Seen {
    pub path: String,
    pub range_start: Option<u64>,
    pub range_end: Option<u64>,
    pub if_range: Option<String>,
}

#[derive(Debug)]
pub struct ServerState {
    pub data: Vec<u8>,
    pub seen: Mutex<Vec<Seen>>,
    pub active: AtomicUsize,
    pub max_active: AtomicUsize,
    first_done: Mutex<HashSet<String>>,
    invalid_tokens: Mutex<HashSet<String>>,
}

impl ServerState {
    pub fn requests_for(&self, path: &str) -> Vec<Seen> {
        self.seen
            .lock()
            .unwrap()
            .iter()
            .filter(|seen| seen.path == path)
            .cloned()
            .collect()
    }

    /// True the first time it is called for `path`.
    fn first(&self, path: &str) -> bool {
        self.first_done.lock().unwrap().insert(path.to_owned())
    }
}

pub struct TestServer {
    pub base: String,
    pub state: Arc<ServerState>,
}

impl TestServer {
    pub async fn start() -> Self {
        let state = Arc::new(ServerState {
            data: file_bytes(FILE_LEN),
            seen: Mutex::new(Vec::new()),
            active: AtomicUsize::new(0),
            max_active: AtomicUsize::new(0),
            first_done: Mutex::new(HashSet::new()),
            invalid_tokens: Mutex::new(HashSet::new()),
        });
        let shared = Arc::clone(&state);
        let app = Router::new().fallback(move |uri: Uri, headers: HeaderMap| {
            let state = Arc::clone(&shared);
            async move { handle(&state, &uri, &headers) }
        });
        let listener = tokio::net::TcpListener::bind(SocketAddr::from(([127, 0, 0, 1], 0)))
            .await
            .unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });
        Self {
            base: format!("http://{addr}"),
            state,
        }
    }

    pub fn url(&self, path: &str) -> String {
        format!("{}{path}", self.base)
    }
}

/// The `(start, end)` of `bytes=<start>-<end>`; `end` is `None` for an open
/// range like `bytes=<start>-`.
fn range_of(headers: &HeaderMap) -> (Option<u64>, Option<u64>) {
    let Some(value) = headers.get(header::RANGE).and_then(|v| v.to_str().ok()) else {
        return (None, None);
    };
    let Some(rest) = value.strip_prefix("bytes=") else {
        return (None, None);
    };
    match rest.split_once('-') {
        Some((start, "")) => (start.parse().ok(), None),
        Some((start, end)) => (start.parse().ok(), end.parse().ok()),
        None => (None, None),
    }
}

fn handle(state: &Arc<ServerState>, uri: &Uri, headers: &HeaderMap) -> Response {
    let path = uri.path().to_owned();
    let (raw_start, raw_end) = range_of(headers);
    let if_range = headers
        .get(header::IF_RANGE)
        .map(|value| value.to_str().unwrap_or("<non-utf8>").to_owned());
    state.seen.lock().unwrap().push(Seen {
        path: path.clone(),
        range_start: raw_start,
        range_end: raw_end,
        if_range,
    });
    // RFC 9110 §13.1.5: if `If-Range` is present and does not match the
    // representation's strong validator (including an empty `If-Range: ""`),
    // ignore `Range` and serve the full representation (`200 OK`).
    let if_range_valid = headers
        .get(header::IF_RANGE)
        .is_none_or(|value| value.to_str().ok() == Some(TEST_ETAG));
    let (start, end) = if if_range_valid {
        (raw_start, raw_end)
    } else {
        (None, None)
    };
    let segments: Vec<&str> = path.trim_start_matches('/').split('/').collect();
    let data = &state.data;
    match segments.first().copied().unwrap_or("") {
        "file" => ranged(data, start),
        "norange" => whole(data),
        "probe206" if start == Some(0) && end == Some(0) => ranged(data, start),
        "probe206" => whole(data),
        "cut" if state.first(&path) => broken(data, data.len() / 2),
        "cut" => ranged(data, start),
        "stall" if state.first(&path) => stalled(data, data.len() / 3),
        "stall" => ranged(data, start),
        "expire" => expiring(state, segments.get(1).copied().unwrap_or(""), start),
        "status" => status_only(
            segments
                .get(1)
                .and_then(|code| code.parse().ok())
                .unwrap_or(500),
        ),
        "html" => html_page(),
        "range416" if start.is_some() => status_only(416),
        "range416" => whole(data),
        "slow" => slow(state, start),
        // Breaks the first ranged transfer request (not the bytes=0-0 probe)
        // mid-stream once; later ranged requests resume normally. Used by the
        // segmented-transfer tests.
        "segcut" if start.is_some() && end != Some(0) && state.first(&path) => {
            broken(data, data.len() / 2)
        }
        "segcut" => ranged(data, start),
        "short" if state.first(&path) => without_length(&data[..data.len() / 2]),
        "short" => ranged(data, start),
        "shortonce" if state.first(&path) => without_length(&data[..data.len() / 2]),
        "shortonce" => status_only(404),
        "smaller" => whole(&data[..1500]),
        _ => status_only(404),
    }
}

fn whole(data: &[u8]) -> Response {
    Response::builder()
        .status(200)
        .header(header::ETAG, TEST_ETAG)
        .header(header::CONTENT_LENGTH, data.len())
        .body(Body::from(data.to_vec()))
        .unwrap()
}

fn ranged(data: &[u8], start: Option<u64>) -> Response {
    let Some(start) = start else {
        return whole(data);
    };
    let start = start as usize;
    if start >= data.len() {
        return status_only(416);
    }
    Response::builder()
        .status(206)
        .header(header::ETAG, TEST_ETAG)
        .header(header::CONTENT_LENGTH, data.len() - start)
        .header(
            header::CONTENT_RANGE,
            format!("bytes {start}-{}/{}", data.len() - 1, data.len()),
        )
        .body(Body::from(data[start..].to_vec()))
        .unwrap()
}

/// Declares the full length, sends `upto` bytes, then breaks the connection.
///
/// The break waits a moment: an abort resets the TCP connection, and a reset
/// can discard bytes the client received but has not read yet.
fn broken(data: &[u8], upto: usize) -> Response {
    let head = Bytes::copy_from_slice(&data[..upto]);
    let chunks = stream::iter(vec![Ok(head)]).chain(stream::once(async {
        tokio::time::sleep(Duration::from_millis(100)).await;
        Err(io::Error::new(io::ErrorKind::ConnectionReset, "cut"))
    }));
    Response::builder()
        .status(200)
        .header(header::CONTENT_LENGTH, data.len())
        .body(Body::from_stream(chunks))
        .unwrap()
}

/// Declares the full length, sends `upto` bytes, then sends nothing more.
fn stalled(data: &[u8], upto: usize) -> Response {
    let head = Bytes::copy_from_slice(&data[..upto]);
    let chunks = stream::iter(vec![Ok::<_, io::Error>(head)]).chain(stream::pending());
    Response::builder()
        .status(200)
        .header(header::CONTENT_LENGTH, data.len())
        .body(Body::from_stream(chunks))
        .unwrap()
}

/// No length; ends normally after the bytes given.
fn without_length(bytes: &[u8]) -> Response {
    let chunks = stream::iter(vec![Ok::<_, io::Error>(Bytes::copy_from_slice(bytes))]);
    Response::builder()
        .status(200)
        .body(Body::from_stream(chunks))
        .unwrap()
}

fn expiring(state: &Arc<ServerState>, token: &str, start: Option<u64>) -> Response {
    if state.invalid_tokens.lock().unwrap().contains(token) {
        return status_only(403);
    }
    if token == "t1" {
        state.invalid_tokens.lock().unwrap().insert("t1".to_owned());
        return broken(&state.data, state.data.len() / 2);
    }
    ranged(&state.data, start)
}

fn status_only(code: u16) -> Response {
    Response::builder()
        .status(StatusCode::from_u16(code).unwrap())
        .body(Body::empty())
        .unwrap()
}

fn html_page() -> Response {
    Response::builder()
        .status(200)
        .header(header::CONTENT_TYPE, "text/html")
        .body(Body::from(
            "<!DOCTYPE html><html><body>This link has expired.</body></html>",
        ))
        .unwrap()
}

/// Lowers the active count when the response body is dropped.
struct ActiveGuard(Arc<ServerState>);

impl Drop for ActiveGuard {
    fn drop(&mut self) {
        self.0.active.fetch_sub(1, Ordering::SeqCst);
    }
}

fn slow(state: &Arc<ServerState>, start: Option<u64>) -> Response {
    let now = state.active.fetch_add(1, Ordering::SeqCst) + 1;
    state.max_active.fetch_max(now, Ordering::SeqCst);
    let guard = ActiveGuard(Arc::clone(state));
    let begin = start.unwrap_or(0) as usize;
    let data = state.data[begin.min(state.data.len())..].to_vec();
    let total = state.data.len();
    let chunks = stream::unfold((data, 0usize, guard), |(data, offset, guard)| async move {
        if offset >= data.len() {
            return None;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
        let end = (offset + 1024).min(data.len());
        let chunk = Bytes::copy_from_slice(&data[offset..end]);
        Some((Ok::<_, io::Error>(chunk), (data, end, guard)))
    });
    let mut builder = Response::builder().header(header::CONTENT_LENGTH, total - begin);
    builder = if start.is_some() {
        builder.status(206).header(
            header::CONTENT_RANGE,
            format!("bytes {begin}-{}/{total}", total - 1),
        )
    } else {
        builder.status(200)
    };
    builder.body(Body::from_stream(chunks)).unwrap()
}
