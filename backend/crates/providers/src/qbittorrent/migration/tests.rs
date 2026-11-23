//! Tests for the records-only migration reader (M11 T-C).

use std::time::Duration;

use axum::{routing::get, Json, Router};
use flasharr_core::{
    domain::{ids::ClientId, Timestamp},
    ports::Secret,
    testing::InMemoryAcquisitionRepo,
};
use tokio::net::TcpListener;

use super::*;
use crate::qbittorrent::{
    client::QBitClient,
    mirror::Mirror,
    models::Torrent,
    sync::{Intervals, QBitSync},
};

const FIXTURE: &str = include_str!("../../../tests/fixtures/qbittorrent/torrents.json");

async fn fake_qbit(list: Vec<serde_json::Value>) -> (String, tokio::task::JoinHandle<()>) {
    let app = Router::new().route(
        "/api/v2/torrents/info",
        get(|| async move { Json(list.clone()) }),
    );
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let task = tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    (format!("http://{addr}"), task)
}

fn sync_at(base: &str) -> Arc<QBitSync> {
    let id = ClientId::new("qbit-1").unwrap();
    let http = Arc::new(QBitClient::with_api_key(base, Secret::new("test-key")).unwrap());
    let mirror = Arc::new(tokio::sync::Mutex::new(Mirror::new(id)));
    Arc::new(QBitSync::new(
        http,
        mirror,
        Intervals::new(Duration::from_secs(2), Duration::from_secs(2)),
    ))
}

#[tokio::test]
async fn fixture_maps_to_acquisition_rows_and_rerun_is_idempotent() {
    let list: Vec<serde_json::Value> = serde_json::from_str(FIXTURE).unwrap();
    let (base, server) = fake_qbit(list).await;
    let sync = sync_at(&base);
    let torrents = sync.client().torrents().await.unwrap();
    assert_eq!(torrents.len(), 4);

    let (rows, skipped) = rows_for(
        &torrents,
        &sync.client_id().await,
        Timestamp(1_900_000_000_000),
    );
    // The fourth torrent is user-added and untagged, so it stays on the
    // torrents page only.
    assert_eq!(skipped, 1);
    assert_eq!(rows.len(), 3);
    let records: Vec<_> = rows
        .iter()
        .map(|row| (row.id.as_str(), row.state, row.title.as_str()))
        .collect();
    assert!(records.contains(&(
        "01HZZDONE",
        AcquisitionState::Completed,
        "The.Movie.2024.1080p.WEB-DL"
    )));
    // A completed row keeps no job id, and its hash's upper-case lettering is
    // irrelevant there; an in-flight one keeps the reported case.
    assert_eq!(
        rows.iter()
            .find(|row| row.title == "The.Documentary.2019.720p")
            .map(|row| row.state),
        Some(AcquisitionState::Failed)
    );
    let active = rows
        .iter()
        .find(|row| row.title == "Still.Running.2025.2160p")
        .unwrap();
    assert_eq!(active.state, AcquisitionState::Downloading);
    assert_eq!(active.created_at, Timestamp(1_700_002_000_000));
    // The reported case is kept: client events match on the exact string.
    assert_eq!(
        active
            .plan
            .current()
            .and_then(|step| step.remote_id.as_deref()),
        Some("FfEeDdCcBbAa99887766554433221100FfEeDdCc")
    );

    let repo = InMemoryAcquisitionRepo::new();
    let report = import(&repo, rows).await.unwrap();
    assert_eq!(report.imported, 3);
    let again = rows_for(
        &torrents,
        &sync.client_id().await,
        Timestamp(1_900_000_000_000),
    )
    .0;
    let report = import(&repo, again).await.unwrap();
    assert_eq!(report.existing, 3);
    assert_eq!(report.imported, 0);
    assert_eq!(
        repo.list(
            &Default::default(),
            &flasharr_core::ports::PageRequest {
                limit: 100,
                cursor: None
            }
        )
        .await
        .unwrap()
        .0
        .len(),
        3
    );
    server.abort();
}

#[tokio::test]
async fn untagged_torrents_are_not_imported() {
    let torrent = Torrent {
        hash: "aa00bb11cc22dd33ee44ff556677889900aabbc".into(),
        name: "User.Added.By.Hand.mkv".into(),
        tags: "linux-iso".into(),
        ..Default::default()
    };
    let (rows, skipped) = rows_for(
        std::slice::from_ref(&torrent),
        &ClientId::new("qbit").unwrap(),
        Timestamp(1),
    );
    assert!(rows.is_empty());
    assert_eq!(skipped, 1);
}

#[test]
fn a_malformed_hash_is_skipped_not_guessed() {
    let torrent = Torrent {
        hash: "not-a-hash".into(),
        tags: "flasharr".into(),
        ..Default::default()
    };
    let (rows, skipped) = rows_for(
        std::slice::from_ref(&torrent),
        &ClientId::new("qbit").unwrap(),
        Timestamp(1),
    );
    assert!(rows.is_empty());
    assert_eq!(skipped, 1);
}

/// End to end: a stored qBittorrent instance points at the fake, the registry
/// builds it, and the migration run writes the records.
#[tokio::test]
async fn run_reads_every_configured_instance() {
    use flasharr_core::ports::SecretStore;
    use flasharr_core::{
        app::registry::Registry,
        ports::{PluginInstanceRecord, PluginInstanceRepo},
        testing::{InMemoryPluginInstanceRepo, InMemorySecretStore},
    };

    let list: Vec<serde_json::Value> = serde_json::from_str(FIXTURE).unwrap();
    let (base, server) = fake_qbit(list).await;
    let records = Arc::new(InMemoryPluginInstanceRepo::new());
    let secrets = Arc::new(InMemorySecretStore::new());
    records
        .upsert(&PluginInstanceRecord {
            id: "qbit-1".into(),
            plugin: super::super::PLUGIN.into(),
            name: "qBittorrent".into(),
            enabled: true,
            settings_json: serde_json::json!({ "url": base }).to_string(),
            created_at: Timestamp(1),
            updated_at: Timestamp(1),
        })
        .await
        .unwrap();
    secrets
        .put("qbit-1", "api_key", &Secret::new("pw"))
        .await
        .unwrap();
    let registry = Registry::new(vec![crate::qbittorrent::descriptor()], records, secrets);
    registry.load_all().await.unwrap();

    let repo = Arc::new(InMemoryAcquisitionRepo::new());
    let clock: Arc<dyn flasharr_core::ports::Clock> = Arc::new(
        flasharr_core::testing::FakeClock::new(Timestamp(1_900_000_000_000)),
    );
    let report = run(&registry, repo, clock).await.unwrap();
    assert_eq!(report.imported, 3);
    assert_eq!(report.skipped, 1);
    assert_eq!(report.failed, 0);
    server.abort();
}
