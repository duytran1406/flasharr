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

use super::claims::{explicit_claims, folder_season};
use super::metainfo::{is_media_path, Metainfo};
use super::parse::smart_parse;

pub const SCHEMA_VERSION: u16 = 1;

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
    super::regex_util::build(pattern)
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
    let scope = determine_scope(&map, &eligible);
    let size_check = check_size(declared_size, meta.total_size);
    let quality_consistency = consistency(&eligible);
    let confidence = confidence_level(
        &ambiguous_files,
        &duplicate_mappings,
        &unmapped_media_files,
        size_check.clone(),
    );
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

/// The scope of the torrent, from the episode map and the media files.
fn determine_scope(
    map: &BTreeMap<(Option<u32>, u32), Vec<usize>>,
    eligible: &[&TorrentFileEvidence],
) -> TorrentScope {
    let seasons = map.keys().filter_map(|x| x.0).collect::<BTreeSet<_>>();
    let multi_file = eligible.iter().any(|f| f.episodes.len() > 1);
    if map.is_empty() {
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
    }
}

/// Compares the declared size with the size the metainfo claims.
fn check_size(declared_size: Option<u64>, total_size: u64) -> SizeCheck {
    declared_size.map_or(SizeCheck::Unavailable, |d| {
        let delta = d.abs_diff(total_size);
        if delta == 0 {
            SizeCheck::Match
        } else if delta <= (total_size / 100).max(1024 * 1024) {
            SizeCheck::WithinTolerance
        } else {
            SizeCheck::Mismatch
        }
    })
}

/// Whether all media files carry the same quality.
fn consistency(eligible: &[&TorrentFileEvidence]) -> QualityConsistency {
    let qualities = eligible
        .iter()
        .filter_map(|f| f.parsed.as_ref())
        .map(|p| (p.quality.resolution.clone(), p.quality.source.clone()))
        .filter(|q| q.0.is_some() || q.1.is_some())
        .collect::<BTreeSet<_>>();
    if qualities.is_empty() {
        QualityConsistency::Unknown
    } else if qualities.len() == 1 {
        QualityConsistency::Consistent
    } else {
        QualityConsistency::Mixed
    }
}

/// The confidence in the evidence, from the conflicts found.
fn confidence_level(
    ambiguous_files: &[usize],
    duplicate_mappings: &[EpisodeConflict],
    unmapped_media_files: &[usize],
    size_check: SizeCheck,
) -> EvidenceConfidence {
    if !ambiguous_files.is_empty()
        || !duplicate_mappings.is_empty()
        || size_check == SizeCheck::Mismatch
    {
        EvidenceConfidence::Low
    } else if !unmapped_media_files.is_empty() {
        EvidenceConfidence::Medium
    } else {
        EvidenceConfidence::High
    }
}

/// One file of the torrent, analyzed in isolation.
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
    let (episodes, mapping_state, conflict) = claims_of(&role, &basename, &file.path_components);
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

/// The episode claims a single file makes, and how they were read.
fn claims_of(
    role: &PayloadRole,
    basename: &str,
    path_components: &[String],
) -> (Vec<EpisodeClaim>, MappingState, Option<FileClaimConflict>) {
    if *role != PayloadRole::PrimaryMedia {
        return (vec![], MappingState::Unmapped, None);
    }
    let parent = folder_season(path_components);
    match explicit_claims(basename) {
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
        Ok(None) => contextual_claim(parent, basename),
    }
}

/// A basename with no `S<ss>E<ep>` marker, read through the folder season.
fn contextual_claim(
    parent: Option<u32>,
    basename: &str,
) -> (Vec<EpisodeClaim>, MappingState, Option<FileClaimConflict>) {
    static E: OnceLock<Regex> = OnceLock::new();
    let e_re = E.get_or_init(|| build_regex(r"(?i)(?:^|\D)E(\d{1,4})(?:\D|$)"));
    let (Some(season), Some(c)) = (parent, e_re.captures(basename)) else {
        return (vec![], MappingState::Unmapped, None);
    };
    let ep = c[1].parse().unwrap_or(0);
    if ep == 0 {
        return (vec![], MappingState::Ambiguous, None);
    }
    (
        vec![EpisodeClaim {
            season: Some(season),
            episode: ep,
            basis: EvidenceBasis::ParentFolder,
        }],
        MappingState::Contextual,
        None,
    )
}

/// Converts a Debrid manifest (`(file_id, path, short_name, size_bytes)`) into
/// verified [`PackFileInfo`] entries using [`analyze_metainfo`], filtering out
/// samples, extras, padding, zero-byte and non-media files.
pub fn analyze_pack_files(
    root_name: &str,
    raw_files: &[(Option<u64>, String, Option<String>, u64)],
) -> Vec<crate::domain::search::PackFileInfo> {
    use super::metainfo::MetainfoFile;
    use crate::domain::search::PackFileInfo;

    let mut files = Vec::with_capacity(raw_files.len());
    let mut id_by_idx: Vec<Option<u64>> = Vec::with_capacity(raw_files.len());
    let mut short_by_idx: Vec<Option<String>> = Vec::with_capacity(raw_files.len());
    let mut total_size = 0u64;
    let mut media_file_count = 0usize;

    for (file_id, raw_path, short_name, size_bytes) in raw_files {
        let trimmed = raw_path.trim();
        if trimmed.is_empty() {
            continue;
        }
        let path_components: Vec<String> = trimmed
            .split(['/', '\\'])
            .filter(|part| !part.is_empty())
            .map(str::to_owned)
            .collect();
        if path_components.is_empty() {
            continue;
        }
        let path = path_components.join("/");
        if is_media_path(&path) {
            media_file_count += 1;
        }
        total_size = total_size.saturating_add(*size_bytes);
        let index = files.len();
        files.push(MetainfoFile {
            path_components,
            path,
            length: *size_bytes,
            index,
        });
        id_by_idx.push(*file_id);
        short_by_idx.push(short_name.clone());
    }

    if files.is_empty() {
        return Vec::new();
    }

    let meta = Metainfo {
        root_name: root_name.to_owned(),
        file_count: files.len(),
        media_file_count,
        files,
        total_size,
    };
    let evidence = analyze_metainfo(&meta, None);
    let root_season = smart_parse(root_name).season;

    let mut out: Vec<PackFileInfo> = evidence
        .files
        .into_iter()
        .filter(|file| file.role == PayloadRole::PrimaryMedia)
        .map(|file| {
            let mut episodes: Vec<u32> = file.episodes.iter().map(|claim| claim.episode).collect();
            episodes.sort_unstable();
            episodes.dedup();
            let season = file
                .episodes
                .iter()
                .find_map(|claim| claim.season)
                .or_else(|| (!episodes.is_empty()).then_some(root_season).flatten());
            let name = short_by_idx
                .get(file.file_idx)
                .and_then(|s| s.as_deref())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .unwrap_or_else(|| {
                    file.path_components
                        .last()
                        .cloned()
                        .unwrap_or_else(|| file.path.clone())
                });
            PackFileInfo {
                name,
                path: file.path,
                size_bytes: file.bytes,
                file_id: id_by_idx.get(file.file_idx).copied().flatten(),
                season,
                episodes,
            }
        })
        .collect();

    out.sort_by(|a, b| {
        (
            a.season.unwrap_or(u32::MAX),
            a.episodes.first().copied().unwrap_or(u32::MAX),
            a.name.to_ascii_lowercase(),
        )
            .cmp(&(
                b.season.unwrap_or(u32::MAX),
                b.episodes.first().copied().unwrap_or(u32::MAX),
                b.name.to_ascii_lowercase(),
            ))
    });
    out
}

#[cfg(test)]
#[path = "evidence_tests.rs"]
mod tests;
