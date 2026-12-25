//! In-memory users and sessions.

use std::{collections::HashMap, sync::Mutex};

use async_trait::async_trait;

use crate::{
    domain::{time::Timestamp, CoreError, FieldError},
    ports::{NewUser, SessionRecord, SessionRepo, UserRecord, UserRepo},
};

use super::script::lock;

/// Users in memory. `create_first` refuses once any user exists.
#[derive(Default)]
pub struct InMemoryUserRepo {
    users: Mutex<Vec<UserRecord>>,
}

impl InMemoryUserRepo {
    pub fn new() -> Self {
        Self::default()
    }
}

#[async_trait]
impl UserRepo for InMemoryUserRepo {
    async fn count(&self) -> Result<u64, CoreError> {
        Ok(u64::try_from(lock(&self.users).len()).unwrap_or(u64::MAX))
    }

    async fn create_first(&self, user: &NewUser, now: Timestamp) -> Result<UserRecord, CoreError> {
        let mut users = lock(&self.users);
        if !users.is_empty() {
            return Err(CoreError::invalid("a user already exists"));
        }
        let record = UserRecord {
            id: 1,
            username: user.username.clone(),
            password_hash: user.password_hash.clone(),
            role: user.role,
            created_at: now,
        };
        users.push(record.clone());
        Ok(record)
    }

    async fn create(&self, user: &NewUser, now: Timestamp) -> Result<UserRecord, CoreError> {
        let mut users = lock(&self.users);
        if users
            .iter()
            .any(|existing| existing.username.eq_ignore_ascii_case(&user.username))
        {
            return Err(CoreError::invalid_fields(
                "Check the highlighted fields.",
                vec![FieldError {
                    field: "username".into(),
                    message: "That username is already in use.".into(),
                }],
            ));
        }
        let next_id = users.iter().map(|u| u.id).max().unwrap_or(0) + 1;
        let record = UserRecord {
            id: next_id,
            username: user.username.clone(),
            password_hash: user.password_hash.clone(),
            role: user.role,
            created_at: now,
        };
        users.push(record.clone());
        Ok(record)
    }

    async fn list(&self) -> Result<Vec<UserRecord>, CoreError> {
        let mut out = lock(&self.users).clone();
        out.sort_by_key(|u| u.id);
        Ok(out)
    }

    async fn find_by_username(&self, username: &str) -> Result<Option<UserRecord>, CoreError> {
        Ok(lock(&self.users)
            .iter()
            .find(|user| user.username == username)
            .cloned())
    }

    async fn get(&self, id: i64) -> Result<Option<UserRecord>, CoreError> {
        Ok(lock(&self.users).iter().find(|user| user.id == id).cloned())
    }

    async fn set_password_hash(&self, id: i64, password_hash: &str) -> Result<(), CoreError> {
        let mut users = lock(&self.users);
        let user = users
            .iter_mut()
            .find(|user| user.id == id)
            .ok_or_else(|| CoreError::not_found(format!("user {id}")))?;
        password_hash.clone_into(&mut user.password_hash);
        Ok(())
    }

    async fn delete(&self, id: i64) -> Result<(), CoreError> {
        let mut users = lock(&self.users);
        let before = users.len();
        users.retain(|user| user.id != id);
        if users.len() == before {
            return Err(CoreError::not_found(format!("user {id}")));
        }
        Ok(())
    }
}

/// Sessions in memory, by token hash.
#[derive(Default)]
pub struct InMemorySessionRepo {
    sessions: Mutex<HashMap<String, SessionRecord>>,
}

impl InMemorySessionRepo {
    pub fn new() -> Self {
        Self::default()
    }
}

#[async_trait]
impl SessionRepo for InMemorySessionRepo {
    async fn insert(&self, session: &SessionRecord) -> Result<(), CoreError> {
        let mut sessions = lock(&self.sessions);
        if sessions.contains_key(&session.token_hash) {
            return Err(CoreError::invalid("session exists"));
        }
        sessions.insert(session.token_hash.clone(), session.clone());
        Ok(())
    }

    async fn find(&self, token_hash: &str) -> Result<Option<SessionRecord>, CoreError> {
        Ok(lock(&self.sessions).get(token_hash).cloned())
    }

    async fn touch(&self, token_hash: &str, at: Timestamp) -> Result<(), CoreError> {
        let mut sessions = lock(&self.sessions);
        let session = sessions
            .get_mut(token_hash)
            .ok_or_else(|| CoreError::not_found("session"))?;
        session.last_seen_at = at;
        Ok(())
    }

    async fn delete(&self, token_hash: &str) -> Result<(), CoreError> {
        lock(&self.sessions).remove(token_hash);
        Ok(())
    }

    async fn delete_for_user(&self, user_id: i64) -> Result<(), CoreError> {
        lock(&self.sessions).retain(|_, session| session.user_id != user_id);
        Ok(())
    }

    async fn delete_expired(&self, now: Timestamp) -> Result<u64, CoreError> {
        let mut sessions = lock(&self.sessions);
        let before = sessions.len();
        sessions.retain(|_, session| session.expires_at > now);
        Ok(u64::try_from(before - sessions.len()).unwrap_or(u64::MAX))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{domain::ErrorClass, ports::UserRole};

    fn new_user(name: &str) -> NewUser {
        NewUser {
            username: name.into(),
            password_hash: "$argon2id$fake".into(),
            role: UserRole::Admin,
        }
    }

    fn session(token: &str, user_id: i64, expires: i64) -> SessionRecord {
        SessionRecord {
            token_hash: token.into(),
            user_id,
            created_at: Timestamp(0),
            last_seen_at: Timestamp(0),
            expires_at: Timestamp(expires),
        }
    }

    #[tokio::test]
    async fn only_the_first_user_can_be_created() {
        let repo = InMemoryUserRepo::new();
        assert_eq!(repo.count().await.unwrap(), 0);
        let admin = repo
            .create_first(&new_user("admin"), Timestamp(1))
            .await
            .unwrap();
        let second = repo
            .create_first(&new_user("other"), Timestamp(2))
            .await
            .unwrap_err();
        assert_eq!(second.class(), &ErrorClass::Invalid);
        assert_eq!(repo.count().await.unwrap(), 1);
        assert_eq!(
            repo.find_by_username("admin").await.unwrap(),
            Some(admin.clone())
        );
        assert_eq!(repo.find_by_username("Admin").await.unwrap(), None);
        repo.set_password_hash(admin.id, "$argon2id$new")
            .await
            .unwrap();
        assert_eq!(
            repo.get(admin.id).await.unwrap().unwrap().password_hash,
            "$argon2id$new"
        );
        let missing = repo.set_password_hash(99, "x").await.unwrap_err();
        assert_eq!(missing.class(), &ErrorClass::NotFound);
    }

    #[tokio::test]
    async fn sessions_expire_and_are_removed_per_user() {
        let repo = InMemorySessionRepo::new();
        repo.insert(&session("t1", 1, 100)).await.unwrap();
        repo.insert(&session("t2", 1, 300)).await.unwrap();
        repo.insert(&session("t3", 2, 50)).await.unwrap();
        assert!(repo.insert(&session("t1", 1, 100)).await.is_err());

        repo.touch("t2", Timestamp(10)).await.unwrap();
        assert_eq!(
            repo.find("t2").await.unwrap().unwrap().last_seen_at,
            Timestamp(10)
        );

        assert_eq!(
            repo.delete_expired(Timestamp(100)).await.unwrap(),
            2,
            "t1 and t3"
        );
        assert!(repo.find("t2").await.unwrap().is_some());
        repo.delete_for_user(1).await.unwrap();
        assert!(repo.find("t2").await.unwrap().is_none());
        repo.delete("t2").await.unwrap();
        assert_eq!(
            repo.touch("t2", Timestamp(1)).await.unwrap_err().class(),
            &ErrorClass::NotFound
        );
    }
}
