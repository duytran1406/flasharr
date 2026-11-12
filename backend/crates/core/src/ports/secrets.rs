//! Encrypted secrets (`adr/0006`).

use std::fmt;

use async_trait::async_trait;

use crate::domain::CoreError;

/// A secret value. `Debug` and `Display` never show it.
#[derive(Clone, PartialEq, Eq)]
pub struct Secret(String);

impl Secret {
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    /// The value. Use it to call the service it belongs to; never log it.
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret(<redacted>)")
    }
}

impl fmt::Display for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("<redacted>")
    }
}

/// Secrets by scope (for example a plugin instance id) and name (a field).
///
/// Values are encrypted at rest. A value that cannot be decrypted (for example
/// after the key was lost) reads as `None`, never as an error, so the owner
/// shows "credentials missing" and keeps working.
#[async_trait]
pub trait SecretStore: Send + Sync {
    async fn put(&self, scope: &str, name: &str, value: &Secret) -> Result<(), CoreError>;
    async fn get(&self, scope: &str, name: &str) -> Result<Option<Secret>, CoreError>;
    async fn is_set(&self, scope: &str, name: &str) -> Result<bool, CoreError>;
    /// Deleting a missing secret is `Ok`.
    async fn delete(&self, scope: &str, name: &str) -> Result<(), CoreError>;
    /// Deletes every secret of the scope.
    async fn delete_scope(&self, scope: &str) -> Result<(), CoreError>;
}

#[cfg(test)]
mod tests {
    use super::Secret;

    #[test]
    fn debug_and_display_never_show_the_value() {
        let secret = Secret::new("hunter2");
        assert_eq!(
            format!("{secret:?} {secret}"),
            "Secret(<redacted>) <redacted>"
        );
        assert_eq!(secret.expose(), "hunter2");
    }
}
