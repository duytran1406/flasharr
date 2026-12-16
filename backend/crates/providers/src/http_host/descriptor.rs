//! The `http_host` plugin descriptor and factory (`KR3.4`).
//!
//! Supports both zero-config direct HTTP/HTTPS multi-segment DDL and optional
//! Bearer-token / custom-header private HTTP or generic `/unrestrict/link`
//! debrid hosters.

use std::sync::Arc;

use async_trait::async_trait;
use flasharr_core::{
    app::plugins::{
        FieldKind, FieldSpec, InstanceConfig, PluginDescriptor, PluginFactory, PluginInstance,
        PortKind,
    },
    domain::{ids::ProviderId, CoreError},
    ports::{LinkResolver, ProviderHealth, ProviderStatus},
};
use reqwest::Url;

use super::resolver::{
    is_fshare_host, parse_custom_headers, HttpHostConfig, HttpHostResolver, SsrfPolicy,
};

/// The plugin identifier.
pub const PLUGIN: &str = "http_host";

/// The descriptor registered in the server's plugin registry.
pub fn descriptor() -> PluginDescriptor {
    PluginDescriptor {
        plugin: PLUGIN,
        name: "Direct HTTP & Debrid Hosting",
        ports: vec![PortKind::LinkResolver],
        fields: vec![
            FieldSpec {
                name: "unrestrict_url",
                label: "Debrid unrestrict endpoint (optional)",
                kind: FieldKind::Url,
                required: false,
                secret: false,
                help: Some(
                    "Optional /unrestrict/link API URL (e.g. Real-Debrid or AllDebrid). Leave empty for direct HTTP/HTTPS downloads.",
                ),
            },
            FieldSpec {
                name: "allowed_hosts",
                label: "Allowed domains (optional)",
                kind: FieldKind::Text,
                required: false,
                secret: false,
                help: Some(
                    "Comma-separated hostnames this instance claims. Leave empty to handle any non-Fshare HTTP/HTTPS file link.",
                ),
            },
            FieldSpec {
                name: "bearer_token",
                label: "Bearer token (optional)",
                kind: FieldKind::Text,
                required: false,
                secret: true,
                help: Some(
                    "Optional Bearer token sent to the unrestrict endpoint or private HTTP host. Stored encrypted.",
                ),
            },
            FieldSpec {
                name: "custom_headers",
                label: "Custom headers (optional)",
                kind: FieldKind::Text,
                required: false,
                secret: true,
                help: Some(
                    "Optional newline-separated 'Header: Value' lines or JSON object for private HTTP/debrid hosts. Stored encrypted.",
                ),
            },
        ],
        factory: Arc::new(HttpHostFactory::default()),
    }
}

/// Builds [`HttpHostResolver`] plugin instances without network I/O.
#[derive(Debug, Clone, Default)]
pub struct HttpHostFactory {
    /// SSRF policy applied to built instances (`SsrfPolicy::Strict` by default).
    pub ssrf_policy: SsrfPolicy,
}

impl PluginFactory for HttpHostFactory {
    fn build(&self, config: &InstanceConfig) -> Result<PluginInstance, CoreError> {
        let id = ProviderId::new(config.id.clone())?;
        let unrestrict_url = parse_optional_endpoint(config.text("unrestrict_url"))?;
        let allowed_hosts = parse_allowed_hosts(config.text("allowed_hosts"))?;
        let bearer_token = config
            .secrets
            .get("bearer_token")
            .filter(|secret| !secret.expose().trim().is_empty())
            .cloned();
        let custom_headers = match config.secrets.get("custom_headers") {
            Some(secret) => parse_custom_headers(secret.expose())?,
            None => Vec::new(),
        };

        let label = if unrestrict_url.is_some() {
            "Direct HTTP & Debrid unrestrict resolver ready.".to_owned()
        } else {
            "Direct HTTP/HTTPS multi-segment resolver ready.".to_owned()
        };
        let resolver = Arc::new(HttpHostResolver::new(
            id,
            HttpHostConfig {
                unrestrict_url,
                bearer_token,
                custom_headers,
                allowed_hosts,
                ssrf_policy: self.ssrf_policy.clone(),
            },
        ));
        let mut instance = PluginInstance::health_only(Arc::new(HttpHostHealth { label }));
        instance.resolver = Some(resolver as Arc<dyn LinkResolver>);
        Ok(instance)
    }
}

fn parse_optional_endpoint(raw: Option<&str>) -> Result<Option<Url>, CoreError> {
    let Some(trimmed) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    let url = Url::parse(trimmed)
        .map_err(|_| CoreError::invalid("The unrestrict_url is not a valid URL."))?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err(CoreError::invalid(
            "The unrestrict_url must use http or https.",
        ));
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err(CoreError::invalid(
            "The unrestrict_url must not carry embedded user credentials.",
        ));
    }
    if url.host_str().is_none_or(str::is_empty) {
        return Err(CoreError::invalid("The unrestrict_url has no host."));
    }
    Ok(Some(url))
}

fn parse_allowed_hosts(raw: Option<&str>) -> Result<Vec<String>, CoreError> {
    let Some(trimmed) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(Vec::new());
    };
    let mut hosts = Vec::new();
    for entry in trimmed.split(',') {
        let host = entry.trim().trim_end_matches('.').to_ascii_lowercase();
        if host.is_empty() {
            continue;
        }
        if is_fshare_host(&host) {
            return Err(CoreError::invalid(
                "fshare.vn domains belong to the Fshare plugin and cannot be claimed by http_host.",
            ));
        }
        hosts.push(host);
    }
    Ok(hosts)
}

struct HttpHostHealth {
    label: String,
}

#[async_trait]
impl ProviderHealth for HttpHostHealth {
    async fn check(&self) -> ProviderStatus {
        ProviderStatus {
            healthy: true,
            message: self.label.clone(),
            latency_ms: Some(0),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use flasharr_core::{
        domain::{ErrorClass, Locator, SensitiveUrl},
        ports::Secret,
    };
    use serde_json::Map;

    use super::*;

    fn empty_config() -> InstanceConfig {
        InstanceConfig {
            id: "http-host-default".to_owned(),
            name: "Direct HTTP".to_owned(),
            settings: Map::new(),
            secrets: HashMap::new(),
        }
    }

    #[test]
    fn descriptor_exposes_http_host_metadata_and_validates_zero_config() {
        let desc = descriptor();
        assert_eq!(desc.plugin, "http_host");
        assert_eq!(desc.name, "Direct HTTP & Debrid Hosting");
        assert_eq!(desc.ports, vec![PortKind::LinkResolver]);
        assert!(desc.field("bearer_token").unwrap().secret);
        assert!(desc.field("custom_headers").unwrap().secret);
        assert!(!desc.field("unrestrict_url").unwrap().required);

        let problems = desc.validate(&Map::new(), &|_| false);
        assert!(problems.is_empty(), "{problems:?}");
    }

    #[tokio::test]
    async fn zero_config_build_provides_healthy_link_resolver() {
        let instance = HttpHostFactory::default().build(&empty_config()).unwrap();
        let status = instance.health.check().await;
        assert!(status.healthy);
        let resolver = instance.resolver.expect("resolver must be present");
        assert!(resolver.handles(&Locator::HostedFile {
            url: SensitiveUrl::new("https://cdn.example.com/movie.mkv"),
        }));
        assert!(!resolver.handles(&Locator::HostedFile {
            url: SensitiveUrl::new("https://www.fshare.vn/file/ABC123"),
        }));
    }

    #[test]
    fn builds_configured_debrid_and_private_host_instance() {
        let mut cfg = empty_config();
        cfg.settings.insert(
            "unrestrict_url".to_owned(),
            serde_json::json!("https://api.real-debrid.com/rest/1.0/unrestrict/link"),
        );
        cfg.settings.insert(
            "allowed_hosts".to_owned(),
            serde_json::json!("rapidgator.net, 1fichier.com"),
        );
        cfg.secrets
            .insert("bearer_token".to_owned(), Secret::new("RD_SECRET"));
        cfg.secrets.insert(
            "custom_headers".to_owned(),
            Secret::new("X-Client-App: Flasharr"),
        );

        let desc = descriptor();
        assert!(desc.validate(&cfg.settings, &|_| true).is_empty());

        let instance = desc.factory.build(&cfg).unwrap();
        let resolver = instance.resolver.unwrap();
        assert!(resolver.handles(&Locator::HostedFile {
            url: SensitiveUrl::new("https://rapidgator.net/file/123/movie.mkv"),
        }));
        assert!(!resolver.handles(&Locator::HostedFile {
            url: SensitiveUrl::new("https://otherhost.example/movie.mkv"),
        }));
    }

    #[test]
    fn rejects_fshare_in_allowed_hosts_and_bad_headers_or_urls() {
        let mut fshare_cfg = empty_config();
        fshare_cfg.settings.insert(
            "allowed_hosts".to_owned(),
            serde_json::json!("cdn.example.com, www.fshare.vn"),
        );
        let err = match HttpHostFactory::default().build(&fshare_cfg) {
            Err(err) => err,
            Ok(_) => panic!("fshare.vn must be rejected"),
        };
        assert_eq!(err.class(), &ErrorClass::Invalid);

        let mut bad_hdr = empty_config();
        bad_hdr.secrets.insert(
            "custom_headers".to_owned(),
            Secret::new("Host: spoofed.example"),
        );
        let err2 = match HttpHostFactory::default().build(&bad_hdr) {
            Err(err) => err,
            Ok(_) => panic!("Host header override must be rejected"),
        };
        assert_eq!(err2.class(), &ErrorClass::Invalid);
    }
}
