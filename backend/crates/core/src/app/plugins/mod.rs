//! Plugins: descriptors, configured instances and their health (`adr/0007`).

mod descriptor;
mod health;
mod service;

pub use descriptor::{
    FieldKind, FieldSpec, InstanceConfig, PluginDescriptor, PluginFactory, PluginInstance, PortKind,
};
pub use health::{CheckResult, HealthMonitor, HEALTH_CHECK_TIMEOUT};
pub use service::{
    InstanceInput, InstanceStatus, InstanceView, PluginService, PluginServiceParts, SecretState,
    INSTANCES_SECTION,
};

/// A plugin for tests: health only, a `healthy` flag and a required `token` secret.
#[cfg(test)]
pub(crate) mod test_plugin {
    use std::sync::Arc;

    use async_trait::async_trait;

    use super::*;
    use crate::{
        domain::CoreError,
        ports::{ProviderHealth, ProviderStatus},
    };

    pub(crate) struct FlagHealth(pub bool);

    #[async_trait]
    impl ProviderHealth for FlagHealth {
        async fn check(&self) -> ProviderStatus {
            ProviderStatus {
                healthy: self.0,
                message: if self.0 { "fine" } else { "down" }.into(),
                latency_ms: Some(1),
            }
        }
    }

    struct Factory;

    impl PluginFactory for Factory {
        fn build(&self, config: &InstanceConfig) -> Result<PluginInstance, CoreError> {
            config.secret("token")?;
            let healthy = config.flag("healthy").unwrap_or(true);
            Ok(PluginInstance::health_only(Arc::new(FlagHealth(healthy))))
        }
    }

    pub(crate) fn descriptor() -> PluginDescriptor {
        PluginDescriptor {
            plugin: "test",
            name: "Test plugin",
            ports: Vec::new(),
            fields: vec![
                FieldSpec {
                    name: "healthy",
                    label: "Healthy",
                    kind: FieldKind::Bool,
                    required: false,
                    secret: false,
                    help: None,
                },
                FieldSpec {
                    name: "token",
                    label: "Token",
                    kind: FieldKind::Text,
                    required: true,
                    secret: true,
                    help: None,
                },
            ],
            factory: Arc::new(Factory),
        }
    }
}
