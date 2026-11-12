//! Settings sections as JSON text.

use async_trait::async_trait;
use flasharr_core::{domain::CoreError, ports::SettingsRepo};
use rusqlite::{params, OptionalExtension};

use crate::{pool::now, Store};

/// [`SettingsRepo`] over the `settings` table.
#[derive(Clone, Debug)]
pub struct SqliteSettingsRepo {
    store: Store,
}

impl SqliteSettingsRepo {
    pub fn new(store: Store) -> Self {
        Self { store }
    }
}

#[async_trait]
impl SettingsRepo for SqliteSettingsRepo {
    async fn get(&self, section: &str) -> Result<Option<String>, CoreError> {
        let section = section.to_owned();
        self.store
            .run(move |conn| {
                Ok(conn
                    .query_row(
                        "SELECT json FROM settings WHERE section = ?1",
                        [section],
                        |row| row.get(0),
                    )
                    .optional()?)
            })
            .await
    }

    async fn put(&self, section: &str, json: &str) -> Result<(), CoreError> {
        let (section, json) = (section.to_owned(), json.to_owned());
        self.store
            .run(move |conn| {
                conn.execute(
                    "INSERT INTO settings (section, json, updated_at) VALUES (?1, ?2, ?3)
                     ON CONFLICT (section) DO UPDATE SET json = excluded.json,
                                                         updated_at = excluded.updated_at",
                    params![section, json, now().millis()],
                )?;
                Ok(())
            })
            .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::repos::test_store;

    #[tokio::test]
    async fn put_then_get_and_overwrite() {
        let (_dir, store) = test_store().await;
        let repo = SqliteSettingsRepo::new(store);
        assert_eq!(repo.get("general").await.unwrap(), None);
        repo.put("general", r#"{"a":1}"#).await.unwrap();
        repo.put("general", r#"{"a":2}"#).await.unwrap();
        assert_eq!(
            repo.get("general").await.unwrap().as_deref(),
            Some(r#"{"a":2}"#)
        );
        assert_eq!(repo.get("other").await.unwrap(), None);
    }
}
