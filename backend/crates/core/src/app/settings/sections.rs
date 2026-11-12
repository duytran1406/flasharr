//! The settings sections of this build.

use serde::{de::DeserializeOwned, Deserialize, Serialize};

use crate::domain::FieldError;

/// One settings section: a name, defaults and validation.
///
/// Fields must not use `skip_serializing_if`: the set of field names is taken
/// from the serialized default, and a write naming any other field is rejected.
pub trait SettingsSection:
    Serialize + DeserializeOwned + Default + Clone + Send + Sync + 'static
{
    /// The section name in the API and the store.
    const NAME: &'static str;

    /// Field-level problems; empty when the values are acceptable.
    fn validate(&self) -> Vec<FieldError>;
}

/// Settings that apply to the whole instance.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct GeneralSettings {
    /// Shown in the browser title and the sidebar. 1 to 64 characters.
    pub instance_name: String,
    /// The address Sonarr and Radarr use to reach Flasharr, for links it hands
    /// them. Absolute http or https URL without credentials. `None` until set.
    pub public_url: Option<String>,
}

impl Default for GeneralSettings {
    fn default() -> Self {
        Self {
            instance_name: "Flasharr".to_owned(),
            public_url: None,
        }
    }
}

impl SettingsSection for GeneralSettings {
    const NAME: &'static str = "general";

    fn validate(&self) -> Vec<FieldError> {
        let mut problems = Vec::new();
        let name_len = self.instance_name.trim().chars().count();
        if !(1..=64).contains(&name_len) {
            problems.push(field("instance_name", "Must be 1 to 64 characters."));
        }
        if let Some(url) = &self.public_url {
            if let Err(message) = check_http_url(url) {
                problems.push(field("public_url", message));
            }
        }
        problems
    }
}

fn field(name: &str, message: &str) -> FieldError {
    FieldError {
        field: name.to_owned(),
        message: message.to_owned(),
    }
}

/// Accepts `http://host[:port][/path]` and `https://…`, without user info,
/// whitespace, query or fragment. Also used for URL fields of plugin settings.
pub fn check_http_url(url: &str) -> Result<(), &'static str> {
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
        .ok_or("Must start with http:// or https://.")?;
    if url.chars().any(char::is_whitespace) {
        return Err("Must not contain spaces.");
    }
    let authority = rest.split('/').next().unwrap_or("");
    if authority.is_empty() {
        return Err("Must include a host name.");
    }
    if authority.contains('@') {
        return Err("Must not contain a user name or password.");
    }
    if rest.contains(['?', '#']) {
        return Err("Must not contain a query or fragment.");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with_url(url: &str) -> GeneralSettings {
        GeneralSettings {
            public_url: Some(url.to_owned()),
            ..GeneralSettings::default()
        }
    }

    #[test]
    fn defaults_are_valid() {
        assert!(GeneralSettings::default().validate().is_empty());
    }

    #[test]
    fn instance_name_length_is_checked() {
        for bad in [String::new(), "   ".to_owned(), "x".repeat(65)] {
            let settings = GeneralSettings {
                instance_name: bad.clone(),
                public_url: None,
            };
            assert_eq!(settings.validate()[0].field, "instance_name", "{bad:?}");
        }
        let ok = GeneralSettings {
            instance_name: "x".repeat(64),
            public_url: None,
        };
        assert!(ok.validate().is_empty());
    }

    #[test]
    fn public_url_must_be_plain_http_or_https() {
        for good in [
            "http://flasharr:8484",
            "https://media.example/flasharr",
            "http://10.0.0.5",
        ] {
            assert!(with_url(good).validate().is_empty(), "{good}");
        }
        for bad in [
            "ftp://x",
            "flasharr:8484",
            "http://",
            "http://user:pw@host",
            "http://host/?a=1",
            "http://host/#x",
            "http://ho st",
        ] {
            let problems = with_url(bad).validate();
            assert_eq!(problems.len(), 1, "{bad}");
            assert_eq!(problems[0].field, "public_url", "{bad}");
        }
    }
}
