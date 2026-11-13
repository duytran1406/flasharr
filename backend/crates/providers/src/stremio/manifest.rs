//! Stremio add-on manifest and install URL parsing.

use flasharr_core::domain::CoreError;
use reqwest::Url;
use serde::{Deserialize, Serialize};

/// The manifest read from an add-on's install URL.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Manifest {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub logo: Option<String>,
    #[serde(default)]
    pub resources: Vec<serde_json::Value>,
    #[serde(default)]
    pub types: Vec<String>,
    /// Id prefixes this add-on declares support for (for example `["tmdb:"]`).
    #[serde(default)]
    pub id_prefixes: Option<Vec<String>>,
}

/// Normalizes an install URL to `https` and ending in `/manifest.json`.
///
/// Spec rules 1-3, KEEP. Fixes rule 37 (suspected) by reading `idPrefixes`
/// from the manifest for B-SRCH-27.
pub fn parse_install_url(input: &str) -> Result<Url, CoreError> {
    let mut url = if input
        .trim_start()
        .to_ascii_lowercase()
        .starts_with("stremio://")
    {
        // The prefix check is case-insensitive (fixes stremio spec r3, FIX edge case).
        Url::parse(&format!(
            "https://{}",
            input.trim_start()[10..].trim_start_matches('/')
        ))
        .map_err(|_| CoreError::invalid("Invalid install URL."))?
    } else {
        Url::parse(input).map_err(|_| CoreError::invalid("Invalid install URL."))?
    };

    if url.scheme() != "https" {
        return Err(CoreError::invalid("HTTPS required."));
    }
    if !url.username().is_empty() || url.password().is_some() || url.host_str().is_none() {
        return Err(CoreError::invalid("Invalid authority in URL."));
    }

    let path = url.path().trim_end_matches('/');
    let base = path.strip_suffix("/manifest.json").unwrap_or(path);
    url.set_path(&format!("{base}/manifest.json"));
    url.set_fragment(None);

    Ok(url)
}

/// Checks whether the manifest is valid for Flasharr.
pub fn validate_manifest(manifest: &Manifest) -> Result<(), CoreError> {
    if manifest.id.is_empty() || manifest.id.len() > 128 || has_control_chars(&manifest.id) {
        return Err(CoreError::invalid("Add-on id is invalid."));
    }
    if manifest.name.is_empty() || manifest.name.len() > 128 || has_control_chars(&manifest.name) {
        return Err(CoreError::invalid("Add-on name is invalid."));
    }
    if !manifest_has_stream_resource(manifest) {
        return Err(CoreError::invalid(
            "Add-on must provide movie or series streams.",
        ));
    }
    if !manifest
        .types
        .iter()
        .any(|kind| kind == "movie" || kind == "series")
    {
        return Err(CoreError::invalid(
            "Add-on must provide movie or series streams.",
        ));
    }
    Ok(())
}

fn manifest_has_stream_resource(manifest: &Manifest) -> bool {
    manifest.resources.iter().any(|resource| match resource {
        serde_json::Value::String(name) => name == "stream",
        serde_json::Value::Object(obj) => obj
            .get("name")
            .and_then(|v| v.as_str())
            .is_some_and(|name| name == "stream"),
        _ => false,
    })
}

fn has_control_chars(text: &str) -> bool {
    text.chars().any(|c| c.is_control())
}

/// The stream types an add-on supports (filtered to movie and series).
pub fn stream_types(manifest: &Manifest) -> Vec<String> {
    manifest
        .types
        .iter()
        .filter(|kind| *kind == "movie" || *kind == "series")
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stremio_scheme_becomes_https() {
        assert_eq!(
            parse_install_url("stremio://example.com/addon/manifest.json")
                .unwrap()
                .as_str(),
            "https://example.com/addon/manifest.json"
        );
    }

    #[test]
    fn case_insensitive_stremio_scheme() {
        assert_eq!(
            parse_install_url("STREMIO://host/path").unwrap().as_str(),
            "https://host/path/manifest.json"
        );
    }

    #[test]
    fn path_normalizes_to_manifest_json() {
        for input in [
            "https://example.com/addon",
            "https://example.com/addon/",
            "https://example.com/addon/manifest.json",
        ] {
            assert_eq!(
                parse_install_url(input).unwrap().as_str(),
                "https://example.com/addon/manifest.json",
                "{input}"
            );
        }
    }

    #[test]
    fn query_kept_fragment_removed() {
        assert_eq!(
            parse_install_url("https://example.com/addon?config=x#hash")
                .unwrap()
                .as_str(),
            "https://example.com/addon/manifest.json?config=x"
        );
    }

    #[test]
    fn http_and_user_info_rejected() {
        for input in [
            "http://example.com/addon",
            "https://user:pw@example.com/addon",
            "ftp://example.com/addon",
        ] {
            assert!(parse_install_url(input).is_err(), "{input}");
        }
    }

    #[test]
    fn manifest_validation() {
        let valid = Manifest {
            id: "valid".into(),
            name: "Valid".into(),
            version: "1".into(),
            description: String::new(),
            logo: None,
            resources: vec![serde_json::json!("stream")],
            types: vec!["movie".into()],
            id_prefixes: None,
        };
        assert!(validate_manifest(&valid).is_ok());

        let mut no_id = valid.clone();
        no_id.id.clear();
        assert!(validate_manifest(&no_id).is_err());

        let mut no_stream = valid.clone();
        no_stream.resources = vec![serde_json::json!("catalog")];
        assert!(validate_manifest(&no_stream).is_err());

        let mut no_types = valid.clone();
        no_types.types = vec!["channel".into()];
        assert!(validate_manifest(&no_types).is_err());
    }

    #[test]
    fn stream_types_filtered() {
        let manifest = Manifest {
            id: "test".into(),
            name: "Test".into(),
            version: String::new(),
            description: String::new(),
            logo: None,
            resources: vec![serde_json::json!("stream")],
            types: vec![
                "movie".into(),
                "channel".into(),
                "series".into(),
                "tv".into(),
            ],
            id_prefixes: None,
        };
        assert_eq!(stream_types(&manifest), vec!["movie", "series"]);
    }
}
