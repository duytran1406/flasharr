//! Users, sessions, login throttling and the emulation API key (task M1-5).
//!
//! Behaviour follows `docs/refactor/specs/settings-auth.md` sections 2.3 to 2.6,
//! with the fixes the bug list asks for: B-SEC-02 (setup closes with the first
//! user; the API key is never read back), B-SEC-08 (throttling per client) and
//! B-SEC-09 (constant-time key comparison).

mod api_key;
mod password;
mod service;
mod session;
mod throttle;

#[cfg(test)]
mod tests;

pub use crate::ports::UserRole;
pub use api_key::{constant_time_eq, API_KEY_NAME, API_KEY_SCOPE};
pub use password::{check_password, check_username};
pub use service::{AuthPorts, AuthService, LoginOutcome, SetupOutcome, UserInfo};
pub use session::{NewSession, SessionPolicy, SessionToken};
pub use throttle::{LoginThrottle, MAX_FAILURES, WINDOW};
