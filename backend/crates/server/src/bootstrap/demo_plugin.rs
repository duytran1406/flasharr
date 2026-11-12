//! A built-in plugin for exercising the plugin endpoints and the settings form
//! before any real adapter exists (task M1-12). Registered only when
//! `FLASHARR_DEMO_PLUGIN=1`.

use std::sync::Arc;

use async_trait::async_trait;
use flasharr_core::{
    app::plugins::{
        FieldKind, FieldSpec, InstanceConfig, PluginDescriptor, PluginFactory, PluginInstance,
    },
    domain::CoreError,
    ports::{ProviderHealth, ProviderStatus},
};

/// Environment variable that registers the demo plugin when set to `1`.
pub const DEMO_PLUGIN_VAR: &str = "FLASHARR_DEMO_PLUGIN";

/// The descriptor of the `demo` plugin: a `healthy` flag and a required secret
/// `token`. Its health check reports the flag.
pub fn descriptor() -> PluginDescriptor {
    PluginDescriptor {
        plugin: "demo",
        name: "Demo (test plugin)",
        ports: Vec::new(),
        fields: vec![
            FieldSpec {
                name: "healthy",
                label: "Report healthy",
                kind: FieldKind::Bool,
                required: false,
                secret: false,
                help: Some("Turn off to see how an unhealthy instance looks."),
            },
            FieldSpec {
                name: "token",
                label: "Token",
                kind: FieldKind::Text,
                required: true,
                secret: true,
                help: Some("Any value. Stored encrypted and never shown again."),
            },
        ],
        factory: Arc::new(DemoFactory),
    }
}

struct DemoFactory;

impl PluginFactory for DemoFactory {
    fn build(&self, config: &InstanceConfig) -> Result<PluginInstance, CoreError> {
        config.secret("token")?;
        let healthy = config.flag("healthy").unwrap_or(true);
        Ok(PluginInstance::health_only(Arc::new(DemoHealth {
            healthy,
        })))
    }
}

struct DemoHealth {
    healthy: bool,
}

#[async_trait]
impl ProviderHealth for DemoHealth {
    async fn check(&self) -> ProviderStatus {
        let message = if self.healthy {
            "The demo plugin is healthy."
        } else {
            "The demo plugin is set to report unhealthy."
        };
        ProviderStatus {
            healthy: self.healthy,
            message: message.to_owned(),
            latency_ms: Some(0),
        }
    }
}
