//! B-SEC-15: one source of truth for a provider key.
//!
//! The key of an instance comes from the instance's secret field when it is
//! set, else from the process key (`TMDB_API_KEY` / `TVDB_API_KEY`). There is
//! no third place. The health check names the source, so the settings screen
//! says where the key comes from. An instance with no key at all is refused
//! when it is built, with `Auth`.

// Test code: the workspace lints allow these only inside #[test] functions,
// but a fake server needs them in its helpers too.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

use flasharr_core::{
    app::plugins::{InstanceConfig, PluginFactory},
    domain::{CoreError, ErrorClass},
    ports::{
        api_key::{KeySource, ProcessKeyProvider},
        Secret,
    },
};
use serde_json::Map;

use flasharr_providers::{tmdb, tvdb};

mod common;
use common::{fake_tmdb, fake_tvdb};

/// Process keys the test sets, standing in for the environment.
#[derive(Default)]
struct FakeProcessKeys {
    keys: Mutex<HashMap<String, Secret>>,
}

impl FakeProcessKeys {
    fn set(&self, plugin: &str, key: &str) {
        self.keys
            .lock()
            .unwrap()
            .insert(plugin.to_owned(), Secret::new(key));
    }
}

impl ProcessKeyProvider for FakeProcessKeys {
    fn key(&self, plugin: &str) -> Result<Option<Secret>, CoreError> {
        Ok(self.keys.lock().unwrap().get(plugin).cloned())
    }
}

fn config_with_key(key: &str) -> InstanceConfig {
    let mut secrets = HashMap::new();
    secrets.insert("api_key".to_owned(), Secret::new(key));
    InstanceConfig {
        id: "instance-1".to_owned(),
        name: "TMDB".to_owned(),
        settings: Map::new(),
        secrets,
    }
}

fn config_without_key() -> InstanceConfig {
    InstanceConfig {
        id: "instance-1".to_owned(),
        name: "TMDB".to_owned(),
        settings: Map::new(),
        secrets: HashMap::new(),
    }
}

fn url(base: &str) -> Option<reqwest::Url> {
    reqwest::Url::parse(base).ok()
}

#[tokio::test]
async fn an_instance_key_wins_over_the_process_key() {
    let process = Arc::new(FakeProcessKeys::default());
    process.set("tmdb", "process-key");
    let base = fake_tmdb::start().await;
    let factory = tmdb::TmdbFactory {
        base: url(&base),
        cache: None,
        process_keys: Some(Arc::clone(&process) as Arc<dyn ProcessKeyProvider>),
    };
    // The fake accepts any key but "bad-key"; the instance key is the one
    // that must be used, so the health check names the instance source.
    let instance = factory.build(&config_with_key("instance-key")).unwrap();
    let status = instance.health.check().await;
    assert!(status.healthy, "the instance key works: {status:?}");
    assert!(
        status.message.contains("instance settings"),
        "the status names the source: {}",
        status.message
    );
}

#[tokio::test]
async fn the_process_key_is_used_when_the_instance_has_none() {
    let process = Arc::new(FakeProcessKeys::default());
    process.set("tmdb", "process-key");
    let base = fake_tmdb::start().await;
    let factory = tmdb::TmdbFactory {
        base: url(&base),
        cache: None,
        process_keys: Some(Arc::clone(&process) as Arc<dyn ProcessKeyProvider>),
    };
    let instance = factory.build(&config_without_key()).unwrap();
    let status = instance.health.check().await;
    assert!(status.healthy);
    assert!(
        status.message.contains("environment"),
        "the status names the source: {}",
        status.message
    );
}

#[tokio::test]
async fn an_instance_without_any_key_is_refused_with_auth() {
    let process = Arc::new(FakeProcessKeys::default());
    let base = fake_tmdb::start().await;
    let factory = tmdb::TmdbFactory {
        base: url(&base),
        cache: None,
        process_keys: Some(Arc::clone(&process) as Arc<dyn ProcessKeyProvider>),
    };
    let error = match factory.build(&config_without_key()) {
        Ok(_) => panic!("an instance without a key must not be built"),
        Err(error) => error,
    };
    assert_eq!(error.class(), &ErrorClass::Auth);
}

#[tokio::test]
async fn the_tvdb_key_works_the_same_way() {
    let process = Arc::new(FakeProcessKeys::default());
    process.set("tvdb", "process-key");
    let base = fake_tvdb::start().await;
    let factory = tvdb::TvdbFactory {
        base: url(&base),
        cache: None,
        process_keys: Some(Arc::clone(&process) as Arc<dyn ProcessKeyProvider>),
    };
    let instance = factory.build(&config_without_key()).unwrap();
    let status = instance.health.check().await;
    assert!(status.healthy, "{status:?}");
    assert!(status.message.contains("environment"), "{}", status.message);

    let instance = factory.build(&config_with_key("instance-key")).unwrap();
    let status = instance.health.check().await;
    assert!(
        status.message.contains("instance settings"),
        "{}",
        status.message
    );
}

/// The key source of the core ports is the one both providers use.
#[test]
fn the_key_source_has_two_values() {
    assert_eq!(format!("{:?}", KeySource::Instance), "Instance");
    assert_eq!(format!("{:?}", KeySource::Process), "Process");
}
