//! Request and response types of the auth and setup routes.

use flasharr_core::app::auth::{UserInfo, UserRole};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::http::proxy_auth::AuthMode;

/// Authorization role of an account (`admin` or read-only `viewer`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum UserRoleDto {
    Admin,
    Viewer,
}

impl From<UserRole> for UserRoleDto {
    fn from(role: UserRole) -> Self {
        match role {
            UserRole::Admin => Self::Admin,
            UserRole::Viewer => Self::Viewer,
        }
    }
}

/// Body of `POST /api/auth/login` and `POST /api/setup`.
#[derive(Debug, Clone, Deserialize, TS)]
#[ts(export)]
pub struct CredentialsRequest {
    pub username: String,
    pub password: String,
}

/// The logged-in user.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct UserResponse {
    #[ts(type = "number")]
    pub id: i64,
    pub username: String,
    pub role: UserRoleDto,
}

impl From<UserInfo> for UserResponse {
    fn from(user: UserInfo) -> Self {
        Self {
            id: user.id,
            username: user.username,
            role: user.role.into(),
        }
    }
}

/// Body of `GET /api/auth/users`.
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct UsersListResponse {
    pub users: Vec<UserResponse>,
}

/// Body of `POST /api/auth/users` (creates a read-only viewer account).
#[derive(Debug, Clone, Deserialize, TS)]
#[ts(export)]
pub struct CreateViewerRequest {
    pub username: String,
    pub password: String,
}

/// Body of `PUT /api/auth/users/:id/password` (resets a viewer account's password).
#[derive(Debug, Clone, Deserialize, TS)]
#[ts(export)]
pub struct ResetViewerPasswordRequest {
    pub new_password: String,
}

/// Body of a successful login and of `GET /api/auth/me`.
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SessionResponse {
    pub user: UserResponse,
}

/// Body of `GET /api/setup/status`.
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SetupStatusResponse {
    /// True until the first user exists; setup routes answer 404 afterwards.
    pub setup_needed: bool,
}

/// Body of a successful `POST /api/setup`. The API key is shown this once.
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SetupResponse {
    pub user: UserResponse,
    pub api_key: String,
}

/// Body of `PUT /api/auth/password`.
#[derive(Debug, Clone, Deserialize, TS)]
#[ts(export)]
pub struct ChangePasswordRequest {
    pub current_password: String,
    pub new_password: String,
}

/// Body of `GET /api/auth/api-key`. The key itself is never returned by a read.
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ApiKeyStatusResponse {
    pub is_set: bool,
}

/// Body of `POST /api/auth/api-key/rotate`: the new key, shown this once.
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ApiKeyResponse {
    pub api_key: String,
}

/// Active HTTP authentication mode (`FLASHARR_AUTH_MODE`, `ADR-0015`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
#[serde(rename_all = "snake_case")]
pub enum AuthModeDto {
    Builtin,
    TrustedProxy,
    Hybrid,
}

impl From<AuthMode> for AuthModeDto {
    fn from(mode: AuthMode) -> Self {
        match mode {
            AuthMode::Builtin => Self::Builtin,
            AuthMode::TrustedProxy => Self::TrustedProxy,
            AuthMode::Hybrid => Self::Hybrid,
        }
    }
}

/// Body of `GET /api/auth/config`: active authentication mode and trusted-proxy
/// SSO status (`ADR-0015`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct AuthConfigResponse {
    /// Active authentication mode (`builtin`, `trusted_proxy`, or `hybrid`).
    pub auth_mode: AuthModeDto,
    /// Configured reverse-proxy identity header (default `"Remote-User"`).
    pub proxy_user_header: String,
    /// Configured trusted reverse-proxy IPv4/IPv6 CIDRs (`FLASHARR_TRUSTED_PROXIES`).
    pub trusted_proxies: Vec<String>,
    /// True only when `auth_mode` accepts proxy headers (`trusted_proxy` or
    /// `hybrid`) and at least one trusted CIDR is configured (fail-closed otherwise).
    pub trusted_proxy_enabled: bool,
    /// True when local `flasharr_session` cookies are accepted (`builtin` or `hybrid`).
    pub local_auth_enabled: bool,
    /// True when header API keys (`X-Api-Key` / `Authorization: Bearer`) are accepted.
    pub api_key_auth_enabled: bool,
    /// True when this request itself authenticated via a trusted reverse-proxy header.
    pub authenticated_via_proxy: bool,
}
