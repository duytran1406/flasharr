//! Storage ports implemented by `flasharr-store`.
//!
//! Every method may run SQL on a blocking thread; none blocks the async runtime.

use async_trait::async_trait;

use crate::domain::{
    acquisition::{Acquisition, AcquisitionState, Origin},
    event::Progress,
    ids::AcquisitionId,
    time::Timestamp,
    CoreError,
};

/// The result of a conditional save.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaveOutcome {
    Saved,
    /// Someone changed the state first; nothing was written.
    StateChanged {
        actual: AcquisitionState,
    },
}

/// Which acquisitions to list.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AcquisitionFilter {
    /// Empty means every state.
    pub states: Vec<AcquisitionState>,
    pub origin: Option<Origin>,
    /// Matches titles containing this text, case-insensitively.
    pub text: Option<String>,
    /// Narrows to one batch id (ADR 0017); `None` means all rows.
    pub batch: Option<String>,
}

/// A page of a list, by opaque cursor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageRequest {
    pub limit: u32,
    pub cursor: Option<String>,
}

/// Acquisitions and their plans.
#[async_trait]
pub trait AcquisitionRepo: Send + Sync {
    /// Stores a new acquisition. `Invalid` if the id exists.
    async fn insert(&self, acquisition: &Acquisition) -> Result<(), CoreError>;

    async fn get(&self, id: &AcquisitionId) -> Result<Option<Acquisition>, CoreError>;

    /// Saves the whole acquisition only if its stored state still equals
    /// `expected`. This is how a user action and a worker avoid overwriting each
    /// other (`specs/acquisition.md` rule 9).
    async fn save_if_state(
        &self,
        acquisition: &Acquisition,
        expected: AcquisitionState,
    ) -> Result<SaveOutcome, CoreError>;

    /// Stores progress without touching anything else. Called on a timer.
    async fn record_progress(
        &self,
        id: &AcquisitionId,
        progress: Progress,
    ) -> Result<(), CoreError>;

    /// Acquisitions matching the filter, newest first, and the cursor of the next page.
    async fn list(
        &self,
        filter: &AcquisitionFilter,
        page: &PageRequest,
    ) -> Result<(Vec<Acquisition>, Option<String>), CoreError>;

    /// Unfinished acquisitions with the same locator key, for duplicate detection.
    async fn find_active_by_locator(
        &self,
        locator_key: &str,
    ) -> Result<Vec<Acquisition>, CoreError>;

    /// Removes the acquisition. Removing a missing one is `Ok`.
    async fn delete(&self, id: &AcquisitionId) -> Result<(), CoreError>;
}

/// Typed settings sections, stored as JSON text by section name.
#[async_trait]
pub trait SettingsRepo: Send + Sync {
    async fn get(&self, section: &str) -> Result<Option<String>, CoreError>;
    async fn put(&self, section: &str, json: &str) -> Result<(), CoreError>;
}

/// Account authorization role stored on `users.role`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum UserRole {
    /// Full administrator access.
    #[default]
    Admin,
    /// Server-enforced read-only viewer access (Smart Search allowed, grabs/mutations blocked).
    Viewer,
}

impl UserRole {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Admin => "admin",
            Self::Viewer => "viewer",
        }
    }

    #[must_use]
    pub fn parse_role(raw: &str) -> Self {
        if raw.trim().eq_ignore_ascii_case("viewer") {
            Self::Viewer
        } else {
            Self::Admin
        }
    }

    #[must_use]
    pub const fn is_admin(self) -> bool {
        matches!(self, Self::Admin)
    }

    #[must_use]
    pub const fn is_viewer(self) -> bool {
        matches!(self, Self::Viewer)
    }
}

/// A stored user.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserRecord {
    pub id: i64,
    pub username: String,
    /// A PHC string; never leaves the auth service.
    pub password_hash: String,
    pub role: UserRole,
    pub created_at: Timestamp,
}

/// A user to create.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewUser {
    pub username: String,
    pub password_hash: String,
    pub role: UserRole,
}

/// Users.
#[async_trait]
pub trait UserRepo: Send + Sync {
    async fn count(&self) -> Result<u64, CoreError>;

    /// Creates the first user only. `Invalid` if any user exists, so two setup
    /// requests racing cannot both create an administrator.
    async fn create_first(&self, user: &NewUser, now: Timestamp) -> Result<UserRecord, CoreError>;

    /// Creates an additional user account (for example a read-only viewer).
    /// Returns `Invalid` if a user with the same username already exists (case-insensitive).
    async fn create(&self, user: &NewUser, now: Timestamp) -> Result<UserRecord, CoreError>;

    /// Lists all users ordered by id ascending.
    async fn list(&self) -> Result<Vec<UserRecord>, CoreError>;

    async fn find_by_username(&self, username: &str) -> Result<Option<UserRecord>, CoreError>;
    async fn get(&self, id: i64) -> Result<Option<UserRecord>, CoreError>;
    async fn set_password_hash(&self, id: i64, password_hash: &str) -> Result<(), CoreError>;
    async fn delete(&self, id: i64) -> Result<(), CoreError>;
}

/// A stored session. Only a hash of the token is stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionRecord {
    pub token_hash: String,
    pub user_id: i64,
    pub created_at: Timestamp,
    pub last_seen_at: Timestamp,
    pub expires_at: Timestamp,
}

/// Login sessions.
#[async_trait]
pub trait SessionRepo: Send + Sync {
    async fn insert(&self, session: &SessionRecord) -> Result<(), CoreError>;
    async fn find(&self, token_hash: &str) -> Result<Option<SessionRecord>, CoreError>;
    async fn touch(&self, token_hash: &str, at: Timestamp) -> Result<(), CoreError>;
    async fn delete(&self, token_hash: &str) -> Result<(), CoreError>;
    async fn delete_for_user(&self, user_id: i64) -> Result<(), CoreError>;
    /// Removes expired sessions and returns how many.
    async fn delete_expired(&self, now: Timestamp) -> Result<u64, CoreError>;
}

/// A configured plugin instance. Its secrets live in the [`super::SecretStore`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginInstanceRecord {
    pub id: String,
    /// The plugin type, for example `torbox`.
    pub plugin: String,
    pub name: String,
    pub enabled: bool,
    /// Non-secret settings, JSON text.
    pub settings_json: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// Configured plugin instances.
#[async_trait]
pub trait PluginInstanceRepo: Send + Sync {
    async fn list(&self) -> Result<Vec<PluginInstanceRecord>, CoreError>;
    async fn get(&self, id: &str) -> Result<Option<PluginInstanceRecord>, CoreError>;
    /// Inserts or replaces by id.
    async fn upsert(&self, record: &PluginInstanceRecord) -> Result<(), CoreError>;
    /// Removing a missing instance is `Ok`.
    async fn delete(&self, id: &str) -> Result<(), CoreError>;
}
