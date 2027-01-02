use crate::common::net_guard::{is_blocked_hostname, is_disallowed_ip};
use flasharr_core::domain::CoreError;
use reqwest::{
    Url,
    header::{HeaderName, HeaderValue},
};
use serde::Deserialize;
use std::{collections::BTreeMap, net::IpAddr};

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    #[serde(default = "generic")]
    pub preset: String,
    pub base_url: String,
    #[serde(default)]
    pub mirror_urls: Vec<String>,
    #[serde(default = "timeout")]
    pub timeout_ms: u64,
    #[serde(default)]
    pub remote_manifest_url: Option<String>,
    #[serde(default)]
    pub headers: BTreeMap<String, String>,
    #[serde(default)]
    pub aes_key: Option<String>,
}
fn generic() -> String {
    "generic".into()
}
fn timeout() -> u64 {
    10_000
}

impl Settings {
    pub fn parse(mut value: serde_json::Value) -> Result<Self, CoreError> {
        if let Some(raw) = value.get("mirror_urls").and_then(serde_json::Value::as_str) {
            value["mirror_urls"] = serde_json::from_str(raw)
                .map_err(|_| CoreError::invalid("Mirrors must be a JSON array"))?;
        }
        if let Some(raw) = value.get("headers").and_then(serde_json::Value::as_str) {
            let decoded = serde_json::from_str(raw)
                .map_err(|_| CoreError::invalid("Headers must be a JSON object"))?;
            value["headers"] = decoded;
        }
        let config: Self = serde_json::from_value(value)
            .map_err(|_| CoreError::invalid("Invalid web stream settings"))?;
        public_url(&config.base_url)?;
        if config.mirror_urls.len() > 8 || !(100..=30_000).contains(&config.timeout_ms) {
            return Err(CoreError::invalid("Invalid mirror count or timeout"));
        }
        for mirror in &config.mirror_urls {
            public_url(mirror)?;
        }
        if let Some(url) = &config.remote_manifest_url {
            public_url(url)?;
        }
        validate_preset(&config.preset)?;
        if config.headers.len() > 16 {
            return Err(CoreError::invalid("Too many headers"));
        }
        for (name, value) in &config.headers {
            HeaderName::from_bytes(name.as_bytes())
                .map_err(|_| CoreError::invalid("Invalid header"))?;
            HeaderValue::from_str(value).map_err(|_| CoreError::invalid("Invalid header"))?;
            if value.len() > 8192
                || matches!(
                    name.to_ascii_lowercase().as_str(),
                    "host"
                        | "connection"
                        | "content-length"
                        | "transfer-encoding"
                        | "proxy-authorization"
                        | "proxy-connection"
                )
            {
                return Err(CoreError::invalid("Forbidden header"));
            }
        }
        if let Some(key) = &config.aes_key {
            super::crypto::validate_key(key)?;
        }
        Ok(config)
    }
}

pub fn validate_preset(value: &str) -> Result<(), CoreError> {
    if value.is_empty()
        || value.len() > 64
        || !value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
    {
        return Err(CoreError::invalid("Invalid preset identifier"));
    }
    Ok(())
}

pub fn public_url(raw: &str) -> Result<Url, CoreError> {
    let url = Url::parse(raw).map_err(|_| CoreError::invalid("Invalid stream endpoint URL"))?;
    let host = url
        .host_str()
        .ok_or_else(|| CoreError::invalid("Missing endpoint host"))?;
    let literal = host.trim_matches(['[', ']']).parse::<IpAddr>().ok();
    if raw.len() > 8192
        || url.scheme() != "https"
        || !url.username().is_empty()
        || url.password().is_some()
        || url.fragment().is_some()
        || is_blocked_hostname(host)
        || literal.is_some_and(is_disallowed_ip)
    {
        return Err(CoreError::invalid(
            "Stream endpoint must be public HTTPS without credentials",
        ));
    }
    Ok(url)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_unsafe_settings() {
        for url in [
            "http://example.com",
            "https://127.0.0.1",
            "https://[::1]",
            "https://u:p@example.com",
            "https://localhost",
        ] {
            assert!(public_url(url).is_err());
        }
        assert!(
            Settings::parse(
                serde_json::json!({"base_url":"https://example.com", "headers":{"Host":"evil"}})
            )
            .is_err()
        );
        assert!(Settings::parse(serde_json::json!({"base_url":"https://example.com"})).is_ok());
    }
}

#[cfg(test)]
mod integration_tests {
    use super::*;
    #[test]
    fn encrypted_field_merge_and_text_mirrors_parse() -> Result<(), CoreError> {
        let config = Settings::parse(
            serde_json::json!({"base_url":"https://example.com/api","mirror_urls":"[\"https://mirror.example.com/api\"]","headers":"{\"Authorization\":\"synthetic\"}","aes_key":"00".repeat(32)}),
        )?;
        assert_eq!(config.mirror_urls.len(), 1);
        assert_eq!(
            config.headers.get("Authorization").map(String::as_str),
            Some("synthetic")
        );
        Ok(())
    }
}
