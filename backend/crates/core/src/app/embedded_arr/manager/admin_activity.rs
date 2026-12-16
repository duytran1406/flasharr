//! Activity, wanted, history, and blocklist operations on [`EmbeddedLibraryManager`].

use std::collections::{HashMap, HashSet};

use serde::Deserialize;

use crate::{
    domain::{
        acquisition::{transition, Acquisition, AcquisitionEvent, AcquisitionState, Origin},
        ids::AcquisitionId,
        CoreError,
    },
    ports::{
        AcquisitionFilter, BlocklistItem, CommandTicket, HistoryItem, LibraryKind, PageRequest,
        QueueItem, SearchTarget, WantedItem,
    },
};

use super::{
    super::store_port::{
        CatalogBlocklistEntry, CatalogHistoryEntry, HistoryEventType, WantedJob, WantedReason,
        WantedState, WantedTargetKind,
    },
    write::{movie_media_ref, series_media_ref},
    EmbeddedLibraryManager,
};

#[derive(Deserialize)]
struct HeldCandidateTitle {
    title: Option<String>,
}

impl EmbeddedLibraryManager {
    pub(super) async fn queue_impl(&self) -> Result<Vec<QueueItem>, CoreError> {
        let mut items = Vec::new();
        let mut active_acq_ids = HashSet::new();

        if let Some(repo) = &self.acquisitions {
            let filter = AcquisitionFilter {
                states: vec![
                    AcquisitionState::Queued,
                    AcquisitionState::Resolving,
                    AcquisitionState::Downloading,
                    AcquisitionState::Placing,
                    AcquisitionState::Importing,
                    AcquisitionState::Paused,
                    AcquisitionState::Waiting,
                ],
                origin: None,
                text: None,
                batch: None,
            };
            let page = PageRequest {
                limit: 500,
                cursor: None,
            };
            let (acqs, _) = repo.list(&filter, &page).await?;
            for acq in acqs {
                if !acquisition_matches_kind(&acq, self.kind) {
                    continue;
                }
                active_acq_ids.insert(acq.id.as_str().to_owned());
                let qid = self
                    .queue_ids
                    .lock()
                    .map(|mut m| m.id_for(acq.id.as_str()))
                    .unwrap_or(1_000_000);
                items.push(acquisition_to_queue_item(&acq, qid, self.kind));
            }
        }

        let jobs = self.store.list_wanted_jobs(Some(self.kind)).await?;
        for job in jobs {
            if !matches!(job.state, WantedState::Held | WantedState::Searching) {
                continue;
            }
            if job
                .active_acq_id
                .as_ref()
                .is_some_and(|aid| active_acq_ids.contains(aid))
            {
                continue;
            }
            let title = self.describe_wanted_job(&job).await?;
            items.push(QueueItem {
                id: job.id,
                title,
                status: job.state.as_str().to_owned(),
                progress: 0.0,
                size: 0,
                size_left: 0,
                eta: 0,
                kind: self.kind,
            });
        }
        Ok(items)
    }

    async fn describe_wanted_job(&self, job: &WantedJob) -> Result<String, CoreError> {
        if let Some(raw_json) = &job.held_candidate_json {
            if let Ok(parsed) = serde_json::from_str::<HeldCandidateTitle>(raw_json) {
                if let Some(t) = parsed.title.filter(|t| !t.trim().is_empty()) {
                    return Ok(t);
                }
            }
        }
        if let Some(mid) = job.movie_id {
            if let Some(m) = self.store.get_movie(mid).await? {
                return Ok(m.title);
            }
        }
        if let Some(sid) = job.series_id {
            if let Some(s) = self.store.get_series(sid).await? {
                return Ok(match (job.season_number, job.episode_number) {
                    (Some(sn), Some(en)) => format!("{} - S{sn:02}E{en:02}", s.title),
                    (Some(sn), None) => format!("{} - Season {sn}", s.title),
                    _ => s.title,
                });
            }
        }
        Ok(job.target_key.clone())
    }

    pub(super) async fn remove_from_queue_impl(&self, queue_id: i64) -> Result<(), CoreError> {
        let mapped_acq = self.queue_ids.lock().ok().and_then(|m| m.acq_for(queue_id));
        if let (Some(acq_str), Some(repo)) = (mapped_acq, &self.acquisitions) {
            let acq_id = AcquisitionId::new(&acq_str)?;
            if let Some(mut acq) = repo.get(&acq_id).await? {
                let prev = acq.state;
                if let Ok(next_state) = transition(prev, AcquisitionEvent::Cancel) {
                    acq.state = next_state;
                    acq.updated_at = self.clock.now();
                    let _ = repo.save_if_state(&acq, prev).await?;
                } else {
                    repo.delete(&acq_id).await?;
                }
                return Ok(());
            }
        }

        if let Some(mut job) = self.store.get_wanted_job(queue_id).await? {
            if wanted_job_matches_kind(&job, self.kind) {
                job.state = WantedState::Paused;
                job.held_candidate_json = None;
                job.hold_until_ms = None;
                job.active_acq_id = None;
                self.store.upsert_wanted_job(&job, self.now_ms()).await?;
                return Ok(());
            }
        }
        Err(CoreError::not_found(format!(
            "Queue item {queue_id} not found."
        )))
    }

    pub(super) async fn grab_impl(&self, queue_id: i64) -> Result<(), CoreError> {
        let Some(mut job) = self.store.get_wanted_job(queue_id).await? else {
            return Err(CoreError::not_found(format!(
                "Queue item {queue_id} not found."
            )));
        };
        if !wanted_job_matches_kind(&job, self.kind) {
            return Err(CoreError::not_found(format!(
                "Queue item {queue_id} does not belong to {:?}.",
                self.kind
            )));
        }
        let now_ms = self.now_ms();
        let release_title = self.describe_wanted_job(&job).await?;
        job.state = WantedState::Grabbed;
        job.hold_until_ms = None;
        job.next_search_at = now_ms;
        self.store.upsert_wanted_job(&job, now_ms).await?;

        self.store
            .append_history(
                &CatalogHistoryEntry {
                    id: 0,
                    kind: self.kind,
                    movie_id: job.movie_id,
                    series_id: job.series_id,
                    season_number: job.season_number,
                    episode_number: job.episode_number,
                    event_type: HistoryEventType::Grabbed,
                    release_title,
                    quality_name: None,
                    score: None,
                    source_id: None,
                    dedupe_key: None,
                    info_hash: None,
                    acquisition_id: job.active_acq_id.clone(),
                    file_path: None,
                    message: Some("Held queue candidate promoted manually.".to_owned()),
                    created_at: now_ms,
                },
                now_ms,
            )
            .await?;

        if let Some(trigger) = &self.automation {
            trigger.trigger_grab_held(self.kind, queue_id).await?;
        }
        Ok(())
    }

    pub(super) async fn history_impl(&self) -> Result<Vec<HistoryItem>, CoreError> {
        let rows = self.store.list_history(self.kind, 200).await?;
        Ok(rows
            .into_iter()
            .map(|h| HistoryItem {
                id: h.id,
                title: h.release_title,
                event_type: h.event_type.as_str().to_owned(),
                quality: h.quality_name,
                downloaded: h.acquisition_id.or(h.file_path),
                kind: h.kind,
                failed: h.event_type == HistoryEventType::Failed,
            })
            .collect())
    }

    pub(super) async fn resolve_failed_import_impl(
        &self,
        history_id: i64,
    ) -> Result<(), CoreError> {
        let entry = self
            .store
            .get_history_entry(history_id)
            .await?
            .ok_or_else(|| CoreError::not_found(format!("History item {history_id} not found.")))?;
        if entry.kind != self.kind {
            return Err(CoreError::not_found(format!(
                "History item {history_id} does not belong to {:?}.",
                self.kind
            )));
        }

        let now_ms = self.now_ms();
        let dedupe_key = entry
            .dedupe_key
            .clone()
            .unwrap_or_else(|| format!("failed:{}", entry.release_title));
        self.store
            .add_blocklist(
                &CatalogBlocklistEntry {
                    id: 0,
                    kind: self.kind,
                    movie_id: entry.movie_id,
                    series_id: entry.series_id,
                    release_title: entry.release_title.clone(),
                    quality_name: entry.quality_name.clone(),
                    dedupe_key,
                    info_hash: entry.info_hash.clone(),
                    reason: "Failed import resolved; release blocklisted for failover.".to_owned(),
                    expires_at: None,
                    created_at: now_ms,
                },
                now_ms,
            )
            .await?;

        self.requeue_after_failed_history(&entry, now_ms).await
    }

    async fn requeue_after_failed_history(
        &self,
        entry: &CatalogHistoryEntry,
        now_ms: i64,
    ) -> Result<(), CoreError> {
        if let Some(movie_id) = entry.movie_id {
            self.store
                .upsert_wanted_job(
                    &WantedJob {
                        target_key: format!("movie:{movie_id}"),
                        kind: WantedTargetKind::Movie,
                        movie_id: Some(movie_id),
                        reason: WantedReason::RetryAfterFail,
                        state: WantedState::Wanted,
                        eligible_at: now_ms,
                        next_search_at: now_ms,
                        ..WantedJob::default()
                    },
                    now_ms,
                )
                .await?;
            if let (Some(trigger), Some(movie)) =
                (&self.automation, self.store.get_movie(movie_id).await?)
            {
                let media = movie_media_ref(&movie);
                let _ = trigger
                    .trigger_search(LibraryKind::Radarr, movie.id, &media, &SearchTarget::Movie)
                    .await?;
            }
        } else if let Some(series_id) = entry.series_id {
            let (t_kind, key, target) = match (entry.season_number, entry.episode_number) {
                (Some(s), Some(e)) => (
                    WantedTargetKind::Episode,
                    format!("ep:{series_id}:{s}:{e}"),
                    SearchTarget::Episode {
                        season: s,
                        episode: e,
                    },
                ),
                (Some(s), None) => (
                    WantedTargetKind::Season,
                    format!("season:{series_id}:{s}"),
                    SearchTarget::Season { season: s },
                ),
                _ => (
                    WantedTargetKind::Season,
                    format!("season:{series_id}:1"),
                    SearchTarget::Series,
                ),
            };
            self.store
                .upsert_wanted_job(
                    &WantedJob {
                        target_key: key,
                        kind: t_kind,
                        series_id: Some(series_id),
                        season_number: entry.season_number,
                        episode_number: entry.episode_number,
                        reason: WantedReason::RetryAfterFail,
                        state: WantedState::Wanted,
                        eligible_at: now_ms,
                        next_search_at: now_ms,
                        ..WantedJob::default()
                    },
                    now_ms,
                )
                .await?;
            if let (Some(trigger), Some(series)) =
                (&self.automation, self.store.get_series(series_id).await?)
            {
                let media = series_media_ref(&series);
                let _ = trigger
                    .trigger_search(LibraryKind::Sonarr, series.id, &media, &target)
                    .await?;
            }
        }
        Ok(())
    }

    pub(super) async fn blocklist_impl(&self) -> Result<Vec<BlocklistItem>, CoreError> {
        let rows = self.store.list_blocklist(self.kind).await?;
        Ok(rows
            .into_iter()
            .map(|b| BlocklistItem {
                id: b.id,
                title: b.release_title,
                quality: b.quality_name,
                kind: b.kind,
            })
            .collect())
    }

    pub(super) async fn remove_blocklist_impl(&self, blocklist_id: i64) -> Result<(), CoreError> {
        if self.store.remove_blocklist(self.kind, blocklist_id).await? {
            Ok(())
        } else {
            Err(CoreError::not_found(format!(
                "Blocklist item {blocklist_id} not found."
            )))
        }
    }

    pub(super) async fn clear_blocklist_impl(&self) -> Result<usize, CoreError> {
        self.store.clear_blocklist(self.kind).await
    }

    pub(super) async fn missing_impl(&self) -> Result<Vec<WantedItem>, CoreError> {
        self.query_wanted_items(false).await
    }

    pub(super) async fn cutoff_impl(&self) -> Result<Vec<WantedItem>, CoreError> {
        self.query_wanted_items(true).await
    }

    async fn query_wanted_items(&self, cutoff_only: bool) -> Result<Vec<WantedItem>, CoreError> {
        match self.kind {
            LibraryKind::Radarr => {
                let movies = self.store.list_movies().await?;
                Ok(movies
                    .into_iter()
                    .filter(|m| {
                        m.monitored
                            && if cutoff_only {
                                m.has_file && !m.cutoff_met
                            } else {
                                !m.has_file
                            }
                    })
                    .map(|m| WantedItem {
                        id: m.id,
                        title: m.title,
                        year: m.year,
                        kind: LibraryKind::Radarr,
                        monitored: m.monitored,
                        has_file: m.has_file,
                    })
                    .collect())
            }
            LibraryKind::Sonarr => self.query_series_wanted_items(cutoff_only).await,
        }
    }

    async fn query_series_wanted_items(
        &self,
        cutoff_only: bool,
    ) -> Result<Vec<WantedItem>, CoreError> {
        let mut items = Vec::new();
        for series in self.store.list_series().await? {
            if !series.monitored {
                continue;
            }
            let season_mon: HashMap<u32, bool> = self
                .store
                .list_seasons(series.id)
                .await?
                .into_iter()
                .map(|s| (s.season_number, s.monitored))
                .collect();
            for ep in self.store.list_episodes(series.id).await? {
                if ep.season_number == 0 || !ep.monitored {
                    continue;
                }
                if !season_mon.get(&ep.season_number).copied().unwrap_or(true) {
                    continue;
                }
                let matches = if cutoff_only {
                    ep.has_file && !ep.cutoff_met
                } else {
                    !ep.has_file
                };
                if matches {
                    let label = if ep.title.trim().is_empty() {
                        format!(
                            "{} - S{:02}E{:02}",
                            series.title, ep.season_number, ep.episode_number
                        )
                    } else {
                        format!(
                            "{} - S{:02}E{:02} - {}",
                            series.title, ep.season_number, ep.episode_number, ep.title
                        )
                    };
                    items.push(WantedItem {
                        id: ep.id,
                        title: label,
                        year: series.year,
                        kind: LibraryKind::Sonarr,
                        monitored: true,
                        has_file: ep.has_file,
                    });
                }
            }
        }
        Ok(items)
    }

    pub(super) async fn search_missing_impl(
        &self,
        cutoff: bool,
    ) -> Result<CommandTicket, CoreError> {
        let now_ms = self.now_ms();
        let jobs = self.store.list_wanted_jobs(Some(self.kind)).await?;
        let mut stagger_idx = 0i64;

        for mut job in jobs {
            let matches_reason = if cutoff {
                job.reason == WantedReason::CutoffUnmet
            } else {
                job.reason == WantedReason::Missing || job.reason == WantedReason::RetryAfterFail
            };
            if matches_reason && job.state != WantedState::Paused {
                job.state = WantedState::Wanted;
                job.next_search_at = now_ms.saturating_add(stagger_idx.saturating_mul(2_000));
                stagger_idx += 1;
                self.store.upsert_wanted_job(&job, now_ms).await?;
            }
        }

        if let Some(trigger) = &self.automation {
            return trigger.trigger_search_missing(self.kind, cutoff).await;
        }
        Ok(self.next_command_ticket(if cutoff {
            "search_cutoff"
        } else {
            "search_missing"
        }))
    }
}

fn acquisition_matches_kind(acq: &Acquisition, kind: LibraryKind) -> bool {
    if let Some(media) = &acq.media {
        return media.kind == kind.media_kind();
    }
    matches!(
        (kind, acq.origin),
        (LibraryKind::Radarr, Origin::Radarr) | (LibraryKind::Sonarr, Origin::Sonarr)
    )
}

fn wanted_job_matches_kind(job: &WantedJob, kind: LibraryKind) -> bool {
    match kind {
        LibraryKind::Radarr => job.kind == WantedTargetKind::Movie,
        LibraryKind::Sonarr => job.kind != WantedTargetKind::Movie,
    }
}

fn acquisition_to_queue_item(acq: &Acquisition, qid: i64, kind: LibraryKind) -> QueueItem {
    let (done, total, bps) = acq.progress.map_or((0u64, 0u64, 0u64), |p| {
        (p.done_bytes, p.total_bytes.unwrap_or(0), p.bytes_per_sec)
    });
    let progress = if total > 0 {
        ((done as f64 / total as f64) * 100.0).clamp(0.0, 100.0)
    } else {
        0.0
    };
    let left_u64 = total.saturating_sub(done);
    let eta = if bps > 0 && left_u64 > 0 {
        i64::try_from(left_u64 / bps).unwrap_or(i64::MAX)
    } else {
        0
    };
    let status = match acq.state {
        AcquisitionState::Queued => "queued",
        AcquisitionState::Resolving => "resolving",
        AcquisitionState::Downloading => "downloading",
        AcquisitionState::Placing => "placing",
        AcquisitionState::Importing => "importing",
        AcquisitionState::Paused => "paused",
        AcquisitionState::Waiting => "waiting",
        AcquisitionState::Completed => "completed",
        AcquisitionState::Failed => "failed",
        AcquisitionState::Cancelled => "cancelled",
    };

    QueueItem {
        id: qid,
        title: acq.title.clone(),
        status: status.to_owned(),
        progress,
        size: i64::try_from(total).unwrap_or(i64::MAX),
        size_left: i64::try_from(left_u64).unwrap_or(i64::MAX),
        eta,
        kind,
    }
}
