//! Users.

use async_trait::async_trait;
use flasharr_core::{
    domain::{CoreError, FieldError, Timestamp},
    ports::{NewUser, UserRecord, UserRepo, UserRole},
};
use rusqlite::{params, OptionalExtension, Row};

use crate::Store;

const COLUMNS: &str = "id, username, password_hash, role, created_at";

/// [`UserRepo`] over the `users` table.
#[derive(Clone, Debug)]
pub struct SqliteUserRepo {
    store: Store,
}

impl SqliteUserRepo {
    pub fn new(store: Store) -> Self {
        Self { store }
    }
}

fn user_from_row(row: &Row<'_>) -> rusqlite::Result<UserRecord> {
    let role_raw: String = row.get(3)?;
    Ok(UserRecord {
        id: row.get(0)?,
        username: row.get(1)?,
        password_hash: row.get(2)?,
        role: UserRole::parse_role(&role_raw),
        created_at: Timestamp(row.get(4)?),
    })
}

#[async_trait]
impl UserRepo for SqliteUserRepo {
    async fn count(&self) -> Result<u64, CoreError> {
        let count: i64 = self
            .store
            .run(|conn| Ok(conn.query_row("SELECT count(*) FROM users", [], |row| row.get(0))?))
            .await?;
        Ok(u64::try_from(count).unwrap_or(0))
    }

    async fn create_first(&self, user: &NewUser, now: Timestamp) -> Result<UserRecord, CoreError> {
        let user = user.clone();
        self.store
            .tx(move |tx| {
                let existing: i64 =
                    tx.query_row("SELECT count(*) FROM users", [], |row| row.get(0))?;
                if existing > 0 {
                    return Err(CoreError::invalid("a user already exists").into());
                }
                tx.execute(
                    "INSERT INTO users (username, password_hash, role, created_at) VALUES (?1, ?2, ?3, ?4)",
                    params![
                        user.username,
                        user.password_hash,
                        user.role.as_str(),
                        now.millis()
                    ],
                )?;
                Ok(UserRecord {
                    id: tx.last_insert_rowid(),
                    username: user.username,
                    password_hash: user.password_hash,
                    role: user.role,
                    created_at: now,
                })
            })
            .await
    }

    async fn create(&self, user: &NewUser, now: Timestamp) -> Result<UserRecord, CoreError> {
        let user = user.clone();
        self.store
            .tx(move |tx| {
                let exists: i64 = tx.query_row(
                    "SELECT count(*) FROM users WHERE username = ?1 COLLATE NOCASE",
                    params![user.username],
                    |row| row.get(0),
                )?;
                if exists > 0 {
                    return Err(CoreError::invalid_fields(
                        "Check the highlighted fields.",
                        vec![FieldError {
                            field: "username".into(),
                            message: "That username is already in use.".into(),
                        }],
                    )
                    .into());
                }
                tx.execute(
                    "INSERT INTO users (username, password_hash, role, created_at) VALUES (?1, ?2, ?3, ?4)",
                    params![
                        user.username,
                        user.password_hash,
                        user.role.as_str(),
                        now.millis()
                    ],
                )?;
                Ok(UserRecord {
                    id: tx.last_insert_rowid(),
                    username: user.username,
                    password_hash: user.password_hash,
                    role: user.role,
                    created_at: now,
                })
            })
            .await
    }

    async fn list(&self) -> Result<Vec<UserRecord>, CoreError> {
        self.store
            .run(|conn| {
                let sql = format!("SELECT {COLUMNS} FROM users ORDER BY id ASC");
                let mut stmt = conn.prepare(&sql)?;
                let rows = stmt.query_map([], user_from_row)?;
                Ok(rows.collect::<Result<Vec<_>, _>>()?)
            })
            .await
    }

    async fn find_by_username(&self, username: &str) -> Result<Option<UserRecord>, CoreError> {
        let username = username.to_owned();
        self.store
            .run(move |conn| {
                let sql = format!("SELECT {COLUMNS} FROM users WHERE username = ?1");
                Ok(conn.query_row(&sql, [username], user_from_row).optional()?)
            })
            .await
    }

    async fn get(&self, id: i64) -> Result<Option<UserRecord>, CoreError> {
        self.store
            .run(move |conn| {
                let sql = format!("SELECT {COLUMNS} FROM users WHERE id = ?1");
                Ok(conn.query_row(&sql, [id], user_from_row).optional()?)
            })
            .await
    }

    async fn set_password_hash(&self, id: i64, password_hash: &str) -> Result<(), CoreError> {
        let password_hash = password_hash.to_owned();
        self.store
            .run(move |conn| {
                let changed = conn.execute(
                    "UPDATE users SET password_hash = ?1 WHERE id = ?2",
                    params![password_hash, id],
                )?;
                if changed == 0 {
                    return Err(CoreError::not_found("no such user").into());
                }
                Ok(())
            })
            .await
    }

    async fn delete(&self, id: i64) -> Result<(), CoreError> {
        self.store
            .run(move |conn| {
                let changed = conn.execute("DELETE FROM users WHERE id = ?1", params![id])?;
                if changed == 0 {
                    return Err(CoreError::not_found("no such user").into());
                }
                Ok(())
            })
            .await
    }
}

#[cfg(test)]
mod tests {
    use flasharr_core::domain::ErrorClass;

    use super::*;
    use crate::repos::test_store;

    fn admin() -> NewUser {
        NewUser {
            username: "admin".into(),
            password_hash: "$argon2id$x".into(),
            role: UserRole::Admin,
        }
    }

    #[tokio::test]
    async fn create_first_refuses_a_second_user() {
        let (_dir, store) = test_store().await;
        let repo = SqliteUserRepo::new(store);
        assert_eq!(repo.count().await.unwrap(), 0);
        let user = repo.create_first(&admin(), Timestamp(5)).await.unwrap();
        assert_eq!(user.username, "admin");
        assert_eq!(user.role, UserRole::Admin);
        assert_eq!(repo.count().await.unwrap(), 1);
        let other = NewUser {
            username: "other".into(),
            password_hash: "h".into(),
            role: UserRole::Viewer,
        };
        let error = repo.create_first(&other, Timestamp(6)).await.unwrap_err();
        assert_eq!(error.class(), &ErrorClass::Invalid);
        assert_eq!(repo.count().await.unwrap(), 1);
    }

    #[tokio::test]
    async fn create_list_duplicate_and_delete_viewer() {
        let (_dir, store) = test_store().await;
        let repo = SqliteUserRepo::new(store);
        let a = repo.create_first(&admin(), Timestamp(5)).await.unwrap();
        let viewer = repo
            .create(
                &NewUser {
                    username: "guest".into(),
                    password_hash: "$argon2id$v".into(),
                    role: UserRole::Viewer,
                },
                Timestamp(10),
            )
            .await
            .unwrap();
        assert_eq!(viewer.role, UserRole::Viewer);

        let dup = repo
            .create(
                &NewUser {
                    username: "GUEST".into(),
                    password_hash: "$argon2id$v2".into(),
                    role: UserRole::Viewer,
                },
                Timestamp(11),
            )
            .await
            .unwrap_err();
        assert_eq!(dup.class(), &ErrorClass::Invalid);

        let all = repo.list().await.unwrap();
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].id, a.id);
        assert_eq!(all[1].id, viewer.id);

        repo.delete(viewer.id).await.unwrap();
        assert_eq!(repo.list().await.unwrap().len(), 1);
        assert_eq!(
            repo.delete(viewer.id).await.unwrap_err().class(),
            &ErrorClass::NotFound
        );
    }

    #[tokio::test]
    async fn racing_setups_create_exactly_one_user() {
        let (_dir, store) = test_store().await;
        let repo = SqliteUserRepo::new(store);
        let attempts = (0..8).map(|index| {
            let repo = repo.clone();
            tokio::spawn(async move {
                let user = NewUser {
                    username: format!("u{index}"),
                    password_hash: "h".into(),
                    role: UserRole::Admin,
                };
                repo.create_first(&user, Timestamp(index)).await
            })
        });
        let results = futures_results(attempts.collect()).await;
        assert_eq!(results.iter().filter(|result| result.is_ok()).count(), 1);
        assert_eq!(repo.count().await.unwrap(), 1);
    }

    async fn futures_results(
        handles: Vec<tokio::task::JoinHandle<Result<UserRecord, CoreError>>>,
    ) -> Vec<Result<UserRecord, CoreError>> {
        let mut results = Vec::new();
        for handle in handles {
            results.push(handle.await.unwrap());
        }
        results
    }

    #[tokio::test]
    async fn lookups_and_password_change() {
        let (_dir, store) = test_store().await;
        let repo = SqliteUserRepo::new(store);
        let user = repo.create_first(&admin(), Timestamp(5)).await.unwrap();
        let found = repo.find_by_username("ADMIN").await.unwrap().unwrap();
        assert_eq!(found, user, "usernames match case-insensitively");
        assert_eq!(repo.get(user.id).await.unwrap(), Some(user.clone()));
        assert_eq!(repo.get(user.id + 1).await.unwrap(), None);
        repo.set_password_hash(user.id, "$argon2id$y")
            .await
            .unwrap();
        assert_eq!(
            repo.get(user.id).await.unwrap().unwrap().password_hash,
            "$argon2id$y"
        );
        let error = repo.set_password_hash(user.id + 1, "h").await.unwrap_err();
        assert_eq!(error.class(), &ErrorClass::NotFound);
    }
}
