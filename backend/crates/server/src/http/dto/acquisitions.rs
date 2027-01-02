//! Wire types of the acquisitions API (`adr/0004`, `adr/0005`).
//!
//! A response never carries a direct link, a locator URL or a path on the server:
//! the source shows only scheme and host, and an error message has any URL in it
//! cut down the same way, because a message could quote one.

use flasharr_core::{
    app::registry::Registry,
    domain::{
        acquisition::{
            Acquisition, AcquisitionFile, AcquisitionFileState, AcquisitionFileTracking,
            AcquisitionState, Origin,
        },
        event::Progress,
        locator::{Locator, SensitiveUrl},
        media::{MediaKind, MediaRef},
        plan::{Executor, Transport},
        CoreError, ErrorClass,
    },
};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::{
    events::AcquisitionStateDto,
    searches::{MediaKindDto, MediaRefDto, TargetDto},
};
use crate::http::error::ErrorCode;

/// The longest error message sent to the browser, in characters.
const MAX_MESSAGE_CHARS: usize = 300;

/// Computes estimated seconds remaining (`remaining_bytes / speed_bps`) when
/// `speed_bps > 0` and `total_bytes > downloaded_bytes`.
pub fn compute_eta_seconds(
    downloaded_bytes: u64,
    total_bytes: Option<u64>,
    speed_bps: u64,
) -> Option<u64> {
    let total = total_bytes?;
    if speed_bps == 0 || total <= downloaded_bytes {
        return None;
    }
    Some((total - downloaded_bytes) / speed_bps)
}

fn media_kind_dto(kind: MediaKind) -> MediaKindDto {
    match kind {
        MediaKind::Movie => MediaKindDto::Movie,
        MediaKind::Series => MediaKindDto::Series,
    }
}

fn media_ref_dto(
    media: &MediaRef,
    batch_id: Option<&str>,
    batch_name: Option<&str>,
) -> MediaRefDto {
    let (collection_id, collection_name) = extract_collection_from_batch(batch_id, batch_name);
    MediaRefDto {
        kind: media_kind_dto(media.kind),
        tmdb: media.ids.tmdb,
        tvdb: media.ids.tvdb,
        imdb: media.ids.imdb.clone(),
        title: media.title.clone(),
        year: media.year,
        collection_id,
        collection_name,
    }
}

fn extract_collection_from_batch(
    batch_id: Option<&str>,
    batch_name: Option<&str>,
) -> (Option<u32>, Option<String>) {
    let Some(bid) = batch_id else {
        return (None, None);
    };
    if let Some(raw_id) = bid.strip_prefix("media:collection:") {
        let cid = raw_id.parse::<u32>().ok().filter(|id| *id > 0);
        let cname = batch_name
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned);
        return (cid, cname);
    }
    if bid.starts_with("media:collection-title:") {
        let cname = batch_name
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned);
        return (None, cname);
    }
    (None, None)
}

/// Who asked for an acquisition.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum OriginDto {
    Ui,
    Sonarr,
    Radarr,
}

impl From<Origin> for OriginDto {
    fn from(origin: Origin) -> Self {
        match origin {
            Origin::Ui => Self::Ui,
            Origin::Sonarr => Self::Sonarr,
            Origin::Radarr => Self::Radarr,
        }
    }
}

impl From<OriginDto> for Origin {
    fn from(origin: OriginDto) -> Self {
        match origin {
            OriginDto::Ui => Origin::Ui,
            OriginDto::Sonarr => Origin::Sonarr,
            OriginDto::Radarr => Origin::Radarr,
        }
    }
}

/// What kind of thing is being fetched.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum SourceKindDto {
    HostedFile,
    HostedFolder,
    Torrent,
    DebridItem,
}

/// Where an acquisition comes from, without anything that could be a credential.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SourceDto {
    pub kind: SourceKindDto,
    /// `https://host/…` for a link, the info hash for a torrent.
    pub display: String,
}

fn source_of(locator: &Locator) -> SourceDto {
    match locator {
        Locator::HostedFile { url } => SourceDto {
            kind: SourceKindDto::HostedFile,
            display: url.redacted(),
        },
        Locator::HostedFolder { url } => SourceDto {
            kind: SourceKindDto::HostedFolder,
            display: url.redacted(),
        },
        Locator::Torrent { info_hash, .. } => SourceDto {
            kind: SourceKindDto::Torrent,
            display: info_hash
                .as_ref()
                .map_or_else(|| "torrent".to_owned(), ToString::to_string),
        },
        Locator::DebridItem { .. } => SourceDto {
            kind: SourceKindDto::DebridItem,
            display: "item on a debrid service".to_owned(),
        },
        Locator::Stream { url, .. } => SourceDto {
            kind: SourceKindDto::HostedFile,
            display: url.redacted(),
        },
    }
}

fn debrid_label_from_hosted_url(
    url: &flasharr_core::domain::locator::SensitiveUrl,
) -> Option<&'static str> {
    let raw = url.expose().trim();
    let after_scheme = raw.split_once("://").map_or(raw, |(_, rest)| rest);
    let (authority, path_and_more) = after_scheme
        .split_once('/')
        .map_or((after_scheme, ""), |(h, p)| (h, p));
    let host = authority
        .rsplit('@')
        .next()
        .unwrap_or(authority)
        .split(':')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    let path = path_and_more
        .split(['?', '#'])
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();

    if host.contains("torbox.") || path.contains("torbox/") {
        return Some("TorBox");
    }
    if host.contains("real-debrid.")
        || path.contains("realdebrid/")
        || path.contains("real-debrid/")
    {
        return Some("Real-Debrid");
    }
    if host.contains("alldebrid.") || path.contains("alldebrid/") {
        return Some("AllDebrid");
    }
    if host.contains("premiumize.") || path.contains("premiumize/") {
        return Some("Premiumize");
    }
    if host.contains("debrid-link.")
        || path.contains("debridlink/")
        || path.contains("debrid-link/")
    {
        return Some("Debrid-Link");
    }
    if host.contains("easydebrid.") || path.contains("easydebrid/") {
        return Some("EasyDebrid");
    }
    if host.contains("offcloud.") || path.contains("offcloud/") {
        return Some("Offcloud");
    }
    let is_stremio_debrid_addon = (host.contains("torrentio.") && path.contains("resolve/"))
        || (host.contains("comet.") && path.contains("playback/"))
        || (host.contains("jackettio.")
            && (path.contains("download/") || path.contains("playback/")))
        || (host.contains("mediafusion.") && path.contains("streaming_provider/"))
        || (host.contains("stremthru.")
            && (path.contains("playback/") || path.contains("stremio/torz/")))
        || host.contains("debridio.");
    is_stremio_debrid_addon.then_some("Debrid")
}

fn active_source_of(acquisition: &Acquisition) -> SourceDto {
    match &acquisition.locator {
        Locator::Torrent { info_hash, .. } => {
            if matches!(
                acquisition.plan.current().map(|step| &step.executor),
                Some(Executor::Engine {
                    transport: Transport::Http,
                    ..
                })
            ) {
                return SourceDto {
                    kind: SourceKindDto::DebridItem,
                    display: info_hash
                        .as_ref()
                        .map_or_else(|| "debrid".to_owned(), ToString::to_string),
                };
            }
        }
        Locator::HostedFile { url } if debrid_label_from_hosted_url(url).is_some() => {
            return SourceDto {
                kind: SourceKindDto::DebridItem,
                display: url.redacted(),
            };
        }
        _ => {}
    }
    source_of(&acquisition.locator)
}

fn canonical_plugin_label(plugin: &str) -> Option<&'static str> {
    match plugin.trim().to_ascii_lowercase().as_str() {
        "torbox" => Some("TorBox"),
        "realdebrid" | "real-debrid" | "real_debrid" => Some("Real-Debrid"),
        "alldebrid" | "all-debrid" | "all_debrid" => Some("AllDebrid"),
        "premiumize" => Some("Premiumize"),
        "debridlink" | "debrid-link" | "debrid_link" => Some("Debrid-Link"),
        "fshare" => Some("Fshare"),
        "http-host" | "http_host" => Some("Direct HTTP"),
        _ => None,
    }
}

fn infer_provider_from_id(raw_id: &str) -> Option<&'static str> {
    let lower = raw_id.trim().to_ascii_lowercase();
    if lower.contains("torbox") {
        Some("TorBox")
    } else if lower.contains("realdebrid") || lower.contains("real-debrid") {
        Some("Real-Debrid")
    } else if lower.contains("alldebrid") || lower.contains("all-debrid") {
        Some("AllDebrid")
    } else if lower.contains("premiumize") {
        Some("Premiumize")
    } else if lower.contains("fshare") {
        Some("Fshare")
    } else {
        None
    }
}

fn registry_provider_label(registry: Option<&Registry>, provider_id: &str) -> Option<String> {
    let registry = registry?;
    let live = registry.instance(provider_id)?;
    if let Some(label) = canonical_plugin_label(&live.plugin) {
        return Some(label.to_owned());
    }
    if let Ok(descriptor) = registry.descriptor(&live.plugin) {
        return Some(descriptor.name.to_owned());
    }
    None
}

fn transport_and_provider_of(
    acquisition: &Acquisition,
    registry: Option<&Registry>,
) -> (Option<String>, Option<String>) {
    match acquisition.plan.current().map(|step| &step.executor) {
        Some(Executor::Engine {
            resolver,
            transport: Transport::NativeTorrent,
            ..
        }) => {
            let _ = resolver;
            (
                Some("bittorrent".to_owned()),
                Some("Embedded BitTorrent".to_owned()),
            )
        }
        Some(Executor::External { client }) => (
            Some("bittorrent".to_owned()),
            Some(
                infer_provider_from_id(client.as_str())
                    .unwrap_or("External Torrent Client")
                    .to_owned(),
            ),
        ),
        Some(Executor::Engine {
            resolver,
            transport: Transport::Http,
            ..
        }) => {
            if let Locator::Stream { is_hls, .. } = &acquisition.locator {
                let label = if *is_hls {
                    "HLS Stream"
                } else {
                    "Direct Stream"
                };
                return (Some("stream".to_owned()), Some(label.to_owned()));
            }
            let hosted_debrid = match &acquisition.locator {
                Locator::HostedFile { url } => debrid_label_from_hosted_url(url),
                _ => None,
            };
            let is_debrid = hosted_debrid.is_some()
                || matches!(
                    acquisition.locator,
                    Locator::Torrent { .. } | Locator::DebridItem { .. }
                );
            let transport = if is_debrid { "debrid_http" } else { "http" };
            let label = hosted_debrid
                .map(str::to_owned)
                .or_else(|| registry_provider_label(registry, resolver.as_str()))
                .or_else(|| infer_provider_from_id(resolver.as_str()).map(str::to_owned))
                .or_else(|| match &acquisition.locator {
                    Locator::HostedFile { url } | Locator::HostedFolder { url } => {
                        let redacted = url.redacted().to_ascii_lowercase();
                        if redacted.contains("fshare.") {
                            Some("Fshare".to_owned())
                        } else {
                            Some("Direct HTTP".to_owned())
                        }
                    }
                    Locator::Torrent { .. } | Locator::DebridItem { .. } => {
                        Some("Debrid".to_owned())
                    }
                    Locator::Stream { is_hls, .. } => Some(if *is_hls {
                        "HLS Stream".to_owned()
                    } else {
                        "Direct Stream".to_owned()
                    }),
                });
            (Some(transport.to_owned()), label)
        }
        None => match &acquisition.locator {
            Locator::Torrent { .. } => (
                Some("bittorrent".to_owned()),
                Some("Embedded BitTorrent".to_owned()),
            ),
            Locator::DebridItem { provider, .. } => (
                Some("debrid_http".to_owned()),
                registry_provider_label(registry, provider.as_str())
                    .or_else(|| infer_provider_from_id(provider.as_str()).map(str::to_owned))
                    .or_else(|| Some("Debrid".to_owned())),
            ),
            Locator::Stream { .. } => (Some("stream".to_owned()), Some("Direct Stream".to_owned())),
            Locator::HostedFile { url } | Locator::HostedFolder { url } => {
                if let Some(debrid) = debrid_label_from_hosted_url(url) {
                    (Some("debrid_http".to_owned()), Some(debrid.to_owned()))
                } else {
                    let label = if url.redacted().to_ascii_lowercase().contains("fshare.") {
                        "Fshare"
                    } else {
                        "Direct HTTP"
                    };
                    (Some("http".to_owned()), Some(label.to_owned()))
                }
            }
        },
    }
}
/// How far a transfer has got.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct TransferDto {
    #[ts(type = "number")]
    pub done_bytes: u64,
    #[ts(type = "number | null")]
    pub total_bytes: Option<u64>,
    /// Current speed over a short recent window.
    #[ts(type = "number")]
    pub bytes_per_sec: u64,
    /// 0 to 100, one decimal; absent while the total is unknown.
    #[ts(type = "number | null")]
    pub percent: Option<f64>,
    /// Estimated seconds remaining when speed > 0 and total > done.
    #[serde(default)]
    #[ts(optional = nullable, type = "number | null")]
    pub eta_seconds: Option<u64>,
}

impl From<Progress> for TransferDto {
    fn from(progress: Progress) -> Self {
        let percent = progress
            .total_bytes
            .filter(|total| *total > 0)
            .map(|total| {
                let ratio = progress.done_bytes as f64 / total as f64 * 100.0;
                (ratio.clamp(0.0, 100.0) * 10.0).round() / 10.0
            });
        let eta_seconds = compute_eta_seconds(
            progress.done_bytes,
            progress.total_bytes,
            progress.bytes_per_sec,
        );
        Self {
            done_bytes: progress.done_bytes,
            total_bytes: progress.total_bytes,
            bytes_per_sec: progress.bytes_per_sec,
            percent,
            eta_seconds,
        }
    }
}

/// Independent lifecycle of a file inside a shared transfer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum FileStateDto {
    Pending,
    Downloading,
    Downloaded,
    Importing,
    Imported,
    Failed,
    Skipped,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct FileTrackingDto {
    #[ts(type = "number | null")]
    pub index: Option<usize>,
    #[ts(type = "number")]
    pub done_bytes: u64,
    pub selected: bool,
    pub ready: bool,
    pub state: FileStateDto,
    pub error: Option<String>,
    pub ticket: Option<String>,
}

impl From<&AcquisitionFileTracking> for FileTrackingDto {
    fn from(file: &AcquisitionFileTracking) -> Self {
        Self {
            index: file.index,
            done_bytes: file.done_bytes,
            selected: file.selected,
            ready: file.ready,
            state: match file.state {
                AcquisitionFileState::Pending => FileStateDto::Pending,
                AcquisitionFileState::Downloading => FileStateDto::Downloading,
                AcquisitionFileState::Downloaded => FileStateDto::Downloaded,
                AcquisitionFileState::Importing => FileStateDto::Importing,
                AcquisitionFileState::Imported => FileStateDto::Imported,
                AcquisitionFileState::Failed => FileStateDto::Failed,
                AcquisitionFileState::Skipped => FileStateDto::Skipped,
            },
            error: file.error.as_deref().map(scrub_message),
            ticket: file.ticket.clone(),
        }
    }
}

/// One file of an acquisition.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct FileDto {
    pub name: String,
    #[ts(type = "number | null")]
    pub size_bytes: Option<u64>,
    /// Where placement put it, once placed.
    pub placed_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional = nullable)]
    pub tracking: Option<FileTrackingDto>,
}

impl From<&AcquisitionFile> for FileDto {
    fn from(file: &AcquisitionFile) -> Self {
        Self {
            name: file.name.clone(),
            size_bytes: file.size_bytes,
            placed_path: file.placed_path.clone(),
            tracking: file.tracking.as_ref().map(FileTrackingDto::from),
        }
    }
}

/// The last failure of an acquisition.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct AcquisitionErrorDto {
    /// `transient`, `rate_limited`, `auth`, `unavailable`, `invalid`, `not_found`
    /// or `permanent`.
    pub class: String,
    pub message: String,
}

impl From<&CoreError> for AcquisitionErrorDto {
    fn from(error: &CoreError) -> Self {
        let class = match error.class() {
            ErrorClass::Transient => "transient",
            ErrorClass::RateLimited { .. } => "rate_limited",
            ErrorClass::Auth => "auth",
            ErrorClass::Unavailable => "unavailable",
            ErrorClass::Invalid => "invalid",
            ErrorClass::NotFound => "not_found",
            ErrorClass::Permanent => "permanent",
        };
        Self {
            class: class.to_owned(),
            message: scrub_message(error.message()),
        }
    }
}

/// One acquisition, as the list, the detail view, the create and action
/// responses show it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct AcquisitionDto {
    pub id: String,
    pub origin: OriginDto,
    pub title: String,
    pub state: AcquisitionStateDto,
    pub source: SourceDto,
    pub progress: Option<TransferDto>,
    /// Estimated seconds remaining while actively transferring; `None` when
    /// speed is zero, total size is unknown, or the acquisition is not active.
    #[serde(default)]
    #[ts(optional = nullable, type = "number | null")]
    pub eta_seconds: Option<u64>,
    /// Correlated TMDB identifier from `acquisition.media` for exact UI card matching.
    #[serde(default)]
    #[ts(optional = nullable, type = "number | null")]
    pub tmdb_id: Option<i64>,
    /// Correlated TVDB identifier from `acquisition.media`, when known.
    #[serde(default)]
    #[ts(optional = nullable, type = "number | null")]
    pub tvdb_id: Option<i64>,
    /// Correlated media kind (`movie` or `series`) from `acquisition.media`.
    #[serde(default)]
    #[ts(optional = nullable)]
    pub media_kind: Option<MediaKindDto>,
    /// Full correlated media reference from `acquisition.media`.
    #[serde(default)]
    #[ts(optional = nullable)]
    pub media_ref: Option<MediaRefDto>,
    /// Correlated target part (`movie`, `season`, or `episode`) from `acquisition.target`.
    #[serde(default)]
    #[ts(optional = nullable)]
    pub target: Option<TargetDto>,
    pub files: Vec<FileDto>,
    pub error: Option<AcquisitionErrorDto>,
    #[ts(type = "number")]
    pub created_at: i64,
    #[ts(type = "number")]
    pub updated_at: i64,
    /// Zero-based index of the current plan step (0 = first attempt).
    pub step_index: usize,
    /// Total number of plan steps.
    pub step_total: usize,
    /// Why the step before the current one was abandoned, when this step is a
    /// fallback (A-M4-4: "the list shows which step failed and why").
    pub fallback_reason: Option<String>,
    /// Groups acquisitions created by one bulk request; absent for a single
    /// title grabbed on its own (ADR 0017).
    pub batch_id: Option<String>,
    /// Display name of the batch, as the client named it at create time.
    pub batch_name: Option<String>,
    /// Non-secret BitTorrent info-hash when backed by a torrent or debrid-cached torrent.
    #[serde(default)]
    #[ts(optional = nullable)]
    pub info_hash: Option<String>,
    /// Canonical active provider or engine label (`TorBox`, `Fshare`, `Embedded BitTorrent`, etc.).
    #[serde(default)]
    #[ts(optional = nullable)]
    pub provider_label: Option<String>,
    /// Active step transport (`debrid_http`, `http`, or `bittorrent`).
    #[serde(default)]
    #[ts(optional = nullable)]
    pub transport: Option<String>,
    /// True when placement failed because a destination file already exists and
    /// the user can evaluate and choose Overwrite or Skip.
    #[serde(default)]
    pub needs_evaluation: bool,
}

impl AcquisitionDto {
    /// Converts `acquisition` into its wire DTO, resolving any opaque plugin
    /// instance ID on the active plan step through `registry` when supplied.
    pub fn from_with_registry(acquisition: &Acquisition, registry: Option<&Registry>) -> Self {
        let active = !matches!(
            acquisition.state,
            AcquisitionState::Paused
                | AcquisitionState::Completed
                | AcquisitionState::Failed
                | AcquisitionState::Cancelled
        );
        let progress = acquisition.progress.map(|raw| {
            let mut dto = TransferDto::from(raw);
            if !active {
                dto.eta_seconds = None;
            }
            dto
        });
        let eta_seconds = progress.and_then(|p| p.eta_seconds);
        let tmdb_id = acquisition
            .media
            .as_ref()
            .and_then(|media| media.ids.tmdb)
            .map(i64::from);
        let tvdb_id = acquisition
            .media
            .as_ref()
            .and_then(|media| media.ids.tvdb)
            .map(i64::from);
        let media_kind = acquisition
            .media
            .as_ref()
            .map(|media| media_kind_dto(media.kind));
        let media_ref = acquisition.media.as_ref().map(|media| {
            media_ref_dto(
                media,
                acquisition.batch_id.as_deref(),
                acquisition.batch_name.as_deref(),
            )
        });
        let target = acquisition.target.as_ref().map(TargetDto::from);
        let info_hash = acquisition.locator.info_hash().map(ToString::to_string);
        let (transport, provider_label) = transport_and_provider_of(acquisition, registry);
        Self {
            id: acquisition.id.to_string(),
            origin: acquisition.origin.into(),
            title: acquisition.title.clone(),
            state: acquisition.state.into(),
            source: active_source_of(acquisition),
            progress,
            eta_seconds,
            tmdb_id,
            tvdb_id,
            media_kind,
            media_ref,
            target,
            files: acquisition.files.iter().map(FileDto::from).collect(),
            error: acquisition.error.as_ref().map(Into::into),
            created_at: acquisition.created_at.millis(),
            updated_at: acquisition.updated_at.millis(),
            step_index: acquisition.plan.current_index(),
            step_total: acquisition.plan.steps().len(),
            fallback_reason: fallback_reason(&acquisition.plan),
            batch_id: acquisition.batch_id.clone(),
            batch_name: acquisition.batch_name.clone(),
            info_hash,
            provider_label,
            transport,
            needs_evaluation: has_placement_conflict(acquisition),
        }
    }
}

fn message_mentions_already_exists(message: &str) -> bool {
    message.to_ascii_lowercase().contains("already exists")
}

/// True when an acquisition has a destination-file conflict waiting for user evaluation.
pub fn has_placement_conflict(acquisition: &Acquisition) -> bool {
    let error_hit = acquisition
        .error
        .as_ref()
        .is_some_and(|e| message_mentions_already_exists(e.message()));
    let post_hit = matches!(
        acquisition.plan.post().placement,
        flasharr_core::domain::plan::StepStatus::Failed { ref reason }
            if message_mentions_already_exists(reason)
    );
    if acquisition.state == AcquisitionState::Failed
        && acquisition.plan.download_done()
        && (error_hit || post_hit)
    {
        return true;
    }
    acquisition.files.iter().any(|f| {
        f.tracking.as_ref().is_some_and(|t| {
            t.state == AcquisitionFileState::Failed
                && t.error
                    .as_deref()
                    .is_some_and(message_mentions_already_exists)
        })
    })
}

/// User decision for a destination file conflict.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ConflictResolutionDto {
    Overwrite,
    Skip,
}

impl From<flasharr_core::domain::plan::ConflictResolution> for ConflictResolutionDto {
    fn from(r: flasharr_core::domain::plan::ConflictResolution) -> Self {
        match r {
            flasharr_core::domain::plan::ConflictResolution::Overwrite => Self::Overwrite,
            flasharr_core::domain::plan::ConflictResolution::Skip => Self::Skip,
        }
    }
}

impl From<ConflictResolutionDto> for flasharr_core::domain::plan::ConflictResolution {
    fn from(r: ConflictResolutionDto) -> Self {
        match r {
            ConflictResolutionDto::Overwrite => Self::Overwrite,
            ConflictResolutionDto::Skip => Self::Skip,
        }
    }
}

/// Recommendation produced by download conflict evaluation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ConflictRecommendationDto {
    Overwrite,
    Skip,
    Review,
}

/// Verdict comparing the incoming release against the existing library file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ConflictVerdictDto {
    Upgrade,
    BetterCustomFormat,
    AdditionalEpisodes,
    SameQuality,
    Downgrade,
    UntrackedExisting,
    Unknown,
}

/// Quality profile context for evaluation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct EvaluationProfileDto {
    #[ts(type = "number")]
    pub id: i64,
    pub name: String,
    pub cutoff_quality: String,
    pub upgrade_allowed: bool,
    pub allowed_qualities: Vec<String>,
}

/// Media and quality metadata snapshot for either side of a conflict.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct FileMediaSnapshotDto {
    pub path: String,
    pub file_name: String,
    pub original_release: Option<String>,
    #[ts(type = "number | null")]
    pub size_bytes: Option<u64>,
    pub quality_name: Option<String>,
    pub quality_score: Option<i32>,
    pub custom_format_score: Option<i32>,
    pub total_score: Option<i32>,
    pub resolution: Option<String>,
    pub source: Option<String>,
    pub video_codec: Option<String>,
    pub audio_codec: Option<String>,
    pub audio_channels: Option<u32>,
    pub hdr_flags: Vec<String>,
    pub languages: Vec<String>,
    pub release_group: Option<String>,
    pub container: Option<String>,
    pub episodes: Vec<u32>,
    pub cutoff_met: Option<bool>,
    pub tracked_in_library: bool,
    #[ts(type = "number | null")]
    pub imported_at: Option<i64>,
}

impl From<flasharr_core::app::import::evaluate::FileMediaSnapshot> for FileMediaSnapshotDto {
    fn from(s: flasharr_core::app::import::evaluate::FileMediaSnapshot) -> Self {
        Self {
            path: scrub_message(&s.path),
            file_name: s.file_name,
            original_release: s.original_release,
            size_bytes: s.size_bytes,
            quality_name: s.quality_name,
            quality_score: s.quality_score,
            custom_format_score: s.custom_format_score,
            total_score: s.total_score,
            resolution: s.resolution,
            source: s.source,
            video_codec: s.video_codec,
            audio_codec: s.audio_codec,
            audio_channels: s.audio_channels,
            hdr_flags: s.hdr_flags,
            languages: s.languages,
            release_group: s.release_group,
            container: s.container,
            episodes: s.episodes,
            cutoff_met: s.cutoff_met,
            tracked_in_library: s.tracked_in_library,
            imported_at: s.imported_at,
        }
    }
}

/// Side-by-side comparison metrics and recommendation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ConflictComparisonDto {
    pub recommendation: ConflictRecommendationDto,
    pub verdict: ConflictVerdictDto,
    pub summary: String,
    #[ts(type = "number | null")]
    pub size_delta_bytes: Option<i64>,
    pub score_delta: Option<i32>,
    pub profile_reasons: Vec<String>,
    pub covers_additional_episodes: Vec<u32>,
}

/// One conflicting file inside an acquisition evaluation report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct FileConflictDto {
    pub file_name: String,
    pub target_path: String,
    pub episode_label: Option<String>,
    pub source_exists: bool,
    pub current_resolution: Option<ConflictResolutionDto>,
    pub existing: FileMediaSnapshotDto,
    pub incoming: FileMediaSnapshotDto,
    pub comparison: ConflictComparisonDto,
}

/// Full response of `GET /api/acquisitions/:id/evaluate`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct AcquisitionEvaluationDto {
    pub acquisition_id: String,
    pub title: String,
    pub state: AcquisitionStateDto,
    pub can_resolve: bool,
    pub cannot_resolve_reason: Option<String>,
    pub library_title: Option<String>,
    #[ts(type = "number | null")]
    pub library_id: Option<i64>,
    pub media_kind: Option<MediaKindDto>,
    pub quality_profile: Option<EvaluationProfileDto>,
    pub conflicts: Vec<FileConflictDto>,
    #[ts(type = "number")]
    pub ready_files: usize,
    #[ts(type = "number")]
    pub already_placed_files: usize,
    #[ts(type = "number")]
    pub skipped_files: usize,
}

impl From<flasharr_core::app::import::evaluate::AcquisitionEvaluation>
    for AcquisitionEvaluationDto
{
    fn from(eval: flasharr_core::app::import::evaluate::AcquisitionEvaluation) -> Self {
        use flasharr_core::app::import::evaluate::{ConflictRecommendation, ConflictVerdict};
        Self {
            acquisition_id: eval.acquisition_id,
            title: eval.title,
            state: eval.state.into(),
            can_resolve: eval.can_resolve,
            cannot_resolve_reason: eval.cannot_resolve_reason,
            library_title: eval.library_title,
            library_id: eval.library_id,
            media_kind: eval.media_kind.map(media_kind_dto),
            quality_profile: eval.quality_profile.map(|p| EvaluationProfileDto {
                id: p.id,
                name: p.name,
                cutoff_quality: p.cutoff_quality,
                upgrade_allowed: p.upgrade_allowed,
                allowed_qualities: p.allowed_qualities,
            }),
            conflicts: eval
                .conflicts
                .into_iter()
                .map(|c| FileConflictDto {
                    file_name: c.file_name,
                    target_path: scrub_message(&c.target_path),
                    episode_label: c.episode_label,
                    source_exists: c.source_exists,
                    current_resolution: c.current_resolution.map(Into::into),
                    existing: c.existing.into(),
                    incoming: c.incoming.into(),
                    comparison: ConflictComparisonDto {
                        recommendation: match c.comparison.recommendation {
                            ConflictRecommendation::Overwrite => {
                                ConflictRecommendationDto::Overwrite
                            }
                            ConflictRecommendation::Skip => ConflictRecommendationDto::Skip,
                            ConflictRecommendation::Review => ConflictRecommendationDto::Review,
                        },
                        verdict: match c.comparison.verdict {
                            ConflictVerdict::Upgrade => ConflictVerdictDto::Upgrade,
                            ConflictVerdict::BetterCustomFormat => {
                                ConflictVerdictDto::BetterCustomFormat
                            }
                            ConflictVerdict::AdditionalEpisodes => {
                                ConflictVerdictDto::AdditionalEpisodes
                            }
                            ConflictVerdict::SameQuality => ConflictVerdictDto::SameQuality,
                            ConflictVerdict::Downgrade => ConflictVerdictDto::Downgrade,
                            ConflictVerdict::UntrackedExisting => {
                                ConflictVerdictDto::UntrackedExisting
                            }
                            ConflictVerdict::Unknown => ConflictVerdictDto::Unknown,
                        },
                        summary: c.comparison.summary,
                        size_delta_bytes: c.comparison.size_delta_bytes,
                        score_delta: c.comparison.score_delta,
                        profile_reasons: c.comparison.profile_reasons,
                        covers_additional_episodes: c.comparison.covers_additional_episodes,
                    },
                })
                .collect(),
            ready_files: eval.ready_files,
            already_placed_files: eval.already_placed_files,
            skipped_files: eval.skipped_files,
        }
    }
}

/// One per-file resolution decision in `POST /api/acquisitions/:id/evaluate/resolve`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct FileResolutionDecisionDto {
    pub file_name: String,
    pub action: ConflictResolutionDto,
}

/// Body of `POST /api/acquisitions/:id/evaluate/resolve`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct ResolveEvaluationRequest {
    pub decisions: Vec<FileResolutionDecisionDto>,
}

impl From<&Acquisition> for AcquisitionDto {
    fn from(acquisition: &Acquisition) -> Self {
        Self::from_with_registry(acquisition, None)
    }
}

/// The reason the step before the current one failed, when there is one.
fn fallback_reason(plan: &flasharr_core::domain::plan::Plan) -> Option<String> {
    plan.fallback_reason().map(scrub_message)
}

/// Query string of `GET /api/acquisitions`.
#[derive(Debug, Clone, Default, Deserialize, TS)]
#[ts(export)]
pub struct AcquisitionListQuery {
    /// Comma-separated states, for example `downloading,failed`. Absent means all.
    pub state: Option<String>,
    /// `ui`, `sonarr` or `radarr`.
    pub origin: Option<OriginDto>,
    /// Matches titles containing this text, case-insensitively.
    pub q: Option<String>,
    /// Only `created_desc` exists; the repository lists newest first and cannot
    /// sort otherwise (`adr/0005`).
    pub sort: Option<String>,
    /// 1 to 200; 50 when absent.
    pub limit: Option<u32>,
    pub cursor: Option<String>,
    /// Narrows to one batch id (ADR 0017); absent means all rows.
    pub batch: Option<String>,
}

/// A page of acquisitions, newest first.
///
/// There is no `total`: the repository cannot count a filtered list without
/// reading all of it (`adr/0005`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct AcquisitionPage {
    pub items: Vec<AcquisitionDto>,
    /// Pass it as `cursor` to get the next page; absent on the last page.
    pub next_cursor: Option<String>,
}

/// Body of `POST /api/acquisitions`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct CreateAcquisitionRequest {
    /// A link to a file, magnet, or `.torrent` URL (may be empty when `torrent_base64` is provided).
    #[serde(default)]
    pub url: String,
    /// Optional base64-encoded `.torrent` file bytes (at most 4 MiB decoded).
    #[serde(default)]
    #[ts(optional)]
    pub torrent_base64: Option<String>,
    /// Optional original `.torrent` filename for display fallback.
    #[serde(default)]
    #[ts(optional)]
    pub torrent_filename: Option<String>,
    /// Groups this acquisition with others from the same bulk request. A
    /// client-generated string, opaque to the server (ADR 0017).
    #[serde(default)]
    pub batch_id: Option<String>,
    /// Display name of the batch. A name without a `batch_id` is refused.
    #[serde(default)]
    pub batch_name: Option<String>,
    /// Optional correlated title metadata so UI collection/detail cards match
    /// manual downloads by ID rather than fuzzy title matching.
    #[serde(default)]
    #[ts(optional = nullable)]
    pub media: Option<MediaRefDto>,
    /// Optional target part of the title (movie, season, or episode).
    #[serde(default)]
    #[ts(optional = nullable)]
    pub target: Option<TargetDto>,
    /// Optional explicit torrent-relative file paths selected from a pack.
    #[serde(default)]
    #[ts(optional)]
    pub selected_files: Option<Vec<String>>,
}

/// Live snapshot of a single connected BitTorrent peer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct TorrentPeerDto {
    pub addr: String,
    pub state: String,
    pub conn_kind: Option<String>,
    pub client_name: Option<String>,
    pub incoming: bool,
    #[ts(type = "number")]
    pub fetched_bytes: u64,
    #[ts(type = "number")]
    pub uploaded_bytes: u64,
    pub errors: u32,
}

/// Live swarm, peer, tracker, and piece telemetry for a BitTorrent acquisition.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct TorrentInspectDto {
    pub acquisition_id: String,
    pub info_hash: Option<String>,
    pub state: String,
    pub is_private: bool,
    pub seeding: bool,
    pub listen_port: Option<u16>,
    #[ts(type = "number")]
    pub piece_length: u64,
    pub total_pieces: u32,
    #[ts(type = "number")]
    pub downloaded_pieces: u64,
    #[ts(type = "number")]
    pub downloaded_bytes: u64,
    #[ts(type = "number")]
    pub uploaded_bytes: u64,
    #[ts(type = "number")]
    pub total_bytes: u64,
    pub ratio: f64,
    #[ts(type = "number")]
    pub download_speed_bps: u64,
    #[ts(type = "number")]
    pub upload_speed_bps: u64,
    pub peers_live: u32,
    pub peers_seeders: u32,
    pub peers_connecting: u32,
    pub peers_queued: u32,
    pub peers_dead: u32,
    pub peers_seen: u32,
    pub peers_live_tcp: u32,
    pub peers_live_utp: u32,
    pub trackers: Vec<String>,
    pub peers: Vec<TorrentPeerDto>,
}

/// Outcome of a BitTorrent control action (`reannounce`, `recheck`, `stop_seeding`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct TorrentActionResponseDto {
    pub ok: bool,
    pub action: String,
    pub message: String,
    pub torrent: Option<TorrentInspectDto>,
}

/// An action on many acquisitions at once.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum BatchAction {
    Pause,
    Resume,
    Cancel,
    Retry,
    Remove,
}

/// Body of `POST /api/acquisitions/batch`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct BatchRequest {
    pub action: BatchAction,
    /// At most 200; repeated ids are handled once.
    pub ids: Vec<String>,
}

/// Why one item of a batch did not work.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct BatchItemError {
    /// The code the same request alone would have answered with.
    pub code: ErrorCode,
    pub message: String,
}

/// What happened to one item of a batch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct BatchItemResult {
    pub id: String,
    pub ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub error: Option<BatchItemError>,
}

/// Body of the answer to `POST /api/acquisitions/batch`. A batch with failures
/// is still `200`: every item has its own result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct BatchResponse {
    pub results: Vec<BatchItemResult>,
}

/// Cuts every URL and magnet link in `message` down to nothing that could be a
/// credential, and caps the length.
///
/// Messages should never hold a secret in the first place (`CoreError` says so),
/// but a provider's error text can quote the address it called.
pub fn scrub_message(message: &str) -> String {
    let scrubbed: Vec<String> = message
        .split_whitespace()
        .map(|word| {
            let lower = word.to_ascii_lowercase();
            if lower.starts_with("http://") || lower.starts_with("https://") {
                let trimmed = word.trim_end_matches(['.', ',', ';', ')', '"', '\'']);
                SensitiveUrl::new(trimmed).redacted()
            } else if lower.starts_with("magnet:") {
                "<magnet>".to_owned()
            } else {
                word.to_owned()
            }
        })
        .collect();
    let joined = scrubbed.join(" ");
    if joined.chars().count() <= MAX_MESSAGE_CHARS {
        return joined;
    }
    let mut cut: String = joined.chars().take(MAX_MESSAGE_CHARS).collect();
    cut.push('…');
    cut
}

#[cfg(test)]
#[path = "acquisitions_tests.rs"]
mod tests;

#[cfg(test)]
mod eta_and_media_tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use flasharr_core::domain::{
        ids::{AcquisitionId, ClientId, ProviderId},
        media::{ExternalIds, Target},
        plan::{Executor, Plan, Transport},
        time::Timestamp,
    };

    use super::*;

    fn sample_acquisition() -> Acquisition {
        let plan = Plan::new(vec![Executor::Engine {
            client: ClientId::new("engine").unwrap(),
            resolver: ProviderId::new("host-1").unwrap(),
            transport: Transport::Http,
        }])
        .unwrap();
        Acquisition {
            id: AcquisitionId::new("acq-eta-1").unwrap(),
            origin: Origin::Ui,
            title: "The.Matrix.1999.2160p.mkv".to_owned(),
            media: Some(MediaRef {
                kind: MediaKind::Movie,
                ids: ExternalIds {
                    tmdb: Some(603),
                    tvdb: None,
                    imdb: Some("tt0133093".to_owned()),
                },
                title: "The Matrix".to_owned(),
                year: Some(1999),
            }),
            target: Some(Target::Movie),
            locator: Locator::HostedFile {
                url: SensitiveUrl::new("https://fshare.vn/file/ABC123"),
            },
            state: AcquisitionState::Downloading,
            progress: Some(Progress {
                done_bytes: 2_500_000_000,
                total_bytes: Some(10_000_000_000),
                bytes_per_sec: 50_000_000,
            }),
            files: Vec::new(),
            plan,
            error: None,
            created_at: Timestamp(1_000),
            updated_at: Timestamp(2_000),
            batch_id: None,
            batch_name: None,
        }
    }

    #[test]
    fn compute_eta_seconds_handles_active_stalled_unknown_and_complete_transfers() {
        // 750 bytes remaining at 50 B/s -> 15 s
        assert_eq!(compute_eta_seconds(250, Some(1_000), 50), Some(15));
        // Multi-gigabyte 64-bit byte counts (7.5 GB remaining at 50 MB/s -> 150 s)
        assert_eq!(
            compute_eta_seconds(2_500_000_000, Some(10_000_000_000), 50_000_000),
            Some(150)
        );
        // Zero speed -> None
        assert_eq!(compute_eta_seconds(250, Some(1_000), 0), None);
        // Unknown total -> None
        assert_eq!(compute_eta_seconds(250, None, 50), None);
        // Completed (done == total) or over-reported (done > total) -> None
        assert_eq!(compute_eta_seconds(1_000, Some(1_000), 50), None);
        assert_eq!(compute_eta_seconds(1_200, Some(1_000), 50), None);
    }

    #[test]
    fn acquisition_dto_surfaces_eta_seconds_and_media_correlation_ids() {
        let mut acq = sample_acquisition();
        let dto = AcquisitionDto::from(&acq);
        assert_eq!(dto.eta_seconds, Some(150));
        assert_eq!(dto.progress.unwrap().eta_seconds, Some(150));
        assert_eq!(dto.tmdb_id, Some(603));
        assert_eq!(dto.tvdb_id, None);
        assert_eq!(dto.media_kind, Some(MediaKindDto::Movie));
        let media_ref = dto.media_ref.as_ref().unwrap();
        assert_eq!(media_ref.tmdb, Some(603));
        assert_eq!(media_ref.imdb.as_deref(), Some("tt0133093"));
        assert_eq!(media_ref.title, "The Matrix");
        assert_eq!(media_ref.year, Some(1999));

        // Paused or terminal states clear stale ETA even if progress still
        // holds the last observed speed.
        for inactive in [
            AcquisitionState::Paused,
            AcquisitionState::Completed,
            AcquisitionState::Failed,
            AcquisitionState::Cancelled,
        ] {
            acq.state = inactive;
            let inactive_dto = AcquisitionDto::from(&acq);
            assert_eq!(inactive_dto.eta_seconds, None, "{inactive:?}");
            assert_eq!(
                inactive_dto.progress.unwrap().eta_seconds,
                None,
                "{inactive:?}"
            );
        }

        // Series acquisition exposes both tmdb_id, tvdb_id, and series kind.
        acq.state = AcquisitionState::Downloading;
        acq.media = Some(MediaRef {
            kind: MediaKind::Series,
            ids: ExternalIds {
                tmdb: Some(95396),
                tvdb: Some(371980),
                imdb: None,
            },
            title: "Severance".to_owned(),
            year: Some(2022),
        });
        let series_dto = AcquisitionDto::from(&acq);
        assert_eq!(series_dto.tmdb_id, Some(95396));
        assert_eq!(series_dto.tvdb_id, Some(371980));
        assert_eq!(series_dto.media_kind, Some(MediaKindDto::Series));

        // Uncorrelated acquisition maps all media fields to None.
        acq.media = None;
        acq.target = None;
        let bare_dto = AcquisitionDto::from(&acq);
        assert_eq!(bare_dto.tmdb_id, None);
        assert_eq!(bare_dto.tvdb_id, None);
        assert_eq!(bare_dto.media_kind, None);
        assert_eq!(bare_dto.media_ref, None);
        assert_eq!(bare_dto.target, None);
        assert_eq!(bare_dto.provider_label.as_deref(), Some("Fshare"));
        assert_eq!(bare_dto.transport.as_deref(), Some("http"));

        // Collection-batched movie acquisition surfaces collection_id, collection_name, and target.
        acq.media = Some(MediaRef {
            kind: MediaKind::Movie,
            ids: ExternalIds {
                tmdb: Some(523849),
                tvdb: None,
                imdb: None,
            },
            title: "The Witch: Part 1 - The Subversion".to_owned(),
            year: Some(2018),
        });
        acq.target = Some(Target::Episode {
            season: 1,
            episode: 4,
        });
        acq.batch_id = Some("media:collection:974787".to_owned());
        acq.batch_name = Some("The Witch Collection".to_owned());
        let coll_dto = AcquisitionDto::from(&acq);
        assert_eq!(
            coll_dto.target,
            Some(TargetDto::Episode {
                season: 1,
                episode: 4
            })
        );
        let coll_media = coll_dto.media_ref.as_ref().unwrap();
        assert_eq!(coll_media.collection_id, Some(974787));
        assert_eq!(
            coll_media.collection_name.as_deref(),
            Some("The Witch Collection")
        );
    }

    #[test]
    fn debrid_backed_torrent_reports_debrid_source_and_flips_to_torrent_on_fallback() {
        use flasharr_core::domain::{info_hash::InfoHash, locator::TorrentSource};

        let hash = InfoHash::parse("6162636465666768696a6b6c6d6e6f7071727374").unwrap();
        let plan = Plan::new(vec![
            Executor::Engine {
                client: ClientId::new("engine").unwrap(),
                resolver: ProviderId::new("torbox-1").unwrap(),
                transport: Transport::Http,
            },
            Executor::Engine {
                client: ClientId::new("engine").unwrap(),
                resolver: ProviderId::new("engine").unwrap(),
                transport: Transport::NativeTorrent,
            },
        ])
        .unwrap();

        let mut acq = sample_acquisition();
        acq.locator = Locator::Torrent {
            info_hash: Some(hash),
            source: TorrentSource::Magnet {
                uri: SensitiveUrl::new(
                    "magnet:?xt=urn:btih:6162636465666768696a6b6c6d6e6f7071727374",
                ),
            },
        };
        acq.plan = plan;

        let debrid_dto = AcquisitionDto::from(&acq);
        assert_eq!(debrid_dto.source.kind, SourceKindDto::DebridItem);
        assert_eq!(
            debrid_dto.source.display,
            "6162636465666768696a6b6c6d6e6f7071727374"
        );
        assert_eq!(
            debrid_dto.info_hash.as_deref(),
            Some("6162636465666768696a6b6c6d6e6f7071727374")
        );
        assert_eq!(debrid_dto.provider_label.as_deref(), Some("TorBox"));
        assert_eq!(debrid_dto.transport.as_deref(), Some("debrid_http"));

        // If Step 0 (Debrid) fails and advances to Step 1 (NativeTorrent),
        // the DTO reflects native BitTorrent execution while keeping info_hash.
        assert!(acq.plan.advance("not cached"));
        let bt_dto = AcquisitionDto::from(&acq);
        assert_eq!(bt_dto.source.kind, SourceKindDto::Torrent);
        assert_eq!(
            bt_dto.info_hash.as_deref(),
            Some("6162636465666768696a6b6c6d6e6f7071727374")
        );
        assert_eq!(
            bt_dto.provider_label.as_deref(),
            Some("Embedded BitTorrent")
        );
        assert_eq!(bt_dto.transport.as_deref(), Some("bittorrent"));
    }

    #[test]
    fn stremio_debrid_hosted_file_reports_debrid_source_and_transport() {
        let mut acq = sample_acquisition();
        acq.locator = Locator::HostedFile {
            url: SensitiveUrl::new(
                "https://comet.elfhosted.com/eyJ0b2tlbiI6InNlY3JldCJ9/playback/abc",
            ),
        };
        acq.plan = Plan::new(vec![Executor::Engine {
            client: ClientId::new("engine").unwrap(),
            resolver: ProviderId::new("http_host").unwrap(),
            transport: Transport::Http,
        }])
        .unwrap();

        let comet_dto = AcquisitionDto::from(&acq);
        assert_eq!(comet_dto.source.kind, SourceKindDto::DebridItem);
        assert_eq!(comet_dto.source.display, "https://comet.elfhosted.com/…");
        assert_eq!(comet_dto.transport.as_deref(), Some("debrid_http"));
        assert_eq!(comet_dto.provider_label.as_deref(), Some("Debrid"));

        acq.locator = Locator::HostedFile {
            url: SensitiveUrl::new(
                "https://torrentio.strem.fun/resolve/torbox/secret/12096ff67735584980c2d6e44c545b20d62dd10b/0/ep1.mkv",
            ),
        };
        let torrentio_dto = AcquisitionDto::from(&acq);
        assert_eq!(torrentio_dto.source.kind, SourceKindDto::DebridItem);
        assert_eq!(torrentio_dto.transport.as_deref(), Some("debrid_http"));
        assert_eq!(torrentio_dto.provider_label.as_deref(), Some("TorBox"));
    }
}
