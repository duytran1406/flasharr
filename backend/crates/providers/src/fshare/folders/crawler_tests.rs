//! Tests for the Fshare folder crawler.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::{collections::HashMap, net::SocketAddr, sync::Arc};

use axum::{extract::Query, http::StatusCode, routing::get, Router};
use reqwest::Url;
use tokio::net::TcpListener;

use super::*;

fn folder_source(code: &str, label: &str) -> FolderSource {
    FolderSource {
        code: code.to_owned(),
        is_folder: true,
        label: label.to_owned(),
        token: None,
        url: format!("https://www.fshare.vn/folder/{code}"),
    }
}

async fn start_route_fake(routes: HashMap<(String, String), (StatusCode, String)>) -> FolderClient {
    let routes = Arc::new(routes);
    let app = Router::new().route(
        "/api/v3/files/folder",
        get(move |query: Query<HashMap<String, String>>| {
            let routes = Arc::clone(&routes);
            async move {
                let code = query.get("linkcode").cloned().unwrap_or_default();
                let page = query.get("page").cloned().unwrap_or_else(|| "1".to_owned());
                routes
                    .get(&(code, page))
                    .cloned()
                    .unwrap_or_else(|| (StatusCode::OK, r#"{"items":[]}"#.to_owned()))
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
    FolderClient::new(base).unwrap()
}

#[test]
fn catalog_items_carry_a_public_locator() {
    let folder = FolderApiItem {
        linkcode: "FC".to_owned(),
        name: "Show S01".to_owned(),
        item_type: "0".to_owned(),
        ..FolderApiItem::default()
    };
    let file = FolderApiItem {
        linkcode: "FX".to_owned(),
        name: "Show.S01E01.mkv".to_owned(),
        item_type: "1".to_owned(),
        ..FolderApiItem::default()
    };
    let source = SourceId::new("s").unwrap();
    let folder_item = catalog_item(&source, &folder);
    assert!(folder_item.is_folder);
    assert_eq!(
        folder_item.locator,
        Locator::HostedFile {
            url: SensitiveUrl::new("https://www.fshare.vn/folder/FC")
        }
    );
    let file_item = catalog_item(&source, &file);
    assert!(!file_item.is_folder);
    assert_eq!(
        file_item.locator,
        Locator::HostedFile {
            url: SensitiveUrl::new("https://www.fshare.vn/file/FX")
        }
    );
}

#[tokio::test]
async fn an_empty_folder_completes_cleanly_without_marking_sync_failed() {
    let mut routes = HashMap::new();
    routes.insert(
        ("EMPTY01".to_owned(), "1".to_owned()),
        (StatusCode::OK, r#"{"items":[],"_links":{}}"#.to_owned()),
    );
    let client = start_route_fake(routes).await;
    let source = folder_source("EMPTY01", "Community Empty");
    let source_id = SourceId::new("fshare-community").unwrap();

    let outcome = crawl_source(&client, &source, &source_id, &HashMap::new(), false).await;

    assert!(
        !outcome.failed,
        "empty folder must not fail sync: {:?}",
        outcome.errors
    );
    assert!(outcome.errors.is_empty(), "{:?}", outcome.errors);
    assert!(outcome.items.is_empty());
    assert_eq!(outcome.folders_scanned, 1);
    let snap = outcome.folders.get("EMPTY01").unwrap();
    assert_eq!(snap.pages, 1);
    assert_eq!(snap.modified, 0);
    assert!(snap.item_ids.is_empty());
}

#[tokio::test]
async fn an_empty_trailing_page_or_empty_subfolder_keeps_collected_items_cleanly() {
    let mut routes = HashMap::new();
    routes.insert(
        ("ROOT01".to_owned(), "1".to_owned()),
        (
            StatusCode::OK,
            r#"{"items":[
                {"linkcode":"SUB_EMPTY","name":"Empty Sub","type":"0","size":"0","path":"/folder/SUB_EMPTY"},
                {"linkcode":"FILE01","name":"Movie.2024.1080p.mkv","type":"1","size":"4096","modified":1700000000,"path":"/file/FILE01"}
            ],"_links":{"next":{"href":"?page=2"}}}"#
                .to_owned(),
        ),
    );
    // Page 2 is empty even though page 1 advertised `_links.next`.
    routes.insert(
        ("ROOT01".to_owned(), "2".to_owned()),
        (StatusCode::OK, r#"{"items":[]}"#.to_owned()),
    );
    // Subfolder is also empty.
    routes.insert(
        ("SUB_EMPTY".to_owned(), "1".to_owned()),
        (StatusCode::OK, r#"{"items":[]}"#.to_owned()),
    );

    let client = start_route_fake(routes).await;
    let source = folder_source("ROOT01", "Root With Empty Sub");
    let source_id = SourceId::new("fshare-community").unwrap();

    let outcome = crawl_source(&client, &source, &source_id, &HashMap::new(), false).await;

    assert!(!outcome.failed, "{:?}", outcome.errors);
    assert!(outcome.errors.is_empty(), "{:?}", outcome.errors);
    assert_eq!(outcome.items.len(), 1);
    assert_eq!(outcome.items[0].source_item_id, "FILE01");
    assert_eq!(outcome.folders_scanned, 2);

    let root_snap = outcome.folders.get("ROOT01").unwrap();
    assert_eq!(root_snap.pages, 1);
    assert_eq!(root_snap.modified, 1_700_000_000);
    assert_eq!(root_snap.item_ids, vec!["FILE01".to_owned()]);

    let sub_snap = outcome.folders.get("SUB_EMPTY").unwrap();
    assert_eq!(sub_snap.pages, 1);
    assert!(sub_snap.item_ids.is_empty());
}

#[tokio::test]
async fn http_failures_and_malformed_json_still_mark_crawl_failed() {
    let mut routes = HashMap::new();
    routes.insert(
        ("HTTP_404".to_owned(), "1".to_owned()),
        (StatusCode::NOT_FOUND, "not found".to_owned()),
    );
    routes.insert(
        ("BAD_JSON".to_owned(), "1".to_owned()),
        (StatusCode::OK, "{not valid json".to_owned()),
    );
    let client = start_route_fake(routes).await;
    let source_id = SourceId::new("fshare-community").unwrap();

    let http_err = crawl_source(
        &client,
        &folder_source("HTTP_404", "Missing Folder"),
        &source_id,
        &HashMap::new(),
        false,
    )
    .await;
    assert!(http_err.failed);
    assert_eq!(http_err.errors.len(), 1);
    assert!(
        http_err.errors[0].contains("HTTP 404"),
        "{:?}",
        http_err.errors
    );

    let json_err = crawl_source(
        &client,
        &folder_source("BAD_JSON", "Broken JSON Folder"),
        &source_id,
        &HashMap::new(),
        false,
    )
    .await;
    assert!(json_err.failed);
    assert_eq!(json_err.errors.len(), 1);
    assert!(
        json_err.errors[0].contains("not valid JSON"),
        "{:?}",
        json_err.errors
    );
}
