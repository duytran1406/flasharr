//! Release and candidate data.

use serde::{Deserialize, Serialize};

use crate::domain::{
    ids::{CandidateId, ProviderId, SourceId},
    info_hash::InfoHash,
    locator::Locator,
};

/// Vertical resolution class.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Resolution {
    Sd,
    Hd720,
    Hd1080,
    Uhd2160,
}

/// What part of a title a release contains.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Coverage {
    Movie,
    /// One or more episodes of one season.
    Episodes {
        season: u32,
        episodes: Vec<u32>,
    },
    /// A whole season in one release.
    SeasonPack {
        season: u32,
    },
    /// Several whole seasons.
    MultiSeason {
        seasons: Vec<u32>,
    },
    /// The name could not be parsed.
    Unknown,
}

/// A named, parsed thing that can be downloaded.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Release {
    /// The name as the source gave it.
    pub name: String,
    pub coverage: Coverage,
    pub resolution: Option<Resolution>,
    /// For example `web-dl`, `bluray`.
    pub source: Option<String>,
    pub codec: Option<String>,
    pub group: Option<String>,
    pub size_bytes: Option<u64>,
    /// Audio or subtitle languages detected in the name, as lowercase tags.
    pub languages: Vec<String>,
}

/// Whether a debrid service already holds a torrent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CacheState {
    /// Not checked yet, or the check failed.
    Unknown,
    Cached {
        provider: ProviderId,
    },
    NotCached,
}

/// A release as offered by one search source.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReleaseCandidate {
    pub id: CandidateId,
    pub source: SourceId,
    pub release: Release,
    pub locator: Locator,
    pub info_hash: Option<InfoHash>,
    pub seeders: Option<u32>,
    pub cache: CacheState,
    /// Verified primary media files inside this candidate's pack/batch, when known.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<crate::domain::search::PackFileInfo>,
}
