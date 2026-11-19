//! What a plugin is: its type, the ports it provides, its settings schema and a
//! factory that builds a live instance (`adr/0007`).

use std::{collections::HashMap, sync::Arc};

use serde_json::{Map, Value};

use crate::{
    app::settings::check_http_url,
    domain::{CoreError, FieldError},
    ports::{
        CacheChecker, DownloadClient, LibraryAdmin, LibraryManager, LinkResolver, MetadataProvider,
        ProviderHealth, SearchSource, Secret,
    },
};

/// A port a plugin can provide. Every plugin also provides [`ProviderHealth`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PortKind {
    SearchSource,
    CacheChecker,
    LinkResolver,
    DownloadClient,
    MetadataProvider,
    LibraryManager,
}

impl PortKind {
    /// The name used in the API.
    pub fn name(self) -> &'static str {
        match self {
            Self::SearchSource => "search_source",
            Self::CacheChecker => "cache_checker",
            Self::LinkResolver => "link_resolver",
            Self::DownloadClient => "download_client",
            Self::MetadataProvider => "metadata_provider",
            Self::LibraryManager => "library_manager",
        }
    }
}

/// The kind of value a settings field holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldKind {
    Text,
    /// An absolute http or https URL without credentials.
    Url,
    Number,
    Bool,
}

/// One settings field of a plugin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldSpec {
    pub name: &'static str,
    pub label: &'static str,
    pub kind: FieldKind,
    pub required: bool,
    /// Stored encrypted in the secret store and never returned by the API.
    pub secret: bool,
    pub help: Option<&'static str>,
}

/// The settings and secrets of one instance, as handed to its factory.
pub struct InstanceConfig {
    pub id: String,
    pub name: String,
    /// Non-secret settings.
    pub settings: Map<String, Value>,
    /// Secret fields that are set.
    pub secrets: HashMap<String, Secret>,
}

impl InstanceConfig {
    /// A text or URL setting.
    pub fn text(&self, field: &str) -> Option<&str> {
        self.settings.get(field).and_then(Value::as_str)
    }

    /// A boolean setting.
    pub fn flag(&self, field: &str) -> Option<bool> {
        self.settings.get(field).and_then(Value::as_bool)
    }

    /// A numeric setting.
    pub fn number(&self, field: &str) -> Option<f64> {
        self.settings.get(field).and_then(Value::as_f64)
    }

    /// A secret, if set. `Auth` names the field when it is missing.
    pub fn secret(&self, field: &str) -> Result<&Secret, CoreError> {
        self.secrets
            .get(field)
            .ok_or_else(|| CoreError::auth(format!("The {field} is not set.")))
    }
}

/// A live instance: its health check and whatever ports the plugin provides.
#[derive(Clone)]
pub struct PluginInstance {
    pub health: Arc<dyn ProviderHealth>,
    pub search: Option<Arc<dyn SearchSource>>,
    pub cache: Option<Arc<dyn CacheChecker>>,
    pub resolver: Option<Arc<dyn LinkResolver>>,
    pub client: Option<Arc<dyn DownloadClient>>,
    pub metadata: Option<Arc<dyn MetadataProvider>>,
    pub library: Option<Arc<dyn LibraryManager>>,
    /// Instance-level admin operations, implemented by the same object as
    /// `library` (ADR 0013).
    pub library_admin: Option<Arc<dyn LibraryAdmin>>,
    /// Provider-specific extensions, keyed by a stable string.
    /// Factories use this to hand the composition root something the port
    /// abstraction cannot carry — for example a background-task runner.
    pub extensions: std::collections::HashMap<String, Arc<dyn std::any::Any + Send + Sync>>,
}

impl PluginInstance {
    /// An instance that provides only a health check.
    pub fn health_only(health: Arc<dyn ProviderHealth>) -> Self {
        Self {
            health,
            search: None,
            cache: None,
            resolver: None,
            client: None,
            metadata: None,
            library: None,
            library_admin: None,
            extensions: std::collections::HashMap::new(),
        }
    }
}

/// Builds a live instance from its configuration.
pub trait PluginFactory: Send + Sync {
    /// Builds the instance. Must not do network I/O: connection problems show up
    /// in the health check, not as a build failure. `Auth` when a required
    /// secret is missing.
    fn build(&self, config: &InstanceConfig) -> Result<PluginInstance, CoreError>;
}

/// A plugin type.
pub struct PluginDescriptor {
    /// Stable identifier, for example `qbittorrent`.
    pub plugin: &'static str,
    /// Name shown to people.
    pub name: &'static str,
    pub ports: Vec<PortKind>,
    pub fields: Vec<FieldSpec>,
    pub factory: Arc<dyn PluginFactory>,
}

impl PluginDescriptor {
    /// The field named `name`.
    pub fn field(&self, name: &str) -> Option<&FieldSpec> {
        self.fields.iter().find(|field| field.name == name)
    }

    /// Checks non-secret settings against the schema. `secret_is_set` says
    /// whether each secret field will hold a value after the write.
    pub fn validate(
        &self,
        settings: &Map<String, Value>,
        secret_is_set: &dyn Fn(&str) -> bool,
    ) -> Vec<FieldError> {
        let mut problems = Vec::new();
        for (name, value) in settings {
            match self.field(name) {
                None => problems.push(problem(name, "Unknown setting.")),
                Some(spec) if spec.secret => {
                    problems.push(problem(name, "This is a secret; send it with the secrets."));
                }
                Some(spec) => {
                    if let Err(message) = check_value(spec, value) {
                        problems.push(problem(name, message));
                    }
                }
            }
        }
        for spec in self.fields.iter().filter(|spec| spec.required) {
            let present = if spec.secret {
                secret_is_set(spec.name)
            } else {
                settings.get(spec.name).is_some_and(is_present)
            };
            if !present {
                problems.push(problem(spec.name, "Required."));
            }
        }
        problems
    }
}

fn is_present(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::String(text) => !text.trim().is_empty(),
        _ => true,
    }
}

fn check_value(spec: &FieldSpec, value: &Value) -> Result<(), &'static str> {
    match (spec.kind, value) {
        (_, Value::Null) => Ok(()),
        (FieldKind::Text, Value::String(_)) => Ok(()),
        (FieldKind::Url, Value::String(url)) if url.trim().is_empty() => Ok(()),
        (FieldKind::Url, Value::String(url)) => check_http_url(url.trim()),
        (FieldKind::Number, Value::Number(_)) => Ok(()),
        (FieldKind::Bool, Value::Bool(_)) => Ok(()),
        (FieldKind::Text | FieldKind::Url, _) => Err("Must be text."),
        (FieldKind::Number, _) => Err("Must be a number."),
        (FieldKind::Bool, _) => Err("Must be true or false."),
    }
}

fn problem(field: &str, message: &str) -> FieldError {
    FieldError {
        field: field.to_owned(),
        message: message.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::testing::FakeProviderHealth;

    struct Healthy;

    impl PluginFactory for Healthy {
        fn build(&self, _config: &InstanceConfig) -> Result<PluginInstance, CoreError> {
            Ok(PluginInstance::health_only(Arc::new(
                FakeProviderHealth::new(),
            )))
        }
    }

    fn spec(name: &'static str, kind: FieldKind, required: bool, secret: bool) -> FieldSpec {
        FieldSpec {
            name,
            label: name,
            kind,
            required,
            secret,
            help: None,
        }
    }

    fn descriptor() -> PluginDescriptor {
        PluginDescriptor {
            plugin: "sample",
            name: "Sample",
            ports: vec![PortKind::SearchSource],
            fields: vec![
                spec("url", FieldKind::Url, true, false),
                spec("limit", FieldKind::Number, false, false),
                spec("verbose", FieldKind::Bool, false, false),
                spec("api_key", FieldKind::Text, true, true),
            ],
            factory: Arc::new(Healthy),
        }
    }

    fn fields_of(problems: &[FieldError]) -> Vec<&str> {
        problems.iter().map(|p| p.field.as_str()).collect()
    }

    #[test]
    fn valid_settings_pass() {
        let settings = json!({ "url": "http://prowlarr:9696", "limit": 50, "verbose": true });
        let problems = descriptor().validate(settings.as_object().unwrap(), &|_| true);
        assert!(problems.is_empty(), "{problems:?}");
    }

    #[test]
    fn required_types_unknown_and_misplaced_secrets_are_reported() {
        let settings = json!({ "limit": "many", "verbose": 1, "colour": "red", "api_key": "x" });
        let problems = descriptor().validate(settings.as_object().unwrap(), &|_| false);
        let mut fields = fields_of(&problems);
        fields.sort_unstable();
        assert_eq!(
            fields,
            vec!["api_key", "api_key", "colour", "limit", "url", "verbose"]
        );
    }

    #[test]
    fn a_url_with_credentials_is_refused() {
        let settings = json!({ "url": "http://user:pw@host" });
        let problems = descriptor().validate(settings.as_object().unwrap(), &|_| true);
        assert_eq!(fields_of(&problems), vec!["url"]);
    }

    #[test]
    fn config_accessors() {
        let mut secrets = HashMap::new();
        secrets.insert("api_key".to_owned(), Secret::new("k"));
        let settings = json!({ "url": "http://x", "limit": 5, "verbose": false });
        let config = InstanceConfig {
            id: "i1".into(),
            name: "One".into(),
            settings: settings.as_object().unwrap().clone(),
            secrets,
        };
        assert_eq!(config.text("url"), Some("http://x"));
        assert_eq!(config.number("limit"), Some(5.0));
        assert_eq!(config.flag("verbose"), Some(false));
        assert_eq!(config.secret("api_key").unwrap().expose(), "k");
        assert!(config.secret("token").is_err());
        assert_eq!(PortKind::DownloadClient.name(), "download_client");
    }
}
