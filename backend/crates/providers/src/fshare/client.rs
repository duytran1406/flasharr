//! One method per Fshare endpoint (`specs/fshare.md` section 4, rows X4-X6 and
//! X10; the web site's rows X7-X9 are in [`super::web`]).
//!
//! `download.fsharegroup.site` (rows X1-X3) is not called: the legacy code calls
//! it "currently down" and only fell back to it (open question 1 of the spec).

use std::time::Duration;

use flasharr_core::{domain::CoreError, ports::Secret};
use reqwest::{header, Client, RequestBuilder, Response, StatusCode, Url};
use serde_json::json;

use super::{
    errors::{self, PROVIDER},
    models::{as_u64, is_ok_code, DownloadResponse, FileInfoResponse, LoginResponse, UserResponse},
};
use crate::common::http::{build_client, same_origin, transport_error, HttpProfile, RedirectRule};

/// Base URLs of the two Fshare hosts. Tests point both at a local server.
#[derive(Debug, Clone)]
pub struct Endpoints {
    pub api: Url,
    pub web: Url,
}

impl Endpoints {
    /// `https://api.fshare.vn` and `https://www.fshare.vn`.
    pub fn fshare() -> Result<Self, CoreError> {
        let parse = |text: &str| {
            Url::parse(text).map_err(|_| CoreError::permanent("invalid built-in Fshare URL"))
        };
        Ok(Self {
            api: parse("https://api.fshare.vn")?,
            web: parse("https://www.fshare.vn")?,
        })
    }
}

/// Request timeouts (legacy values, `specs/fshare.md` section 4).
#[derive(Debug, Clone, Copy)]
pub struct Timeouts {
    pub api: Duration,
    pub user: Duration,
    pub web: Duration,
    pub web_download: Duration,
    pub connect: Duration,
}

/// Wait used when Fshare's login endpoint returns a WAF / shadow-ban HTML page
/// (e.g. nginx `405 Not Allowed`, `400 Bad Request`, or `403 Forbidden`).
pub const WAF_LOGIN_COOLDOWN: Duration = Duration::from_secs(10 * 60);

/// API calls: 15 s.
pub const API_TIMEOUT: Duration = Duration::from_secs(15);
/// The account call: 5 s.
pub const USER_TIMEOUT: Duration = Duration::from_secs(5);
/// Web pages: 15 s.
pub const WEB_TIMEOUT: Duration = Duration::from_secs(15);
/// The web download form: 30 s.
pub const WEB_DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(30);
/// Connecting: 10 s.
pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

impl Default for Timeouts {
    fn default() -> Self {
        Self {
            api: API_TIMEOUT,
            user: USER_TIMEOUT,
            web: WEB_TIMEOUT,
            web_download: WEB_DOWNLOAD_TIMEOUT,
            connect: CONNECT_TIMEOUT,
        }
    }
}

/// User agent of the API client (legacy value; the API expects a mobile client).
const API_USER_AGENT: &str = "okhttp/3.6.0";
/// User agent of the web client.
pub(super) const WEB_USER_AGENT: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0.0.0 Safari/537.36";

/// A logged-in API session. Both values are secrets.
#[derive(Debug, Clone)]
pub struct ApiSession {
    pub session_id: Secret,
    pub token: Secret,
}

/// Account details from the account call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountInfo {
    pub account_type: String,
    pub premium: bool,
    /// VIP expiry, seconds since the Unix epoch.
    pub vip_until: Option<u64>,
    /// As reported by Fshare; the unit is not documented in the legacy code.
    pub traffic_used: Option<u64>,
}

/// Name and size of a file, from the public file call.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FileInfo {
    pub name: Option<String>,
    pub size: Option<u64>,
}

/// The Fshare HTTP client of one plugin instance.
pub struct FshareClient {
    pub(super) endpoints: Endpoints,
    pub(super) timeouts: Timeouts,
    pub(super) api: Client,
    pub(super) web: Client,
    app_key: Secret,
}

impl FshareClient {
    /// Builds both HTTP clients. No network I/O.
    pub fn new(
        endpoints: Endpoints,
        timeouts: Timeouts,
        app_key: Secret,
    ) -> Result<Self, CoreError> {
        let profile = |name, timeout, user_agent| HttpProfile {
            name,
            timeout,
            connect_timeout: timeouts.connect,
            user_agent,
            redirects: RedirectRule::Never,
        };
        let api = build_client(&profile("fshare-api", timeouts.api, API_USER_AGENT))?;
        let web = build_client(&profile(
            "fshare-web",
            timeouts.web_download,
            WEB_USER_AGENT,
        ))?;
        Ok(Self {
            endpoints,
            timeouts,
            api,
            web,
            app_key,
        })
    }

    /// `POST /api/user/login` with the app key (X4).
    pub async fn api_login(&self, email: &str, password: &Secret) -> Result<ApiSession, CoreError> {
        let url = self.api_url("/api/user/login")?;
        let body = json!({
            "app_key": self.app_key.expose(),
            "user_email": email,
            "password": password.expose(),
        });
        let response = self
            .post_following_same_origin(&url, "login", |client, target| {
                client.post(target).json(&body)
            })
            .await?;
        // Fshare's login endpoint returns HTTP 400 even on a successful login
        // (the body carries `code: 200` with valid credentials). The legacy
        // code ignored the HTTP status and checked only the JSON `code` field;
        // rejecting on status alone broke every API login and forced the web
        // fallback, which cannot read account details.
        let status = response.status();
        if status == StatusCode::TOO_MANY_REQUESTS {
            return Err(errors::from_status("login", &response));
        }
        let content_type = response
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .unwrap_or("<none>")
            .to_owned();
        let bytes = response
            .bytes()
            .await
            .map_err(|error| transport_error(PROVIDER, "login", &error))?;
        let data: LoginResponse = serde_json::from_slice(&bytes).map_err(|error| {
            // A body that fails to parse cannot carry a valid session, so a
            // short preview leaks nothing; truncated either way.
            let preview = String::from_utf8_lossy(&bytes[..bytes.len().min(160)]);
            tracing::warn!(
                %status,
                content_type = %content_type,
                body_bytes = bytes.len(),
                body_preview = %preview,
                parse = %error,
                "Fshare login answered a body that is not the expected JSON"
            );
            if !content_type.to_ascii_lowercase().contains("json")
                && matches!(
                    status,
                    StatusCode::METHOD_NOT_ALLOWED | StatusCode::BAD_REQUEST | StatusCode::FORBIDDEN
                )
            {
                return CoreError::rate_limited(
                    WAF_LOGIN_COOLDOWN,
                    format!(
                        "{PROVIDER}: login blocked by server/WAF (HTTP {} HTML); cooling down",
                        status.as_u16()
                    ),
                );
            }
            errors::unexpected("login")
        })?;
        if !is_ok_code(&data.code) {
            return Err(errors::login_refused(data.msg.as_deref()));
        }
        match (data.session_id, data.token) {
            (Some(session_id), Some(token)) if !session_id.is_empty() && !token.is_empty() => {
                Ok(ApiSession {
                    session_id: Secret::new(session_id),
                    token: Secret::new(token),
                })
            }
            (session_id, token) => {
                // Names only, never values: the fields that did arrive.
                tracing::warn!(
                    has_session_id = session_id.is_some(),
                    has_token = token.is_some(),
                    "Fshare login body carried no usable session"
                );
                Err(errors::unexpected("login"))
            }
        }
    }

    /// `GET /api/user/get` (X5). `Auth` when the session is no longer valid.
    pub async fn account(&self, session: &ApiSession) -> Result<AccountInfo, CoreError> {
        let url = self.api_url("/api/user/get")?;
        let response = self
            .api
            .get(url)
            .header(header::COOKIE, session_cookie(session))
            .timeout(self.timeouts.user)
            .send()
            .await
            .map_err(|error| transport_error(PROVIDER, "account check", &error))?;
        if response.status() != StatusCode::OK {
            return Err(errors::from_status("account check", &response));
        }
        let data: UserResponse = read_json(response, "account check").await?;
        Ok(account_info(&data))
    }

    /// `POST /api/session/download` (X6): the direct link of a file page.
    pub async fn download_link(
        &self,
        session: &ApiSession,
        page: &Url,
    ) -> Result<String, CoreError> {
        let url = self.api_url("/api/session/download")?;
        let body = json!({ "token": session.token.expose(), "url": page.as_str() });
        let cookie = session_cookie(session);
        let response = self
            .post_following_same_origin(&url, "download link", |client, target| {
                client
                    .post(target)
                    .header(header::COOKIE, cookie.clone())
                    .json(&body)
            })
            .await?;
        if !response.status().is_success() {
            return Err(errors::from_status("download link", &response));
        }
        let data: DownloadResponse = read_json(response, "download link").await?;
        match data.location.filter(|location| !location.trim().is_empty()) {
            Some(location) => Ok(location),
            None => Err(errors::unexpected("download link")),
        }
    }

    /// `GET /api/v3/files/folder?linkcode=<code>` on the web host (X10). Public.
    pub async fn file_info(&self, code: &str) -> Result<FileInfo, CoreError> {
        let mut url = self.web_url("/api/v3/files/folder")?;
        url.query_pairs_mut().append_pair("linkcode", code);
        let response = self
            .web
            .get(url)
            .header(header::ACCEPT, "application/json, text/plain, */*")
            .timeout(self.timeouts.web)
            .send()
            .await
            .map_err(|error| transport_error(PROVIDER, "file information", &error))?;
        if response.status() == StatusCode::NOT_FOUND {
            return Err(errors::file_gone());
        }
        if !response.status().is_success() {
            return Err(errors::from_status("file information", &response));
        }
        let data: FileInfoResponse = read_json(response, "file information").await?;
        if as_u64(&data.status) == Some(404) {
            return Err(errors::file_gone());
        }
        let current = data
            .current
            .ok_or_else(|| errors::unexpected("file information"))?;
        Ok(FileInfo {
            name: current.name.filter(|name| !name.trim().is_empty()),
            size: as_u64(&current.size),
        })
    }

    /// Sends a POST and, on 301, 302 or 307, repeats it once at the `Location`
    /// if that is on the same origin as the API. A redirect elsewhere is not
    /// followed: the request carries credentials (B-SEC-11).
    async fn post_following_same_origin(
        &self,
        url: &Url,
        action: &str,
        build: impl Fn(&Client, Url) -> RequestBuilder,
    ) -> Result<Response, CoreError> {
        let send = |target: Url| async {
            build(&self.api, target)
                .send()
                .await
                .map_err(|error| transport_error(PROVIDER, action, &error))
        };
        let response = send(url.clone()).await?;
        if !matches!(
            response.status(),
            StatusCode::MOVED_PERMANENTLY | StatusCode::FOUND | StatusCode::TEMPORARY_REDIRECT
        ) {
            return Ok(response);
        }
        let target = response
            .headers()
            .get(header::LOCATION)
            .and_then(|value| value.to_str().ok())
            .and_then(|location| url.join(location).ok());
        match target {
            Some(target) if same_origin(url, &target) => send(target).await,
            Some(_) => Err(CoreError::unavailable(format!(
                "{PROVIDER}: {action} was redirected to another host; not followed"
            ))),
            None => Ok(response),
        }
    }

    pub(super) fn api_url(&self, path: &str) -> Result<Url, CoreError> {
        self.endpoints
            .api
            .join(path)
            .map_err(|_| CoreError::permanent("invalid Fshare API URL"))
    }

    pub(super) fn web_url(&self, path: &str) -> Result<Url, CoreError> {
        self.endpoints
            .web
            .join(path)
            .map_err(|_| CoreError::permanent("invalid Fshare web URL"))
    }
}

fn session_cookie(session: &ApiSession) -> String {
    format!("session_id={}", session.session_id.expose())
}

pub(super) async fn read_json<T: serde::de::DeserializeOwned>(
    response: Response,
    action: &str,
) -> Result<T, CoreError> {
    let bytes = response
        .bytes()
        .await
        .map_err(|error| transport_error(PROVIDER, action, &error))?;
    serde_json::from_slice(&bytes).map_err(|_| errors::unexpected(action))
}

/// Rank rules of the legacy account call, unified (spec rule 19): VIP when the
/// account type mentions `vip` or `premium`, or the level is `3`.
fn account_info(data: &UserResponse) -> AccountInfo {
    let account_type = data
        .account_type
        .clone()
        .unwrap_or_else(|| "Free".to_owned());
    let lower = account_type.to_lowercase();
    let premium =
        lower.contains("vip") || lower.contains("premium") || as_u64(&data.level) == Some(3);
    AccountInfo {
        account_type,
        premium,
        vip_until: as_u64(&data.expire_vip).filter(|seconds| *seconds > 0),
        traffic_used: as_u64(&data.traffic_used),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn vip_is_recognised_by_type_or_level() {
        let by_type: UserResponse =
            serde_json::from_value(json!({"account_type": "Vip", "expire_vip": "1893456000"}))
                .unwrap();
        let by_level: UserResponse =
            serde_json::from_value(json!({"account_type": "Member", "level": "3"})).unwrap();
        let free: UserResponse =
            serde_json::from_value(json!({"account_type": "Free", "level": 1})).unwrap();
        assert!(account_info(&by_type).premium);
        assert_eq!(account_info(&by_type).vip_until, Some(1_893_456_000));
        assert!(account_info(&by_level).premium);
        assert!(!account_info(&free).premium);
    }
}
