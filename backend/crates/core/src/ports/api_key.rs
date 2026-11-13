//! A key that names one source of truth (bug B-SEC-15: the legacy TMDB key had
//! three fallbacks, and the settings screen labelled them all "environment").
//!
//! A provider that needs an API key reports where the key it uses came from:
//! the secret store of its instance, or a value configured for the process
//! (an environment variable or the server configuration). Exactly one of the
//! two is the source; a provider built with neither is not built at all.

use serde::{Deserialize, Serialize};

use crate::domain::CoreError;

use super::secrets::Secret;

/// Where an API key came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KeySource {
    /// The key of the plugin instance, stored encrypted through the secret store.
    Instance,
    /// A value set for the whole process, such as an environment variable.
    Process,
}

impl KeySource {
    /// The name the API reports.
    pub fn name(self) -> &'static str {
        match self {
            Self::Instance => "instance",
            Self::Process => "process",
        }
    }
}

/// A key and where it came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Keyed {
    /// The key, in the private `Secret` wrapper: never logged, never returned.
    pub key: Secret,
    pub source: KeySource,
}

/// Looks up the process-configured key of a provider, such as `TMDB_API_KEY`.
///
/// One lookup, one answer: the server hands each adapter factory the single
/// closure it consults, so there cannot be a second fallback path the settings
/// screen does not know about. `Ok(None)` when the process has no key for the
/// provider; the answer must be the same for the whole life of the process.
pub trait ProcessKeyProvider: Send + Sync {
    fn key(&self, provider: &str) -> Result<Option<Secret>, CoreError>;
}

/// Reads keys from environment variables, `flasharr-` internal use only.
///
/// The variable name is the provider id upper-cased with `_API_KEY` appended,
/// matching the legacy `TMDB_API_KEY` and `TVDB_API_KEY` (`specs/settings-auth.md`
/// R10). The value is trimmed; an empty value means "not set".
pub fn key_from_env(provider: &str) -> Option<Secret> {
    let variable = format!("{}_API_KEY", provider.to_ascii_uppercase());
    std::env::var(&variable)
        .ok()
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
        .map(Secret::new)
}
