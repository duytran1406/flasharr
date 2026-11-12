//! The API key Sonarr and Radarr use for the emulation routes.
//!
//! It must be shown to the user once so they can paste it into Sonarr and Radarr,
//! so it is stored as an encrypted secret, not as a hash (`adr/0008`). It is
//! returned only when it is created or rotated, never by a read (B-SEC-02), and
//! compared in constant time (B-SEC-09).

use crate::ports::Secret;

use super::session::random_hex;

/// Secret scope of the API key.
pub const API_KEY_SCOPE: &str = "auth";
/// Secret name of the API key.
pub const API_KEY_NAME: &str = "api_key";

/// A new key: `flasharr_` and 32 hex characters, the legacy format
/// (`specs/settings-auth.md` R25).
pub(super) fn generate() -> Secret {
    Secret::new(format!("flasharr_{}", random_hex(16)))
}

/// Compares two byte strings in time that depends only on their lengths.
///
/// The length is not secret (every key has the same format); the content is.
pub fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let difference = a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y));
    std::hint::black_box(difference) == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_have_the_legacy_format_and_differ() {
        let key = generate();
        let value = key.expose();
        assert!(value.starts_with("flasharr_"));
        assert_eq!(value.len(), "flasharr_".len() + 32);
        assert_ne!(value, generate().expose());
    }

    #[test]
    fn comparison_is_exact() {
        assert!(constant_time_eq(b"flasharr_abc", b"flasharr_abc"));
        assert!(!constant_time_eq(b"flasharr_abc", b"flasharr_abd"));
        assert!(!constant_time_eq(b"flasharr_abc", b"flasharr_ab"));
        assert!(!constant_time_eq(b"a", b""));
        assert!(constant_time_eq(b"", b""));
    }
}
