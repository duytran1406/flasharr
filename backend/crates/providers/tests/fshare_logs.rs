//! Log hygiene of the Fshare plugin (bug B-SEC-07): nothing it logs contains a
//! cookie, session id, token, CSRF token, password or app key. Its own test
//! binary, so the capturing subscriber can be the process-wide default.

// Test code: the workspace lints allow these only inside #[test] functions,
// not in the helpers and the fake server this test binary shares.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::{
    collections::HashMap,
    io::Write,
    sync::{Arc, Mutex},
};

use common::fake_fshare::{self, session_for, ApiLogin, Download};
use flasharr_core::{
    app::plugins::{InstanceConfig, PluginFactory, PluginInstance},
    domain::{Locator, SensitiveUrl},
    ports::Secret,
};
use flasharr_providers::fshare::{
    client::{Endpoints, Timeouts},
    FshareFactory,
};
use reqwest::Url;
use serde_json::{json, Map};

const LINK: &str = "https://www.fshare.vn/file/ABC123";

fn instance(base: &str, email: &str, app_key: &str) -> PluginInstance {
    let mut settings = Map::new();
    settings.insert("email".into(), json!(email));
    let secrets = HashMap::from([
        ("password".to_owned(), Secret::new("PASSWORD-TEST")),
        ("app_key".to_owned(), Secret::new(app_key)),
    ]);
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

#[derive(Clone, Default)]
struct Capture(Arc<Mutex<Vec<u8>>>);

impl Write for Capture {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[tokio::test]
async fn logs_never_contain_a_cookie_session_password_or_key() {
    let capture = Capture::default();
    let writer = capture.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_max_level(tracing::Level::TRACE)
        .with_writer(move || writer.clone())
        .finish();
    tracing::subscriber::set_global_default(subscriber).unwrap();
    let (base, fake) = fake_fshare::start().await;
    let email = "frank@example.test";
    let first = instance(&base, email, "APPKEY-SECRET-VALUE");
    let locator = Locator::HostedFile {
        url: SensitiveUrl::new(LINK),
    };
    let resolver = first.resolver.clone().unwrap();
    resolver.resolve(&locator).await.unwrap();
    first.health.check().await;
    fake.set(|b| b.download = Download::Forbidden);
    resolver.resolve(&locator).await.unwrap();
    fake.set(|b| {
        b.api_login = ApiLogin::Refuse;
        b.web_login_ok = false;
    });
    instance(&base, "grace@example.test", "APPKEY-SECRET-VALUE")
        .health
        .check()
        .await;
    let logs = String::from_utf8(capture.0.lock().unwrap().clone()).unwrap();
    assert!(
        !logs.is_empty(),
        "nothing was logged, so the check proves nothing"
    );
    for secret in [
        session_for(email).as_str(),
        "TOKEN-",
        "WEB-SID",
        "PASSWORD-TEST",
        "APPKEY-SECRET-VALUE",
        "CSRF-",
    ] {
        assert!(!logs.contains(secret), "the logs contain {secret}:\n{logs}");
    }
}
