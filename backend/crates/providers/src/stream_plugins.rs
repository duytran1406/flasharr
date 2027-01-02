//! Configured stream adapters. Secrets enter factories only through encrypted storage.
use async_trait::async_trait;
use flasharr_core::{
    app::plugins::{
        FieldKind, FieldSpec, InstanceConfig, PluginDescriptor, PluginFactory, PluginInstance,
        PortKind,
    },
    domain::{CoreError, ids::SourceId},
    ports::{ProviderHealth, ProviderStatus, youtube::YouTubeProvider},
};
use serde_json::Value;
use std::sync::Arc;

fn field(name: &'static str, required: bool, secret: bool) -> FieldSpec {
    FieldSpec {
        name,
        label: name,
        kind: FieldKind::Text,
        required,
        secret,
        help: None,
    }
}

pub fn descriptors() -> Vec<PluginDescriptor> {
    vec![
        descriptor(
            "web_stream",
            "Web Stream",
            vec![
                field("preset", false, false),
                field("base_url", true, false),
                field("mirror_urls", false, false),
                field("timeout_ms", false, false),
                field("remote_manifest_url", false, false),
                field("headers", false, true),
                field("aes_key", false, true),
            ],
        ),
        descriptor("nuvio", "Nuvio", vec![field("manifest_url", true, false)]),
        descriptor("youtube", "YouTube", vec![field("api_key", true, true)]),
    ]
}
fn descriptor(
    plugin: &'static str,
    name: &'static str,
    mut fields: Vec<FieldSpec>,
) -> PluginDescriptor {
    for field in &mut fields {
        if field.name == "timeout_ms" {
            field.kind = FieldKind::Number;
        }
    }
    PluginDescriptor {
        plugin,
        name,
        ports: if plugin == "youtube" {
            vec![]
        } else {
            vec![PortKind::SearchSource]
        },
        fields,
        factory: Arc::new(Factory(plugin)),
    }
}
struct Factory(&'static str);
impl PluginFactory for Factory {
    fn build(&self, config: &InstanceConfig) -> Result<PluginInstance, CoreError> {
        if self.0 == "youtube" {
            let key = config.secret("api_key")?.expose();
            if key.is_empty() || key.len() > 512 || key.bytes().any(|byte| !byte.is_ascii_graphic())
            {
                return Err(CoreError::invalid("Invalid YouTube API key."));
            }
            let provider: Arc<dyn YouTubeProvider> =
                Arc::new(crate::youtube::source::YouTubeSource::new(
                    config.secret("api_key")?.expose().to_owned(),
                ));
            let mut instance = PluginInstance::health_only(Arc::new(
                crate::youtube::health::YouTubeHealth::new(Arc::clone(&provider)),
            ));
            instance
                .extensions
                .insert("youtube".into(), Arc::new(provider));
            return Ok(instance);
        }
        let mut settings = config.settings.clone();
        for (name, value) in &config.secrets {
            settings.insert(name.clone(), Value::String(value.expose().to_owned()));
        }
        let id = SourceId::new(config.id.clone())?;
        let (search, health): (
            Arc<dyn flasharr_core::ports::SearchSource>,
            Arc<dyn ProviderHealth>,
        ) = match self.0 {
            "web_stream" => {
                let source = Arc::new(crate::web_stream::WebStreamSource::new(
                    id,
                    Value::Object(settings),
                )?);
                (source.clone(), Arc::new(StreamHealth::Web(source)))
            }
            _ => {
                let source = Arc::new(crate::nuvio::NuvioSource::new(id, Value::Object(settings))?);
                (source.clone(), Arc::new(StreamHealth::Nuvio(source)))
            }
        };
        let mut instance = PluginInstance::health_only(health);
        instance.search = Some(search);
        Ok(instance)
    }
}
enum StreamHealth {
    Web(Arc<crate::web_stream::WebStreamSource>),
    Nuvio(Arc<crate::nuvio::NuvioSource>),
}
#[async_trait]
impl ProviderHealth for StreamHealth {
    async fn check(&self) -> ProviderStatus {
        let started = std::time::Instant::now();
        let result = tokio::time::timeout(std::time::Duration::from_secs(9), async {
            match self {
                Self::Web(source) => source.test().await,
                Self::Nuvio(source) => source.test().await,
            }
        })
        .await;
        let healthy = matches!(result, Ok(Ok(())));
        ProviderStatus {
            healthy,
            message: if healthy {
                "Configured endpoint answered."
            } else {
                "Configured endpoint check failed; verify URL and credentials."
            }
            .into(),
            latency_ms: u64::try_from(started.elapsed().as_millis()).ok(),
        }
    }
}
