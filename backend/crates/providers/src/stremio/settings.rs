//! Typed settings of the `stremio` plugin.
//!
//! Each configured instance is one add-on installed by URL. The install URL is a
//! secret: it can carry the add-on's configuration and Debrid API tokens in its
//! path or query (spec rule 20), so only non-secret manifest metadata and
//! sanitized origin/host flags live in `settings`.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use flasharr_core::domain::CoreError;
use reqwest::Url;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

use super::manifest::{parse_install_url, truncate_chars, Manifest};

/// The plugin identifier.
pub const PLUGIN: &str = "stremio";

/// At most 16 add-ons (spec rule 9, KEEP; open question 6).
pub const MAX_ADDONS: usize = 16;

/// The secret name of an add-on's install URL.
pub const INSTALL_URL_SECRET: &str = "install_url";

/// Settings keys persisted in `PluginInstanceRecord.settings_json`.
pub const MANIFEST_ID_SETTING: &str = "manifest_id";
pub const NAME_SETTING: &str = "name";
pub const VERSION_SETTING: &str = "version";
pub const DESCRIPTION_SETTING: &str = "description";
pub const LOGO_SETTING: &str = "logo";
pub const BACKGROUND_SETTING: &str = "background";
pub const TYPES_SETTING: &str = "types";
pub const RESOURCES_SETTING: &str = "resources";
pub const ID_PREFIXES_SETTING: &str = "id_prefixes";
pub const CATALOG_COUNT_SETTING: &str = "catalog_count";
pub const CONFIGURABLE_SETTING: &str = "configurable";
pub const CONFIGURATION_REQUIRED_SETTING: &str = "configuration_required";
pub const HAS_CUSTOM_CONFIG_SETTING: &str = "has_custom_config";
pub const TRANSPORT_HOST_SETTING: &str = "transport_host";
pub const CONFIGURE_URL_SETTING: &str = "configure_url";
pub const PRIORITY_SETTING: &str = "priority";

/// Non-secret metadata stored in a Stremio plugin instance's `settings`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StremioSettings {
    pub manifest_id: String,
    pub name: String,
    #[serde(default)]
    pub version: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub logo: Option<String>,
    #[serde(default)]
    pub background: Option<String>,
    #[serde(default)]
    pub resources: Vec<String>,
    #[serde(default)]
    pub types: Vec<String>,
    #[serde(default)]
    pub id_prefixes: Vec<String>,
    #[serde(default)]
    pub catalog_count: usize,
    #[serde(default)]
    pub configurable: bool,
    #[serde(default)]
    pub configuration_required: bool,
    #[serde(default)]
    pub has_custom_config: bool,
    #[serde(default)]
    pub transport_host: String,
    #[serde(default)]
    pub configure_url: Option<String>,
}

impl StremioSettings {
    /// Builds sanitized non-secret settings from a validated [`Manifest`] and normalized install [`Url`].
    pub fn from_manifest_and_url(manifest: &Manifest, url: &Url) -> Self {
        let configurable = manifest.configurable();
        let configuration_required = manifest.configuration_required();
        let custom_cfg = has_custom_config(url);
        let configure_url = safe_configure_url(url, configurable, configuration_required);
        let safe_name = truncate_chars(manifest.name.trim(), 64);

        Self {
            manifest_id: manifest.id.trim().to_owned(),
            name: if safe_name.is_empty() {
                truncate_chars(manifest.id.trim(), 64)
            } else {
                safe_name
            },
            version: manifest.clean_version(),
            description: manifest.clean_description(),
            logo: manifest.safe_logo(),
            background: manifest.safe_background(),
            resources: manifest.resource_names(),
            types: manifest.merged_types(),
            id_prefixes: manifest.merged_id_prefixes(),
            catalog_count: manifest.catalog_count(),
            configurable,
            configuration_required,
            has_custom_config: custom_cfg,
            transport_host: transport_host_of(url),
            configure_url,
        }
    }

    /// Serializes these metadata fields into a `PluginDescriptor`-compatible settings map.
    ///
    /// String lists (`types`, `resources`, `id_prefixes`) are encoded as JSON strings
    /// so they satisfy `FieldKind::Text` schema validation, while [`Self::from_settings_map`]
    /// and [`addon_config_from_settings`] accept both JSON arrays and JSON strings.
    pub fn to_settings_map(&self) -> Map<String, Value> {
        let mut map = Map::new();
        map.insert(MANIFEST_ID_SETTING.into(), json!(self.manifest_id));
        map.insert(NAME_SETTING.into(), json!(self.name));
        if let Some(v) = &self.version {
            map.insert(VERSION_SETTING.into(), json!(v));
        }
        if let Some(d) = &self.description {
            map.insert(DESCRIPTION_SETTING.into(), json!(d));
        }
        if let Some(logo) = &self.logo {
            map.insert(LOGO_SETTING.into(), json!(logo));
        }
        if let Some(bg) = &self.background {
            map.insert(BACKGROUND_SETTING.into(), json!(bg));
        }
        map.insert(
            RESOURCES_SETTING.into(),
            json!(serde_json::to_string(&self.resources).unwrap_or_else(|_| "[]".to_owned())),
        );
        map.insert(
            TYPES_SETTING.into(),
            json!(serde_json::to_string(&self.types).unwrap_or_else(|_| "[]".to_owned())),
        );
        map.insert(
            ID_PREFIXES_SETTING.into(),
            json!(serde_json::to_string(&self.id_prefixes).unwrap_or_else(|_| "[]".to_owned())),
        );
        map.insert(CATALOG_COUNT_SETTING.into(), json!(self.catalog_count));
        map.insert(CONFIGURABLE_SETTING.into(), json!(self.configurable));
        map.insert(
            CONFIGURATION_REQUIRED_SETTING.into(),
            json!(self.configuration_required),
        );
        map.insert(
            HAS_CUSTOM_CONFIG_SETTING.into(),
            json!(self.has_custom_config),
        );
        if !self.transport_host.is_empty() {
            map.insert(TRANSPORT_HOST_SETTING.into(), json!(self.transport_host));
        }
        if let Some(cfg_url) = &self.configure_url {
            map.insert(CONFIGURE_URL_SETTING.into(), json!(cfg_url));
        }
        map
    }

    /// Reads [`StremioSettings`] back from an instance's `settings` map with
    /// full backwards compatibility for legacy records.
    pub fn from_settings_map(settings: &Map<String, Value>) -> Self {
        let manifest_id = settings
            .get(MANIFEST_ID_SETTING)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        let name = settings
            .get(NAME_SETTING)
            .and_then(Value::as_str)
            .unwrap_or(&manifest_id)
            .to_owned();
        Self {
            manifest_id,
            name,
            version: non_empty_str(settings.get(VERSION_SETTING)),
            description: non_empty_str(settings.get(DESCRIPTION_SETTING)),
            logo: non_empty_str(settings.get(LOGO_SETTING)),
            background: non_empty_str(settings.get(BACKGROUND_SETTING)),
            resources: parse_string_array(settings.get(RESOURCES_SETTING)).unwrap_or_default(),
            types: parse_string_array(settings.get(TYPES_SETTING)).unwrap_or_default(),
            id_prefixes: parse_string_array(settings.get(ID_PREFIXES_SETTING)).unwrap_or_default(),
            catalog_count: settings
                .get(CATALOG_COUNT_SETTING)
                .and_then(Value::as_u64)
                .and_then(|n| usize::try_from(n).ok())
                .unwrap_or(0),
            configurable: settings
                .get(CONFIGURABLE_SETTING)
                .and_then(Value::as_bool)
                .unwrap_or(false),
            configuration_required: settings
                .get(CONFIGURATION_REQUIRED_SETTING)
                .and_then(Value::as_bool)
                .unwrap_or(false),
            has_custom_config: settings
                .get(HAS_CUSTOM_CONFIG_SETTING)
                .and_then(Value::as_bool)
                .unwrap_or(false),
            transport_host: non_empty_str(settings.get(TRANSPORT_HOST_SETTING)).unwrap_or_default(),
            configure_url: non_empty_str(settings.get(CONFIGURE_URL_SETTING)),
        }
    }
}

fn non_empty_str(value: Option<&Value>) -> Option<String> {
    value
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

/// One add-on as stored in the plugin instance's settings and secrets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AddonConfig {
    /// The manifest id, used as the add-on identity.
    pub manifest_id: String,
    /// The add-on name from the manifest.
    pub name: String,
    /// `movie`, `series`, etc.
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
pub fn parse_string_array(value: Option<&Value>) -> Option<Vec<String>> {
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
    settings: &Map<String, Value>,
    install_url: &str,
) -> Result<AddonConfig, CoreError> {
    let url = parse_install_url(install_url)?;
    let manifest_id = settings
        .get(MANIFEST_ID_SETTING)
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| CoreError::invalid("The add-on has no manifest id."))?
        .to_owned();
    let name = settings
        .get(NAME_SETTING)
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(&manifest_id)
        .to_owned();
    let types = parse_string_array(settings.get(TYPES_SETTING)).unwrap_or_default();
    let id_prefixes = parse_string_array(settings.get(ID_PREFIXES_SETTING))
        .filter(|prefixes| !prefixes.is_empty());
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

/// Sanitized `host` (or `host:port` when non-default) without scheme, path, or query.
pub fn transport_host_of(url: &Url) -> String {
    let host = url.host_str().unwrap_or("");
    match url.port() {
        Some(port) => format!("{host}:{port}"),
        None => host.to_owned(),
    }
}

/// Safe `/configure` launch URL derived strictly from the origin so embedded
/// path/query credentials in `install_url` are never echoed back.
pub fn safe_configure_url(
    url: &Url,
    configurable: bool,
    configuration_required: bool,
) -> Option<String> {
    if configurable || configuration_required {
        Some(format!("{}/configure", origin_of(url)))
    } else {
        None
    }
}

/// True when the normalized install URL carries a path segment before `/manifest.json`
/// or a non-empty query string (for example Debrid API keys in Torrentio/Comet/MediaFusion).
pub fn has_custom_config(url: &Url) -> bool {
    credential_present(url) || url.query().is_some_and(|q| !q.trim().is_empty())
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
    use crate::stremio::manifest::ManifestBehaviorHints;
    use serde_json::json;

    fn settings() -> Map<String, Value> {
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
        let mut s = Map::new();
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
        let mut s = Map::new();
        s.insert("manifest_id".into(), json!("addon-z"));
        s.insert("types".into(), json!(r#"["series"]"#));
        let config = addon_config_from_settings(&s, "https://example.com/manifest.json").unwrap();
        assert_eq!(config.types, vec!["series"]);
        assert!(config.id_prefixes.is_none());
    }

    #[test]
    fn missing_manifest_id_fails() {
        let mut settings = Map::new();
        settings.insert("name".into(), json!("x"));
        assert!(
            addon_config_from_settings(&settings, "https://example.com/manifest.json").is_err()
        );
    }

    #[test]
    fn origin_and_transport_host_include_port_and_never_leak_secret_path() {
        let url =
            Url::parse("https://torrentio.strem.fun:8443/torbox=SUPER_SECRET_KEY/manifest.json")
                .unwrap();
        assert_eq!(origin_of(&url), "https://torrentio.strem.fun:8443");
        assert_eq!(transport_host_of(&url), "torrentio.strem.fun:8443");
        assert!(has_custom_config(&url));
        let cfg_url = safe_configure_url(&url, true, false).unwrap();
        assert_eq!(cfg_url, "https://torrentio.strem.fun:8443/configure");
        assert!(!cfg_url.contains("SUPER_SECRET_KEY"));
    }

    #[test]
    fn stremio_settings_roundtrip_preserves_rich_metadata_without_secrets() {
        let manifest = Manifest {
            id: "com.stremio.torrentio.addon".into(),
            name: "Torrentio".into(),
            version: "0.0.15".into(),
            description: "Multi-provider stream resolver".into(),
            logo: Some("https://torrentio.strem.fun/images/logo_v1.png".into()),
            resources: vec![
                json!("stream"),
                json!({ "name": "catalog", "types": ["anime"], "idPrefixes": ["kitsu:"] }),
            ],
            types: vec!["movie".into(), "series".into()],
            id_prefixes: Some(vec!["tt".into()]),
            catalogs: vec![json!({"type": "anime", "id": "top"})],
            behavior_hints: ManifestBehaviorHints {
                configurable: true,
                configuration_required: false,
                ..Default::default()
            },
            ..Manifest::default()
        };
        let url = parse_install_url(
            "stremio://torrentio.strem.fun/torbox=SECRET_TOKEN_999/manifest.json",
        )
        .unwrap();
        let built = StremioSettings::from_manifest_and_url(&manifest, &url);
        let map = built.to_settings_map();
        let serialized = Value::Object(map.clone()).to_string();
        assert!(!serialized.contains("SECRET_TOKEN_999"));

        let restored = StremioSettings::from_settings_map(&map);
        assert_eq!(restored, built);
        assert!(restored.has_custom_config);
        assert_eq!(restored.transport_host, "torrentio.strem.fun");
        assert_eq!(
            restored.configure_url.as_deref(),
            Some("https://torrentio.strem.fun/configure")
        );
        assert_eq!(restored.types, vec!["movie", "series", "anime"]);
        assert_eq!(restored.id_prefixes, vec!["tt", "kitsu:"]);
        assert_eq!(restored.catalog_count, 1);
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
