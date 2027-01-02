//! Configured plugin instances: create, read, update, delete and test.
//!
//! Secrets are written to the secret store under the instance id and are never
//! returned; a view says only whether each secret field is set.

use std::{collections::HashMap, sync::Arc};

use serde_json::{Map, Value};

use super::{
    descriptor::PluginDescriptor,
    health::{CheckResult, HealthMonitor, run_check},
};
use crate::{
    app::{
        events::EventBus,
        registry::{Registry, parse_settings},
    },
    domain::{
        CoreError, FieldError,
        event::{DomainEvent, Topic},
        time::Timestamp,
    },
    ports::{
        Clock, IdGenerator, PluginInstanceRecord, PluginInstanceRepo, ProviderStatus, Secret,
        SecretStore,
    },
};

/// The settings section name published when instances change.
pub const INSTANCES_SECTION: &str = "plugin_instances";

/// Whether one secret field holds a value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SecretState {
    pub name: String,
    pub set: bool,
}

/// An instance as the API shows it: settings, and secrets only as set or not set.
#[derive(Debug, Clone, PartialEq)]
pub struct InstanceView {
    pub id: String,
    pub plugin: String,
    pub name: String,
    pub enabled: bool,
    pub settings: Map<String, Value>,
    pub secrets: Vec<SecretState>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// What a create or update sends.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct InstanceInput {
    pub name: String,
    pub enabled: bool,
    pub settings: Map<String, Value>,
    /// Secret fields to change: a value sets it, `None` or an empty value clears
    /// it. A field left out keeps its current value.
    pub secrets: HashMap<String, Option<String>>,
}

/// An instance and its last health check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstanceStatus {
    pub id: String,
    pub plugin: String,
    pub name: String,
    pub enabled: bool,
    pub last: Option<CheckResult>,
}

/// Manages configured instances and keeps the registry in step.
pub struct PluginService {
    registry: Arc<Registry>,
    repo: Arc<dyn PluginInstanceRepo>,
    secrets: Arc<dyn SecretStore>,
    bus: Arc<EventBus>,
    clock: Arc<dyn Clock>,
    ids: Arc<dyn IdGenerator>,
    health: Arc<HealthMonitor>,
}

/// The storage and services a [`PluginService`] works with.
pub struct PluginServiceParts {
    pub registry: Arc<Registry>,
    pub repo: Arc<dyn PluginInstanceRepo>,
    pub secrets: Arc<dyn SecretStore>,
    pub bus: Arc<EventBus>,
    pub clock: Arc<dyn Clock>,
    pub ids: Arc<dyn IdGenerator>,
    pub health: Arc<HealthMonitor>,
}

impl PluginService {
    pub fn new(parts: PluginServiceParts) -> Self {
        Self {
            registry: parts.registry,
            repo: parts.repo,
            secrets: parts.secrets,
            bus: parts.bus,
            clock: parts.clock,
            ids: parts.ids,
            health: parts.health,
        }
    }

    pub fn registry(&self) -> &Registry {
        &self.registry
    }

    /// Every instance.
    pub async fn list(&self) -> Result<Vec<InstanceView>, CoreError> {
        let mut views = Vec::new();
        for record in self.repo.list().await? {
            views.push(self.view(record).await?);
        }
        Ok(views)
    }

    /// One instance. `NotFound` when it does not exist.
    pub async fn get(&self, id: &str) -> Result<InstanceView, CoreError> {
        let record = self.record(id).await?;
        self.view(record).await
    }

    /// Creates an instance of a plugin type.
    pub async fn create(
        &self,
        plugin: &str,
        input: InstanceInput,
    ) -> Result<InstanceView, CoreError> {
        let descriptor = self.registry.descriptor(plugin)?;
        check_input(descriptor, &input, &HashMap::new())?;
        let now = self.clock.now();
        let record = PluginInstanceRecord {
            id: self.ids.new_id(),
            plugin: plugin.to_owned(),
            name: input.name.trim().to_owned(),
            enabled: input.enabled,
            settings_json: Value::Object(input.settings.clone()).to_string(),
            created_at: now,
            updated_at: now,
        };
        self.repo.upsert(&record).await?;
        self.apply_secrets(&record.id, &input.secrets).await?;
        self.after_change(&record.id, record.enabled).await?;
        self.view(record).await
    }

    /// Replaces an instance's name, enabled flag and settings, and changes the
    /// secrets it names.
    pub async fn update(&self, id: &str, input: InstanceInput) -> Result<InstanceView, CoreError> {
        let existing = self.record(id).await?;
        let descriptor = self.registry.descriptor(&existing.plugin)?;
        let current = self.secret_states(descriptor, id).await?;
        check_input(descriptor, &input, &current)?;
        let record = PluginInstanceRecord {
            name: input.name.trim().to_owned(),
            enabled: input.enabled,
            settings_json: Value::Object(input.settings.clone()).to_string(),
            updated_at: self.clock.now(),
            ..existing
        };
        self.repo.upsert(&record).await?;
        self.apply_secrets(id, &input.secrets).await?;
        self.after_change(id, record.enabled).await?;
        self.view(record).await
    }

    /// Deletes an instance and every secret it had. Deleting a missing one is `Ok`.
    pub async fn delete(&self, id: &str) -> Result<(), CoreError> {
        self.repo.delete(id).await?;
        self.registry.remove(id);
        self.secrets.delete_scope(id).await?;
        self.registry.remove(id);
        self.health.forget(id);
        self.publish_change();
        Ok(())
    }

    /// Runs one health check of a stored instance now. A live instance's result
    /// is recorded; a disabled one is built just for the check.
    pub async fn test(&self, id: &str) -> Result<ProviderStatus, CoreError> {
        if let Some(status) = self.health.check_one(id).await {
            return Ok(status);
        }
        let record = self.record(id).await?;
        let config = self.registry.config_for(&record).await?;
        let descriptor = self.registry.descriptor(&record.plugin)?;
        Ok(match descriptor.factory.build(&config) {
            Ok(instance) => run_check(instance.health.as_ref()).await,
            Err(error) => unhealthy(error.message()),
        })
    }

    /// Checks settings that are not saved yet.
    pub async fn test_unsaved(
        &self,
        plugin: &str,
        settings: Map<String, Value>,
        secrets: HashMap<String, String>,
    ) -> Result<ProviderStatus, CoreError> {
        let descriptor = self.registry.descriptor(plugin)?;
        let mut problems = unknown_secret_fields(descriptor, secrets.keys());
        let set = |name: &str| {
            secrets
                .get(name)
                .is_some_and(|value| !value.trim().is_empty())
        };
        problems.extend(descriptor.validate(&settings, &set));
        if !problems.is_empty() {
            return Err(CoreError::invalid_fields(
                "Some settings are not valid.",
                problems,
            ));
        }
        let secrets = secrets
            .into_iter()
            .filter(|(_, value)| !value.trim().is_empty())
            .map(|(name, value)| (name, Secret::new(value)))
            .collect();
        Ok(
            match self.registry.build_unsaved(plugin, settings, secrets) {
                Ok(instance) => run_check(instance.health.as_ref()).await,
                Err(error) => unhealthy(error.message()),
            },
        )
    }

    /// Every instance with its last health check.
    pub async fn statuses(&self) -> Result<Vec<InstanceStatus>, CoreError> {
        Ok(self
            .repo
            .list()
            .await?
            .into_iter()
            .map(|record| InstanceStatus {
                last: self.health.last(&record.id),
                id: record.id,
                plugin: record.plugin,
                name: record.name,
                enabled: record.enabled,
            })
            .collect())
    }

    /// Runs live health checks across all enabled plugin instances in parallel
    /// (each bounded by `HEALTH_CHECK_TIMEOUT`) and returns the refreshed statuses.
    pub async fn check_all_now(&self) -> Result<Vec<InstanceStatus>, CoreError> {
        self.health.check_all().await;
        self.statuses().await
    }

    async fn record(&self, id: &str) -> Result<PluginInstanceRecord, CoreError> {
        self.repo
            .get(id)
            .await?
            .ok_or_else(|| CoreError::not_found("There is no such plugin instance."))
    }

    async fn view(&self, record: PluginInstanceRecord) -> Result<InstanceView, CoreError> {
        let descriptor = self.registry.descriptor(&record.plugin)?;
        let states = self.secret_states(descriptor, &record.id).await?;
        let mut secrets: Vec<SecretState> = states
            .into_iter()
            .map(|(name, set)| SecretState { name, set })
            .collect();
        secrets.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(InstanceView {
            settings: parse_settings(&record.settings_json)?,
            id: record.id,
            plugin: record.plugin,
            name: record.name,
            enabled: record.enabled,
            secrets,
            created_at: record.created_at,
            updated_at: record.updated_at,
        })
    }

    async fn secret_states(
        &self,
        descriptor: &PluginDescriptor,
        id: &str,
    ) -> Result<HashMap<String, bool>, CoreError> {
        let mut states = HashMap::new();
        for field in descriptor.fields.iter().filter(|field| field.secret) {
            states.insert(
                field.name.to_owned(),
                self.secrets.is_set(id, field.name).await?,
            );
        }
        Ok(states)
    }

    async fn apply_secrets(
        &self,
        id: &str,
        changes: &HashMap<String, Option<String>>,
    ) -> Result<(), CoreError> {
        for (name, value) in changes {
            match value.as_deref().filter(|value| !value.trim().is_empty()) {
                Some(value) => self.secrets.put(id, name, &Secret::new(value)).await?,
                None => self.secrets.delete(id, name).await?,
            }
        }
        Ok(())
    }

    async fn after_change(&self, id: &str, enabled: bool) -> Result<(), CoreError> {
        self.registry.rebuild(id).await?;
        if !enabled {
            self.health.forget(id);
        }
        self.publish_change();
        Ok(())
    }

    fn publish_change(&self) {
        self.bus.publish(
            Topic::Settings,
            DomainEvent::SettingsChanged {
                section: INSTANCES_SECTION.to_owned(),
            },
        );
    }
}

fn unhealthy(message: &str) -> ProviderStatus {
    ProviderStatus {
        healthy: false,
        message: message.to_owned(),
        latency_ms: None,
    }
}

/// Validates name, settings and secret changes. `current` says which secrets
/// are set now (empty for a new instance).
fn check_input(
    descriptor: &PluginDescriptor,
    input: &InstanceInput,
    current: &HashMap<String, bool>,
) -> Result<(), CoreError> {
    let mut problems = Vec::new();
    let name_len = input.name.trim().chars().count();
    if !(1..=64).contains(&name_len) {
        problems.push(FieldError {
            field: "name".into(),
            message: "Must be 1 to 64 characters.".into(),
        });
    }
    problems.extend(unknown_secret_fields(descriptor, input.secrets.keys()));
    let will_be_set = |name: &str| match input.secrets.get(name) {
        Some(change) => change
            .as_deref()
            .is_some_and(|value| !value.trim().is_empty()),
        None => current.get(name).copied().unwrap_or(false),
    };
    problems.extend(descriptor.validate(&input.settings, &will_be_set));
    if problems.is_empty() {
        Ok(())
    } else {
        Err(CoreError::invalid_fields(
            "Some settings are not valid.",
            problems,
        ))
    }
}

fn unknown_secret_fields<'a>(
    descriptor: &PluginDescriptor,
    names: impl Iterator<Item = &'a String>,
) -> Vec<FieldError> {
    names
        .filter(|name| !descriptor.field(name).is_some_and(|field| field.secret))
        .map(|name| FieldError {
            field: name.clone(),
            message: "Not a secret field of this plugin.".into(),
        })
        .collect()
}

#[cfg(test)]
#[path = "service_tests.rs"]
mod tests;
