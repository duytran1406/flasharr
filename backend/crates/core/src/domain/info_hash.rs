//! BitTorrent v1 info hashes: parsing, magnet extraction and hashing a .torrent file.
//!
//! Ported from the legacy `torrent/info_hash.rs`, with its five tests and two new ones.

use std::fmt::{self, Write};

use serde::{Deserialize, Serialize};
use sha1::{Digest, Sha1};

use super::error::CoreError;

/// A v1 info hash, always stored as 40 lowercase hex characters.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct InfoHash(String);

impl InfoHash {
    /// Parses a 40-character hex or 32-character base32 hash.
    pub fn parse(value: &str) -> Result<Self, CoreError> {
        normalize(value)
            .map(Self)
            .ok_or_else(|| CoreError::invalid("not a valid BitTorrent v1 info hash"))
    }

    /// Extracts the `btih` hash from a magnet URI, case-insensitively.
    pub fn from_magnet(uri: &str) -> Option<Self> {
        let lower = uri.to_ascii_lowercase();
        let start = lower.find("btih:")? + "btih:".len();
        let tail = uri.get(start..)?;
        let end = tail.find(['&', '#']).unwrap_or(tail.len());
        normalize(tail.get(..end)?).map(Self)
    }

    /// Hashes the bencoded `info` dictionary of a .torrent file.
    ///
    /// Returns `None` for anything that is not a well-formed torrent; it never panics.
    pub fn from_torrent_bytes(bytes: &[u8]) -> Option<Self> {
        let start = find_info_value_start(bytes)?;
        if bytes.get(start) != Some(&b'd') {
            return None;
        }
        let end = bencode_value_end(bytes, start, 0)?;
        hex(&Sha1::digest(bytes.get(start..end)?)).map(Self)
    }

    /// The hash as 40 lowercase hex characters.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for InfoHash {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl TryFrom<String> for InfoHash {
    type Error = CoreError;
    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::parse(&value)
    }
}

impl From<InfoHash> for String {
    fn from(hash: InfoHash) -> Self {
        hash.0
    }
}

fn hex(bytes: &[u8]) -> Option<String> {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        write!(&mut out, "{byte:02x}").ok()?;
    }
    Some(out)
}

fn normalize(value: &str) -> Option<String> {
    let value = value.trim();
    if value.len() == 40 && value.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Some(value.to_ascii_lowercase());
    }
    if value.len() != 32 {
        return None;
    }
    let mut decoded = Vec::with_capacity(20);
    let mut buffer = 0u32;
    let mut bits = 0u8;
    for byte in value.bytes() {
        let digit = match byte.to_ascii_uppercase() {
            upper @ b'A'..=b'Z' => upper - b'A',
            digit @ b'2'..=b'7' => digit - b'2' + 26,
            _ => return None,
        };
        buffer = (buffer << 5) | u32::from(digit);
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            decoded.push((buffer >> bits) as u8);
            buffer &= (1 << bits) - 1;
        }
    }
    if decoded.len() == 20 && bits == 0 {
        hex(&decoded)
    } else {
        None
    }
}

fn find_info_value_start(bytes: &[u8]) -> Option<usize> {
    if *bytes.first()? != b'd' {
        return None;
    }
    let mut pos = 1;
    while *bytes.get(pos)? != b'e' {
        let (key_start, key_end, value_start) = parse_string(bytes, pos)?;
        if bytes.get(key_start..key_end)? == b"info" {
            return Some(value_start);
        }
        pos = bencode_value_end(bytes, value_start, 0)?;
    }
    None
}

fn bencode_value_end(bytes: &[u8], start: usize, depth: usize) -> Option<usize> {
    if depth > 128 {
        return None;
    }
    match *bytes.get(start)? {
        b'0'..=b'9' => parse_string(bytes, start).map(|(_, _, next)| next),
        b'i' => integer_end(bytes, start),
        b'l' | b'd' => {
            let mut pos = start + 1;
            while *bytes.get(pos)? != b'e' {
                pos = bencode_value_end(bytes, pos, depth + 1)?;
            }
            Some(pos + 1)
        }
        _ => None,
    }
}

fn integer_end(bytes: &[u8], start: usize) -> Option<usize> {
    let mut pos = start + 1;
    if *bytes.get(pos)? == b'-' {
        pos += 1;
    }
    let digits_start = pos;
    while bytes.get(pos).is_some_and(u8::is_ascii_digit) {
        pos += 1;
    }
    if pos == digits_start || *bytes.get(pos)? != b'e' {
        return None;
    }
    Some(pos + 1)
}

fn parse_string(bytes: &[u8], start: usize) -> Option<(usize, usize, usize)> {
    let mut pos = start;
    if !bytes.get(pos)?.is_ascii_digit() {
        return None;
    }
    let mut len = 0usize;
    while let Some(digit) = bytes.get(pos).filter(|byte| byte.is_ascii_digit()) {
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
    if payload_end > bytes.len() {
        return None;
    }
    Some((payload_start, payload_end, payload_end))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ABC_HEX: &str = "6162636465666768696a6b6c6d6e6f7071727374";

    #[test]
    fn hashes_exact_info_dict_slice() {
        let torrent = b"d4:infod6:lengthi123e4:name4:testee";
        assert_eq!(
            InfoHash::from_torrent_bytes(torrent).unwrap().as_str(),
            "6eaf2d89d7a8e1ea1c640340f6b49e9126cc3df1"
        );
    }

    #[test]
    fn skips_other_top_level_values_before_info() {
        let torrent = b"d8:announce4:test4:infod6:lengthi123e4:name4:testee";
        assert_eq!(
            InfoHash::from_torrent_bytes(torrent).unwrap().as_str(),
            "6eaf2d89d7a8e1ea1c640340f6b49e9126cc3df1"
        );
    }

    #[test]
    fn rejects_missing_or_invalid_info() {
        assert_eq!(InfoHash::from_torrent_bytes(b"d4:name4:teste"), None);
        assert_eq!(InfoHash::from_torrent_bytes(b"not-bencode"), None);
        assert_eq!(InfoHash::from_torrent_bytes(b"d4:info4:fakee"), None);
    }

    #[test]
    fn normalizes_hex_and_base32_btih() {
        assert_eq!(
            InfoHash::parse("6162636465666768696A6B6C6D6E6F7071727374")
                .unwrap()
                .as_str(),
            ABC_HEX
        );
        assert_eq!(
            InfoHash::parse("MFRGGZDFMZTWQ2LKNNWG23TPOBYXE43U")
                .unwrap()
                .as_str(),
            ABC_HEX
        );
    }

    #[test]
    fn extracts_case_insensitive_canonical_btih() {
        let magnet = "magnet:?xt=urn:BTIH:MFRGGZDFMZTWQ2LKNNWG23TPOBYXE43U&dn=test";
        assert_eq!(InfoHash::from_magnet(magnet).unwrap().as_str(), ABC_HEX);
        assert_eq!(
            InfoHash::from_magnet("magnet:?xt=urn:btih:not-a-hash"),
            None
        );
        assert!(InfoHash::parse("xyz").is_err());
    }

    #[test]
    fn truncated_or_hostile_input_never_panics() {
        let torrent = b"d8:announce4:test4:infod6:lengthi123e4:name4:testee";
        // The info dictionary ends one byte before the outer dictionary does.
        let info_end = torrent.len() - 1;
        for end in 0..=torrent.len() {
            let result = InfoHash::from_torrent_bytes(&torrent[..end]);
            assert_eq!(result.is_some(), end >= info_end, "prefix of {end} bytes");
        }
        let deep = [b"d4:infod1:a".as_slice(), &[b'l'; 400], &[b'e'; 400], b"ee"].concat();
        assert_eq!(InfoHash::from_torrent_bytes(&deep), None);
        assert_eq!(
            InfoHash::from_torrent_bytes(b"d4:infod99999999999999999999999:xee"),
            None
        );
    }

    #[test]
    fn serde_accepts_only_valid_hashes() {
        let hash: InfoHash = serde_json::from_str("\"MFRGGZDFMZTWQ2LKNNWG23TPOBYXE43U\"").unwrap();
        assert_eq!(
            serde_json::to_string(&hash).unwrap(),
            format!("\"{ABC_HEX}\"")
        );
        assert!(serde_json::from_str::<InfoHash>("\"nope\"").is_err());
    }
}
