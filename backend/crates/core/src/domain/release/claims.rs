//! Episode claims read from a torrent file's basename and folders.
//!
//! Ported from the claim parsing in `torrent/evidence.rs`; split out of
//! `evidence.rs` to keep that file under the size limit.

use regex::Regex;
use std::sync::OnceLock;

const MAX_EPISODES_PER_FILE: u32 = 100;

fn build_regex(pattern: &str) -> Regex {
    super::regex_util::build(pattern)
}

/// The explicit `S<ss>E<ep>[E<ep>…]` claim in a basename.
///
/// `Ok(None)` = no claim, `Err(())` = a claim that cannot be trusted (an
/// ambiguous or out-of-bounds pattern).
pub(super) fn explicit_claims(name: &str) -> Result<Option<(u32, Vec<u32>)>, ()> {
    static START: OnceLock<Regex> = OnceLock::new();
    let start = START.get_or_init(|| build_regex(r"(?i)(?:^|[^A-Za-z0-9])S(\d{1,2})E"));
    let Some(c) = start.captures(name) else {
        return Ok(None);
    };
    let season = c[1].parse().map_err(|_| ())?;
    let Some(full) = c.get(0) else {
        return Ok(None);
    };
    let start_at = full.end() - 1;
    let tail = &name[start_at..];
    static TOKEN: OnceLock<Regex> = OnceLock::new();
    let token = TOKEN
        .get_or_init(|| build_regex(r"(?i)^E(\d{1,4})((?:E|\+E)(\d{1,4}))*(?:[^A-Za-z0-9]|$)"));
    static RANGE: OnceLock<Regex> = OnceLock::new();
    let range =
        RANGE.get_or_init(|| build_regex(r"(?i)^E(\d{1,4})-(?:E)?(\d{1,4})(?:[^A-Za-z0-9]|$)"));
    if tail.starts_with('E')
        && (tail.contains("EAA") || tail.contains("E01-") && range.captures(tail).is_none())
    {
        return Err(());
    }
    let mut episodes: Vec<u32> = if let Some(r) = range.captures(tail) {
        let a: u32 = r[1].parse().map_err(|_| ())?;
        let b: u32 = r[2].parse().map_err(|_| ())?;
        if a == 0 || b < a || b - a + 1 > MAX_EPISODES_PER_FILE {
            return Err(());
        }
        (a..=b).collect()
    } else if let Some(m) = token.find(tail) {
        // Count the E<digits> groups inside the matched compound ("E01E02+E05").
        m.as_str()
            .match_indices('E')
            .filter_map(|(i, _)| {
                let after = &m.as_str()[i + 1..];
                let digits: String = after.chars().take_while(|c| c.is_ascii_digit()).collect();
                if digits.is_empty() {
                    None
                } else {
                    digits.parse::<u32>().ok()
                }
            })
            .collect()
    } else {
        return Err(());
    };
    if episodes.contains(&0) {
        return Err(());
    }
    episodes.sort_unstable();
    episodes.dedup();
    Ok(Some((season, episodes)))
}

/// The season named by a parent folder (`Season 2`, `S02`), if any.
pub(super) fn folder_season(parts: &[String]) -> Option<u32> {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| build_regex(r"(?i)(?:season\s*|^S)(\d{1,2})(?:\D|$)"));
    parts
        .iter()
        .rev()
        .skip(1)
        .find_map(|p| re.captures(p).and_then(|c| c[1].parse().ok()))
}
