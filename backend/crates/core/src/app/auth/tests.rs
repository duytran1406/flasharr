//! Tests of the auth service against the in-memory fakes.

use std::{sync::Arc, time::Duration};

use super::*;
use crate::{
    domain::{time::Timestamp, ErrorClass},
    ports::SecretStore,
    testing::{FakeClock, InMemorySecretStore, InMemorySessionRepo, InMemoryUserRepo},
};

const PASSWORD: &str = "a long enough password";

struct Fixture {
    auth: Arc<AuthService>,
    clock: Arc<FakeClock>,
    secrets: Arc<InMemorySecretStore>,
}

fn fixture_with(policy: SessionPolicy) -> Fixture {
    let clock = Arc::new(FakeClock::new(Timestamp(1_000_000)));
    let secrets = Arc::new(InMemorySecretStore::new());
    let ports = AuthPorts {
        users: Arc::new(InMemoryUserRepo::new()),
        sessions: Arc::new(InMemorySessionRepo::new()),
        secrets: secrets.clone(),
        clock: clock.clone(),
    };
    Fixture {
        auth: Arc::new(AuthService::new(ports, policy)),
        clock,
        secrets,
    }
}

fn fixture() -> Fixture {
    fixture_with(SessionPolicy::default())
}

async fn set_up(f: &Fixture) -> SetupOutcome {
    f.auth.setup("admin", PASSWORD).await.unwrap()
}

#[tokio::test]
async fn setup_creates_the_admin_the_api_key_and_a_live_session() {
    let f = fixture();
    assert!(f.auth.setup_needed().await.unwrap());
    let outcome = set_up(&f).await;
    assert_eq!(outcome.user.username, "admin");
    assert!(outcome.api_key.expose().starts_with("flasharr_"));
    assert!(f.auth.api_key_is_set().await.unwrap());
    let user = f
        .auth
        .validate(outcome.session.token.expose())
        .await
        .unwrap();
    assert_eq!(user, Some((outcome.user.id, UserRole::Admin)));
    assert!(!f.auth.setup_needed().await.unwrap());
}

#[tokio::test]
async fn setup_closes_after_the_first_user() {
    let f = fixture();
    set_up(&f).await;
    let error = f.auth.setup("other", PASSWORD).await.unwrap_err();
    assert_eq!(error.class(), &ErrorClass::NotFound);
    let malformed = f.auth.setup("", "").await.unwrap_err();
    assert_eq!(
        malformed.class(),
        &ErrorClass::NotFound,
        "no validation once closed"
    );
}

#[tokio::test]
async fn two_racing_setups_create_one_user() {
    let f = fixture();
    let (a, b) = tokio::join!(
        f.auth.setup("first", PASSWORD),
        f.auth.setup("second", PASSWORD)
    );
    let successes = [a.is_ok(), b.is_ok()].iter().filter(|ok| **ok).count();
    assert_eq!(successes, 1);
    let loser = if a.is_err() {
        a.unwrap_err()
    } else {
        b.unwrap_err()
    };
    assert_eq!(loser.class(), &ErrorClass::NotFound);
}

#[tokio::test]
async fn setup_rejects_bad_credentials_with_field_errors_and_writes_nothing() {
    let f = fixture();
    let error = f.auth.setup("a b", "short").await.unwrap_err();
    assert_eq!(error.class(), &ErrorClass::Invalid);
    let fields: Vec<&str> = error.fields().iter().map(|e| e.field.as_str()).collect();
    assert_eq!(fields, vec!["username", "password"]);
    assert!(f.auth.setup_needed().await.unwrap());
    assert!(!f.auth.api_key_is_set().await.unwrap());
}

#[tokio::test]
async fn login_succeeds_with_the_right_password_only() {
    let f = fixture();
    set_up(&f).await;
    let wrong = f
        .auth
        .login("admin", "wrong password!!", "c1")
        .await
        .unwrap_err();
    assert_eq!(wrong.class(), &ErrorClass::Auth);
    let unknown = f.auth.login("nobody", PASSWORD, "c1").await.unwrap_err();
    assert_eq!(
        unknown.message(),
        wrong.message(),
        "no hint whether the user exists"
    );
    let outcome = f.auth.login(" admin ", PASSWORD, "c1").await.unwrap();
    assert_eq!(outcome.user.username, "admin");
    assert!(f
        .auth
        .validate(outcome.session.token.expose())
        .await
        .unwrap()
        .is_some());
}

#[tokio::test]
async fn eight_failures_throttle_one_client_even_for_the_right_password() {
    let f = fixture();
    set_up(&f).await;
    for _ in 0..MAX_FAILURES {
        let _ = f.auth.login("admin", "wrong password!!", "10.0.0.9").await;
    }
    let throttled = f
        .auth
        .login("admin", PASSWORD, "10.0.0.9")
        .await
        .unwrap_err();
    assert!(matches!(throttled.class(), ErrorClass::RateLimited { .. }));
    assert!(
        f.auth.login("admin", PASSWORD, "10.0.0.8").await.is_ok(),
        "other client"
    );
    f.clock.advance(WINDOW);
    assert!(
        f.auth.login("admin", PASSWORD, "10.0.0.9").await.is_ok(),
        "window ended"
    );
}

#[tokio::test]
async fn sessions_expire_when_idle_and_at_their_absolute_limit() {
    let policy = SessionPolicy {
        absolute: Duration::from_secs(10 * 60),
        idle: Duration::from_secs(3 * 60),
    };
    let f = fixture_with(policy);
    let token = set_up(&f).await.session.token;
    f.clock.advance(Duration::from_secs(2 * 60));
    assert!(
        f.auth.validate(token.expose()).await.unwrap().is_some(),
        "used within idle limit"
    );
    f.clock.advance(Duration::from_secs(4 * 60));
    assert!(
        f.auth.validate(token.expose()).await.unwrap().is_none(),
        "idle too long"
    );

    let active = f
        .auth
        .login("admin", PASSWORD, "c")
        .await
        .unwrap()
        .session
        .token;
    for _ in 0..4 {
        f.clock.advance(Duration::from_secs(2 * 60));
        assert!(f.auth.validate(active.expose()).await.unwrap().is_some());
    }
    f.clock.advance(Duration::from_secs(2 * 60));
    assert!(
        f.auth.validate(active.expose()).await.unwrap().is_none(),
        "absolute limit"
    );
}

#[tokio::test]
async fn logout_ends_only_that_session() {
    let f = fixture();
    let first = set_up(&f).await.session.token;
    let second = f
        .auth
        .login("admin", PASSWORD, "c")
        .await
        .unwrap()
        .session
        .token;
    f.auth.logout(first.expose()).await.unwrap();
    assert!(f.auth.validate(first.expose()).await.unwrap().is_none());
    assert!(f.auth.validate(second.expose()).await.unwrap().is_some());
    f.auth.logout("never-issued").await.unwrap();
}

#[tokio::test]
async fn changing_the_password_ends_every_other_session() {
    let f = fixture();
    let setup = set_up(&f).await;
    let other = f
        .auth
        .login("admin", PASSWORD, "c")
        .await
        .unwrap()
        .session
        .token;
    let new_password = "another long password";

    let wrong = f
        .auth
        .change_password(setup.user.id, "not the password", new_password)
        .await;
    assert_eq!(wrong.unwrap_err().class(), &ErrorClass::Auth);
    let same = f
        .auth
        .change_password(setup.user.id, PASSWORD, PASSWORD)
        .await;
    assert_eq!(same.unwrap_err().fields()[0].field, "new_password");
    let short = f
        .auth
        .change_password(setup.user.id, PASSWORD, "short")
        .await;
    assert_eq!(short.unwrap_err().class(), &ErrorClass::Invalid);

    let fresh = f
        .auth
        .change_password(setup.user.id, PASSWORD, new_password)
        .await
        .unwrap();
    assert!(f
        .auth
        .validate(setup.session.token.expose())
        .await
        .unwrap()
        .is_none());
    assert!(f.auth.validate(other.expose()).await.unwrap().is_none());
    assert!(f
        .auth
        .validate(fresh.token.expose())
        .await
        .unwrap()
        .is_some());
    assert!(f.auth.login("admin", PASSWORD, "c").await.is_err());
    assert!(f.auth.login("admin", new_password, "c").await.is_ok());
}

#[tokio::test]
async fn the_api_key_checks_rotates_and_is_never_returned_by_a_read() {
    let f = fixture();
    let key = set_up(&f).await.api_key;
    assert!(f.auth.check_api_key(key.expose()).await.unwrap());
    assert!(!f.auth.check_api_key("flasharr_wrong").await.unwrap());
    assert!(!f.auth.check_api_key("").await.unwrap());

    let rotated = f.auth.rotate_api_key().await.unwrap();
    assert_ne!(rotated.expose(), key.expose());
    assert!(!f.auth.check_api_key(key.expose()).await.unwrap());
    assert!(f.auth.check_api_key(rotated.expose()).await.unwrap());

    f.secrets.make_unreadable(API_KEY_SCOPE, API_KEY_NAME);
    assert!(!f.auth.check_api_key(rotated.expose()).await.unwrap());
    let stored = f.secrets.get(API_KEY_SCOPE, API_KEY_NAME).await.unwrap();
    assert!(stored.is_none());
}

#[tokio::test]
async fn viewer_lifecycle_revokes_sessions_and_protects_admin() {
    let f = fixture();
    let admin = set_up(&f).await;

    let viewer = f
        .auth
        .create_viewer("friend", "viewer long password")
        .await
        .unwrap();
    assert_eq!(viewer.role, UserRole::Viewer);

    let all = f.auth.list_users().await.unwrap();
    assert_eq!(all.len(), 2);

    let login = f
        .auth
        .login("friend", "viewer long password", "c-viewer")
        .await
        .unwrap();
    assert_eq!(login.user.role, UserRole::Viewer);
    assert_eq!(
        f.auth.validate(login.session.token.expose()).await.unwrap(),
        Some((viewer.id, UserRole::Viewer))
    );

    // Refuse resetting or deleting the admin through viewer endpoints.
    assert_eq!(
        f.auth
            .reset_viewer_password(admin.user.id, "another long password")
            .await
            .unwrap_err()
            .class(),
        &ErrorClass::Invalid
    );
    assert_eq!(
        f.auth.delete_viewer(admin.user.id).await.unwrap_err().class(),
        &ErrorClass::Invalid
    );

    // Resetting viewer password immediately revokes existing viewer sessions.
    f.auth
        .reset_viewer_password(viewer.id, "new viewer password")
        .await
        .unwrap();
    assert!(f
        .auth
        .validate(login.session.token.expose())
        .await
        .unwrap()
        .is_none());
    let login2 = f
        .auth
        .login("friend", "new viewer password", "c-viewer")
        .await
        .unwrap();

    // Deleting viewer revokes its session and removes the account.
    f.auth.delete_viewer(viewer.id).await.unwrap();
    assert!(f
        .auth
        .validate(login2.session.token.expose())
        .await
        .unwrap()
        .is_none());
    assert_eq!(f.auth.list_users().await.unwrap().len(), 1);
}
