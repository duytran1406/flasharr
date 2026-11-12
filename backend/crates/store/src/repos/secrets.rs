//! Encrypted secrets (`adr/0006`).

use std::sync::Arc;

use async_trait::async_trait;
use flasharr_core::{
    domain::CoreError,
    ports::{Secret, SecretStore},
};
use rusqlite::{params, OptionalExtension};

use crate::{pool::now, SecretKey, Store};

/// [`SecretStore`] over the `secrets` table, encrypted with AES-256-GCM.
#[derive(Clone, Debug)]
pub struct SqliteSecretStore {
    store: Store,
    key: Arc<SecretKey>,
}

impl SqliteSecretStore {
    pub fn new(store: Store, key: SecretKey) -> Self {
        Self {
            store,
            key: Arc::new(key),
        }
    }
}

#[async_trait]
impl SecretStore for SqliteSecretStore {
    async fn put(&self, scope: &str, name: &str, value: &Secret) -> Result<(), CoreError> {
        let (nonce, ciphertext) = self.key.encrypt(scope, name, value.expose().as_bytes())?;
        let (scope, name) = (scope.to_owned(), name.to_owned());
        self.store
            .run(move |conn| {
                conn.execute(
                    "INSERT INTO secrets (scope, name, nonce, ciphertext, updated_at)
                     VALUES (?1, ?2, ?3, ?4, ?5)
                     ON CONFLICT (scope, name) DO UPDATE SET nonce = excluded.nonce,
                         ciphertext = excluded.ciphertext, updated_at = excluded.updated_at",
                    params![scope, name, nonce, ciphertext, now().millis()],
                )?;
                Ok(())
            })
            .await
    }

    async fn get(&self, scope: &str, name: &str) -> Result<Option<Secret>, CoreError> {
        let (owned_scope, owned_name) = (scope.to_owned(), name.to_owned());
        let row: Option<(Vec<u8>, Vec<u8>)> = self
            .store
            .run(move |conn| {
                Ok(conn
                    .query_row(
                        "SELECT nonce, ciphertext FROM secrets WHERE scope = ?1 AND name = ?2",
                        [owned_scope, owned_name],
                        |row| Ok((row.get(0)?, row.get(1)?)),
                    )
                    .optional()?)
            })
            .await?;
        let Some((nonce, ciphertext)) = row else {
            return Ok(None);
        };
        let plain = self
            .key
            .decrypt(scope, name, &nonce, &ciphertext)
            .and_then(|bytes| String::from_utf8(bytes).ok());
        if plain.is_none() {
            tracing::warn!(
                scope,
                name,
                "a stored secret could not be decrypted; treating it as not set"
            );
        }
        Ok(plain.map(Secret::new))
    }

    async fn is_set(&self, scope: &str, name: &str) -> Result<bool, CoreError> {
        Ok(self.get(scope, name).await?.is_some())
    }

    async fn delete(&self, scope: &str, name: &str) -> Result<(), CoreError> {
        let (scope, name) = (scope.to_owned(), name.to_owned());
        self.store
            .run(move |conn| {
                conn.execute(
                    "DELETE FROM secrets WHERE scope = ?1 AND name = ?2",
                    [scope, name],
                )?;
                Ok(())
            })
            .await
    }

    async fn delete_scope(&self, scope: &str) -> Result<(), CoreError> {
        let scope = scope.to_owned();
        self.store
            .run(move |conn| {
                conn.execute("DELETE FROM secrets WHERE scope = ?1", [scope])?;
                Ok(())
            })
            .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::repos::test_store;

    fn secrets(store: &Store, byte: u8) -> SqliteSecretStore {
        SqliteSecretStore::new(store.clone(), SecretKey::from_bytes([byte; 32]))
    }

    async fn raw(store: &Store, scope: &str, name: &str) -> (Vec<u8>, Vec<u8>) {
        let (scope, name) = (scope.to_owned(), name.to_owned());
        store
            .run(move |conn| {
                Ok(conn.query_row(
                    "SELECT nonce, ciphertext FROM secrets WHERE scope = ?1 AND name = ?2",
                    [scope, name],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )?)
            })
            .await
            .unwrap()
    }

    #[tokio::test]
    async fn round_trip_and_the_value_is_not_stored_in_plaintext() {
        let (_dir, store) = test_store().await;
        let repo = secrets(&store, 1);
        repo.put("qbit-1", "password", &Secret::new("hunter2"))
            .await
            .unwrap();
        assert_eq!(
            repo.get("qbit-1", "password")
                .await
                .unwrap()
                .unwrap()
                .expose(),
            "hunter2"
        );
        assert!(repo.is_set("qbit-1", "password").await.unwrap());
        assert!(!repo.is_set("qbit-1", "other").await.unwrap());
        let (_, ciphertext) = raw(&store, "qbit-1", "password").await;
        assert!(!ciphertext.windows(7).any(|window| window == b"hunter2"));
    }

    #[tokio::test]
    async fn a_wrong_key_reads_none() {
        let (_dir, store) = test_store().await;
        secrets(&store, 1)
            .put("s", "n", &Secret::new("v"))
            .await
            .unwrap();
        let other = secrets(&store, 2);
        assert_eq!(other.get("s", "n").await.unwrap(), None);
        assert!(!other.is_set("s", "n").await.unwrap());
    }

    #[tokio::test]
    async fn tampered_ciphertext_reads_none() {
        let (_dir, store) = test_store().await;
        let repo = secrets(&store, 1);
        repo.put("s", "n", &Secret::new("value")).await.unwrap();
        store
            .run(|conn| {
                let (mut bytes,): (Vec<u8>,) = conn.query_row(
                    "SELECT ciphertext FROM secrets WHERE scope = 's' AND name = 'n'",
                    [],
                    |row| Ok((row.get(0)?,)),
                )?;
                bytes[0] ^= 1;
                conn.execute("UPDATE secrets SET ciphertext = ?1", [bytes])?;
                Ok(())
            })
            .await
            .unwrap();
        assert_eq!(repo.get("s", "n").await.unwrap(), None);
    }

    #[tokio::test]
    async fn a_ciphertext_moved_to_another_scope_reads_none() {
        let (_dir, store) = test_store().await;
        let repo = secrets(&store, 1);
        repo.put("victim", "password", &Secret::new("v"))
            .await
            .unwrap();
        store
            .run(|conn| {
                conn.execute(
                    "INSERT INTO secrets (scope, name, nonce, ciphertext, updated_at)
                     SELECT 'attacker', name, nonce, ciphertext, updated_at
                     FROM secrets WHERE scope = 'victim'",
                    [],
                )?;
                Ok(())
            })
            .await
            .unwrap();
        assert_eq!(repo.get("attacker", "password").await.unwrap(), None);
        assert!(repo.get("victim", "password").await.unwrap().is_some());
    }

    #[tokio::test]
    async fn delete_and_delete_scope() {
        let (_dir, store) = test_store().await;
        let repo = secrets(&store, 1);
        for (scope, name) in [("a", "x"), ("a", "y"), ("b", "x")] {
            repo.put(scope, name, &Secret::new("v")).await.unwrap();
        }
        repo.delete("a", "x").await.unwrap();
        repo.delete("a", "missing").await.unwrap();
        assert!(!repo.is_set("a", "x").await.unwrap());
        repo.delete_scope("a").await.unwrap();
        assert!(!repo.is_set("a", "y").await.unwrap());
        assert!(repo.is_set("b", "x").await.unwrap());
    }
}
