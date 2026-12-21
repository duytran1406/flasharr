//! Loop 3 (`30 min` interval): Staggered due `wanted_jobs` search & grab runner
//! with `>= 3` missing-episode `Target::Season` pack grouping and `Target::Episode` fallback.

use std::{collections::BTreeMap, future::Future, sync::Arc, time::Duration};

use crate::{
    app::embedded_arr::store_port::{
        CatalogEpisode, CatalogFile, CatalogSeries, WantedJob, WantedReason, WantedState,
        WantedTargetKind,
    },
    domain::{
        media::{MediaRef, Target},
        CoreError,
    },
    ports::{LibraryKind, SearchTarget},
};

use super::{
    judge_support::{
        find_installed_episode_file, is_valid_season_pack, load_active_blocklist,
        load_installed_movie_file, load_profile_rules, movie_media_and_aliases,
        series_media_and_aliases, JudgeTargetCtx, TargetDecision,
    },
    ports::{
        AutomatedCandidate, AutomatedSearchExecutor, AutomatedSearchRequest, WantedTickReport,
    },
    EmbeddedArrScheduler,
};

impl EmbeddedArrScheduler {
    /// Single deterministic pass of the wanted/cutoff search loop across both movies and series.
    pub async fn tick_wanted(&self) -> Result<WantedTickReport, CoreError> {
        self.tick_wanted_for_kind(None).await
    }

    /// Single deterministic pass of the wanted/cutoff search loop filtered to `filter_kind`.
    pub async fn tick_wanted_for_kind(
        &self,
        filter_kind: Option<LibraryKind>,
    ) -> Result<WantedTickReport, CoreError> {
        let now_ms = self.now_ms();
        self.record_task_execution("wanted_search", now_ms);
        if !self.is_auto_grab_enabled().await {
            tracing::debug!("auto-grab disabled; skipping wanted search tick");
            return Ok(WantedTickReport::default());
        }
        let _ = self.store.promote_due_air_date_gates(now_ms).await?;

        let due = self
            .collect_due_wanted_jobs(filter_kind, now_ms, self.config.wanted_batch_limit)
            .await?;
        self.execute_wanted_batch(due, now_ms).await
    }

    /// Immediate search triggered by `EmbeddedLibraryManager::add(..., search_on_add: true)`,
    /// `EmbeddedLibraryManager::search(...)`, or zero-poll failover.
    pub(super) async fn search_specific_target(
        &self,
        kind: LibraryKind,
        library_id: i64,
        _media: &MediaRef,
        target: &SearchTarget,
    ) -> Result<WantedTickReport, CoreError> {
        let now_ms = self.now_ms();
        let jobs = self.store.list_wanted_jobs(Some(kind)).await?;
        let matching: Vec<WantedJob> = jobs
            .into_iter()
            .filter(|j| {
                j.state != WantedState::Paused
                    && j.state != WantedState::Grabbed
                    && job_matches_specific_target(j, kind, library_id, target)
            })
            .collect();
        self.execute_wanted_batch(matching, now_ms).await
    }

    /// Immediate batch search triggered by `EmbeddedLibraryManager::search_missing(cutoff)`.
    pub(super) async fn search_missing_now(
        &self,
        kind: LibraryKind,
        cutoff: bool,
    ) -> Result<WantedTickReport, CoreError> {
        let now_ms = self.now_ms();
        let _ = self.store.promote_due_air_date_gates(now_ms).await?;
        let jobs = self.store.list_wanted_jobs(Some(kind)).await?;
        let mut selected: Vec<WantedJob> = jobs
            .into_iter()
            .filter(|j| {
                let reason_ok = if cutoff {
                    j.reason == WantedReason::CutoffUnmet
                } else {
                    matches!(
                        j.reason,
                        WantedReason::Missing | WantedReason::RetryAfterFail
                    )
                };
                reason_ok && j.state == WantedState::Wanted && j.eligible_at <= now_ms
            })
            .collect();
        selected.sort_by_key(|j| (j.next_search_at, j.id));
        selected.truncate(self.config.wanted_batch_limit);
        self.execute_wanted_batch(selected, now_ms).await
    }

    async fn collect_due_wanted_jobs(
        &self,
        filter_kind: Option<LibraryKind>,
        now_ms: i64,
        limit: usize,
    ) -> Result<Vec<WantedJob>, CoreError> {
        if limit == 0 {
            return Ok(Vec::new());
        }
        let mut jobs: Vec<WantedJob> = self
            .store
            .list_wanted_jobs(filter_kind)
            .await?
            .into_iter()
            .filter(|j| {
                j.state == WantedState::Wanted
                    && j.next_search_at <= now_ms
                    && j.eligible_at <= now_ms
            })
            .collect();
        jobs.sort_by_key(|j| (j.next_search_at, j.id));
        jobs.truncate(limit);
        Ok(jobs)
    }

    pub(super) async fn execute_wanted_batch(
        &self,
        due_jobs: Vec<WantedJob>,
        now_ms: i64,
    ) -> Result<WantedTickReport, CoreError> {
        if due_jobs.is_empty() {
            return Ok(WantedTickReport::default());
        }
        let Some(executor) = self.effective_search_executor() else {
            return Ok(WantedTickReport::default());
        };

        let claimed = self.claim_jobs_searching(due_jobs, now_ms).await?;
        let mut report = WantedTickReport {
            claimed_jobs: claimed.len(),
            ..WantedTickReport::default()
        };

        let mut movie_jobs = Vec::new();
        let mut series_seasons: BTreeMap<(i64, u32), Vec<WantedJob>> = BTreeMap::new();
        let mut ungrouped = Vec::new();

        for job in claimed {
            match (job.kind, job.series_id, job.season_number) {
                (WantedTargetKind::Movie, _, _) => movie_jobs.push(job),
                (_, Some(sid), Some(sn)) => series_seasons.entry((sid, sn)).or_default().push(job),
                _ => ungrouped.push(job),
            }
        }

        let mut outbound_searches = 0usize;
        for job in ungrouped {
            self.reschedule_unmatched(&[job], None, now_ms).await?;
            report.rescheduled += 1;
        }
        self.process_wanted_movies(
            executor.as_ref(),
            movie_jobs,
            now_ms,
            &mut outbound_searches,
            &mut report,
        )
        .await?;
        self.process_wanted_seasons(
            executor.as_ref(),
            series_seasons,
            now_ms,
            &mut outbound_searches,
            &mut report,
        )
        .await?;
        Ok(report)
    }

    async fn claim_jobs_searching(
        &self,
        jobs: Vec<WantedJob>,
        now_ms: i64,
    ) -> Result<Vec<WantedJob>, CoreError> {
        let mut claimed = Vec::with_capacity(jobs.len());
        for mut job in jobs {
            job.state = WantedState::Searching;
            job.attempts = job.attempts.saturating_add(1);
            job.last_searched_at = Some(now_ms);
            let saved = self.store.upsert_wanted_job(&job, now_ms).await?;
            claimed.push(saved);
        }
        Ok(claimed)
    }

    async fn pace_outbound_search(&self, outbound_searches: &mut usize) {
        if *outbound_searches > 0 && !self.config.wanted_stagger.is_zero() {
            tokio::time::sleep(self.config.wanted_stagger).await;
        }
        *outbound_searches += 1;
    }

    async fn process_wanted_movies(
        &self,
        executor: &dyn AutomatedSearchExecutor,
        jobs: Vec<WantedJob>,
        now_ms: i64,
        outbound_searches: &mut usize,
        report: &mut WantedTickReport,
    ) -> Result<(), CoreError> {
        if jobs.is_empty() {
            return Ok(());
        }
        let blocklist =
            load_active_blocklist(self.store.as_ref(), LibraryKind::Radarr, now_ms).await?;

        for job in jobs {
            self.process_one_wanted_movie(
                executor,
                &job,
                &blocklist,
                now_ms,
                outbound_searches,
                report,
            )
            .await?;
        }
        Ok(())
    }

    async fn process_one_wanted_movie(
        &self,
        executor: &dyn AutomatedSearchExecutor,
        job: &WantedJob,
        blocklist: &crate::app::embedded_arr::profiles::Blocklist,
        now_ms: i64,
        outbound_searches: &mut usize,
        report: &mut WantedTickReport,
    ) -> Result<(), CoreError> {
        let Some(mid) = job.movie_id else {
            self.reschedule_unmatched(std::slice::from_ref(job), None, now_ms)
                .await?;
            report.rescheduled += 1;
            return Ok(());
        };
        let Some(movie) = self.store.get_movie(mid).await? else {
            let _ = self.store.remove_wanted_job_by_key(&job.target_key).await?;
            return Ok(());
        };
        if !movie.monitored || (movie.has_file && movie.cutoff_met) {
            return self
                .reschedule_or_settle_inactive_movie(&movie, job, now_ms)
                .await;
        }
        self.pace_outbound_search(outbound_searches).await;
        report.episode_or_movie_searches += 1;
        let (media, aliases) = movie_media_and_aliases(&movie);
        let cands = match executor
            .search(&AutomatedSearchRequest {
                media: media.clone(),
                target: Target::Movie,
                aliases,
                local_catalog_only: false,
            })
            .await
        {
            Ok(c) => c,
            Err(err) => {
                self.reschedule_unmatched(std::slice::from_ref(job), Some(err.message()), now_ms)
                    .await?;
                report.rescheduled += 1;
                return Ok(());
            }
        };
        let profile = load_profile_rules(
            self.store.as_ref(),
            LibraryKind::Radarr,
            movie.quality_profile_id,
            movie.delay_profile_id,
        )
        .await?;
        let current = load_installed_movie_file(self.store.as_ref(), &movie, &profile).await?;
        let ctx = JudgeTargetCtx {
            kind: LibraryKind::Radarr,
            movie_id: Some(movie.id),
            series_id: None,
            season_number: None,
            episode_number: None,
            media,
            target: Target::Movie,
            profile: &profile,
            blocklist,
            current_installed: current,
            runtime_minutes: movie.runtime_minutes,
        };
        self.settle_target_decision(&ctx, std::slice::from_ref(job), &cands, now_ms, report)
            .await
    }

    async fn reschedule_or_settle_inactive_movie(
        &self,
        movie: &crate::app::embedded_arr::store_port::CatalogMovie,
        job: &WantedJob,
        now_ms: i64,
    ) -> Result<(), CoreError> {
        if movie.has_file && movie.cutoff_met {
            self.store.remove_wanted_job_by_key(&job.target_key).await?;
        } else {
            let mut paused = job.clone();
            paused.state = WantedState::Paused;
            self.store.upsert_wanted_job(&paused, now_ms).await?;
        }
        Ok(())
    }

    async fn process_wanted_seasons(
        &self,
        executor: &dyn AutomatedSearchExecutor,
        series_seasons: BTreeMap<(i64, u32), Vec<WantedJob>>,
        now_ms: i64,
        outbound_searches: &mut usize,
        report: &mut WantedTickReport,
    ) -> Result<(), CoreError> {
        if series_seasons.is_empty() {
            return Ok(());
        }
        let blocklist =
            load_active_blocklist(self.store.as_ref(), LibraryKind::Sonarr, now_ms).await?;

        for ((series_id, season), jobs) in series_seasons {
            let Some(series) = self.store.get_series(series_id).await? else {
                for job in &jobs {
                    let _ = self.store.remove_wanted_job_by_key(&job.target_key).await?;
                }
                continue;
            };
            if !series.monitored {
                for mut job in jobs {
                    job.state = WantedState::Paused;
                    self.store.upsert_wanted_job(&job, now_ms).await?;
                }
                continue;
            }
            self.process_one_series_season(
                executor,
                &series,
                season,
                jobs,
                &blocklist,
                now_ms,
                outbound_searches,
                report,
            )
            .await?;
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    async fn process_one_series_season(
        &self,
        executor: &dyn AutomatedSearchExecutor,
        series: &CatalogSeries,
        season: u32,
        jobs: Vec<WantedJob>,
        blocklist: &crate::app::embedded_arr::profiles::Blocklist,
        now_ms: i64,
        outbound_searches: &mut usize,
        report: &mut WantedTickReport,
    ) -> Result<(), CoreError> {
        let profile = load_profile_rules(
            self.store.as_ref(),
            LibraryKind::Sonarr,
            series.quality_profile_id,
            series.delay_profile_id,
        )
        .await?;
        let episodes = self.store.list_episodes(series.id).await?;
        let series_files = self.store.list_files_for_series(series.id).await?;
        let (media, aliases) = series_media_and_aliases(series);

        let (missing_ep_jobs, other_jobs): (Vec<WantedJob>, Vec<WantedJob>) =
            jobs.into_iter().partition(|j| {
                season > 0
                    && j.kind == WantedTargetKind::Episode
                    && j.eligible_at <= now_ms
                    && is_missing_aired_episode_job(j, &episodes)
            });

        let mut remaining_ep_jobs = Vec::new();
        if missing_ep_jobs.len() >= self.config.season_pack_threshold {
            let pack_won = self
                .try_season_pack_grab(
                    executor,
                    series,
                    season,
                    &media,
                    &aliases,
                    &profile,
                    blocklist,
                    &missing_ep_jobs,
                    now_ms,
                    outbound_searches,
                    report,
                )
                .await?;
            if !pack_won {
                remaining_ep_jobs = missing_ep_jobs;
            }
        } else {
            remaining_ep_jobs = missing_ep_jobs;
        }
        remaining_ep_jobs.extend(other_jobs);

        self.search_individual_series_jobs(
            executor,
            series,
            &media,
            &aliases,
            &profile,
            blocklist,
            &episodes,
            &series_files,
            remaining_ep_jobs,
            now_ms,
            outbound_searches,
            report,
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    async fn try_season_pack_grab(
        &self,
        executor: &dyn AutomatedSearchExecutor,
        series: &CatalogSeries,
        season: u32,
        media: &MediaRef,
        aliases: &[String],
        profile: &crate::app::embedded_arr::profiles::ProfileRules,
        blocklist: &crate::app::embedded_arr::profiles::Blocklist,
        missing_ep_jobs: &[WantedJob],
        now_ms: i64,
        outbound_searches: &mut usize,
        report: &mut WantedTickReport,
    ) -> Result<bool, CoreError> {
        self.pace_outbound_search(outbound_searches).await;
        report.season_pack_searches += 1;

        let raw_cands = match executor
            .search(&AutomatedSearchRequest {
                media: media.clone(),
                target: Target::Season { season },
                aliases: aliases.to_vec(),
                local_catalog_only: false,
            })
            .await
        {
            Ok(list) => list,
            Err(_) => return Ok(false),
        };
        let pack_cands: Vec<AutomatedCandidate> = raw_cands
            .into_iter()
            .filter(|c| is_valid_season_pack(&c.candidate, season, missing_ep_jobs.len()))
            .collect();
        if pack_cands.is_empty() {
            return Ok(false);
        }

        let ctx = JudgeTargetCtx {
            kind: LibraryKind::Sonarr,
            movie_id: None,
            series_id: Some(series.id),
            season_number: Some(season),
            episode_number: None,
            media: media.clone(),
            target: Target::Season { season },
            profile,
            blocklist,
            current_installed: None,
            runtime_minutes: series.runtime_minutes,
        };
        match self
            .judge_and_apply_target(&ctx, missing_ep_jobs, &pack_cands, now_ms)
            .await?
        {
            TargetDecision::Grabbed(_) => {
                report.grabbed += 1;
                Ok(true)
            }
            TargetDecision::Held => {
                report.held += 1;
                Ok(true)
            }
            TargetDecision::NoMatch => Ok(false),
        }
    }

    #[allow(clippy::too_many_arguments)]
    async fn search_individual_series_jobs(
        &self,
        executor: &dyn AutomatedSearchExecutor,
        series: &CatalogSeries,
        media: &MediaRef,
        aliases: &[String],
        profile: &crate::app::embedded_arr::profiles::ProfileRules,
        blocklist: &crate::app::embedded_arr::profiles::Blocklist,
        episodes: &[CatalogEpisode],
        series_files: &[CatalogFile],
        jobs: Vec<WantedJob>,
        now_ms: i64,
        outbound_searches: &mut usize,
        report: &mut WantedTickReport,
    ) -> Result<(), CoreError> {
        for job in jobs {
            let Some((season, target, installed)) =
                resolve_series_job_target(&job, episodes, series_files, profile)
            else {
                self.reschedule_unmatched(std::slice::from_ref(&job), None, now_ms)
                    .await?;
                report.rescheduled += 1;
                continue;
            };

            self.pace_outbound_search(outbound_searches).await;
            report.episode_or_movie_searches += 1;
            let cands = match executor
                .search(&AutomatedSearchRequest {
                    media: media.clone(),
                    target,
                    aliases: aliases.to_vec(),
                    local_catalog_only: false,
                })
                .await
            {
                Ok(c) => c,
                Err(err) => {
                    self.reschedule_unmatched(
                        std::slice::from_ref(&job),
                        Some(err.message()),
                        now_ms,
                    )
                    .await?;
                    report.rescheduled += 1;
                    continue;
                }
            };
            let filtered: Vec<AutomatedCandidate> = if matches!(target, Target::Season { .. }) {
                cands
                    .into_iter()
                    .filter(|c| is_valid_season_pack(&c.candidate, season, 1))
                    .collect()
            } else {
                cands
            };
            let ctx = JudgeTargetCtx {
                kind: LibraryKind::Sonarr,
                movie_id: None,
                series_id: Some(series.id),
                season_number: Some(season),
                episode_number: job.episode_number,
                media: media.clone(),
                target,
                profile,
                blocklist,
                current_installed: installed,
                runtime_minutes: series.runtime_minutes,
            };
            self.settle_target_decision(
                &ctx,
                std::slice::from_ref(&job),
                &filtered,
                now_ms,
                report,
            )
            .await?;
        }
        Ok(())
    }

    async fn settle_target_decision(
        &self,
        ctx: &JudgeTargetCtx<'_>,
        jobs: &[WantedJob],
        candidates: &[AutomatedCandidate],
        now_ms: i64,
        report: &mut WantedTickReport,
    ) -> Result<(), CoreError> {
        match self
            .judge_and_apply_target(ctx, jobs, candidates, now_ms)
            .await?
        {
            TargetDecision::Grabbed(_) => report.grabbed += 1,
            TargetDecision::Held => report.held += 1,
            TargetDecision::NoMatch => {
                self.reschedule_unmatched(jobs, None, now_ms).await?;
                report.rescheduled += jobs.len();
            }
        }
        Ok(())
    }

    async fn reschedule_unmatched(
        &self,
        jobs: &[WantedJob],
        error: Option<&str>,
        now_ms: i64,
    ) -> Result<(), CoreError> {
        let backoff_ms = retry_backoff_ms(self.config.wanted_retry_backoff);
        for job in jobs {
            let mut updated = job.clone();
            updated.state = WantedState::Wanted;
            updated.next_search_at = now_ms.saturating_add(backoff_ms);
            if let Some(msg) = error {
                updated.last_error = Some(msg.to_owned());
            }
            self.store.upsert_wanted_job(&updated, now_ms).await?;
        }
        Ok(())
    }

    /// Supervised background loop running [`Self::tick_wanted`] every `wanted_interval` (`30 min`).
    pub async fn run_wanted_loop(self: Arc<Self>, cancel: impl Future<Output = ()> + Send) {
        let interval = self.config.wanted_interval;
        tokio::pin!(cancel);
        loop {
            tokio::select! {
                biased;
                () = &mut cancel => return,
                res = self.tick_wanted() => {
                    if let Err(err) = res {
                        tracing::warn!(%err, "embedded-arr wanted tick failed");
                    }
                }
            }
            tokio::select! {
                biased;
                () = &mut cancel => return,
                () = tokio::time::sleep(interval) => {}
            }
        }
    }
}

fn resolve_series_job_target(
    job: &WantedJob,
    episodes: &[CatalogEpisode],
    series_files: &[CatalogFile],
    profile: &crate::app::embedded_arr::profiles::ProfileRules,
) -> Option<(
    u32,
    Target,
    Option<crate::app::embedded_arr::profiles::InstalledFile>,
)> {
    let season = job.season_number?;
    match (job.kind, job.episode_number) {
        (WantedTargetKind::Season, _) => Some((season, Target::Season { season }, None)),
        (WantedTargetKind::Episode, Some(ep_num)) => {
            let ep_row = episodes
                .iter()
                .find(|e| e.season_number == season && e.episode_number == ep_num);
            let inst = ep_row.and_then(|e| find_installed_episode_file(e, series_files, profile));
            Some((
                season,
                Target::Episode {
                    season,
                    episode: ep_num,
                },
                inst,
            ))
        }
        _ => None,
    }
}

fn is_missing_aired_episode_job(job: &WantedJob, episodes: &[CatalogEpisode]) -> bool {
    if !matches!(
        job.reason,
        WantedReason::Missing | WantedReason::RetryAfterFail
    ) {
        return false;
    }
    let Some((season, ep_num)) = job.season_number.zip(job.episode_number) else {
        return false;
    };
    episodes
        .iter()
        .find(|e| e.season_number == season && e.episode_number == ep_num)
        .is_none_or(|e| !e.has_file)
}

fn job_matches_specific_target(
    job: &WantedJob,
    kind: LibraryKind,
    library_id: i64,
    target: &SearchTarget,
) -> bool {
    match (kind, target) {
        (LibraryKind::Radarr, SearchTarget::Movie) => job.movie_id == Some(library_id),
        (LibraryKind::Sonarr, SearchTarget::Series) => job.series_id == Some(library_id),
        (LibraryKind::Sonarr, SearchTarget::Season { season }) => {
            job.series_id == Some(library_id) && job.season_number == Some(*season)
        }
        (LibraryKind::Sonarr, SearchTarget::Episode { season, episode }) => {
            job.series_id == Some(library_id)
                && job.season_number == Some(*season)
                && job.episode_number == Some(*episode)
        }
        _ => false,
    }
}

fn retry_backoff_ms(base: Duration) -> i64 {
    i64::try_from(base.as_millis())
        .unwrap_or(1_800_000)
        .max(1_000)
}
