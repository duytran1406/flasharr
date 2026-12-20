//! Tests for the SQLite catalog index.

use flasharr_core::{
    domain::{
        ids::SourceId,
        locator::{Locator, SensitiveUrl},
    },
    ports::catalog::{CatalogIndex, CatalogItem, CatalogQuery},
};

use super::*;
use crate::repos::test_store;

async fn make() -> (tempfile::TempDir, SqliteCatalogIndex) {
    let (dir, store) = test_store().await;
    (dir, SqliteCatalogIndex::new(store))
}

fn src(id: &str) -> SourceId {
    SourceId::new(id).unwrap()
}

fn item(source: &str, id: &str, name: &str, is_folder: bool) -> CatalogItem {
    CatalogItem {
        source_id: src(source),
        source_item_id: id.to_owned(),
        name: name.to_owned(),
        locator: Locator::HostedFile {
            url: SensitiveUrl::new(format!("https://fshare.vn/file/{id}")),
        },
        size_bytes: None,
        is_folder,
    }
}

fn query(text: &str) -> CatalogQuery {
    CatalogQuery {
        text: text.to_owned(),
        kind: None,
        year: None,
        season: None,
        episode: None,
        limit: 10,
    }
}

#[tokio::test]
async fn upsert_and_text_search() {
    let (_dir, idx) = make().await;
    idx.upsert(&[item("s1", "abc", "Inception.2010.1080p.mkv", false)])
        .await
        .unwrap();
    let hits = idx.search(&query("inception")).await.unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].item.source_item_id, "abc");
}

#[tokio::test]
async fn upsert_replaces_existing_item_and_cleans_fts() {
    let (_dir, idx) = make().await;
    idx.upsert(&[item("s1", "abc", "OldName.mkv", false)])
        .await
        .unwrap();
    idx.upsert(&[item("s1", "abc", "NewName.mkv", false)])
        .await
        .unwrap();
    let hits = idx.search(&query("NewName")).await.unwrap();
    assert_eq!(hits.len(), 1);
    let old = idx.search(&query("OldName")).await.unwrap();
    assert!(old.is_empty(), "old FTS row must be removed on replace");
}

#[tokio::test]
async fn remove_missing_keeps_listed_items() {
    let (_dir, idx) = make().await;
    idx.upsert(&[
        item("s1", "keep", "Keep.mkv", false),
        item("s1", "drop", "Drop.mkv", false),
    ])
    .await
    .unwrap();
    idx.remove_missing(&src("s1"), &["keep".to_owned()])
        .await
        .unwrap();
    assert_eq!(idx.search(&query("Keep")).await.unwrap().len(), 1);
    assert!(idx.search(&query("Drop")).await.unwrap().is_empty());
}

#[tokio::test]
async fn remove_source_clears_fts() {
    let (_dir, idx) = make().await;
    idx.upsert(&[item("s1", "abc", "Movie.2020.mkv", false)])
        .await
        .unwrap();
    idx.remove_source(&src("s1")).await.unwrap();
    assert!(!idx.has_items(&src("s1")).await.unwrap());
    assert!(idx.search(&query("Movie")).await.unwrap().is_empty());
}

#[tokio::test]
async fn has_items_reflects_state() {
    let (_dir, idx) = make().await;
    assert!(!idx.has_items(&src("s1")).await.unwrap());
    idx.upsert(&[item("s1", "x", "X.mkv", false)])
        .await
        .unwrap();
    assert!(idx.has_items(&src("s1")).await.unwrap());
}

// B-FSH-01: a failed crawl never calls remove_missing so old items survive.
#[tokio::test]
async fn failed_source_keeps_items_without_remove_missing() {
    let (_dir, idx) = make().await;
    idx.upsert(&[item("s1", "old", "OldMovie.mkv", false)])
        .await
        .unwrap();
    // Simulate a failed crawl: no remove_missing call.
    let hits = idx.search(&query("OldMovie")).await.unwrap();
    assert_eq!(hits.len(), 1, "old items survive a failed crawl");
}

#[tokio::test]
async fn two_sources_do_not_interfere() {
    let (_dir, idx) = make().await;
    idx.upsert(&[item("s1", "a", "Alpha.mkv", false)])
        .await
        .unwrap();
    idx.upsert(&[item("s2", "b", "Beta.mkv", false)])
        .await
        .unwrap();
    idx.remove_source(&src("s1")).await.unwrap();
    assert!(idx.search(&query("Alpha")).await.unwrap().is_empty());
    assert_eq!(idx.search(&query("Beta")).await.unwrap().len(), 1);
}

#[tokio::test]
async fn punctuated_queries_and_folder_crowding_do_not_drop_file_hits() {
    let (_dir, idx) = make().await;
    idx.upsert(&[
        item("s1", "f1", "Stand by Me Doraemon (Folder)", true),
        item("s1", "f2", "Spider-Man: No Way Home (Folder)", true),
        item(
            "s1",
            "m1",
            "Stand.by.Me.Doraemon.2014.1080p.BluRay.mkv",
            false,
        ),
        item(
            "s1",
            "m2",
            "Spider-Man.No.Way.Home.2021.2160p.WEB-DL.mkv",
            false,
        ),
    ])
    .await
    .unwrap();

    // Limit 1 must still return the file, never the folder.
    let mut doraemon_q = query("Doraemon: Stand by Me 2014");
    doraemon_q.limit = 1;
    let doraemon_hits = idx.search(&doraemon_q).await.unwrap();
    assert_eq!(doraemon_hits.len(), 1);
    assert_eq!(doraemon_hits[0].item.source_item_id, "m1");

    // Hyphen + colon + apostrophe tokens must not trigger FTS5 syntax errors.
    let spider_hits = idx
        .search(&query("Spider-Man: No Way Home 2021"))
        .await
        .unwrap();
    assert_eq!(spider_hits.len(), 1);
    assert_eq!(spider_hits[0].item.source_item_id, "m2");
}
