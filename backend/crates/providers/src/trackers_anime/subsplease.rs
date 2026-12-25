//! Built-in zero-Prowlarr `SubsPlease` (`https://subsplease.org`) anime tracker adapter.
//!
//! Queries both:
//! - `/api/?f=search&tz=UTC&s=<query>` JSON search endpoint (`downloads[].{res, magnet}`,
//!   release title, episode/batch-pack formatting, byte size, and release date).
//! - `/rss/?t&r=1080` (or configured resolution) RSS 2.0 feed for recent releases & health checks.

use std::time::{Duration, Instant};

use async_trait::async_trait;
use flasharr_core::{
    domain::{
        ids::SourceId,
        locator::{Locator, TorrentSource},
        release::smart_parse,
        CoreError, FieldError, InfoHash, SensitiveUrl,
    },
    ports::{ProviderHealth, ProviderStatus, RawCandidate, SearchCaps, SearchQuery, SearchSource},
};
use reqwest::Url;
use serde_json::{Map, Value};

use super::{
    dedupe_candidates, extract_magnet_xl, item_slices, looks_like_rss_feed, magnet_locator,
    parse_human_size, tag_attr, tag_text, AnimeRssFeed, AnimeRssItem, TrackerHttp, MIN_POLITE_GAP,
};

/// Stable plugin identifier for SubsPlease.
pub const PLUGIN: &str = "subsplease";
/// Default upstream SubsPlease base URL.
pub const DEFAULT_BASE_URL: &str = "https://subsplease.org";
/// Default resolution filter (`1080`).
pub const DEFAULT_RESOLUTION: &str = "1080";
/// Extension key in `PluginInstance::extensions` holding `Arc<SubsPleaseSource>`.
pub const SUBSPLEASE_RSS_EXTENSION_KEY: &str = "subsplease_rss";

const PROVIDER_LABEL: &str = "SubsPlease";

/// Resolution filter applied to SubsPlease JSON `downloads[]` and `/rss/` queries.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SubsPleaseResolution {
    #[default]
    R1080,
    R720,
    R480,
    Sd,
    All,
}

impl SubsPleaseResolution {
    /// Parses `"1080"`, `"1080p"`, `"720"`, `"720p"`, `"480"`, `"480p"`, `"sd"`, `"all"`, or `""`.
    pub fn parse(raw: &str) -> Result<Self, CoreError> {
        let normalized = raw.trim().to_ascii_lowercase();
        match normalized.as_str() {
            "" | "1080" | "1080p" => Ok(Self::R1080),
            "720" | "720p" => Ok(Self::R720),
            "480" | "480p" => Ok(Self::R480),
            "sd" => Ok(Self::Sd),
            "all" | "*" => Ok(Self::All),
            _ => Err(CoreError::invalid_fields(
                "SubsPlease: invalid resolution filter",
                vec![FieldError {
                    field: "resolution".to_owned(),
                    message: "Must be one of 1080, 720, 480, sd, or all.".to_owned(),
                }],
            )),
        }
    }

    /// Raw query string for `/rss/` (`t&r=1080`, `t&r=720`, `t&r=480`, `t&r=sd`, or `t`).
    pub fn rss_query(self) -> &'static str {
        match self {
            Self::R1080 => "t&r=1080",
            Self::R720 => "t&r=720",
            Self::R480 => "t&r=480",
            Self::Sd => "t&r=sd",
            Self::All => "t",
        }
    }

    /// True when a `downloads[].res` entry satisfies this filter.
    pub fn matches_res(self, raw_res: &str) -> bool {
        let lower = raw_res.trim().trim_end_matches('p').to_ascii_lowercase();
        match self {
            Self::All => true,
            Self::R1080 => lower == "1080",
            Self::R720 => lower == "720",
            Self::R480 | Self::Sd => lower == "480" || lower == "sd",
        }
    }
}

/// Configuration for one [`SubsPleaseSource`] instance.
#[derive(Debug, Clone)]
pub struct SubsPleaseConfig {
    pub base_url: String,
    pub resolution: SubsPleaseResolution,
    pub min_gap: Duration,
    pub strict_public_ips: bool,
}

impl Default for SubsPleaseConfig {
    fn default() -> Self {
        Self {
            base_url: DEFAULT_BASE_URL.to_owned(),
            resolution: SubsPleaseResolution::R1080,
            min_gap: MIN_POLITE_GAP,
            strict_public_ips: false,
        }
    }
}

/// One parsed search hit from SubsPlease's `/api/?f=search&tz=UTC&s=<query>` JSON endpoint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubsPleaseSearchHit {
    pub title: String,
    pub show: String,
    pub episode: String,
    pub is_pack: bool,
    pub resolution: String,
    pub release_date: Option<String>,
    pub size_bytes: Option<u64>,
    pub info_hash: Option<InfoHash>,
    pub locator: Locator,
    pub origin_label: String,
}

impl SubsPleaseSearchHit {
    /// Converts this typed search hit into a [`RawCandidate`].
    pub fn into_candidate(self) -> RawCandidate {
        RawCandidate {
            name: self.title,
            file_name: None,
            size_bytes: self.size_bytes,
            locator: self.locator,
            info_hash: self.info_hash,
            seeders: None,
            origin_label: Some(self.origin_label),
            cache_hint: None,
            files: Vec::new(),
        }
    }
}

/// Live SubsPlease search source, health checker, and RSS feed reader.
#[derive(Clone)]
pub struct SubsPleaseSource {
    id: SourceId,
    label: String,
    resolution: SubsPleaseResolution,
    http: TrackerHttp,
}

impl SubsPleaseSource {
    /// Builds a [`SubsPleaseSource`] without performing network I/O.
    pub fn new(
        id: SourceId,
        label: impl Into<String>,
        config: SubsPleaseConfig,
    ) -> Result<Self, CoreError> {
        let base = if config.base_url.trim().is_empty() {
            DEFAULT_BASE_URL
        } else {
            config.base_url.trim()
        };
        let http = TrackerHttp::new(
            PROVIDER_LABEL,
            PLUGIN,
            base,
            config.min_gap,
            config.strict_public_ips,
        )?;
        let label = label.into();
        let display_label = if label.trim().is_empty() {
            PROVIDER_LABEL.to_owned()
        } else {
            label
        };
        Ok(Self {
            id,
            label: display_label,
            resolution: config.resolution,
            http,
        })
    }

    /// Configured base URL.
    pub fn base_url(&self) -> &Url {
        self.http.base()
    }

    /// Configured resolution filter.
    pub fn resolution(&self) -> SubsPleaseResolution {
        self.resolution
    }

    /// Minimum inter-request pacing gap enforced by this instance (`>= 1500 ms`).
    pub fn min_gap(&self) -> Duration {
        self.http.pacer().min_gap()
    }

    /// Builds `/api/?f=search&tz=UTC&s=<term>`.
    pub fn build_search_url(&self, term: &str) -> Result<Url, CoreError> {
        let mut url = self.http.endpoint("/api/")?;
        {
            let mut pairs = url.query_pairs_mut();
            pairs.append_pair("f", "search");
            pairs.append_pair("tz", "UTC");
            pairs.append_pair("s", term.trim());
        }
        Ok(url)
    }

    /// Builds `/rss/?t&r=1080` (or configured resolution).
    pub fn build_rss_url(&self) -> Result<Url, CoreError> {
        let mut url = self.http.endpoint("/rss/")?;
        url.set_query(Some(self.resolution.rss_query()));
        Ok(url)
    }

    /// Executes one JSON API search query against `/api/?f=search&tz=UTC&s=<term>`.
    pub async fn search_api(&self, term: &str) -> Result<Vec<SubsPleaseSearchHit>, CoreError> {
        let trimmed = term.trim();
        if trimmed.is_empty() {
            return Ok(Vec::new());
        }
        let url = self.build_search_url(trimmed)?;
        let body = self.http.fetch_text(&url).await?;
        parse_subsplease_search_json(&body, self.resolution, &self.label)
    }
}

#[async_trait]
impl AnimeRssFeed for SubsPleaseSource {
    async fn fetch_rss(&self) -> Result<Vec<AnimeRssItem>, CoreError> {
        let url = self.build_rss_url()?;
        let xml = self.http.fetch_text(&url).await?;
        parse_subsplease_rss(&xml, self.resolution, &self.label)
    }
}

#[async_trait]
impl SearchSource for SubsPleaseSource {
    fn id(&self) -> SourceId {
        self.id.clone()
    }

    fn capabilities(&self) -> SearchCaps {
        SearchCaps {
            movies: true,
            episodes: true,
            season_packs: true,
            needs_external_ids: false,
        }
    }

    async fn search(&self, query: &SearchQuery) -> Result<Vec<RawCandidate>, CoreError> {
        let terms = build_subsplease_terms(query);
        let mut collected = Vec::new();
        for term in terms {
            let hits = self.search_api(&term).await?;
            if !hits.is_empty() {
                collected.extend(hits.into_iter().map(SubsPleaseSearchHit::into_candidate));
                break;
            }
        }
        Ok(dedupe_candidates(collected))
    }
}

#[async_trait]
impl ProviderHealth for SubsPleaseSource {
    async fn check(&self) -> ProviderStatus {
        let started = Instant::now();
        match self.fetch_rss().await {
            Ok(items) => ProviderStatus {
                healthy: true,
                message: format!(
                    "SubsPlease RSS answered ({} recent release(s)).",
                    items.len()
                ),
                latency_ms: Some(u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX)),
            },
            Err(error) => ProviderStatus {
                healthy: false,
                message: error.message().to_owned(),
                latency_ms: Some(u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX)),
            },
        }
    }
}

/// Builds ordered show search terms for SubsPlease (primary title first, plus up to two
/// distinct aliases so English TMDB titles fall back to Romaji SubsPlease titles).
pub fn build_subsplease_terms(query: &SearchQuery) -> Vec<String> {
    let mut terms = Vec::new();
    let primary = query.media.title.trim();
    if !primary.is_empty() {
        terms.push(primary.to_owned());
    }
    for alias in &query.aliases {
        if terms.len() >= 3 {
            break;
        }
        let candidate = alias.trim();
        if !candidate.is_empty()
            && !terms
                .iter()
                .any(|existing| existing.eq_ignore_ascii_case(candidate))
        {
            terms.push(candidate.to_owned());
        }
    }
    terms
}

/// Parses SubsPlease `/api/?f=search&tz=UTC&s=<query>` JSON payloads.
///
/// Handles both the standard PHP associative-map object (`{"Show - 01": {...}}`), PHP's
/// empty-result `[]` array, `{}` empty object, and array-of-entry payloads.
pub fn parse_subsplease_search_json(
    body: &str,
    filter: SubsPleaseResolution,
    origin_label: &str,
) -> Result<Vec<SubsPleaseSearchHit>, CoreError> {
    let root: Value = serde_json::from_str(body).map_err(|_| {
        CoreError::unavailable("SubsPlease: search endpoint did not return valid JSON")
    })?;
    let mut hits = Vec::new();
    match root {
        Value::Null => {}
        Value::Array(entries) => {
            for item in entries {
                if let Value::Object(obj) = item {
                    collect_entry_hits(None, &obj, filter, origin_label, &mut hits);
                }
            }
        }
        Value::Object(map) => collect_object_root(&map, filter, origin_label, &mut hits),
        _ => {
            return Err(CoreError::unavailable(
                "SubsPlease: unexpected JSON root shape",
            ));
        }
    }
    Ok(hits)
}

fn collect_object_root(
    map: &Map<String, Value>,
    filter: SubsPleaseResolution,
    origin_label: &str,
    hits: &mut Vec<SubsPleaseSearchHit>,
) {
    if let Some(Value::Array(results)) = map.get("results") {
        for item in results {
            if let Value::Object(obj) = item {
                collect_entry_hits(None, obj, filter, origin_label, hits);
            }
        }
        return;
    }
    for (key, value) in map {
        if let Value::Object(obj) = value {
            collect_entry_hits(Some(key.as_str()), obj, filter, origin_label, hits);
        }
    }
}

fn collect_entry_hits(
    release_key: Option<&str>,
    entry: &Map<String, Value>,
    filter: SubsPleaseResolution,
    origin_label: &str,
    out: &mut Vec<SubsPleaseSearchHit>,
) {
    let Some(downloads) = entry.get("downloads").and_then(Value::as_array) else {
        return;
    };
    let (fallback_show, fallback_ep) = split_release_key(release_key.unwrap_or(""));
    let show = value_as_string(entry, &["show", "title"])
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(fallback_show);
    if show.trim().is_empty() {
        return;
    }
    let episode = value_as_string(entry, &["episode", "ep"]).unwrap_or(fallback_ep);
    let is_pack = entry_is_pack(entry, release_key, &episode);
    let release_date = value_as_string(entry, &["release_date", "pub_date", "date", "time"])
        .filter(|d| !d.trim().is_empty());
    let entry_size = extract_json_size(entry);

    for dl in downloads {
        let Some(dl_obj) = dl.as_object() else {
            continue;
        };
        let raw_res = value_as_string(dl_obj, &["res", "resolution"]).unwrap_or_default();
        if !filter.matches_res(&raw_res) {
            continue;
        }
        let res_label = normalize_res_label(&raw_res);
        let title = format_subsplease_release_title(&show, &episode, is_pack, &res_label);
        let Some((locator, info_hash, magnet_size)) = resolve_download_locator(dl_obj, &title)
        else {
            continue;
        };
        let size_bytes = extract_json_size(dl_obj).or(magnet_size).or(entry_size);
        out.push(SubsPleaseSearchHit {
            title,
            show: show.trim().to_owned(),
            episode: episode.trim().to_owned(),
            is_pack,
            resolution: res_label,
            release_date: release_date.clone(),
            size_bytes,
            info_hash,
            locator,
            origin_label: origin_label.to_owned(),
        });
    }
}

fn resolve_download_locator(
    dl_obj: &Map<String, Value>,
    title: &str,
) -> Option<(Locator, Option<InfoHash>, Option<u64>)> {
    if let Some(magnet) = value_as_string(dl_obj, &["magnet", "magnet_url"]) {
        let trimmed = magnet.trim();
        if trimmed.starts_with("magnet:") {
            let hash = InfoHash::from_magnet(trimmed);
            let xl = extract_magnet_xl(trimmed);
            let locator = Locator::Torrent {
                info_hash: hash.clone(),
                source: TorrentSource::Magnet {
                    uri: SensitiveUrl::new(trimmed.to_owned()),
                },
            };
            return Some((locator, hash, xl));
        }
    }
    if let Some(raw_hash) = value_as_string(dl_obj, &["hash", "info_hash", "infoHash"]) {
        if let Ok(hash) = InfoHash::parse(&raw_hash) {
            return Some((magnet_locator(&hash, title), Some(hash), None));
        }
    }
    let torrent = value_as_string(dl_obj, &["torrent", "url"])?;
    let trimmed = torrent.trim();
    if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        let locator = Locator::Torrent {
            info_hash: None,
            source: TorrentSource::TorrentUrl {
                url: SensitiveUrl::new(trimmed.to_owned()),
            },
        };
        return Some((locator, None, None));
    }
    None
}

/// Formats a SubsPlease release name compatible with `flasharr_core::domain::release::smart_parse`
/// for both single episodes (`[SubsPlease] Show - 01 (1080p)`) and season/batch packs
/// (`[SubsPlease] Show - S01 (01-28) (1080p) [Batch]`).
pub fn format_subsplease_release_title(
    show: &str,
    episode: &str,
    is_pack: bool,
    res_label: &str,
) -> String {
    let clean_show = show.trim();
    let clean_ep = episode.trim();
    if is_pack {
        let has_season = smart_parse(clean_show).season.is_some();
        let season_tag = if has_season { "" } else { " - S01" };
        let has_range = !clean_ep.is_empty()
            && !clean_ep.eq_ignore_ascii_case("batch")
            && !clean_ep.eq_ignore_ascii_case("pack");
        return if has_range {
            format!("[SubsPlease] {clean_show}{season_tag} ({clean_ep}) ({res_label}) [Batch]")
        } else {
            format!("[SubsPlease] {clean_show}{season_tag} ({res_label}) [Batch]")
        };
    }
    let formatted_ep = match clean_ep.parse::<u32>() {
        Ok(num) if num < 10 && clean_ep.len() == 1 => format!("{num:02}"),
        _ if clean_ep.is_empty() => "01".to_owned(),
        _ => clean_ep.to_owned(),
    };
    format!("[SubsPlease] {clean_show} - {formatted_ep} ({res_label})")
}

fn entry_is_pack(entry: &Map<String, Value>, release_key: Option<&str>, episode: &str) -> bool {
    if entry.get("pack").and_then(Value::as_bool) == Some(true)
        || entry.get("batch").and_then(Value::as_bool) == Some(true)
    {
        return true;
    }
    let ep_lower = episode.trim().to_ascii_lowercase();
    if ep_lower.contains("batch")
        || ep_lower.contains("pack")
        || ep_lower.contains("complete")
        || is_episode_range(&ep_lower)
    {
        return true;
    }
    release_key.is_some_and(|key| {
        let lower = key.to_ascii_lowercase();
        lower.contains("batch") || (lower.contains('(') && lower.contains('-'))
    })
}

fn is_episode_range(ep: &str) -> bool {
    for sep in ['-', '~'] {
        if let Some((left, right)) = ep.split_once(sep) {
            let l = left.trim();
            let r = right.trim();
            if !l.is_empty()
                && !r.is_empty()
                && l.bytes().all(|b| b.is_ascii_digit())
                && r.bytes().all(|b| b.is_ascii_digit())
            {
                return true;
            }
        }
    }
    false
}

fn split_release_key(key: &str) -> (String, String) {
    let trimmed = key.trim();
    if let Some((show, ep)) = trimmed.rsplit_once(" - ") {
        return (show.trim().to_owned(), ep.trim().to_owned());
    }
    if let Some(paren_start) = trimmed.rfind('(') {
        if trimmed.ends_with(')') && paren_start > 0 {
            let inner = &trimmed[paren_start + 1..trimmed.len() - 1];
            if is_episode_range(&inner.to_ascii_lowercase()) {
                return (trimmed[..paren_start].trim().to_owned(), inner.to_owned());
            }
        }
    }
    (trimmed.to_owned(), String::new())
}

fn normalize_res_label(raw: &str) -> String {
    let trimmed = raw.trim();
    let lower = trimmed.to_ascii_lowercase();
    match lower.as_str() {
        "" | "1080" | "1080p" => "1080p".to_owned(),
        "720" | "720p" => "720p".to_owned(),
        "480" | "480p" | "sd" => "480p".to_owned(),
        "2160" | "2160p" | "4k" => "2160p".to_owned(),
        _ if lower.ends_with('p') => lower,
        _ if trimmed.bytes().all(|b| b.is_ascii_digit()) => format!("{trimmed}p"),
        _ => trimmed.to_owned(),
    }
}

fn value_as_string(obj: &Map<String, Value>, keys: &[&str]) -> Option<String> {
    for key in keys {
        match obj.get(*key) {
            Some(Value::String(s)) => return Some(s.clone()),
            Some(Value::Number(n)) => return Some(n.to_string()),
            _ => {}
        }
    }
    None
}

fn extract_json_size(obj: &Map<String, Value>) -> Option<u64> {
    for key in ["size_bytes", "sizeBytes", "bytes", "size"] {
        match obj.get(key) {
            Some(Value::Number(n)) => {
                if let Some(v) = n.as_u64() {
                    return Some(v);
                }
            }
            Some(Value::String(s)) => {
                if let Some(v) = parse_human_size(s) {
                    return Some(v);
                }
            }
            _ => {}
        }
    }
    None
}

/// Parses SubsPlease's `/rss/?t&r=1080` RSS 2.0 XML feed into [`AnimeRssItem`]s.
pub fn parse_subsplease_rss(
    xml: &str,
    filter: SubsPleaseResolution,
    origin_label: &str,
) -> Result<Vec<AnimeRssItem>, CoreError> {
    if !looks_like_rss_feed(xml) {
        return Err(CoreError::unavailable(
            "SubsPlease: response was not a valid RSS XML feed",
        ));
    }
    let mut items = Vec::new();
    for slice in item_slices(xml) {
        if let Some(parsed) = parse_subsplease_rss_item(slice, filter, origin_label) {
            items.push(parsed);
        }
    }
    Ok(items)
}

fn parse_subsplease_rss_item(
    item: &str,
    filter: SubsPleaseResolution,
    origin_label: &str,
) -> Option<AnimeRssItem> {
    let title = tag_text(item, "title")
        .map(|t| t.trim().to_owned())
        .filter(|t| !t.is_empty())?;
    if !rss_item_matches_resolution(&title, tag_text(item, "category").as_deref(), filter) {
        return None;
    }
    let guid = tag_text(item, "guid").filter(|g| !g.is_empty());
    let raw_link = tag_attr(item, "enclosure", "url").or_else(|| tag_text(item, "link"));
    let hash_from_guid = guid.as_deref().and_then(|g| InfoHash::parse(g).ok());
    let hash_from_tag = tag_text(item, "subsplease:infoHash")
        .or_else(|| tag_text(item, "nyaa:infoHash"))
        .and_then(|h| InfoHash::parse(&h).ok());
    let (locator, info_hash) = resolve_rss_locator(
        &title,
        raw_link.as_deref(),
        hash_from_tag.or(hash_from_guid),
    )?;
    let size_bytes = tag_text(item, "subsplease:size")
        .or_else(|| tag_text(item, "nyaa:size"))
        .or_else(|| tag_text(item, "size"))
        .and_then(|s| parse_human_size(&s))
        .or_else(|| {
            tag_attr(item, "enclosure", "length").and_then(|len| len.trim().parse::<u64>().ok())
        })
        .or_else(|| raw_link.as_deref().and_then(extract_magnet_xl));
    Some(AnimeRssItem {
        guid,
        title,
        locator,
        size_bytes,
        seeders: tag_text(item, "nyaa:seeders").and_then(|v| v.trim().parse::<u32>().ok()),
        leechers: tag_text(item, "nyaa:leechers").and_then(|v| v.trim().parse::<u32>().ok()),
        info_hash,
        published_at: tag_text(item, "pubDate").filter(|d| !d.is_empty()),
        origin_label: Some(origin_label.to_owned()),
    })
}

fn rss_item_matches_resolution(
    title: &str,
    category: Option<&str>,
    filter: SubsPleaseResolution,
) -> bool {
    if filter == SubsPleaseResolution::All {
        return true;
    }
    if let Some(cat) = category {
        if let Some((_, res)) = cat.rsplit_once('-') {
            if !res.trim().is_empty() {
                return filter.matches_res(res.trim());
            }
        }
    }
    if let Some(parsed_res) = smart_parse(title).resolution {
        return filter.matches_res(&parsed_res);
    }
    true
}

fn resolve_rss_locator(
    title: &str,
    raw_link: Option<&str>,
    known_hash: Option<InfoHash>,
) -> Option<(Locator, Option<InfoHash>)> {
    if let Some(link) = raw_link.map(str::trim) {
        if link.starts_with("magnet:") {
            let hash = InfoHash::from_magnet(link).or(known_hash);
            let locator = Locator::Torrent {
                info_hash: hash.clone(),
                source: TorrentSource::Magnet {
                    uri: SensitiveUrl::new(link.to_owned()),
                },
            };
            return Some((locator, hash));
        }
    }
    if let Some(hash) = known_hash {
        return Some((magnet_locator(&hash, title), Some(hash)));
    }
    let link = raw_link?.trim();
    if link.starts_with("http://") || link.starts_with("https://") {
        let locator = Locator::Torrent {
            info_hash: None,
            source: TorrentSource::TorrentUrl {
                url: SensitiveUrl::new(link.to_owned()),
            },
        };
        return Some((locator, None));
    }
    None
}

#[cfg(test)]
mod tests {
    use std::{
        collections::HashMap,
        sync::{Arc, Mutex},
    };

    use axum::{
        extract::{Query, RawQuery, State},
        http::{header, StatusCode},
        response::IntoResponse,
        routing::get,
        Router,
    };
    use flasharr_core::domain::{
        media::{ExternalIds, MediaKind, MediaRef, Target},
        release::{episode_candidate_valid, season_candidate_valid},
        ErrorClass,
    };

    use super::*;

    const REALISTIC_SUBSPLEASE_JSON: &str = r#"{
      "Sousou no Frieren - 05": {
        "time": "15:00",
        "release_date": "Fri, 06 Oct 2023 15:00:00 +0000",
        "show": "Sousou no Frieren",
        "episode": "05",
        "downloads": [
          {
            "res": "480",
            "magnet": "magnet:?xt=urn:btih:1111111111111111111111111111111111111111&dn=%5BSubsPlease%5D+Sousou+no+Frieren+-+05+%28480p%29&xl=367001600"
          },
          {
            "res": "720",
            "magnet": "magnet:?xt=urn:btih:2222222222222222222222222222222222222222&dn=%5BSubsPlease%5D+Sousou+no+Frieren+-+05+%28720p%29",
            "size": "712.5 MiB"
          },
          {
            "res": "1080",
            "magnet": "magnet:?xt=urn:btih:3333333333333333333333333333333333333333&dn=%5BSubsPlease%5D+Sousou+no+Frieren+-+05+%281080p%29&xl=1468006400"
          }
        ]
      },
      "Sousou no Frieren (01-28)": {
        "release_date": "Fri, 22 Mar 2024 18:00:00 +0000",
        "show": "Sousou no Frieren",
        "episode": "01-28",
        "downloads": [
          {
            "res": "1080",
            "magnet": "magnet:?xt=urn:btih:4444444444444444444444444444444444444444&dn=%5BSubsPlease%5D+Sousou+no+Frieren+%2801-28%29+%281080p%29+%5BBatch%5D",
            "size": "38.5 GiB"
          }
        ]
      }
    }"#;

    const REALISTIC_SUBSPLEASE_RSS: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<rss xmlns:subsplease="https://subsplease.org/rss" version="2.0">
  <channel>
    <title>SubsPlease RSS</title>
    <link>https://subsplease.org</link>
    <description>RSS feed for SubsPlease releases (1080p)</description>
    <item>
      <title>[SubsPlease] Sousou no Frieren - 05 (1080p) [F02B9CEE].mkv</title>
      <link>magnet:?xt=urn:btih:3333333333333333333333333333333333333333&amp;dn=%5BSubsPlease%5D+Sousou+no+Frieren+-+05+%281080p%29&amp;tr=http%3A%2F%2Fnyaa.tracker.wf%3A7777%2Fannounce</link>
      <guid isPermaLink="false">3333333333333333333333333333333333333333</guid>
      <pubDate>Fri, 06 Oct 2023 15:00:00 +0000</pubDate>
      <category>Sousou no Frieren - 1080</category>
      <subsplease:size>1.37 GiB</subsplease:size>
    </item>
  </channel>
</rss>"#;

    #[derive(Clone, Default)]
    struct FakeSubsPleaseState {
        api_queries: Arc<Mutex<Vec<HashMap<String, String>>>>,
        rss_raw_queries: Arc<Mutex<Vec<Option<String>>>>,
        status: Arc<Mutex<StatusCode>>,
        only_match_show: Arc<Mutex<Option<String>>>,
    }

    async fn start_fake_subsplease(state: FakeSubsPleaseState) -> String {
        let app = Router::new()
            .route(
                "/api/",
                get(
                    |State(st): State<FakeSubsPleaseState>,
                     Query(params): Query<HashMap<String, String>>| async move {
                        st.api_queries.lock().unwrap().push(params.clone());
                        let code = *st.status.lock().unwrap();
                        if code != StatusCode::OK {
                            return (code, "error").into_response();
                        }
                        if let Some(expected) = st.only_match_show.lock().unwrap().clone() {
                            if params.get("s").map(String::as_str) != Some(expected.as_str()) {
                                return (
                                    StatusCode::OK,
                                    [(header::CONTENT_TYPE, "application/json")],
                                    "[]",
                                )
                                    .into_response();
                            }
                        }
                        (
                            StatusCode::OK,
                            [(header::CONTENT_TYPE, "application/json")],
                            REALISTIC_SUBSPLEASE_JSON,
                        )
                            .into_response()
                    },
                ),
            )
            .route(
                "/rss/",
                get(
                    |State(st): State<FakeSubsPleaseState>, RawQuery(raw_q): RawQuery| async move {
                        st.rss_raw_queries.lock().unwrap().push(raw_q);
                        let code = *st.status.lock().unwrap();
                        if code != StatusCode::OK {
                            return (code, "error").into_response();
                        }
                        (
                            StatusCode::OK,
                            [(header::CONTENT_TYPE, "application/rss+xml")],
                            REALISTIC_SUBSPLEASE_RSS,
                        )
                            .into_response()
                    },
                ),
            )
            .with_state(state);
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        format!("http://{addr}")
    }

    #[test]
    fn parses_subsplease_json_episodes_packs_resolutions_and_empty_array() {
        assert!(
            parse_subsplease_search_json("[]", SubsPleaseResolution::R1080, "SubsPlease")
                .unwrap()
                .is_empty()
        );
        assert!(
            parse_subsplease_search_json("{}", SubsPleaseResolution::R1080, "SubsPlease")
                .unwrap()
                .is_empty()
        );

        let r1080 = parse_subsplease_search_json(
            REALISTIC_SUBSPLEASE_JSON,
            SubsPleaseResolution::R1080,
            "SubsPlease",
        )
        .unwrap();
        assert_eq!(r1080.len(), 2);

        let ep = r1080.iter().find(|h| !h.is_pack).unwrap();
        assert_eq!(ep.title, "[SubsPlease] Sousou no Frieren - 05 (1080p)");
        assert_eq!(ep.size_bytes, Some(1_468_006_400));
        assert_eq!(
            ep.release_date.as_deref(),
            Some("Fri, 06 Oct 2023 15:00:00 +0000")
        );
        assert_eq!(
            ep.info_hash.as_ref().map(InfoHash::as_str),
            Some("3333333333333333333333333333333333333333")
        );
        // Formatted episode release title satisfies flasharr-core's episode validator!
        assert!(episode_candidate_valid(
            "Sousou no Frieren",
            &ep.title,
            1,
            5,
            &[]
        ));

        let pack = r1080.iter().find(|h| h.is_pack).unwrap();
        assert_eq!(
            pack.title,
            "[SubsPlease] Sousou no Frieren - S01 (01-28) (1080p) [Batch]"
        );
        assert_eq!(pack.size_bytes, parse_human_size("38.5 GiB"));
        // Formatted pack release title satisfies flasharr-core's season validator!
        assert!(season_candidate_valid(
            "Sousou no Frieren",
            &pack.title,
            1,
            &[]
        ));

        let all_res = parse_subsplease_search_json(
            REALISTIC_SUBSPLEASE_JSON,
            SubsPleaseResolution::All,
            "SubsPlease",
        )
        .unwrap();
        assert_eq!(all_res.len(), 4);
    }

    #[test]
    fn builds_exact_api_and_rss_urls_and_parses_rss_xml() {
        let source = SubsPleaseSource::new(
            SourceId::new("sp-1").unwrap(),
            "SubsPlease",
            SubsPleaseConfig::default(),
        )
        .unwrap();
        assert_eq!(
            source
                .build_search_url("Sousou no Frieren")
                .unwrap()
                .as_str(),
            "https://subsplease.org/api/?f=search&tz=UTC&s=Sousou+no+Frieren"
        );
        assert_eq!(
            source.build_rss_url().unwrap().as_str(),
            "https://subsplease.org/rss/?t&r=1080"
        );

        let rss_items = parse_subsplease_rss(
            REALISTIC_SUBSPLEASE_RSS,
            SubsPleaseResolution::R1080,
            "SubsPlease",
        )
        .unwrap();
        assert_eq!(rss_items.len(), 1);
        assert_eq!(
            rss_items[0].info_hash.as_ref().map(InfoHash::as_str),
            Some("3333333333333333333333333333333333333333")
        );
        assert_eq!(rss_items[0].size_bytes, parse_human_size("1.37 GiB"));
    }

    #[tokio::test]
    async fn contract_searches_api_polls_rss_and_reports_health() {
        let state = FakeSubsPleaseState {
            status: Arc::new(Mutex::new(StatusCode::OK)),
            only_match_show: Arc::new(Mutex::new(Some("Sousou no Frieren".to_owned()))),
            ..FakeSubsPleaseState::default()
        };
        let base = start_fake_subsplease(state.clone()).await;
        let source = SubsPleaseSource::new(
            SourceId::new("sp-contract").unwrap(),
            "SubsPlease",
            SubsPleaseConfig {
                base_url: base,
                resolution: SubsPleaseResolution::R1080,
                ..SubsPleaseConfig::default()
            },
        )
        .unwrap();

        let query = SearchQuery {
            media: MediaRef {
                kind: MediaKind::Series,
                ids: ExternalIds::default(),
                title: "Frieren: Beyond Journey's End".to_owned(),
                year: Some(2023),
            },
            target: Target::Episode {
                season: 1,
                episode: 5,
            },
            aliases: vec!["Sousou no Frieren".to_owned()],
        };

        let started = Instant::now();
        let candidates = source.search(&query).await.unwrap();
        let search_elapsed = started.elapsed();
        assert_eq!(candidates.len(), 2);
        // First request ("Frieren: Beyond Journey's End") returned `[]`; second ("Sousou no Frieren")
        // succeeded after >= 1500 ms polite pacing.
        assert!(
            search_elapsed >= Duration::from_millis(1450),
            "expected >= 1500ms polite pacing across 2 API calls, got {search_elapsed:?}"
        );

        let api_calls = state.api_queries.lock().unwrap().clone();
        assert_eq!(api_calls.len(), 2);
        assert_eq!(api_calls[0].get("f").map(String::as_str), Some("search"));
        assert_eq!(api_calls[0].get("tz").map(String::as_str), Some("UTC"));
        assert_eq!(
            api_calls[1].get("s").map(String::as_str),
            Some("Sousou no Frieren")
        );

        let health = source.check().await;
        assert!(health.healthy, "{}", health.message);
        let rss_calls = state.rss_raw_queries.lock().unwrap().clone();
        assert_eq!(rss_calls, vec![Some("t&r=1080".to_owned())]);
    }

    #[tokio::test]
    async fn contract_server_errors_classify_as_transient_and_unhealthy() {
        let state = FakeSubsPleaseState {
            status: Arc::new(Mutex::new(StatusCode::SERVICE_UNAVAILABLE)),
            ..FakeSubsPleaseState::default()
        };
        let base = start_fake_subsplease(state).await;
        let source = SubsPleaseSource::new(
            SourceId::new("sp-503").unwrap(),
            "SubsPlease",
            SubsPleaseConfig {
                base_url: base,
                ..SubsPleaseConfig::default()
            },
        )
        .unwrap();
        let err = source.search_api("Frieren").await.unwrap_err();
        assert_eq!(err.class(), &ErrorClass::Transient);
        assert!(err.is_retryable());
    }
}
