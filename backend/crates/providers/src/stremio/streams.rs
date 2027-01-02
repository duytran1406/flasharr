//! Parsing the streams an add-on returns.

use flasharr_core::domain::{
    locator::{SensitiveUrl, StreamFormat, StreamHeader},
    CoreError,
};
use serde::{Deserialize, Serialize};

use crate::common::net_guard::is_disallowed_ip;

/// Debrid metadata reported directly by a Debrid-configured Stremio add-on
/// (e.g. Torrentio TB, Comet | ElfHosted | TB, Jackettio TB, StremThru Torz).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DebridStreamHint {
    /// Canonical provider slug (e.g. `"torbox"`, `"real-debrid"`, `"alldebrid"`).
    pub provider: String,
    /// True only when the add-on explicitly flags the stream as instant-cached.
    pub instant_cached: bool,
}

/// One stream from an add-on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StreamCandidate {
    /// The info hash, lowercased (empty when the add-on returned an opaque Debrid playback URL).
    pub info_hash: String,
    /// The file index inside the torrent.
    pub file_idx: Option<u32>,
    /// The sanitised hints of the stream.
    #[serde(default)]
    pub behavior_hints: BehaviorHints,
    /// Embedded Debrid provider + instant-cache state reported by the add-on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub debrid: Option<DebridStreamHint>,
    /// Direct HTTPS playback URL returned by a Debrid-configured or HTTP/HLS add-on.
    /// Never serialized so credentials/tokens embedded in add-on URLs never leak.
    #[serde(skip)]
    pub playback_url: Option<SensitiveUrl>,
    /// Sanitized request headers from `behaviorHints.proxyHeaders.request` (never serialized).
    #[serde(skip)]
    pub proxy_headers: Vec<StreamHeader>,
    /// Detected container/protocol format for direct HTTP/HLS/DASH streams.
    #[serde(default)]
    pub stream_format: StreamFormat,
    /// True when the playback URL or stream metadata indicates HLS (`.m3u8`).
    #[serde(default)]
    pub is_hls: bool,
    /// True when the playback URL or stream metadata indicates DASH (`.mpd`).
    #[serde(default)]
    pub is_dash: bool,
}

/// The hints of a stream, sanitised.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BehaviorHints {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub filename: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub binge_group: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub video_size: Option<u64>,
    /// Sanitized release line extracted from `stream.title` or `stream.description`
    /// when `behaviorHints.filename` is omitted by the add-on (`B-SRCH-12`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stream_title: Option<String>,
    /// Seeder count extracted from `👤 <N>` in the stream's description/title.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seeders: Option<u32>,
    /// Byte size parsed from `💾 <N.M GB/MB>` when `videoSize` is absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parsed_size: Option<u64>,
}

#[derive(Deserialize)]
struct Streams {
    #[serde(default)]
    streams: Vec<RawStream>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawStream {
    info_hash: Option<String>,
    file_idx: Option<u32>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    url: Option<String>,
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    behavior_hints: serde_json::Value,
}

/// True for a 40-character hex or 32-character base32 BitTorrent v1 hash.
pub fn valid_btih(hash: &str) -> bool {
    (hash.len() == 40 && hash.bytes().all(|byte| byte.is_ascii_hexdigit()))
        || (hash.len() == 32
            && hash
                .bytes()
                .all(|byte| matches!(byte.to_ascii_lowercase(), b'a'..=b'z' | b'2'..=b'7')))
}

/// Parses the streams of a response body.
///
/// Spec rule 38-45, KEEP. Fixes rule 40 (suspected): a base32 hash is
/// normalised to hexadecimal, so the same torrent from two add-ons is one
/// candidate and not two season packs (B-SRCH-15). Also supports Debrid-configured
/// Stremio add-ons that return HTTPS playback URLs instead of raw `infoHash` fields.
pub fn parse_streams(body: &[u8]) -> Result<Vec<StreamCandidate>, CoreError> {
    let parsed: Streams = serde_json::from_slice(body)
        .map_err(|error| CoreError::invalid(format!("Invalid stream response: {error}")))?;
    Ok(parsed
        .streams
        .into_iter()
        .filter_map(parse_one_stream)
        .collect())
}

fn parse_one_stream(stream: RawStream) -> Option<StreamCandidate> {
    let playback_url = stream.url.as_deref().and_then(validate_playback_url);
    let (url_hash, url_file_idx) = stream
        .url
        .as_deref()
        .map(extract_url_hash_and_idx)
        .unwrap_or((None, None));
    let hash = stream
        .info_hash
        .as_deref()
        .map(str::to_ascii_lowercase)
        .filter(|h| valid_btih(h))
        .or_else(|| extract_binge_group_hash(&stream.behavior_hints))
        .or(url_hash);
    let meta_blob = match (
        stream.title.as_deref().map(str::trim).filter(|s| !s.is_empty()),
        stream
            .description
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty()),
    ) {
        (Some(t), Some(d)) if t != d => format!("{t}\n{d}"),
        (Some(t), _) => t.to_owned(),
        (None, Some(d)) => d.to_owned(),
        (None, None) => String::new(),
    };
    let mut hints = sanitize_behavior_hints(&stream.behavior_hints);
    hints.stream_title = extract_clean_release_line(&meta_blob);
    if hints.filename.is_some() && hints.stream_title == hints.filename {
        hints.stream_title = None;
    }
    hints.seeders = extract_emoji_seeders(&meta_blob).or_else(|| {
        stream
            .behavior_hints
            .get("seeders")
            .and_then(|v| v.as_u64())
            .and_then(|n| u32::try_from(n).ok())
    });
    if hints.video_size.is_none() {
        hints.parsed_size = extract_emoji_size_bytes(&meta_blob);
    }
    let debrid = detect_debrid_hint(stream.name.as_deref(), &meta_blob, stream.url.as_deref());
    let proxy_headers = extract_proxy_headers(&stream.behavior_hints);
    let (stream_format, is_hls, is_dash) = detect_stream_kind(
        playback_url.as_ref().map(SensitiveUrl::expose),
        stream.name.as_deref(),
        &meta_blob,
    );
    let has_name_fallback = hints.filename.is_some()
        || hints.stream_title.is_some()
        || stream.name.as_deref().is_some_and(|n| !n.trim().is_empty());
    if hash.is_none() && !(playback_url.is_some() && (debrid.is_some() || has_name_fallback)) {
        return None;
    }
    if hints.stream_title.is_none() && hints.filename.is_none() {
        hints.stream_title = stream
            .name
            .as_deref()
            .map(|n| {
                n.lines()
                    .map(str::trim)
                    .filter(|l| !l.is_empty())
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .filter(|n| !n.is_empty());
    }
    Some(StreamCandidate {
        info_hash: hash.unwrap_or_default(),
        file_idx: stream.file_idx.or(url_file_idx),
        behavior_hints: hints,
        debrid,
        playback_url,
        proxy_headers,
        stream_format,
        is_hls,
        is_dash,
    })
}

/// Validates a direct Stremio playback URL (HTTPS only, no userinfo, no private IP literal).
fn validate_playback_url(raw: &str) -> Option<SensitiveUrl> {
    let parsed = reqwest::Url::parse(raw.trim()).ok()?;
    if parsed.scheme() != "https" {
        return None;
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return None;
    }
    let host = parsed.host_str().filter(|h| !h.is_empty())?;
    let unbracketed = host.trim_matches(['[', ']']);
    if let Ok(ip) = unbracketed.parse::<std::net::IpAddr>() {
        if is_disallowed_ip(ip) {
            return None;
        }
    }
    Some(SensitiveUrl::new(parsed.to_string()))
}

/// Extracts a 40-char hex info hash (and optional following numeric `fileIdx`)
/// from Debrid addon playback URLs such as Torrentio `/resolve/torbox/<key>/<hash>/<idx>/...`
/// or Comet `/playback/<hash>/<idx>/...`. Query parameters are never inspected.
fn extract_url_hash_and_idx(raw: &str) -> (Option<String>, Option<u32>) {
    let Ok(parsed) = reqwest::Url::parse(raw.trim()) else {
        return (None, None);
    };
    if !matches!(parsed.scheme(), "https" | "http") {
        return (None, None);
    }
    let segments: Vec<&str> = parsed
        .path_segments()
        .map(|segs| segs.collect())
        .unwrap_or_default();
    let mut found: Option<(usize, String)> = None;
    for (idx, seg) in segments.iter().enumerate() {
        if seg.len() == 40 && seg.bytes().all(|b| b.is_ascii_hexdigit()) {
            found = Some((idx, seg.to_ascii_lowercase()));
        }
    }
    let Some((pos, hash)) = found else {
        return (None, None);
    };
    let file_idx = segments
        .get(pos + 1)
        .filter(|s| !s.is_empty() && s.len() <= 6 && s.bytes().all(|b| b.is_ascii_digit()))
        .and_then(|s| s.parse::<u32>().ok());
    (Some(hash), file_idx)
}

/// Detects embedded Debrid provider + instant-cached vs uncached state from a stream's
/// `name`, `title`/`description` header, and optional addon resolve URL path.
fn detect_debrid_hint(
    name: Option<&str>,
    meta_blob: &str,
    raw_url: Option<&str>,
) -> Option<DebridStreamHint> {
    let name_str = name.unwrap_or("");
    let badge_text = if meta_blob.is_empty() {
        name_str.to_owned()
    } else {
        format!("{name_str}\n{meta_blob}")
    };
    let badge_lower = badge_text.to_ascii_lowercase();
    let name_lower = name_str.to_ascii_lowercase();

    let provider = detect_provider_slug(&badge_lower, raw_url);
    let has_uncached = badge_text.contains('⏳')
        || badge_text.contains('☁')
        || badge_text.contains('📥')
        || badge_lower.contains("uncached")
        || name_lower.contains("download")
        || has_bracketed_download(&badge_lower);
    let has_instant_word = std::iter::once(name_lower.as_str())
        .chain(
            meta_blob
                .lines()
                .map(|l| l.trim())
                .filter(|l| !l.is_empty() && !is_video_line(l)),
        )
        .any(|line| {
            line.split(|c: char| !c.is_ascii_alphanumeric())
                .any(|w| matches!(w.to_ascii_lowercase().as_str(), "instant" | "cached"))
        });
    let has_instant = !has_uncached
        && (badge_text.contains('⚡')
            || badge_text.contains('✅')
            || has_instant_provider_token(&badge_lower)
            || has_instant_word);

    match (provider, has_instant, has_uncached) {
        (Some(slug), true, false) => Some(DebridStreamHint {
            provider: slug.to_owned(),
            instant_cached: true,
        }),
        (Some(slug), _, _) => Some(DebridStreamHint {
            provider: slug.to_owned(),
            instant_cached: false,
        }),
        (None, true, false) => Some(DebridStreamHint {
            provider: "debrid".to_owned(),
            instant_cached: true,
        }),
        (None, _, true) => Some(DebridStreamHint {
            provider: "debrid".to_owned(),
            instant_cached: false,
        }),
        (None, false, false) => None,
    }
}

const PROVIDER_BADGE_NEEDLES: &[(&str, &[&str])] = &[
    (
        "torbox",
        &[
            "torbox", "[tb+", "[tb⚡", "[⚡ tb", "(tb+", "tb+", "⚡ tb", "tb ⚡", "[tb ", "[tb]",
            "(tb)", "| tb", "tb |",
        ],
    ),
    (
        "real-debrid",
        &[
            "real-debrid",
            "realdebrid",
            "real debrid",
            "[rd+",
            "[rd⚡",
            "[⚡ rd",
            "(rd+",
            "rd+",
            "⚡ rd",
            "rd ⚡",
            "[rd ",
            "[rd]",
            "(rd)",
        ],
    ),
    (
        "alldebrid",
        &[
            "alldebrid",
            "all-debrid",
            "all debrid",
            "[ad+",
            "[ad⚡",
            "[⚡ ad",
            "(ad+",
            "ad+",
            "⚡ ad",
            "ad ⚡",
            "[ad ",
            "[ad]",
        ],
    ),
    (
        "premiumize",
        &[
            "premiumize",
            "[pm+",
            "[pm⚡",
            "(pm+",
            "pm+",
            "⚡ pm",
            "pm ⚡",
            "[pm ",
            "[pm]",
        ],
    ),
    (
        "debrid-link",
        &[
            "debrid-link",
            "debridlink",
            "debrid link",
            "[dl+",
            "[dl⚡",
            "(dl+",
            "[dl download",
            "[dl]",
        ],
    ),
    (
        "easydebrid",
        &[
            "easydebrid",
            "easy-debrid",
            "[ed+",
            "[ed⚡",
            "(ed+",
            "ed+",
            "[ed ",
            "[ed]",
        ],
    ),
    (
        "offcloud",
        &["offcloud", "[oc+", "[oc⚡", "(oc+", "oc+", "[oc ", "[oc]"],
    ),
];

fn detect_provider_slug(badge_lower: &str, raw_url: Option<&str>) -> Option<&'static str> {
    for &(slug, needles) in PROVIDER_BADGE_NEEDLES {
        if needles.iter().any(|needle| badge_lower.contains(needle)) {
            return Some(slug);
        }
    }
    detect_provider_slug_from_url(raw_url)
}

fn detect_provider_slug_from_url(raw_url: Option<&str>) -> Option<&'static str> {
    let url_path = raw_url
        .and_then(|u| reqwest::Url::parse(u.trim()).ok())
        .map(|u| u.path().to_ascii_lowercase())
        .unwrap_or_default();
    if url_path.contains("/torbox/") {
        Some("torbox")
    } else if url_path.contains("/realdebrid/") || url_path.contains("/real-debrid/") {
        Some("real-debrid")
    } else if url_path.contains("/alldebrid/") {
        Some("alldebrid")
    } else if url_path.contains("/premiumize/") {
        Some("premiumize")
    } else if url_path.contains("/debridlink/") {
        Some("debrid-link")
    } else if url_path.contains("/easydebrid/") {
        Some("easydebrid")
    } else if url_path.contains("/offcloud/") {
        Some("offcloud")
    } else {
        None
    }
}

fn has_instant_provider_token(badge_lower: &str) -> bool {
    const TOKENS: &[&str] = &[
        "[tb+]",
        "[rd+]",
        "[ad+]",
        "[pm+]",
        "[dl+]",
        "[ed+]",
        "[oc+]",
        "(tb+)",
        "(rd+)",
        "(ad+)",
        "(pm+)",
        "(dl+)",
        "(ed+)",
        "(oc+)",
        "torbox+",
        "realdebrid+",
        "alldebrid+",
        "[instant]",
        "[cached]",
    ];
    if TOKENS.iter().any(|tok| badge_lower.contains(tok)) {
        return true;
    }
    badge_lower.split_whitespace().any(|word| {
        matches!(
            word.trim_matches(|c: char| matches!(c, '[' | ']' | '(' | ')' | '|' | ':')),
            "tb+" | "rd+" | "ad+" | "pm+" | "dl+" | "ed+" | "oc+"
        )
    })
}

fn has_bracketed_download(badge_lower: &str) -> bool {
    ["download]", "download )", "cloud]", "dl]"]
        .iter()
        .any(|needle| badge_lower.contains(needle))
}

/// Fallback used by Debrid-native Stremio addons (such as TorBox/DebridUI bridges)
/// that place `"torbox|<40-char-hex>"` in `behaviorHints.bingeGroup` when `infoHash`
/// is omitted on instant-cached streams.
fn extract_binge_group_hash(raw_hints: &serde_json::Value) -> Option<String> {
    let group = raw_hints.get("bingeGroup").and_then(|v| v.as_str())?;
    let safe_group = safe_hint(group)?;
    safe_group
        .split(['|', ':', '-'])
        .map(|part| part.trim().to_ascii_lowercase())
        .find(|part| part.len() == 40 && part.bytes().all(|b| b.is_ascii_hexdigit()))
}

fn extract_clean_release_line(text: &str) -> Option<String> {
    let mut candidates = Vec::new();
    for line in text.lines() {
        let trimmed = line
            .trim()
            .trim_start_matches([
                '📄', '📁', '🎬', '🎞', '📺', '🎥', '⚡', '⏳', '✅', '☁', '📥', '\u{fe0f}', ' ',
            ])
            .trim();
        if trimmed.is_empty()
            || trimmed.starts_with([
                '👤', '👥', '🌱', '💾', '📦', '💿', '⚙', '🔗', '📡', '🔎', '🏷', '🔊', '💬', '🌐',
            ])
        {
            continue;
        }
        let head = trimmed
            .split(['👤', '👥', '🌱', '💾', '📦', '💿', '⚙', '🔗', '📡', '🔎'])
            .next()
            .unwrap_or(trimmed)
            .trim();
        if let Some(clean) = safe_hint(head).filter(|s| !s.is_empty()) {
            candidates.push(clean);
        }
    }
    if candidates.is_empty() {
        return None;
    }
    // Prefer an explicit video filename line when multi-line title has folder + episode file.
    if let Some(video_line) = candidates.iter().find(|line| is_video_line(line)) {
        if video_line.len() >= 18 || candidates.len() == 1 {
            return Some(video_line.clone());
        }
        let combined = format!("{} {}", candidates[0], video_line);
        if let Some(safe) = safe_hint(&combined) {
            return Some(safe);
        }
    }
    candidates.into_iter().next()
}

fn is_video_line(line: &str) -> bool {
    let lower = line.to_ascii_lowercase();
    [
        ".mkv", ".mp4", ".avi", ".mov", ".m4v", ".ts", ".wmv", ".webm",
    ]
    .iter()
    .any(|ext| lower.ends_with(ext))
}

fn extract_emoji_seeders(text: &str) -> Option<u32> {
    let (_, after) = ['👤', '👥', '🌱']
        .into_iter()
        .find_map(|icon| text.split_once(icon))?;
    let digits: String = after
        .trim_start()
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    digits.parse::<u32>().ok()
}

fn extract_emoji_size_bytes(text: &str) -> Option<u64> {
    const MAX_VIDEO_SIZE: u64 = 1 << 50;
    let (_, after) = ['💾', '📦', '💿']
        .into_iter()
        .find_map(|icon| text.split_once(icon))?;
    let trimmed = after.trim_start();
    let num_str: String = trimmed
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    if num_str.is_empty() {
        return None;
    }
    let value = num_str.parse::<f64>().ok()?;
    if !value.is_finite() || value <= 0.0 {
        return None;
    }
    let unit: String = trimmed[num_str.len()..]
        .trim_start()
        .chars()
        .take_while(char::is_ascii_alphabetic)
        .collect::<String>()
        .to_ascii_uppercase();
    let mult: f64 = match unit.as_str() {
        "TB" | "TIB" => (1_u64 << 40) as f64,
        "GB" | "GIB" => (1_u64 << 30) as f64,
        "MB" | "MIB" => (1_u64 << 20) as f64,
        "KB" | "KIB" => (1_u64 << 10) as f64,
        _ => return None,
    };
    let bytes = (value * mult).round() as u64;
    (bytes > 0 && bytes <= MAX_VIDEO_SIZE).then_some(bytes)
}

/// Keeps only the hints that are safe to show and to store.
fn sanitize_behavior_hints(raw: &serde_json::Value) -> BehaviorHints {
    const MAX_VIDEO_SIZE: u64 = 1 << 50;
    BehaviorHints {
        filename: raw
            .get("filename")
            .and_then(|value| value.as_str())
            .and_then(safe_hint),
        binge_group: raw
            .get("bingeGroup")
            .and_then(|value| value.as_str())
            .and_then(safe_hint),
        video_size: raw
            .get("videoSize")
            .and_then(|value| value.as_u64())
            .filter(|size| *size <= MAX_VIDEO_SIZE),
        stream_title: None,
        seeders: None,
        parsed_size: None,
    }
}

/// Accepts a hint only when it is short, printable and holds nothing that
/// looks like a link or a credential.
fn safe_hint(value: &str) -> Option<String> {
    let lower = value.to_ascii_lowercase();
    let forbidden = [
        "://",
        "magnet:",
        "token=",
        "key=",
        "password=",
        "credential",
    ];
    (value.len() <= 256
        && !value.chars().any(char::is_control)
        && !forbidden.iter().any(|needle| lower.contains(needle)))
    .then(|| value.to_owned())
}

fn extract_proxy_headers(behavior_hints: &serde_json::Value) -> Vec<StreamHeader> {
    const MAX_HEADERS: usize = 8;
    const MAX_VALUE_BYTES: usize = 2048;
    let Some(obj) = behavior_hints
        .get("proxyHeaders")
        .and_then(|v| v.get("request"))
        .and_then(|v| v.as_object())
    else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (k, v) in obj {
        if out.len() >= MAX_HEADERS {
            break;
        }
        let lower = k.trim().to_ascii_lowercase();
        if !matches!(
            lower.as_str(),
            "referer" | "origin" | "user-agent" | "cookie" | "accept"
        ) {
            continue;
        }
        let Some(val) = v
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty() && s.len() <= MAX_VALUE_BYTES)
        else {
            continue;
        };
        if val.contains('\r') || val.contains('\n') {
            continue;
        }
        out.push(StreamHeader {
            name: k.trim().to_owned(),
            value: val.to_owned(),
        });
    }
    out
}

fn detect_stream_kind(
    url: Option<&str>,
    name: Option<&str>,
    meta_blob: &str,
) -> (StreamFormat, bool, bool) {
    let url_low = url.unwrap_or("").to_ascii_lowercase();
    let meta_low = format!("{} {meta_blob}", name.unwrap_or("")).to_ascii_lowercase();
    let is_hls = url_low.contains(".m3u8")
        || meta_low
            .split(|c: char| !c.is_ascii_alphanumeric())
            .any(|t| matches!(t, "hls" | "m3u8"));
    let is_dash = !is_hls
        && (url_low.contains(".mpd")
            || meta_low
                .split(|c: char| !c.is_ascii_alphanumeric())
                .any(|t| matches!(t, "dash" | "mpd")));
    let format = if is_hls {
        StreamFormat::Hls
    } else if is_dash {
        StreamFormat::Dash
    } else if url_low.contains(".mkv") {
        StreamFormat::Mkv
    } else if url_low.contains(".mp4") || url_low.contains(".m4v") {
        StreamFormat::Mp4
    } else {
        StreamFormat::Unknown
    };
    (format, is_hls, is_dash)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_hash_streams_survive() {
        let streams = parse_streams(
            br#"{"streams":[
                {"infoHash":"0123456789abcdef0123456789abcdef01234567","fileIdx":2,
                 "sources":["tracker:x"],"behaviorHints":{"filename":"x.mkv","bingeGroup":"g"}},
                {"url":"https://secret.example/x"}
            ]}"#,
        )
        .unwrap();
        assert_eq!(streams.len(), 1);
        assert_eq!(streams[0].file_idx, Some(2));
        assert_eq!(streams[0].behavior_hints.binge_group.as_deref(), Some("g"));
    }

    #[test]
    fn a_missing_streams_field_means_no_streams() {
        assert!(parse_streams(b"{}").unwrap().is_empty());
    }

    #[test]
    fn invalid_json_is_an_error() {
        assert!(parse_streams(b"{").is_err());
    }

    #[test]
    fn hashes_are_lowercased() {
        let streams = parse_streams(
            br#"{"streams":[{"infoHash":"0123456789ABCDEF0123456789ABCDEF01234567"}]}"#,
        )
        .unwrap();
        assert_eq!(
            streams[0].info_hash,
            "0123456789abcdef0123456789abcdef01234567"
        );
    }

    #[test]
    fn hints_are_bounded_and_sanitised() {
        let body = format!(
            r#"{{"streams":[{{"infoHash":"{}","behaviorHints":{{"filename":"x.mkv","bingeGroup":"g","videoSize":{},"sentinel":"SECRET"}}}}]}}"#,
            "a".repeat(40),
            (1_u64 << 50) + 1
        );
        let hints = parse_streams(body.as_bytes())
            .unwrap()
            .remove(0)
            .behavior_hints;
        assert_eq!(hints.video_size, None);
        let wire = serde_json::to_string(&hints).unwrap();
        assert!(wire.contains("bingeGroup"));
        assert!(!wire.contains("sentinel"));
        assert!(!wire.contains("SECRET"));
    }

    #[test]
    fn links_and_tokens_never_survive() {
        let body = br#"{"streams":[{"infoHash":"0123456789abcdef0123456789abcdef01234567",
            "title":"https://signed.example/secret?token=TITLE_SECRET",
            "behaviorHints":{"filename":"https://signed/x?token=HINT","bingeGroup":"magnet:BINGE",
            "configUrl":"https://CONFIG","ciphertext":"CIPHER"},"url":"https://TOP"}]}"#;
        let wire = serde_json::to_string(&parse_streams(body).unwrap()).unwrap();
        for sentinel in [
            "HINT",
            "BINGE",
            "CONFIG",
            "CIPHER",
            "TOP",
            "TITLE_SECRET",
            "magnet:",
            "https://",
        ] {
            assert!(!wire.contains(sentinel), "leaked {sentinel}: {wire}");
        }
    }

    #[test]
    fn base32_hashes_are_kept() {
        let streams =
            parse_streams(br#"{"streams":[{"infoHash":"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567"}]}"#)
                .unwrap();
        assert_eq!(streams.len(), 1);
        assert_eq!(streams[0].info_hash, "abcdefghijklmnopqrstuvwxyz234567");
    }

    #[test]
    fn extracts_torrentio_title_seeders_size_and_binge_group_hash_fallback() {
        let streams = parse_streams(
            r#"{"streams":[{
                "name":"[TB+] Torrentio 4k",
                "title":"Inception.2010.2160p.UHD.BluRay.x265-IAMABLE.mkv\n👤 142 💾 14.5 GB ⚙️ 1337x",
                "behaviorHints":{"bingeGroup":"torbox|0123456789ABCDEF0123456789ABCDEF01234567"}
            }]}"#
            .as_bytes(),
        )
        .unwrap();
        assert_eq!(streams.len(), 1);
        assert_eq!(
            streams[0].info_hash,
            "0123456789abcdef0123456789abcdef01234567"
        );
        assert_eq!(
            streams[0].behavior_hints.stream_title.as_deref(),
            Some("Inception.2010.2160p.UHD.BluRay.x265-IAMABLE.mkv")
        );
        assert_eq!(streams[0].behavior_hints.seeders, Some(142));
        assert!(streams[0].behavior_hints.parsed_size.unwrap() > 15_000_000_000);
    }

    #[test]
    fn parses_torrentio_debrid_url_with_embedded_hash_and_instant_badge() {
        let hash = "12096ff67735584980c2d6e44c545b20d62dd10b";
        let body = format!(
            r#"{{"streams":[{{
                "name":"[TB+] Torrentio\n1080p",
                "title":"The.Penguins.of.Madagascar.S01.1080p.WEB-DL-CtrlHD\nThe Penguins of Madagascar S01E01 - Gone in a Flash.mkv\n👤 12 💾 420 MB ⚙️ 1337x",
                "url":"https://torrentio.strem.fun/resolve/torbox/secret-key-123/{hash}/0/ep1.mkv",
                "behaviorHints":{{"filename":"The Penguins of Madagascar S01E01 - Gone in a Flash.mkv"}}
            }}]}}"#
        );
        let streams = parse_streams(body.as_bytes()).unwrap();
        assert_eq!(streams.len(), 1);
        assert_eq!(streams[0].info_hash, hash);
        assert_eq!(streams[0].file_idx, Some(0));
        assert_eq!(
            streams[0].debrid,
            Some(DebridStreamHint {
                provider: "torbox".into(),
                instant_cached: true,
            })
        );
        assert!(streams[0].playback_url.is_some());
        // Serializing the parsed stream must never leak the secret playback URL.
        let wire = serde_json::to_string(&streams).unwrap();
        assert!(!wire.contains("secret-key-123"));
        assert!(!wire.contains("torrentio.strem.fun"));
    }

    #[test]
    fn parses_comet_opaque_debrid_url_and_marks_uncached_separately() {
        let body = r#"{"streams":[
            {
                "name":"[TB⚡]\nComet\n1080p",
                "description":"📄 Penguins.S01E01.1080p.WEB-DL.mkv\n💾 450 MB ⚙️ MediaFusion",
                "url":"https://comet.elfhosted.com/eyJ0b2tlbiI6InNlY3JldCJ9/playback/opaque-token",
                "behaviorHints":{"filename":"Penguins.S01E01.1080p.WEB-DL.mkv","videoSize":471859200}
            },
            {
                "name":"[TB download] Torrentio\n1080p",
                "title":"Penguins.S01E01.1080p.mkv\n👤 3 💾 410 MB",
                "url":"https://torrentio.strem.fun/resolve/torbox/key/abcdef0123456789abcdef0123456789abcdef01/0/ep1.mkv"
            }
        ]}"#;
        let streams = parse_streams(body.as_bytes()).unwrap();
        assert_eq!(streams.len(), 2);
        assert_eq!(streams[0].info_hash, "");
        assert_eq!(
            streams[0].debrid,
            Some(DebridStreamHint {
                provider: "torbox".into(),
                instant_cached: true,
            })
        );
        assert!(streams[0].playback_url.is_some());

        assert_eq!(
            streams[1].info_hash,
            "abcdef0123456789abcdef0123456789abcdef01"
        );
        assert_eq!(
            streams[1].debrid,
            Some(DebridStreamHint {
                provider: "torbox".into(),
                instant_cached: false,
            })
        );
    }

    #[test]
    fn valid_btih_accepts_both_forms() {
        assert!(valid_btih(&"a".repeat(40)));
        assert!(valid_btih(&"a".repeat(32)));
        assert!(!valid_btih(&"a".repeat(39)));
        assert!(!valid_btih(&"0".repeat(32)));
        assert!(!valid_btih(&"1".repeat(32)));
        assert!(!valid_btih(&"8".repeat(32)));
    }

    #[test]
    fn detects_multiline_aiostreams_debrid_badge_and_combines_title_description() {
        let body = r#"{"streams":[{
            "name":"1080p WEB-DL",
            "title":"[Erai-raws] Koneko no Chii - Ponponraa Natsuyasumi - 01 [1080p].mkv",
            "description":"💾 466 MiB\n⚡ TorBox Cached | NyaaSi",
            "url":"https://aiostreams.elfhosted.com/playback/opaque-token",
            "behaviorHints":{"seeders":7}
        }]}"#;
        let streams = parse_streams(body.as_bytes()).unwrap();
        assert_eq!(streams.len(), 1);
        assert_eq!(
            streams[0].behavior_hints.stream_title.as_deref(),
            Some("[Erai-raws] Koneko no Chii - Ponponraa Natsuyasumi - 01 [1080p].mkv")
        );
        assert_eq!(streams[0].behavior_hints.seeders, Some(7));
        assert_eq!(
            streams[0].debrid,
            Some(DebridStreamHint {
                provider: "torbox".into(),
                instant_cached: true,
            })
        );
        assert!(streams[0].playback_url.is_some());
    }

    #[test]
    fn parses_non_debrid_hls_stream_and_redacts_proxy_headers() {
        let body = r#"{"streams":[{
            "name":"MovieBox Fast • 1080p",
            "title":"HLS • 400ms",
            "url":"https://cdn.example.net/master.m3u8",
            "behaviorHints":{
                "proxyHeaders":{
                    "request":{
                        "Referer":"https://vidrock.net/",
                        "Cookie":"session=super-secret",
                        "X-Ignored":"should-drop"
                    }
                }
            }
        }]}"#;
        let streams = parse_streams(body.as_bytes()).unwrap();
        assert_eq!(streams.len(), 1);
        assert!(streams[0].is_hls);
        assert!(!streams[0].is_dash);
        assert_eq!(streams[0].stream_format, StreamFormat::Hls);
        assert_eq!(streams[0].proxy_headers.len(), 2);
        let wire = serde_json::to_string(&streams).unwrap();
        assert!(!wire.contains("super-secret"));
        assert!(!wire.contains("cdn.example.net"));
    }
}
