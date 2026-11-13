//! Contract tests of the folder crawler against a local fake of the Fshare
//! folder API. The fake answers with the sanitized fixtures.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::{
    collections::HashMap,
    net::SocketAddr,
    sync::{Arc, Mutex},
};

use axum::{extract::Query, http::StatusCode, routing::get, Router};
use flasharr_core::domain::ids::SourceId;
use flasharr_providers::fshare::folders::{
    client::FolderClient, crawler::crawl_source, model::FolderSource,
};
use reqwest::Url;
use tokio::net::TcpListener;

const PAGE_ONE: &str = include_str!("fixtures/fshare/folders/folder_page_1.json");
const PAGE_LAST: &str = include_str!("fixtures/fshare/folders/folder_page_last.json");
const PAGE_XML: &str = include_str!("fixtures/fshare/folders/folder_page.xml");

/// What the fake served, for assertions.
#[derive(Default)]
struct Seen {
    link_codes: Vec<String>,
}

/// Starts a fake folder API answering `page = 1` with `first` and any later
/// page with the last-page fixture.
async fn start_fake(first: &'static str) -> (Url, Arc<Mutex<Seen>>) {
    let seen = Arc::new(Mutex::new(Seen::default()));
    let shared = Arc::clone(&seen);
    let app = Router::new().route(
        "/api/v3/files/folder",
        get(move |query: Query<HashMap<String, String>>| {
            let shared = Arc::clone(&shared);
            async move {
                let code = query.get("linkcode").cloned().unwrap_or_default();
                let page = query.get("page").cloned().unwrap_or_else(|| "1".to_owned());
                shared.lock().unwrap().link_codes.push(code);
                let body = if page == "1" { first } else { PAGE_LAST };
                (StatusCode::OK, body)
            }
        }),
    );
    let listener = TcpListener::bind(SocketAddr::from(([127, 0, 0, 1], 0)))
        .await
        .unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    let base = Url::parse(&format!("http://{addr}")).unwrap();
    (base, seen)
}

fn source(code: &str) -> FolderSource {
    FolderSource {
        code: code.to_owned(),
        is_folder: true,
        label: "Fixture folder".to_owned(),
        token: None,
        url: format!("https://www.fshare.vn/folder/{code}"),
    }
}

fn client(base: Url) -> FolderClient {
    FolderClient::new(base).unwrap()
}

#[tokio::test]
async fn the_crawler_reads_every_page_of_a_folder() {
    let (base, _seen) = start_fake(PAGE_ONE).await;
    let client = client(base);
    let outcome = crawl_source(
        &client,
        &source("FOLDER0001"),
        &SourceId::new("s1").unwrap(),
        &HashMap::new(),
        false,
    )
    .await;
    assert!(!outcome.failed, "the crawl failed: {:?}", outcome.errors);
    // Two files on page one, one on the last page. The folder item is not a
    // file, and the root's own code is already in `seen_folders`.
    assert_eq!(outcome.items.len(), 3);
    // Folders are not items.
    assert!(outcome.items.iter().all(|item| !item.is_folder));
}

#[tokio::test]
async fn the_crawler_accepts_the_xml_form_of_a_page() {
    let (base, _seen) = start_fake(PAGE_XML).await;
    let client = client(base);
    let outcome = crawl_source(
        &client,
        &source("FOLDER0002"),
        &SourceId::new("s1").unwrap(),
        &HashMap::new(),
        false,
    )
    .await;
    assert!(!outcome.failed, "the crawl failed: {:?}", outcome.errors);
    assert_eq!(outcome.items.len(), 2);
}
