//! The `fshare` plugin: one instance per Fshare account (`adr/0007`).

use std::{sync::Arc, time::Instant};

use flasharr_core::{
    app::plugins::{
        FieldKind, FieldSpec, InstanceConfig, PluginDescriptor, PluginFactory, PluginInstance,
        PortKind,
    },
    domain::{CoreError, ProviderId},
    ports::{Secret, SecretStore},
};

use super::{
    client::{Endpoints, FshareClient, Timeouts},
    health::FshareHealth,
    resolver::FshareResolver,
    session::{credential_fingerprint, Credentials, Now, SessionManager},
};

/// The plugin identifier.
pub const PLUGIN: &str = "fshare";

/// The app key the API login needs, as the legacy code had it compiled in.
/// An instance can override it with its own `app_key` secret (B-FSH-09), so a
/// change by Fshare does not need a new build.
const DEFAULT_APP_KEY: &str = "L2S7R6ZMagggC5wWkQhX2+aDi467PPuftWUMRFSn";

/// The descriptor registered without persistent session storage (tests/tools).
pub fn descriptor() -> PluginDescriptor {
    build_descriptor(None)
}

/// The descriptor registered in the server's wiring, persisting encrypted
/// sessions and cached account status across restarts via `secrets`.
pub fn descriptor_with_secrets(secrets: Arc<dyn SecretStore>) -> PluginDescriptor {
    build_descriptor(Some(secrets))
}

fn build_descriptor(secrets: Option<Arc<dyn SecretStore>>) -> PluginDescriptor {
    PluginDescriptor {
        plugin: PLUGIN,
        name: "Fshare",
        ports: vec![PortKind::LinkResolver],
        fields: vec![
            FieldSpec {
                name: "email",
                label: "Email",
                kind: FieldKind::Text,
                required: true,
                secret: false,
                help: Some("The email of the Fshare account."),
            },
            FieldSpec {
                name: "password",
                label: "Password",
                kind: FieldKind::Text,
                required: true,
                secret: true,
                help: None,
            },
            FieldSpec {
                name: "app_key",
                label: "App key (advanced)",
                kind: FieldKind::Text,
                required: false,
                secret: true,
                help: Some("Leave empty to use the built-in key. Change it only if Fshare rejects logins with the built-in one."),
            },
        ],
        factory: Arc::new(FshareFactory {
            endpoints: None,
            timeouts: Timeouts::default(),
            secrets,
        }),
    }
}

/// Builds instances against the real Fshare, or against other endpoints in tests.
pub struct FshareFactory {
    pub endpoints: Option<Endpoints>,
    pub timeouts: Timeouts,
    pub secrets: Option<Arc<dyn SecretStore>>,
}

impl PluginFactory for FshareFactory {
    fn build(&self, config: &InstanceConfig) -> Result<PluginInstance, CoreError> {
        let email = config
            .text("email")
            .map(str::trim)
            .filter(|email| !email.is_empty())
            .ok_or_else(|| CoreError::auth("The email is not set."))?
            .to_owned();
        let password = config.secret("password")?.clone();
        let app_key = config
            .secrets
            .get("app_key")
            .filter(|key| !key.expose().trim().is_empty())
            .cloned()
            .unwrap_or_else(|| Secret::new(DEFAULT_APP_KEY));
        let fingerprint = credential_fingerprint(&email, &password, &app_key);
        let endpoints = match &self.endpoints {
            Some(endpoints) => endpoints.clone(),
            None => Endpoints::fshare()?,
        };
        let client = Arc::new(FshareClient::new(endpoints, self.timeouts, app_key)?);
        let now: Now = Arc::new(Instant::now);
        let mut sessions = SessionManager::new(client, Credentials { email, password }, now);
        if let Some(store) = &self.secrets {
            if !config.id.trim().is_empty() && config.id != "unsaved" {
                sessions = sessions.with_persistence(
                    Arc::clone(store),
                    config.id.clone(),
                    fingerprint,
                );
            }
        }
        let sessions = Arc::new(sessions);
        let resolver =
            FshareResolver::new(ProviderId::new(config.id.clone())?, Arc::clone(&sessions));
        let mut instance = PluginInstance::health_only(Arc::new(FshareHealth::new(sessions)));
        instance.resolver = Some(Arc::new(resolver));
        Ok(instance)
    }
}
