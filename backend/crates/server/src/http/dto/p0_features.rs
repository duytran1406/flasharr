//! DTOs for HolyArrs P0 endpoints: Push Alert tests (P0.2), TRaSH Guides & profile rules (P0.3),
//! and Outside Watchlists CRUD/sync (P0.5).

use flasharr_core::app::{
    embedded_arr::profiles::{CustomFormatClause, CustomFormatRule, ProfileRules},
    settings::{OutsideListEntry, OutsideListKind},
};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::events::ReleaseVerdictDto;

/// Response of `POST /api/alerts/:id/test` (P0.2).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct AlertTestResponseDto {
    pub ok: bool,
    pub provider: String,
    pub message: String,
}

/// Wire form of one specification clause inside a multi-clause [`CustomFormatRuleDto`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct CustomFormatClauseDto {
    pub pattern: String,
    #[serde(default)]
    pub negate: bool,
    #[serde(default)]
    pub required: bool,
}

impl From<&CustomFormatClause> for CustomFormatClauseDto {
    fn from(c: &CustomFormatClause) -> Self {
        Self {
            pattern: c.pattern.clone(),
            negate: c.negate,
            required: c.required,
        }
    }
}

impl From<CustomFormatClauseDto> for CustomFormatClause {
    fn from(dto: CustomFormatClauseDto) -> Self {
        Self {
            pattern: dto.pattern,
            negate: dto.negate,
            required: dto.required,
        }
    }
}

/// Wire form of one custom format regex rule inside a quality profile (P0.3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct CustomFormatRuleDto {
    pub id: String,
    pub name: String,
    pub pattern: String,
    #[serde(default)]
    pub negate: bool,
    #[serde(default)]
    pub required: bool,
    pub score: i32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub clauses: Option<Vec<CustomFormatClauseDto>>,
}

impl From<&CustomFormatRule> for CustomFormatRuleDto {
    fn from(r: &CustomFormatRule) -> Self {
        Self {
            id: r.id.clone(),
            name: r.name.clone(),
            pattern: r.pattern.clone(),
            negate: r.negate,
            required: r.required,
            score: r.score,
            clauses: (!r.clauses.is_empty())
                .then(|| r.clauses.iter().map(CustomFormatClauseDto::from).collect()),
        }
    }
}

impl From<CustomFormatRuleDto> for CustomFormatRule {
    fn from(dto: CustomFormatRuleDto) -> Self {
        Self {
            id: dto.id,
            name: dto.name,
            pattern: dto.pattern,
            negate: dto.negate,
            required: dto.required,
            score: dto.score,
            clauses: dto
                .clauses
                .unwrap_or_default()
                .into_iter()
                .map(Into::into)
                .collect(),
        }
    }
}

/// Wire form of `CustomFormatWeights` + `CustomFormatRule`s on a quality profile (P0.3).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ProfileScoringRulesDto {
    #[ts(type = "number")]
    pub id: i64,
    pub name: String,
    pub cutoff_quality: String,
    pub upgrade_allowed: bool,
    pub min_custom_score: i32,
    pub cutoff_custom_score: Option<i32>,
    pub viet_dub: i32,
    pub viet_sub: i32,
    pub dolby_vision: i32,
    pub hdr10_plus: i32,
    pub hdr: i32,
    pub av1: i32,
    pub hevc: i32,
    pub atmos: i32,
    pub custom_formats: Vec<CustomFormatRuleDto>,
}

impl ProfileScoringRulesDto {
    pub fn from_rules(id: i64, rules: &ProfileRules) -> Self {
        Self {
            id,
            name: rules.name.clone(),
            cutoff_quality: rules.cutoff_quality.as_str().to_owned(),
            upgrade_allowed: rules.upgrade_allowed,
            min_custom_score: rules.min_custom_score,
            cutoff_custom_score: rules.cutoff_custom_score,
            viet_dub: rules.custom_weights.viet_dub,
            viet_sub: rules.custom_weights.viet_sub,
            dolby_vision: rules.custom_weights.dolby_vision,
            hdr10_plus: rules.custom_weights.hdr10_plus,
            hdr: rules.custom_weights.hdr,
            av1: rules.custom_weights.av1,
            hevc: rules.custom_weights.hevc,
            atmos: rules.custom_weights.atmos,
            custom_formats: rules
                .custom_formats
                .iter()
                .map(CustomFormatRuleDto::from)
                .collect(),
        }
    }
}

/// Summary of one curated 1-click TRaSH Guides custom-format pack (P0.3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct TrashGuidePackDto {
    pub id: String,
    pub name: String,
    pub target_kind: String,
    pub description: String,
    pub rule_count: usize,
    pub rules: Vec<CustomFormatRuleDto>,
}

/// Request body of `POST /api/arr/config/quality-profiles/:id/trash-sync`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct TrashSyncRequestDto {
    #[serde(default)]
    pub pack_id: Option<String>,
    #[serde(default)]
    pub remote_url: Option<String>,
    #[serde(default)]
    pub score_override: Option<i32>,
}

/// Response of `POST /api/arr/config/quality-profiles/:id/trash-sync`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct TrashSyncResponseDto {
    pub applied_rules: usize,
    pub profile: ProfileScoringRulesDto,
}

/// Per-candidate verdict entry returned by `GET /api/searches/:id/verdicts` (P0.3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SearchRowVerdictEntryDto {
    pub row_id: String,
    pub verdict: ReleaseVerdictDto,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional, type = "number | null")]
    pub profile_id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub profile_name: Option<String>,
}

/// Query parameter for `GET /api/searches/:id/verdicts`.
#[derive(Debug, Clone, Default, Deserialize, TS)]
#[ts(export)]
pub struct SearchVerdictsQueryDto {
    #[serde(default)]
    #[ts(type = "number | null")]
    pub profile_id: Option<i64>,
    #[serde(default)]
    pub library: Option<String>,
}

/// Wire form of one Outside Watchlist subscription (`TMDB`, `Trakt`, `MDBList` — P0.5).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct OutsideListDto {
    #[ts(type = "number")]
    pub id: i64,
    pub name: String,
    pub kind: String,
    pub list_ref: String,
    pub media_kind: String,
    #[ts(type = "number")]
    pub root_folder_id: i64,
    #[ts(type = "number")]
    pub quality_profile_id: i64,
    pub monitor_scope: String,
    pub search_on_add: bool,
    pub sync_interval_hours: u32,
    pub enabled: bool,
    #[ts(type = "number | null")]
    pub last_synced_at: Option<i64>,
    pub last_sync_count: u32,
    pub last_error: Option<String>,
    #[serde(default)]
    pub has_api_key: bool,
}

impl From<&OutsideListEntry> for OutsideListDto {
    fn from(entry: &OutsideListEntry) -> Self {
        Self {
            id: entry.id,
            name: entry.name.clone(),
            kind: entry.kind.as_str().to_owned(),
            list_ref: entry.list_ref.clone(),
            media_kind: entry.media_kind.clone(),
            root_folder_id: entry.root_folder_id,
            quality_profile_id: entry.quality_profile_id,
            monitor_scope: entry.monitor_scope.clone(),
            search_on_add: entry.search_on_add,
            sync_interval_hours: entry.sync_interval_hours,
            enabled: entry.enabled,
            last_synced_at: entry.last_synced_at,
            last_sync_count: entry.last_sync_count,
            last_error: entry.last_error.clone(),
            has_api_key: false,
        }
    }
}

/// Create/update payload for `POST /api/arr/lists` and `PUT /api/arr/lists/:id`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct UpsertOutsideListRequestDto {
    pub name: String,
    pub kind: String,
    pub list_ref: String,
    pub media_kind: String,
    #[ts(type = "number")]
    pub root_folder_id: i64,
    #[ts(type = "number")]
    pub quality_profile_id: i64,
    #[serde(default = "default_monitor_scope")]
    pub monitor_scope: String,
    #[serde(default = "default_true")]
    pub search_on_add: bool,
    #[serde(default = "default_interval")]
    pub sync_interval_hours: u32,
    #[serde(default = "default_true")]
    pub enabled: bool,
    /// Optional provider Client ID / API key (e.g. Trakt Client ID or MDBList API key),
    /// stored encrypted in `SecretStore` (AES-256-GCM) and never echoed in GET responses.
    #[serde(default)]
    #[ts(optional)]
    pub api_key: Option<String>,
}

fn default_monitor_scope() -> String {
    "all".to_owned()
}
fn default_true() -> bool {
    true
}
fn default_interval() -> u32 {
    6
}

/// Response of `POST /api/arr/lists/:id/sync`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct OutsideListSyncResponseDto {
    pub list: OutsideListDto,
    pub fetched_items: usize,
    pub newly_added: u32,
    pub already_present: usize,
}

pub fn parse_outside_kind(raw: &str) -> Result<OutsideListKind, String> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "tmdb_list" | "tmdb" => Ok(OutsideListKind::TmdbList),
        "trakt_list" | "trakt" => Ok(OutsideListKind::TraktList),
        "mdblist" => Ok(OutsideListKind::Mdblist),
        other => Err(format!(
            "Unknown watchlist kind '{other}'. Expected tmdb_list, trakt_list, or mdblist."
        )),
    }
}
