//! The auth service: setup, login, sessions, password change and the API key.

use std::sync::Arc;

use tokio::sync::OnceCell;

use crate::{
    domain::{CoreError, ErrorClass, FieldError},
    ports::{Clock, NewUser, Secret, SecretStore, SessionRecord, SessionRepo, UserRepo, UserRole},
};

use super::{
    api_key::{self, constant_time_eq, API_KEY_NAME, API_KEY_SCOPE},
    password,
    session::{self, NewSession, SessionPolicy, SessionToken},
    throttle::LoginThrottle,
};

/// A session is marked as used at most this often, to keep writes down.
const TOUCH_EVERY_MS: i64 = 60_000;

/// The ports the auth service uses.
pub struct AuthPorts {
    pub users: Arc<dyn UserRepo>,
    pub sessions: Arc<dyn SessionRepo>,
    pub secrets: Arc<dyn SecretStore>,
    pub clock: Arc<dyn Clock>,
}

/// The logged-in user, as the API shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserInfo {
    pub id: i64,
    pub username: String,
    pub role: UserRole,
}

/// What setup produces. The API key is shown to the user this once.
#[derive(Debug)]
pub struct SetupOutcome {
    pub user: UserInfo,
    pub session: NewSession,
    pub api_key: Secret,
}

/// What a successful login produces.
#[derive(Debug)]
pub struct LoginOutcome {
    pub user: UserInfo,
    pub session: NewSession,
}

/// Users, sessions and the emulation API key (`specs/settings-auth.md` 2.3-2.6).
pub struct AuthService {
    ports: AuthPorts,
    policy: SessionPolicy,
    throttle: LoginThrottle,
    /// Verified against when the username is unknown, so both cases take as long.
    dummy_hash: OnceCell<String>,
}

fn setup_closed() -> CoreError {
    CoreError::not_found("Setup is already complete.")
}

fn wrong_credentials() -> CoreError {
    CoreError::auth("Wrong username or password.")
}

impl AuthService {
    pub fn new(ports: AuthPorts, policy: SessionPolicy) -> Self {
        Self {
            ports,
            policy,
            throttle: LoginThrottle::default(),
            dummy_hash: OnceCell::new(),
        }
    }

    /// True until the first user exists.
    pub async fn setup_needed(&self) -> Result<bool, CoreError> {
        Ok(self.ports.users.count().await? == 0)
    }

    /// Creates the only administrator, the API key and a session. Answers
    /// `NotFound` once a user exists, so setup cannot be reached afterwards.
    pub async fn setup(&self, username: &str, password: &str) -> Result<SetupOutcome, CoreError> {
        // Checked before the input, so a closed setup answers the same to every request.
        if !self.setup_needed().await? {
            return Err(setup_closed());
        }
        let mut problems = Vec::new();
        let username = password::check_username(username)
            .map_err(|e| problems.push(e))
            .ok();
        if let Err(problem) = password::check_password("password", password) {
            problems.push(problem);
        }
        let Some(username) = username.filter(|_| problems.is_empty()) else {
            return Err(CoreError::invalid_fields(
                "Check the highlighted fields.",
                problems,
            ));
        };
        let password_hash = password::hash(password).await?;
        let new_user = NewUser {
            username,
            password_hash,
            role: UserRole::Admin,
        };
        let record = match self
            .ports
            .users
            .create_first(&new_user, self.ports.clock.now())
            .await
        {
            Ok(record) => record,
            // Another setup request won the race.
            Err(error) if error.class() == &ErrorClass::Invalid => return Err(setup_closed()),
            Err(error) => return Err(error),
        };
        let api_key = api_key::generate();
        self.ports
            .secrets
            .put(API_KEY_SCOPE, API_KEY_NAME, &api_key)
            .await?;
        let session = self.start_session(record.id).await?;
        tracing::info!(user_id = record.id, "administrator created by setup");
        let user = UserInfo {
            id: record.id,
            username: record.username,
            role: record.role,
        };
        Ok(SetupOutcome {
            user,
            session,
            api_key,
        })
    }

    /// Checks credentials for one client. `RateLimited` while the client is
    /// throttled, `Auth` for a wrong username or password.
    pub async fn login(
        &self,
        username: &str,
        password: &str,
        client: &str,
    ) -> Result<LoginOutcome, CoreError> {
        let now = self.ports.clock.now();
        if let Err(retry_after) = self.throttle.check(client, now) {
            return Err(CoreError::rate_limited(
                retry_after,
                "Too many failed logins. Try again later.",
            ));
        }
        let user = self.ports.users.find_by_username(username.trim()).await?;
        let matches = match &user {
            Some(user) => password::verify(password, &user.password_hash).await,
            None => {
                if let Ok(dummy) = self.dummy_hash().await {
                    let _ = password::verify(password, dummy).await;
                }
                false
            }
        };
        let Some(user) = user.filter(|_| matches) else {
            self.throttle.record_failure(client, now);
            return Err(wrong_credentials());
        };
        self.throttle.clear(client);
        if let Err(error) = self.ports.sessions.delete_expired(now).await {
            tracing::warn!(%error, "could not remove expired sessions");
        }
        let session = self.start_session(user.id).await?;
        Ok(LoginOutcome {
            user: UserInfo {
                id: user.id,
                username: user.username,
                role: user.role,
            },
            session,
        })
    }

    /// The user and role a session token belongs to, if the session and user are live.
    /// A dead or orphaned session is removed.
    pub async fn validate(&self, token: &str) -> Result<Option<(i64, UserRole)>, CoreError> {
        let token_hash = session::hash_token(token);
        let Some(record) = self.ports.sessions.find(&token_hash).await? else {
            return Ok(None);
        };
        let now = self.ports.clock.now();
        if !session::is_live(&record, &self.policy, now) {
            self.ports.sessions.delete(&token_hash).await?;
            return Ok(None);
        }
        let Some(user) = self.ports.users.get(record.user_id).await? else {
            self.ports.sessions.delete(&token_hash).await?;
            return Ok(None);
        };
        if now.millis() - record.last_seen_at.millis() >= TOUCH_EVERY_MS {
            self.ports.sessions.touch(&token_hash, now).await?;
        }
        Ok(Some((user.id, user.role)))
    }

    /// Ends the session of this token. Ending an unknown session is `Ok`.
    pub async fn logout(&self, token: &str) -> Result<(), CoreError> {
        self.ports
            .sessions
            .delete(&session::hash_token(token))
            .await
    }

    /// The user with this id.
    pub async fn user(&self, user_id: i64) -> Result<UserInfo, CoreError> {
        let record = self.ports.users.get(user_id).await?;
        let record = record.ok_or_else(|| CoreError::not_found("No such user."))?;
        Ok(UserInfo {
            id: record.id,
            username: record.username,
            role: record.role,
        })
    }

    /// Lists all accounts ordered by id ascending.
    pub async fn list_users(&self) -> Result<Vec<UserInfo>, CoreError> {
        let records = self.ports.users.list().await?;
        Ok(records
            .into_iter()
            .map(|r| UserInfo {
                id: r.id,
                username: r.username,
                role: r.role,
            })
            .collect())
    }

    /// Creates a new read-only viewer account.
    pub async fn create_viewer(&self, username: &str, password: &str) -> Result<UserInfo, CoreError> {
        let mut problems = Vec::new();
        let username = password::check_username(username)
            .map_err(|e| problems.push(e))
            .ok();
        if let Err(problem) = password::check_password("password", password) {
            problems.push(problem);
        }
        let Some(username) = username.filter(|_| problems.is_empty()) else {
            return Err(CoreError::invalid_fields(
                "Check the highlighted fields.",
                problems,
            ));
        };
        let password_hash = password::hash(password).await?;
        let record = self
            .ports
            .users
            .create(
                &NewUser {
                    username,
                    password_hash,
                    role: UserRole::Viewer,
                },
                self.ports.clock.now(),
            )
            .await?;
        tracing::info!(user_id = record.id, username = %record.username, "viewer account created");
        Ok(UserInfo {
            id: record.id,
            username: record.username,
            role: record.role,
        })
    }

    /// Resets a viewer account's password and revokes all of its active sessions.
    pub async fn reset_viewer_password(
        &self,
        target_user_id: i64,
        new_password: &str,
    ) -> Result<(), CoreError> {
        if let Err(problem) = password::check_password("new_password", new_password) {
            return Err(CoreError::invalid_fields(
                "Check the new password.",
                vec![problem],
            ));
        }
        let record = self
            .ports
            .users
            .get(target_user_id)
            .await?
            .ok_or_else(|| CoreError::not_found("No such user."))?;
        if record.role != UserRole::Viewer {
            return Err(CoreError::invalid(
                "Only read-only viewer accounts can be reset here.",
            ));
        }
        let password_hash = password::hash(new_password).await?;
        self.ports
            .users
            .set_password_hash(target_user_id, &password_hash)
            .await?;
        self.ports.sessions.delete_for_user(target_user_id).await?;
        tracing::info!(user_id = target_user_id, "viewer password reset; sessions revoked");
        Ok(())
    }

    /// Deletes a viewer account and revokes all of its active sessions.
    pub async fn delete_viewer(&self, target_user_id: i64) -> Result<(), CoreError> {
        let record = self
            .ports
            .users
            .get(target_user_id)
            .await?
            .ok_or_else(|| CoreError::not_found("No such user."))?;
        if record.role != UserRole::Viewer {
            return Err(CoreError::invalid(
                "Administrator accounts cannot be deleted here.",
            ));
        }
        self.ports.sessions.delete_for_user(target_user_id).await?;
        self.ports.users.delete(target_user_id).await?;
        tracing::info!(user_id = target_user_id, "viewer account deleted");
        Ok(())
    }

    /// Changes the password, ends every session of the user and returns a new
    /// session for the caller.
    pub async fn change_password(
        &self,
        user_id: i64,
        current: &str,
        new: &str,
    ) -> Result<NewSession, CoreError> {
        if let Err(problem) = password::check_password("new_password", new) {
            return Err(CoreError::invalid_fields(
                "Check the new password.",
                vec![problem],
            ));
        }
        let record = self.ports.users.get(user_id).await?;
        let record = record.ok_or_else(|| CoreError::not_found("No such user."))?;
        if !password::verify(current, &record.password_hash).await {
            return Err(CoreError::auth("The current password is wrong."));
        }
        if current == new {
            let problem = FieldError {
                field: "new_password".into(),
                message: "Choose a password different from the current one.".into(),
            };
            return Err(CoreError::invalid_fields(
                "Check the new password.",
                vec![problem],
            ));
        }
        let password_hash = password::hash(new).await?;
        self.ports
            .users
            .set_password_hash(user_id, &password_hash)
            .await?;
        self.ports.sessions.delete_for_user(user_id).await?;
        tracing::info!(user_id, "password changed; every session of the user ended");
        self.start_session(user_id).await
    }

    /// Whether an API key exists. The key itself is never read back out.
    pub async fn api_key_is_set(&self) -> Result<bool, CoreError> {
        self.ports.secrets.is_set(API_KEY_SCOPE, API_KEY_NAME).await
    }

    /// Replaces the API key and returns the new one, to be shown once.
    pub async fn rotate_api_key(&self) -> Result<Secret, CoreError> {
        let key = api_key::generate();
        self.ports
            .secrets
            .put(API_KEY_SCOPE, API_KEY_NAME, &key)
            .await?;
        tracing::info!("API key rotated");
        Ok(key)
    }

    /// True when `candidate` is the API key. For the emulation routes only.
    pub async fn check_api_key(&self, candidate: &str) -> Result<bool, CoreError> {
        if candidate.is_empty() {
            return Ok(false);
        }
        let stored = self.ports.secrets.get(API_KEY_SCOPE, API_KEY_NAME).await?;
        Ok(stored.is_some_and(|key| {
            !key.expose().is_empty()
                && constant_time_eq(key.expose().as_bytes(), candidate.as_bytes())
        }))
    }

    async fn start_session(&self, user_id: i64) -> Result<NewSession, CoreError> {
        let token = SessionToken::generate();
        let now = self.ports.clock.now();
        let record = SessionRecord {
            token_hash: session::hash_token(token.expose()),
            user_id,
            created_at: now,
            last_seen_at: now,
            expires_at: now.plus_millis(session::millis(self.policy.absolute)),
        };
        self.ports.sessions.insert(&record).await?;
        Ok(NewSession {
            token,
            max_age: self.policy.absolute,
        })
    }

    async fn dummy_hash(&self) -> Result<&String, CoreError> {
        self.dummy_hash
            .get_or_try_init(|| password::hash("not-a-real-password-for-timing"))
            .await
    }
}
