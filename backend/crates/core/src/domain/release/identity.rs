//! Release identity: when two candidates are the same release.
//!
//! The task rule: two candidates are the same release when they share an info
//! hash or the same hosted file id. This backs grouping (ARCHITECTURE section
//! 6) and scenario B-SRCH-13: the same hash from Prowlarr (no file index) and
//! from Stremio (with a file index, once in base32) is one group listing both
//! sources.
//!
//! Legacy had four separate dedupe keys (spec rule 51); this is the one
//! identity the new code uses, with the Prowlarr preference kept as a
//! documented rule for the group builder.

use crate::domain::{info_hash::InfoHash, locator::Locator, release::model::ReleaseCandidate};

/// The stable identity of a release within one search.
///
/// Two candidates with the same key are the same release. Torrents are keyed by
/// info hash alone — the file index does *not* split identity, so a Prowlarr
/// row and a Stremio row for the same torrent group together; the group keeps
/// both locators. Hosted files are keyed by their hosted file id.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ReleaseIdentity {
    /// Same BitTorrent v1 info hash (lowercase hex).
    InfoHash(String),
    /// Same hosted file id (for example an Fshare link code).
    HostedFile(String),
    /// Nothing identifying: the group builder falls back to name and size.
    NameAndSize(String, u64),
}

impl ReleaseIdentity {
    /// The identity of one candidate.
    pub fn of(candidate: &ReleaseCandidate) -> Self {
        if let Some(hash) = candidate.info_hash.as_ref() {
            return Self::InfoHash(hash.as_str().to_owned());
        }
        if let Some(file) = hosted_file_id(&candidate.locator) {
            return Self::HostedFile(file);
        }
        Self::NameAndSize(
            candidate.release.name.to_lowercase(),
            candidate.release.size_bytes.unwrap_or(0),
        )
    }
}

/// The hosted file id of a locator, when the locator is (or points at) one
/// hosted file.
///
/// An Fshare file link is `https://fshare.vn/file/<code>` (spec
/// `specs/fshare.md` rule 33); the code is the id. A folder link is *not* a
/// file id: a folder is chosen from, not fetched as, one file. A hosted-file
/// URL with no recognisable code falls back to the normalized URL string, so
/// the same link from two sources still groups. Torrent URLs and magnets
/// carry no hosted file id.
pub fn hosted_file_id(locator: &Locator) -> Option<String> {
    match locator {
        Locator::HostedFile { url } => Some(file_id_from_url(url.expose())),
        _ => None,
    }
}

/// Extracts `/file/<code>` from a hosted-file URL, else the trimmed URL.
fn file_id_from_url(url: &str) -> String {
    let lower = url.to_ascii_lowercase();
    if let Some(idx) = lower.find("/file/") {
        let code = &url[idx + "/file/".len()..];
        let code = code
            .split(['/', '?', '#'])
            .next()
            .unwrap_or(code)
            .to_ascii_lowercase();
        if !code.is_empty() {
            return format!("fshare:{code}");
        }
    }
    url.trim().to_owned()
}

/// Parses one info hash, accepting 40-hex or 32-base32 (B-SRCH-13).
///
/// A convenience wrapper so the group builder can fold every source's hash
/// spelling into one form before comparing.
pub fn canonical_info_hash(value: &str) -> Option<InfoHash> {
    InfoHash::parse(value).ok()
}

/// Builds `magnet:?xt=urn:btih:<hash>` with an optional display name.
///
/// Ported from `torrent/normalize.rs:30-38`. Hash normalization is
/// [`crate::domain::info_hash::InfoHash::parse`]; a bad hash returns `None`.
pub fn build_magnet_url(info_hash: &str, filename: Option<&str>) -> Option<String> {
    let hash = InfoHash::parse(info_hash).ok()?;
    let mut magnet = format!("magnet:?xt=urn:btih:{}", hash.as_str());
    if let Some(filename) = filename.map(str::trim).filter(|value| !value.is_empty()) {
        magnet.push_str("&dn=");
        magnet.push_str(&urlencode(filename));
    }
    Some(magnet)
}

/// Percent-encoding for the `dn` parameter. The legacy used the `urlencoding`
/// crate; the domain keeps the minimal set the magnet needs (everything
/// outside unreserved ASCII).
fn urlencode(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char)
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

#[cfg(test)]
#[path = "identity_tests.rs"]
mod tests;
