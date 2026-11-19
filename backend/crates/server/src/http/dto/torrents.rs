//! Wire types for the M6 torrent manager API.
//!
//! Every type here derives `ts_rs::TS` with `#[ts(export)]`; running the server
//! tests writes the TypeScript definitions into the frontend.

use std::collections::HashMap;

use flasharr_core::{
    app::torrents::{
        Facets, Filter, Sort, SortDir, SortKey, TextField, TextFilter, TorrentRow, DEFAULT_LIMIT,
        MAX_LIMIT,
    },
    domain::ids::ClientId,
};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

// ---- list query ------------------------------------------------------------

/// Query parameters for `GET /api/torrents`.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct TorrentListQuery {
    pub sort: Option<String>,
    pub order: Option<String>,
    /// Page size. Default 50, hard cap 200.
    pub limit: Option<u32>,
    /// Offset into the filtered+sorted set.
    pub offset: Option<u32>,
    /// State filter (OR within, AND across facets).
    #[serde(default)]
    pub state: Vec<String>,
    #[serde(default)]
    pub category: Vec<String>,
    #[serde(default)]
    pub tag: Vec<String>,
    #[serde(default)]
    pub tracker: Vec<String>,
    #[serde(default)]
    pub instance: Vec<String>,
    /// Free-text search.
    pub text: Option<String>,
    /// Which field the text searches. Default `name`.
    pub text_field: Option<String>,
}

impl TorrentListQuery {
    /// Converts the query into the core `Filter`, `Sort` and window triple.
    ///
    /// Returns an error string (for a 400 response) when a sort key or text
    /// field is unknown — a typo must not silently reorder the table.
    pub fn into_query(self) -> Result<(Filter, Sort, usize, usize), String> {
        let sort_key = match self.sort.as_deref() {
            None | Some("added_on") => SortKey::AddedOn,
            Some("name") => SortKey::Name,
            Some("size") => SortKey::Size,
            Some("progress") => SortKey::Progress,
            Some("dlspeed") => SortKey::DlSpeed,
            Some("upspeed") => SortKey::UlSpeed,
            Some("eta") => SortKey::Eta,
            Some("state") => SortKey::State,
            Some("category") => SortKey::Category,
            Some("completed_on") => SortKey::CompletedOn,
            Some("downloaded") => SortKey::Downloaded,
            Some("amount_left") => SortKey::AmountLeft,
            Some("seeds") => SortKey::Seeds,
            Some("leeches") => SortKey::Leechs,
            Some("tag") => SortKey::Tag,
            Some("save_path") => SortKey::SavePath,
            Some("tracker") => SortKey::Tracker,
            Some(other) => return Err(format!("unknown sort key: {other}")),
        };
        let sort_dir = match self.order.as_deref() {
            None | Some("desc") => SortDir::Desc,
            Some("asc") => SortDir::Asc,
            Some(other) => return Err(format!("unknown order: {other}")),
        };
        let text_field = match self.text_field.as_deref() {
            None | Some("name") => TextField::Name,
            Some("save_path") => TextField::SavePath,
            Some("hash") | Some("hash_v1") => TextField::InfoHash,
            Some("hash_v2") => TextField::InfoHash, // v2 not available; treat as v1
            Some(other) => return Err(format!("unknown text_field: {other}")),
        };
        let text = self.text.filter(|s| !s.is_empty()).map(|query| TextFilter {
            field: text_field,
            query,
        });
        let instance_ids: Result<Vec<ClientId>, String> = self
            .instance
            .into_iter()
            .map(|s| ClientId::new(&s).map_err(|_| format!("unknown instance id: {s}")))
            .collect();
        let instance_ids = instance_ids?;
        let filter = Filter {
            states: self.state,
            categories: self.category,
            tags: self.tag,
            tracker_hosts: self.tracker,
            instance_ids,
            text,
        };
        let limit = self
            .limit
            .unwrap_or(DEFAULT_LIMIT as u32)
            .min(MAX_LIMIT as u32) as usize;
        let offset = self.offset.unwrap_or(0) as usize;
        Ok((
            filter,
            Sort {
                key: sort_key,
                dir: sort_dir,
            },
            offset,
            limit,
        ))
    }
}

// ---- list response ---------------------------------------------------------

/// One row in the torrent list response.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct TorrentRowDto {
    pub instance_id: String,
    pub hash: String,
    pub name: String,
    pub size: i64,
    pub progress: f64,
    pub dlspeed: i64,
    pub upspeed: i64,
    pub eta: i64,
    pub state: String,
    pub category: String,
    pub tags: Vec<String>,
    pub tracker_host: Option<String>,
    pub save_path: String,
    pub content_path: String,
    pub downloaded: i64,
    pub amount_left: i64,
    pub num_seeds: i64,
    pub num_leechs: i64,
    #[ts(type = "number")]
    pub added_on: i64,
    #[ts(type = "number")]
    pub completion_on: i64,
}

impl From<TorrentRow> for TorrentRowDto {
    fn from(row: TorrentRow) -> Self {
        Self {
            instance_id: row.instance_id.to_string(),
            hash: row.hash,
            name: row.name,
            size: row.size,
            progress: row.progress,
            dlspeed: row.dlspeed,
            upspeed: row.upspeed,
            eta: row.eta,
            state: row.state,
            category: row.category,
            tags: row.tags,
            tracker_host: row.tracker_host,
            save_path: row.save_path,
            content_path: row.content_path,
            downloaded: row.downloaded,
            amount_left: row.amount_left,
            num_seeds: row.num_seeds,
            num_leechs: row.num_leechs,
            added_on: row.added_on,
            completion_on: row.completion_on,
        }
    }
}

/// One facet value with its count.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct FacetValueDto {
    pub value: String,
    #[ts(type = "number")]
    pub count: usize,
}

/// One instance facet value with its count and health info.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct InstanceFacetDto {
    pub value: String,
    #[ts(type = "number")]
    pub count: usize,
    pub healthy: bool,
    pub message: String,
    pub dl_speed: i64,
    pub ul_speed: i64,
    pub connection_status: String,
}

/// The facets block in the list response.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct FacetsDto {
    pub states: Vec<FacetValueDto>,
    pub categories: Vec<FacetValueDto>,
    pub tags: Vec<FacetValueDto>,
    pub trackers: Vec<FacetValueDto>,
    pub instances: Vec<InstanceFacetDto>,
    #[ts(type = "number")]
    pub total: usize,
}

impl FacetsDto {
    /// Builds from core `Facets`, enriched with instance health data.
    pub fn from_core(
        facets: Facets,
        instance_health: &HashMap<String, InstanceHealthInfo>,
    ) -> Self {
        let mut states: Vec<FacetValueDto> = facets
            .states
            .into_iter()
            .map(|(value, count)| FacetValueDto { value, count })
            .collect();
        states.sort_by(|a, b| a.value.cmp(&b.value));

        let mut categories: Vec<FacetValueDto> = facets
            .categories
            .into_iter()
            .map(|(value, count)| FacetValueDto { value, count })
            .collect();
        categories.sort_by(|a, b| a.value.cmp(&b.value));

        let mut tags: Vec<FacetValueDto> = facets
            .tags
            .into_iter()
            .map(|(value, count)| FacetValueDto { value, count })
            .collect();
        tags.sort_by(|a, b| a.count.cmp(&b.count).reverse().then(a.value.cmp(&b.value)));

        let mut trackers: Vec<FacetValueDto> = facets
            .trackers
            .into_iter()
            .map(|(value, count)| FacetValueDto { value, count })
            .collect();
        trackers.sort_by(|a, b| a.count.cmp(&b.count).reverse().then(a.value.cmp(&b.value)));

        let instances: Vec<InstanceFacetDto> = facets
            .instances
            .into_iter()
            .map(|(id, count)| {
                let key = id.to_string();
                let health = instance_health.get(&key);
                InstanceFacetDto {
                    value: key,
                    count,
                    healthy: health.map(|h| h.healthy).unwrap_or(false),
                    message: health.map(|h| h.message.clone()).unwrap_or_default(),
                    dl_speed: health.map(|h| h.dl_speed).unwrap_or(0),
                    ul_speed: health.map(|h| h.ul_speed).unwrap_or(0),
                    connection_status: health
                        .map(|h| h.connection_status.clone())
                        .unwrap_or_default(),
                }
            })
            .collect();

        Self {
            states,
            categories,
            tags,
            trackers,
            instances,
            total: facets.total,
        }
    }
}

/// Per-instance health and transfer info for the facets block.
#[derive(Debug, Clone)]
pub struct InstanceHealthInfo {
    pub healthy: bool,
    pub message: String,
    pub dl_speed: i64,
    pub ul_speed: i64,
    pub connection_status: String,
}

/// Body of `GET /api/torrents`.
#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct TorrentListResponse {
    pub items: Vec<TorrentRowDto>,
    #[ts(type = "number")]
    pub total: usize,
    pub facets: FacetsDto,
}

// ---- detail response -------------------------------------------------------

/// Body of `GET /api/torrents/:instance/:hash`.
#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct TorrentDetailResponse {
    pub torrent: TorrentRowDto,
}

// ---- actions ---------------------------------------------------------------

/// Body of `POST /api/torrents/actions`.
#[derive(Debug, Deserialize, TS)]
#[ts(export)]
pub struct ActionRequest {
    pub action: String,
    /// Explicit list of hashes to act on.
    pub hashes: Option<Vec<String>>,
    /// Filter to resolve into hashes at call time (when `hashes` is absent).
    pub filter: Option<TorrentListQuery>,
    /// For `delete`.
    pub delete_files: Option<bool>,
    /// For `set_category`.
    pub category: Option<String>,
    /// For `set_tags`.
    pub tags: Option<Vec<String>>,
}

/// One hash that could not be acted on, with a reason.
#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct SkippedItem {
    pub hash: String,
    pub reason: String,
}

/// One hash whose action call failed.
#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct ErrorItem {
    pub hash: String,
    pub code: String,
    pub message: String,
}

/// Body of the action response.
#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct ActionResponse {
    #[ts(type = "number")]
    pub applied: usize,
    pub skipped: Vec<SkippedItem>,
    pub errors: Vec<ErrorItem>,
}

// ---- add -------------------------------------------------------------------

/// Body of `POST /api/torrents` (JSON part when the source is a magnet).
#[derive(Debug, Deserialize, TS)]
#[ts(export)]
pub struct AddRequest {
    /// Magnet URI.
    pub magnet: String,
    /// Instance id. Defaults to the first configured instance.
    pub instance: Option<String>,
    pub category: Option<String>,
    pub tags: Option<String>,
    pub save_path: Option<String>,
}

/// Body of the add response.
#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct AddResponse {
    pub hash: String,
    pub name: String,
}

// ---- instances -------------------------------------------------------------

/// One qBittorrent instance for `GET /api/torrents/instances`.
#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct InstanceDto {
    pub id: String,
    pub name: String,
    pub healthy: bool,
    pub message: String,
    pub dl_speed: i64,
    pub ul_speed: i64,
    pub connection_status: String,
}

// ---- inspector sub-resources -----------------------------------------------

/// One file for `GET /api/torrents/:instance/:hash/files`.
#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct TorrentFileDto {
    #[ts(type = "number")]
    pub index: i64,
    pub name: String,
    pub size: i64,
    pub progress: f64,
    pub priority: i8,
    pub availability: f64,
}

/// One tracker for `GET /api/torrents/:instance/:hash/trackers`.
#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct TrackerDto {
    pub url: String,
    pub status: i64,
    pub msg: String,
    #[ts(type = "number")]
    pub tier: i64,
    #[ts(type = "number")]
    pub num_peers: i64,
    #[ts(type = "number")]
    pub num_seeds: i64,
    #[ts(type = "number")]
    pub num_leeches: i64,
    #[ts(type = "number")]
    pub num_downloaded: i64,
}

/// One peer for `GET /api/torrents/:instance/:hash/peers`.
#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct PeerDto {
    pub ip: String,
    #[ts(type = "number")]
    pub port: i64,
    pub country: String,
    pub country_code: String,
    pub client: String,
    pub progress: f64,
    pub dl_speed: i64,
    pub up_speed: i64,
    pub downloaded: i64,
    pub uploaded: i64,
    pub relevance: f64,
    pub flags: String,
}

// ---- realtime view frames (M6-4) -------------------------------------------

/// The payload of one `torrent_view` frame: what changed inside the window the
/// client has open.
///
/// With `reset`, the client replaces its whole window with `changed`. Without
/// it, it upserts `changed` by key and drops `removed`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ViewFrameDto {
    pub changed: Vec<TorrentRowDto>,
    /// Row keys (`instance:hash`) that left the window.
    pub removed: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub facets: Option<FacetsDto>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional, type = "number")]
    pub total: Option<usize>,
    pub reset: bool,
}
