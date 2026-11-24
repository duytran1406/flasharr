//! Configured plugin instances (`adr/0007`).

use async_trait::async_trait;
use flasharr_core::{
    domain::{CoreError, Timestamp},
    ports::{PluginInstanceRecord, PluginInstanceRepo},
};
use rusqlite::{params, OptionalExtension, Row};

use crate::Store;

const COLUMNS: &str = "id, plugin, name, enabled, settings_json, created_at, updated_at";

/// [`PluginInstanceRepo`] over the `plugin_instances` table.
#[derive(Clone, Debug)]
pub struct SqlitePluginInstanceRepo {
    store: Store,
}

impl SqlitePluginInstanceRepo {
    pub fn new(store: Store) -> Self {
        Self { store }
    }
}

fn instance_from_row(row: &Row<'_>) -> rusqlite::Result<PluginInstanceRecord> {
    Ok(PluginInstanceRecord {
        id: row.get(0)?,
        plugin: row.get(1)?,
        name: row.get(2)?,
        enabled: row.get::<_, i64>(3)? != 0,
        settings_json: row.get(4)?,
        created_at: Timestamp(row.get(5)?),
        updated_at: Timestamp(row.get(6)?),
    })
}

#[async_trait]
impl PluginInstanceRepo for SqlitePluginInstanceRepo {
    async fn list(&self) -> Result<Vec<PluginInstanceRecord>, CoreError> {
        self.store
            .run(|conn| {
                let sql =
                    format!("SELECT {COLUMNS} FROM plugin_instances ORDER BY plugin, name, id");
                let mut statement = conn.prepare(&sql)?;
                let rows = statement.query_map([], instance_from_row)?;
                Ok(rows.collect::<Result<Vec<_>, _>>()?)
            })
            .await
    }

    async fn get(&self, id: &str) -> Result<Option<PluginInstanceRecord>, CoreError> {
        let id = id.to_owned();
        self.store
            .run(move |conn| {
                let sql = format!("SELECT {COLUMNS} FROM plugin_instances WHERE id = ?1");
                Ok(conn.query_row(&sql, [id], instance_from_row).optional()?)
            })
            .await
    }

    async fn upsert(&self, record: &PluginInstanceRecord) -> Result<(), CoreError> {
        let record = record.clone();
        self.store
            .run(move |conn| {
                conn.execute(
                    "INSERT INTO plugin_instances
                         (id, plugin, name, enabled, settings_json, created_at, updated_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
                     ON CONFLICT (id) DO UPDATE SET plugin = excluded.plugin,
                         name = excluded.name, enabled = excluded.enabled,
                         settings_json = excluded.settings_json,
                         updated_at = excluded.updated_at",
                    params![
                        record.id,
                        record.plugin,
                        record.name,
                        i64::from(record.enabled),
                        record.settings_json,
                        record.created_at.millis(),
                        record.updated_at.millis()
                    ],
                )?;
                Ok(())
            })
            .await
    }

    async fn delete(&self, id: &str) -> Result<(), CoreError> {
        let id = id.to_owned();
        self.store
            .run(move |conn| {
                conn.execute("DELETE FROM plugin_instances WHERE id = ?1", [id])?;
                Ok(())
            })
            .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::repos::test_store;

    fn record(id: &str, plugin: &str, at: i64) -> PluginInstanceRecord {
        PluginInstanceRecord {
            id: id.into(),
            plugin: plugin.into(),
            name: format!("{plugin} {id}"),
            enabled: true,
            settings_json: r#"{"url":"http://qbit:8080"}"#.into(),
            created_at: Timestamp(at),
            updated_at: Timestamp(at),
        }
    }

    #[tokio::test]
    async fn upsert_keeps_created_at_and_replaces_the_rest() {
        let (_dir, store) = test_store().await;
        let repo = SqlitePluginInstanceRepo::new(store);
        repo.upsert(&record("q1", "external-client", 10))
            .await
            .unwrap();
        let mut changed = record("q1", "external-client", 99);
        changed.enabled = false;
        changed.name = "renamed".into();
        repo.upsert(&changed).await.unwrap();
        let stored = repo.get("q1").await.unwrap().unwrap();
        assert_eq!(stored.created_at, Timestamp(10));
        assert_eq!(stored.updated_at, Timestamp(99));
        assert!(!stored.enabled);
        assert_eq!(stored.name, "renamed");
    }

    #[tokio::test]
    async fn list_is_ordered_and_delete_is_idempotent() {
        let (_dir, store) = test_store().await;
        let repo = SqlitePluginInstanceRepo::new(store);
        repo.upsert(&record("t1", "torbox", 1)).await.unwrap();
        repo.upsert(&record("q1", "external-client", 1))
            .await
            .unwrap();
        let plugins: Vec<String> = repo
            .list()
            .await
            .unwrap()
            .into_iter()
            .map(|item| item.plugin)
            .collect();
        assert_eq!(plugins, ["external-client", "torbox"]);
        repo.delete("q1").await.unwrap();
        repo.delete("q1").await.unwrap();
        assert_eq!(repo.get("q1").await.unwrap(), None);
        assert_eq!(repo.list().await.unwrap().len(), 1);
    }
}
