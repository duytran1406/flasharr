//! A local stand-in for both Fshare hosts, answering with the reconstructed
//! fixtures. Tests switch its behaviour and read what each request carried.

// Test code: the workspace lints allow these only inside #[test] functions,
// but a fake server needs them in its helpers too.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::{
    collections::HashMap,
    net::SocketAddr,
    sync::{Arc, Mutex},
};

use axum::{
    extract::{Query, State},
    http::{header, HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
    Form, Json, Router,
};
use serde_json::{json, Value};
use tokio::net::TcpListener;

const LOGIN_OK: &str = include_str!("../fixtures/fshare/api_login_ok.json");
const LOGIN_REFUSED: &str = include_str!("../fixtures/fshare/api_login_refused.json");
const USER_VIP: &str = include_str!("../fixtures/fshare/user_get_vip.json");
const DOWNLOAD_OK: &str = include_str!("../fixtures/fshare/session_download_ok.json");
const FILE_OK: &str = include_str!("../fixtures/fshare/file_info_ok.json");
const FILE_MISSING: &str = include_str!("../fixtures/fshare/file_info_missing.json");
const WEB_LOGIN_PAGE: &str = include_str!("../fixtures/fshare/web_login_page.html");
const WEB_LOGIN_REFUSED: &str = include_str!("../fixtures/fshare/web_login_refused.html");
const WEB_PROFILE: &str = include_str!("../fixtures/fshare/web_profile.html");
const WEB_FILE_PAGE: &str = include_str!("../fixtures/fshare/web_file_page.html");
const WEB_DOWNLOAD_JSON: &str = include_str!("../fixtures/fshare/web_download.json");
const WEB_DOWNLOAD_HTML: &str = include_str!("../fixtures/fshare/web_download.html");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApiLogin {
    Ok,
    /// Returns HTTP 400 with a valid login body (code 200). Fshare does this
    /// in production; the legacy code ignored the status and parsed the body.
    OkWithBadStatus,
    Refuse,
    /// Returns an nginx HTML 405 page (shadow-ban / WAF block).
    WafHtml405,
    RedirectSameOrigin,
    /// Redirect to another origin (the URL is set in [`Behaviour::other_origin`]).
    RedirectOtherOrigin,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Download {
    Ok,
    Forbidden,
    NoLocation,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WebDownload {
    Json,
    Html,
    Redirect,
}

#[derive(Debug, Clone)]
pub struct Behaviour {
    pub api_login: ApiLogin,
    pub user_get: StatusCode,
    pub download: Download,
    pub file_missing: bool,
    pub web_login_ok: bool,
    pub profile: StatusCode,
    pub web_download: WebDownload,
    pub other_origin: String,
}

impl Default for Behaviour {
    fn default() -> Self {
        Self {
            api_login: ApiLogin::Ok,
            user_get: StatusCode::OK,
            download: Download::Ok,
            file_missing: false,
            web_login_ok: true,
            profile: StatusCode::OK,
            web_download: WebDownload::Json,
            other_origin: String::new(),
        }
    }
}

/// One request as the fake saw it.
#[derive(Debug, Clone)]
pub struct Seen {
    pub path: String,
    pub cookie: Option<String>,
    pub login_email: Option<String>,
    pub app_key: Option<String>,
}

#[derive(Clone, Default)]
pub struct Fake {
    pub behaviour: Arc<Mutex<Behaviour>>,
    pub seen: Arc<Mutex<Vec<Seen>>>,
}

impl Fake {
    pub fn set(&self, change: impl FnOnce(&mut Behaviour)) {
        change(&mut self.behaviour.lock().unwrap());
    }

    pub fn seen(&self) -> Vec<Seen> {
        self.seen.lock().unwrap().clone()
    }

    pub fn count(&self, path: &str) -> usize {
        self.seen().iter().filter(|seen| seen.path == path).count()
    }

    fn behaviour(&self) -> Behaviour {
        self.behaviour.lock().unwrap().clone()
    }

    fn record(&self, path: &str, headers: &HeaderMap, login: Option<&Value>) {
        let cookie = headers
            .get(header::COOKIE)
            .and_then(|v| v.to_str().ok())
            .map(str::to_owned);
        let field = |name: &str| {
            login
                .and_then(|body| body[name].as_str())
                .map(str::to_owned)
        };
        self.seen.lock().unwrap().push(Seen {
            path: path.to_owned(),
            cookie,
            login_email: field("user_email"),
            app_key: field("app_key"),
        });
    }
}

/// The session id the fake hands out to an email.
pub fn session_for(email: &str) -> String {
    format!("SID-{}", email.split('@').next().unwrap_or(email))
}

/// Starts the fake on an ephemeral port; returns its base URL and handle.
pub async fn start() -> (String, Fake) {
    let fake = Fake::default();
    let app = Router::new()
        .route("/api/user/login", post(api_login))
        .route("/api/user/login-again", post(api_login_again))
        .route("/api/user/get", get(user_get))
        .route("/api/session/download", post(download))
        .route("/api/v3/files/folder", get(file_info))
        .route("/site/login", get(web_login_page).post(web_login))
        .route("/account/profile", get(profile))
        .route("/file/:code", get(file_page))
        .route("/download/get", post(web_download))
        .with_state(fake.clone());
    let listener = TcpListener::bind(SocketAddr::from(([127, 0, 0, 1], 0)))
        .await
        .unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (format!("http://{address}"), fake)
}

fn json_text(text: &str) -> Response {
    (
        [(header::CONTENT_TYPE, "application/json")],
        text.to_owned(),
    )
        .into_response()
}

fn html(text: &str) -> Response {
    ([(header::CONTENT_TYPE, "text/html")], text.to_owned()).into_response()
}

fn login_ok_for(email: &str) -> Response {
    let mut body: Value = serde_json::from_str(LOGIN_OK).unwrap();
    body["session_id"] = json!(session_for(email));
    body["token"] = json!(format!("TOKEN-{}", session_for(email)));
    Json(body).into_response()
}

async fn api_login(
    State(fake): State<Fake>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    fake.record("/api/user/login", &headers, Some(&body));
    let email = body["user_email"].as_str().unwrap_or_default().to_owned();
    match fake.behaviour().api_login {
        ApiLogin::Ok => login_ok_for(&email),
        ApiLogin::OkWithBadStatus => {
            let session = session_for(&email);
            let token = format!("TOKEN-{session}");
            let body = LOGIN_OK
                .replace("SESSION-PLACEHOLDER", &session)
                .replace("TOKEN-PLACEHOLDER", &token);
            (
                StatusCode::BAD_REQUEST,
                [(header::CONTENT_TYPE, "application/json")],
                body,
            )
                .into_response()
        }
        ApiLogin::Refuse => json_text(LOGIN_REFUSED),
        ApiLogin::WafHtml405 => (
            StatusCode::METHOD_NOT_ALLOWED,
            [(header::CONTENT_TYPE, "text/html")],
            "<html><head><title>405 Not Allowed</title></head><body>nginx</body></html>".to_owned(),
        )
            .into_response(),
        ApiLogin::RedirectSameOrigin => (
            StatusCode::TEMPORARY_REDIRECT,
            [(header::LOCATION, "/api/user/login-again")],
        )
            .into_response(),
        ApiLogin::RedirectOtherOrigin => {
            let target = format!("{}/api/user/login", fake.behaviour().other_origin);
            (StatusCode::TEMPORARY_REDIRECT, [(header::LOCATION, target)]).into_response()
        }
    }
}

async fn api_login_again(
    State(fake): State<Fake>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    fake.record("/api/user/login-again", &headers, Some(&body));
    login_ok_for(body["user_email"].as_str().unwrap_or_default())
}

async fn user_get(State(fake): State<Fake>, headers: HeaderMap) -> Response {
    fake.record("/api/user/get", &headers, None);
    match fake.behaviour().user_get {
        StatusCode::OK => json_text(USER_VIP),
        status => status.into_response(),
    }
}

async fn download(State(fake): State<Fake>, headers: HeaderMap) -> Response {
    fake.record("/api/session/download", &headers, None);
    match fake.behaviour().download {
        Download::Ok => json_text(DOWNLOAD_OK),
        Download::Forbidden => StatusCode::FORBIDDEN.into_response(),
        Download::NoLocation => json_text(r#"{"code":201}"#),
    }
}

async fn file_info(
    State(fake): State<Fake>,
    headers: HeaderMap,
    Query(_q): Query<HashMap<String, String>>,
) -> Response {
    fake.record("/api/v3/files/folder", &headers, None);
    if fake.behaviour().file_missing {
        json_text(FILE_MISSING)
    } else {
        json_text(FILE_OK)
    }
}

async fn web_login_page(State(fake): State<Fake>, headers: HeaderMap) -> Response {
    fake.record("GET /site/login", &headers, None);
    (
        [(header::SET_COOKIE, "fshare-app=PRE-LOGIN; Path=/")],
        html(WEB_LOGIN_PAGE),
    )
        .into_response()
}

async fn web_login(
    State(fake): State<Fake>,
    headers: HeaderMap,
    Form(form): Form<HashMap<String, String>>,
) -> Response {
    let email = form.get("LoginForm[email]").cloned().unwrap_or_default();
    fake.record(
        "POST /site/login",
        &headers,
        Some(&json!({ "user_email": email })),
    );
    if !fake.behaviour().web_login_ok {
        return html(WEB_LOGIN_REFUSED);
    }
    let cookie = format!("fshare-app=WEB-{}; Path=/; HttpOnly", session_for(&email));
    (
        StatusCode::FOUND,
        [
            (header::LOCATION, "/".to_owned()),
            (header::SET_COOKIE, cookie),
        ],
    )
        .into_response()
}

async fn profile(State(fake): State<Fake>, headers: HeaderMap) -> Response {
    fake.record("/account/profile", &headers, None);
    match fake.behaviour().profile {
        StatusCode::OK => html(WEB_PROFILE),
        StatusCode::FOUND => {
            (StatusCode::FOUND, [(header::LOCATION, "/site/login")]).into_response()
        }
        status => status.into_response(),
    }
}

async fn file_page(State(fake): State<Fake>, headers: HeaderMap) -> Response {
    fake.record("/file", &headers, None);
    html(WEB_FILE_PAGE)
}

async fn web_download(State(fake): State<Fake>, headers: HeaderMap) -> Response {
    fake.record("/download/get", &headers, None);
    match fake.behaviour().web_download {
        WebDownload::Json => json_text(WEB_DOWNLOAD_JSON),
        WebDownload::Html => html(WEB_DOWNLOAD_HTML),
        WebDownload::Redirect => (
            StatusCode::FOUND,
            [(
                header::LOCATION,
                "https://download003.fshare.vn/dl/PLACEHOLDER/Example.mkv",
            )],
        )
            .into_response(),
    }
}
