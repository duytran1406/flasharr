//! HTTP tests of the auth and setup routes, against the real router with the auth
//! service over in-memory fakes. Covers B-SEC-02, B-SEC-08 and B-SEC-09.

use std::{net::SocketAddr, sync::Arc};

use axum::{
    body::{to_bytes, Body},
    extract::ConnectInfo,
    http::{header, Method, Request, StatusCode},
    middleware,
    routing::get,
    Router,
};
use flasharr_core::{
    app::auth::{AuthPorts, AuthService, SessionPolicy, MAX_FAILURES},
    domain::Timestamp,
    testing::{FakeClock, InMemorySecretStore, InMemorySessionRepo, InMemoryUserRepo},
};
use serde_json::{json, Value};
use tower::ServiceExt;

use crate::http::{
    api_router,
    auth_adapters::{require_api_key, AuthSessions},
    client::ClientOptions,
    state::AppState,
};

const PASSWORD: &str = "a long enough password";

fn state() -> AppState {
    let ports = AuthPorts {
        users: Arc::new(InMemoryUserRepo::new()),
        sessions: Arc::new(InMemorySessionRepo::new()),
        secrets: Arc::new(InMemorySecretStore::new()),
        clock: Arc::new(FakeClock::new(Timestamp(1_000_000))),
    };
    let auth = Arc::new(AuthService::new(ports, SessionPolicy::default()));
    let sessions = Arc::new(AuthSessions(Arc::clone(&auth)));
    AppState::new(sessions, vec!["auth".into()]).with_auth(auth, ClientOptions::default())
}

struct Reply {
    status: StatusCode,
    cookie: Option<String>,
    retry_after: Option<String>,
    json: Value,
}

impl Reply {
    /// The session token from `Set-Cookie`, as a `Cookie` header value.
    fn session(&self) -> String {
        let cookie = self.cookie.as_deref().unwrap();
        cookie.split(';').next().unwrap().to_owned()
    }
}

struct Call<'a> {
    method: Method,
    path: &'a str,
    body: Option<Value>,
    cookie: Option<&'a str>,
    peer: &'a str,
    forwarded_for: Option<&'a str>,
}

fn call<'a>(method: Method, path: &'a str) -> Call<'a> {
    Call {
        method,
        path,
        body: None,
        cookie: None,
        peer: "192.168.1.20:40000",
        forwarded_for: None,
    }
}

impl Call<'_> {
    async fn send(self, router: &Router) -> Reply {
        let mut request = Request::builder().method(self.method).uri(self.path);
        if let Some(cookie) = self.cookie {
            request = request.header(header::COOKIE, cookie);
        }
        if let Some(forwarded) = self.forwarded_for {
            request = request.header("x-forwarded-for", forwarded);
        }
        let body = self
            .body
            .map_or_else(Body::empty, |body| Body::from(body.to_string()));
        let mut request = request
            .header(header::CONTENT_TYPE, "application/json")
            .body(body)
            .unwrap();
        let peer: SocketAddr = self.peer.parse().unwrap();
        request.extensions_mut().insert(ConnectInfo(peer));
        let response = router.clone().oneshot(request).await.unwrap();
        let header_text = |name| {
            response
                .headers()
                .get(name)
                .map(|value: &header::HeaderValue| value.to_str().unwrap().to_owned())
        };
        let cookie = header_text(header::SET_COOKIE);
        let retry_after = header_text(header::RETRY_AFTER);
        let status = response.status();
        let bytes = to_bytes(response.into_body(), 1024 * 1024).await.unwrap();
        let json = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        Reply {
            status,
            cookie,
            retry_after,
            json,
        }
    }
}

fn credentials(username: &str, password: &str) -> Option<Value> {
    Some(json!({ "username": username, "password": password }))
}

async fn set_up(router: &Router) -> Reply {
    let mut setup = call(Method::POST, "/api/setup");
    setup.body = credentials("admin", PASSWORD);
    setup.send(router).await
}

#[tokio::test]
async fn setup_creates_the_admin_once_then_answers_404_to_everything() {
    let router = api_router(state());
    let status = call(Method::GET, "/api/setup/status").send(&router).await;
    assert_eq!(status.json["setup_needed"], true);

    let reply = set_up(&router).await;
    assert_eq!(reply.status, StatusCode::OK);
    assert!(reply.json["api_key"]
        .as_str()
        .unwrap()
        .starts_with("flasharr_"));
    assert_eq!(reply.json["user"]["username"], "admin");
    let cookie = reply.cookie.clone().unwrap();
    for attribute in ["HttpOnly", "SameSite=Lax", "Path=/", "Max-Age=1209600"] {
        assert!(cookie.contains(attribute), "{cookie}");
    }
    assert!(!cookie.contains("Secure"));

    let status = call(Method::GET, "/api/setup/status").send(&router).await;
    assert_eq!(status.json["setup_needed"], false);
    assert_eq!(set_up(&router).await.status, StatusCode::NOT_FOUND);
    let mut garbage = call(Method::POST, "/api/setup");
    garbage.body = Some(json!("not an object"));
    let reply = garbage.send(&router).await;
    assert_eq!(reply.status, StatusCode::NOT_FOUND);
    assert_eq!(reply.json["error"]["code"], "not_found");
}

#[tokio::test]
async fn login_me_logout_round_trip() {
    let router = api_router(state());
    set_up(&router).await;

    let mut wrong = call(Method::POST, "/api/auth/login");
    wrong.body = credentials("admin", "not the password");
    let reply = wrong.send(&router).await;
    assert_eq!(reply.status, StatusCode::UNAUTHORIZED);
    assert_eq!(
        reply.json["error"]["code"], "auth_failed",
        "never session_required"
    );
    assert!(reply.cookie.is_none());

    let mut right = call(Method::POST, "/api/auth/login");
    right.body = credentials("admin", PASSWORD);
    let session = right.send(&router).await.session();

    let mut me = call(Method::GET, "/api/auth/me");
    me.cookie = Some(&session);
    let reply = me.send(&router).await;
    assert_eq!(reply.status, StatusCode::OK);
    assert_eq!(reply.json["user"]["username"], "admin");

    let mut logout = call(Method::POST, "/api/auth/logout");
    logout.cookie = Some(&session);
    let reply = logout.send(&router).await;
    assert_eq!(reply.status, StatusCode::NO_CONTENT);
    assert!(reply.cookie.unwrap().contains("Max-Age=0"));

    let mut me = call(Method::GET, "/api/auth/me");
    me.cookie = Some(&session);
    let reply = me.send(&router).await;
    assert_eq!(reply.status, StatusCode::UNAUTHORIZED);
    assert_eq!(reply.json["error"]["code"], "session_required");
}

#[tokio::test]
async fn eight_failures_throttle_that_address_only_and_spoofed_headers_do_not_help() {
    let router = api_router(state());
    set_up(&router).await;
    for n in 0..MAX_FAILURES {
        let spoof = format!("203.0.113.{n}");
        let mut attempt = call(Method::POST, "/api/auth/login");
        attempt.body = credentials("admin", "not the password");
        attempt.forwarded_for = Some(&spoof);
        assert_eq!(attempt.send(&router).await.status, StatusCode::UNAUTHORIZED);
    }
    let mut right = call(Method::POST, "/api/auth/login");
    right.body = credentials("admin", PASSWORD);
    right.forwarded_for = Some("198.51.100.7");
    let reply = right.send(&router).await;
    assert_eq!(reply.status, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(reply.json["error"]["code"], "rate_limited");
    assert!(reply.retry_after.is_some());

    let mut other = call(Method::POST, "/api/auth/login");
    other.body = credentials("admin", PASSWORD);
    other.peer = "192.168.1.21:40000";
    assert_eq!(other.send(&router).await.status, StatusCode::OK);
}

#[tokio::test]
async fn the_api_key_is_never_returned_by_a_read() {
    let router = api_router(state());
    let setup = set_up(&router).await;
    let session = setup.session();
    let first_key = setup.json["api_key"].as_str().unwrap().to_owned();

    let mut status = call(Method::GET, "/api/auth/api-key");
    status.cookie = Some(&session);
    let reply = status.send(&router).await;
    assert_eq!(reply.json, json!({ "is_set": true }));

    let reply = call(Method::POST, "/api/auth/api-key/rotate")
        .send(&router)
        .await;
    assert_eq!(
        reply.status,
        StatusCode::UNAUTHORIZED,
        "rotation needs a session"
    );
    let mut rotate = call(Method::POST, "/api/auth/api-key/rotate");
    rotate.cookie = Some(&session);
    let reply = rotate.send(&router).await;
    let second_key = reply.json["api_key"].as_str().unwrap();
    assert!(second_key.starts_with("flasharr_"));
    assert_ne!(second_key, first_key);
}

#[tokio::test]
async fn changing_the_password_replaces_the_session_and_ends_the_others() {
    let router = api_router(state());
    let old = set_up(&router).await.session();

    let mut wrong = call(Method::PUT, "/api/auth/password");
    wrong.cookie = Some(&old);
    wrong.body = Some(
        json!({ "current_password": "nope nope nope", "new_password": "a brand new password" }),
    );
    assert_eq!(
        wrong.send(&router).await.json["error"]["code"],
        "auth_failed"
    );

    let mut change = call(Method::PUT, "/api/auth/password");
    change.cookie = Some(&old);
    change.body =
        Some(json!({ "current_password": PASSWORD, "new_password": "a brand new password" }));
    let reply = change.send(&router).await;
    assert_eq!(reply.status, StatusCode::NO_CONTENT);
    let fresh = reply.session();

    let mut me_old = call(Method::GET, "/api/auth/me");
    me_old.cookie = Some(&old);
    assert_eq!(me_old.send(&router).await.status, StatusCode::UNAUTHORIZED);
    let mut me_new = call(Method::GET, "/api/auth/me");
    me_new.cookie = Some(&fresh);
    assert_eq!(me_new.send(&router).await.status, StatusCode::OK);
}

#[tokio::test]
async fn the_api_key_middleware_accepts_the_key_and_nothing_else() {
    let state = state();
    let key = {
        let router = api_router(state.clone());
        set_up(&router).await.json["api_key"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    let session = {
        let router = api_router(state.clone());
        let mut login = call(Method::POST, "/api/auth/login");
        login.body = credentials("admin", PASSWORD);
        login.send(&router).await.session()
    };
    let emulation = Router::new()
        .route("/emulated", get(|| async { "ok" }))
        .route_layer(middleware::from_fn_with_state(
            state.clone(),
            require_api_key,
        ))
        .with_state(state);

    let with_query = format!("/emulated?t=caps&apikey={key}");
    assert_eq!(
        call(Method::GET, &with_query).send(&emulation).await.status,
        StatusCode::OK
    );
    let reply = call(Method::GET, "/emulated?apikey=flasharr_wrong")
        .send(&emulation)
        .await;
    assert_eq!(reply.status, StatusCode::UNAUTHORIZED);
    assert_eq!(reply.json["error"]["code"], "auth_failed");
    let mut cookie_only = call(Method::GET, "/emulated");
    cookie_only.cookie = Some(&session);
    assert_eq!(
        cookie_only.send(&emulation).await.status,
        StatusCode::UNAUTHORIZED
    );
}

#[tokio::test]
async fn admin_manages_viewer_accounts_and_viewer_is_blocked_from_mutations_and_sensitive_reads() {
    let router = api_router(state());
    let setup = {
        let mut req = call(Method::POST, "/api/setup");
        req.body = credentials("admin", PASSWORD);
        req.send(&router).await
    };
    assert_eq!(setup.status, StatusCode::OK);
    assert_eq!(setup.json["user"]["role"], "admin");
    let admin_session = setup.session();

    // Admin creates a read-only viewer account.
    let mut create = call(Method::POST, "/api/auth/users");
    create.cookie = Some(&admin_session);
    create.body = credentials("guest", "viewer long password");
    let created = create.send(&router).await;
    assert_eq!(created.status, StatusCode::CREATED);
    assert_eq!(created.json["username"], "guest");
    assert_eq!(created.json["role"], "viewer");
    let viewer_id = created.json["id"].as_i64().unwrap();

    // Admin lists users.
    let mut list = call(Method::GET, "/api/auth/users");
    list.cookie = Some(&admin_session);
    let listed = list.send(&router).await;
    assert_eq!(listed.status, StatusCode::OK);
    assert_eq!(listed.json["users"].as_array().unwrap().len(), 2);

    // Viewer logs in and sees role="viewer".
    let mut v_login = call(Method::POST, "/api/auth/login");
    v_login.body = credentials("guest", "viewer long password");
    let v_reply = v_login.send(&router).await;
    assert_eq!(v_reply.status, StatusCode::OK);
    assert_eq!(v_reply.json["user"]["role"], "viewer");
    let viewer_session = v_reply.session();

    let mut v_me = call(Method::GET, "/api/auth/me");
    v_me.cookie = Some(&viewer_session);
    let me_reply = v_me.send(&router).await;
    assert_eq!(me_reply.status, StatusCode::OK);
    assert_eq!(me_reply.json["user"]["role"], "viewer");

    // Viewer is rejected with 403 on mutations and sensitive reads.
    for (method, path) in [
        (Method::POST, "/api/searches/abc/grab"),
        (Method::POST, "/api/acquisitions"),
        (Method::PUT, "/api/settings/general"),
        (Method::GET, "/api/settings/general"),
        (Method::GET, "/api/plugins"),
        (Method::GET, "/api/auth/api-key"),
        (Method::GET, "/api/auth/users"),
        (Method::PUT, "/api/auth/password"),
        (Method::GET, "/api/system/logs"),
        (Method::GET, "/api/dubbing/settings"),
    ] {
        let mut req = call(method.clone(), path);
        req.cookie = Some(&viewer_session);
        let reply = req.send(&router).await;
        assert_eq!(reply.status, StatusCode::FORBIDDEN, "{method} {path}");
        assert_eq!(reply.json["error"]["code"], "forbidden");
    }

    // Admin resets viewer password -> old viewer session is immediately invalidated.
    let reset_path = format!("/api/auth/users/{viewer_id}/password");
    let mut reset = call(Method::PUT, &reset_path);
    reset.cookie = Some(&admin_session);
    reset.body = Some(json!({ "new_password": "new viewer password" }));
    assert_eq!(reset.send(&router).await.status, StatusCode::NO_CONTENT);

    let mut v_me_old = call(Method::GET, "/api/auth/me");
    v_me_old.cookie = Some(&viewer_session);
    assert_eq!(v_me_old.send(&router).await.status, StatusCode::UNAUTHORIZED);

    // Admin deletes viewer account.
    let del_path = format!("/api/auth/users/{viewer_id}");
    let mut del = call(Method::DELETE, &del_path);
    del.cookie = Some(&admin_session);
    assert_eq!(del.send(&router).await.status, StatusCode::NO_CONTENT);
}
