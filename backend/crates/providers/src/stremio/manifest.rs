//! Stremio add-on manifest and install URL parsing.

use flasharr_core::domain::CoreError;
use reqwest::Url;
use serde::{Deserialize, Serialize};

/// Add-on-level behavior hints from Stremio manifest v3 (`behaviorHints`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ManifestBehaviorHints {
    #[serde(default)]
    pub adult: bool,
    #[serde(default)]
    pub p2p: bool,
    #[serde(default)]
    pub configurable: bool,
    #[serde(default)]
    pub configuration_required: bool,
}

/// The manifest read from an add-on's install URL.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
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
    pub background: Option<String>,
    #[serde(default)]
    pub resources: Vec<serde_json::Value>,
    #[serde(default)]
    pub types: Vec<String>,
    /// Id prefixes this add-on declares support for (for example `["tmdb:"]`).
    #[serde(default)]
    pub id_prefixes: Option<Vec<String>>,
    #[serde(default)]
    pub catalogs: Vec<serde_json::Value>,
    #[serde(default)]
    pub behavior_hints: ManifestBehaviorHints,
}

impl Manifest {
    /// Trimmed non-empty version string without control characters, capped at 64 chars.
    pub fn clean_version(&self) -> Option<String> {
        clean_text(&self.version, 64)
    }

    /// Trimmed non-empty description without inline control noise, capped at 512 chars.
    pub fn clean_description(&self) -> Option<String> {
        let normalized: String = self
            .description
            .chars()
            .map(|ch| {
                if ch == '\n' || ch == '\r' || ch == '\t' {
                    ' '
                } else {
                    ch
                }
            })
            .filter(|ch| !ch.is_control())
            .collect();
        let collapsed = normalized.split_whitespace().collect::<Vec<_>>().join(" ");
        clean_text(&collapsed, 512)
    }

    /// Safe `https://` logo URL without credentials or control characters.
    pub fn safe_logo(&self) -> Option<String> {
        self.logo.as_deref().and_then(sanitize_https_asset_url)
    }

    /// Safe `https://` background URL without credentials or control characters.
    pub fn safe_background(&self) -> Option<String> {
        self.background
            .as_deref()
            .and_then(sanitize_https_asset_url)
    }

    /// Unique resource names declared by the manifest (handles both string entries
    /// like `"stream"` and v3 object entries like `{"name": "stream", "types": [...]}`).
    pub fn resource_names(&self) -> Vec<String> {
        let mut out = Vec::new();
        for resource in &self.resources {
            let name = match resource {
                serde_json::Value::String(s) => Some(s.as_str()),
                serde_json::Value::Object(obj) => obj.get("name").and_then(|v| v.as_str()),
                _ => None,
            };
            if let Some(clean) = name.and_then(|s| clean_text(s, 48)) {
                push_unique(&mut out, clean);
            }
        }
        if !self.catalogs.is_empty() && !out.iter().any(|r| r == "catalog") {
            push_unique(&mut out, "catalog".to_owned());
        }
        out
    }

    /// Media types declared across top-level `types` and resource objects (for example
    /// `["movie", "series", "anime"]`), deduplicated in declaration order.
    pub fn merged_types(&self) -> Vec<String> {
        let mut out = Vec::new();
        for kind in &self.types {
            if let Some(clean) = clean_text(kind, 48) {
                push_unique(&mut out, clean);
            }
        }
        for resource in &self.resources {
            if let Some(types) = resource
                .as_object()
                .and_then(|obj| obj.get("types"))
                .and_then(|v| v.as_array())
            {
                for kind in types.iter().filter_map(|v| v.as_str()) {
                    if let Some(clean) = clean_text(kind, 48) {
                        push_unique(&mut out, clean);
                    }
                }
            }
        }
        out
    }

    /// Id prefixes declared across top-level `idPrefixes` and resource-level `idPrefixes`
    /// (for example `["tt", "tmdb:", "kitsu:"]`), deduplicated in declaration order.
    pub fn merged_id_prefixes(&self) -> Vec<String> {
        let mut out = Vec::new();
        if let Some(prefixes) = &self.id_prefixes {
            for prefix in prefixes {
                if let Some(clean) = clean_text(prefix, 48) {
                    push_unique(&mut out, clean);
                }
            }
        }
        for resource in &self.resources {
            if let Some(prefixes) = resource
                .as_object()
                .and_then(|obj| obj.get("idPrefixes"))
                .and_then(|v| v.as_array())
            {
                for prefix in prefixes.iter().filter_map(|v| v.as_str()) {
                    if let Some(clean) = clean_text(prefix, 48) {
                        push_unique(&mut out, clean);
                    }
                }
            }
        }
        out
    }

    /// Number of catalog definitions declared by the manifest.
    pub fn catalog_count(&self) -> usize {
        self.catalogs.len()
    }

    /// Whether the add-on exposes a `/configure` UI.
    pub fn configurable(&self) -> bool {
        self.behavior_hints.configurable
    }

    /// Whether configuration is mandatory before the add-on serves streams.
    pub fn configuration_required(&self) -> bool {
        self.behavior_hints.configuration_required
    }
}

fn push_unique(out: &mut Vec<String>, item: String) {
    if !out.contains(&item) {
        out.push(item);
    }
}

fn clean_text(input: &str, max_chars: usize) -> Option<String> {
    let trimmed = input.trim();
    if trimmed.is_empty() || has_control_chars(trimmed) {
        return None;
    }
    Some(truncate_chars(trimmed, max_chars))
}

/// Truncates `text` to at most `max_chars` Unicode scalar values.
pub fn truncate_chars(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        return text.to_owned();
    }
    if max_chars <= 1 {
        return text.chars().take(max_chars).collect();
    }
    let mut out: String = text.chars().take(max_chars - 1).collect();
    out.push('…');
    out
}

fn sanitize_https_asset_url(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 512 || has_control_chars(trimmed) {
        return None;
    }
    let parsed = Url::parse(trimmed).ok()?;
    if parsed.scheme() != "https"
        || !parsed.username().is_empty()
        || parsed.password().is_some()
        || parsed.host_str().is_none()
    {
        return None;
    }
    Some(parsed.to_string())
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
        Url::parse(input.trim()).map_err(|_| CoreError::invalid("Invalid install URL."))?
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
    if manifest.id.trim().is_empty() || manifest.id.len() > 128 || has_control_chars(&manifest.id) {
        return Err(CoreError::invalid("Add-on id is invalid."));
    }
    if manifest.name.trim().is_empty()
        || manifest.name.len() > 128
        || has_control_chars(&manifest.name)
    {
        return Err(CoreError::invalid("Add-on name is invalid."));
    }
    if !manifest_has_stream_resource(manifest) {
        return Err(CoreError::invalid(
            "Add-on must provide movie or series streams.",
        ));
    }
    if !manifest
        .merged_types()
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
        .merged_types()
        .into_iter()
        .filter(|kind| kind == "movie" || kind == "series")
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
            ..Manifest::default()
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
            resources: vec![serde_json::json!("stream")],
            types: vec![
                "movie".into(),
                "channel".into(),
                "series".into(),
                "tv".into(),
            ],
            ..Manifest::default()
        };
        assert_eq!(stream_types(&manifest), vec!["movie", "series"]);
    }

    #[test]
    fn rich_v3_manifest_extracts_object_resources_prefixes_catalogs_and_hints() {
        let raw = serde_json::json!({
            "id": "com.stremio.torrentio.addon",
            "name": "Torrentio",
            "version": "0.0.15",
            "description": "Provides torrent streams\nfrom scraped torrent providers.",
            "logo": "https://torrentio.strem.fun/images/logo_v1.png",
            "background": "http://insecure.example/bg.png",
            "resources": [
                "catalog",
                {
                    "name": "stream",
                    "types": ["movie", "series", "anime"],
                    "idPrefixes": ["tt", "kitsu"]
                },
                {
                    "name": "subtitles",
                    "types": ["movie", "series"],
                    "idPrefixes": ["tt", "tmdb:"]
                }
            ],
            "types": ["movie", "series"],
            "idPrefixes": ["tt"],
            "catalogs": [
                { "type": "movie", "id": "top" },
                { "type": "anime", "id": "kitsu" }
            ],
            "behaviorHints": {
                "configurable": true,
                "configurationRequired": false
            }
        });

        let manifest: Manifest = serde_json::from_value(raw).unwrap();
        assert!(validate_manifest(&manifest).is_ok());
        assert_eq!(manifest.clean_version().as_deref(), Some("0.0.15"));
        assert_eq!(
            manifest.clean_description().as_deref(),
            Some("Provides torrent streams from scraped torrent providers.")
        );
        assert_eq!(
            manifest.safe_logo().as_deref(),
            Some("https://torrentio.strem.fun/images/logo_v1.png")
        );
        // Plain HTTP background is stripped by asset sanitization.
        assert_eq!(manifest.safe_background(), None);
        assert_eq!(
            manifest.resource_names(),
            vec!["catalog", "stream", "subtitles"]
        );
        assert_eq!(manifest.merged_types(), vec!["movie", "series", "anime"]);
        assert_eq!(manifest.merged_id_prefixes(), vec!["tt", "kitsu", "tmdb:"]);
        assert_eq!(manifest.catalog_count(), 2);
        assert!(manifest.configurable());
        assert!(!manifest.configuration_required());
    }

    #[test]
    fn safe_logo_rejects_non_https_and_credential_urls() {
        for bad in [
            "javascript:alert(1)",
            "http://example.com/logo.png",
            "https://user:secret@example.com/logo.png",
            "data:image/png;base64,AAAA",
            "",
        ] {
            let m = Manifest {
                id: "x".into(),
                name: "X".into(),
                logo: Some(bad.into()),
                ..Manifest::default()
            };
            assert_eq!(m.safe_logo(), None, "{bad}");
        }
    }
}
