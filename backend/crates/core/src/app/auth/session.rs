//! Session tokens and their lifetime (`specs/settings-auth.md` R38, R40).

use std::{fmt, time::Duration};

use rand::{rngs::OsRng, RngCore};
use sha2::{Digest, Sha256};

use crate::{domain::time::Timestamp, ports::SessionRecord};

/// How long a session lives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SessionPolicy {
    /// From login to expiry, whatever happens. Never extended.
    pub absolute: Duration,
    /// How long a session may go unused.
    pub idle: Duration,
}

impl Default for SessionPolicy {
    /// 14 days absolute and 7 days idle, as in the legacy server.
    fn default() -> Self {
        Self {
            absolute: Duration::from_secs(14 * 24 * 3600),
            idle: Duration::from_secs(7 * 24 * 3600),
        }
    }
}

/// The token sent to the browser. Only its hash is stored.
#[derive(Clone, PartialEq, Eq)]
pub struct SessionToken(String);

impl SessionToken {
    /// 32 random bytes, hex-encoded.
    pub(super) fn generate() -> Self {
        Self(random_hex(32))
    }

    /// The token, for the cookie. Never log it.
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for SessionToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SessionToken(<redacted>)")
    }
}

/// A session that was just created.
#[derive(Debug, Clone)]
pub struct NewSession {
    pub token: SessionToken,
    /// How long the cookie should live.
    pub max_age: Duration,
}

/// The SHA-256 of a token, hex-encoded: what the store keeps.
pub(super) fn hash_token(token: &str) -> String {
    to_hex(&Sha256::digest(token.as_bytes()))
}

/// `bytes` random bytes from the OS generator, hex-encoded.
pub(super) fn random_hex(bytes: usize) -> String {
    let mut buffer = vec![0u8; bytes];
    OsRng.fill_bytes(&mut buffer);
    to_hex(&buffer)
}

fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// A duration in milliseconds, saturating.
pub(super) fn millis(duration: Duration) -> i64 {
    i64::try_from(duration.as_millis()).unwrap_or(i64::MAX)
}

/// True while the session is neither past its absolute expiry nor idle too long.
pub(super) fn is_live(session: &SessionRecord, policy: &SessionPolicy, now: Timestamp) -> bool {
    now < session.expires_at && now < session.last_seen_at.plus_millis(millis(policy.idle))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(last_seen: i64, expires: i64) -> SessionRecord {
        SessionRecord {
            token_hash: "h".into(),
            user_id: 1,
            created_at: Timestamp(0),
            last_seen_at: Timestamp(last_seen),
            expires_at: Timestamp(expires),
        }
    }

    #[test]
    fn tokens_are_64_hex_characters_and_never_printed() {
        let token = SessionToken::generate();
        assert_eq!(token.expose().len(), 64);
        assert!(token.expose().bytes().all(|b| b.is_ascii_hexdigit()));
        assert_ne!(token.expose(), SessionToken::generate().expose());
        assert_eq!(format!("{token:?}"), "SessionToken(<redacted>)");
    }

    #[test]
    fn the_stored_hash_is_sha256_hex_not_the_token() {
        assert_eq!(
            hash_token("abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn a_session_dies_at_absolute_expiry_or_after_the_idle_limit() {
        let policy = SessionPolicy {
            absolute: Duration::from_millis(100),
            idle: Duration::from_millis(30),
        };
        let session = record(50, 100);
        assert!(is_live(&session, &policy, Timestamp(60)));
        assert!(!is_live(&session, &policy, Timestamp(80)), "idle for 30 ms");
        let busy = record(95, 100);
        assert!(!is_live(&busy, &policy, Timestamp(100)), "absolute expiry");
    }
}
