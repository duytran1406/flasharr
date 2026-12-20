//! Parsing the streams an add-on returns.

use flasharr_core::domain::CoreError;
use serde::{Deserialize, Serialize};

/// One stream from an add-on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StreamCandidate {
    /// The info hash, lowercased.
    pub info_hash: String,
    /// The file index inside the torrent.
    pub file_idx: Option<u32>,
    /// The sanitised hints of the stream.
    #[serde(default)]
    pub behavior_hints: BehaviorHints,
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
/// candidate and not two season packs (B-SRCH-15).
pub fn parse_streams(body: &[u8]) -> Result<Vec<StreamCandidate>, CoreError> {
    let parsed: Streams = serde_json::from_slice(body)
        .map_err(|error| CoreError::invalid(format!("Invalid stream response: {error}")))?;
    Ok(parsed
        .streams
        .into_iter()
        .filter_map(|stream| {
            let hash = stream
                .info_hash
                .as_deref()
                .map(str::to_ascii_lowercase)
                .filter(|h| valid_btih(h))
                .or_else(|| extract_binge_group_hash(&stream.behavior_hints))?;
            let meta_blob = stream
                .title
                .as_deref()
                .or(stream.description.as_deref())
                .unwrap_or("");
            let mut hints = sanitize_behavior_hints(&stream.behavior_hints);
            if hints.filename.is_none() {
                hints.stream_title = extract_clean_release_line(meta_blob);
            }
            hints.seeders = extract_emoji_seeders(meta_blob);
            if hints.video_size.is_none() {
                hints.parsed_size = extract_emoji_size_bytes(meta_blob);
            }
            Some(StreamCandidate {
                info_hash: hash,
                file_idx: stream.file_idx,
                behavior_hints: hints,
            })
        })
        .collect())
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
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty()
            || trimmed.starts_with('👤')
            || trimmed.starts_with('💾')
            || trimmed.starts_with('⚙')
        {
            continue;
        }
        // Strip trailing inline emoji telemetry if packed onto line 1.
        let head = trimmed
            .split(['👤', '💾', '⚙'])
            .next()
            .unwrap_or(trimmed)
            .trim();
        if let Some(clean) = safe_hint(head).filter(|s| !s.is_empty()) {
            return Some(clean);
        }
    }
    None
}

fn extract_emoji_seeders(text: &str) -> Option<u32> {
    let (_, after) = text.split_once('👤')?;
    let digits: String = after
        .trim_start()
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    digits.parse::<u32>().ok()
}

fn extract_emoji_size_bytes(text: &str) -> Option<u64> {
    const MAX_VIDEO_SIZE: u64 = 1 << 50;
    let (_, after) = text.split_once('💾')?;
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
    fn valid_btih_accepts_both_forms() {
        assert!(valid_btih(&"a".repeat(40)));
        assert!(valid_btih(&"a".repeat(32)));
        assert!(!valid_btih(&"a".repeat(39)));
        assert!(!valid_btih(&"0".repeat(32)));
        assert!(!valid_btih(&"1".repeat(32)));
        assert!(!valid_btih(&"8".repeat(32)));
    }
}
