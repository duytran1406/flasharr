//! Zero-API-key Podnapisi XML subtitle adapter (`PLUGIN = "podnapisi"`).
//!
//! Queries `GET /subtitles/search/old?sXML=1&sL=vi,en&sK=<title>&sY=<year>&sTS=<season>&sTE=<episode>`
//! and downloads `/subtitles/<pid>/download` `.zip` archives safely through
//! [`crate::common::net_guard::fetch_checked`] + [`super::archive::extract_subtitle`].

use std::time::Duration;

use flasharr_core::domain::CoreError;
use reqwest::{header, Client, Response, Url};

use crate::common::{
    http::{build_client, transport_error, HttpProfile, RedirectRule},
    net_guard::{fetch_checked, FetchPolicy},
};

use super::{
    archive::extract_subtitle,
    models::{
        decode_download_id, encode_download_id, endpoint_url, format_language_list,
        infer_format_from_filename, map_http_error, normalize_lang, parse_base_url,
        SubtitleCandidate, SubtitlePayload, SubtitleQuery, MAX_SUBTITLE_BYTES, USER_AGENT,
    },
};

/// Stable plugin identifier for Podnapisi.
pub const PLUGIN: &str = "podnapisi";

/// Default Podnapisi base URL.
pub const DEFAULT_BASE_URL: &str = "https://www.podnapisi.net";

const REQUEST_TIMEOUT: Duration = Duration::from_secs(15);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);

/// Typed zero-API-key Podnapisi XML search + ZIP download client.
#[derive(Clone)]
pub struct PodnapisiClient {
    base_url: Url,
    http: Client,
}

impl PodnapisiClient {
    /// Builds a client against `base_url` (or [`DEFAULT_BASE_URL`] if empty).
    /// Performs no network I/O and requires zero credentials.
    pub fn new(base_url: &str) -> Result<Self, CoreError> {
        let effective = if base_url.trim().is_empty() {
            DEFAULT_BASE_URL
        } else {
            base_url.trim()
        };
        let parsed_base = parse_base_url(effective, PLUGIN)?;
        let http = build_client(&HttpProfile {
            name: PLUGIN,
            timeout: REQUEST_TIMEOUT,
            connect_timeout: CONNECT_TIMEOUT,
            user_agent: USER_AGENT,
            redirects: RedirectRule::SameOriginOnly,
        })?;
        Ok(Self {
            base_url: parsed_base,
            http,
        })
    }

    /// Builds a zero-config client pointing at [`DEFAULT_BASE_URL`].
    pub fn default_client() -> Result<Self, CoreError> {
        Self::new(DEFAULT_BASE_URL)
    }

    /// Stable provider identifier (`"podnapisi"`).
    pub fn id(&self) -> &'static str {
        PLUGIN
    }

    /// Configured Podnapisi origin.
    pub fn base_url(&self) -> &Url {
        &self.base_url
    }

    /// Queries `/subtitles/search/old?sXML=1&...` and parses XML `<subtitle>` items.
    pub async fn search(&self, query: &SubtitleQuery) -> Result<Vec<SubtitleCandidate>, CoreError> {
        let title = query.effective_title();
        if title.is_empty() {
            return Ok(Vec::new());
        }
        let mut url = endpoint_url(&self.base_url, PLUGIN, "/subtitles/search/old")?;
        append_search_params(&mut url, query, title);

        let response = self
            .http
            .get(url)
            .header(header::ACCEPT, "application/xml, text/xml, */*")
            .send()
            .await
            .map_err(|err| transport_error(PLUGIN, "subtitle search", &err))?;

        let xml_text = self.read_xml_text(response).await?;
        parse_podnapisi_xml(&xml_text, query)
    }

    /// Downloads `/subtitles/<pid>/download` ZIP archive via [`fetch_checked`]
    /// and extracts `.srt` / `.ass` / `.vtt` in memory.
    pub async fn download(&self, download_id: &str) -> Result<SubtitlePayload, CoreError> {
        let (raw_pid, episode_tag) = decode_download_id(download_id);
        let pid = raw_pid.trim();
        if !is_safe_pid(pid) {
            return Err(CoreError::invalid("podnapisi: invalid subtitle pid"));
        }
        let dl_url = endpoint_url(
            &self.base_url,
            PLUGIN,
            &format!("/subtitles/{pid}/download"),
        )?;
        let policy = FetchPolicy {
            allow_private_origin: Some(&self.base_url),
            allow_cross_origin: true,
            api_key: None,
            max_bytes: MAX_SUBTITLE_BYTES,
            content_types: &[],
        };
        let fetched = fetch_checked(dl_url.as_str(), &policy).await?;
        extract_subtitle(&fetched.bytes, episode_tag)
    }

    /// Lightweight zero-key XML probe verifying Podnapisi reachability.
    pub async fn health_probe(&self) -> Result<(), CoreError> {
        let mut url = endpoint_url(&self.base_url, PLUGIN, "/subtitles/search/old")?;
        {
            let mut pairs = url.query_pairs_mut();
            pairs.append_pair("sXML", "1");
            pairs.append_pair("sL", "en");
            pairs.append_pair("sK", "Matrix");
        }
        let response = self
            .http
            .get(url)
            .header(header::ACCEPT, "application/xml, text/xml, */*")
            .send()
            .await
            .map_err(|err| transport_error(PLUGIN, "health probe", &err))?;
        let xml_text = self.read_xml_text(response).await?;
        if !xml_text.contains("<results") {
            return Err(CoreError::unavailable(
                "podnapisi: health probe returned non-XML response",
            ));
        }
        Ok(())
    }

    async fn read_xml_text(&self, response: Response) -> Result<String, CoreError> {
        let status = response.status();
        let headers = response.headers().clone();
        let bytes = response
            .bytes()
            .await
            .map_err(|err| transport_error(PLUGIN, "reading XML response", &err))?;
        if !status.is_success() {
            return Err(map_http_error(PLUGIN, status, &headers, None, None));
        }
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    }
}

fn append_search_params(url: &mut Url, query: &SubtitleQuery, title: &str) {
    let languages = format_language_list(&query.languages, false);
    let mut pairs = url.query_pairs_mut();
    pairs.append_pair("sXML", "1");
    pairs.append_pair("sL", &languages);
    pairs.append_pair("sK", title);
    if let Some(year) = query.effective_year() {
        pairs.append_pair("sY", &year.to_string());
    }
    if let Some(season) = query.season {
        pairs.append_pair("sTS", &season.to_string());
    }
    if let Some(episode) = query.episode {
        pairs.append_pair("sTE", &episode.to_string());
    }
}

fn is_safe_pid(pid: &str) -> bool {
    !pid.is_empty()
        && pid.len() <= 64
        && pid
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_')
}

fn parse_podnapisi_xml(
    xml: &str,
    query: &SubtitleQuery,
) -> Result<Vec<SubtitleCandidate>, CoreError> {
    if !xml.contains("<results") {
        return Err(CoreError::unavailable(
            "podnapisi: response is missing <results> XML root",
        ));
    }
    let ep_tag = query.episode_tag();
    let fallback_title = query.effective_title();
    let mut candidates = Vec::new();
    let mut rest = xml;

    while let Some(start_idx) = rest.find("<subtitle>") {
        let after_open = &rest[start_idx + "<subtitle>".len()..];
        let Some(end_idx) = after_open.find("</subtitle>") else {
            break;
        };
        let block = &after_open[..end_idx];
        rest = &after_open[end_idx + "</subtitle>".len()..];

        if let Some(candidate) = parse_subtitle_block(block, query, ep_tag, fallback_title) {
            candidates.push(candidate);
        }
    }
    Ok(candidates)
}

fn parse_subtitle_block(
    block: &str,
    query: &SubtitleQuery,
    ep_tag: Option<super::models::EpisodeTag>,
    fallback_title: &str,
) -> Option<SubtitleCandidate> {
    let pid = extract_tag_value(block, "pid")
        .or_else(|| extract_tag_value(block, "id"))
        .filter(|id| is_safe_pid(id))?;

    if xml_episode_mismatches(block, query) {
        return None;
    }

    let language = extract_tag_value(block, "language")
        .and_then(|v| normalize_lang(&v))
        .or_else(|| extract_tag_value(block, "languageName").and_then(|v| normalize_lang(&v)))?;

    let (hearing_impaired, forced) = parse_flags(block);
    if !query.include_hearing_impaired && hearing_impaired {
        return None;
    }

    let release_name = first_non_empty_release(block)
        .or_else(|| extract_tag_value(block, "title"))
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| fallback_title.to_owned());

    let download_count = extract_tag_value(block, "downloads")
        .and_then(|d| d.parse::<u64>().ok())
        .unwrap_or(0);
    let format = infer_format_from_filename(&release_name).to_owned();

    Some(SubtitleCandidate {
        provider: PLUGIN.to_owned(),
        download_id: encode_download_id(&pid, ep_tag),
        language,
        release_name,
        format,
        hearing_impaired,
        forced,
        download_count,
        hash_matched: false,
    })
}

fn xml_episode_mismatches(block: &str, query: &SubtitleQuery) -> bool {
    if let Some(req_season) = query.season {
        if let Some(tv_season) = extract_tag_value(block, "tvSeason")
            .and_then(|s| s.parse::<u32>().ok())
            .filter(|&n| n > 0)
        {
            if tv_season != req_season {
                return true;
            }
        }
    }
    if let Some(req_ep) = query.episode {
        if let Some(tv_ep) = extract_tag_value(block, "tvEpisode")
            .and_then(|e| e.parse::<u32>().ok())
            .filter(|&n| n > 0)
        {
            if tv_ep != req_ep {
                return true;
            }
        }
    }
    false
}

fn first_non_empty_release(block: &str) -> Option<String> {
    let mut cursor = block;
    while let Some(open_idx) = cursor.find("<release>") {
        let after = &cursor[open_idx + "<release>".len()..];
        let end_idx = after.find("</release>")?;
        let cleaned = clean_xml_text(&after[..end_idx]);
        if !cleaned.is_empty() {
            return Some(cleaned);
        }
        cursor = &after[end_idx + "</release>".len()..];
    }
    None
}

fn parse_flags(block: &str) -> (bool, bool) {
    let flags_raw = extract_tag_value(block, "flags").unwrap_or_default();
    let mut hi = false;
    let mut forced = false;
    for token in flags_raw.split(|ch: char| !ch.is_ascii_alphabetic()) {
        match token {
            "n" | "N" | "hearing" | "hi" | "HI" => hi = true,
            "f" | "F" | "foreign" | "forced" => forced = true,
            _ => {}
        }
    }
    // Single-letter concatenated Podnapisi flags like "nu" or "nf"
    if !flags_raw.contains(' ') && flags_raw.len() <= 4 {
        if flags_raw.contains('n') {
            hi = true;
        }
        if flags_raw.contains('f') {
            forced = true;
        }
    }
    (hi, forced)
}

fn extract_tag_value(block: &str, tag: &str) -> Option<String> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let start = block.find(&open)? + open.len();
    let rest = &block[start..];
    let end = rest.find(&close)?;
    let val = clean_xml_text(&rest[..end]);
    (!val.is_empty()).then_some(val)
}

fn clean_xml_text(raw: &str) -> String {
    let trimmed = raw.trim();
    if let Some(cdata) = trimmed
        .strip_prefix("<![CDATA[")
        .and_then(|s| s.strip_suffix("]]>"))
    {
        return cdata.trim().to_owned();
    }
    unescape_xml_entities(trimmed)
}

fn unescape_xml_entities(input: &str) -> String {
    if !input.contains('&') {
        return input.to_owned();
    }
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        let after_amp = &rest[amp + 1..];
        if let Some(semi) = after_amp.find(';') {
            let entity = &after_amp[..semi];
            if let Some(ch) = decode_xml_entity(entity) {
                out.push(ch);
                rest = &after_amp[semi + 1..];
                continue;
            }
        }
        out.push('&');
        rest = after_amp;
    }
    out.push_str(rest);
    out
}

fn decode_xml_entity(entity: &str) -> Option<char> {
    match entity {
        "amp" => Some('&'),
        "lt" => Some('<'),
        "gt" => Some('>'),
        "quot" => Some('"'),
        "apos" => Some('\''),
        _ if entity.starts_with("#x") || entity.starts_with("#X") => {
            u32::from_str_radix(&entity[2..], 16)
                .ok()
                .and_then(char::from_u32)
        }
        _ if entity.starts_with('#') => entity[1..].parse::<u32>().ok().and_then(char::from_u32),
        _ => None,
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;
    use axum::{
        extract::{Path, Query},
        http::StatusCode,
        response::IntoResponse,
        routing::get,
        Router,
    };
    use flasharr_core::domain::ErrorClass;
    use std::collections::HashMap;

    use crate::subtitles::archive::tests::build_zip;

    async fn spawn_fake_podnapisi() -> String {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base_url = format!("http://{}", listener.local_addr().unwrap());
        let app = Router::new()
            .route("/subtitles/search/old", get(handle_xml_search))
            .route("/subtitles/:pid/download", get(handle_zip_download));
        tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });
        base_url
    }

    async fn handle_xml_search(Query(params): Query<HashMap<String, String>>) -> impl IntoResponse {
        assert_eq!(params.get("sXML").map(String::as_str), Some("1"));
        let keyword = params.get("sK").map(String::as_str).unwrap_or("");
        if keyword == "TRIGGER_429" {
            return (
                StatusCode::TOO_MANY_REQUESTS,
                [(axum::http::header::RETRY_AFTER, "25")],
                "Rate limit",
            )
                .into_response();
        }
        if keyword == "Matrix" {
            return (
                StatusCode::OK,
                [(axum::http::header::CONTENT_TYPE, "application/xml")],
                "<?xml version=\"1.0\" encoding=\"utf-8\"?><results><pagination><results>0</results></pagination></results>",
            )
                .into_response();
        }

        assert_eq!(params.get("sL").map(String::as_str), Some("vi,en"));
        assert_eq!(params.get("sY").map(String::as_str), Some("2024"));
        assert_eq!(params.get("sTS").map(String::as_str), Some("2"));
        assert_eq!(params.get("sTE").map(String::as_str), Some("3"));

        let xml = r#"<?xml version="1.0" encoding="utf-8"?>
<results>
  <pagination><current>1</current><count>1</count><results>2</results></pagination>
  <subtitle>
    <id>901</id>
    <pid>ViPod88</pid>
    <title>Shogun &amp; Co</title>
    <year>2024</year>
    <releases>
      <release><![CDATA[Shogun.2024.S02E03.1080p.DSNP.WEB-DL-NTb]]></release>
    </releases>
    <languageName>Vietnamese</languageName>
    <language>vi</language>
    <tvSeason>2</tvSeason>
    <tvEpisode>3</tvEpisode>
    <flags>u</flags>
    <downloads>640</downloads>
  </subtitle>
  <subtitle>
    <id>902</id>
    <pid>EnPod99</pid>
    <title>Shogun</title>
    <year>2024</year>
    <release>Shogun.2024.S02E03.1080p.WEB-DL.HI</release>
    <languageName>English</languageName>
    <language>en</language>
    <tvSeason>2</tvSeason>
    <tvEpisode>3</tvEpisode>
    <flags>nf</flags>
    <downloads>1200</downloads>
  </subtitle>
</results>"#;
        (
            StatusCode::OK,
            [(
                axum::http::header::CONTENT_TYPE,
                "application/xml; charset=utf-8",
            )],
            xml,
        )
            .into_response()
    }

    async fn handle_zip_download(Path(pid): Path<String>) -> impl IntoResponse {
        match pid.as_str() {
            "ViPod88" => (
                StatusCode::OK,
                [(axum::http::header::CONTENT_TYPE, "application/zip")],
                build_zip(&[(
                    "Shogun.S02E03.vi.srt",
                    "1\n00:00:01,500 --> 00:00:04,000\nLãnh chúa Toranaga đã đến.\n".as_bytes(),
                )]),
            )
                .into_response(),
            "EnPod99" => (
                StatusCode::OK,
                [(axum::http::header::CONTENT_TYPE, "application/zip")],
                build_zip(&[(
                    "Shogun.S02E03.en.srt",
                    b"1\n00:00:01,500 --> 00:00:04,000\nLord Toranaga has arrived.\n".as_slice(),
                )]),
            )
                .into_response(),
            _ => (StatusCode::NOT_FOUND, "missing").into_response(),
        }
    }

    #[tokio::test]
    async fn zero_key_podnapisi_searches_xml_and_downloads_zip_srt() {
        let base = spawn_fake_podnapisi().await;
        let client = PodnapisiClient::new(&base).unwrap();

        client.health_probe().await.unwrap();

        let mut query = SubtitleQuery::episode("Shogun", 2, 3, Some(126308));
        query.year = Some(2024);
        let results = client.search(&query).await.unwrap();
        assert_eq!(results.len(), 2);
        assert_eq!(results[0].language, "vi");
        assert_eq!(results[0].download_id, "ViPod88#S02E03");
        assert_eq!(
            results[0].release_name,
            "Shogun.2024.S02E03.1080p.DSNP.WEB-DL-NTb"
        );
        assert!(!results[0].hearing_impaired);
        assert_eq!(results[0].download_count, 640);

        assert_eq!(results[1].language, "en");
        assert!(results[1].hearing_impaired);
        assert!(results[1].forced);

        let vi_sub = client.download(&results[0].download_id).await.unwrap();
        assert_eq!(vi_sub.format, "srt");
        assert!(std::str::from_utf8(&vi_sub.bytes)
            .unwrap()
            .contains("Lãnh chúa Toranaga đã đến."));

        // Reject traversal PIDs before making network calls
        let bad_pid = client.download("../etc/passwd").await.unwrap_err();
        assert_eq!(bad_pid.class(), &ErrorClass::Invalid);
    }

    #[tokio::test]
    async fn podnapisi_maps_429_rate_limit_cleanly() {
        let base = spawn_fake_podnapisi().await;
        let client = PodnapisiClient::new(&base).unwrap();
        let err = client
            .search(&SubtitleQuery::movie("TRIGGER_429", None, None))
            .await
            .unwrap_err();
        assert_eq!(
            err.class(),
            &ErrorClass::RateLimited {
                retry_after: Duration::from_secs(25)
            }
        );
    }
}
