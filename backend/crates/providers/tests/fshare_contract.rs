//! Contract tests of the Fshare client and sessions against the fake hosts.

// Test code: the workspace lints allow these only inside #[test] functions,
// not in the helpers and the fake server this test binary shares.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use axum::{http::StatusCode, response::IntoResponse, routing::get, Router};
use common::fake_fshare::{self, session_for, ApiLogin, WebDownload};
use flasharr_core::{domain::ErrorClass, ports::Secret, testing::InMemorySecretStore};
use flasharr_providers::{
    common::http::{build_client, HttpProfile, RedirectRule},
    fshare::{
        client::{Endpoints, FshareClient, Timeouts, WAF_LOGIN_COOLDOWN},
        links::FshareLink,
        session::{credential_fingerprint, Credentials, Now, SessionManager, API_SESSION_TRUST},
    },
};
use reqwest::Url;

const EMAIL: &str = "alice@example.test";

fn endpoints(base: &str) -> Endpoints {
    Endpoints {
        api: Url::parse(base).unwrap(),
        web: Url::parse(base).unwrap(),
    }
}

fn client(base: &str) -> FshareClient {
    FshareClient::new(
        endpoints(base),
        Timeouts::default(),
        Secret::new("APPKEY-TEST"),
    )
    .unwrap()
}

fn password() -> Secret {
    Secret::new("PASSWORD-TEST")
}

/// A clock the test moves by hand.
fn clock() -> (Now, Arc<Mutex<Instant>>) {
    let time = Arc::new(Mutex::new(Instant::now()));
    let reader = Arc::clone(&time);
    (Arc::new(move || *reader.lock().unwrap()), time)
}

fn sessions(base: &str) -> (SessionManager, Arc<Mutex<Instant>>) {
    let (now, time) = clock();
    let credentials = Credentials {
        email: EMAIL.into(),
        password: password(),
    };
    (
        SessionManager::new(Arc::new(client(base)), credentials, now),
        time,
    )
}

#[tokio::test]
async fn every_api_endpoint_reads_its_fixture() {
    let (base, _fake) = fake_fshare::start().await;
    let client = client(&base);
    let session = client.api_login(EMAIL, &password()).await.unwrap();
    assert_eq!(session.session_id.expose(), session_for(EMAIL));

    let account = client.account(&session).await.unwrap();
    assert!(account.premium);
    assert_eq!(account.vip_until, Some(1_893_456_000));

    let page = Url::parse(&format!("{base}/file/ABC123")).unwrap();
    let link = client.download_link(&session, &page).await.unwrap();
    assert!(link.starts_with("https://download000.fshare.vn/"));

    let info = client.file_info("ABC123").await.unwrap();
    assert_eq!(info.name.as_deref(), Some("Example.Movie.2010.1080p.mkv"));
    assert_eq!(info.size, Some(1_610_612_736));
}

#[tokio::test]
async fn refusals_and_missing_files_have_their_classes() {
    let (base, fake) = fake_fshare::start().await;
    let client = client(&base);
    fake.set(|b| {
        b.api_login = ApiLogin::Refuse;
        b.web_login_ok = false;
        b.file_missing = true;
    });
    assert_eq!(
        client
            .api_login(EMAIL, &password())
            .await
            .unwrap_err()
            .class(),
        &ErrorClass::Auth
    );
    assert_eq!(
        client
            .web_login(EMAIL, &password())
            .await
            .unwrap_err()
            .class(),
        &ErrorClass::Auth
    );
    assert_eq!(
        client.file_info("GONE1").await.unwrap_err().class(),
        &ErrorClass::NotFound
    );
}

#[tokio::test]
async fn the_web_tier_logs_in_and_reads_links_three_ways() {
    let (base, fake) = fake_fshare::start().await;
    let client = client(&base);
    let web = client.web_login(EMAIL, &password()).await.unwrap();
    assert!(web.cookies.expose().contains(&session_for(EMAIL)));
    assert_eq!(web.csrf.expose(), "CSRF-PROFILE-PLACEHOLDER");
    let link = FshareLink::parse("https://www.fshare.vn/file/ABC123?des=d1").unwrap();
    for (mode, host) in [
        (WebDownload::Json, "download001"),
        (WebDownload::Html, "download002"),
        (WebDownload::Redirect, "download003"),
    ] {
        fake.set(|b| b.web_download = mode);
        let url = client.web_download_link(&web, &link).await.unwrap();
        assert!(url.contains(host), "{mode:?}: {url}");
    }
}

#[tokio::test]
async fn a_web_login_whose_profile_check_fails_is_a_failed_login() {
    let (base, fake) = fake_fshare::start().await;
    let client = client(&base);
    fake.set(|b| b.profile = StatusCode::FOUND);
    assert_eq!(
        client
            .web_login(EMAIL, &password())
            .await
            .unwrap_err()
            .class(),
        &ErrorClass::Auth
    );
    fake.set(|b| b.profile = StatusCode::INTERNAL_SERVER_ERROR);
    assert!(client.web_login(EMAIL, &password()).await.is_err());
}

#[tokio::test]
async fn a_login_redirect_is_followed_only_within_the_api_origin() {
    let (base, fake) = fake_fshare::start().await;
    let (other, other_fake) = fake_fshare::start().await;
    let client = client(&base);

    fake.set(|b| b.api_login = ApiLogin::RedirectSameOrigin);
    assert!(client.api_login(EMAIL, &password()).await.is_ok());
    assert_eq!(fake.count("/api/user/login-again"), 1);

    fake.set(|b| {
        b.api_login = ApiLogin::RedirectOtherOrigin;
        b.other_origin = other.clone();
    });
    let error = client.api_login(EMAIL, &password()).await.unwrap_err();
    assert!(
        error.message().contains("another host"),
        "{}",
        error.message()
    );
    assert!(
        other_fake.seen().is_empty(),
        "the password reached another origin"
    );
}

#[tokio::test]
async fn shared_clients_never_follow_a_redirect_to_another_origin() {
    let hits = Arc::new(Mutex::new(0usize));
    let counter = Arc::clone(&hits);
    let other = serve(Router::new().route(
        "/target",
        get(move || async move {
            *counter.lock().unwrap() += 1;
            "reached"
        }),
    ))
    .await;
    let target = format!("{other}/target");
    let origin = serve(
        Router::new()
            .route("/cross", get(move || async move { redirect(&target) }))
            .route("/same", get(|| async { redirect("/final") }))
            .route("/final", get(|| async { "final" })),
    )
    .await;
    let client = build_client(&HttpProfile {
        name: "test",
        timeout: Duration::from_secs(5),
        connect_timeout: Duration::from_secs(5),
        user_agent: "flasharr-test",
        redirects: RedirectRule::SameOriginOnly,
    })
    .unwrap();
    let cross = client
        .get(format!("{origin}/cross"))
        .header("X-Api-Key", "KEY")
        .send()
        .await
        .unwrap();
    assert_eq!(cross.status().as_u16(), 302);
    assert_eq!(
        *hits.lock().unwrap(),
        0,
        "the API key reached another origin"
    );
    let same = client.get(format!("{origin}/same")).send().await.unwrap();
    assert_eq!(same.text().await.unwrap(), "final");
}

fn redirect(location: &str) -> axum::response::Response {
    (
        StatusCode::FOUND,
        [(axum::http::header::LOCATION, location.to_owned())],
    )
        .into_response()
}

async fn serve(app: Router) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    format!("http://{address}")
}

#[tokio::test]
async fn sessions_are_reused_revalidated_and_renewed() {
    let (base, fake) = fake_fshare::start().await;
    let (manager, time) = sessions(&base);
    manager.session().await.unwrap();
    manager.session().await.unwrap();
    assert_eq!(
        (fake.count("/api/user/login"), fake.count("/api/user/get")),
        (1, 0)
    );

    *time.lock().unwrap() += API_SESSION_TRUST + Duration::from_secs(1);
    manager.session().await.unwrap();
    assert_eq!(
        (fake.count("/api/user/login"), fake.count("/api/user/get")),
        (1, 1)
    );

    fake.set(|b| b.user_get = StatusCode::UNAUTHORIZED);
    *time.lock().unwrap() += API_SESSION_TRUST + Duration::from_secs(1);
    manager.session().await.unwrap();
    assert_eq!(
        fake.count("/api/user/login"),
        2,
        "an expired session logs in again"
    );
}

#[tokio::test]
async fn one_failed_cascade_counts_once_and_backs_off() {
    let (base, fake) = fake_fshare::start().await;
    let (manager, time) = sessions(&base);
    fake.set(|b| {
        b.api_login = ApiLogin::Refuse;
        b.web_login_ok = false;
    });
    assert_eq!(
        manager.session().await.unwrap_err().class(),
        &ErrorClass::Auth
    );
    assert_eq!(manager.failures().await, 1);

    let early = manager.session().await.unwrap_err();
    assert!(
        matches!(early.class(), ErrorClass::RateLimited { .. }),
        "{early:?}"
    );
    assert_eq!(
        (manager.failures().await, fake.count("/api/user/login")),
        (1, 1)
    );

    *time.lock().unwrap() += Duration::from_secs(6);
    manager.session().await.unwrap_err();
    assert_eq!(manager.failures().await, 2);
    fake.set(|b| b.api_login = ApiLogin::Ok);
    *time.lock().unwrap() += Duration::from_secs(11);
    manager.session().await.unwrap();
    assert_eq!(manager.failures().await, 0);
}

#[tokio::test]
async fn every_request_ends_within_its_timeout_when_fshare_never_answers() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move {
        let mut held = Vec::new();
        while let Ok((socket, _)) = listener.accept().await {
            held.push(socket);
        }
    });
    let short = Duration::from_millis(300);
    let timeouts = Timeouts {
        api: short,
        user: short,
        web: short,
        web_download: short,
        connect: short,
    };
    let client = FshareClient::new(endpoints(&base), timeouts, Secret::new("K")).unwrap();
    let session = flasharr_providers::fshare::client::ApiSession {
        session_id: Secret::new("S"),
        token: Secret::new("T"),
    };
    let web = flasharr_providers::fshare::web::WebSession {
        cookies: Secret::new("a=1"),
        csrf: Secret::new("c"),
    };
    let page = Url::parse(&format!("{base}/file/ABC")).unwrap();
    let link = FshareLink::parse("https://www.fshare.vn/file/ABC").unwrap();
    let started = Instant::now();
    let results = vec![
        client.api_login(EMAIL, &password()).await.err(),
        client.account(&session).await.err(),
        client.download_link(&session, &page).await.err(),
        client.file_info("ABC").await.err(),
        client.web_login(EMAIL, &password()).await.err(),
        client.web_profile(&web).await.err(),
        client.web_download_link(&web, &link).await.err(),
    ];
    for error in &results {
        let error = error
            .as_ref()
            .expect("a request to a silent server must fail");
        assert_eq!(error.class(), &ErrorClass::Transient, "{}", error.message());
    }
    assert!(
        started.elapsed() < Duration::from_secs(7),
        "took {:?}",
        started.elapsed()
    );
}

#[tokio::test]
async fn persisted_api_session_is_reused_across_restart_without_relogin() {
    let (base, fake) = fake_fshare::start().await;
    let store = Arc::new(InMemorySecretStore::new());
    let app_key = Secret::new("APPKEY-TEST");
    let fp = credential_fingerprint(EMAIL, &password(), &app_key);

    let (now1, _t1) = clock();
    let mgr1 = SessionManager::new(
        Arc::new(client(&base)),
        Credentials {
            email: EMAIL.into(),
            password: password(),
        },
        now1,
    )
    .with_persistence(Arc::clone(&store) as _, "fshare-inst", fp.clone());
    mgr1.session().await.unwrap();
    assert_eq!(fake.count("/api/user/login"), 1);

    // Simulate restart with a brand-new SessionManager sharing only the secret store.
    let (now2, _t2) = clock();
    let mgr2 = SessionManager::new(
        Arc::new(client(&base)),
        Credentials {
            email: EMAIL.into(),
            password: password(),
        },
        now2,
    )
    .with_persistence(store as _, "fshare-inst", fp);
    mgr2.session().await.unwrap();
    assert_eq!(fake.count("/api/user/login"), 1);
    assert_eq!(fake.count("/api/user/get"), 1);
}

#[tokio::test]
async fn credential_change_invalidates_persisted_session() {
    let (base, fake) = fake_fshare::start().await;
    let store = Arc::new(InMemorySecretStore::new());
    let app_key = Secret::new("APPKEY-TEST");

    let (now1, _t1) = clock();
    let mgr1 = SessionManager::new(
        Arc::new(client(&base)),
        Credentials {
            email: EMAIL.into(),
            password: password(),
        },
        now1,
    )
    .with_persistence(
        Arc::clone(&store) as _,
        "fshare-inst",
        credential_fingerprint(EMAIL, &password(), &app_key),
    );
    mgr1.session().await.unwrap();
    assert_eq!(fake.count("/api/user/login"), 1);

    let new_pw = Secret::new("NEW-PASSWORD");
    let (now2, _t2) = clock();
    let mgr2 = SessionManager::new(
        Arc::new(client(&base)),
        Credentials {
            email: EMAIL.into(),
            password: new_pw.clone(),
        },
        now2,
    )
    .with_persistence(
        store as _,
        "fshare-inst",
        credential_fingerprint(EMAIL, &new_pw, &app_key),
    );
    mgr2.session().await.unwrap();
    assert_eq!(fake.count("/api/user/login"), 2);
}

#[tokio::test]
async fn waf_html_405_enters_cooldown_without_web_login_cascade() {
    let (base, fake) = fake_fshare::start().await;
    let (manager, time) = sessions(&base);
    fake.set(|b| b.api_login = ApiLogin::WafHtml405);

    let err = manager.session().await.unwrap_err();
    assert!(
        matches!(err.class(), ErrorClass::RateLimited { retry_after } if *retry_after >= WAF_LOGIN_COOLDOWN),
        "{err:?}"
    );
    assert_eq!(fake.count("/api/user/login"), 1);
    assert_eq!(fake.count("GET /site/login"), 0);
    assert_eq!(fake.count("POST /site/login"), 0);

    // Still blocked 60 seconds later (past HealthMonitor's 60s tick).
    *time.lock().unwrap() += Duration::from_secs(60);
    let blocked = manager.session().await.unwrap_err();
    assert!(matches!(blocked.class(), ErrorClass::RateLimited { .. }));
    assert_eq!(fake.count("/api/user/login"), 1);
}

#[tokio::test]
async fn repeated_failures_escalate_backoff_past_health_interval() {
    let (base, fake) = fake_fshare::start().await;
    let (manager, time) = sessions(&base);
    fake.set(|b| {
        b.api_login = ApiLogin::Refuse;
        b.web_login_ok = false;
    });

    // Failures 1..=4 with advancing clocks: 5s, 10s, 60s -> 4th enforces 5m cooldown.
    manager.session().await.unwrap_err();
    *time.lock().unwrap() += Duration::from_secs(6);
    manager.session().await.unwrap_err();
    *time.lock().unwrap() += Duration::from_secs(11);
    manager.session().await.unwrap_err();
    *time.lock().unwrap() += Duration::from_secs(61);
    manager.session().await.unwrap_err();
    assert_eq!(manager.failures().await, 4);

    *time.lock().unwrap() += Duration::from_secs(61);
    let err = manager.session().await.unwrap_err();
    assert!(
        matches!(err.class(), ErrorClass::RateLimited { retry_after } if *retry_after >= Duration::from_secs(3 * 60)),
        "{err:?}"
    );
    assert_eq!(fake.count("/api/user/login"), 4);
}
