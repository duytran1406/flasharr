//! Targeted non-destructive HTTP client for Jellyfin (10.8–10.10+) and Emby
//! (4.x) media servers.
//!
//! Authenticates via a service-specific request header (never URL query tokens)
//! and enforces [`crate::common::net_guard`] DNS-pinned resolution, redirect
//! origin checks, timeouts, and response size bounds (`fetch_checked` security
//! model extended to support token headers and `POST` JSON bodies while
//! permitting configured homelab LAN origins).

use std::{net::SocketAddr, sync::Arc, time::Duration};

use flasharr_core::{
    domain::{CoreError, ErrorClass},
    ports::Secret,
};
use reqwest::{Method, Response, StatusCode, Url};
use serde::{Deserialize, Serialize};

use super::path_map::{parent_media_folder, PathMapper};
use crate::common::{
    http::{same_origin, transport_error},
    net_guard::{check_resolved, plan_redirect, resolve, FETCH_TIMEOUT, MAX_REDIRECTS},
};

/// Emby authentication header. Jellyfin uses MediaBrowser authorization.
pub const EMBY_TOKEN_HEADER: &str = "X-Emby-Token";

/// Upper bound on any media-server control response body (1 MiB).
pub const MAX_RESPONSE_BYTES: u64 = 1024 * 1024;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const DEFAULT_RATE_LIMIT_DELAY: Duration = Duration::from_secs(30);
const USER_AGENT: &str = concat!("Flasharr/", env!("CARGO_PKG_VERSION"));

/// Downstream media server flavor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MediaServerKind {
    Jellyfin,
    Emby,
}

impl MediaServerKind {
    /// Stable plugin identifier registered in Flasharr's plugin registry.
    pub fn plugin_id(self) -> &'static str {
        match self {
            Self::Jellyfin => "jellyfin",
            Self::Emby => "emby",
        }
    }

    /// Human-readable server label for health status and redacted errors.
    pub fn display_name(self) -> &'static str {
        match self {
            Self::Jellyfin => "Jellyfin",
            Self::Emby => "Emby",
        }
    }
}

/// Incremental filesystem change kind accepted by `POST /Library/Media/Updated`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub enum MediaUpdateKind {
    Created,
    Modified,
    Deleted,
}

impl MediaUpdateKind {
    /// Exact PascalCase wire token expected by Jellyfin and Emby.
    pub fn as_wire_str(self) -> &'static str {
        match self {
            Self::Created => "Created",
            Self::Modified => "Modified",
            Self::Deleted => "Deleted",
        }
    }
}

/// One media file or folder event to report to Jellyfin / Emby.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MediaServerUpdate {
    pub path: String,
    pub update_type: MediaUpdateKind,
    pub is_series: bool,
    pub is_upgrade_replacement: bool,
}

impl MediaServerUpdate {
    /// Newly imported movie file.
    pub fn movie_created(path: impl Into<String>) -> Self {
        Self {
            path: path.into(),
            update_type: MediaUpdateKind::Created,
            is_series: false,
            is_upgrade_replacement: false,
        }
    }

    /// Modified movie file or sidecar in place.
    pub fn movie_modified(path: impl Into<String>) -> Self {
        Self {
            path: path.into(),
            update_type: MediaUpdateKind::Modified,
            is_series: false,
            is_upgrade_replacement: false,
        }
    }

    /// Deleted movie file or folder.
    pub fn movie_deleted(path: impl Into<String>) -> Self {
        Self {
            path: path.into(),
            update_type: MediaUpdateKind::Deleted,
            is_series: false,
            is_upgrade_replacement: false,
        }
    }

    /// Upgraded/replaced movie: emits `Deleted` for `old_path` (when distinct or
    /// provided) plus an upgrade-flagged `Created` event on `new_path` so
    /// [`JellyfinEmbyClient`] refreshes the parent movie folder and forces
    /// Jellyfin/Emby to re-probe video/audio/subtitle streams.
    pub fn movie_upgraded(old_path: Option<&str>, new_path: impl Into<String>) -> Vec<Self> {
        build_upgrade_events(old_path, new_path.into(), false)
    }

    /// Newly imported TV episode file.
    pub fn series_created(path: impl Into<String>) -> Self {
        Self {
            path: path.into(),
            update_type: MediaUpdateKind::Created,
            is_series: true,
            is_upgrade_replacement: false,
        }
    }

    /// Modified TV episode file or sidecar.
    pub fn series_modified(path: impl Into<String>) -> Self {
        Self {
            path: path.into(),
            update_type: MediaUpdateKind::Modified,
            is_series: true,
            is_upgrade_replacement: false,
        }
    }

    /// Deleted TV episode file or series folder.
    pub fn series_deleted(path: impl Into<String>) -> Self {
        Self {
            path: path.into(),
            update_type: MediaUpdateKind::Deleted,
            is_series: true,
            is_upgrade_replacement: false,
        }
    }

    /// Upgraded/replaced TV episode file.
    pub fn series_upgraded(old_path: Option<&str>, new_path: impl Into<String>) -> Vec<Self> {
        build_upgrade_events(old_path, new_path.into(), true)
    }

    /// File or folder rename (`Deleted` old path + `Created` new path).
    pub fn renamed(
        old_path: impl Into<String>,
        new_path: impl Into<String>,
        is_series: bool,
    ) -> Vec<Self> {
        vec![
            Self {
                path: old_path.into(),
                update_type: MediaUpdateKind::Deleted,
                is_series,
                is_upgrade_replacement: false,
            },
            Self {
                path: new_path.into(),
                update_type: MediaUpdateKind::Created,
                is_series,
                is_upgrade_replacement: false,
            },
        ]
    }
}

fn build_upgrade_events(
    old_path: Option<&str>,
    new_path: String,
    is_series: bool,
) -> Vec<MediaServerUpdate> {
    let mut out = Vec::with_capacity(2);
    if let Some(old) = old_path.map(str::trim).filter(|p| !p.is_empty()) {
        out.push(MediaServerUpdate {
            path: old.to_owned(),
            update_type: MediaUpdateKind::Deleted,
            is_series,
            is_upgrade_replacement: true,
        });
    }
    out.push(MediaServerUpdate {
        path: new_path,
        update_type: MediaUpdateKind::Created,
        is_series,
        is_upgrade_replacement: true,
    });
    out
}

/// Server identity returned by `GET /System/Info`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MediaServerSystemInfo {
    pub server_name: String,
    pub version: String,
    pub product_name: Option<String>,
    pub id: Option<String>,
    pub operating_system: Option<String>,
}

/// How [`JellyfinEmbyClient::notify_media_updated`] delivered an update batch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum NotifyOutcome {
    /// No non-empty paths were supplied; no network request was sent.
    NoOp,
    /// Targeted `POST /Library/Media/Updated` succeeded without full rescan.
    TargetedUpdated { count: usize },
    /// `/Library/Media/Updated` answered `404`; fell back to `POST /Library/Refresh`.
    FallbackLibraryRefresh,
}

/// JSON request payload posted to `POST /Library/Media/Updated`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct WireMediaUpdatedRequest {
    pub updates: Vec<WireMediaUpdateEntry>,
}

/// One entry in `POST /Library/Media/Updated`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct WireMediaUpdateEntry {
    pub path: String,
    pub update_type: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct WireSystemInfo {
    #[serde(default, alias = "serverName")]
    server_name: String,
    #[serde(default, alias = "version")]
    version: String,
    #[serde(default, alias = "productName")]
    product_name: Option<String>,
    #[serde(default, alias = "id")]
    id: Option<String>,
    #[serde(default, alias = "operatingSystem")]
    operating_system: Option<String>,
}

/// Shared Jellyfin & Emby client using service-specific token authentication and
/// [`PathMapper`] container path translation.
#[derive(Clone)]
pub struct JellyfinEmbyClient {
    inner: Arc<ClientInner>,
}

struct ClientInner {
    kind: MediaServerKind,
    base: Url,
    api_key: Secret,
    path_map: PathMapper,
    allow_private_lan: bool,
}

impl std::fmt::Debug for JellyfinEmbyClient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("JellyfinEmbyClient")
            .field("kind", &self.inner.kind)
            .field("base", &self.inner.base.as_str())
            .field("path_map", &self.inner.path_map)
            .field("allow_private_lan", &self.inner.allow_private_lan)
            .finish_non_exhaustive()
    }
}

impl JellyfinEmbyClient {
    /// Validates `base_url` and `api_key` without performing network I/O.
    ///
    /// `allow_private_lan` defaults to `true` so homelab LAN / Docker origins
    /// (`http://192.168.1.10:8096`, `http://jellyfin:8096`) are permitted for
    /// the configured origin while remaining DNS-pinned and blocked from
    /// cross-origin redirects.
    pub fn new(
        kind: MediaServerKind,
        base_url: &str,
        api_key: Secret,
        path_map: PathMapper,
    ) -> Result<Self, CoreError> {
        let base = normalize_base_url(kind, base_url)?;
        validate_api_key(kind, &api_key)?;
        Ok(Self {
            inner: Arc::new(ClientInner {
                kind,
                base,
                api_key,
                path_map,
                allow_private_lan: true,
            }),
        })
    }

    /// Convenience constructor for a Jellyfin instance.
    pub fn jellyfin(
        base_url: &str,
        api_key: Secret,
        path_map: PathMapper,
    ) -> Result<Self, CoreError> {
        Self::new(MediaServerKind::Jellyfin, base_url, api_key, path_map)
    }

    /// Convenience constructor for an Emby instance.
    pub fn emby(base_url: &str, api_key: Secret, path_map: PathMapper) -> Result<Self, CoreError> {
        Self::new(MediaServerKind::Emby, base_url, api_key, path_map)
    }

    /// Controls whether the configured origin may resolve to private LAN or
    /// loopback IPs under [`crate::common::net_guard`] DNS verification.
    pub fn with_private_lan(self, allow_private_lan: bool) -> Self {
        Self {
            inner: Arc::new(ClientInner {
                kind: self.inner.kind,
                base: self.inner.base.clone(),
                api_key: self.inner.api_key.clone(),
                path_map: self.inner.path_map.clone(),
                allow_private_lan,
            }),
        }
    }

    /// Which server flavor (`Jellyfin` or `Emby`) this client targets.
    pub fn kind(&self) -> MediaServerKind {
        self.inner.kind
    }

    /// Normalized base URL (trailing-slash terminated).
    pub fn base_url(&self) -> &Url {
        &self.inner.base
    }

    /// Container path mapper attached to this client.
    pub fn path_mapper(&self) -> &PathMapper {
        &self.inner.path_map
    }

    /// True when the configured origin is allowed to resolve to private LAN IPs.
    pub fn allows_private_lan(&self) -> bool {
        self.inner.allow_private_lan
    }

    /// Translates and expands `updates` into the exact wire entries sent to
    /// `POST /Library/Media/Updated`.
    pub fn plan_wire_updates(&self, updates: &[MediaServerUpdate]) -> Vec<WireMediaUpdateEntry> {
        let mut entries = Vec::with_capacity(updates.len());
        for update in updates {
            if update.path.trim().is_empty() {
                continue;
            }
            let mapped = self.inner.path_map.translate(&update.path);
            let target_path = if update.is_upgrade_replacement
                && !update.is_series
                && update.update_type != MediaUpdateKind::Deleted
            {
                parent_media_folder(&mapped)
            } else {
                mapped
            };
            let entry = WireMediaUpdateEntry {
                path: target_path,
                update_type: update.update_type.as_wire_str().to_owned(),
            };
            if !entries.contains(&entry) {
                entries.push(entry);
            }
        }
        entries
    }

    /// `GET /System/Info` — verifies connectivity, token validity, server name,
    /// and server version.
    pub async fn system_info(&self) -> Result<MediaServerSystemInfo, CoreError> {
        let url = self.endpoint_url("System/Info", &[])?;
        let bytes = self
            .execute_checked(Method::GET, url, None, "system info")
            .await?;
        let wire: WireSystemInfo = serde_json::from_slice(&bytes).map_err(|_| {
            CoreError::unavailable(format!(
                "{}: unexpected JSON payload from /System/Info",
                self.inner.kind.display_name()
            ))
        })?;
        let version = wire.version.trim().to_owned();
        if version.is_empty() {
            return Err(CoreError::unavailable(format!(
                "{}: /System/Info did not report a server version",
                self.inner.kind.display_name()
            )));
        }
        let server_name = if wire.server_name.trim().is_empty() {
            self.inner.kind.display_name().to_owned()
        } else {
            wire.server_name.trim().to_owned()
        };
        Ok(MediaServerSystemInfo {
            server_name,
            version,
            product_name: wire.product_name.filter(|s| !s.trim().is_empty()),
            id: wire.id.filter(|s| !s.trim().is_empty()),
            operating_system: wire.operating_system.filter(|s| !s.trim().is_empty()),
        })
    }

    /// Sends targeted incremental file/folder notifications via
    /// `POST /Library/Media/Updated` without overwriting custom user metadata.
    ///
    /// Falls back to `POST /Library/Refresh` **only** if `/Library/Media/Updated`
    /// answers HTTP `404` (`ErrorClass::NotFound`).
    pub async fn notify_media_updated(
        &self,
        updates: &[MediaServerUpdate],
    ) -> Result<NotifyOutcome, CoreError> {
        let wire_updates = self.plan_wire_updates(updates);
        if wire_updates.is_empty() {
            return Ok(NotifyOutcome::NoOp);
        }
        let count = wire_updates.len();
        let payload = serde_json::to_vec(&WireMediaUpdatedRequest {
            updates: wire_updates,
        })
        .map_err(|_| {
            CoreError::permanent(format!(
                "{}: failed to serialize media update payload",
                self.inner.kind.display_name()
            ))
        })?;
        let url = self.endpoint_url("Library/Media/Updated", &[])?;
        match self
            .execute_checked(Method::POST, url, Some(payload), "media updated")
            .await
        {
            Ok(_) => Ok(NotifyOutcome::TargetedUpdated { count }),
            Err(err) if err.class() == &ErrorClass::NotFound => {
                tracing::info!(
                    server = self.inner.kind.display_name(),
                    "/Library/Media/Updated returned 404; falling back to /Library/Refresh"
                );
                self.refresh_library().await?;
                Ok(NotifyOutcome::FallbackLibraryRefresh)
            }
            Err(err) => Err(err),
        }
    }

    /// Non-destructive targeted item refresh (`POST /Items/{id}/Refresh` with
    /// `ReplaceAllMetadata=false` & `ReplaceAllImages=false`).
    pub async fn refresh_item(&self, item_id: &str) -> Result<(), CoreError> {
        let trimmed = item_id.trim();
        if trimmed.is_empty()
            || !trimmed
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            return Err(CoreError::invalid(format!(
                "{}: invalid item id for targeted refresh",
                self.inner.kind.display_name()
            )));
        }
        let path = format!("Items/{trimmed}/Refresh");
        let query = [
            ("Recursive", "true"),
            ("ImageRefreshMode", "Default"),
            ("MetadataRefreshMode", "Default"),
            ("ReplaceAllMetadata", "false"),
            ("ReplaceAllImages", "false"),
        ];
        let url = self.endpoint_url(&path, &query)?;
        self.execute_checked(Method::POST, url, None, "item refresh")
            .await
            .map(|_| ())
    }

    /// Triggers `POST /Library/Refresh` (used as the `404` fallback when an
    /// older server build lacks `/Library/Media/Updated`).
    pub async fn refresh_library(&self) -> Result<(), CoreError> {
        let url = self.endpoint_url("Library/Refresh", &[])?;
        self.execute_checked(Method::POST, url, None, "library refresh")
            .await
            .map(|_| ())
    }

    fn endpoint_url(&self, relative_path: &str, query: &[(&str, &str)]) -> Result<Url, CoreError> {
        let mut url = self.inner.base.join(relative_path).map_err(|_| {
            CoreError::invalid(format!(
                "{}: invalid endpoint path",
                self.inner.kind.display_name()
            ))
        })?;
        if !query.is_empty() {
            let mut pairs = url.query_pairs_mut();
            for (k, v) in query {
                pairs.append_pair(k, v);
            }
        }
        Ok(url)
    }

    async fn execute_checked(
        &self,
        method: Method,
        initial: Url,
        json_body: Option<Vec<u8>>,
        what: &str,
    ) -> Result<Vec<u8>, CoreError> {
        let label = self.inner.kind.display_name();
        tokio::time::timeout(
            FETCH_TIMEOUT,
            self.execute_inner(method, initial, json_body, what),
        )
        .await
        .map_err(|_| CoreError::transient(format!("{label}: {what} timed out")))?
    }

    async fn execute_inner(
        &self,
        initial_method: Method,
        initial: Url,
        initial_body: Option<Vec<u8>>,
        what: &str,
    ) -> Result<Vec<u8>, CoreError> {
        let mut current_url = initial.clone();
        let mut method = initial_method;
        let mut body = initial_body;
        let mut forward_credentials = true;
        let mut pinned = self.resolve_and_check(&current_url).await?;

        for hop in 0..=MAX_REDIRECTS {
            let response = self
                .send_pinned(
                    &method,
                    &current_url,
                    &pinned,
                    body.as_deref(),
                    forward_credentials,
                    what,
                )
                .await?;
            if !response.status().is_redirection() {
                return self.classify_and_read(response, what).await;
            }
            if hop == MAX_REDIRECTS {
                return Err(CoreError::invalid(format!(
                    "{}: redirect rejected: too many hops",
                    self.inner.kind.display_name()
                )));
            }
            let status = response.status();
            let next_target = extract_redirect_target(&current_url, &response, self.inner.kind)?;
            let plan = plan_redirect(&initial, next_target.as_str(), false)
                .map_err(|err| prefix_error(self.inner.kind, err))?;
            if !matches!(
                status,
                StatusCode::TEMPORARY_REDIRECT | StatusCode::PERMANENT_REDIRECT
            ) && method == Method::POST
            {
                method = Method::GET;
                body = None;
            }
            if !plan.forward_credentials {
                pinned = self.resolve_and_check(&plan.url).await?;
            }
            forward_credentials = plan.forward_credentials;
            current_url = plan.url;
        }
        Err(CoreError::invalid(format!(
            "{}: redirect rejected: too many hops",
            self.inner.kind.display_name()
        )))
    }

    async fn resolve_and_check(&self, url: &Url) -> Result<(String, Vec<SocketAddr>), CoreError> {
        let label = self.inner.kind.display_name();
        let host = url
            .host_str()
            .ok_or_else(|| CoreError::invalid(format!("{label}: target URL has no host")))?
            .to_owned();
        let default_port = if url.scheme() == "https" { 443 } else { 80 };
        let port = url.port_or_known_default().unwrap_or(default_port);
        let addrs = resolve(&host, port)
            .await
            .map_err(|err| prefix_error(self.inner.kind, err))?;
        let allowed_private = self.inner.allow_private_lan && same_origin(&self.inner.base, url);
        if !allowed_private {
            check_resolved(addrs.iter().map(SocketAddr::ip))
                .map_err(|err| prefix_error(self.inner.kind, err))?;
        }
        Ok((host, addrs))
    }

    async fn send_pinned(
        &self,
        method: &Method,
        url: &Url,
        (host, addrs): &(String, Vec<SocketAddr>),
        json_body: Option<&[u8]>,
        forward_credentials: bool,
        what: &str,
    ) -> Result<Response, CoreError> {
        let label = self.inner.kind.display_name();
        let client = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(CONNECT_TIMEOUT)
            .timeout(FETCH_TIMEOUT)
            .user_agent(USER_AGENT)
            .resolve_to_addrs(host, addrs)
            .build()
            .map_err(|_| CoreError::permanent(format!("{label}: cannot build HTTP client")))?;

        let mut req = client
            .request(method.clone(), url.clone())
            .header(reqwest::header::ACCEPT, "application/json");
        if forward_credentials {
            let token = self.inner.api_key.expose().trim();
            let (name, value) = match self.kind() {
                MediaServerKind::Jellyfin => (
                    reqwest::header::AUTHORIZATION.as_str(),
                    format!(r#"MediaBrowser Token="{token}""#),
                ),
                MediaServerKind::Emby => (EMBY_TOKEN_HEADER, token.to_owned()),
            };
            let mut header = reqwest::header::HeaderValue::from_str(&value)
                .map_err(|_| CoreError::invalid(format!("{label}: invalid API key")))?;
            header.set_sensitive(true);
            req = req.header(name, header);
        }
        req = match json_body {
            Some(payload) => req
                .header(reqwest::header::CONTENT_TYPE, "application/json")
                .body(payload.to_vec()),
            None if method == Method::POST => req.body(Vec::<u8>::new()),
            None => req,
        };
        req.send()
            .await
            .map_err(|err| transport_error(label, what, &err))
    }

    async fn classify_and_read(
        &self,
        response: Response,
        what: &str,
    ) -> Result<Vec<u8>, CoreError> {
        let label = self.inner.kind.display_name();
        let status = response.status();
        if !status.is_success() {
            return Err(classify_failure(label, status, response.headers(), what));
        }
        if response
            .content_length()
            .is_some_and(|len| len > MAX_RESPONSE_BYTES)
        {
            return Err(CoreError::invalid(format!(
                "{label}: {what} response body exceeds size limit"
            )));
        }
        let mut bytes = Vec::new();
        let mut response = response;
        while let Some(chunk) = response
            .chunk()
            .await
            .map_err(|_| CoreError::unavailable(format!("{label}: failed reading {what} body")))?
        {
            if bytes.len().saturating_add(chunk.len()) as u64 > MAX_RESPONSE_BYTES {
                return Err(CoreError::invalid(format!(
                    "{label}: {what} response body exceeds size limit"
                )));
            }
            bytes.extend_from_slice(&chunk);
        }
        Ok(bytes)
    }
}

fn validate_api_key(kind: MediaServerKind, api_key: &Secret) -> Result<(), CoreError> {
    let raw = api_key.expose();
    if raw.trim().is_empty() {
        return Err(CoreError::auth(format!(
            "{}: the API key must not be empty",
            kind.display_name()
        )));
    }
    if raw.chars().any(char::is_control)
        || (kind == MediaServerKind::Jellyfin && raw.contains(['"', '\\']))
    {
        return Err(CoreError::invalid(format!(
            "{}: the API key contains invalid characters",
            kind.display_name()
        )));
    }
    Ok(())
}

fn normalize_base_url(kind: MediaServerKind, raw: &str) -> Result<Url, CoreError> {
    let label = kind.display_name();
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(CoreError::invalid(format!(
            "{label}: the server URL must not be empty"
        )));
    }
    let mut url = Url::parse(trimmed)
        .map_err(|_| CoreError::invalid(format!("{label}: the server URL is not valid")))?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err(CoreError::invalid(format!(
            "{label}: the server URL must use http or https"
        )));
    }
    if url.host_str().is_none_or(str::is_empty) {
        return Err(CoreError::invalid(format!(
            "{label}: the server URL is missing a host"
        )));
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err(CoreError::invalid(format!(
            "{label}: the server URL must not embed credentials"
        )));
    }
    if url.query().is_some() || url.fragment().is_some() {
        return Err(CoreError::invalid(format!(
            "{label}: the server URL must not contain a query or fragment"
        )));
    }
    if !url.path().ends_with('/') {
        let normalized = format!("{}/", url.path().trim_end_matches('/'));
        url.set_path(&normalized);
    }
    Ok(url)
}

fn extract_redirect_target(
    current: &Url,
    response: &Response,
    kind: MediaServerKind,
) -> Result<Url, CoreError> {
    let label = kind.display_name();
    let location = response
        .headers()
        .get(reqwest::header::LOCATION)
        .and_then(|v| v.to_str().ok())
        .ok_or_else(|| CoreError::invalid(format!("{label}: redirect missing Location header")))?;
    current
        .join(location)
        .map_err(|_| CoreError::invalid(format!("{label}: redirect Location is not a valid URL")))
}

fn classify_failure(
    label: &str,
    status: StatusCode,
    headers: &reqwest::header::HeaderMap,
    what: &str,
) -> CoreError {
    let code = status.as_u16();
    match status {
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => {
            CoreError::auth(format!("{label}: API token rejected (HTTP {code})"))
        }
        StatusCode::NOT_FOUND => {
            CoreError::not_found(format!("{label}: {what} endpoint not found (HTTP 404)"))
        }
        StatusCode::TOO_MANY_REQUESTS => {
            let delay = headers
                .get(reqwest::header::RETRY_AFTER)
                .and_then(|v| v.to_str().ok())
                .and_then(|s| s.trim().parse::<u64>().ok())
                .map_or(DEFAULT_RATE_LIMIT_DELAY, Duration::from_secs);
            CoreError::rate_limited(delay, format!("{label}: rate limited on {what} (HTTP 429)"))
        }
        s if s.is_server_error() => {
            CoreError::transient(format!("{label}: server error on {what} (HTTP {code})"))
        }
        _ => CoreError::unavailable(format!("{label}: {what} answered HTTP {code}")),
    }
}

fn prefix_error(kind: MediaServerKind, err: CoreError) -> CoreError {
    CoreError::new(
        err.class().clone(),
        format!("{}: {}", kind.display_name(), err.message()),
    )
}
