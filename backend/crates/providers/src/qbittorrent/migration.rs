//! Records-only import of qBittorrent torrents as acquisitions (M11 T-C).
//!
//! After the cutover flag ([`MIGRATE_VAR`]) is set, every torrent on a
//! configured qBittorrent carrying Flasharr's tag becomes one acquisition row:
//! what happened, how far it got and when. Nothing is moved, renamed or
//! deleted — qBittorrent keeps the bytes; the row only records them (ADR-0018).
//! Re-running is safe: an id that is already stored is left alone.

use std::sync::Arc;

use flasharr_core::{
    app::registry::Registry,
    domain::{
        acquisition::{Acquisition, AcquisitionState, Origin},
        info_hash::InfoHash,
        locator::{Locator, SensitiveUrl, TorrentSource},
        plan::{Executor, Plan},
        CoreError, ErrorClass, Timestamp,
    },
    ports::{AcquisitionRepo, Clock},
};

use super::{client::FLASHARR_TAG, download_client::acquisition_from_tags, models::Torrent, state};

/// Setting this to `1` runs the import at boot (ADR-0018's cutover flag).
pub const MIGRATE_VAR: &str = "FLASHARR_MIGRATE_QBITTORRENT";

/// What one run did.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Report {
    pub imported: u32,
    /// Torrents Flasharr never submitted.
    pub skipped: u32,
    /// Rows already stored from an earlier run.
    pub existing: u32,
    pub failed: u32,
}

/// True when the cutover flag is set.
pub fn requested() -> bool {
    std::env::var(MIGRATE_VAR).is_ok_and(|value| value.trim() == "1")
}

/// One acquisition row for a torrent, or `None` for a torrent Flasharr never
/// submitted.
///
/// Finished torrents become `Completed`, errored ones `Failed`, paused ones
/// `Paused`, and anything still moving `Downloading`. An in-flight row keeps
/// the client's id so the supervisor can follow the same download.
pub fn row_for(
    torrent: &Torrent,
    client: &flasharr_core::domain::ids::ClientId,
    now: Timestamp,
    id: flasharr_core::domain::ids::AcquisitionId,
) -> Option<Acquisition> {
    if !torrent.has_tag(FLASHARR_TAG) {
        return None;
    }
    let hash = InfoHash::parse(torrent.hash.trim()).ok()?;
    let locator = Locator::Torrent {
        info_hash: Some(hash.clone()),
        source: TorrentSource::Magnet {
            // Nothing re-fetches this unless the user asks for a retry.
            uri: SensitiveUrl::new(format!("magnet:?xt=urn:btih:{hash}")),
        },
    };
    let (state, error) = match state::map(torrent) {
        flasharr_core::ports::ClientItemState::Finished => (AcquisitionState::Completed, None),
        flasharr_core::ports::ClientItemState::Errored { message, .. } => (
            AcquisitionState::Failed,
            Some(CoreError::unavailable(message)),
        ),
        flasharr_core::ports::ClientItemState::Paused => (AcquisitionState::Paused, None),
        flasharr_core::ports::ClientItemState::Queued
        | flasharr_core::ports::ClientItemState::Downloading => {
            (AcquisitionState::Downloading, None)
        }
    };
    let mut plan = Plan::new(vec![Executor::External {
        client: client.clone(),
    }])
    .ok()?;
    let added = seconds(torrent.added_on).unwrap_or(now);
    let updated = seconds(torrent.completion_on).unwrap_or(added);
    // A record never claims a step ran: placement and import are what the
    // original download did, not what this reader can attest to.
    if let Some(step) = plan.current_mut() {
        if !state.is_finished() {
            // Keep the hash exactly as the client reports it: client events
            // match `remote_id` by string equality.
            step.remote_id = Some(torrent.hash.clone());
        }
    }
    Some(Acquisition {
        id,
        // Origin is not recoverable from a torrent; the row records that it
        // was brought in by the migration reader.
        origin: Origin::Ui,
        title: torrent.name.clone(),
        media: None,
        target: None,
        locator,
        state,
        progress: Some(state::progress_of(torrent)),
        // The size and the path stay in the plan/progress; a record does not
        // invent per-file placement it cannot see.
        files: Vec::new(),
        plan,
        error,
        created_at: added,
        updated_at: updated,
        batch_id: None,
        batch_name: None,
    })
}

/// qBittorrent timestamps are seconds; the domain's are milliseconds.
fn seconds(value: i64) -> Option<Timestamp> {
    (value > 0).then(|| Timestamp(value.saturating_mul(1000)))
}

/// Every row one torrent list produces, and how many torrents were skipped.
///
/// Flasharr's own torrents carry its tag and the acquisition id in a second
/// tag; hashes give those without an id a stable one across boots.
pub fn rows_for(
    torrents: &[Torrent],
    client: &flasharr_core::domain::ids::ClientId,
    now: Timestamp,
) -> (Vec<Acquisition>, u32) {
    let mut rows = Vec::new();
    let mut skipped = 0;
    for torrent in torrents {
        let id = acquisition_from_tags(&torrent.tags).or_else(|| {
            // The client id scopes the fallback, so two instances carrying the
            // same hash get two rows instead of one silently dropped.
            flasharr_core::domain::ids::AcquisitionId::new(format!(
                "qbit-{}:{}",
                client.as_str(),
                torrent.hash.to_ascii_lowercase()
            ))
            .ok()
        });
        let Some(id) = id else {
            skipped += 1;
            continue;
        };
        match row_for(torrent, client, now, id) {
            Some(row) => rows.push(row),
            None => skipped += 1,
        }
    }
    (rows, skipped)
}

/// Writes rows that are not stored yet. An `Invalid` insert is a duplicate id.
pub async fn import(
    repo: &dyn AcquisitionRepo,
    rows: Vec<Acquisition>,
) -> Result<Report, CoreError> {
    let mut report = Report::default();
    for row in rows {
        match repo.insert(&row).await {
            Ok(()) => report.imported += 1,
            Err(error) if error.class() == &ErrorClass::Invalid => report.existing += 1,
            Err(error) => {
                tracing::warn!(%error, id = %row.id, "cannot import a qBittorrent record");
                report.failed += 1;
            }
        }
    }
    Ok(report)
}

/// Reads every configured qBittorrent instance and imports its torrents.
pub async fn run(
    registry: &Registry,
    repo: Arc<dyn AcquisitionRepo>,
    clock: Arc<dyn Clock>,
) -> Result<Report, CoreError> {
    let mut report = Report::default();
    for live in registry.instances() {
        if live.plugin != super::PLUGIN {
            continue;
        }
        let Some(sync) = live
            .instance
            .extensions
            .get("qbit_sync")
            .and_then(|any| any.downcast_ref::<Arc<super::sync::QBitSync>>().cloned())
        else {
            continue;
        };
        let client_id = sync.client_id().await;
        let torrents = match sync.client().torrents().await {
            Ok(torrents) => torrents,
            Err(error) => {
                tracing::warn!(%error, instance = %live.name, "cannot read qBittorrent torrents");
                report.failed += 1;
                continue;
            }
        };
        let (rows, skipped) = rows_for(&torrents, &client_id, clock.now());
        report.skipped += skipped;
        let part = import(repo.as_ref(), rows).await?;
        report.imported += part.imported;
        report.existing += part.existing;
        report.failed += part.failed;
    }
    tracing::info!(
        imported = report.imported,
        existing = report.existing,
        skipped = report.skipped,
        failed = report.failed,
        "qBittorrent records imported"
    );
    Ok(report)
}

#[cfg(test)]
mod tests;
