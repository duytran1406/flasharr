//! The `fshare` plugin built through its factory, as the registry builds it:
//! resolver, health, account switch and app key. Log hygiene is in
//! `fshare_logs.rs`.

// Test code: the workspace lints allow these only inside #[test] functions,
// not in the helpers and the fake server this test binary shares.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::{
    collections::HashMap,
    time::{SystemTime, UNIX_EPOCH},
};

use common::fake_fshare::{self, session_for, ApiLogin, Download, Fake};
use flasharr_core::{
    app::plugins::{InstanceConfig, PluginFactory, PluginInstance},
    domain::{ErrorClass, Locator, SensitiveUrl},
    ports::{ResolveOutcome, Secret},
};
use flasharr_providers::fshare::{
    client::{Endpoints, Timeouts},
    descriptor, FshareFactory,
};
use reqwest::Url;
use serde_json::{json, Map};

const LINK: &str = "https://www.fshare.vn/file/ABC123";

fn instance(base: &str, email: &str, app_key: Option<&str>) -> PluginInstance {
    let mut settings = Map::new();
    settings.insert("email".into(), json!(email));
    let mut secrets = HashMap::from([("password".to_owned(), Secret::new("PASSWORD-TEST"))]);
    if let Some(key) = app_key {
        secrets.insert("app_key".into(), Secret::new(key));
    }
    let config = InstanceConfig {
        id: format!("fshare-{email}"),
        name: "Fshare".into(),
        settings,
        secrets,
    };
    let endpoints = Endpoints {
        api: Url::parse(base).unwrap(),
        web: Url::parse(base).unwrap(),
    };
    FshareFactory {
        endpoints: Some(endpoints),
        timeouts: Timeouts::default(),
        secrets: None,
    }
    .build(&config)
    .unwrap()
}

fn file(url: &str) -> Locator {
    Locator::HostedFile {
        url: SensitiveUrl::new(url),
    }
}

async fn resolve(
    instance: &PluginInstance,
    url: &str,
) -> Result<ResolveOutcome, flasharr_core::domain::CoreError> {
    instance
        .resolver
        .as_ref()
        .unwrap()
        .resolve(&file(url))
        .await
}

#[test]
fn the_descriptor_marks_password_and_app_key_secret() {
    let descriptor = descriptor();
    assert_eq!(descriptor.plugin, "fshare");
    assert!(
        descriptor.field("password").unwrap().secret
            && descriptor.field("password").unwrap().required
    );
    assert!(
        descriptor.field("app_key").unwrap().secret
            && !descriptor.field("app_key").unwrap().required
    );
    assert!(!descriptor.field("email").unwrap().secret);
}

#[tokio::test]
async fn a_file_link_resolves_to_a_named_sized_link_valid_for_six_hours() {
    let (base, _fake) = fake_fshare::start().await;
    let instance = instance(&base, "alice@example.test", None);
    let ResolveOutcome::Ready(links) = resolve(&instance, LINK).await.unwrap() else {
        panic!("pending")
    };
    let link = &links[0];
    assert_eq!(link.file_name, "Example.Movie.2010.1080p.mkv");
    assert_eq!(link.size_bytes, Some(1_610_612_736));
    assert!(link
        .url
        .expose()
        .starts_with("https://download000.fshare.vn/"));
    let now = i64::try_from(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_millis(),
    )
    .unwrap();
    let ttl = link.expires_at.unwrap().millis() - now;
    assert!((5 * 3_600_000..=6 * 3_600_000).contains(&ttl), "{ttl}");
}

#[tokio::test]
async fn the_web_form_is_the_fallback_and_a_refused_session_is_dropped() {
    let (base, fake) = fake_fshare::start().await;
    let instance = instance(&base, "alice@example.test", None);
    fake.set(|b| b.download = Download::Forbidden);
    let ResolveOutcome::Ready(links) = resolve(&instance, LINK).await.unwrap() else {
        panic!("pending")
    };
    assert!(links[0].url.expose().contains("download001"));
    assert_eq!(fake.count("/download/get"), 1);
    // The refused API session was dropped; the next link comes through the
    // still-valid web session, without a second login.
    resolve(&instance, LINK).await.unwrap();
    assert_eq!(fake.count("/api/user/login"), 1);
    assert_eq!(fake.count("/download/get"), 2);
}

#[tokio::test]
async fn when_both_tiers_fail_the_error_keeps_both_causes() {
    let (base, fake) = fake_fshare::start().await;
    let instance = instance(&base, "alice@example.test", None);
    fake.set(|b| {
        b.download = Download::NoLocation;
        b.web_login_ok = false;
    });
    let error = resolve(&instance, LINK).await.unwrap_err();
    assert_eq!(error.class(), &ErrorClass::Auth);
    assert!(
        error.message().contains("download link"),
        "{}",
        error.message()
    );
    assert!(error.message().contains("refused"), "{}", error.message());
}

#[tokio::test]
async fn a_missing_file_is_not_found_before_any_login() {
    let (base, fake) = fake_fshare::start().await;
    let instance = instance(&base, "alice@example.test", None);
    fake.set(|b| b.file_missing = true);
    assert_eq!(
        resolve(&instance, LINK).await.unwrap_err().class(),
        &ErrorClass::NotFound
    );
    assert_eq!(fake.count("/api/user/login"), 0);
}

#[tokio::test]
async fn refresh_reresolves_a_known_link_and_refuses_an_unknown_one() {
    let (base, fake) = fake_fshare::start().await;
    let instance = instance(&base, "alice@example.test", None);
    let resolver = instance.resolver.as_ref().unwrap();
    let ResolveOutcome::Ready(links) = resolve(&instance, LINK).await.unwrap() else {
        panic!("pending")
    };
    let fresh = resolver.refresh(&links[0]).await.unwrap();
    assert_eq!(fresh.file_name, links[0].file_name);
    assert_eq!(fake.count("/api/session/download"), 2);
    let mut unknown = links[0].clone();
    unknown.url = SensitiveUrl::new("https://download9.fshare.vn/other");
    assert_eq!(
        resolver.refresh(&unknown).await.unwrap_err().class(),
        &ErrorClass::Unavailable
    );
}

#[tokio::test]
async fn only_fshare_file_links_are_handled() {
    let (base, _fake) = fake_fshare::start().await;
    let resolver = instance(&base, "alice@example.test", None)
        .resolver
        .unwrap();
    assert!(resolver.handles(&file("https://fshare.vn/file/ABC?des=x")));
    assert!(!resolver.handles(&file("https://www.fshare.vn/folder/ABC")));
    assert!(!resolver.handles(&file("https://example.test/file/ABC")));
    let hash =
        flasharr_core::domain::InfoHash::parse("6162636465666768696a6b6c6d6e6f7071727374").unwrap();
    assert!(!resolver.handles(&Locator::Torrent {
        info_hash: Some(hash),
        source: flasharr_core::domain::locator::TorrentSource::Magnet {
            uri: SensitiveUrl::new("magnet:?")
        }
    }));
}

#[tokio::test]
async fn health_logs_in_like_downloads_and_reports_the_account() {
    let (base, fake) = fake_fshare::start().await;
    let instance = instance(&base, "alice@example.test", None);
    let status = instance.health.check().await;
    assert!(status.healthy, "{}", status.message);
    assert_eq!(status.message, "Vip account, VIP until 2030-01-01");
    assert_eq!(
        fake.count("/api/user/login"),
        1,
        "the plugin test uses the download login"
    );

    let (base, fake) = fake_fshare::start().await;
    fake.set(|b| {
        b.api_login = ApiLogin::Refuse;
        b.web_login_ok = false;
    });
    let refused = instance_for(&base, &fake).health.check().await;
    assert!(!refused.healthy);
    assert!(refused.message.contains("refused"), "{}", refused.message);
}

fn instance_for(base: &str, _fake: &Fake) -> PluginInstance {
    instance(base, "carol@example.test", None)
}

#[tokio::test]
async fn a_new_account_never_uses_the_old_accounts_session() {
    let (base, fake) = fake_fshare::start().await;
    resolve(&instance(&base, "alice@example.test", None), LINK)
        .await
        .unwrap();
    let before = fake.seen().len();
    resolve(&instance(&base, "bob@example.test", None), LINK)
        .await
        .unwrap();
    let after: Vec<_> = fake.seen().into_iter().skip(before).collect();
    let alice = session_for("alice@example.test");
    assert!(after
        .iter()
        .all(|seen| !seen.cookie.as_deref().unwrap_or("").contains(&alice)));
    assert!(after.iter().any(|seen| seen
        .cookie
        .as_deref()
        .unwrap_or("")
        .contains(&session_for("bob@example.test"))));
}

#[tokio::test]
async fn the_app_key_comes_from_the_instance_with_a_built_in_default() {
    let (base, fake) = fake_fshare::start().await;
    resolve(
        &instance(&base, "dave@example.test", Some("CUSTOM-KEY")),
        LINK,
    )
    .await
    .unwrap();
    resolve(&instance(&base, "erin@example.test", None), LINK)
        .await
        .unwrap();
    let keys: Vec<_> = fake
        .seen()
        .into_iter()
        .filter_map(|seen| seen.app_key)
        .collect();
    assert_eq!(keys[0], "CUSTOM-KEY");
    assert!(!keys[1].is_empty() && keys[1] != "CUSTOM-KEY");
}

#[tokio::test]
async fn repeated_health_checks_reuse_cached_account_without_hitting_fshare() {
    let (base, fake) = fake_fshare::start().await;
    let instance = instance(&base, "alice@example.test", None);
    for _ in 0..5 {
        let status = instance.health.check().await;
        assert!(status.healthy, "{}", status.message);
        assert_eq!(status.message, "Vip account, VIP until 2030-01-01");
    }
    assert_eq!(fake.count("/api/user/login"), 1);
    assert_eq!(fake.count("/api/user/get"), 1);
}

/// Run by hand with a real account: `FSHARE_EMAIL=… FSHARE_PASSWORD=… cargo test -p
/// flasharr-providers --test fshare_plugin -- --ignored`. Prints only whether
/// the account is healthy.
#[tokio::test]
#[ignore = "talks to the real Fshare; needs FSHARE_EMAIL and FSHARE_PASSWORD"]
async fn live_account_check() {
    let (Ok(email), Ok(password)) = (
        std::env::var("FSHARE_EMAIL"),
        std::env::var("FSHARE_PASSWORD"),
    ) else {
        return;
    };
    let mut settings = Map::new();
    settings.insert("email".into(), json!(email));
    let config = InstanceConfig {
        id: "live".into(),
        name: "live".into(),
        settings,
        secrets: HashMap::from([("password".to_owned(), Secret::new(password))]),
    };
    let instance = descriptor().factory.build(&config).unwrap();
    println!("healthy: {}", instance.health.check().await.healthy);
}
