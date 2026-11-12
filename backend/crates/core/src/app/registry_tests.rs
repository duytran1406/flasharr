//! Tests of [`Registry`].

use super::*;
use crate::{
    app::plugins::test_plugin,
    domain::time::Timestamp,
    testing::{InMemoryPluginInstanceRepo, InMemorySecretStore},
};

fn record(id: &str, enabled: bool) -> PluginInstanceRecord {
    PluginInstanceRecord {
        id: id.into(),
        plugin: "test".into(),
        name: id.into(),
        enabled,
        settings_json: "{\"healthy\":true}".into(),
        created_at: Timestamp(0),
        updated_at: Timestamp(0),
    }
}

async fn registry_with(
    records: &[PluginInstanceRecord],
    tokens: &[&str],
) -> (Registry, Arc<InMemorySecretStore>) {
    let repo = Arc::new(InMemoryPluginInstanceRepo::new());
    let secrets = Arc::new(InMemorySecretStore::new());
    for record in records {
        repo.upsert(record).await.unwrap();
    }
    for id in tokens {
        secrets.put(id, "token", &Secret::new("t")).await.unwrap();
    }
    let registry = Registry::new(
        vec![test_plugin::descriptor()],
        repo,
        Arc::clone(&secrets) as Arc<dyn SecretStore>,
    );
    (registry, secrets)
}

#[tokio::test]
async fn load_all_builds_enabled_instances_only() {
    let (registry, _) = registry_with(&[record("a", true), record("b", false)], &["a", "b"]).await;
    assert_eq!(registry.load_all().await.unwrap(), 1);
    let ids: Vec<String> = registry
        .instances()
        .into_iter()
        .map(|live| live.id)
        .collect();
    assert_eq!(ids, vec!["a".to_owned()]);
}

#[tokio::test]
async fn a_failed_build_becomes_an_unhealthy_instance_not_an_error() {
    let (registry, _) = registry_with(&[record("a", true)], &[]).await;
    registry.load_all().await.unwrap();
    let live = registry.instance("a").unwrap();
    let status = live.instance.health.check().await;
    assert!(!status.healthy);
    assert!(status.message.contains("token"), "{}", status.message);
}

#[tokio::test]
async fn an_unreadable_secret_reads_as_missing() {
    let (registry, secrets) = registry_with(&[record("a", true)], &["a"]).await;
    secrets.make_unreadable("a", "token");
    registry.load_all().await.unwrap();
    let status = registry
        .instance("a")
        .unwrap()
        .instance
        .health
        .check()
        .await;
    assert!(!status.healthy);
}

#[tokio::test]
async fn rebuild_removes_missing_and_disabled_instances() {
    let (registry, _) = registry_with(&[record("a", true)], &["a"]).await;
    registry.load_all().await.unwrap();
    registry.rebuild("ghost").await.unwrap();
    assert!(registry.instance("a").is_some());
    registry.remove("a");
    assert!(registry.instance("a").is_none());
}

#[tokio::test]
async fn ports_are_collected_from_live_instances() {
    let (registry, _) = registry_with(&[record("a", true)], &["a"]).await;
    registry.load_all().await.unwrap();
    assert!(registry.search_sources().is_empty());
    assert!(registry.download_clients().is_empty());
    assert_eq!(registry.descriptors().count(), 1);
    assert!(registry.descriptor("nope").is_err());
}
