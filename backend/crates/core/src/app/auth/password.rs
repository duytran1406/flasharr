//! Credential rules and password hashing (`specs/settings-auth.md` R36, R37).
//!
//! Hashing and verifying run on a blocking thread: Argon2 is deliberately slow.

use argon2::{
    password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString},
    Argon2,
};
use rand::rngs::OsRng;

use crate::domain::{CoreError, FieldError};

const USERNAME_MIN: usize = 3;
const USERNAME_MAX: usize = 64;
const PASSWORD_MIN: usize = 12;
const PASSWORD_MAX: usize = 256;

/// The username with surrounding spaces removed, if it follows the rules:
/// 3 to 64 characters of ASCII letters, digits, `_`, `-` and `.`.
pub fn check_username(username: &str) -> Result<String, FieldError> {
    let trimmed = username.trim();
    let allowed = |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.');
    if !(USERNAME_MIN..=USERNAME_MAX).contains(&trimmed.len()) || !trimmed.chars().all(allowed) {
        return Err(FieldError {
            field: "username".into(),
            message: format!(
                "Use {USERNAME_MIN} to {USERNAME_MAX} letters, digits, '_', '-' or '.'."
            ),
        });
    }
    Ok(trimmed.to_owned())
}

/// Checks the length of a new password: 12 to 256 bytes.
pub fn check_password(field: &str, password: &str) -> Result<(), FieldError> {
    if (PASSWORD_MIN..=PASSWORD_MAX).contains(&password.len()) {
        Ok(())
    } else {
        Err(FieldError {
            field: field.into(),
            message: format!("Use {PASSWORD_MIN} to {PASSWORD_MAX} characters."),
        })
    }
}

/// An Argon2 PHC string for the password, with a random salt.
pub async fn hash(password: &str) -> Result<String, CoreError> {
    let password = password.to_owned();
    tokio::task::spawn_blocking(move || {
        let salt = SaltString::generate(&mut OsRng);
        Argon2::default()
            .hash_password(password.as_bytes(), &salt)
            .map(|hash| hash.to_string())
            .map_err(|_| CoreError::permanent("could not hash the password"))
    })
    .await
    .map_err(|_| CoreError::permanent("password hashing was interrupted"))?
}

/// True when the password matches the stored PHC string. A malformed stored
/// string never matches.
pub async fn verify(password: &str, stored: &str) -> bool {
    let password = password.to_owned();
    let stored = stored.to_owned();
    tokio::task::spawn_blocking(move || {
        PasswordHash::new(&stored).is_ok_and(|parsed| {
            Argon2::default()
                .verify_password(password.as_bytes(), &parsed)
                .is_ok()
        })
    })
    .await
    .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn usernames_are_trimmed_and_checked() {
        assert_eq!(check_username("  admin.user-1_ ").unwrap(), "admin.user-1_");
        let too_long = "x".repeat(65);
        for bad in [
            "ab",
            "",
            "has space",
            "ünïcode",
            too_long.as_str(),
            "semi;colon",
        ] {
            let error = check_username(bad).unwrap_err();
            assert_eq!(error.field, "username", "{bad}");
        }
        assert!(check_username(&"x".repeat(64)).is_ok());
    }

    #[test]
    fn passwords_need_12_to_256_bytes() {
        assert!(check_password("password", &"p".repeat(11)).is_err());
        assert!(check_password("password", &"p".repeat(12)).is_ok());
        assert!(check_password("password", &"p".repeat(256)).is_ok());
        let error = check_password("new_password", &"p".repeat(257)).unwrap_err();
        assert_eq!(error.field, "new_password");
    }

    #[tokio::test]
    async fn a_hash_verifies_only_its_own_password() {
        let stored = hash("correct horse battery").await.unwrap();
        assert!(stored.starts_with("$argon2"));
        assert!(!stored.contains("correct horse"));
        assert!(verify("correct horse battery", &stored).await);
        assert!(!verify("correct horse batterY", &stored).await);
        assert!(!verify("anything", "not a phc string").await);
        let again = hash("correct horse battery").await.unwrap();
        assert_ne!(stored, again, "salt must differ");
    }
}
