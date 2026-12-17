//! The wire form of domain events, for the WebSocket feed.
//!
//! Core types do not derive `ts_rs::TS` (`adr/0004`), so these mirror them. The
//! mirror serialises to exactly the same JSON as the core type; a test checks it.

use flasharr_core::domain::{
    acquisition::AcquisitionState,
    event::{DomainEvent, Progress},
    ids::CandidateId,
    release::{CacheState, Coverage},
    search::{ReleaseVerdict, SearchRow, TraitScore},
};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Where an acquisition stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum AcquisitionStateDto {
    Queued,
    Resolving,
    Downloading,
    Placing,
    Importing,
    Completed,
    Paused,
    Waiting,
    Failed,
    Cancelled,
}

impl From<AcquisitionState> for AcquisitionStateDto {
    fn from(state: AcquisitionState) -> Self {
        match state {
            AcquisitionState::Queued => Self::Queued,
            AcquisitionState::Resolving => Self::Resolving,
            AcquisitionState::Downloading => Self::Downloading,
            AcquisitionState::Placing => Self::Placing,
            AcquisitionState::Importing => Self::Importing,
            AcquisitionState::Completed => Self::Completed,
            AcquisitionState::Paused => Self::Paused,
            AcquisitionState::Waiting => Self::Waiting,
            AcquisitionState::Failed => Self::Failed,
            AcquisitionState::Cancelled => Self::Cancelled,
        }
    }
}

/// Transfer progress of one acquisition.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ProgressDto {
    #[ts(type = "number")]
    pub done_bytes: u64,
    #[ts(type = "number | null")]
    pub total_bytes: Option<u64>,
    /// Current speed, over a short recent window.
    #[ts(type = "number")]
    pub bytes_per_sec: u64,
}

impl From<Progress> for ProgressDto {
    fn from(progress: Progress) -> Self {
        Self {
            done_bytes: progress.done_bytes,
            total_bytes: progress.total_bytes,
            bytes_per_sec: progress.bytes_per_sec,
        }
    }
}

/// What a release covers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[ts(export)]
pub enum CoverageDto {
    Movie,
    Episodes { season: u32, episodes: Vec<u32> },
    SeasonPack { season: u32 },
    MultiSeason { seasons: Vec<u32> },
    Unknown,
}

impl From<&Coverage> for CoverageDto {
    fn from(coverage: &Coverage) -> Self {
        match coverage {
            Coverage::Movie => Self::Movie,
            Coverage::Episodes { season, episodes } => Self::Episodes {
                season: *season,
                episodes: episodes.clone(),
            },
            Coverage::SeasonPack { season } => Self::SeasonPack { season: *season },
            Coverage::MultiSeason { seasons } => Self::MultiSeason {
                seasons: seasons.clone(),
            },
            Coverage::Unknown => Self::Unknown,
        }
    }
}

/// Whether a debrid service already holds a torrent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[ts(export)]
pub enum CacheStateDto {
    Unknown,
    Cached { provider: String },
    NotCached,
}

impl From<&CacheState> for CacheStateDto {
    fn from(cache: &CacheState) -> Self {
        match cache {
            CacheState::Unknown => Self::Unknown,
            CacheState::Cached { provider } => Self::Cached {
                provider: provider.to_string(),
            },
            CacheState::NotCached => Self::NotCached,
        }
    }
}

/// One matched trait / custom-format point contribution in an explainable verdict.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct TraitScoreDto {
    pub label: String,
    #[ts(type = "number")]
    pub points: i32,
}

impl From<&TraitScore> for TraitScoreDto {
    fn from(score: &TraitScore) -> Self {
        Self {
            label: score.label.clone(),
            points: score.points,
        }
    }
}

/// Explainable release verdict ("Why Chosen / Why Rejected" — ADR 0020 P0.3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ReleaseVerdictDto {
    pub accepted: bool,
    #[ts(type = "number")]
    pub total_score: i32,
    pub quality_rung: Option<String>,
    pub source_tier: String,
    pub matched_traits: Vec<TraitScoreDto>,
    pub rejection_reasons: Vec<String>,
}

impl From<&ReleaseVerdict> for ReleaseVerdictDto {
    fn from(v: &ReleaseVerdict) -> Self {
        Self {
            accepted: v.accepted,
            total_score: v.total_score,
            quality_rung: v.quality_rung.clone(),
            source_tier: v.source_tier.clone(),
            matched_traits: v.matched_traits.iter().map(TraitScoreDto::from).collect(),
            rejection_reasons: v.rejection_reasons.clone(),
        }
    }
}

/// One release in the result list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SearchRowDto {
    pub id: String,
    pub name: String,
    pub coverage: CoverageDto,
    #[ts(type = "number")]
    pub quality: i32,
    #[ts(type = "number | null")]
    pub size_bytes: Option<u64>,
    #[ts(type = "number | null")]
    pub seeders: Option<u32>,
    pub cache: CacheStateDto,
    pub candidates: Vec<String>,
    pub sources: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub verdict: Option<ReleaseVerdictDto>,
}

impl From<&SearchRow> for SearchRowDto {
    fn from(row: &SearchRow) -> Self {
        Self {
            id: row.id.to_string(),
            name: row.name.clone(),
            coverage: (&row.coverage).into(),
            quality: row.quality,
            size_bytes: row.size_bytes,
            seeders: row.seeders,
            cache: (&row.cache).into(),
            candidates: row.candidates.iter().map(ToString::to_string).collect(),
            sources: row.sources.clone(),
            verdict: row.verdict.as_ref().map(ReleaseVerdictDto::from),
        }
    }
}

/// Where one new candidate goes in the display order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SearchPlacementDto {
    #[ts(type = "number")]
    pub index: usize,
    pub candidate: String,
}

impl From<&(usize, CandidateId)> for SearchPlacementDto {
    fn from((index, candidate): &(usize, CandidateId)) -> Self {
        Self {
            index: *index,
            candidate: candidate.to_string(),
        }
    }
}

/// The cache answer of one candidate.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct CacheUpdateDto {
    pub candidate: String,
    pub cache: CacheStateDto,
}

/// Something that happened, as sent to the browser.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[ts(export)]
pub enum EventDto {
    AcquisitionChanged {
        id: String,
        state: AcquisitionStateDto,
        progress: Option<ProgressDto>,
        step_index: usize,
        step_total: usize,
        fallback_reason: Option<String>,
    },
    AcquisitionRemoved {
        id: String,
    },
    SettingsChanged {
        section: String,
    },
    ProviderStatusChanged {
        instance: String,
        healthy: bool,
        message: String,
    },
    SearchSourceStarted {
        search: String,
        source: String,
        label: String,
    },
    SearchCandidates {
        search: String,
        source: String,
        rows: Vec<SearchRowDto>,
        placements: Vec<SearchPlacementDto>,
    },
    SearchSourceFinished {
        search: String,
        source: String,
        #[ts(type = "number")]
        count: usize,
    },
    SearchSourceFailed {
        search: String,
        source: String,
        message: String,
    },
    SearchCacheUpdated {
        search: String,
        updates: Vec<CacheUpdateDto>,
    },
    SearchDone {
        search: String,
        #[ts(type = "number")]
        total: usize,
    },
}

impl From<&DomainEvent> for EventDto {
    fn from(event: &DomainEvent) -> Self {
        match event {
            DomainEvent::AcquisitionChanged { .. }
            | DomainEvent::AcquisitionRemoved { .. }
            | DomainEvent::SettingsChanged { .. }
            | DomainEvent::ProviderStatusChanged { .. } => acquisition_or_settings_event(event),
            _ => search_event(event),
        }
    }
}

fn acquisition_or_settings_event(event: &DomainEvent) -> EventDto {
    match event {
        DomainEvent::AcquisitionChanged {
            id,
            state,
            progress,
            step_index,
            step_total,
            fallback_reason,
        } => EventDto::AcquisitionChanged {
            id: id.to_string(),
            state: (*state).into(),
            progress: progress.map(Into::into),
            step_index: *step_index,
            step_total: *step_total,
            fallback_reason: fallback_reason
                .as_deref()
                .map(super::acquisitions::scrub_message),
        },
        DomainEvent::AcquisitionRemoved { id } => {
            EventDto::AcquisitionRemoved { id: id.to_string() }
        }
        DomainEvent::SettingsChanged { section } => EventDto::SettingsChanged {
            section: section.clone(),
        },
        DomainEvent::ProviderStatusChanged {
            instance,
            healthy,
            message,
        } => EventDto::ProviderStatusChanged {
            instance: instance.clone(),
            healthy: *healthy,
            message: message.clone(),
        },
        _ => search_event(event),
    }
}

fn search_event(event: &DomainEvent) -> EventDto {
    match event {
        DomainEvent::SearchSourceStarted {
            search,
            source,
            label,
        } => EventDto::SearchSourceStarted {
            search: search.to_string(),
            source: source.to_string(),
            label: label.clone(),
        },
        DomainEvent::SearchCandidates {
            search,
            source,
            rows,
            placements,
        } => EventDto::SearchCandidates {
            search: search.to_string(),
            source: source.to_string(),
            rows: rows.iter().map(SearchRowDto::from).collect(),
            placements: placements.iter().map(SearchPlacementDto::from).collect(),
        },
        DomainEvent::SearchSourceFinished {
            search,
            source,
            count,
        } => EventDto::SearchSourceFinished {
            search: search.to_string(),
            source: source.to_string(),
            count: *count,
        },
        DomainEvent::SearchSourceFailed {
            search,
            source,
            message,
        } => EventDto::SearchSourceFailed {
            search: search.to_string(),
            source: source.to_string(),
            message: message.clone(),
        },
        DomainEvent::SearchCacheUpdated { search, updates } => EventDto::SearchCacheUpdated {
            search: search.to_string(),
            updates: updates
                .iter()
                .map(|(candidate, cache)| CacheUpdateDto {
                    candidate: candidate.to_string(),
                    cache: cache.into(),
                })
                .collect(),
        },
        DomainEvent::SearchDone { search, total } => EventDto::SearchDone {
            search: search.to_string(),
            total: *total,
        },
        _ => acquisition_or_settings_event(event),
    }
}

#[cfg(test)]
mod tests {
    use flasharr_core::domain::ids::AcquisitionId;

    use super::*;

    fn every_variant() -> Vec<DomainEvent> {
        let id = AcquisitionId::new("a1").unwrap();
        let progress = Progress {
            done_bytes: 10,
            total_bytes: Some(100),
            bytes_per_sec: 5,
        };
        let mut events: Vec<DomainEvent> = AcquisitionState::ALL
            .iter()
            .map(|state| DomainEvent::AcquisitionChanged {
                id: id.clone(),
                state: *state,
                progress: Some(progress),
                step_index: 0,
                step_total: 1,
                fallback_reason: None,
            })
            .collect();
        events.push(DomainEvent::AcquisitionChanged {
            id: id.clone(),
            state: AcquisitionState::Queued,
            progress: None,
            step_index: 0,
            step_total: 1,
            fallback_reason: None,
        });
        events.push(DomainEvent::AcquisitionRemoved { id });
        events.push(DomainEvent::SettingsChanged {
            section: "general".into(),
        });
        events.push(DomainEvent::ProviderStatusChanged {
            instance: "qbit-1".into(),
            healthy: false,
            message: "down".into(),
        });
        events
    }

    #[test]
    fn every_domain_event_converts_to_identical_json() {
        for event in every_variant() {
            let core = serde_json::to_value(&event).unwrap();
            let dto = serde_json::to_value(EventDto::from(&event)).unwrap();
            assert_eq!(core, dto, "{event:?}");
        }
    }
}
