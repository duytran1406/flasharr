//! Wire types of the acquisitions API (`adr/0004`, `adr/0005`).
//!
//! A response never carries a direct link, a locator URL or a path on the server:
//! the source shows only scheme and host, and an error message has any URL in it
//! cut down the same way, because a message could quote one.

use flasharr_core::domain::{
    acquisition::{Acquisition, AcquisitionFile, Origin},
    event::Progress,
    locator::{Locator, SensitiveUrl},
    CoreError, ErrorClass,
};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::events::AcquisitionStateDto;
use crate::http::error::ErrorCode;

/// The longest error message sent to the browser, in characters.
const MAX_MESSAGE_CHARS: usize = 300;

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
        Self {
            done_bytes: progress.done_bytes,
            total_bytes: progress.total_bytes,
            bytes_per_sec: progress.bytes_per_sec,
            percent,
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
}

impl From<&AcquisitionFile> for FileDto {
    fn from(file: &AcquisitionFile) -> Self {
        Self {
            name: file.name.clone(),
            size_bytes: file.size_bytes,
            placed_path: file.placed_path.clone(),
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
}

impl From<&Acquisition> for AcquisitionDto {
    fn from(acquisition: &Acquisition) -> Self {
        Self {
            id: acquisition.id.to_string(),
            origin: acquisition.origin.into(),
            title: acquisition.title.clone(),
            state: acquisition.state.into(),
            source: source_of(&acquisition.locator),
            progress: acquisition.progress.map(Into::into),
            files: acquisition.files.iter().map(FileDto::from).collect(),
            error: acquisition.error.as_ref().map(Into::into),
            created_at: acquisition.created_at.millis(),
            updated_at: acquisition.updated_at.millis(),
            step_index: acquisition.plan.current_index(),
            step_total: acquisition.plan.steps().len(),
            fallback_reason: fallback_reason(&acquisition.plan),
            batch_id: acquisition.batch_id.clone(),
            batch_name: acquisition.batch_name.clone(),
        }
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
    /// A link to a file on a host one of the configured accounts handles.
    pub url: String,
    /// Groups this acquisition with others from the same bulk request. A
    /// client-generated string, opaque to the server (ADR 0017).
    #[serde(default)]
    pub batch_id: Option<String>,
    /// Display name of the batch. A name without a `batch_id` is refused.
    #[serde(default)]
    pub batch_name: Option<String>,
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
