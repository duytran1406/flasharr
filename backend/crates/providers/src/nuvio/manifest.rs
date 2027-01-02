//! Pure validation plus bounded, DNS-pinned manifest/script retrieval.
use crate::common::{
    http::same_origin,
    net_guard::{self, FetchPolicy},
};
use flasharr_core::domain::CoreError;
use reqwest::Url;
use serde::Deserialize;

pub const MAX_MANIFEST_BYTES: u64 = 128 * 1024;
pub const MAX_SCRIPT_BYTES: u64 = 256 * 1024;

// Public schema reference: https://github.com/yoruix/nuvio-providers/blob/main/manifest.json
#[derive(Clone, Deserialize)]
pub struct Manifest {
    pub name: String,
    pub version: String,
    pub scrapers: Vec<Scraper>,
}

#[derive(Clone, Deserialize)]
pub struct Scraper {
    pub id: String,
    pub name: String,
    pub version: String,
    pub filename: String,
    #[serde(default)]
    pub enabled: bool,
    #[serde(default, rename = "supportedTypes")]
    pub supported_types: Vec<String>,
}

/// Configuration is an explicit trust decision for this HTTPS origin only.
pub fn public_https(raw: &str) -> Result<Url, CoreError> {
    let url = Url::parse(raw).map_err(|_| CoreError::invalid("Nuvio: invalid URL"))?;
    let host = url
        .host_str()
        .ok_or_else(|| CoreError::invalid("Nuvio: missing host"))?;
    if url.scheme() != "https"
        || !url.username().is_empty()
        || url.password().is_some()
        || url.fragment().is_some()
        || net_guard::is_blocked_hostname(host)
        || host
            .trim_matches(['[', ']'])
            .parse()
            .is_ok_and(net_guard::is_disallowed_ip)
    {
        return Err(CoreError::invalid("Nuvio: public HTTPS URL required"));
    }
    Ok(url)
}

impl Manifest {
    pub fn parse(bytes: &[u8], origin: &Url) -> Result<Self, CoreError> {
        if bytes.len() as u64 > MAX_MANIFEST_BYTES {
            return Err(CoreError::invalid("Nuvio: manifest exceeds limit"));
        }
        let value: Self = serde_json::from_slice(bytes)
            .map_err(|_| CoreError::invalid("Nuvio: invalid manifest schema"))?;
        if value.scrapers.len() > 100 {
            return Err(CoreError::invalid("Nuvio: too many manifest providers"));
        }
        let mut ids = std::collections::HashSet::new();
        validate_text(&value.name)?;
        validate_text(&value.version)?;
        for scraper in &value.scrapers {
            for text in [&scraper.id, &scraper.name, &scraper.version] {
                validate_text(text)?;
            }
            if !ids.insert(&scraper.id) {
                return Err(CoreError::invalid("Nuvio: duplicate provider id"));
            }
            scraper.script_url(origin)?;
        }
        Ok(value)
    }
}

fn validate_text(text: &str) -> Result<(), CoreError> {
    if text.trim().is_empty() || text.len() > 200 || text.chars().any(char::is_control) {
        return Err(CoreError::invalid("Nuvio: invalid manifest metadata"));
    }
    Ok(())
}

impl Scraper {
    pub fn script_url(&self, origin: &Url) -> Result<Url, CoreError> {
        let script = origin
            .join(&self.filename)
            .map_err(|_| CoreError::invalid("Nuvio: invalid script URL"))?;
        public_https(script.as_str())?;
        if !same_origin(origin, &script) {
            return Err(CoreError::invalid(
                "Nuvio: script must share trusted manifest origin",
            ));
        }
        Ok(script)
    }
}

pub async fn fetch(url: &Url, max_bytes: u64) -> Result<Vec<u8>, CoreError> {
    public_https(url.as_str())?;
    let fetched = net_guard::fetch_checked(
        url.as_str(),
        &FetchPolicy {
            allow_private_origin: None,
            allow_cross_origin: false,
            api_key: None,
            max_bytes,
            content_types: &[],
        },
    )
    .await
    .map_err(|_| CoreError::unavailable("Nuvio: guarded fetch failed"))?;
    // Even same-origin redirects must not downgrade HTTPS or introduce credentials.
    public_https(fetched.url.as_str())?;
    Ok(fetched.bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_untrusted_urls() {
        for url in [
            "http://example.com/a",
            "https://127.0.0.1/a",
            "https://user:pass@example.com/a",
            "https://localhost/a",
            "https://[::1]/a",
        ] {
            assert!(public_https(url).is_err());
        }
    }
    #[test]
    fn script_stays_in_trusted_origin() -> Result<(), CoreError> {
        let origin = public_https("https://example.com/provider/manifest.json")?;
        let good = br#"{"name":"Fixture","version":"1","scrapers":[{"id":"fixture","name":"Fixture","version":"1","filename":"main.js","enabled":true}]}"#;
        assert!(Manifest::parse(good, &origin).is_ok());
        let bad = br#"{"name":"Fixture","version":"1","scrapers":[{"id":"fixture","name":"Fixture","version":"1","filename":"https://elsewhere.example/main.js"}]}"#;
        assert!(Manifest::parse(bad, &origin).is_err());
        Ok(())
    }
}
