//! What the user wants: a movie, an episode or a season of a series.

use serde::{Deserialize, Serialize};

/// Movie or series.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MediaKind {
    Movie,
    Series,
}

/// Identifiers of a title in external catalogues. At least one is usually known.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ExternalIds {
    pub tmdb: Option<u32>,
    pub tvdb: Option<u32>,
    pub imdb: Option<String>,
}

/// A title as Flasharr refers to it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MediaRef {
    pub kind: MediaKind,
    pub ids: ExternalIds,
    pub title: String,
    pub year: Option<u16>,
}

/// The part of a title that is wanted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Target {
    /// The whole movie.
    Movie,
    /// One episode.
    Episode { season: u32, episode: u32 },
    /// A whole season.
    Season { season: u32 },
}
