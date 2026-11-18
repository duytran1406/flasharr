//! One method per qBittorrent Web API call used by M4
//! (`specs/torrent-debrid.md` Q4-Q16, B-TOR-12 to B-TOR-14).
//!
//! Login uses a session cookie (Q5); one cached cookie per instance, refreshed
//! once on 401/403 (Q6). The base URL is a plugin setting, not a workspace
//! global (Q2 FIX, B-TOR-17). The password is a secret (Q3 FIX).
//!
//! Calls needed for M6 (rename, peers, priorities, etc.) are not here; the
//! task block restricts M4-2 to the M4 path.

use std::{collections::HashMap, sync::Arc, time::Duration};

use flasharr_core::{
    domain::{CoreError, ErrorClass},
    ports::Secret,
};
use reqwest::{
    header::{HeaderValue, COOKIE},
    Client, StatusCode, Url,
};
use tokio::sync::Mutex;

use super::{
    auth::{session_cookie, LoginError},
    models::{AppInfo, SyncData, Torrent, TransferInfo},
};
use crate::common::http::{build_client, HttpProfile, RedirectRule};

/// Per-request total timeout (`Q4`).
pub const API_TIMEOUT: Duration = Duration::from_secs(15);
pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

const USER_AGENT: &str = "Flasharr/2.0";

/// Flasharr tag added to every torrent it submits (B-TOR-13).
pub const FLASHARR_TAG: &str = "flasharr";

/// What a `torrents/add` call did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AddOutcome {
    /// The torrent was accepted as new.
    Added,
    /// A torrent with the same hash already exists (HTTP 409). The existing
    /// download keeps running; the caller adopts it (A-M5-3).
    Duplicate,
}

/// The HTTP client for one qBittorrent instance. Clones share the cookie.
#[derive(Clone)]
pub struct QBitClient {
    inner: Arc<Inner>,
}

struct Inner {
    base: Url,
    username: String,
    password: Secret,
    client: Client,
    sid: Mutex<Option<String>>,
}

/// What goes into an add-torrent request.
#[derive(Debug, Clone, Default)]
pub struct AddOptions {
    /// Comma-separated tags (B-TOR-13).
    pub tags: Option<String>,
    /// The Flasharr category for this instance.
    pub category: Option<String>,
    /// Destination directory on the qBittorrent host.
    pub save_path: Option<String>,
}

impl QBitClient {
    /// Builds the client. No network I/O.
    pub fn new(base: &str, username: &str, password: Secret) -> Result<Self, CoreError> {
        let base = Url::parse(base.trim())
            .map_err(|_| CoreError::invalid("qBittorrent: the base URL is not valid"))?;
        if !matches!(base.scheme(), "http" | "https") {
            return Err(CoreError::invalid(
                "qBittorrent: the base URL must start with http:// or https://",
            ));
        }
        let profile = HttpProfile {
            name: "qbittorrent",
            timeout: API_TIMEOUT,
            connect_timeout: CONNECT_TIMEOUT,
            user_agent: USER_AGENT,
            redirects: RedirectRule::SameOriginOnly,
        };
        Ok(Self {
            inner: Arc::new(Inner {
                base,
                username: username.to_owned(),
                password,
                client: build_client(&profile)?,
                sid: Mutex::new(None),
            }),
        })
    }

    // ---- version and health ------------------------------------------------

    /// `GET /api/v2/app/version` and `GET /api/v2/app/webapiVersion` (Q15,
    /// B-TOR-16: version endpoints called on connect only).
    pub async fn app_info(&self) -> Result<AppInfo, CoreError> {
        let version = self.get_text("/api/v2/app/version").await?;
        let webapi = self.get_text("/api/v2/app/webapiVersion").await?;
        Ok(AppInfo {
            version: version.trim().to_owned(),
            webapi_version: webapi.trim().to_owned(),
        })
    }

    /// `GET /api/v2/transfer/info` (Q15).
    pub async fn transfer_info(&self) -> Result<TransferInfo, CoreError> {
        let resp = self.get_authed("/api/v2/transfer/info").await?;
        ok_json(resp, "transfer info").await
    }

    // ---- sync ---------------------------------------------------------------

    /// `GET /api/v2/sync/maindata?rid=…` (Q14).
    pub async fn sync_maindata(&self, rid: i64) -> Result<SyncData, CoreError> {
        let path = format!("/api/v2/sync/maindata?rid={rid}");
        let resp = self.get_authed(&path).await?;
        require_success(resp.status(), "sync/maindata")?;
        let mut sync: SyncData = resp
            .json()
            .await
            .map_err(|_| CoreError::unavailable("qBittorrent: sync response could not be read"))?;
        sync.normalize();
        Ok(sync)
    }

    // ---- torrents -----------------------------------------------------------

    /// `GET /api/v2/torrents/info?hashes=<hash>` for one torrent (Q13 FIX).
    ///
    /// `Unavailable` when the hash is not found, never a silent `None` (B-TOR-14).
    pub async fn torrent_info(&self, hash: &str) -> Result<Torrent, CoreError> {
        let path = format!("/api/v2/torrents/info?hashes={}", urlencoded(hash));
        let resp = self.get_authed(&path).await?;
        // Q13 FIX: a non-success must be an error, not "absent".
        require_success(resp.status(), "torrents/info")?;
        let mut list: Vec<Torrent> = resp.json().await.map_err(|_| {
            CoreError::unavailable("qBittorrent: torrents/info response could not be read")
        })?;
        if list.is_empty() {
            return Err(CoreError::not_found(
                "qBittorrent: the torrent is not on this instance",
            ));
        }
        let mut torrent = list.remove(0);
        if torrent.hash.is_empty() {
            torrent.hash = hash.to_ascii_lowercase();
        }
        Ok(torrent)
    }

    /// Adds a torrent by magnet or URL (Q8, Q10, B-TOR-13).
    ///
    /// A torrent whose hash already exists answers `Duplicate` (HTTP 409), not
    /// an error: re-submitting a grab Radarr retried must adopt the running
    /// download instead of failing the acquisition (A-M5-3).
    pub async fn add_by_url(
        &self,
        url_or_magnet: &str,
        options: &AddOptions,
    ) -> Result<AddOutcome, CoreError> {
        let mut form = vec![("urls", url_or_magnet.to_owned())];
        add_options_to_form(&mut form, options);
        let status = self.post_form_status("/api/v2/torrents/add", &form).await?;
        Ok(if status == StatusCode::CONFLICT {
            AddOutcome::Duplicate
        } else {
            AddOutcome::Added
        })
    }

    /// Adds a torrent from a `.torrent` file (Q9, B-TOR-13).
    ///
    /// The file is uploaded as a multipart form; `name` is sanitized to avoid
    /// path traversal in older qBittorrent versions. A duplicate answers
    /// `Duplicate` like [`add_by_url`].
    pub async fn add_by_file(
        &self,
        bytes: Vec<u8>,
        name: &str,
        options: &AddOptions,
    ) -> Result<AddOutcome, CoreError> {
        let safe_name = sanitize_filename(name);
        let part = reqwest::multipart::Part::bytes(bytes)
            .file_name(safe_name)
            .mime_str("application/x-bittorrent")
            .map_err(|_| CoreError::unavailable("qBittorrent: could not build torrent upload"))?;
        let mut form = reqwest::multipart::Form::new().part("torrents", part);
        if let Some(cat) = &options.category {
            form = form.text("category", cat.clone());
        }
        if let Some(path) = &options.save_path {
            form = form.text("savepath", path.clone());
        }
        if let Some(tags) = &options.tags {
            form = form.text("tags", tags.clone());
        }
        let resp = self.post_multipart("/api/v2/torrents/add", form).await?;
        if resp.status() == StatusCode::CONFLICT {
            return Ok(AddOutcome::Duplicate);
        }
        require_success(resp.status(), "torrents/add (file)")?;
        Ok(AddOutcome::Added)
    }

    /// `POST torrents/pause` with fallback to `torrents/stop` on 404 (Q7).
    pub async fn pause(&self, hash: &str) -> Result<(), CoreError> {
        let result = self
            .post_form("/api/v2/torrents/pause", &[("hashes", hash.to_owned())])
            .await;
        if needs_fallback(&result) {
            self.post_form("/api/v2/torrents/stop", &[("hashes", hash.to_owned())])
                .await
        } else {
            result
        }
    }

    /// `POST torrents/resume` with fallback to `torrents/start` on 404 (Q7).
    pub async fn resume(&self, hash: &str) -> Result<(), CoreError> {
        let result = self
            .post_form("/api/v2/torrents/resume", &[("hashes", hash.to_owned())])
            .await;
        if needs_fallback(&result) {
            self.post_form("/api/v2/torrents/start", &[("hashes", hash.to_owned())])
                .await
        } else {
            result
        }
    }

    /// `POST torrents/delete`.
    pub async fn delete(&self, hash: &str, delete_files: bool) -> Result<(), CoreError> {
        self.post_form(
            "/api/v2/torrents/delete",
            &[
                ("hashes", hash.to_owned()),
                ("deleteFiles", delete_files.to_string()),
            ],
        )
        .await
    }

    /// `POST torrents/recheck`.
    pub async fn recheck(&self, hash: &str) -> Result<(), CoreError> {
        self.post_form("/api/v2/torrents/recheck", &[("hashes", hash.to_owned())])
            .await
    }

    /// `POST torrents/reannounce`.
    pub async fn reannounce(&self, hash: &str) -> Result<(), CoreError> {
        self.post_form(
            "/api/v2/torrents/reannounce",
            &[("hashes", hash.to_owned())],
        )
        .await
    }

    /// `POST torrents/setCategory`.
    pub async fn set_category(&self, hash: &str, category: &str) -> Result<(), CoreError> {
        self.post_form(
            "/api/v2/torrents/setCategory",
            &[
                ("hashes", hash.to_owned()),
                ("category", category.to_owned()),
            ],
        )
        .await
    }

    /// `POST torrents/addTags`.
    pub async fn add_tags(&self, hash: &str, tags: &str) -> Result<(), CoreError> {
        self.post_form(
            "/api/v2/torrents/addTags",
            &[("hashes", hash.to_owned()), ("tags", tags.to_owned())],
        )
        .await
    }

    /// `POST torrents/removeTags`.
    pub async fn remove_tags(&self, hash: &str, tags: &str) -> Result<(), CoreError> {
        self.post_form(
            "/api/v2/torrents/removeTags",
            &[("hashes", hash.to_owned()), ("tags", tags.to_owned())],
        )
        .await
    }

    // ---- inspector endpoints (M6) -----------------------------------------

    /// `GET /api/v2/torrents/files?hash=<hash>`.
    pub async fn torrent_files(
        &self,
        hash: &str,
    ) -> Result<Vec<super::models::TorrentFile>, CoreError> {
        let path = format!("/api/v2/torrents/files?hash={}", urlencoded(hash));
        let resp = self.get_authed(&path).await?;
        ok_json(resp, "torrents/files").await
    }

    /// `GET /api/v2/torrents/trackers?hash=<hash>`.
    pub async fn torrent_trackers(
        &self,
        hash: &str,
    ) -> Result<Vec<super::models::TorrentTracker>, CoreError> {
        let path = format!("/api/v2/torrents/trackers?hash={}", urlencoded(hash));
        let resp = self.get_authed(&path).await?;
        ok_json(resp, "torrents/trackers").await
    }

    /// `GET /api/v2/sync/torrentPeers?hash=<hash>&rid=<rid>`.
    pub async fn torrent_peers(
        &self,
        hash: &str,
        rid: i64,
    ) -> Result<super::models::PeersData, CoreError> {
        let path = format!(
            "/api/v2/sync/torrentPeers?hash={}&rid={rid}",
            urlencoded(hash)
        );
        let resp = self.get_authed(&path).await?;
        ok_json(resp, "sync/torrentPeers").await
    }

    /// `GET /api/v2/torrents/categories`.
    pub async fn categories(&self) -> Result<HashMap<String, serde_json::Value>, CoreError> {
        let resp = self.get_authed("/api/v2/torrents/categories").await?;
        ok_json(resp, "torrents/categories").await
    }

    /// `GET /api/v2/torrents/tags`.
    pub async fn tags(&self) -> Result<Vec<String>, CoreError> {
        let resp = self.get_authed("/api/v2/torrents/tags").await?;
        ok_json(resp, "torrents/tags").await
    }

    /// `POST /api/v2/torrents/createCategory`.
    pub async fn create_category(&self, name: &str, save_path: &str) -> Result<(), CoreError> {
        self.post_form(
            "/api/v2/torrents/createCategory",
            &[
                ("category", name.to_owned()),
                ("savePath", save_path.to_owned()),
            ],
        )
        .await
    }

    /// `POST /api/v2/torrents/removeCategories`.
    pub async fn remove_categories(&self, names: &[&str]) -> Result<(), CoreError> {
        self.post_form(
            "/api/v2/torrents/removeCategories",
            &[("categories", names.join("\n"))],
        )
        .await
    }

    /// `POST /api/v2/torrents/deleteTags`.
    pub async fn delete_tags(&self, tags: &[&str]) -> Result<(), CoreError> {
        self.post_form("/api/v2/torrents/deleteTags", &[("tags", tags.join(","))])
            .await
    }

    // ---- bulk actions (M6) ------------------------------------------------

    /// Pauses every hash in the list (pipe-separated).
    pub async fn pause_bulk(&self, hashes: &[&str]) -> Result<(), CoreError> {
        let joined = hashes.join("|");
        let result = self
            .post_form("/api/v2/torrents/pause", &[("hashes", joined.clone())])
            .await;
        if needs_fallback(&result) {
            self.post_form("/api/v2/torrents/stop", &[("hashes", joined)])
                .await
        } else {
            result
        }
    }

    /// Resumes every hash in the list (pipe-separated).
    pub async fn resume_bulk(&self, hashes: &[&str]) -> Result<(), CoreError> {
        let joined = hashes.join("|");
        let result = self
            .post_form("/api/v2/torrents/resume", &[("hashes", joined.clone())])
            .await;
        if needs_fallback(&result) {
            self.post_form("/api/v2/torrents/start", &[("hashes", joined)])
                .await
        } else {
            result
        }
    }

    /// Deletes every hash in the list (pipe-separated).
    pub async fn delete_bulk(&self, hashes: &[&str], delete_files: bool) -> Result<(), CoreError> {
        self.post_form(
            "/api/v2/torrents/delete",
            &[
                ("hashes", hashes.join("|")),
                ("deleteFiles", delete_files.to_string()),
            ],
        )
        .await
    }

    /// Rechecks every hash in the list (pipe-separated).
    pub async fn recheck_bulk(&self, hashes: &[&str]) -> Result<(), CoreError> {
        self.post_form("/api/v2/torrents/recheck", &[("hashes", hashes.join("|"))])
            .await
    }

    /// Sets the category for every hash in the list (pipe-separated).
    pub async fn set_category_bulk(
        &self,
        hashes: &[&str],
        category: &str,
    ) -> Result<(), CoreError> {
        self.post_form(
            "/api/v2/torrents/setCategory",
            &[
                ("hashes", hashes.join("|")),
                ("category", category.to_owned()),
            ],
        )
        .await
    }

    /// Adds the given tags to every hash in the list (pipe-separated).
    pub async fn add_tags_bulk(&self, hashes: &[&str], tags: &str) -> Result<(), CoreError> {
        self.post_form(
            "/api/v2/torrents/addTags",
            &[("hashes", hashes.join("|")), ("tags", tags.to_owned())],
        )
        .await
    }

    /// Removes the given tags from every hash in the list (pipe-separated).
    pub async fn remove_tags_bulk(&self, hashes: &[&str], tags: &str) -> Result<(), CoreError> {
        self.post_form(
            "/api/v2/torrents/removeTags",
            &[("hashes", hashes.join("|")), ("tags", tags.to_owned())],
        )
        .await
    }

    // ---- internals ---------------------------------------------------------

    async fn get_authed(&self, path: &str) -> Result<reqwest::Response, CoreError> {
        let cookie = self.cookie().await?;
        let resp = self
            .inner
            .client
            .get(self.url(path)?)
            .header(COOKIE, cookie_header(&cookie)?)
            .send()
            .await
            .map_err(|err| transport_err("GET", &err))?;
        if is_auth_status(resp.status()) {
            self.clear_cookie(&cookie).await;
            let cookie = self.cookie().await?;
            self.inner
                .client
                .get(self.url(path)?)
                .header(COOKIE, cookie_header(&cookie)?)
                .send()
                .await
                .map_err(|err| transport_err("GET", &err))
        } else {
            Ok(resp)
        }
    }

    async fn get_text(&self, path: &str) -> Result<String, CoreError> {
        let resp = self.get_authed(path).await?;
        require_success(resp.status(), path)?;
        resp.text()
            .await
            .map_err(|_| CoreError::unavailable("qBittorrent: response body could not be read"))
    }

    async fn post_form(&self, path: &str, fields: &[(&str, String)]) -> Result<(), CoreError> {
        self.post_form_status(path, fields).await.map(|_| ())
    }

    /// Like [`post_form`], for the one caller that must tell a duplicate (409)
    /// apart from a real failure: `torrents/add` (A-M5-3).
    async fn post_form_status(
        &self,
        path: &str,
        fields: &[(&str, String)],
    ) -> Result<StatusCode, CoreError> {
        let cookie = self.cookie().await?;
        let resp = self
            .inner
            .client
            .post(self.url(path)?)
            .header(COOKIE, cookie_header(&cookie)?)
            .form(fields)
            .send()
            .await
            .map_err(|err| transport_err("POST", &err))?;
        let resp = if is_auth_status(resp.status()) {
            self.clear_cookie(&cookie).await;
            let cookie = self.cookie().await?;
            let fields_cloned: Vec<(String, String)> = fields
                .iter()
                .map(|(k, v)| (k.to_string(), v.clone()))
                .collect();
            let str_fields: Vec<(&str, &str)> = fields_cloned
                .iter()
                .map(|(k, v)| (k.as_str(), v.as_str()))
                .collect();
            self.inner
                .client
                .post(self.url(path)?)
                .header(COOKIE, cookie_header(&cookie)?)
                .form(&str_fields)
                .send()
                .await
                .map_err(|err| transport_err("POST", &err))?
        } else {
            resp
        };
        let status = resp.status();
        // A duplicate torrent (409) is an outcome the caller decides on, not an
        // error: `torrents/add` returns it without touching the client.
        if status == StatusCode::CONFLICT {
            return Ok(status);
        }
        require_success(status, path)?;
        Ok(status)
    }

    async fn post_multipart(
        &self,
        path: &str,
        form: reqwest::multipart::Form,
    ) -> Result<reqwest::Response, CoreError> {
        let cookie = self.cookie().await?;
        self.inner
            .client
            .post(self.url(path)?)
            .header(COOKIE, cookie_header(&cookie)?)
            .multipart(form)
            .send()
            .await
            .map_err(|err| transport_err("POST multipart", &err))
    }

    async fn cookie(&self) -> Result<String, CoreError> {
        let mut sid = self.inner.sid.lock().await;
        if let Some(cookie) = sid.clone() {
            return Ok(cookie);
        }
        let cookie = self.login().await?;
        *sid = Some(cookie.clone());
        Ok(cookie)
    }

    async fn clear_cookie(&self, expected: &str) {
        let mut sid = self.inner.sid.lock().await;
        if sid.as_deref() == Some(expected) {
            *sid = None;
        }
    }

    async fn login(&self) -> Result<String, CoreError> {
        let resp = self
            .inner
            .client
            .post(self.url("/api/v2/auth/login")?)
            .form(&[
                ("username", self.inner.username.as_str()),
                ("password", self.inner.password.expose()),
            ])
            .send()
            .await
            .map_err(|err| transport_err("login", &err))?;
        let status = resp.status();
        let headers = resp.headers().clone();
        let body = resp.text().await.unwrap_or_default();
        session_cookie(status, &headers, &body).map_err(|err| match err {
            LoginError::Http(_) | LoginError::Rejected | LoginError::NoCookie => {
                CoreError::auth(format!("qBittorrent: {}", err.message()))
            }
            LoginError::Banned => CoreError::unavailable(err.message()),
        })
    }

    fn url(&self, path: &str) -> Result<Url, CoreError> {
        self.inner
            .base
            .join(path.trim_start_matches('/'))
            .map_err(|_| CoreError::unavailable("qBittorrent: could not build a request URL"))
    }
}

// ---- helpers ---------------------------------------------------------------

fn cookie_header(value: &str) -> Result<HeaderValue, CoreError> {
    HeaderValue::from_str(value)
        .map_err(|_| CoreError::unavailable("qBittorrent: the session cookie is invalid"))
}

fn transport_err(action: &str, error: &reqwest::Error) -> CoreError {
    crate::common::http::transport_error("qBittorrent", action, error)
}

fn is_auth_status(status: StatusCode) -> bool {
    matches!(status, StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN)
}

/// Returns `Unavailable` when qBittorrent answered a non-success status.
/// Never returns a silent empty result (B-TOR-14 for `torrents/info`).
fn require_success(status: StatusCode, what: &str) -> Result<(), CoreError> {
    if status.is_success() {
        Ok(())
    } else if is_auth_status(status) {
        Err(CoreError::auth(format!(
            "qBittorrent: {what} returned {}",
            status.as_u16()
        )))
    } else {
        Err(CoreError::unavailable(format!(
            "qBittorrent: {what} answered HTTP {}",
            status.as_u16()
        )))
    }
}

async fn ok_json<T: serde::de::DeserializeOwned>(
    resp: reqwest::Response,
    what: &str,
) -> Result<T, CoreError> {
    require_success(resp.status(), what)?;
    resp.json().await.map_err(|_| {
        CoreError::unavailable(format!("qBittorrent: {what} response could not be parsed"))
    })
}

fn add_options_to_form(form: &mut Vec<(&str, String)>, options: &AddOptions) {
    if let Some(cat) = &options.category {
        form.push(("category", cat.clone()));
    }
    if let Some(path) = &options.save_path {
        form.push(("savepath", path.clone()));
    }
    if let Some(tags) = &options.tags {
        form.push(("tags", tags.clone()));
    }
}

/// True when the result was a 404-like error, so we try the fallback endpoint.
fn needs_fallback(result: &Result<(), CoreError>) -> bool {
    match result {
        Err(error) => matches!(
            error.class(),
            ErrorClass::NotFound | ErrorClass::Unavailable
        ),
        Ok(()) => false,
    }
}

/// A URL-safe percent-encoding of a hash string.
fn urlencoded(value: &str) -> String {
    value
        .bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                char::from(b).to_string()
            }
            other => format!("%{other:02X}"),
        })
        .collect()
}

/// Removes path separators and null bytes from a torrent file name.
pub fn sanitize_filename(name: &str) -> String {
    let name = name.trim();
    if name.is_empty() {
        return "flasharr.torrent".to_owned();
    }
    let clean: String = name
        .chars()
        .map(|ch| match ch {
            '/' | '\\' | '\0' => '_',
            other => other,
        })
        .collect();
    if clean.to_ascii_lowercase().ends_with(".torrent") {
        clean
    } else {
        format!("{clean}.torrent")
    }
}

#[cfg(test)]
mod tests;
