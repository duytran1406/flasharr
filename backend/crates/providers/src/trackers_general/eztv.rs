//! `EZTV` public TV tracker adapter (`PLUGIN = "eztv"`, default `https://eztvx.to`).
//!
//! Queries `/api/get-torrents?imdb_id=<numeric_imdb>&limit=100` when `SearchQuery`
//! provides a valid IMDB identifier, and falls back to `/ezrss.xml` with title +
//! season/episode filtering when no IMDB identifier is available.

use std::{
    collections::HashSet,
    time::{Duration, Instant},
};

use async_trait::async_trait;
use flasharr_core::{
    domain::{
        ids::SourceId,
        locator::{Locator, TorrentSource},
        media::{MediaKind, Target},
        CoreError, InfoHash, SensitiveUrl,
    },
    ports::{ProviderHealth, ProviderStatus, RawCandidate, SearchCaps, SearchQuery, SearchSource},
};

use super::{
    build_magnet, parse_human_size, title_matches_query, unescape_entities, TrackerClient,
    MIN_REQUEST_INTERVAL,
};

/// Stable plugin identifier for EZTV.
pub const PLUGIN: &str = "eztv";

/// Human-readable display name for EZTV.
pub const DISPLAY_NAME: &str = "EZTV";

/// Default public EZTV mirror URL.
pub const DEFAULT_BASE_URL: &str = "https://eztvx.to";

/// Results requested per `/api/get-torrents` call (EZTV maximum is `100`).
pub const DEFAULT_LIMIT: usize = 100;

/// Built-in zero-Prowlarr `EZTV` search source and health checker.
#[derive(Clone)]
pub struct EztvSource {
    id: SourceId,
    client: TrackerClient,
}

impl EztvSource {
    /// Creates an EZTV adapter against `base_url` with polite request pacing.
    pub fn new(id: SourceId, base_url: &str, min_interval: Duration) -> Result<Self, CoreError> {
        let client = TrackerClient::new(DISPLAY_NAME, base_url, min_interval)?;
        Ok(Self { id, client })
    }

    /// Creates an EZTV adapter with [`DEFAULT_BASE_URL`] and [`MIN_REQUEST_INTERVAL`].
    pub fn with_default_base(id: SourceId) -> Result<Self, CoreError> {
        Self::new(id, DEFAULT_BASE_URL, MIN_REQUEST_INTERVAL)
    }

    /// Wraps an already-constructed [`TrackerClient`].
    pub fn with_client(id: SourceId, client: TrackerClient) -> Self {
        Self { id, client }
    }

    /// Enforces public-IP-only DNS resolution even for the configured `base_url`.
    pub fn with_strict_public_only(mut self, strict: bool) -> Self {
        self.client = self.client.with_strict_public_only(strict);
        self
    }

    /// Returns the underlying [`TrackerClient`].
    pub fn client(&self) -> &TrackerClient {
        &self.client
    }
}

#[async_trait]
impl SearchSource for EztvSource {
    fn id(&self) -> SourceId {
        self.id.clone()
    }

    fn capabilities(&self) -> SearchCaps {
        SearchCaps {
            movies: false,
            episodes: true,
            season_packs: true,
            needs_external_ids: false,
        }
    }

    async fn search(&self, query: &SearchQuery) -> Result<Vec<RawCandidate>, CoreError> {
        if query.media.kind == MediaKind::Movie && matches!(query.target, Target::Movie) {
            return Ok(Vec::new());
        }
        if let Some(imdb_digits) = query.media.ids.imdb.as_deref().and_then(numeric_imdb_id) {
            let mut url = self.client.endpoint_url("/api/get-torrents")?;
            url.query_pairs_mut()
                .append_pair("imdb_id", &imdb_digits)
                .append_pair("limit", &DEFAULT_LIMIT.to_string());
            let body = self.client.get_text(&url).await?;
            return parse_eztv_json(&body, query.target);
        }
        let url = self.client.endpoint_url("/ezrss.xml")?;
        let xml = self.client.get_text(&url).await?;
        parse_eztv_rss(&xml, query)
    }
}

#[async_trait]
impl ProviderHealth for EztvSource {
    async fn check(&self) -> ProviderStatus {
        let started = Instant::now();
        let outcome = async {
            let mut url = self.client.endpoint_url("/api/get-torrents")?;
            url.query_pairs_mut().append_pair("limit", "1");
            let body = self.client.get_text(&url).await?;
            let _ = parse_eztv_json(&body, Target::Movie)?;
            Ok::<(), CoreError>(())
        }
        .await;
        let latency_ms = Some(started.elapsed().as_millis() as u64);
        match outcome {
            Ok(()) => ProviderStatus {
                healthy: true,
                message: "EZTV API answered the status check.".to_owned(),
                latency_ms,
            },
            Err(error) => ProviderStatus {
                healthy: false,
                message: error.message().to_owned(),
                latency_ms,
            },
        }
    }
}

/// Converts `"tt0903747"` or `"0903747"` into EZTV's unpadded numeric `"903747"`.
pub fn numeric_imdb_id(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    let without_prefix = trimmed
        .strip_prefix("tt")
        .or_else(|| trimmed.strip_prefix("TT"))
        .or_else(|| trimmed.strip_prefix("Tt"))
        .or_else(|| trimmed.strip_prefix("tT"))
        .unwrap_or(trimmed);
    if without_prefix.is_empty() || !without_prefix.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let unpadded = without_prefix.trim_start_matches('0');
    if unpadded.is_empty() {
        return None;
    }
    Some(unpadded.to_owned())
}

#[derive(Debug)]
struct EztvEntry {
    title: String,
    filename: Option<String>,
    magnet_url: Option<String>,
    hash: Option<InfoHash>,
    seeds: Option<u32>,
    _peers: Option<u32>,
    size_bytes: Option<u64>,
    season: Option<u32>,
    episode: Option<u32>,
}

/// Parses EZTV `/api/get-torrents` JSON into [`RawCandidate`]s filtered for `target`.
pub fn parse_eztv_json(body: &str, target: Target) -> Result<Vec<RawCandidate>, CoreError> {
    let root: serde_json::Value = serde_json::from_str(body)
        .map_err(|_| CoreError::unavailable("EZTV: response is not valid JSON"))?;
    let Some(obj) = root.as_object() else {
        return Err(CoreError::unavailable(
            "EZTV: response root is not an object",
        ));
    };
    if !obj.contains_key("torrents") && !obj.contains_key("torrents_count") {
        return Err(CoreError::unavailable(
            "EZTV: JSON response missing torrents envelope",
        ));
    }
    let items = obj
        .get("torrents")
        .and_then(serde_json::Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for item in &items {
        let Some(entry) = json_item_to_entry(item) else {
            continue;
        };
        if !entry_matches_target(&entry, target) {
            continue;
        }
        if let Some(candidate) = entry_to_candidate(entry, &mut seen) {
            out.push(candidate);
        }
    }
    Ok(out)
}

fn json_item_to_entry(item: &serde_json::Value) -> Option<EztvEntry> {
    let raw_title = json_str(item, "title").unwrap_or_default();
    let raw_filename = json_str(item, "filename").unwrap_or_default();
    let clean_title = unescape_entities(raw_title.trim());
    let clean_file = unescape_entities(raw_filename.trim());
    let title = if !clean_title.is_empty() {
        clean_title
    } else if !clean_file.is_empty() {
        clean_file.clone()
    } else {
        return None;
    };
    let filename = (!clean_file.is_empty()).then_some(clean_file);
    let magnet_url = json_str(item, "magnet_url")
        .map(|m| unescape_entities(m.trim()))
        .filter(|m| m.to_ascii_lowercase().starts_with("magnet:"));
    let hash = json_str(item, "hash")
        .and_then(|h| InfoHash::parse(&h).ok())
        .or_else(|| magnet_url.as_deref().and_then(InfoHash::from_magnet));
    let size_bytes = item.get("size_bytes").and_then(parse_json_u64);
    Some(EztvEntry {
        title,
        filename,
        magnet_url,
        hash,
        seeds: item.get("seeds").and_then(parse_json_u32),
        _peers: item.get("peers").and_then(parse_json_u32),
        size_bytes,
        season: item.get("season").and_then(parse_json_u32),
        episode: item.get("episode").and_then(parse_json_u32),
    })
}

fn entry_matches_target(entry: &EztvEntry, target: Target) -> bool {
    let check_name = entry.filename.as_deref().unwrap_or(&entry.title);
    match target {
        Target::Movie => true,
        Target::Season { season: want_s } => match entry.season {
            Some(s) if s > 0 => s == want_s,
            _ => target_matches_release_text(check_name, target),
        },
        Target::Episode {
            season: want_s,
            episode: want_e,
        } => match (entry.season, entry.episode) {
            (Some(s), Some(e)) if s > 0 && e > 0 => s == want_s && e == want_e,
            (Some(s), _) if s > 0 => {
                // EZTV encodes season packs with `episode: "0"`.
                s == want_s && target_matches_release_text(check_name, target)
            }
            _ => target_matches_release_text(check_name, target),
        },
    }
}

fn entry_to_candidate(entry: EztvEntry, seen: &mut HashSet<String>) -> Option<RawCandidate> {
    let magnet = match (&entry.magnet_url, &entry.hash) {
        (Some(uri), _) => uri.clone(),
        (None, Some(hash)) => build_magnet(hash, &entry.title),
        (None, None) => return None,
    };
    let info_hash = entry.hash.or_else(|| InfoHash::from_magnet(&magnet));
    let dedupe_key = match &info_hash {
        Some(h) => format!("btih:{h}"),
        None => entry.title.to_ascii_lowercase(),
    };
    if !seen.insert(dedupe_key) {
        return None;
    }
    Some(RawCandidate {
        name: entry.title,
        file_name: entry.filename,
        size_bytes: entry.size_bytes,
        locator: Locator::Torrent {
            info_hash: info_hash.clone(),
            source: TorrentSource::Magnet {
                uri: SensitiveUrl::new(magnet),
            },
        },
        info_hash,
        seeders: entry.seeds,
        origin_label: Some(DISPLAY_NAME.to_owned()),
        cache_hint: None,
        files: Vec::new(),
    })
}

/// Parses EZTV `/ezrss.xml` RSS XML and filters items against `query`.
pub fn parse_eztv_rss(xml: &str, query: &SearchQuery) -> Result<Vec<RawCandidate>, CoreError> {
    let lower_head =
        xml[..xml.char_indices().nth(512).map_or(xml.len(), |(i, _)| i)].to_ascii_lowercase();
    if !lower_head.contains("<rss") && !lower_head.contains("<channel") {
        return Err(CoreError::unavailable(
            "EZTV: /ezrss.xml response is not valid RSS XML",
        ));
    }
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for slice in rss_item_slices(xml) {
        let Some(entry) = parse_rss_item(slice) else {
            continue;
        };
        let match_text = entry.filename.as_deref().unwrap_or(&entry.title);
        if !title_matches_query(match_text, query) && !title_matches_query(&entry.title, query) {
            continue;
        }
        if !target_matches_release_text(match_text, query.target) {
            continue;
        }
        if let Some(candidate) = entry_to_candidate(entry, &mut seen) {
            out.push(candidate);
        }
    }
    Ok(out)
}

fn rss_item_slices(xml: &str) -> Vec<&str> {
    let mut slices = Vec::new();
    let mut rest = xml;
    while let Some(start) = rest.find("<item") {
        let from_item = &rest[start..];
        let Some(close_offset) = from_item.find("</item>") else {
            break;
        };
        let end = close_offset + "</item>".len();
        slices.push(&from_item[..end]);
        rest = &from_item[end..];
    }
    slices
}

fn parse_rss_item(item: &str) -> Option<EztvEntry> {
    let title = xml_tag_any(item, &["title"])?;
    if title.is_empty() {
        return None;
    }
    let filename = xml_tag_any(item, &["torrent:fileName", "fileName"]).filter(|s| !s.is_empty());
    let magnet_url = xml_tag_any(item, &["torrent:magnetURI", "magnetURI"])
        .or_else(|| xml_attr(item, "enclosure", "url"))
        .or_else(|| xml_tag_any(item, &["link"]))
        .filter(|u| u.to_ascii_lowercase().starts_with("magnet:"));
    let hash = xml_tag_any(item, &["torrent:infoHash", "infoHash"])
        .or_else(|| torznab_attr(item, "infohash"))
        .and_then(|h| InfoHash::parse(&h).ok())
        .or_else(|| magnet_url.as_deref().and_then(InfoHash::from_magnet));
    let size_bytes = xml_tag_any(item, &["torrent:contentLength", "contentLength", "size"])
        .or_else(|| xml_attr(item, "enclosure", "length"))
        .or_else(|| torznab_attr(item, "size"))
        .and_then(|v| parse_human_size(&v));
    let seeds = xml_tag_any(item, &["torrent:seeds", "seeds"])
        .or_else(|| torznab_attr(item, "seeders"))
        .and_then(|v| v.trim().parse::<u32>().ok());
    let peers =
        xml_tag_any(item, &["torrent:peers", "peers"]).and_then(|v| v.trim().parse::<u32>().ok());
    Some(EztvEntry {
        title,
        filename,
        magnet_url,
        hash,
        seeds,
        _peers: peers,
        size_bytes,
        season: None,
        episode: None,
    })
}

fn xml_tag_any(xml: &str, tags: &[&str]) -> Option<String> {
    tags.iter().find_map(|tag| {
        let open = format!("<{tag}");
        let start = xml.find(&open)?;
        let after = &xml[start + open.len()..];
        let first = after.chars().next()?;
        if first != '>' && !first.is_whitespace() {
            return None;
        }
        let body_start = after.find('>')? + 1;
        let close = format!("</{tag}>");
        let body_end = after.find(&close)?;
        Some(unescape_entities(after.get(body_start..body_end)?.trim()))
    })
}

fn xml_attr(xml: &str, tag: &str, attr: &str) -> Option<String> {
    let open = format!("<{tag}");
    let start = xml.find(&open)?;
    let rest = &xml[start..];
    let end = rest.find('>')?;
    attr_in_head(&rest[..end], attr)
}

fn torznab_attr(xml: &str, wanted_name: &str) -> Option<String> {
    let mut rest = xml;
    while let Some(pos) = rest.find("<torznab:attr") {
        let after = &rest[pos..];
        let end = after.find('>')?;
        let head = &after[..end];
        if attr_in_head(head, "name").is_some_and(|n| n.eq_ignore_ascii_case(wanted_name)) {
            return attr_in_head(head, "value");
        }
        rest = &after[end..];
    }
    None
}

fn attr_in_head(head: &str, attr: &str) -> Option<String> {
    for quote in ['"', '\''] {
        let pattern = format!("{attr}={quote}");
        if let Some(pos) = head.find(&pattern) {
            let after = &head[pos + pattern.len()..];
            let end = after.find(quote)?;
            return Some(unescape_entities(&after[..end]));
        }
    }
    None
}

fn json_str(value: &serde_json::Value, key: &str) -> Option<String> {
    value.get(key)?.as_str().map(str::to_owned)
}

fn parse_json_u64(value: &serde_json::Value) -> Option<u64> {
    value
        .as_u64()
        .or_else(|| value.as_str().and_then(parse_human_size))
}

fn parse_json_u32(value: &serde_json::Value) -> Option<u32> {
    value
        .as_u64()
        .and_then(|n| u32::try_from(n).ok())
        .or_else(|| value.as_str().and_then(|s| s.trim().parse::<u32>().ok()))
}

/// Checks whether a release title's `SxxExx` / `Season x` marker answers `target`.
pub fn target_matches_release_text(name: &str, target: Target) -> bool {
    let (season, episodes) = extract_season_episodes(name);
    match target {
        Target::Movie => true,
        Target::Season { season: want_s } => season == Some(want_s),
        Target::Episode {
            season: want_s,
            episode: want_e,
        } => season == Some(want_s) && episodes.contains(&want_e),
    }
}

fn extract_season_episodes(name: &str) -> (Option<u32>, Vec<u32>) {
    let tokens: Vec<String> = name
        .split(|ch: char| !ch.is_ascii_alphanumeric())
        .filter(|t| !t.is_empty())
        .map(|t| t.to_ascii_lowercase())
        .collect();
    let mut season: Option<u32> = None;
    let mut episodes: Vec<u32> = Vec::new();
    let mut idx = 0usize;
    while idx < tokens.len() {
        let tok = &tokens[idx];
        if let Some((s, eps)) = parse_sxx_exx_token(tok) {
            season = Some(s);
            episodes.extend(eps);
        } else if tok == "season" {
            if let Some(next_s) = tokens
                .get(idx + 1)
                .and_then(|n| n.parse::<u32>().ok())
                .filter(|&n| (1..=99).contains(&n))
            {
                season = Some(next_s);
                idx += 1;
            }
        } else if season.is_some() && tok.starts_with('e') && tok.len() <= 5 {
            if let Ok(ep) = tok[1..].parse::<u32>() {
                episodes.push(ep);
            }
        }
        idx += 1;
    }
    (season, episodes)
}

fn parse_sxx_exx_token(tok: &str) -> Option<(u32, Vec<u32>)> {
    if let Some(rest) = tok.strip_prefix('s') {
        let s_digits_len = rest.bytes().take_while(u8::is_ascii_digit).count();
        if (1..=2).contains(&s_digits_len) {
            let s: u32 = rest[..s_digits_len].parse().ok()?;
            let tail = &rest[s_digits_len..];
            if tail.is_empty() {
                return Some((s, Vec::new()));
            }
            if tail.starts_with('e') {
                let eps: Vec<u32> = tail
                    .split('e')
                    .filter(|p| !p.is_empty())
                    .map(|p| p.parse::<u32>().ok())
                    .collect::<Option<Vec<u32>>>()?;
                if !eps.is_empty() {
                    return Some((s, eps));
                }
            }
        }
    }
    if let Some((left, right)) = tok.split_once('x') {
        if (1..=2).contains(&left.len()) && (2..=3).contains(&right.len()) {
            let s: u32 = left.parse().ok()?;
            let ep: u32 = right.parse().ok()?;
            if (1..=99).contains(&s) && ep <= 250 {
                return Some((s, vec![ep]));
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{collections::HashMap, sync::Arc};

    use axum::{extract::Query, routing::get, Router};
    use flasharr_core::domain::media::{ExternalIds, MediaRef};
    use tokio::sync::Mutex;

    const EZTV_JSON_FIXTURE: &str = r#"{
        "imdb_id": "903747",
        "torrents_count": 3,
        "limit": 100,
        "page": 1,
        "torrents": [
            {
                "id": 101,
                "hash": "abcdef0123456789abcdef0123456789abcdef01",
                "filename": "Breaking.Bad.S01E01.1080p.BluRay.x264-EZTV.mkv",
                "magnet_url": "magnet:?xt=urn:btih:abcdef0123456789abcdef0123456789abcdef01&dn=Breaking.Bad.S01E01",
                "title": "Breaking Bad S01E01 1080p BluRay x264 EZTV",
                "imdb_id": "903747",
                "season": "1",
                "episode": "1",
                "seeds": 110,
                "peers": 19,
                "size_bytes": "1503238553"
            },
            {
                "id": 102,
                "hash": "2222333344445555666677778888999900001111",
                "filename": "Breaking.Bad.S01E02.1080p.BluRay.x264-EZTV.mkv",
                "magnet_url": "magnet:?xt=urn:btih:2222333344445555666677778888999900001111&dn=Breaking.Bad.S01E02",
                "title": "Breaking Bad S01E02 1080p BluRay x264 EZTV",
                "imdb_id": "903747",
                "season": "1",
                "episode": "2",
                "seeds": 95,
                "peers": 11,
                "size_bytes": "1420000000"
            },
            {
                "id": 103,
                "hash": "3333444455556666777788889999000011112222",
                "filename": "Breaking.Bad.S01.COMPLETE.1080p.BluRay.x264-EZTV",
                "magnet_url": "",
                "title": "Breaking Bad S01 COMPLETE 1080p BluRay x264 EZTV",
                "imdb_id": "903747",
                "season": "1",
                "episode": "0",
                "seeds": 64,
                "peers": 8,
                "size_bytes": "10737418240"
            }
        ]
    }"#;

    const EZTV_RSS_FIXTURE: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
    <rss version="2.0" xmlns:torrent="http://xmlns.ezrss.it/0.1/">
      <channel>
        <title>EZTV - TV Torrents Online</title>
        <item>
          <title><![CDATA[Severance S02E01 1080p WEB H264 [eztv]]]></title>
          <torrent:contentLength>1879048192</torrent:contentLength>
          <torrent:infoHash>99887766554433221100AABBCCDDEEFF00112233</torrent:infoHash>
          <torrent:magnetURI><![CDATA[magnet:?xt=urn:btih:99887766554433221100AABBCCDDEEFF00112233&amp;dn=Severance.S02E01]]></torrent:magnetURI>
          <torrent:seeds>320</torrent:seeds>
          <torrent:peers>44</torrent:peers>
          <torrent:fileName><![CDATA[Severance.S02E01.1080p.WEB.H264[eztv.re].mkv]]></torrent:fileName>
        </item>
        <item>
          <title><![CDATA[Severance S02E02 1080p WEB H264 [eztv]]]></title>
          <torrent:contentLength>1750000000</torrent:contentLength>
          <torrent:infoHash>AABBCCDDEEFF00112233445566778899AABBCCDD</torrent:infoHash>
          <torrent:seeds>210</torrent:seeds>
          <torrent:fileName><![CDATA[Severance.S02E02.1080p.WEB.H264[eztv.re].mkv]]></torrent:fileName>
        </item>
        <item>
          <title><![CDATA[Unrelated Show S02E01 720p HDTV [eztv]]]></title>
          <torrent:contentLength>800000000</torrent:contentLength>
          <torrent:infoHash>1234567890ABCDEF1234567890ABCDEF12345678</torrent:infoHash>
          <torrent:seeds>15</torrent:seeds>
        </item>
      </channel>
    </rss>"#;

    fn tv_query(title: &str, imdb: Option<&str>, target: Target) -> SearchQuery {
        SearchQuery {
            media: MediaRef {
                kind: MediaKind::Series,
                ids: ExternalIds {
                    tmdb: None,
                    tvdb: Some(81189),
                    imdb: imdb.map(str::to_owned),
                },
                title: title.to_owned(),
                year: None,
            },
            target,
            aliases: Vec::new(),
        }
    }

    #[test]
    fn strips_tt_and_leading_zeros_for_eztv_numeric_imdb() {
        assert_eq!(numeric_imdb_id("tt0903747").as_deref(), Some("903747"));
        assert_eq!(numeric_imdb_id("TT11280740").as_deref(), Some("11280740"));
        assert_eq!(numeric_imdb_id("00944947").as_deref(), Some("944947"));
        assert_eq!(numeric_imdb_id("tt000000"), None);
        assert_eq!(numeric_imdb_id("not-imdb"), None);
    }

    #[test]
    fn json_parser_keeps_matching_episode_only_and_season_pack_for_season_target() {
        let ep2 = parse_eztv_json(
            EZTV_JSON_FIXTURE,
            Target::Episode {
                season: 1,
                episode: 2,
            },
        )
        .unwrap();
        assert_eq!(ep2.len(), 1);
        assert_eq!(ep2[0].name, "Breaking Bad S01E02 1080p BluRay x264 EZTV");
        assert_eq!(ep2[0].size_bytes, Some(1_420_000_000));
        assert_eq!(ep2[0].seeders, Some(95));

        let s1 = parse_eztv_json(EZTV_JSON_FIXTURE, Target::Season { season: 1 }).unwrap();
        let pack = s1
            .iter()
            .find(|item| item.name == "Breaking Bad S01 COMPLETE 1080p BluRay x264 EZTV")
            .expect("season target must include season pack");
        // Item 103 had empty `magnet_url`, so magnet was built from `hash`.
        match &pack.locator {
            Locator::Torrent {
                source: TorrentSource::Magnet { uri },
                ..
            } => assert!(uri
                .expose()
                .starts_with("magnet:?xt=urn:btih:3333444455556666777788889999000011112222")),
            other => panic!("expected magnet locator, got {other:?}"),
        }
    }

    #[test]
    fn rss_parser_filters_by_title_and_episode_target() {
        let query = tv_query(
            "Severance",
            None,
            Target::Episode {
                season: 2,
                episode: 1,
            },
        );
        let found = parse_eztv_rss(EZTV_RSS_FIXTURE, &query).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].name, "Severance S02E01 1080p WEB H264 [eztv]");
        assert_eq!(
            found[0].file_name.as_deref(),
            Some("Severance.S02E01.1080p.WEB.H264[eztv.re].mkv")
        );
        assert_eq!(found[0].size_bytes, Some(1_879_048_192));
        assert_eq!(found[0].seeders, Some(320));
        assert_eq!(
            found[0].info_hash.as_ref().map(InfoHash::as_str),
            Some("99887766554433221100aabbccddeeff00112233")
        );
    }

    async fn spawn_eztv_server() -> (String, Arc<Mutex<Vec<String>>>, Arc<Mutex<u32>>) {
        let seen_imdb: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
        let seen_imdb_clone = Arc::clone(&seen_imdb);
        let rss_hits: Arc<Mutex<u32>> = Arc::new(Mutex::new(0));
        let rss_hits_clone = Arc::clone(&rss_hits);
        let app = Router::new()
            .route(
                "/api/get-torrents",
                get(move |Query(params): Query<HashMap<String, String>>| {
                    let seen = Arc::clone(&seen_imdb_clone);
                    async move {
                        if let Some(id) = params.get("imdb_id") {
                            seen.lock().await.push(id.clone());
                        }
                        ([("content-type", "application/json")], EZTV_JSON_FIXTURE)
                    }
                }),
            )
            .route(
                "/ezrss.xml",
                get(move || {
                    let hits = Arc::clone(&rss_hits_clone);
                    async move {
                        *hits.lock().await += 1;
                        ([("content-type", "application/rss+xml")], EZTV_RSS_FIXTURE)
                    }
                }),
            );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        (format!("http://{addr}"), seen_imdb, rss_hits)
    }

    #[tokio::test]
    async fn axum_contract_routes_imdb_to_json_api_and_title_fallback_to_ezrss() {
        let (base, seen_imdb, rss_hits) = spawn_eztv_server().await;

        let by_imdb = EztvSource::new(
            SourceId::new("eztv-imdb").unwrap(),
            &base,
            MIN_REQUEST_INTERVAL,
        )
        .unwrap();
        let imdb_res = by_imdb
            .search(&tv_query(
                "Breaking Bad",
                Some("tt0903747"),
                Target::Episode {
                    season: 1,
                    episode: 1,
                },
            ))
            .await
            .unwrap();
        assert_eq!(imdb_res.len(), 1);
        assert_eq!(*seen_imdb.lock().await, vec!["903747".to_owned()]);
        assert_eq!(*rss_hits.lock().await, 0);

        let by_rss = EztvSource::new(
            SourceId::new("eztv-rss").unwrap(),
            &base,
            MIN_REQUEST_INTERVAL,
        )
        .unwrap();
        let rss_res = by_rss
            .search(&tv_query(
                "Severance",
                None,
                Target::Episode {
                    season: 2,
                    episode: 2,
                },
            ))
            .await
            .unwrap();
        assert_eq!(rss_res.len(), 1);
        assert_eq!(rss_res[0].seeders, Some(210));
        assert_eq!(*rss_hits.lock().await, 1);

        let health = EztvSource::new(
            SourceId::new("eztv-health").unwrap(),
            &base,
            MIN_REQUEST_INTERVAL,
        )
        .unwrap()
        .check()
        .await;
        assert!(health.healthy);
    }

    #[test]
    fn handles_empty_eztv_envelopes_and_rejects_non_rss_payloads() {
        let empty = r#"{"imdb_id":"903747","torrents_count":0,"torrents":false}"#;
        assert!(parse_eztv_json(empty, Target::Season { season: 1 })
            .unwrap()
            .is_empty());
        let bad_rss = "<html><body>502 Bad Gateway</body></html>";
        let q = tv_query("Severance", None, Target::Season { season: 1 });
        assert!(parse_eztv_rss(bad_rss, &q).is_err());
    }
}
