use super::{
    crypto, presets,
    schema::{Settings, public_url},
    sync::PresetCache,
};
use crate::common::net_guard::{check_resolved, resolve};
use async_trait::async_trait;
use flasharr_core::{
    domain::{
        CoreError, ErrorClass,
        ids::SourceId,
        locator::{Locator, SensitiveUrl, StreamFormat},
        media::Target,
    },
    ports::search::{RawCandidate, SearchCaps, SearchQuery, SearchSource},
};
use futures_util::StreamExt;
use reqwest::Url;
use serde_json::Value;
use std::time::Duration;

pub struct WebStreamSource {
    id: SourceId,
    config: Settings,
    presets: PresetCache,
}
impl WebStreamSource {
    pub fn new(id: SourceId, config: Value) -> Result<Self, CoreError> {
        Ok(Self {
            id,
            config: Settings::parse(config)?,
            presets: PresetCache::default(),
        })
    }
    pub async fn test(&self) -> Result<(), CoreError> {
        let url = public_url(&self.config.base_url)?;
        fetch_json(&url, Some(&self.config.headers), self.config.timeout_ms).await?;
        Ok(())
    }
    async fn query_body(&self, query: &SearchQuery, preset: &str) -> Result<Value, CoreError> {
        let tmdb = query
            .media
            .ids
            .tmdb
            .ok_or_else(|| CoreError::invalid("TMDB ID required"))?;
        let mut last = CoreError::unavailable("No JSON stream endpoint available");
        for (index, base) in std::iter::once(&self.config.base_url)
            .chain(self.config.mirror_urls.iter())
            .enumerate()
        {
            let url = endpoint(base, preset, u64::from(tmdb), query.target)?;
            // Secrets belong only to the explicitly configured primary origin.
            let headers = if index == 0 {
                Some(&self.config.headers)
            } else {
                None
            };
            match fetch_json(&url, headers, self.config.timeout_ms).await {
                Ok(body) => return crypto::decode(body, self.config.aes_key.as_deref()),
                Err(error) if matches!(error.class(), ErrorClass::Transient) => last = error,
                Err(error) => return Err(error),
            }
        }
        Err(last)
    }
}
#[async_trait]
impl SearchSource for WebStreamSource {
    fn id(&self) -> SourceId {
        self.id.clone()
    }
    fn capabilities(&self) -> SearchCaps {
        SearchCaps {
            movies: true,
            episodes: true,
            season_packs: false,
            needs_external_ids: true,
        }
    }
    async fn search(&self, query: &SearchQuery) -> Result<Vec<RawCandidate>, CoreError> {
        if matches!(query.target, Target::Season { .. }) {
            return Ok(Vec::new());
        }
        let preset = self.presets.current(&self.config).await;
        let body = self.query_body(query, &preset).await?;
        let (season, episode) = match query.target {
            Target::Episode { season, episode } => (Some(season), Some(episode)),
            _ => (None, None),
        };
        let mut output = Vec::new();
        for (url, label) in presets::map(&preset, &body, season, episode)
            .into_iter()
            .take(200)
        {
            let parsed = public_url(&url)?;
            // Resolve at output boundary too; the resolver must recheck before playback IO.
            let host = parsed
                .host_str()
                .ok_or_else(|| CoreError::invalid("Missing stream host"))?;
            let addresses = resolve(host, parsed.port_or_known_default().unwrap_or(443)).await?;
            check_resolved(addresses.iter().map(std::net::SocketAddr::ip))?;
            let name = match query.target {
                Target::Episode { season, episode } => {
                    format!("{} S{season:02}E{episode:02} {label}", query.media.title)
                }
                _ => format!("{} {label}", query.media.title),
            };
            let (format, is_hls, is_dash) = stream_format(&parsed);
            output.push(RawCandidate {
                name,
                file_name: None,
                size_bytes: None,
                info_hash: None,
                seeders: None,
                origin_label: Some("Web Stream".into()),
                cache_hint: None,
                files: Vec::new(),
                locator: Locator::Stream {
                    url: SensitiveUrl::new(url),
                    format,
                    is_hls,
                    is_dash,
                    required_headers: Vec::new(),
                    ip_bound: false,
                    source_id: Some(self.id.to_string()),
                    stream_label: Some(label),
                },
            });
        }
        Ok(output)
    }
}

fn endpoint(base: &str, preset: &str, tmdb: u64, target: Target) -> Result<Url, CoreError> {
    let mut url = public_url(base)?;
    let series = !matches!(target, Target::Movie);
    if let Some(path) = presets::endpoint(preset, tmdb, series) {
        let joined = url
            .join(&path)
            .map_err(|_| CoreError::invalid("Invalid preset endpoint"))?;
        if joined.origin() != url.origin() {
            return Err(CoreError::invalid("Cross-origin preset endpoint rejected"));
        }
        url = public_url(joined.as_str())?;
    } else {
        url.query_pairs_mut()
            .append_pair("tmdb_id", &tmdb.to_string())
            .append_pair("type", if series { "tv" } else { "movie" });
    }
    if let Target::Episode { season, episode } = target {
        url.query_pairs_mut()
            .append_pair("season", &season.to_string())
            .append_pair("episode", &episode.to_string());
    }
    Ok(url)
}

pub(crate) async fn fetch_json(
    url: &Url,
    headers: Option<&std::collections::BTreeMap<String, String>>,
    timeout_ms: u64,
) -> Result<Value, CoreError> {
    tokio::time::timeout(Duration::from_millis(timeout_ms), fetch_inner(url, headers))
        .await
        .map_err(|_| CoreError::transient("JSON endpoint timed out"))?
}
async fn fetch_inner(
    url: &Url,
    headers: Option<&std::collections::BTreeMap<String, String>>,
) -> Result<Value, CoreError> {
    public_url(url.as_str())?;
    let host = url
        .host_str()
        .ok_or_else(|| CoreError::invalid("Missing endpoint host"))?;
    let addresses = resolve(host, url.port_or_known_default().unwrap_or(443)).await?;
    check_resolved(addresses.iter().map(std::net::SocketAddr::ip))?;
    let client = reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .resolve_to_addrs(host, &addresses)
        .build()
        .map_err(|_| CoreError::permanent("Cannot create JSON endpoint client"))?;
    let mut request = client.get(url.clone()).header("Accept", "application/json");
    if let Some(headers) = headers {
        for (name, value) in headers {
            request = request.header(name.as_str(), value.as_str());
        }
    }
    let response = request
        .send()
        .await
        .map_err(|_| CoreError::transient("JSON endpoint request failed"))?;
    if response.headers().get("cf-mitigated").is_some() {
        return Err(CoreError::permanent("Endpoint challenge unsupported"));
    }
    check_status_and_content(&response)?;
    read_json(response).await
}

fn check_status_and_content(response: &reqwest::Response) -> Result<(), CoreError> {
    let status = response.status();
    if status.as_u16() == 401 || status.as_u16() == 403 {
        return Err(CoreError::auth("JSON endpoint denied access"));
    }
    if status.as_u16() == 429 {
        return Err(CoreError::rate_limited(
            Duration::from_secs(60),
            "JSON endpoint rate limited",
        ));
    }
    if status.is_redirection() || status.is_client_error() {
        return Err(CoreError::permanent(
            "JSON endpoint refused request or redirected",
        ));
    }
    let is_json = response
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| {
            v.split(';')
                .next()
                .is_some_and(|v| v.trim() == "application/json" || v.trim().ends_with("+json"))
        });
    if !is_json {
        return Err(CoreError::permanent(
            "JSON endpoint returned unsupported content; no challenge handling",
        ));
    }
    if status.is_server_error() {
        return Err(CoreError::transient("JSON endpoint server error"));
    }
    if !status.is_success() {
        return Err(CoreError::permanent("JSON endpoint refused request"));
    }
    Ok(())
}

async fn read_json(response: reqwest::Response) -> Result<Value, CoreError> {
    const MAX: usize = 2 * 1024 * 1024;
    if response
        .content_length()
        .is_some_and(|len| len > MAX as u64)
    {
        return Err(CoreError::permanent("JSON response too large"));
    }
    let mut bytes = Vec::new();
    let mut stream = response.bytes_stream();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|_| CoreError::transient("JSON response read failed"))?;
        if bytes.len().saturating_add(chunk.len()) > MAX {
            return Err(CoreError::permanent("JSON response too large"));
        }
        bytes.extend_from_slice(&chunk);
    }
    serde_json::from_slice(&bytes)
        .map_err(|_| CoreError::permanent("Invalid JSON endpoint response"))
}

fn stream_format(url: &Url) -> (StreamFormat, bool, bool) {
    let path = url.path().to_ascii_lowercase();
    if path.ends_with(".m3u8") {
        (StreamFormat::Hls, true, false)
    } else if path.ends_with(".mpd") {
        (StreamFormat::Dash, false, true)
    } else if path.ends_with(".mp4") {
        (StreamFormat::Mp4, false, false)
    } else if path.ends_with(".mkv") {
        (StreamFormat::Mkv, false, false)
    } else {
        (StreamFormat::Unknown, false, false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn generic_endpoint_and_formats() {
        let result = endpoint(
            "https://example.com/api",
            "generic",
            7,
            Target::Episode {
                season: 2,
                episode: 3,
            },
        );
        assert!(result.is_ok());
        let Ok(url) = result else {
            return;
        };
        let pairs: std::collections::BTreeMap<_, _> = url.query_pairs().into_owned().collect();
        assert_eq!(pairs.get("tmdb_id").map(String::as_str), Some("7"));
        assert_eq!(pairs.get("season").map(String::as_str), Some("2"));
        assert_eq!(pairs.get("episode").map(String::as_str), Some("3"));
        for (path, format, hls) in [
            ("test.m3u8", StreamFormat::Hls, true),
            ("test.mp4", StreamFormat::Mp4, false),
        ] {
            let parsed = Url::parse(&format!("https://example.com/{path}"));
            assert!(parsed.is_ok());
            if let Ok(parsed) = parsed {
                assert_eq!(stream_format(&parsed), (format, hls, false));
            }
        }
    }
}
