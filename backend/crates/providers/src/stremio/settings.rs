//! Typed settings of the `stremio` plugin.
//!
//! Stremio itself has no settings keys (spec section 5); the add-on
//! instances are all configuration there is. Each configured instance
//! is one add-on installed by URL.
//!
//! The install URL is a secret: it can carry the add-on's configuration
//! and tokens in its path or query (spec rule 20).

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use flasharr_core::domain::CoreError;
use reqwest::Url;

use super::manifest::parse_install_url;

/// The plugin identifier.
pub const PLUGIN: &str = "stremio";

/// At most 16 add-ons (spec rule 9, KEEP; open question 6).
pub const MAX_ADDONS: usize = 16;

/// The secret name of an add-on's install URL.
pub const INSTALL_URL_SECRET: &str = "install_url";

/// The settings key holding the manifest's declared stream types.
pub const TYPES_SETTING: &str = "types";

/// The settings key holding the manifest's id prefixes (JSON array).
pub const ID_PREFIXES_SETTING: &str = "id_prefixes";

/// One add-on as stored in the plugin instance's settings and secrets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AddonConfig {
    /// The manifest id, used as the add-on identity.
    pub manifest_id: String,
    /// The add-on name from the manifest.
    pub name: String,
    /// `movie` and/or `series`.
    pub types: Vec<String>,
    /// Id prefixes the add-on declares (for example `["tmdb:"]`).
    pub id_prefixes: Option<Vec<String>>,
    /// The origin (scheme, host, port) of the install URL, safe to show.
    pub origin: String,
}

/// Parses a string array from a JSON value that may be either a real array
/// (`["movie","series"]`) or a JSON-encoded string (`"[\"movie\",\"series\"]"`).
/// The FieldSpec declares `Text`, so the API sends a string; the reader accepts
/// both so that programmatic callers passing arrays also work.
fn parse_string_array(value: Option<&serde_json::Value>) -> Option<Vec<String>> {
    match value {
        Some(v) => v
            .as_array()
            .map(|array| {
                array
                    .iter()
                    .filter_map(|v| v.as_str().map(str::to_owned))
                    .collect()
            })
            .or_else(|| {
                v.as_str()
                    .and_then(|s| serde_json::from_str::<Vec<String>>(s).ok())
            }),
        _ => None,
    }
}

/// Builds a Stremio add-on config from the plugin instance's settings.
///
/// The settings and the secret were written when the add-on was installed;
/// this reads them back for a factory build.
pub fn addon_config_from_settings(
    settings: &serde_json::Map<String, serde_json::Value>,
    install_url: &str,
) -> Result<AddonConfig, CoreError> {
    let url = parse_install_url(install_url)?;
    let manifest_id = settings
        .get("manifest_id")
        .and_then(|v| v.as_str())
        .ok_or_else(|| CoreError::invalid("The add-on has no manifest id."))?
        .to_owned();
    let name = settings
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or(&manifest_id)
        .to_owned();
    let types = parse_string_array(settings.get(TYPES_SETTING)).unwrap_or_default();
    let id_prefixes = parse_string_array(settings.get(ID_PREFIXES_SETTING));
    let origin = origin_of(&url);
    Ok(AddonConfig {
        manifest_id,
        name,
        types,
        id_prefixes,
        origin,
    })
}

/// The origin (scheme, host, port) of a URL, safe to show.
pub fn origin_of(url: &Url) -> String {
    match url.port() {
        Some(port) => format!(
            "{}://{host}:{port}",
            url.scheme(),
            host = url.host_str().unwrap_or("")
        ),
        None => format!(
            "{}://{host}",
            url.scheme(),
            host = url.host_str().unwrap_or("")
        ),
    }
}

/// True when the URL path has more than one segment, that is anything before
/// `manifest.json` (spec rule 11, KEEP): a guess that it carries a credential.
pub fn credential_present(url: &Url) -> bool {
    let path = url.path().trim_end_matches('/');
    path.strip_prefix('/')
        .is_some_and(|rest| rest.contains('/'))
}

/// The per-add-on semaphores, shared by every instance this process builds
/// (spec rule 48: at most 2 requests per add-on id, across the whole process).
#[derive(Default)]
pub struct AddonLimiter {
    semaphores: Mutex<HashMap<String, Arc<tokio::sync::Semaphore>>>,
}

impl AddonLimiter {
    pub fn new() -> Self {
        Self::default()
    }

    /// The add-on's semaphore, created on first use.
    pub fn semaphore(&self, addon_id: &str) -> Arc<tokio::sync::Semaphore> {
        self.semaphores
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .entry(addon_id.to_owned())
            .or_insert_with(|| {
                Arc::new(tokio::sync::Semaphore::new(
                    super::source::PER_ADDON_CONCURRENCY,
                ))
            })
            .clone()
    }

    /// How many add-ons have a semaphore.
    pub fn len(&self) -> usize {
        self.semaphores
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .len()
    }

    /// True when no add-on has a semaphore.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn settings() -> serde_json::Map<String, serde_json::Value> {
        json!({
            "manifest_id": "addon-x",
            "name": "Addon X",
            "types": ["movie", "series"],
            "id_prefixes": ["tmdb:"]
        })
        .as_object()
        .unwrap()
        .clone()
    }

    #[test]
    fn addon_config_reads_settings() {
        let config =
            addon_config_from_settings(&settings(), "https://example.com/a/manifest.json").unwrap();
        assert_eq!(config.manifest_id, "addon-x");
        assert_eq!(config.name, "Addon X");
        assert_eq!(config.types, vec!["movie", "series"]);
        assert_eq!(config.id_prefixes, Some(vec!["tmdb:".to_owned()]));
        assert_eq!(config.origin, "https://example.com");
    }

    #[test]
    fn addon_config_accepts_string_encoded_types() {
        // The descriptor declares `types` as Text, so the API stores a JSON
        // string. Before this fix the reader only accepted a real array, so no
        // Stremio instance could be created through the API at all.
        let mut s = serde_json::Map::new();
        s.insert("manifest_id".into(), json!("addon-y"));
        s.insert("name".into(), json!("Addon Y"));
        s.insert("types".into(), json!(r#"["movie","series"]"#));
        s.insert("id_prefixes".into(), json!(r#"["tmdb:"]"#));
        let config = addon_config_from_settings(&s, "https://example.com/a/manifest.json").unwrap();
        assert_eq!(config.types, vec!["movie", "series"]);
        assert_eq!(config.id_prefixes, Some(vec!["tmdb:".to_owned()]));
    }

    #[test]
    fn addon_config_accepts_a_single_type_as_string() {
        let mut s = serde_json::Map::new();
        s.insert("manifest_id".into(), json!("addon-z"));
        s.insert("types".into(), json!(r#"["series"]"#));
        let config = addon_config_from_settings(&s, "https://example.com/manifest.json").unwrap();
        assert_eq!(config.types, vec!["series"]);
        assert!(config.id_prefixes.is_none());
    }

    #[test]
    fn missing_manifest_id_fails() {
        let mut settings = serde_json::Map::new();
        settings.insert("name".into(), json!("x"));
        assert!(
            addon_config_from_settings(&settings, "https://example.com/manifest.json").is_err()
        );
    }

    #[test]
    fn origin_includes_the_port() {
        let url = Url::parse("https://example.com:8443/x/manifest.json").unwrap();
        assert_eq!(origin_of(&url), "https://example.com:8443");
    }

    #[test]
    fn credential_present_checks_path_segments() {
        assert!(credential_present(
            &Url::parse("https://a.test/xyz/manifest.json").unwrap()
        ));
        assert!(!credential_present(
            &Url::parse("https://a.test/manifest.json").unwrap()
        ));
    }

    #[test]
    fn limiter_shares_a_semaphore_per_addon() {
        let limiter = AddonLimiter::new();
        let a1 = limiter.semaphore("a");
        let a2 = limiter.semaphore("a");
        assert!(Arc::ptr_eq(&a1, &a2));
        let b = limiter.semaphore("b");
        assert!(!Arc::ptr_eq(&a1, &b));
        assert_eq!(limiter.len(), 2);
    }
}
