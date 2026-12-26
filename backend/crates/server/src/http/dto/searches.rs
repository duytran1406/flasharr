//! `/api/searches`: request/response types of the search sessions
//! (task M3-8, `adr/0005`).
//!
//! The session's rows never carry a download URL: the browser holds a
//! candidate id and sends it back on grab (A-M3-5, spec rule 4.6). Row and
//! event shapes live in `dto/events.rs`, which already mirrors the domain's
//! search events for the WebSocket.

use flasharr_core::domain::media::{ExternalIds, MediaKind, MediaRef, Target};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::events::SearchRowDto;

/// Body of `POST /api/searches`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, TS)]
#[ts(export)]
pub struct StartSearchRequest {
    /// What to search. The title is the query; ids are used when a source
    /// requires them.
    pub media: MediaRefDto,
    /// What part of the media is wanted.
    pub target: TargetDto,
    /// When true, bypass and evict any running or cached session for this target.
    #[serde(default)]
    #[ts(optional)]
    pub force_refresh: Option<bool>,
}

/// The media a search is for, as the browser states it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct MediaRefDto {
    #[serde(rename = "type")]
    pub kind: MediaKindDto,
    /// Ids the browser knows, in this build only TMDB is used.
    #[serde(default)]
    pub tmdb: Option<u32>,
    #[serde(default)]
    pub tvdb: Option<u32>,
    #[serde(default)]
    pub imdb: Option<String>,
    /// The title to search for. Required: it is the query.
    pub title: String,
    #[serde(default)]
    pub year: Option<u16>,
    /// Optional TMDB collection ID (`belongs_to_collection.id`) for collection batch grouping.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional = nullable)]
    pub collection_id: Option<u32>,
    /// Optional TMDB collection display name (`belongs_to_collection.name`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional = nullable)]
    pub collection_name: Option<String>,
}

/// A movie or a series, as the request states it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum MediaKindDto {
    Movie,
    Series,
}

/// What part of the media is wanted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[ts(export)]
pub enum TargetDto {
    Movie,
    Episode { season: u32, episode: u32 },
    Season { season: u32 },
}

impl TryFrom<&MediaRefDto> for MediaRef {
    type Error = String;

    fn try_from(dto: &MediaRefDto) -> Result<Self, Self::Error> {
        let title = dto.title.trim();
        if title.is_empty() {
            return Err("title must not be empty".to_owned());
        }
        Ok(Self {
            kind: match dto.kind {
                MediaKindDto::Movie => MediaKind::Movie,
                MediaKindDto::Series => MediaKind::Series,
            },
            ids: ExternalIds {
                tmdb: dto.tmdb,
                tvdb: dto.tvdb,
                imdb: dto.imdb.clone(),
            },
            title: title.to_owned(),
            year: dto.year,
        })
    }
}

impl TryFrom<&TargetDto> for Target {
    type Error = String;

    fn try_from(dto: &TargetDto) -> Result<Self, Self::Error> {
        Ok(match dto {
            TargetDto::Movie => Self::Movie,
            TargetDto::Episode { season, episode } => {
                if *season == 0 {
                    return Err("season must be at least 1".to_owned());
                }
                if *episode == 0 {
                    return Err("episode must be at least 1".to_owned());
                }
                Self::Episode {
                    season: *season,
                    episode: *episode,
                }
            }
            TargetDto::Season { season } => {
                if *season == 0 {
                    return Err("season must be at least 1".to_owned());
                }
                Self::Season { season: *season }
            }
        })
    }
}

impl From<&Target> for TargetDto {
    fn from(target: &Target) -> Self {
        match target {
            Target::Movie => Self::Movie,
            Target::Episode { season, episode } => Self::Episode {
                season: *season,
                episode: *episode,
            },
            Target::Season { season } => Self::Season { season: *season },
        }
    }
}

/// Body of `POST /api/searches/{id}/grab`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, TS)]
#[ts(export)]
pub struct GrabRequest {
    /// The candidate to fetch, as the `candidates` event named it.
    pub candidate: String,
    /// Preferred path: `cached` or `torrent_client`. When absent, use the
    /// candidate's cache state. Ignored for non-torrent locators.
    pub path: Option<GrabPathDto>,
    /// Joins this grab to a batch (ADR 0017). A client-generated string,
    /// opaque to the server.
    #[serde(default)]
    pub batch_id: Option<String>,
    /// Display name of the batch. A name without a `batch_id` is refused.
    #[serde(default)]
    pub batch_name: Option<String>,
    /// Optional target override (e.g. grabbing a single episode out of a season pack).
    #[serde(default)]
    #[ts(optional)]
    pub target: Option<TargetDto>,
    /// Optional explicit torrent-relative file paths selected from a pack.
    #[serde(default)]
    #[ts(optional)]
    pub selected_files: Option<Vec<String>>,
}

/// Which plan path the user chose when both are available (A-M4-7).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum GrabPathDto {
    /// Try the debrid cache first, then fall back to the torrent client.
    Cached,
    /// Go straight to the torrent client, skipping the cache.
    TorrentClient,
}

/// Response of `POST /api/searches`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct SearchSessionDto {
    /// The id, also the topic key's suffix: subscribe to `search:<id>`.
    pub id: String,
    /// The topic to subscribe to on the WebSocket.
    pub topic: String,
    /// Media and target, as the session will search them.
    pub media: MediaRefDto,
    pub target: TargetDto,
    /// True when this response reused a finished session from the warm cache.
    #[serde(default)]
    pub cached: bool,
    /// True when this response attached to an already-running session.
    #[serde(default)]
    pub resumed: bool,
    /// Seconds elapsed since a cached session finished (`None` while running/fresh).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional = nullable)]
    pub cached_age_secs: Option<u32>,
}

/// Response of `GET /api/searches/{id}`: the session as it stands.
///
/// A snapshot for a reconnect whose replay was lost; the live view is the
/// events on `search:<id>`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct SearchStatusDto {
    pub id: String,
    /// `running`, `finished` or `cancelled`.
    pub state: SearchLifecycleDto,
    /// Every group in display order, best first.
    pub rows: Vec<SearchRowDto>,
    /// Where each source stands, keyed by source id.
    pub sources: Vec<SearchSourceStatusDto>,
}

/// Where a session stands in its life.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum SearchLifecycleDto {
    /// Sources are still being asked.
    Running,
    /// The fan-out completed (or the deadline passed); results stay readable
    /// for the session's retention.
    Finished,
    /// Cancelled by the user or by the no-subscriber grace period.
    Cancelled,
}

/// One source's state in a session, for the status snapshot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct SearchSourceStatusDto {
    pub source: String,
    /// `searching`, `done`, `timed_out` or `failed`.
    pub state: SearchSourceLifecycleDto,
    /// Row count, when the source finished.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub count: Option<usize>,
    /// The failure reason, when the source failed.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub message: Option<String>,
}

/// Where one source stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum SearchSourceLifecycleDto {
    Searching,
    Done,
    TimedOut,
    Failed,
}

/// Response of `POST /api/searches/{id}/grab`: the created acquisition.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct GrabResponse {
    /// The acquisition that was created (or already existed for the same
    /// thing, in which case `duplicate` is true).
    pub acquisition: super::acquisitions::AcquisitionDto,
    #[ts(type = "boolean")]
    pub duplicate: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_request_parses_from_json() {
        let body = serde_json::json!({
            "media": {
                "type": "series",
                "tmdb": 95396,
                "title": " Severance ",
                "year": 2022
            },
            "target": { "kind": "episode", "season": 2, "episode": 3 }
        });
        let request: StartSearchRequest = serde_json::from_value(body).unwrap();
        assert_eq!(
            request.target,
            TargetDto::Episode {
                season: 2,
                episode: 3
            }
        );
        let media = MediaRef::try_from(&request.media).unwrap();
        assert_eq!(media.title, "Severance");
        assert_eq!(media.ids.tmdb, Some(95396));
    }

    #[test]
    fn an_empty_title_or_a_zero_season_is_rejected() {
        let media = MediaRefDto {
            kind: MediaKindDto::Series,
            tmdb: None,
            tvdb: None,
            imdb: None,
            title: "   ".to_owned(),
            year: None,
            collection_id: None,
            collection_name: None,
        };
        assert_eq!(
            MediaRef::try_from(&media).unwrap_err(),
            "title must not be empty"
        );
        let target = TargetDto::Season { season: 0 };
        assert_eq!(
            Target::try_from(&target).unwrap_err(),
            "season must be at least 1"
        );
    }
}
