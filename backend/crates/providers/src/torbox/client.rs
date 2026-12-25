//! One method per TorBox endpoint (`specs/torrent-debrid.md` T3-T26).
//!
//! The API key is a bearer token on every call except `requestdl`, which takes
//! it as a query parameter (T3). That URL is never put in an error message, so a
//! transport failure cannot leak the key (B-SEC-05, T20 FIX).

use std::{sync::Arc, time::Duration};

use flasharr_core::{domain::CoreError, ports::Secret};
use reqwest::{Client, StatusCode};
use serde_json::json;

use super::{
    errors,
    models::{CacheHit, Profile, ResponseEnvelope, TorrentDetails},
};
use crate::common::http::{build_client, HttpProfile, RedirectRule};

/// The public TorBox API base (T2: the stored setting is ignored).
pub const API_BASE: &str = "https://api.torbox.app/v1/api";

/// One API call or one download-link request (T23 FIX: every call has a timeout).
pub const API_TIMEOUT: Duration = Duration::from_secs(20);
pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

const USER_AGENT: &str = concat!("Flasharr/", env!("CARGO_PKG_VERSION"));

/// Milliseconds the readiness poll waits between `mylist` calls.
pub const READY_POLL_INTERVAL: Duration = Duration::from_millis(1_000);

/// How long a direct link is assumed to work. TorBox does not document this; an
/// expired link is refreshed on 403 (T19).
pub const LINK_LIFETIME: Duration = Duration::from_secs(6 * 60 * 60);

/// The HTTP client of one TorBox account.
#[derive(Clone)]
pub struct TorBoxClient {
    inner: Arc<Inner>,
}

struct Inner {
    api_key: Secret,
    client: Client,
    /// Overridable in tests only; production always uses [`API_BASE`].
    base: String,
}

impl TorBoxClient {
    /// Builds the client. No network I/O.
    pub fn new(api_key: Secret) -> Result<Self, CoreError> {
        Self::with_base(API_BASE, api_key)
    }

    /// Builds the client against another base. Tests only.
    pub fn with_base(base: &str, api_key: Secret) -> Result<Self, CoreError> {
        let profile = HttpProfile {
            name: "torbox",
            timeout: API_TIMEOUT,
            connect_timeout: CONNECT_TIMEOUT,
            user_agent: USER_AGENT,
            redirects: RedirectRule::Never,
        };
        Ok(Self {
            inner: Arc::new(Inner {
                api_key,
                client: build_client(&profile)?,
                base: base.trim_end_matches('/').to_owned(),
            }),
        })
    }

    /// The account profile (T25).
    pub async fn profile(&self) -> Result<Profile, CoreError> {
        let response = self
            .get("/user/me?settings=false")
            .send()
            .await
            .map_err(|error| errors::transport("reading the profile", &error))?;
        let envelope = self.parse_envelope(response, "the profile").await?;
        serde_json::from_value(envelope.data).map_err(|_| errors::bad_body("the profile"))
    }

    /// Cache lookup for up to `max_batch` hashes (T4, T5).
    ///
    /// Values may be `true`/`false` or an object; only hits are returned.
    pub async fn check_cached(&self, hashes: &[String]) -> Result<Vec<CacheHit>, CoreError> {
        let normalized = normalize_hashes(hashes);
        if normalized.is_empty() {
            return Ok(Vec::new());
        }
        let response = self
            .post("/torrents/checkcached?format=object&list_files=true")
            .json(&json!({ "hashes": normalized }))
            .send()
            .await
            .map_err(|error| errors::transport("checking the cache", &error))?;
        let envelope = self.parse_envelope(response, "the cache check").await?;
        Ok(parse_cached(envelope.data))
    }

    /// A single torrent's metadata, for a hash the cache check could not size.
    pub async fn torrent_info(&self, hash: &str) -> Result<CacheHit, CoreError> {
        let path = format!(
            "/torrents/torrentinfo?hash={}&timeout=30&use_cache_lookup=true",
            urlencode(hash)
        );
        let response = self
            .get(&path)
            .send()
            .await
            .map_err(|error| errors::transport("reading torrent information", &error))?;
        let envelope = self
            .parse_envelope(response, "the torrent information")
            .await?;
        // The answer need not carry the hash it was asked for; add it before
        // parsing, so a manifest without one still names its hash.
        let mut data = envelope.data;
        if let Some(object) = data.as_object_mut() {
            object
                .entry("hash")
                .or_insert_with(|| serde_json::Value::String(hash.to_ascii_lowercase()));
        }
        let mut hit: CacheHit = serde_json::from_value(data)
            .map_err(|_| errors::bad_body("the torrent information"))?;
        if hit.hash.trim().is_empty() {
            hit.hash = hash.to_ascii_lowercase();
        }
        Ok(hit)
    }

    /// All torrents in the user's TorBox account with their manifests (`mylist`).
    pub async fn list_torrents(&self) -> Result<Vec<TorrentDetails>, CoreError> {
        let response = self
            .get("/torrents/mylist")
            .send()
            .await
            .map_err(|error| errors::transport("listing torrents", &error))?;
        let envelope = self.parse_envelope(response, "the torrent list").await?;
        match envelope.data {
            serde_json::Value::Null => Ok(Vec::new()),
            serde_json::Value::Array(items) => Ok(items
                .into_iter()
                .filter_map(|item| match serde_json::from_value::<TorrentDetails>(item) {
                    Ok(details) => Some(details),
                    Err(error) => {
                        tracing::debug!(%error, "skipping unreadable TorBox mylist entry");
                        None
                    }
                })
                .collect()),
            _ => Err(errors::bad_body("the torrent list")),
        }
    }

    /// A torrent's state and manifest (T11).
    pub async fn torrent_details(&self, torrent_id: u64) -> Result<TorrentDetails, CoreError> {
        let path = format!("/torrents/mylist?id={torrent_id}&files=true");
        let response = self
            .get(&path)
            .send()
            .await
            .map_err(|error| errors::transport("reading a torrent", &error))?;
        let envelope = self.parse_envelope(response, "the torrent").await?;
        let data = match envelope.data {
            serde_json::Value::Array(mut items) if items.len() == 1 => items.remove(0),
            serde_json::Value::Array(items) if items.is_empty() => {
                return Err(errors::not_available("the torrent was not found"))
            }
            serde_json::Value::Array(_) => {
                return Err(errors::bad_body("the torrent: several items for one id"))
            }
            value => value,
        };
        serde_json::from_value(data).map_err(|_| errors::bad_body("the torrent"))
    }

    /// Adds a torrent by hash and returns TorBox's id for it (T11).
    ///
    /// `Unavailable` when the torrent is not cached, so the planner moves on
    /// (`specs/torrent-debrid.md` T24 class mapping).
    pub async fn create_torrent(&self, hash: &str) -> Result<u64, CoreError> {
        let magnet = format!(
            "magnet:?xt=urn:btih:{}&dn=flasharr",
            hash.trim().to_ascii_lowercase()
        );
        let form = reqwest::multipart::Form::new().text("magnet", magnet);
        let response = self
            .post("/torrents/createtorrent")
            .multipart(form)
            .send()
            .await
            .map_err(|error| errors::transport("adding a torrent", &error))?;
        let envelope = self.parse_envelope(response, "adding a torrent").await?;
        envelope
            .data
            .get("torrent_id")
            .and_then(serde_json::Value::as_f64)
            .map(|value| value as u64)
            .ok_or_else(|| errors::bad_body("adding a torrent: no torrent id in the answer"))
    }

    /// A direct download link for one file (T3: the key is a query parameter).
    ///
    /// `file_id` 0 is a real file id on TorBox, not "the whole torrent" (T14).
    pub async fn download_link(&self, torrent_id: u64, file_id: u64) -> Result<String, CoreError> {
        let url = format!(
            "{}/torrents/requestdl?token={}&torrent_id={}&file_id={}",
            self.inner.base,
            urlencode(self.inner.api_key.expose()),
            torrent_id,
            file_id
        );
        // A transport error here would carry the url, and the url carries the
        // key; `errors::transport` never mentions the url (B-SEC-05, T20).
        let response = self
            .inner
            .client
            .get(&url)
            .send()
            .await
            .map_err(|error| errors::transport("requesting a download link", &error))?;
        let envelope = self.parse_envelope(response, "a download link").await?;
        envelope
            .data
            .as_str()
            .map(str::to_owned)
            .ok_or_else(|| errors::bad_body("a download link: not a url"))
    }

    /// Removes a torrent and its files on TorBox (T22).
    pub async fn delete_torrent(&self, torrent_id: u64) -> Result<(), CoreError> {
        let response = self
            .post("/torrents/controltorrent")
            .json(&json!({ "torrent_id": torrent_id, "operation": "delete" }))
            .send()
            .await
            .map_err(|error| errors::transport("removing a torrent", &error))?;
        self.parse_envelope(response, "removing a torrent").await?;
        Ok(())
    }

    fn get(&self, path: &str) -> reqwest::RequestBuilder {
        self.inner
            .client
            .get(format!("{}{path}", self.inner.base))
            .bearer_auth(self.inner.api_key.expose())
    }

    fn post(&self, path: &str) -> reqwest::RequestBuilder {
        self.inner
            .client
            .post(format!("{}{path}", self.inner.base))
            .bearer_auth(self.inner.api_key.expose())
    }

    /// Checks the status and parses the `{success, error, detail, data}` envelope.
    async fn parse_envelope(
        &self,
        response: reqwest::Response,
        what: &str,
    ) -> Result<ResponseEnvelope, CoreError> {
        let response = errors::classify_response(response, what).await?;
        let body = response
            .bytes()
            .await
            .map_err(|error| errors::transport(what, &error))?;
        let envelope: ResponseEnvelope =
            serde_json::from_slice(&body).map_err(|_| errors::bad_body(what))?;
        if envelope.success {
            Ok(envelope)
        } else {
            // `Unavailable`: TorBox said no, and the planner should move on
            // rather than retry the same call.
            Err(errors::not_available(&envelope_detail(&envelope)))
        }
    }
}

/// The message a refused envelope carries, without any secret.
fn envelope_detail(envelope: &ResponseEnvelope) -> String {
    match (&envelope.error, &envelope.detail) {
        (Some(code), Some(detail)) => format!("{code}: {detail}"),
        (Some(code), None) => code.clone(),
        (None, Some(detail)) => detail.clone(),
        (None, None) => "the request was refused".to_owned(),
    }
}

/// Trims, lower-cases and deduplicates hashes (T4).
pub fn normalize_hashes(hashes: &[String]) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    hashes
        .iter()
        .map(|hash| hash.trim().to_ascii_lowercase())
        .filter(|hash| !hash.is_empty() && seen.insert(hash.clone()))
        .collect()
}

/// Turns a `data` value into hits: `true` is a hit with no size or files, an
/// object is a hit, `false` is not a hit (T5).
fn parse_cached(data: serde_json::Value) -> Vec<CacheHit> {
    let mut hits = Vec::new();
    match data {
        serde_json::Value::Object(map) => {
            for (key, mut value) in map {
                let hit = match value {
                    serde_json::Value::Bool(true) => Some(CacheHit {
                        hash: key.clone(),
                        name: None,
                        size: 0,
                        files: Vec::new(),
                    }),
                    serde_json::Value::Bool(false) => None,
                    serde_json::Value::Object(ref mut object) => {
                        object
                            .entry("hash")
                            .or_insert_with(|| serde_json::Value::String(key.clone()));
                        serde_json::from_value::<CacheHit>(value).ok()
                    }
                    _ => serde_json::from_value::<CacheHit>(value).ok(),
                };
                if let Some(mut hit) = hit {
                    if hit.hash.trim().is_empty() {
                        hit.hash = key;
                    }
                    hits.push(hit);
                }
            }
        }
        serde_json::Value::Array(items) => {
            hits.extend(items.into_iter().filter_map(|value| {
                let mut hit = serde_json::from_value::<CacheHit>(value).ok()?;
                hit.hash = hit.hash.to_ascii_lowercase();
                Some(hit)
            }));
        }
        _ => {}
    }
    hits
}

/// Percent-encodes a query value. Only the characters TorBox needs are escaped.
fn urlencode(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(char::from(byte));
            }
            other => out.push_str(&format!("%{other:02X}")),
        }
    }
    out
}

/// True when the status is one TorBox uses for a rejected key.
pub fn is_auth_status(status: StatusCode) -> bool {
    matches!(status, StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN)
}

#[cfg(test)]
mod tests;
