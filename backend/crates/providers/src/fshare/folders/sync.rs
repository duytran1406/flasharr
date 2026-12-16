//! Sync orchestration: schedule-based, startup, and on-demand (task M3-4 B).
//!
//! One sync at a time (rule 36). The sync status is reset at startup from
//! "syncing" to "failed" (rule 47, FIX). Error strings are persisted to
//! `catalog_meta` so they survive a restart (rule 48, FIX). A failed source
//! keeps its previous items because the caller never calls `remove_missing`
//! for it (rule 41, FIX).

use std::{
    collections::HashMap,
    sync::{Arc, Mutex, PoisonError},
    time::Duration,
};

use flasharr_core::{
    domain::{ids::SourceId, CoreError},
    ports::catalog::{CatalogIndex, CatalogMeta},
};
use tokio_util::sync::CancellationToken;

use super::{
    client::FolderClient,
    crawler::{crawl_source, FolderSnapshots, SOURCE_CONCURRENCY},
    model::FolderSource,
};

const STALENESS_SECS: i64 = 86_400;
const META_LAST_SYNC: &str = "last_sync";
const META_SYNC_STATUS: &str = "sync_status";
const META_TOTAL_ITEMS: &str = "total_items";
const META_LAST_ERROR: &str = "last_error";
const META_SYNC_ERRORS: &str = "last_sync_errors";
/// Prefix of the per-source folder snapshot key in `catalog_meta`.
const META_FOLDERS_PREFIX: &str = "folders:";
const STATUS_IDLE: &str = "idle";
const STATUS_SYNCING: &str = "syncing";
const STATUS_FAILED: &str = "failed";

/// A source as seen by the sync service.
#[derive(Debug, Clone)]
pub struct SourceRecord {
    pub source_id: SourceId,
    pub source: FolderSource,
    /// True when the crawl may skip folders whose page-1 `modified` is
    /// unchanged since the last crawl ("only changed" mode, rule 43).
    pub incremental: bool,
}

/// The in-memory sync state. `Mutex` is never held across `.await`.
#[derive(Debug, Default)]
pub struct SyncState {
    pub phase: String,
    pub total_sources: usize,
    pub completed_sources: usize,
    pub items_found: usize,
    pub errors: Vec<String>,
}

/// The sync service: runs syncs and exposes the status.
///
/// It owns the Fshare web base so callers never name a `reqwest` type: the
/// server crate does not depend on `reqwest`.
pub struct SyncService<M: CatalogMeta, I: CatalogIndex> {
    meta: Arc<M>,
    index: Arc<I>,
    web_base: reqwest::Url,
    lock: tokio::sync::Mutex<()>,
    state: Arc<Mutex<SyncState>>,
}

impl<M: CatalogMeta + 'static, I: CatalogIndex + 'static> SyncService<M, I> {
    /// A service against the real Fshare web site.
    pub fn new(meta: Arc<M>, index: Arc<I>) -> Result<Self, CoreError> {
        let web_base = web_base_fshare()?;
        Ok(Self::with_web_base(meta, index, web_base))
    }

    /// A service against another host, for tests.
    pub fn with_web_base(meta: Arc<M>, index: Arc<I>, web_base: reqwest::Url) -> Self {
        Self {
            meta,
            index,
            web_base,
            lock: tokio::sync::Mutex::new(()),
            state: Arc::new(Mutex::new(SyncState::default())),
        }
    }

    /// The current in-memory state (for status endpoints).
    pub fn state(&self) -> SyncState {
        let guard = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        SyncState {
            phase: guard.phase.clone(),
            total_sources: guard.total_sources,
            completed_sources: guard.completed_sources,
            items_found: guard.items_found,
            errors: guard.errors.clone(),
        }
    }

    /// Sets the in-memory state. The `Mutex` is locked, updated, and released
    /// before any `.await`; never held across one (rule, no std Mutex across await).
    fn set_state(&self, f: impl FnOnce(&mut SyncState)) {
        f(&mut self.state.lock().unwrap_or_else(PoisonError::into_inner));
    }

    /// Rule 47 FIX: at startup, if the status is "syncing" that means the
    /// process crashed mid-sync. Reset it to "failed" so callers do not see
    /// a perpetual "syncing" status.
    pub async fn reset_stale_status(&self) {
        if let Ok(Some(status)) = self.meta.get_meta(META_SYNC_STATUS).await {
            if status == STATUS_SYNCING {
                tracing::warn!(
                    "catalog sync status was 'syncing' at startup; resetting to 'failed'"
                );
                let _ = self.meta.set_meta(META_SYNC_STATUS, STATUS_FAILED).await;
            }
        }
    }

    /// True when the catalog is empty or the last sync is older than 24 h.
    pub async fn is_stale(&self) -> bool {
        // "Empty" is the item count of the last sync; the port has no
        // "any item" query, and `total_items` is written after every sync.
        let total_items = self
            .meta
            .get_meta(META_TOTAL_ITEMS)
            .await
            .ok()
            .flatten()
            .and_then(|s| s.parse::<usize>().ok())
            .unwrap_or(0);
        if total_items == 0 {
            return true;
        }
        let last = self
            .meta
            .get_meta(META_LAST_SYNC)
            .await
            .ok()
            .flatten()
            .and_then(|s| s.parse::<i64>().ok());
        match last {
            None => true,
            Some(ts) => {
                let now = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs() as i64)
                    .unwrap_or(0);
                now - ts > STALENESS_SECS
            }
        }
    }

    /// Runs an incremental sync against `sources`, blocking concurrent syncs.
    /// Returns the number of items indexed. A failed source keeps its old items.
    pub async fn sync(&self, sources: Vec<SourceRecord>) -> Result<usize, CoreError> {
        self.sync_with_mode(sources, true).await
    }

    /// Starts a sync in the background and answers `Ok` when it was started.
    ///
    /// A sync that is already running is a conflict: the caller answers 409.
    /// The spawned task owns the service for its run; dropping the future
    /// cancels the work (the ports' contract).
    pub fn try_start(self: &Arc<Self>, sources: Vec<SourceRecord>) -> Result<(), CoreError> {
        self.try_start_and_then(sources, |_| async {})
    }

    /// Starts a sync in the background and invokes `on_done` once `sync` finishes cleanly.
    pub fn try_start_and_then<F, Fut>(
        self: &Arc<Self>,
        sources: Vec<SourceRecord>,
        on_done: F,
    ) -> Result<(), CoreError>
    where
        F: FnOnce(usize) -> Fut + Send + 'static,
        Fut: std::future::Future<Output = ()> + Send + 'static,
    {
        // The lock is taken and released here, so the spawned task takes it
        // again when it runs; a second start in between answers a conflict.
        if self.lock.try_lock().is_err() {
            return Err(CoreError::new(
                flasharr_core::domain::ErrorClass::Permanent,
                "a catalog sync is already running",
            ));
        }
        let service = Arc::clone(self);
        tokio::spawn(async move {
            match service.sync(sources).await {
                Ok(count) => on_done(count).await,
                Err(error) => tracing::error!(%error, "catalog sync failed"),
            }
        });
        Ok(())
    }

    /// The sync body: `incremental` picks the "only changed" crawl (rule 43)
    /// over the full re-crawl. A failed source keeps its old items.
    pub async fn sync_with_mode(
        &self,
        sources: Vec<SourceRecord>,
        incremental: bool,
    ) -> Result<usize, CoreError> {
        let _guard = self.lock.try_lock().map_err(|_| {
            CoreError::new(
                flasharr_core::domain::ErrorClass::Permanent,
                "a catalog sync is already running",
            )
        })?;
        let _ = self.meta.set_meta(META_SYNC_STATUS, STATUS_SYNCING).await;
        self.set_state(|s| {
            s.phase = "scanning".to_owned();
            s.total_sources = sources.len();
            s.completed_sources = 0;
            s.items_found = 0;
            s.errors.clear();
        });
        let client = Arc::new(FolderClient::new(self.web_base.clone())?);
        let total_sources = sources.len();
        let (total_items, all_errors) = self.run_chunks(sources, &client, incremental).await?;
        self.write_meta(total_items, &all_errors).await;
        tracing::info!(total_sources, total_items, "catalog sync complete");
        Ok(total_items)
    }

    /// Crawls the sources in chunks and writes items to the index.
    async fn run_chunks(
        &self,
        sources: Vec<SourceRecord>,
        client: &Arc<FolderClient>,
        incremental: bool,
    ) -> Result<(usize, Vec<String>), CoreError> {
        let mut all_errors: Vec<String> = Vec::new();
        let mut total_items: usize = 0;
        let chunks: Vec<_> = sources
            .chunks(SOURCE_CONCURRENCY)
            .map(|s| s.to_vec())
            .collect();
        for chunk in chunks {
            // Load each source's folder snapshots before the crawl; the meta
            // reads happen before any index write and the map is not shared
            // across tasks.
            let mut loaded: Vec<(SourceRecord, FolderSnapshots)> = Vec::new();
            for mut rec in chunk {
                let snapshots = if incremental && rec.incremental {
                    self.load_snapshots(&rec.source_id).await?
                } else {
                    HashMap::new()
                };
                rec.incremental = incremental && rec.incremental;
                loaded.push((rec, snapshots));
            }
            let futures: Vec<_> = loaded
                .into_iter()
                .map(|(rec, snapshots)| {
                    let client = Arc::clone(client);
                    async move {
                        (
                            rec.source_id.clone(),
                            crawl_source(
                                &client,
                                &rec.source,
                                &rec.source_id,
                                &snapshots,
                                rec.incremental,
                            )
                            .await,
                        )
                    }
                })
                .collect();
            let results = futures_util::future::join_all(futures).await;
            for (source_id, outcome) in results {
                total_items += outcome.items.len();
                if !outcome.failed {
                    self.index.upsert(&outcome.items).await?;
                    // A successful crawl replaces the source's items: the
                    // skipped folders' ids come back through the snapshots,
                    // so `remove_missing` keeps them (rule 43).
                    let mut keep: Vec<String> = outcome
                        .items
                        .iter()
                        .map(|i| i.source_item_id.clone())
                        .collect();
                    for snapshot in outcome.folders.values() {
                        if snapshot.item_ids.iter().all(|id| !keep.contains(id)) {
                            keep.extend(snapshot.item_ids.iter().cloned());
                        }
                    }
                    self.index.remove_missing(&source_id, &keep).await?;
                    self.save_snapshots(&source_id, &outcome.folders).await?;
                } else {
                    // B-FSH-01 / rule 41: failed source keeps previous items.
                    all_errors.extend(outcome.errors.clone());
                    tracing::warn!(
                        source_id = %source_id,
                        errors = ?outcome.errors,
                        "source crawl failed; retaining previous items"
                    );
                }
                self.set_state(|s| {
                    s.completed_sources += 1;
                    s.items_found += outcome.items.len();
                    s.errors.extend(outcome.errors);
                });
            }
        }
        Ok((total_items, all_errors))
    }

    /// Reads one source's stored folder snapshots (rule 43).
    async fn load_snapshots(&self, source_id: &SourceId) -> Result<FolderSnapshots, CoreError> {
        let key = format!("{META_FOLDERS_PREFIX}{}", source_id.as_str());
        match self.meta.get_meta(&key).await? {
            Some(json) => Ok(serde_json::from_str(&json).unwrap_or_default()),
            None => Ok(HashMap::new()),
        }
    }

    /// Stores one source's folder snapshots (rule 43).
    async fn save_snapshots(
        &self,
        source_id: &SourceId,
        snapshots: &FolderSnapshots,
    ) -> Result<(), CoreError> {
        let key = format!("{META_FOLDERS_PREFIX}{}", source_id.as_str());
        let json = serde_json::to_string(snapshots)
            .map_err(|_| CoreError::permanent("cannot serialise folder snapshots"))?;
        self.meta.set_meta(&key, &json).await
    }

    /// Writes sync metadata after a sync completes (rules 47 and 48 FIX).
    async fn write_meta(&self, total_items: usize, errors: &[String]) {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        let status = if errors.is_empty() {
            STATUS_IDLE
        } else {
            STATUS_FAILED
        };
        let _ = self.meta.set_meta(META_SYNC_STATUS, status).await;
        let _ = self.meta.set_meta(META_LAST_SYNC, &now.to_string()).await;
        let _ = self
            .meta
            .set_meta(META_TOTAL_ITEMS, &total_items.to_string())
            .await;
        // Rule 48 FIX: persist the error list so it survives a restart.
        let errors_json = serde_json::to_string(errors).unwrap_or_default();
        let _ = self.meta.set_meta(META_SYNC_ERRORS, &errors_json).await;
        if errors.is_empty() {
            let _ = self.meta.set_meta(META_LAST_ERROR, "").await;
        } else {
            let _ = self
                .meta
                .set_meta(META_LAST_ERROR, &errors.join("; "))
                .await;
        }
    }

    /// Background sync task: at startup if stale, then daily at ~01:00.
    /// Logs errors; never fails the task.
    pub async fn run_background(
        self: Arc<Self>,
        sources_fn: impl Fn() -> Vec<SourceRecord> + Send + Sync + 'static,
        token: CancellationToken,
    ) {
        self.reset_stale_status().await;
        if self.is_stale().await {
            tracing::info!("catalog is stale; running initial sync");
            // The first sync is a full crawl: there is no snapshot to skip on.
            let result = self.sync_with_mode(sources_fn(), false).await;
            if let Err(error) = result {
                tracing::error!(%error, "initial catalog sync failed");
            }
        }
        loop {
            let next = next_daily_tick();
            tokio::select! {
                () = tokio::time::sleep(next) => {
                    tracing::info!("running nightly catalog sync");
                    // The nightly sync is incremental: unchanged folders are
                    // skipped (rule 43).
                    let result = self
                        .sync_with_mode(sources_fn(), true)
                        .await;
                    if let Err(error) = result {
                        tracing::error!(%error, "nightly catalog sync failed");
                    }
                }
                () = token.cancelled() => {
                    tracing::debug!("catalog sync task stopping");
                    break;
                }
            }
        }
    }
}

/// The real Fshare web site.
pub fn web_base_fshare() -> Result<reqwest::Url, CoreError> {
    reqwest::Url::parse("https://www.fshare.vn")
        .map_err(|_| CoreError::permanent("invalid built-in Fshare URL"))
}

/// Remaining time until 01:00 local tomorrow (approximate; sufficient for a
/// nightly trigger; not timezone-aware beyond the system clock).
fn next_daily_tick() -> Duration {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let seconds_in_day = secs % 86_400;
    let target_offset = 3_600; // 01:00 UTC
    let remaining = if seconds_in_day < target_offset as u64 {
        target_offset - seconds_in_day as i64
    } else {
        86_400 - seconds_in_day as i64 + target_offset
    };
    Duration::from_secs(remaining.max(60) as u64)
}

#[cfg(test)]
#[path = "sync_tests.rs"]
mod tests;
