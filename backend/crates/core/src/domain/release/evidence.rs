//! Evidence extracted from a torrent's file list: which episodes its files
//! claim, and how trustworthy those claims are.
//!
//! Ported from `torrent/evidence.rs` with its 6 tests, and the pure
//! `build_magnet_url` from `torrent/normalize.rs:30-38`. The rest of
//! `normalize.rs` (Prowlarr URL rewriting, TorBox fallback, download refs) is
//! I/O and belongs to M3-5's Prowlarr source, not the domain.

use regex::Regex;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

use super::metainfo::{is_media_path, Metainfo};
use super::parse::smart_parse;

pub const SCHEMA_VERSION: u16 = 1;
const MAX_EPISODES_PER_FILE: u32 = 100;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PayloadRole {
    PrimaryMedia,
    Sample,
    Trailer,
    Extra,
    Padding,
    NonMedia,
    ZeroByte,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MappingState {
    Exact,
    Contextual,
    Ambiguous,
    Unmapped,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum EvidenceBasis {
    Filename,
    ParentFolder,
    FilenameAndFolder,
    Absolute,
}

/// One episode a file claims, and what the claim is based on.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct EpisodeClaim {
    pub season: Option<u32>,
    pub episode: u32,
    pub basis: EvidenceBasis,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct FileQualityEvidence {
    pub resolution: Option<String>,
    pub source: Option<String>,
}

/// What the parser saw in one file name.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct FileParseEvidence {
    pub basename: String,
    pub title: String,
    pub year: Option<u32>,
    pub season: Option<u32>,
    pub episode: Option<u32>,
    pub confidence: f32,
    pub quality: FileQualityEvidence,
}

/// One file of the torrent, with its role, parse and episode claims.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct TorrentFileEvidence {
    pub file_idx: usize,
    pub path_components: Vec<String>,
    pub path: String,
    pub bytes: u64,
    pub role: PayloadRole,
    pub parsed: Option<FileParseEvidence>,
    pub episodes: Vec<EpisodeClaim>,
    pub mapping_state: MappingState,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub conflict: Option<FileClaimConflict>,
}

/// A basename season that disagrees with the folder season.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct FileClaimConflict {
    pub basename_season: u32,
    pub folder_season: u32,
    pub episodes: Vec<u32>,
}

/// What the torrent as a whole covers.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TorrentScope {
    Movie,
    SingleEpisode,
    MultiEpisode,
    SeasonPack,
    MultiSeasonPack,
    Unknown,
}

/// One episode claimed by more than one file.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct EpisodeConflict {
    pub season: Option<u32>,
    pub episode: u32,
    pub file_indices: Vec<usize>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SizeCheck {
    Match,
    WithinTolerance,
    Mismatch,
    Unavailable,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum QualityConsistency {
    Consistent,
    Mixed,
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum EvidenceConfidence {
    High,
    Medium,
    Low,
}

/// The full analysis of a torrent's contents.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct TorrentEvidence {
    pub schema_version: u16,
    pub root_name: String,
    pub total_size: u64,
    pub files: Vec<TorrentFileEvidence>,
    pub covered_episodes: Vec<EpisodeClaim>,
    pub duplicate_mappings: Vec<EpisodeConflict>,
    pub ambiguous_files: Vec<usize>,
    pub unmapped_media_files: Vec<usize>,
    pub scope: TorrentScope,
    pub size_check: SizeCheck,
    pub quality_consistency: QualityConsistency,
    pub confidence: EvidenceConfidence,
}

fn build_regex(pattern: &str) -> Regex {
    match Regex::new(pattern) {
        Ok(regex) => regex,
        Err(_) => Regex::new("").ok().unwrap(),
    }
}

fn role(path: &str, bytes: u64) -> PayloadRole {
    if bytes == 0 {
        return PayloadRole::ZeroByte;
    }
    let lower = path.to_ascii_lowercase();
    let components = lower.split('/').collect::<Vec<_>>();
    if components.iter().any(|c| {
        let tokens = c
            .split(|x: char| !x.is_ascii_alphanumeric())
            .collect::<Vec<_>>();
        tokens.windows(2).any(|parts| parts == ["padding", "file"])
            || *c == ".padding"
            || *c == ".pad"
    }) {
        PayloadRole::Padding
    } else if components.iter().any(|c| {
        c.split(|x: char| !x.is_ascii_alphanumeric())
            .any(|x| x == "sample")
    }) {
        PayloadRole::Sample
    } else if components.iter().any(|c| {
        c.split(|x: char| !x.is_ascii_alphanumeric())
            .any(|x| x == "trailer")
    }) {
        PayloadRole::Trailer
    } else if components
        .iter()
        .any(|c| ["extras", "extra", "featurette", "featurettes"].contains(c))
        || components.iter().any(|c| c == &"behind the scenes")
    {
        PayloadRole::Extra
    } else if !is_media_path(path) {
        PayloadRole::NonMedia
    } else {
        PayloadRole::PrimaryMedia
    }
}

/// The explicit `S<ss>E<ep>[E<ep>…]` claim in a basename.
///
/// `Ok(None)` = no claim, `Err(())` = a claim that cannot be trusted (an
/// ambiguous or out-of-bounds pattern).
fn explicit_claims(name: &str) -> Result<Option<(u32, Vec<u32>)>, ()> {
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
    if episodes.iter().any(|e| *e == 0) {
        return Err(());
    }
    episodes.sort_unstable();
    episodes.dedup();
    Ok(Some((season, episodes)))
}

fn folder_season(parts: &[String]) -> Option<u32> {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| build_regex(r"(?i)(?:season\s*|^S)(\d{1,2})(?:\D|$)"));
    parts
        .iter()
        .rev()
        .skip(1)
        .find_map(|p| re.captures(p).and_then(|c| c[1].parse().ok()))
}

/// Analyzes a torrent's file list into evidence.
pub fn analyze_metainfo(meta: &Metainfo, declared_size: Option<u64>) -> TorrentEvidence {
    let mut files = Vec::with_capacity(meta.files.len());
    for file in &meta.files {
        files.push(analyze_file(file));
    }
    let eligible = files
        .iter()
        .filter(|f| f.role == PayloadRole::PrimaryMedia)
        .collect::<Vec<_>>();

    let mut map: BTreeMap<(Option<u32>, u32), Vec<usize>> = BTreeMap::new();
    for file in &eligible {
        for ep in &file.episodes {
            map.entry((ep.season, ep.episode))
                .or_default()
                .push(file.file_idx);
        }
    }
    let covered_episodes = map
        .keys()
        .map(|(season, episode)| EpisodeClaim {
            season: *season,
            episode: *episode,
            basis: EvidenceBasis::Filename,
        })
        .collect::<Vec<_>>();
    let duplicate_mappings = map
        .iter()
        .filter(|(_, f)| f.len() > 1)
        .map(|((season, episode), file_indices)| EpisodeConflict {
            season: *season,
            episode: *episode,
            file_indices: file_indices.clone(),
        })
        .collect::<Vec<_>>();
    let ambiguous_files = eligible
        .iter()
        .filter(|f| f.mapping_state == MappingState::Ambiguous)
        .map(|f| f.file_idx)
        .collect::<Vec<usize>>();
    let unmapped_media_files = eligible
        .iter()
        .filter(|f| f.mapping_state == MappingState::Unmapped)
        .map(|f| f.file_idx)
        .collect::<Vec<usize>>();
    let seasons = map.keys().filter_map(|x| x.0).collect::<BTreeSet<_>>();
    let multi_file = eligible.iter().any(|f| f.episodes.len() > 1);
    let scope = if map.is_empty() {
        if eligible.len() == 1 {
            TorrentScope::Movie
        } else {
            TorrentScope::Unknown
        }
    } else if multi_file && eligible.len() == 1 {
        TorrentScope::MultiEpisode
    } else if map.len() == 1 {
        TorrentScope::SingleEpisode
    } else if seasons.len() > 1 {
        TorrentScope::MultiSeasonPack
    } else {
        TorrentScope::SeasonPack
    };
    let size_check = declared_size.map_or(SizeCheck::Unavailable, |d| {
        let delta = d.abs_diff(meta.total_size);
        if delta == 0 {
            SizeCheck::Match
        } else if delta <= (meta.total_size / 100).max(1024 * 1024) {
            SizeCheck::WithinTolerance
        } else {
            SizeCheck::Mismatch
        }
    });
    let qualities = eligible
        .iter()
        .filter_map(|f| f.parsed.as_ref())
        .map(|p| (p.quality.resolution.clone(), p.quality.source.clone()))
        .filter(|q| q.0.is_some() || q.1.is_some())
        .collect::<BTreeSet<_>>();
    let quality_consistency = if qualities.is_empty() {
        QualityConsistency::Unknown
    } else if qualities.len() == 1 {
        QualityConsistency::Consistent
    } else {
        QualityConsistency::Mixed
    };
    let confidence = if !ambiguous_files.is_empty()
        || !duplicate_mappings.is_empty()
        || size_check == SizeCheck::Mismatch
    {
        EvidenceConfidence::Low
    } else if !unmapped_media_files.is_empty() {
        EvidenceConfidence::Medium
    } else {
        EvidenceConfidence::High
    };
    TorrentEvidence {
        schema_version: SCHEMA_VERSION,
        root_name: meta.root_name.clone(),
        total_size: meta.total_size,
        files,
        covered_episodes,
        duplicate_mappings,
        ambiguous_files,
        unmapped_media_files,
        scope,
        size_check,
        quality_consistency,
        confidence,
    }
}

fn analyze_file(file: &super::metainfo::MetainfoFile) -> TorrentFileEvidence {
    let basename = file.path_components.last().cloned().unwrap_or_default();
    let role = role(&file.path, file.length);
    let smart = smart_parse(&basename);
    let parsed = Some(FileParseEvidence {
        basename: basename.clone(),
        title: smart.title,
        year: smart.year,
        season: smart.season,
        episode: smart.episode,
        confidence: smart.confidence,
        quality: FileQualityEvidence {
            resolution: smart.resolution,
            source: smart.source,
        },
    });
    let parent = folder_season(&file.path_components);
    let (episodes, mapping_state, conflict) = if role != PayloadRole::PrimaryMedia {
        (vec![], MappingState::Unmapped, None)
    } else {
        match explicit_claims(&basename) {
            Err(()) => (vec![], MappingState::Ambiguous, None),
            Ok(Some((season, eps))) if parent.is_some_and(|p| p != season) => (
                vec![],
                MappingState::Ambiguous,
                Some(FileClaimConflict {
                    basename_season: season,
                    folder_season: parent.unwrap_or(0),
                    episodes: eps,
                }),
            ),
            Ok(Some((season, eps))) => (
                eps.into_iter()
                    .map(|episode| EpisodeClaim {
                        season: Some(season),
                        episode,
                        basis: if parent == Some(season) {
                            EvidenceBasis::FilenameAndFolder
                        } else {
                            EvidenceBasis::Filename
                        },
                    })
                    .collect(),
                MappingState::Exact,
                None,
            ),
            Ok(None) => {
                static E: OnceLock<Regex> = OnceLock::new();
                let e_re = E.get_or_init(|| build_regex(r"(?i)(?:^|\D)E(\d{1,4})(?:\D|$)"));
                if let (Some(season), Some(c)) = (parent, e_re.captures(&basename)) {
                    let ep = c[1].parse().unwrap_or(0);
                    if ep > 0 {
                        (
                            vec![EpisodeClaim {
                                season: Some(season),
                                episode: ep,
                                basis: EvidenceBasis::ParentFolder,
                            }],
                            MappingState::Contextual,
                            None,
                        )
                    } else {
                        (vec![], MappingState::Ambiguous, None)
                    }
                } else {
                    (vec![], MappingState::Unmapped, None)
                }
            }
        }
    };
    TorrentFileEvidence {
        file_idx: file.index,
        path_components: file.path_components.clone(),
        path: file.path.clone(),
        bytes: file.length,
        role,
        parsed,
        episodes,
        mapping_state,
        conflict,
    }
}

/// Builds `magnet:?xt=urn:btih:<hash>` with an optional display name.
///
/// Ported from `torrent/normalize.rs:30-38`. Hash normalization is
/// [`crate::domain::info_hash::InfoHash::parse`]; a bad hash returns `None`.
pub fn build_magnet_url(info_hash: &str, filename: Option<&str>) -> Option<String> {
    let hash = super::super::InfoHash::parse(info_hash).ok()?;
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
#[path = "evidence_tests.rs"]
mod tests;
