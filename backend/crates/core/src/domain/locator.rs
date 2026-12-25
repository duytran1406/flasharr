//! Where a release can be fetched from.

use std::fmt;

use serde::{Deserialize, Serialize};
use sha1::{Digest, Sha1};

use super::{error::CoreError, ids::ProviderId, info_hash::InfoHash};

/// Maximum decoded size of an uploaded `.torrent` file (4 MiB).
pub const MAX_TORRENT_BYTES: usize = 4 * 1024 * 1024;
/// Maximum character length kept for extracted `.torrent` display names.
const MAX_META_NAME_CHARS: usize = 200;
/// Maximum bencode nesting depth accepted when walking a `.torrent` file.
const MAX_BENCODE_DEPTH: usize = 128;

/// A URL that may carry a credential (an indexer key, a share token).
///
/// `Debug` and `Display` show only the scheme and host, so it is safe in logs and
/// error messages. Adapters call [`SensitiveUrl::expose`] to use the full value.
#[derive(Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct SensitiveUrl(String);

impl SensitiveUrl {
    /// Wraps a URL.
    pub fn new(url: impl Into<String>) -> Self {
        Self(url.into())
    }

    /// The full URL, credentials included. Do not log it.
    pub fn expose(&self) -> &str {
        &self.0
    }

    /// Scheme and host only, for logs and messages.
    pub fn redacted(&self) -> String {
        let Some((scheme, rest)) = self.0.split_once("://") else {
            return "<url>".to_owned();
        };
        // Only a real scheme counts. A magnet has no "://" of its own, but its
        // tracker parameters can, and must not be mistaken for one.
        let valid_scheme = scheme
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic())
            && scheme
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'));
        if !valid_scheme {
            return "<url>".to_owned();
        }
        let host_part = rest.split(['/', '?', '#']).next().unwrap_or("");
        let host = host_part.rsplit('@').next().unwrap_or("");
        format!("{scheme}://{host}/…")
    }
}

impl fmt::Debug for SensitiveUrl {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "SensitiveUrl({})", self.redacted())
    }
}

impl fmt::Display for SensitiveUrl {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.redacted())
    }
}

/// How a torrent is obtained.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TorrentSource {
    /// A magnet URI.
    Magnet { uri: SensitiveUrl },
    /// A URL that serves a .torrent file or redirects to a magnet (for example an indexer link).
    TorrentUrl { url: SensitiveUrl },
    /// An uploaded `.torrent` file encoded as base64.
    TorrentBytes {
        bytes_base64: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        filename: Option<String>,
    },
}

impl fmt::Debug for TorrentSource {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Magnet { uri } => f.debug_struct("Magnet").field("uri", uri).finish(),
            Self::TorrentUrl { url } => f.debug_struct("TorrentUrl").field("url", url).finish(),
            Self::TorrentBytes {
                bytes_base64,
                filename,
            } => f
                .debug_struct("TorrentBytes")
                .field("base64_len", &bytes_base64.len())
                .field("filename", filename)
                .finish(),
        }
    }
}

/// Where a candidate is fetched from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Locator {
    /// One file on a file host.
    HostedFile { url: SensitiveUrl },
    /// A folder on a file host; the user picks files from it.
    HostedFolder { url: SensitiveUrl },
    /// A torrent. The hash is known up front for magnets, uploaded `.torrent` files and most indexer results.
    Torrent {
        info_hash: Option<InfoHash>,
        source: TorrentSource,
    },
    /// An item that already exists on a debrid service.
    DebridItem {
        provider: ProviderId,
        remote_id: String,
    },
}

impl Locator {
    /// The info hash, when this is a torrent whose hash is known.
    pub fn info_hash(&self) -> Option<&InfoHash> {
        match self {
            Self::Torrent { info_hash, .. } => info_hash.as_ref(),
            _ => None,
        }
    }

    /// The key used to recognise a second request for the same thing.
    ///
    /// A torrent with a known hash is keyed by the hash, whichever source offered
    /// it. Anything else is keyed by a SHA-1 of its location, so a stored key never
    /// contains a provider credential carried in a URL.
    pub fn dedupe_key(&self) -> String {
        let (kind, location) = match self {
            Self::Torrent {
                info_hash: Some(hash),
                ..
            } => return format!("btih:{hash}"),
            Self::HostedFile { url } => ("file", url.expose()),
            Self::HostedFolder { url } => ("folder", url.expose()),
            Self::Torrent {
                info_hash: None,
                source: TorrentSource::Magnet { uri },
            } => ("magnet", uri.expose()),
            Self::Torrent {
                info_hash: None,
                source: TorrentSource::TorrentUrl { url },
            } => ("torrent", url.expose()),
            Self::Torrent {
                info_hash: None,
                source: TorrentSource::TorrentBytes { bytes_base64, .. },
            } => ("torrent_bytes", bytes_base64.as_str()),
            Self::DebridItem {
                provider,
                remote_id,
            } => {
                return format!("debrid:{provider}:{remote_id}");
            }
        };
        let digest = Sha1::digest(location.trim().as_bytes());
        let hex: String = digest.iter().map(|byte| format!("{byte:02x}")).collect();
        format!("{kind}:{hex}")
    }
}

/// Metadata extracted directly from a bencoded `.torrent` file's `info` dictionary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedTorrentMeta {
    pub info_hash: InfoHash,
    pub name: Option<String>,
}

/// Decodes a base64 payload (standard or URL-safe, with optional `data:*;base64,` prefix)
/// while enforcing an exact `max_bytes` upper bound on the decoded output.
pub fn decode_base64_bounded(encoded: &str, max_bytes: usize) -> Result<Vec<u8>, CoreError> {
    let raw = strip_data_url_prefix(encoded.trim());
    let max_b64_chars = max_bytes
        .saturating_div(3)
        .saturating_add(2)
        .saturating_mul(4);
    let mut clean: Vec<u8> = Vec::new();
    for byte in raw.bytes().filter(|b| !b.is_ascii_whitespace()) {
        if clean.len() > max_b64_chars {
            return Err(CoreError::invalid(
                "The .torrent file exceeds the 4 MiB size limit.",
            ));
        }
        clean.push(byte);
    }
    if clean.is_empty() {
        return Err(CoreError::invalid("Upload a valid .torrent file."));
    }
    let decoded = decode_base64_clean(&clean)?;
    if decoded.len() > max_bytes {
        return Err(CoreError::invalid(
            "The .torrent file exceeds the 4 MiB size limit.",
        ));
    }
    Ok(decoded)
}

/// Extracts the SHA-1 `InfoHash` and optional `info.name` from raw `.torrent` bytes.
pub fn parse_torrent_metadata(bytes: &[u8]) -> Result<ParsedTorrentMeta, CoreError> {
    let (info_start, info_end) = find_bencode_info_slice(bytes)
        .ok_or_else(|| CoreError::invalid("The uploaded file is not a valid .torrent file."))?;
    let info_slice = bytes
        .get(info_start..info_end)
        .ok_or_else(|| CoreError::invalid("The uploaded file is not a valid .torrent file."))?;
    let digest = Sha1::digest(info_slice);
    let hex: String = digest.iter().map(|byte| format!("{byte:02x}")).collect();
    let info_hash = InfoHash::parse(&hex)?;
    let name = extract_bencode_info_name(info_slice);
    Ok(ParsedTorrentMeta { info_hash, name })
}

/// Encodes raw bytes using standard base64 with `=` padding.
pub fn encode_base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] =
        b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0];
        let b1 = chunk.get(1).copied().unwrap_or(0);
        let b2 = chunk.get(2).copied().unwrap_or(0);
        out.push(char::from(ALPHABET[usize::from(b0 >> 2)]));
        out.push(char::from(
            ALPHABET[usize::from(((b0 & 0x03) << 4) | (b1 >> 4))],
        ));
        if chunk.len() > 1 {
            out.push(char::from(
                ALPHABET[usize::from(((b1 & 0x0f) << 2) | (b2 >> 6))],
            ));
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(char::from(ALPHABET[usize::from(b2 & 0x3f)]));
        } else {
            out.push('=');
        }
    }
    out
}

/// Validates and parses raw `.torrent` bytes into a `Locator::Torrent`
/// carrying `TorrentSource::TorrentBytes` and the extracted `info_hash`, plus
/// an optional default display title.
pub fn locator_from_torrent_bytes(
    bytes: &[u8],
    filename: Option<&str>,
) -> Result<(Locator, Option<String>), CoreError> {
    if bytes.is_empty() {
        return Err(CoreError::invalid("The .torrent payload is empty."));
    }
    if bytes.len() > MAX_TORRENT_BYTES {
        return Err(CoreError::invalid(format!(
            "The .torrent file exceeds the {MAX_TORRENT_BYTES}-byte limit."
        )));
    }
    let meta = parse_torrent_metadata(bytes)?;
    let clean_filename = filename.and_then(sanitize_filename);
    let fallback_title = meta.name.or_else(|| {
        clean_filename
            .as_deref()
            .map(strip_torrent_suffix)
            .filter(|stem| !stem.is_empty())
            .map(str::to_owned)
    });
    let locator = Locator::Torrent {
        info_hash: Some(meta.info_hash),
        source: TorrentSource::TorrentBytes {
            bytes_base64: encode_base64(bytes),
            filename: clean_filename,
        },
    };
    Ok((locator, fallback_title))
}

/// Validates and parses an uploaded base64 `.torrent` file into a `Locator::Torrent`
/// (with `info_hash: Some(...)` for `btih` deduplication and cached debrid lookup)
/// plus an optional default display title.
pub fn locator_from_torrent_base64(
    bytes_base64: &str,
    filename: Option<&str>,
) -> Result<(Locator, Option<String>), CoreError> {
    let bytes = decode_base64_bounded(bytes_base64, MAX_TORRENT_BYTES)?;
    let meta = parse_torrent_metadata(&bytes)?;
    let canonical_b64: String = strip_data_url_prefix(bytes_base64.trim())
        .chars()
        .filter(|ch| !ch.is_ascii_whitespace())
        .collect();
    let clean_filename = filename.and_then(sanitize_filename);
    let fallback_title = meta.name.or_else(|| {
        clean_filename
            .as_deref()
            .map(strip_torrent_suffix)
            .filter(|stem| !stem.is_empty())
            .map(str::to_owned)
    });
    let locator = Locator::Torrent {
        info_hash: Some(meta.info_hash),
        source: TorrentSource::TorrentBytes {
            bytes_base64: canonical_b64,
            filename: clean_filename,
        },
    };
    Ok((locator, fallback_title))
}

fn strip_data_url_prefix(input: &str) -> &str {
    if input.len() >= 5 && input[..5].eq_ignore_ascii_case("data:") {
        if let Some((header, payload)) = input.split_once(',') {
            if header.to_ascii_lowercase().contains(";base64") {
                return payload;
            }
        }
    }
    input
}

fn b64_sextet(byte: u8) -> Option<u8> {
    match byte {
        b'A'..=b'Z' => Some(byte - b'A'),
        b'a'..=b'z' => Some(byte - b'a' + 26),
        b'0'..=b'9' => Some(byte - b'0' + 52),
        b'+' | b'-' => Some(62),
        b'/' | b'_' => Some(63),
        _ => None,
    }
}

fn decode_base64_clean(clean: &[u8]) -> Result<Vec<u8>, CoreError> {
    let err = || CoreError::invalid("The .torrent payload is not valid base64.");
    let pad_count = clean.iter().rev().take_while(|&&b| b == b'=').count();
    if pad_count > 2 || (pad_count > 0 && !clean.len().is_multiple_of(4)) {
        return Err(err());
    }
    let data = &clean[..clean.len() - pad_count];
    if data.is_empty() || data.len() % 4 == 1 {
        return Err(err());
    }
    let mut out = Vec::with_capacity((data.len() * 3) / 4);
    for chunk in data.chunks(4) {
        let s0 = b64_sextet(*chunk.first().ok_or_else(err)?).ok_or_else(err)?;
        let s1 = b64_sextet(*chunk.get(1).ok_or_else(err)?).ok_or_else(err)?;
        out.push((s0 << 2) | (s1 >> 4));
        if let Some(&c2) = chunk.get(2) {
            let s2 = b64_sextet(c2).ok_or_else(err)?;
            out.push((s1 << 4) | (s2 >> 2));
            if let Some(&c3) = chunk.get(3) {
                let s3 = b64_sextet(c3).ok_or_else(err)?;
                out.push((s2 << 6) | s3);
            }
        }
    }
    Ok(out)
}

fn find_bencode_info_slice(bytes: &[u8]) -> Option<(usize, usize)> {
    if *bytes.first()? != b'd' {
        return None;
    }
    let mut pos = 1;
    while *bytes.get(pos)? != b'e' {
        let (key_start, key_end, val_start) = bencode_string(bytes, pos)?;
        let val_end = bencode_end(bytes, val_start, 0)?;
        if bytes.get(key_start..key_end)? == b"info" {
            if bytes.get(val_start) != Some(&b'd') {
                return None;
            }
            return Some((val_start, val_end));
        }
        pos = val_end;
    }
    None
}

fn extract_bencode_info_name(info_dict: &[u8]) -> Option<String> {
    if *info_dict.first()? != b'd' {
        return None;
    }
    let mut pos = 1;
    let mut plain_name: Option<String> = None;
    let mut utf8_name: Option<String> = None;
    while let Some(&marker) = info_dict.get(pos) {
        if marker == b'e' {
            break;
        }
        let (key_start, key_end, val_start) = bencode_string(info_dict, pos)?;
        let key = info_dict.get(key_start..key_end)?;
        if key == b"name.utf-8" || key == b"name" {
            if let Some((s_start, s_end, next_pos)) = bencode_string(info_dict, val_start) {
                if let Some(raw) = info_dict.get(s_start..s_end) {
                    let cleaned = sanitize_display_text(&String::from_utf8_lossy(raw));
                    if !cleaned.is_empty() {
                        if key == b"name.utf-8" {
                            utf8_name = Some(cleaned);
                        } else {
                            plain_name = Some(cleaned);
                        }
                    }
                }
                pos = next_pos;
                continue;
            }
        }
        pos = bencode_end(info_dict, val_start, 0)?;
    }
    utf8_name.or(plain_name)
}

fn bencode_end(bytes: &[u8], start: usize, depth: usize) -> Option<usize> {
    if depth > MAX_BENCODE_DEPTH {
        return None;
    }
    match *bytes.get(start)? {
        b'0'..=b'9' => bencode_string(bytes, start).map(|(_, _, next)| next),
        b'i' => {
            let mut pos = start + 1;
            if *bytes.get(pos)? == b'-' {
                pos += 1;
            }
            let digits = pos;
            while bytes.get(pos).is_some_and(u8::is_ascii_digit) {
                pos += 1;
            }
            (pos > digits && *bytes.get(pos)? == b'e').then_some(pos + 1)
        }
        b'l' | b'd' => {
            let mut pos = start + 1;
            while *bytes.get(pos)? != b'e' {
                pos = bencode_end(bytes, pos, depth + 1)?;
            }
            Some(pos + 1)
        }
        _ => None,
    }
}

fn bencode_string(bytes: &[u8], start: usize) -> Option<(usize, usize, usize)> {
    let mut pos = start;
    if !bytes.get(pos)?.is_ascii_digit() {
        return None;
    }
    let mut len = 0usize;
    while let Some(digit) = bytes.get(pos).filter(|b| b.is_ascii_digit()) {
        len = len
            .checked_mul(10)?
            .checked_add(usize::from(digit - b'0'))?;
        pos += 1;
    }
    if *bytes.get(pos)? != b':' {
        return None;
    }
    let payload_start = pos + 1;
    let payload_end = payload_start.checked_add(len)?;
    (payload_end <= bytes.len()).then_some((payload_start, payload_end, payload_end))
}

fn sanitize_display_text(raw: &str) -> String {
    raw.chars()
        .filter(|ch| !ch.is_control())
        .collect::<String>()
        .trim()
        .chars()
        .take(MAX_META_NAME_CHARS)
        .collect()
}

fn sanitize_filename(raw: &str) -> Option<String> {
    let base = raw.trim().rsplit(['/', '\\']).next().unwrap_or(raw);
    let cleaned = sanitize_display_text(base);
    (!cleaned.is_empty()).then_some(cleaned)
}

pub(crate) fn strip_torrent_suffix(name: &str) -> &str {
    let bytes = name.as_bytes();
    if bytes.len() > b".torrent".len() && bytes[bytes.len() - 8..].eq_ignore_ascii_case(b".torrent")
    {
        name[..name.len() - 8].trim()
    } else {
        name.trim()
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use super::*;

    #[test]
    fn debug_and_display_hide_path_query_userinfo_and_torrent_bytes() {
        let url = SensitiveUrl::new("https://user:pw@indexer.example/api/dl?apikey=SECRET123&id=7");
        let shown = format!("{url:?} {url}");
        assert!(!shown.contains("SECRET123"), "{shown}");
        assert!(!shown.contains("pw"), "{shown}");
        assert!(shown.contains("https://indexer.example/"), "{shown}");
        assert_eq!(
            url.expose(),
            "https://user:pw@indexer.example/api/dl?apikey=SECRET123&id=7"
        );

        let src = TorrentSource::TorrentBytes {
            bytes_base64: encode_base64(b"passkey=SUPER_SECRET_TRACKER_KEY"),
            filename: Some("release.torrent".to_owned()),
        };
        let debug_src = format!("{src:?}");
        assert!(!debug_src.contains("cGFzc2tleT1"), "{debug_src}");
        assert!(debug_src.contains("release.torrent"), "{debug_src}");
    }

    #[test]
    fn a_magnet_is_redacted_entirely() {
        let url = SensitiveUrl::new("magnet:?xt=urn:btih:abc&tr=http://tracker/announce?passkey=K");
        assert_eq!(url.redacted(), "<url>");
    }

    #[test]
    fn dedupe_keys_hide_urls_and_prefer_the_hash() {
        let secret_url = "https://indexer.example/dl?apikey=SECRET123&id=7";
        let by_url = Locator::Torrent {
            info_hash: None,
            source: TorrentSource::TorrentUrl {
                url: SensitiveUrl::new(secret_url),
            },
        };
        let key = by_url.dedupe_key();
        assert!(
            key.starts_with("torrent:") && !key.contains("SECRET123"),
            "{key}"
        );
        assert_eq!(key.len(), "torrent:".len() + 40);
        let hash = InfoHash::parse("6162636465666768696a6b6c6d6e6f7071727374").unwrap();
        let magnet = Locator::Torrent {
            info_hash: Some(hash.clone()),
            source: TorrentSource::Magnet {
                uri: SensitiveUrl::new("magnet:?xt=urn:btih:x"),
            },
        };
        let indexer = Locator::Torrent {
            info_hash: Some(hash),
            source: TorrentSource::TorrentUrl {
                url: SensitiveUrl::new(secret_url),
            },
        };
        assert_eq!(magnet.dedupe_key(), indexer.dedupe_key());
        let file = Locator::HostedFile {
            url: SensitiveUrl::new("https://host/file/A"),
        };
        let folder = Locator::HostedFolder {
            url: SensitiveUrl::new("https://host/file/A"),
        };
        assert_ne!(file.dedupe_key(), folder.dedupe_key());
    }

    #[test]
    fn locator_round_trips_and_exposes_the_hash() {
        let hash = InfoHash::parse("6162636465666768696a6b6c6d6e6f7071727374").unwrap();
        let locator = Locator::Torrent {
            info_hash: Some(hash.clone()),
            source: TorrentSource::Magnet {
                uri: SensitiveUrl::new("magnet:?xt=urn:btih:x"),
            },
        };
        let json = serde_json::to_value(&locator).unwrap();
        assert_eq!(json["kind"], "torrent");
        assert_eq!(json["source"]["kind"], "magnet");
        let back: Locator = serde_json::from_value(json).unwrap();
        assert_eq!(back.info_hash(), Some(&hash));
    }

    #[test]
    fn locator_from_torrent_base64_extracts_info_hash_and_name_and_dedupes_with_magnet() {
        let torrent =
            b"d8:announce28:https://tracker.test/passkey4:infod6:lengthi123e4:name4:testee";
        let b64 = format!(
            "data:application/x-bittorrent;base64,\n  {} \r\n",
            encode_base64(torrent)
        );
        let (locator, default_title) =
            locator_from_torrent_base64(&b64, Some("/tmp/Ubuntu.torrent")).unwrap();

        assert_eq!(default_title.as_deref(), Some("test"));
        assert_eq!(
            locator.info_hash().map(InfoHash::as_str),
            Some("6eaf2d89d7a8e1ea1c640340f6b49e9126cc3df1")
        );
        assert_eq!(
            locator.info_hash(),
            InfoHash::from_torrent_bytes(torrent).as_ref()
        );

        let same_magnet = Locator::Torrent {
            info_hash: InfoHash::parse("6eaf2d89d7a8e1ea1c640340f6b49e9126cc3df1").ok(),
            source: TorrentSource::Magnet {
                uri: SensitiveUrl::new(
                    "magnet:?xt=urn:btih:6eaf2d89d7a8e1ea1c640340f6b49e9126cc3df1",
                ),
            },
        };
        assert_eq!(locator.dedupe_key(), same_magnet.dedupe_key());

        if let Locator::Torrent {
            source:
                TorrentSource::TorrentBytes {
                    bytes_base64,
                    filename,
                },
            ..
        } = &locator
        {
            assert_eq!(filename.as_deref(), Some("Ubuntu.torrent"));
            let round_trip = decode_base64_bounded(bytes_base64, MAX_TORRENT_BYTES).unwrap();
            assert_eq!(round_trip, torrent);
        } else {
            panic!("expected TorrentBytes locator");
        }
    }

    #[test]
    fn locator_from_torrent_bytes_round_trips_and_dedupes_with_magnet() {
        let torrent =
            b"d8:announce28:https://tracker.test/passkey4:infod6:lengthi123e4:name4:testee";
        let (locator, title) = locator_from_torrent_bytes(torrent, Some("release.torrent")).unwrap();
        assert_eq!(title.as_deref(), Some("test"));
        let hash = locator.info_hash().cloned().expect("info hash");
        let magnet = Locator::Torrent {
            info_hash: Some(hash),
            source: TorrentSource::Magnet {
                uri: SensitiveUrl::new("magnet:?xt=urn:btih:placeholder"),
            },
        };
        assert_eq!(locator.dedupe_key(), magnet.dedupe_key());
        match locator {
            Locator::Torrent {
                source: TorrentSource::TorrentBytes { bytes_base64, filename },
                ..
            } => {
                assert_eq!(filename.as_deref(), Some("release.torrent"));
                assert_eq!(
                    decode_base64_bounded(&bytes_base64, MAX_TORRENT_BYTES).unwrap(),
                    torrent
                );
            }
            other => panic!("expected TorrentBytes locator, got {other:?}"),
        }
        assert!(locator_from_torrent_bytes(b"", None).is_err());
    }

    #[test]
    fn decode_base64_and_torrent_parser_reject_invalid_and_oversized_inputs() {
        assert!(decode_base64_bounded("   ", 1024).is_err());
        assert!(decode_base64_bounded("@@@not-b64@@@", 1024).is_err());
        let oversized = encode_base64(&[b'a'; 128]);
        assert!(decode_base64_bounded(&oversized, 64).is_err());

        let not_torrent = encode_base64(b"<html>error</html>");
        assert!(locator_from_torrent_base64(&not_torrent, Some("bad.torrent")).is_err());
    }
}
