//! In-memory settings, secrets and plugin instances.

use std::{
    collections::{BTreeMap, HashMap},
    sync::Mutex,
};

use async_trait::async_trait;

use crate::{
    domain::CoreError,
    ports::{PluginInstanceRecord, PluginInstanceRepo, Secret, SecretStore, SettingsRepo},
};

use super::script::lock;

/// Settings sections as JSON text.
#[derive(Default)]
pub struct InMemorySettingsRepo {
    sections: Mutex<HashMap<String, String>>,
}

impl InMemorySettingsRepo {
    pub fn new() -> Self {
        Self::default()
    }
}

#[async_trait]
impl SettingsRepo for InMemorySettingsRepo {
    async fn get(&self, section: &str) -> Result<Option<String>, CoreError> {
        Ok(lock(&self.sections).get(section).cloned())
    }

    async fn put(&self, section: &str, json: &str) -> Result<(), CoreError> {
        lock(&self.sections).insert(section.to_owned(), json.to_owned());
        Ok(())
    }
}

/// Secrets by scope and name. Not encrypted: it never leaves the test process.
///
/// [`InMemorySecretStore::make_unreadable`] simulates a value that can no
/// longer be decrypted: `get` then reads `None`, as the contract requires.
#[derive(Default)]
pub struct InMemorySecretStore {
    values: Mutex<BTreeMap<(String, String), Option<Secret>>>,
}

impl InMemorySecretStore {
    pub fn new() -> Self {
        Self::default()
    }

    /// Keeps the entry but makes its value unreadable, like a lost key would.
    pub fn make_unreadable(&self, scope: &str, name: &str) {
        if let Some(value) = lock(&self.values).get_mut(&(scope.to_owned(), name.to_owned())) {
            *value = None;
        }
    }
}

fn key(scope: &str, name: &str) -> (String, String) {
    (scope.to_owned(), name.to_owned())
}

#[async_trait]
impl SecretStore for InMemorySecretStore {
    async fn put(&self, scope: &str, name: &str, value: &Secret) -> Result<(), CoreError> {
        lock(&self.values).insert(key(scope, name), Some(value.clone()));
        Ok(())
    }

    async fn get(&self, scope: &str, name: &str) -> Result<Option<Secret>, CoreError> {
        Ok(lock(&self.values).get(&key(scope, name)).cloned().flatten())
    }

    async fn is_set(&self, scope: &str, name: &str) -> Result<bool, CoreError> {
        Ok(lock(&self.values).contains_key(&key(scope, name)))
    }

    async fn delete(&self, scope: &str, name: &str) -> Result<(), CoreError> {
        lock(&self.values).remove(&key(scope, name));
        Ok(())
    }

    async fn delete_scope(&self, scope: &str) -> Result<(), CoreError> {
        lock(&self.values).retain(|(entry_scope, _), _| entry_scope != scope);
        Ok(())
    }
}

/// Plugin instances by id. `list` returns them by creation time, then id.
#[derive(Default)]
pub struct InMemoryPluginInstanceRepo {
    records: Mutex<BTreeMap<String, PluginInstanceRecord>>,
}

impl InMemoryPluginInstanceRepo {
    pub fn new() -> Self {
        Self::default()
    }
}

#[async_trait]
impl PluginInstanceRepo for InMemoryPluginInstanceRepo {
    async fn list(&self) -> Result<Vec<PluginInstanceRecord>, CoreError> {
        let mut all: Vec<PluginInstanceRecord> = lock(&self.records).values().cloned().collect();
        all.sort_by(|a, b| {
            a.created_at
                .cmp(&b.created_at)
                .then_with(|| a.id.cmp(&b.id))
        });
        Ok(all)
    }

    async fn get(&self, id: &str) -> Result<Option<PluginInstanceRecord>, CoreError> {
        Ok(lock(&self.records).get(id).cloned())
    }

    async fn upsert(&self, record: &PluginInstanceRecord) -> Result<(), CoreError> {
        lock(&self.records).insert(record.id.clone(), record.clone());
        Ok(())
    }

    async fn delete(&self, id: &str) -> Result<(), CoreError> {
        lock(&self.records).remove(id);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::time::Timestamp;

    #[tokio::test]
    async fn settings_round_trip_by_section() {
        let repo = InMemorySettingsRepo::new();
        assert_eq!(repo.get("general").await.unwrap(), None);
        repo.put("general", r#"{"a":1}"#).await.unwrap();
        repo.put("general", r#"{"a":2}"#).await.unwrap();
        assert_eq!(
            repo.get("general").await.unwrap().as_deref(),
            Some(r#"{"a":2}"#)
        );
    }

    #[tokio::test]
    async fn secrets_delete_by_name_and_by_scope() {
        let store = InMemorySecretStore::new();
        store
            .put("qbit-1", "password", &Secret::new("p1"))
            .await
            .unwrap();
        store
            .put("qbit-1", "api_key", &Secret::new("k1"))
            .await
            .unwrap();
        store
            .put("qbit-2", "password", &Secret::new("p2"))
            .await
            .unwrap();
        assert_eq!(
            store.get("qbit-1", "password").await.unwrap(),
            Some(Secret::new("p1"))
        );

        store.delete("qbit-1", "api_key").await.unwrap();
        store.delete("qbit-1", "api_key").await.unwrap();
        assert!(!store.is_set("qbit-1", "api_key").await.unwrap());

        store.delete_scope("qbit-1").await.unwrap();
        assert!(!store.is_set("qbit-1", "password").await.unwrap());
        assert!(
            store.is_set("qbit-2", "password").await.unwrap(),
            "other scopes stay"
        );
    }

    #[tokio::test]
    async fn an_unreadable_secret_reads_as_none() {
        let store = InMemorySecretStore::new();
        store
            .put("auth", "api_key", &Secret::new("k"))
            .await
            .unwrap();
        store.make_unreadable("auth", "api_key");
        assert_eq!(store.get("auth", "api_key").await.unwrap(), None);
    }

    #[tokio::test]
    async fn plugin_instances_upsert_list_and_delete() {
        let repo = InMemoryPluginInstanceRepo::new();
        let record = |id: &str, created: i64| PluginInstanceRecord {
            id: id.into(),
            plugin: "qbittorrent".into(),
            name: id.into(),
            enabled: true,
            settings_json: "{}".into(),
            created_at: Timestamp(created),
            updated_at: Timestamp(created),
        };
        repo.upsert(&record("b", 2)).await.unwrap();
        repo.upsert(&record("a", 5)).await.unwrap();
        let renamed = PluginInstanceRecord {
            name: "main".into(),
            ..record("b", 2)
        };
        repo.upsert(&renamed).await.unwrap();
        let ids: Vec<String> = repo
            .list()
            .await
            .unwrap()
            .into_iter()
            .map(|r| r.id)
            .collect();
        assert_eq!(ids, ["b", "a"]);
        assert_eq!(repo.get("b").await.unwrap().unwrap().name, "main");
        repo.delete("b").await.unwrap();
        repo.delete("b").await.unwrap();
        assert_eq!(repo.list().await.unwrap().len(), 1);
    }
}
