//! Reading and writing settings sections.

use std::{collections::BTreeMap, marker::PhantomData, sync::Arc};

use serde_json::{Map, Value};

use super::sections::{GeneralSettings, SettingsSection};
use crate::{
    app::events::EventBus,
    domain::{
        event::{DomainEvent, Topic},
        CoreError, FieldError,
    },
    ports::SettingsRepo,
};

/// Reads and writes settings sections, by type or by name.
pub struct SettingsService {
    repo: Arc<dyn SettingsRepo>,
    bus: Arc<EventBus>,
    sections: BTreeMap<&'static str, Box<dyn DynSection>>,
}

impl SettingsService {
    /// A service over the given store with every section of this build.
    pub fn new(repo: Arc<dyn SettingsRepo>, bus: Arc<EventBus>) -> Self {
        let mut sections: BTreeMap<&'static str, Box<dyn DynSection>> = BTreeMap::new();
        sections.insert(
            GeneralSettings::NAME,
            Box::new(Section::<GeneralSettings>(PhantomData)),
        );
        Self {
            repo,
            bus,
            sections,
        }
    }

    /// Adds a section defined outside the core, such as the download engine's.
    #[must_use]
    pub fn with_section<S: SettingsSection>(mut self) -> Self {
        self.sections
            .insert(S::NAME, Box::new(Section::<S>(PhantomData)));
        self
    }

    /// The names of every section.
    pub fn section_names(&self) -> Vec<&'static str> {
        self.sections.keys().copied().collect()
    }

    /// A section's values, or its defaults when nothing was stored.
    pub async fn get<S: SettingsSection>(&self) -> Result<S, CoreError> {
        match self.repo.get(S::NAME).await? {
            None => Ok(S::default()),
            Some(json) => serde_json::from_str(&json).map_err(|_| unreadable(S::NAME)),
        }
    }

    /// Validates and stores a section, then publishes one `settings` event.
    pub async fn set<S: SettingsSection>(&self, value: S) -> Result<S, CoreError> {
        let problems = value.validate();
        if !problems.is_empty() {
            return Err(CoreError::invalid_fields(
                "Some settings are not valid.",
                problems,
            ));
        }
        let json = serde_json::to_string(&value)
            .map_err(|_| CoreError::permanent("could not encode settings"))?;
        self.repo.put(S::NAME, &json).await?;
        self.changed(S::NAME);
        Ok(value)
    }

    /// A section by name, as JSON. `NotFound` for an unknown section.
    pub async fn get_json(&self, section: &str) -> Result<Value, CoreError> {
        let handler = self.section(section)?;
        let stored = self.repo.get(handler.name()).await?;
        handler.read(stored.as_deref())
    }

    /// Replaces a section by name from JSON. Missing fields take their defaults;
    /// unknown fields and invalid values are rejected with field-level errors.
    pub async fn set_json(&self, section: &str, value: Value) -> Result<Value, CoreError> {
        let handler = self.section(section)?;
        let normalized = handler.check(value)?;
        self.repo
            .put(handler.name(), &normalized.to_string())
            .await?;
        self.changed(handler.name());
        Ok(normalized)
    }

    fn changed(&self, section: &str) {
        self.bus.publish(
            Topic::Settings,
            DomainEvent::SettingsChanged {
                section: section.to_owned(),
            },
        );
    }

    fn section(&self, name: &str) -> Result<&dyn DynSection, CoreError> {
        self.sections.get(name).map(Box::as_ref).ok_or_else(|| {
            CoreError::not_found(format!("There is no settings section \"{name}\"."))
        })
    }
}

fn unreadable(section: &str) -> CoreError {
    CoreError::permanent(format!(
        "The stored \"{section}\" settings cannot be read; save them again."
    ))
}

fn invalid(problems: Vec<FieldError>) -> CoreError {
    CoreError::invalid_fields("Some settings are not valid.", problems)
}

/// A section handled by name, with its type erased.
trait DynSection: Send + Sync {
    fn name(&self) -> &'static str;
    fn read(&self, stored: Option<&str>) -> Result<Value, CoreError>;
    /// Validates input and returns the normalized value to store.
    fn check(&self, input: Value) -> Result<Value, CoreError>;
}

struct Section<S>(PhantomData<fn() -> S>);

impl<S: SettingsSection> DynSection for Section<S> {
    fn name(&self) -> &'static str {
        S::NAME
    }

    fn read(&self, stored: Option<&str>) -> Result<Value, CoreError> {
        let value: S = match stored {
            None => S::default(),
            Some(json) => serde_json::from_str(json).map_err(|_| unreadable(S::NAME))?,
        };
        encode(&value)
    }

    fn check(&self, input: Value) -> Result<Value, CoreError> {
        let Value::Object(fields) = input else {
            return Err(CoreError::invalid("Settings must be a JSON object."));
        };
        reject_unknown::<S>(&fields)?;
        let value = decode_fields::<S>(fields)?;
        let problems = value.validate();
        if !problems.is_empty() {
            return Err(invalid(problems));
        }
        encode(&value)
    }
}

fn encode<S: SettingsSection>(value: &S) -> Result<Value, CoreError> {
    serde_json::to_value(value).map_err(|_| CoreError::permanent("could not encode settings"))
}

/// Decodes field by field over the defaults, so a wrong type names its field.
fn decode_fields<S: SettingsSection>(fields: Map<String, Value>) -> Result<S, CoreError> {
    let Value::Object(mut merged) = encode(&S::default())? else {
        return Err(CoreError::permanent("settings defaults are not an object"));
    };
    let mut problems = Vec::new();
    for (name, value) in fields {
        let mut probe = merged.clone();
        probe.insert(name.clone(), value.clone());
        if serde_json::from_value::<S>(Value::Object(probe)).is_err() {
            problems.push(FieldError {
                field: name,
                message: "Wrong type of value.".into(),
            });
        } else {
            merged.insert(name, value);
        }
    }
    if !problems.is_empty() {
        return Err(invalid(problems));
    }
    serde_json::from_value(Value::Object(merged)).map_err(|_| unreadable(S::NAME))
}

fn reject_unknown<S: SettingsSection>(fields: &Map<String, Value>) -> Result<(), CoreError> {
    let known = match encode(&S::default())? {
        Value::Object(map) => map,
        _ => Map::new(),
    };
    let unknown: Vec<FieldError> = fields
        .keys()
        .filter(|name| !known.contains_key(*name))
        .map(|name| FieldError {
            field: name.clone(),
            message: "Unknown setting.".into(),
        })
        .collect();
    if unknown.is_empty() {
        Ok(())
    } else {
        Err(CoreError::invalid_fields(
            "Some settings are not known.",
            unknown,
        ))
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::{domain::ErrorClass, testing::InMemorySettingsRepo};

    fn service() -> (SettingsService, Arc<EventBus>) {
        let bus = Arc::new(EventBus::new(16, 16));
        let repo = Arc::new(InMemorySettingsRepo::new());
        (SettingsService::new(repo, Arc::clone(&bus)), bus)
    }

    #[tokio::test]
    async fn defaults_until_written_then_round_trip() {
        let (settings, _) = service();
        assert_eq!(
            settings.get::<GeneralSettings>().await.unwrap(),
            GeneralSettings::default()
        );
        let wanted = GeneralSettings {
            instance_name: "Home".into(),
            public_url: Some("http://flasharr:8484".into()),
        };
        settings.set(wanted.clone()).await.unwrap();
        assert_eq!(settings.get::<GeneralSettings>().await.unwrap(), wanted);
        assert_eq!(
            settings.get_json("general").await.unwrap()["instance_name"],
            "Home"
        );
        assert_eq!(settings.section_names(), vec!["general"]);
    }

    #[tokio::test]
    async fn one_event_per_write_and_none_for_a_rejected_write() {
        let (settings, bus) = service();
        let mut events = bus.receiver();
        settings
            .set_json("general", json!({ "instance_name": "A" }))
            .await
            .unwrap();
        settings.set(GeneralSettings::default()).await.unwrap();
        assert!(settings
            .set_json("general", json!({ "instance_name": "" }))
            .await
            .is_err());
        let mut seen = Vec::new();
        while let Ok(envelope) = events.try_recv() {
            seen.push((
                envelope.topic_key.clone(),
                envelope.seq,
                envelope.event.clone(),
            ));
        }
        let changed = DomainEvent::SettingsChanged {
            section: "general".into(),
        };
        assert_eq!(
            seen,
            vec![
                ("settings".into(), 1, changed.clone()),
                ("settings".into(), 2, changed)
            ]
        );
    }

    #[tokio::test]
    async fn invalid_values_name_their_fields() {
        let (settings, _) = service();
        let error = settings
            .set_json(
                "general",
                json!({ "instance_name": "", "public_url": "ftp://x" }),
            )
            .await
            .unwrap_err();
        assert_eq!(error.class(), &ErrorClass::Invalid);
        let fields: Vec<&str> = error.fields().iter().map(|f| f.field.as_str()).collect();
        assert_eq!(fields, vec!["instance_name", "public_url"]);
    }

    #[tokio::test]
    async fn unknown_fields_wrong_types_and_unknown_sections_are_rejected() {
        let (settings, _) = service();
        let unknown = settings
            .set_json("general", json!({ "colour": "red" }))
            .await
            .unwrap_err();
        assert_eq!(unknown.fields()[0].field, "colour");
        let wrong = settings
            .set_json("general", json!({ "instance_name": 5 }))
            .await
            .unwrap_err();
        assert_eq!(wrong.class(), &ErrorClass::Invalid);
        assert_eq!(wrong.fields()[0].field, "instance_name");
        let not_object = settings.set_json("general", json!([1])).await.unwrap_err();
        assert_eq!(not_object.class(), &ErrorClass::Invalid);
        let missing = settings.get_json("nope").await.unwrap_err();
        assert_eq!(missing.class(), &ErrorClass::NotFound);
    }

    #[tokio::test]
    async fn missing_fields_take_defaults() {
        let (settings, _) = service();
        let saved = settings.set_json("general", json!({})).await.unwrap();
        assert_eq!(
            saved,
            json!({ "instance_name": "Flasharr", "public_url": null })
        );
    }
}
