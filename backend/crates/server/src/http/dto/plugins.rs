//! Plugin types, instances and their health on the wire (`adr/0007`).

use std::collections::HashMap;

use flasharr_core::{
    app::plugins::{
        FieldKind, FieldSpec, InstanceStatus, InstanceView, PluginDescriptor, PortKind,
    },
    ports::ProviderStatus,
};
use flasharr_providers::stremio::StremioSettings;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use ts_rs::TS;

/// A plugin type and the form to configure it.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct PluginDto {
    /// Stable identifier, for example `torbox`.
    pub plugin: String,
    pub name: String,
    /// The ports it provides, for example `search_source`.
    pub ports: Vec<String>,
    pub fields: Vec<FieldSpecDto>,
}

/// One settings field of a plugin.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct FieldSpecDto {
    pub name: String,
    pub label: String,
    pub kind: FieldKindDto,
    pub required: bool,
    /// Sent in `secrets`, stored encrypted, never returned.
    pub secret: bool,
    pub help: Option<String>,
}

/// The kind of value a field holds.
#[derive(Debug, Clone, Copy, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum FieldKindDto {
    Text,
    Url,
    Number,
    Bool,
}

/// A configured instance. Secrets appear only as set or not set.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct PluginInstanceDto {
    pub id: String,
    pub plugin: String,
    pub name: String,
    pub enabled: bool,
    /// Non-secret settings.
    #[ts(type = "Record<string, unknown>")]
    pub settings: Map<String, Value>,
    pub secrets: Vec<SecretStateDto>,
    /// Milliseconds since the Unix epoch.
    #[ts(type = "number")]
    pub created_at: i64,
    #[ts(type = "number")]
    pub updated_at: i64,
}

/// Whether a secret field holds a value.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct SecretStateDto {
    pub name: String,
    pub set: bool,
}

/// Body of `POST /api/plugin-instances`.
#[derive(Debug, Clone, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct CreatePluginInstance {
    pub plugin: String,
    pub name: String,
    pub enabled: bool,
    #[serde(default)]
    #[ts(type = "Record<string, unknown>")]
    pub settings: Map<String, Value>,
    /// Secret fields to set. A value sets it; null or an empty value clears it.
    #[serde(default)]
    pub secrets: HashMap<String, Option<String>>,
}

/// Body of `PUT /api/plugin-instances/{id}`. Secret fields left out keep their
/// current value.
#[derive(Debug, Clone, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct UpdatePluginInstance {
    pub name: String,
    pub enabled: bool,
    #[serde(default)]
    #[ts(type = "Record<string, unknown>")]
    pub settings: Map<String, Value>,
    #[serde(default)]
    pub secrets: HashMap<String, Option<String>>,
}

/// Body of `POST /api/plugins/{plugin}/test`: settings not saved yet.
#[derive(Debug, Clone, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct TestPluginSettings {
    #[serde(default)]
    #[ts(type = "Record<string, unknown>")]
    pub settings: Map<String, Value>,
    #[serde(default)]
    pub secrets: HashMap<String, String>,
}

/// The result of one health check.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct HealthCheckDto {
    pub healthy: bool,
    pub message: String,
    #[ts(type = "number | null")]
    pub latency_ms: Option<u64>,
}

/// An instance and its last health check, for `GET /api/providers/status`.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct ProviderStatusDto {
    pub instance_id: String,
    pub plugin: String,
    pub name: String,
    pub enabled: bool,
    /// The last check, or null when it has not run yet or the instance is disabled.
    pub last_check: Option<HealthCheckDto>,
    /// When the last check ran, in milliseconds since the Unix epoch.
    #[ts(type = "number | null")]
    pub checked_at: Option<i64>,
}

/// Body of `POST /api/plugins/stremio/manifest`.
#[derive(Debug, Clone, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct InspectStremioManifestRequest {
    pub install_url: String,
}

/// Sanitized rich metadata inspected from a Stremio add-on manifest.
///
/// Never echoes secret path tokens or query parameters embedded in `install_url`.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct StremioManifestPreviewDto {
    pub manifest_id: String,
    pub name: String,
    pub version: Option<String>,
    pub description: Option<String>,
    pub logo: Option<String>,
    pub background: Option<String>,
    pub resources: Vec<String>,
    pub types: Vec<String>,
    pub id_prefixes: Vec<String>,
    #[ts(type = "number")]
    pub catalog_count: usize,
    pub configurable: bool,
    pub configuration_required: bool,
    pub has_custom_config: bool,
    pub transport_host: String,
    pub configure_url: Option<String>,
    #[ts(type = "number")]
    pub latency_ms: u64,
}

impl StremioManifestPreviewDto {
    pub fn from_settings(settings: StremioSettings, latency_ms: u64) -> Self {
        Self {
            manifest_id: settings.manifest_id,
            name: settings.name,
            version: settings.version,
            description: settings.description,
            logo: settings.logo,
            background: settings.background,
            resources: settings.resources,
            types: settings.types,
            id_prefixes: settings.id_prefixes,
            catalog_count: settings.catalog_count,
            configurable: settings.configurable,
            configuration_required: settings.configuration_required,
            has_custom_config: settings.has_custom_config,
            transport_host: settings.transport_host,
            configure_url: settings.configure_url,
            latency_ms,
        }
    }
}

/// Response of `POST /api/plugin-instances/{id}/stremio-sync`.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct StremioSyncResponseDto {
    pub instance: PluginInstanceDto,
    pub manifest: StremioManifestPreviewDto,
}

impl From<&PluginDescriptor> for PluginDto {
    fn from(descriptor: &PluginDescriptor) -> Self {
        Self {
            plugin: descriptor.plugin.to_owned(),
            name: descriptor.name.to_owned(),
            ports: descriptor
                .ports
                .iter()
                .map(|port| PortKind::name(*port).to_owned())
                .collect(),
            fields: descriptor.fields.iter().map(FieldSpecDto::from).collect(),
        }
    }
}

impl From<&FieldSpec> for FieldSpecDto {
    fn from(field: &FieldSpec) -> Self {
        Self {
            name: field.name.to_owned(),
            label: field.label.to_owned(),
            kind: match field.kind {
                FieldKind::Text => FieldKindDto::Text,
                FieldKind::Url => FieldKindDto::Url,
                FieldKind::Number => FieldKindDto::Number,
                FieldKind::Bool => FieldKindDto::Bool,
            },
            required: field.required,
            secret: field.secret,
            help: field.help.map(str::to_owned),
        }
    }
}

impl From<InstanceView> for PluginInstanceDto {
    fn from(view: InstanceView) -> Self {
        Self {
            id: view.id,
            plugin: view.plugin,
            name: view.name,
            enabled: view.enabled,
            settings: view.settings,
            secrets: view
                .secrets
                .into_iter()
                .map(|state| SecretStateDto {
                    name: state.name,
                    set: state.set,
                })
                .collect(),
            created_at: view.created_at.millis(),
            updated_at: view.updated_at.millis(),
        }
    }
}

impl From<ProviderStatus> for HealthCheckDto {
    fn from(status: ProviderStatus) -> Self {
        Self {
            healthy: status.healthy,
            message: status.message,
            latency_ms: status.latency_ms,
        }
    }
}

impl From<InstanceStatus> for ProviderStatusDto {
    fn from(status: InstanceStatus) -> Self {
        let checked_at = status.last.as_ref().map(|last| last.checked_at.millis());
        Self {
            instance_id: status.id,
            plugin: status.plugin,
            name: status.name,
            enabled: status.enabled,
            last_check: status.last.map(|last| last.status.into()),
            checked_at,
        }
    }
}
