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
    header::{HeaderValue, AUTHORIZATION, COOKIE},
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

/// How the client authenticates with qBittorrent.
///
/// `ApiKey` is stateless — every request carries a Bearer token and no login
/// call is ever made. `Password` caches a session cookie from
/// `/api/v2/auth/login` and refreshes it once on a 401/403.
#[derive(Clone)]
enum AuthMode {
    None,
    ApiKey {
        /// Pre-built header value; `HeaderValue::from_str` rejects on build,
        /// not on every request.
        header: HeaderValue,
    },
    Password {
        username: String,
        password: Secret,
    },
}

/// The HTTP client for one qBittorrent instance. Clones share the cookie.
#[derive(Clone)]
pub struct QBitClient {
    inner: Arc<Inner>,
}

struct Inner {
    base: Url,
    auth: AuthMode,
    client: Client,
    /// Cached session cookie for password auth. Unused for API-key auth.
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
    /// Add in paused/stopped state so file priorities can be set before transfer.
    pub paused: Option<bool>,
}

impl QBitClient {
    /// Builds the client without authentication (e.g. `LocalHostAuth=false`).
    pub fn without_auth(base: &str) -> Result<Self, CoreError> {
        Self::build(base, AuthMode::None)
    }

    /// Builds the client with username/password auth. No network I/O.
    pub fn new(base: &str, username: &str, password: Secret) -> Result<Self, CoreError> {
        Self::with_password(base, username, password)
    }

    /// Builds the client with username/password auth.
    pub fn with_password(base: &str, username: &str, password: Secret) -> Result<Self, CoreError> {
        Self::build(
            base,
            AuthMode::Password {
                username: username.to_owned(),
                password,
            },
        )
    }

    /// Builds the client with API-key (Bearer token) auth. The key is trimmed,
    /// any accidental `Bearer ` prefix is stripped, and it is validated as a
    /// header value at construction time; no login call is ever made.
    /// Supported by qBittorrent v5+.
    pub fn with_api_key(base: &str, api_key: Secret) -> Result<Self, CoreError> {
        let raw = api_key.expose().trim();
        let token = if raw.eq_ignore_ascii_case("bearer") {
            ""
        } else {
            raw.get(..7)
                .filter(|prefix| prefix.eq_ignore_ascii_case("bearer "))
                .map_or(raw, |prefix| raw[prefix.len()..].trim())
        };
        if token.is_empty() {
            return Err(CoreError::invalid(
                "qBittorrent: the API key cannot be empty",
            ));
        }
        let header = HeaderValue::from_str(&format!("Bearer {token}")).map_err(|_| {
            CoreError::invalid("qBittorrent: the API key is not a valid header value")
        })?;
        Self::build(base, AuthMode::ApiKey { header })
    }

    fn build(base: &str, auth: AuthMode) -> Result<Self, CoreError> {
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
                auth,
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

    /// `GET /api/v2/torrents/info` for every torrent (M11 T-C migration).
    ///
    /// Unlike `torrent_info`, an empty list is a valid answer: an instance with
    /// no torrents has nothing to import.
    pub async fn torrents(&self) -> Result<Vec<Torrent>, CoreError> {
        let resp = self.get_authed("/api/v2/torrents/info").await?;
        ok_json(resp, "torrents/info").await
    }

    /// `GET /api/v2/torrents/info?tag=<tag>`.
    pub async fn torrents_by_tag(&self, tag: &str) -> Result<Vec<Torrent>, CoreError> {
        let path = format!("/api/v2/torrents/info?tag={}", urlencoded(tag));
        let resp = self.get_authed(&path).await?;
        ok_json(resp, "torrents/info?tag").await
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
        if options.paused == Some(true) {
            form = form.text("paused", "true").text("stopped", "true");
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

    /// `POST /api/v2/torrents/filePrio` (`priority`: `0` skip, `1` normal).
    pub async fn set_file_priority(
        &self,
        hash: &str,
        ids: &[usize],
        priority: u8,
    ) -> Result<(), CoreError> {
        if ids.is_empty() {
            return Ok(());
        }
        let joined = ids
            .iter()
            .map(usize::to_string)
            .collect::<Vec<_>>()
            .join("|");
        self.post_form(
            "/api/v2/torrents/filePrio",
            &[
                ("hash", hash.to_owned()),
                ("id", joined),
                ("priority", priority.to_string()),
            ],
        )
        .await
    }

    /// `GET /api/v2/torrents/properties?hash=<hash>`.
    pub async fn torrent_properties(
        &self,
        hash: &str,
    ) -> Result<super::models::TorrentProperties, CoreError> {
        let path = format!("/api/v2/torrents/properties?hash={}", urlencoded(hash));
        let resp = self.get_authed(&path).await?;
        ok_json(resp, "torrents/properties").await
    }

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

    /// Attaches the auth header (Bearer token or cookie) to a request builder.
    /// For API-key auth this is stateless; for password auth it fetches the
    /// session cookie on first use.
    fn auth_get(&self, path: &str) -> Result<reqwest::RequestBuilder, CoreError> {
        let url = self.url(path)?;
        match &self.inner.auth {
            AuthMode::ApiKey { header } => Ok(self
                .inner
                .client
                .get(url)
                .header(AUTHORIZATION, header.clone())),
            AuthMode::None | AuthMode::Password { .. } => {
                // Cookie is fetched lazily by the caller via `cookie()`.
                Ok(self.inner.client.get(url))
            }
        }
    }

    fn auth_post(&self, path: &str) -> Result<reqwest::RequestBuilder, CoreError> {
        let url = self.url(path)?;
        match &self.inner.auth {
            AuthMode::ApiKey { header } => Ok(self
                .inner
                .client
                .post(url)
                .header(AUTHORIZATION, header.clone())),
            AuthMode::None | AuthMode::Password { .. } => Ok(self.inner.client.post(url)),
        }
    }

    async fn get_authed(&self, path: &str) -> Result<reqwest::Response, CoreError> {
        match &self.inner.auth {
            AuthMode::None | AuthMode::ApiKey { .. } => {
                let resp = self
                    .auth_get(path)?
                    .send()
                    .await
                    .map_err(|err| transport_err("GET", &err))?;
                Ok(resp)
            }
            AuthMode::Password { .. } => {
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
        }
    }

    async fn get_text(&self, path: &str) -> Result<String, CoreError> {
        let resp = self.get_authed(path).await?;
        self.check_status(resp.status(), path)?;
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
        match &self.inner.auth {
            AuthMode::None | AuthMode::ApiKey { .. } => {
                let resp = self
                    .auth_post(path)?
                    .form(fields)
                    .send()
                    .await
                    .map_err(|err| transport_err("POST", &err))?;
                let status = resp.status();
                if status == StatusCode::CONFLICT {
                    return Ok(status);
                }
                self.check_status(status, path)?;
                Ok(status)
            }
            AuthMode::Password { .. } => {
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
                if status == StatusCode::CONFLICT {
                    return Ok(status);
                }
                self.check_status(status, path)?;
                Ok(status)
            }
        }
    }

    async fn post_multipart(
        &self,
        path: &str,
        form: reqwest::multipart::Form,
    ) -> Result<reqwest::Response, CoreError> {
        let result = match &self.inner.auth {
            AuthMode::None | AuthMode::ApiKey { .. } => self
                .auth_post(path)?
                .multipart(form)
                .send()
                .await
                .map_err(|err| transport_err("POST multipart", &err)),
            AuthMode::Password { .. } => {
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
        };
        result
    }

    /// True when this client authenticates with an API key (Bearer token)
    /// rather than a session cookie.
    pub fn uses_api_key(&self) -> bool {
        matches!(self.inner.auth, AuthMode::ApiKey { .. })
    }

    async fn cookie(&self) -> Result<String, CoreError> {
        let AuthMode::Password { .. } = &self.inner.auth else {
            // Should never be called for API-key clients; callers check first.
            return Err(CoreError::auth(
                "qBittorrent: cookie auth requested but API key is configured",
            ));
        };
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
        let (username, password) = match &self.inner.auth {
            AuthMode::Password { username, password } => (username, password),
            AuthMode::None | AuthMode::ApiKey { .. } => {
                return Err(CoreError::auth(
                    "qBittorrent: login called without password auth",
                ));
            }
        };
        let resp = self
            .inner
            .client
            .post(self.url("/api/v2/auth/login")?)
            .form(&[
                ("username", username.as_str()),
                ("password", password.expose()),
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

    fn check_status(&self, status: StatusCode, what: &str) -> Result<(), CoreError> {
        require_success_for_auth(status, what, self.uses_api_key())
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
    require_success_for_auth(status, what, false)
}

fn require_success_for_auth(
    status: StatusCode,
    what: &str,
    uses_api_key: bool,
) -> Result<(), CoreError> {
    if status.is_success() {
        Ok(())
    } else if is_auth_status(status) {
        if uses_api_key {
            Err(CoreError::auth(format!(
                "qBittorrent: API key was rejected on {what} (HTTP {}); verify or rotate it in Web UI settings",
                status.as_u16()
            )))
        } else {
            Err(CoreError::auth(format!(
                "qBittorrent: {what} returned {}",
                status.as_u16()
            )))
        }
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
    if options.paused == Some(true) {
        form.push(("paused", "true".to_owned()));
        form.push(("stopped", "true".to_owned()));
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
