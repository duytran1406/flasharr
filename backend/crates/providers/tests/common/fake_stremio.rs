//! A fake Stremio add-on server for the contract tests.
//!
//! It answers the manifest and the stream paths the way a real add-on does,
//! with the fixtures in `tests/fixtures/stremio/`. It records the paths it was
//! asked for, so a test can check which episodes were requested.

// Test code: the workspace lints allow these only inside #[test] functions,
// but a fake server needs them in its helpers too.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::{
    net::SocketAddr,
    sync::{Arc, Mutex},
};

use axum::{routing::get, Router};

/// The fixture file names.
const MANIFEST: &str = include_str!("../fixtures/stremio/manifest.json");
const STREAMS: &str = include_str!("../fixtures/stremio/streams-movie.json");

/// The fake add-on, with the paths it was asked for.
pub struct FakeAddon {
    /// The base URL, for example `http://127.0.0.1:1234`.
    pub base: String,
    /// Every path that was requested.
    pub requests: Arc<Mutex<Vec<String>>>,
    /// How long a stream request takes before answering.
    pub delay: Arc<Mutex<Duration>>,
}

/// How long the fake waits before answering a stream request.
pub type Duration = std::time::Duration;

/// Starts the fake add-on on a free port.
pub async fn start() -> FakeAddon {
    let requests = Arc::new(Mutex::new(Vec::new()));
    let delay = Arc::new(Mutex::new(Duration::from_millis(0)));

    let app = Router::new().fallback(get({
        let requests = Arc::clone(&requests);
        let delay = Arc::clone(&delay);
        move |uri: axum::http::Uri| {
            let requests = Arc::clone(&requests);
            let delay = Arc::clone(&delay);
            async move {
                let path = uri.path().to_owned();
                requests.lock().unwrap().push(path.clone());
                let body = if path.ends_with("manifest.json") {
                    MANIFEST.to_owned()
                } else {
                    let wait = *delay.lock().unwrap();
                    if !wait.is_zero() {
                        tokio::time::sleep(wait).await;
                    }
                    STREAMS.to_owned()
                };
                (
                    [(axum::http::header::CONTENT_TYPE, "application/json")],
                    body,
                )
            }
        }
    }));

    let listener = tokio::net::TcpListener::bind(SocketAddr::from(([127, 0, 0, 1], 0)))
        .await
        .expect("the fake add-on binds a port");
    let address = listener
        .local_addr()
        .expect("the fake add-on has an address");
    tokio::spawn(async move {
        axum::serve(listener, app)
            .await
            .expect("the fake add-on serves");
    });

    FakeAddon {
        base: format!("http://{address}"),
        requests,
        delay,
    }
}

impl FakeAddon {
    /// The install URL of the add-on, with the path a user would copy.
    pub fn install_url(&self) -> String {
        format!("{}/fixture/manifest.json", self.base)
    }

    /// The paths the add-on was asked for, in order.
    pub fn paths(&self) -> Vec<String> {
        self.requests.lock().unwrap().clone()
    }
}
