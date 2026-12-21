//! Loop 5 (`EventBus` subscriber on `Topic::Acquisition`): Zero-poll failover
//! (`Failed` -> `'failed'` history + `dedupe_key`/`info_hash` blocklist +
//! `RetryAfterFail` reset + immediate second-best candidate grab) and post-import
//! trigger (`Completed` -> [`super::ports::PostImportHook`]).

use std::{future::Future, sync::Arc};

use tokio::sync::broadcast::error::RecvError;

use crate::{
    app::{
        embedded_arr::store_port::{
            CatalogBlocklistEntry, CatalogHistoryEntry, HistoryEventType, WantedJob, WantedReason,
            WantedState, WantedTargetKind,
        },
        events::Replay,
    },
    domain::{
        acquisition::{AcquisitionState, Origin},
        event::{DomainEvent, Topic},
        ids::AcquisitionId,
        media::MediaKind,
        CoreError,
    },
    ports::LibraryKind,
};

use super::{judge_support::TrackedGrab, ports::PostImportContext, EmbeddedArrScheduler};

impl EmbeddedArrScheduler {
    /// Processes a single [`DomainEvent`] from `Topic::Acquisition`.
    ///
    /// - `AcquisitionState::Failed`: records `'failed'` in `release_history`, inserts
    ///   `dedupe_key` / `info_hash` into `blocklist`, resets tied `wanted_jobs` to
    ///   `Wanted` (`RetryAfterFail`, immediately eligible), and triggers an immediate
    ///   zero-poll failover search & grab for the next best candidate!
    /// - `AcquisitionState::Completed`: resolves imported `CatalogFile`s and invokes
    ///   [`super::ports::PostImportHook`] once per completed acquisition!
    /// - Active non-terminal states (`Queued`, `Downloading`, etc.): clears failure dedupe
    ///   in case an operator manually retried an acquisition.
    pub async fn handle_acquisition_event(&self, event: &DomainEvent) -> Result<(), CoreError> {
        let DomainEvent::AcquisitionChanged {
            id,
            state,
            fallback_reason,
            ..
        } = event
        else {
            return Ok(());
        };

        match state {
            AcquisitionState::Failed => {
                self.on_acquisition_failed(id, fallback_reason.as_deref())
                    .await
            }
            AcquisitionState::Completed => self.on_acquisition_completed(id).await,
            AcquisitionState::Queued
            | AcquisitionState::Resolving
            | AcquisitionState::Downloading => {
                self.clear_failure_dedupe(id.as_str());
                Ok(())
            }
            _ => Ok(()),
        }
    }

    async fn on_acquisition_failed(
        &self,
        acq_id: &AcquisitionId,
        reason_hint: Option<&str>,
    ) -> Result<(), CoreError> {
        let acq_str = acq_id.as_str();
        let Some((grab, tied_jobs)) = self.resolve_failed_grab_context(acq_id).await? else {
            return Ok(());
        };
        if !self.claim_failure_once(acq_str) {
            return Ok(());
        }

        let now_ms = self.now_ms();
        let reason_msg = reason_hint
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("Acquisition failed; blocklisted for automatic failover.")
            .to_owned();

        self.store
            .append_history(
                &CatalogHistoryEntry {
                    id: 0,
                    kind: grab.kind,
                    movie_id: grab.movie_id,
                    series_id: grab.series_id,
                    season_number: grab.season_number,
                    episode_number: grab.episode_number,
                    event_type: HistoryEventType::Failed,
                    release_title: grab.release_title.clone(),
                    quality_name: (!grab.quality_name.is_empty())
                        .then_some(grab.quality_name.clone()),
                    score: (grab.total_score != 0).then_some(grab.total_score),
                    source_id: (!grab.source_id.is_empty()).then_some(grab.source_id.clone()),
                    dedupe_key: Some(grab.dedupe_key.clone()),
                    info_hash: grab.info_hash.clone(),
                    acquisition_id: Some(acq_str.to_owned()),
                    file_path: None,
                    message: Some(reason_msg.clone()),
                    created_at: now_ms,
                },
                now_ms,
            )
            .await?;

        self.store
            .add_blocklist(
                &CatalogBlocklistEntry {
                    id: 0,
                    kind: grab.kind,
                    movie_id: grab.movie_id,
                    series_id: grab.series_id,
                    release_title: grab.release_title,
                    quality_name: (!grab.quality_name.is_empty()).then_some(grab.quality_name),
                    dedupe_key: grab.dedupe_key,
                    info_hash: grab.info_hash,
                    reason: reason_msg.clone(),
                    expires_at: None,
                    created_at: now_ms,
                },
                now_ms,
            )
            .await?;

        let reset_jobs = self
            .reset_failed_wanted_jobs(tied_jobs, &grab.target_keys, &reason_msg, now_ms)
            .await?;

        if self.config.auto_failover_grab
            && !reset_jobs.is_empty()
            && self.is_auto_grab_enabled().await
        {
            let _ = self.execute_wanted_batch(reset_jobs, now_ms).await?;
        }
        Ok(())
    }

    async fn resolve_failed_grab_context(
        &self,
        acq_id: &AcquisitionId,
    ) -> Result<Option<(TrackedGrab, Vec<WantedJob>)>, CoreError> {
        let acq_str = acq_id.as_str();
        let all_jobs = self.store.list_wanted_jobs(None).await?;
        let tied_jobs: Vec<WantedJob> = all_jobs
            .iter()
            .filter(|j| j.active_acq_id.as_deref() == Some(acq_str))
            .cloned()
            .collect();

        if let Some(tracked) = self.get_tracked_grab(acq_str) {
            let jobs = if tied_jobs.is_empty() {
                all_jobs
                    .into_iter()
                    .filter(|j| tracked.target_keys.contains(&j.target_key))
                    .collect()
            } else {
                tied_jobs
            };
            return Ok(Some((tracked, jobs)));
        }

        self.reconstruct_grab_from_store(acq_id, tied_jobs).await
    }

    async fn reconstruct_grab_from_store(
        &self,
        acq_id: &AcquisitionId,
        tied_jobs: Vec<WantedJob>,
    ) -> Result<Option<(TrackedGrab, Vec<WantedJob>)>, CoreError> {
        let acq_str = acq_id.as_str();
        let hist_hit = self.find_grabbed_history_by_acq(acq_str).await?;
        let repo_acq = match &self.acquisitions_repo {
            Some(repo) => repo.get(acq_id).await.ok().flatten(),
            None => None,
        };
        if tied_jobs.is_empty() && hist_hit.is_none() {
            return Ok(None);
        }
        let grab =
            build_reconstructed_grab(acq_str, &tied_jobs, hist_hit.as_ref(), repo_acq.as_ref());
        Ok(Some((grab, tied_jobs)))
    }

    async fn find_grabbed_history_by_acq(
        &self,
        acq_str: &str,
    ) -> Result<Option<CatalogHistoryEntry>, CoreError> {
        for kind in [LibraryKind::Radarr, LibraryKind::Sonarr] {
            let rows = self.store.list_history(kind, 200).await?;
            if let Some(found) = rows.into_iter().find(|h| {
                h.acquisition_id.as_deref() == Some(acq_str)
                    && h.event_type == HistoryEventType::Grabbed
            }) {
                return Ok(Some(found));
            }
        }
        Ok(None)
    }

    async fn reset_failed_wanted_jobs(
        &self,
        tied_jobs: Vec<WantedJob>,
        fallback_keys: &[String],
        reason_msg: &str,
        now_ms: i64,
    ) -> Result<Vec<WantedJob>, CoreError> {
        let mut jobs = tied_jobs;
        if jobs.is_empty() && !fallback_keys.is_empty() {
            let all = self.store.list_wanted_jobs(None).await?;
            jobs = all
                .into_iter()
                .filter(|j| fallback_keys.contains(&j.target_key))
                .collect();
        }
        let mut reset = Vec::with_capacity(jobs.len());
        for mut job in jobs {
            job.state = WantedState::Wanted;
            job.reason = WantedReason::RetryAfterFail;
            job.active_acq_id = None;
            job.held_candidate_json = None;
            job.hold_until_ms = None;
            job.eligible_at = job.eligible_at.min(now_ms);
            job.next_search_at = now_ms;
            job.last_error = Some(reason_msg.to_owned());
            let saved = self.store.upsert_wanted_job(&job, now_ms).await?;
            reset.push(saved);
        }
        Ok(reset)
    }

    async fn on_acquisition_completed(&self, acq_id: &AcquisitionId) -> Result<(), CoreError> {
        let Some(hook) = &self.post_import_hook else {
            return Ok(());
        };
        let acq_str = acq_id.as_str();
        let files = self.store.find_files_by_acquisition(acq_str).await?;
        let tracked = self.get_tracked_grab(acq_str);

        let is_embedded_acq = !files.is_empty()
            || tracked.is_some()
            || self.is_library_origin_acquisition(acq_id).await;
        if !is_embedded_acq || !self.claim_completion_once(acq_str) {
            return Ok(());
        }

        let was_upgrade = self
            .detect_upgrade_from_history(acq_str, tracked.as_ref(), &files)
            .await?;
        let ctx = PostImportContext {
            acquisition_id: acq_id.clone(),
            files,
            languages: self.config.subtitle_languages.clone(),
            was_upgrade,
        };
        hook.on_imported(&ctx).await
    }

    async fn is_library_origin_acquisition(&self, acq_id: &AcquisitionId) -> bool {
        let Some(repo) = &self.acquisitions_repo else {
            return false;
        };
        let Ok(Some(acq)) = repo.get(acq_id).await else {
            return false;
        };
        acq.media.is_some() || matches!(acq.origin, Origin::Radarr | Origin::Sonarr)
    }

    async fn detect_upgrade_from_history(
        &self,
        acq_str: &str,
        tracked: Option<&TrackedGrab>,
        files: &[crate::app::embedded_arr::store_port::CatalogFile],
    ) -> Result<bool, CoreError> {
        let kinds: Vec<LibraryKind> = if let Some(first) = files.first() {
            vec![if first.series_id.is_some() {
                LibraryKind::Sonarr
            } else {
                LibraryKind::Radarr
            }]
        } else if let Some(g) = tracked {
            vec![g.kind]
        } else {
            vec![LibraryKind::Radarr, LibraryKind::Sonarr]
        };

        for kind in kinds {
            let rows = self.store.list_history(kind, 100).await?;
            if rows.iter().any(|h| {
                h.acquisition_id.as_deref() == Some(acq_str)
                    && h.event_type == HistoryEventType::Upgraded
            }) {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Supervised background subscriber on `EventBus` (`Topic::Acquisition`) driving
    /// zero-poll failover and post-import Bazarr-lite / Jellyfin-Emby hooks.
    pub async fn run_acquisition_event_loop(
        self: Arc<Self>,
        cancel: impl Future<Output = ()> + Send,
    ) {
        tokio::pin!(cancel);
        let Some(bus) = self.bus.clone() else {
            cancel.await;
            return;
        };
        let mut rx = bus.receiver();
        let topic_key = Topic::Acquisition.key();
        let mut last_seq = match bus.replay(&topic_key, None) {
            Replay::Events { latest, .. } | Replay::Gap { latest } => latest,
        };

        loop {
            tokio::select! {
                biased;
                () = &mut cancel => return,
                recv = rx.recv() => {
                    match recv {
                        Ok(env) => {
                            if env.topic == Topic::Acquisition {
                                last_seq = env.seq;
                                if let Err(err) = self.handle_acquisition_event(&env.event).await {
                                    tracing::warn!(%err, "embedded-arr acquisition event handler failed");
                                }
                            }
                        }
                        Err(RecvError::Lagged(_)) => {
                            self.replay_missed_acquisition_events(&bus, &topic_key, &mut last_seq).await;
                        }
                        Err(RecvError::Closed) => return,
                    }
                }
            }
        }
    }

    async fn replay_missed_acquisition_events(
        &self,
        bus: &crate::app::events::EventBus,
        topic_key: &str,
        last_seq: &mut u64,
    ) {
        match bus.replay(topic_key, Some(*last_seq)) {
            Replay::Events { events, latest } => {
                for env in events {
                    *last_seq = env.seq;
                    if let Err(err) = self.handle_acquisition_event(&env.event).await {
                        tracing::warn!(%err, "embedded-arr replayed acquisition event failed");
                    }
                }
                *last_seq = latest;
            }
            Replay::Gap { latest } => {
                *last_seq = latest;
            }
        }
    }
}

fn build_reconstructed_grab(
    acq_str: &str,
    tied_jobs: &[WantedJob],
    hist_hit: Option<&CatalogHistoryEntry>,
    repo_acq: Option<&crate::domain::acquisition::Acquisition>,
) -> TrackedGrab {
    let lead_job = tied_jobs.first();
    let kind = hist_hit
        .map(|h| h.kind)
        .or_else(|| {
            lead_job.map(|j| match j.kind {
                WantedTargetKind::Movie => LibraryKind::Radarr,
                _ => LibraryKind::Sonarr,
            })
        })
        .unwrap_or(LibraryKind::Radarr);
    let dedupe_key = hist_hit
        .and_then(|h| h.dedupe_key.clone())
        .or_else(|| repo_acq.map(|a| a.locator.dedupe_key()))
        .unwrap_or_else(|| format!("acq:{acq_str}"));
    let info_hash = hist_hit
        .and_then(|h| h.info_hash.clone())
        .or_else(|| repo_acq.and_then(|a| a.locator.info_hash().map(|h| h.as_str().to_owned())));
    let release_title = hist_hit
        .map(|h| h.release_title.clone())
        .or_else(|| repo_acq.map(|a| a.title.clone()))
        .unwrap_or_else(|| format!("Acquisition {acq_str}"));

    TrackedGrab {
        kind,
        movie_id: hist_hit
            .and_then(|h| h.movie_id)
            .or_else(|| lead_job.and_then(|j| j.movie_id)),
        series_id: hist_hit
            .and_then(|h| h.series_id)
            .or_else(|| lead_job.and_then(|j| j.series_id)),
        season_number: hist_hit
            .and_then(|h| h.season_number)
            .or_else(|| lead_job.and_then(|j| j.season_number)),
        episode_number: hist_hit
            .and_then(|h| h.episode_number)
            .or_else(|| lead_job.and_then(|j| j.episode_number)),
        target_keys: tied_jobs.iter().map(|j| j.target_key.clone()).collect(),
        release_title,
        quality_name: hist_hit
            .and_then(|h| h.quality_name.clone())
            .unwrap_or_default(),
        total_score: hist_hit.and_then(|h| h.score).unwrap_or(0),
        source_id: hist_hit
            .and_then(|h| h.source_id.clone())
            .unwrap_or_default(),
        dedupe_key,
        info_hash,
    }
}

#[allow(dead_code)]
fn _kind_from_media(kind: MediaKind) -> LibraryKind {
    match kind {
        MediaKind::Movie => LibraryKind::Radarr,
        MediaKind::Series => LibraryKind::Sonarr,
    }
}
