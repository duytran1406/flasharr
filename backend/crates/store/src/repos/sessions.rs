//! Login sessions. Only token hashes are stored.

use async_trait::async_trait;
use flasharr_core::{
    domain::{CoreError, Timestamp},
    ports::{SessionRecord, SessionRepo},
};
use rusqlite::{params, OptionalExtension, Row};

use crate::Store;

/// [`SessionRepo`] over the `sessions` table.
#[derive(Clone, Debug)]
pub struct SqliteSessionRepo {
    store: Store,
}

impl SqliteSessionRepo {
    pub fn new(store: Store) -> Self {
        Self { store }
    }
}

fn session_from_row(row: &Row<'_>) -> rusqlite::Result<SessionRecord> {
    Ok(SessionRecord {
        token_hash: row.get(0)?,
        user_id: row.get(1)?,
        created_at: Timestamp(row.get(2)?),
        last_seen_at: Timestamp(row.get(3)?),
        expires_at: Timestamp(row.get(4)?),
    })
}

#[async_trait]
impl SessionRepo for SqliteSessionRepo {
    async fn insert(&self, session: &SessionRecord) -> Result<(), CoreError> {
        let session = session.clone();
        self.store
            .run(move |conn| {
                conn.execute(
                    "INSERT INTO sessions (token_hash, user_id, created_at, last_seen_at, expires_at)
                     VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![
                        session.token_hash,
                        session.user_id,
                        session.created_at.millis(),
                        session.last_seen_at.millis(),
                        session.expires_at.millis()
                    ],
                )?;
                Ok(())
            })
            .await
    }

    async fn find(&self, token_hash: &str) -> Result<Option<SessionRecord>, CoreError> {
        let token_hash = token_hash.to_owned();
        self.store
            .run(move |conn| {
                Ok(conn
                    .query_row(
                        "SELECT token_hash, user_id, created_at, last_seen_at, expires_at
                         FROM sessions WHERE token_hash = ?1",
                        [token_hash],
                        session_from_row,
                    )
                    .optional()?)
            })
            .await
    }

    async fn touch(&self, token_hash: &str, at: Timestamp) -> Result<(), CoreError> {
        let token_hash = token_hash.to_owned();
        self.store
            .run(move |conn| {
                conn.execute(
                    "UPDATE sessions SET last_seen_at = ?1 WHERE token_hash = ?2",
                    params![at.millis(), token_hash],
                )?;
                Ok(())
            })
            .await
    }

    async fn delete(&self, token_hash: &str) -> Result<(), CoreError> {
        let token_hash = token_hash.to_owned();
        self.store
            .run(move |conn| {
                conn.execute("DELETE FROM sessions WHERE token_hash = ?1", [token_hash])?;
                Ok(())
            })
            .await
    }

    async fn delete_for_user(&self, user_id: i64) -> Result<(), CoreError> {
        self.store
            .run(move |conn| {
                conn.execute("DELETE FROM sessions WHERE user_id = ?1", [user_id])?;
                Ok(())
            })
            .await
    }

    async fn delete_expired(&self, now: Timestamp) -> Result<u64, CoreError> {
        let removed = self
            .store
            .run(move |conn| {
                Ok(conn.execute(
                    "DELETE FROM sessions WHERE expires_at <= ?1",
                    [now.millis()],
                )?)
            })
            .await?;
        Ok(u64::try_from(removed).unwrap_or(u64::MAX))
    }
}

#[cfg(test)]
mod tests {
    use flasharr_core::ports::{NewUser, UserRepo, UserRole};

    use super::*;
    use crate::{repos::test_store, SqliteUserRepo};

    async fn user(store: &Store) -> i64 {
        let users = SqliteUserRepo::new(store.clone());
        let new = NewUser {
            username: "admin".into(),
            password_hash: "h".into(),
            role: UserRole::Admin,
        };
        users.create_first(&new, Timestamp(0)).await.unwrap().id
    }

    fn session(token: &str, user_id: i64, expires: i64) -> SessionRecord {
        SessionRecord {
            token_hash: token.into(),
            user_id,
            created_at: Timestamp(1),
            last_seen_at: Timestamp(1),
            expires_at: Timestamp(expires),
        }
    }

    #[tokio::test]
    async fn insert_find_touch_delete() {
        let (_dir, store) = test_store().await;
        let user_id = user(&store).await;
        let repo = SqliteSessionRepo::new(store);
        repo.insert(&session("t1", user_id, 100)).await.unwrap();
        repo.touch("t1", Timestamp(50)).await.unwrap();
        let found = repo.find("t1").await.unwrap().unwrap();
        assert_eq!(found.last_seen_at, Timestamp(50));
        assert_eq!(found.expires_at, Timestamp(100));
        repo.delete("t1").await.unwrap();
        assert_eq!(repo.find("t1").await.unwrap(), None);
    }

    #[tokio::test]
    async fn delete_expired_counts_and_keeps_live_sessions() {
        let (_dir, store) = test_store().await;
        let user_id = user(&store).await;
        let repo = SqliteSessionRepo::new(store);
        for (token, expires) in [("old1", 10), ("old2", 20), ("live", 1_000)] {
            repo.insert(&session(token, user_id, expires))
                .await
                .unwrap();
        }
        assert_eq!(repo.delete_expired(Timestamp(20)).await.unwrap(), 2);
        assert!(repo.find("live").await.unwrap().is_some());
        assert_eq!(repo.delete_expired(Timestamp(20)).await.unwrap(), 0);
    }

    #[tokio::test]
    async fn delete_for_user_and_foreign_key() {
        let (_dir, store) = test_store().await;
        let user_id = user(&store).await;
        let repo = SqliteSessionRepo::new(store);
        repo.insert(&session("a", user_id, 100)).await.unwrap();
        repo.insert(&session("b", user_id, 100)).await.unwrap();
        repo.delete_for_user(user_id).await.unwrap();
        assert_eq!(repo.find("a").await.unwrap(), None);
        assert!(repo.insert(&session("c", user_id + 99, 100)).await.is_err());
    }
}
