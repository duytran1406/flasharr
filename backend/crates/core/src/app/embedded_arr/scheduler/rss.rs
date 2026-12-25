//! Loop 2 (`15 min` interval): Active RSS feed polling (`tick_rss` / `run_rss_loop`)
//! with 7-day `rss_seen` deduplication, plus `on_catalog_synced()` instant zero-network
//! local Fshare `CatalogIndex` FTS5 delta evaluation.

use std::{
    collections::{BTreeMap, HashMap},
    future::Future,
    sync::Arc,
};

use crate::{
    app::{
        embedded_arr::{
            importer::parse_episode_numbers,
            store_port::{
                CatalogEpisode, CatalogFile, CatalogMovie, CatalogSeries, WantedJob, WantedReason,
                WantedState, WantedTargetKind,
            },
        },
        search::group::parse_release,
    },
    domain::{
        ids::{CandidateId, ProviderId, SourceId},
        info_hash::InfoHash,
        media::Target,
        release::{
            score::{
                episode_candidate_valid, is_archive, movie_candidate_valid, season_candidate_valid,
            },
            smart_parse, CacheState, MediaType, ReleaseCandidate,
        },
        CoreError,
    },
    ports::LibraryKind,
};

use super::{
    judge_support::{
        find_installed_episode_file, is_valid_season_pack, load_active_blocklist,
        load_installed_movie_file, load_profile_rules, movie_media_and_aliases,
        series_media_and_aliases, JudgeTargetCtx, TargetDecision,
    },
    ports::{
        query_cache_checkers, AutomatedCandidate, AutomatedSearchRequest, CatalogSyncDeltaReport,
        PortSearchExecutor, RawRssItem, RssTickReport,
    },
    EmbeddedArrScheduler,
};

struct UnseenParsedRss {
    raw: RawRssItem,
    candidate: AutomatedCandidate,
}

impl EmbeddedArrScheduler {
    /// Single deterministic pass of the RSS sync loop (`rss_sync`).
    ///
    /// 1. Prunes `rss_seen` entries older than 7 days (`rss_seen_retention_ms`).
    /// 2. Polls [`super::ports::RssFeedPoller`], skips already-seen `(source_id, guid)` entries,
    ///    and marks unseen items as seen.
    /// 3. Enriches unseen torrent hashes via configured debrid [`crate::ports::CacheChecker`]s.
    /// 4. Parses unseen titles with `smart_parse`, matches them against wanted & cutoff-unmet
    ///    movies and TV episodes/seasons, scores via `ProfileRules` & `Blocklist`, and submits grabs!
    pub async fn tick_rss(&self) -> Result<RssTickReport, CoreError> {
        let now_ms = self.now_ms();
        self.record_task_execution("rss_sync", now_ms);
        if !self.is_auto_grab_enabled().await {
            tracing::debug!("auto-grab disabled; skipping RSS sync tick");
            return Ok(RssTickReport::default());
        }

        let cutoff_ms = now_ms.saturating_sub(self.config.rss_seen_retention_ms);
        let pruned_seen = self.rss_seen.prune_older_than(cutoff_ms).await?;

        let Some(poller) = &self.rss_poller else {
            return Ok(RssTickReport {
                pruned_seen,
                ..RssTickReport::default()
            });
        };
        let polled = poller.poll_feeds().await?;
        let polled_items = polled.len();
        let (mut unseen, skipped_seen) = self.collect_unseen_rss_items(polled, now_ms).await?;
        if unseen.is_empty() {
            return Ok(RssTickReport {
                pruned_seen,
                polled_items,
                skipped_seen,
                ..RssTickReport::default()
            });
        }

        self.enrich_rss_debrid_cache(&mut unseen).await;
        let _ = self.store.promote_due_air_date_gates(now_ms).await?;

        let (m_match, m_grab, m_held) = self.match_rss_against_movies(&unseen, now_ms).await?;
        let (s_match, s_grab, s_held) = self.match_rss_against_series(&unseen, now_ms).await?;

        Ok(RssTickReport {
            pruned_seen,
            polled_items,
            skipped_seen,
            matched_candidates: m_match + s_match,
            grabbed: m_grab + s_grab,
            held: m_held + s_held,
        })
    }

    async fn collect_unseen_rss_items(
        &self,
        polled: Vec<RawRssItem>,
        now_ms: i64,
    ) -> Result<(Vec<UnseenParsedRss>, usize), CoreError> {
        let mut unseen = Vec::new();
        let mut skipped_seen = 0usize;

        for (idx, item) in polled.into_iter().enumerate() {
            let guid = item.effective_guid();
            if self.rss_seen.is_seen(&item.source_id, &guid).await? {
                skipped_seen += 1;
                continue;
            }
            self.rss_seen
                .mark_seen(&item.source_id, &guid, now_ms)
                .await?;
            if item.title.trim().is_empty() || is_archive(&item.title) {
                continue;
            }
            let cand = build_rss_automated_candidate(&item, idx)?;
            unseen.push(UnseenParsedRss {
                raw: item,
                candidate: cand,
            });
        }
        Ok((unseen, skipped_seen))
    }

    async fn enrich_rss_debrid_cache(&self, unseen: &mut [UnseenParsedRss]) {
        let checkers = self.all_cache_checkers();
        if checkers.is_empty() {
            return;
        }
        let mut hashes: Vec<InfoHash> = Vec::new();
        for entry in unseen.iter() {
            let h_opt = entry
                .candidate
                .candidate
                .info_hash
                .clone()
                .or_else(|| entry.candidate.candidate.locator.info_hash().cloned());
            if let Some(h) = h_opt {
                if !hashes.contains(&h) {
                    hashes.push(h);
                }
            }
        }
        if hashes.is_empty() {
            return;
        }
        let cached_map: HashMap<InfoHash, ProviderId> =
            query_cache_checkers(&checkers, &hashes).await;
        for entry in unseen.iter_mut() {
            let h_opt = entry
                .candidate
                .candidate
                .info_hash
                .as_ref()
                .or_else(|| entry.candidate.candidate.locator.info_hash());
            if let Some(provider) = h_opt.and_then(|h| cached_map.get(h)) {
                let mut updated = entry.candidate.candidate.clone();
                updated.cache = CacheState::Cached {
                    provider: provider.clone(),
                };
                entry.candidate = AutomatedCandidate::from_release_candidate(updated);
            }
        }
    }

    async fn match_rss_against_movies(
        &self,
        unseen: &[UnseenParsedRss],
        now_ms: i64,
    ) -> Result<(usize, usize, usize), CoreError> {
        let jobs = self
            .store
            .list_wanted_jobs(Some(LibraryKind::Radarr))
            .await?;
        let eligible_jobs: Vec<WantedJob> = jobs
            .into_iter()
            .filter(|j| is_rss_eligible_job(j, now_ms))
            .collect();
        if eligible_jobs.is_empty() {
            return Ok((0, 0, 0));
        }
        let blocklist =
            load_active_blocklist(self.store.as_ref(), LibraryKind::Radarr, now_ms).await?;
        let (mut matched, mut grabbed, mut held) = (0usize, 0usize, 0usize);

        for job in eligible_jobs {
            let Some(movie_id) = job.movie_id else {
                continue;
            };
            let Some(movie) = self.store.get_movie(movie_id).await? else {
                continue;
            };
            if !movie.monitored || (movie.has_file && movie.cutoff_met) {
                continue;
            }
            let cands: Vec<AutomatedCandidate> = unseen
                .iter()
                .filter(|entry| rss_matches_movie(&entry.raw, &movie))
                .map(|entry| entry.candidate.clone())
                .collect();
            if cands.is_empty() {
                continue;
            }
            matched += cands.len();
            let profile = load_profile_rules(
                self.store.as_ref(),
                LibraryKind::Radarr,
                movie.quality_profile_id,
                movie.delay_profile_id,
            )
            .await?;
            let current = load_installed_movie_file(self.store.as_ref(), &movie, &profile).await?;
            let (media, _) = movie_media_and_aliases(&movie);
            let ctx = JudgeTargetCtx {
                kind: LibraryKind::Radarr,
                movie_id: Some(movie.id),
                series_id: None,
                season_number: None,
                episode_number: None,
                media,
                target: Target::Movie,
                profile: &profile,
                blocklist: &blocklist,
                current_installed: current,
                runtime_minutes: movie.runtime_minutes,
            };
            match self
                .judge_and_apply_target(&ctx, std::slice::from_ref(&job), &cands, now_ms)
                .await?
            {
                TargetDecision::Grabbed(_) => grabbed += 1,
                TargetDecision::Held => held += 1,
                TargetDecision::NoMatch => {}
            }
        }
        Ok((matched, grabbed, held))
    }

    async fn match_rss_against_series(
        &self,
        unseen: &[UnseenParsedRss],
        now_ms: i64,
    ) -> Result<(usize, usize, usize), CoreError> {
        let jobs = self
            .store
            .list_wanted_jobs(Some(LibraryKind::Sonarr))
            .await?;
        let eligible_jobs: Vec<WantedJob> = jobs
            .into_iter()
            .filter(|j| is_rss_eligible_job(j, now_ms))
            .collect();
        if eligible_jobs.is_empty() {
            return Ok((0, 0, 0));
        }
        let blocklist =
            load_active_blocklist(self.store.as_ref(), LibraryKind::Sonarr, now_ms).await?;

        let mut by_series: BTreeMap<i64, Vec<WantedJob>> = BTreeMap::new();
        for job in eligible_jobs {
            if let Some(sid) = job.series_id {
                by_series.entry(sid).or_default().push(job);
            }
        }
        let (mut matched, mut grabbed, mut held) = (0usize, 0usize, 0usize);
        for (series_id, s_jobs) in by_series {
            let (m, g, h) = self
                .match_rss_for_one_series(series_id, s_jobs, unseen, &blocklist, now_ms)
                .await?;
            matched += m;
            grabbed += g;
            held += h;
        }
        Ok((matched, grabbed, held))
    }

    async fn match_rss_for_one_series(
        &self,
        series_id: i64,
        jobs: Vec<WantedJob>,
        unseen: &[UnseenParsedRss],
        blocklist: &crate::app::embedded_arr::profiles::Blocklist,
        now_ms: i64,
    ) -> Result<(usize, usize, usize), CoreError> {
        let Some(series) = self.store.get_series(series_id).await? else {
            return Ok((0, 0, 0));
        };
        if !series.monitored {
            return Ok((0, 0, 0));
        }
        let profile = load_profile_rules(
            self.store.as_ref(),
            LibraryKind::Sonarr,
            series.quality_profile_id,
            series.delay_profile_id,
        )
        .await?;
        let episodes = self.store.list_episodes(series_id).await?;
        let series_files = self.store.list_files_for_series(series_id).await?;
        let (media, aliases) = series_media_and_aliases(&series);

        let (mut matched, mut grabbed, mut held) = (0usize, 0usize, 0usize);
        for job in jobs {
            let Some((season, target, cands, current_installed)) = select_series_rss_hits(
                &job,
                &series,
                &aliases,
                &episodes,
                &series_files,
                &profile,
                unseen,
            ) else {
                continue;
            };
            if cands.is_empty() {
                continue;
            }
            matched += cands.len();
            let ctx = JudgeTargetCtx {
                kind: LibraryKind::Sonarr,
                movie_id: None,
                series_id: Some(series.id),
                season_number: Some(season),
                episode_number: job.episode_number,
                media: media.clone(),
                target,
                profile: &profile,
                blocklist,
                current_installed,
                runtime_minutes: series.runtime_minutes,
            };
            match self
                .judge_and_apply_target(&ctx, std::slice::from_ref(&job), &cands, now_ms)
                .await?
            {
                TargetDecision::Grabbed(_) => grabbed += 1,
                TargetDecision::Held => held += 1,
                TargetDecision::NoMatch => {}
            }
        }
        Ok((matched, grabbed, held))
    }

    /// Instant zero-network Fshare `CatalogIndex` FTS5 delta sweep invoked right after
    /// Fshare folder sync completes (`on_catalog_synced`).
    ///
    /// Searches ONLY local Fshare `CatalogIndex` FTS5 (`local_catalog_only: true`) across due
    /// wanted and cutoff-unmet movies and TV episodes (with `>= 3` episode season-pack grouping),
    /// grabbing newly crawled VIP releases immediately without touching external trackers!
    pub async fn on_catalog_synced(&self) -> Result<CatalogSyncDeltaReport, CoreError> {
        if !self.is_auto_grab_enabled().await {
            tracing::debug!("auto-grab disabled; skipping catalog sync delta sweep");
            return Ok(CatalogSyncDeltaReport::default());
        }
        let now_ms = self.now_ms();
        let _ = self.store.promote_due_air_date_gates(now_ms).await?;

        let local_exec: Option<Arc<dyn super::ports::AutomatedSearchExecutor>> =
            if let Some(index) = &self.catalog_index {
                Some(Arc::new(
                    PortSearchExecutor::new().with_catalog_index(Arc::clone(index)),
                ))
            } else {
                self.search_executor.clone()
            };
        let Some(executor) = local_exec else {
            return Ok(CatalogSyncDeltaReport::default());
        };

        let mut report = CatalogSyncDeltaReport::default();
        self.catalog_sync_movies(executor.as_ref(), now_ms, &mut report)
            .await?;
        self.catalog_sync_series(executor.as_ref(), now_ms, &mut report)
            .await?;
        Ok(report)
    }

    async fn catalog_sync_movies(
        &self,
        executor: &dyn super::ports::AutomatedSearchExecutor,
        now_ms: i64,
        report: &mut CatalogSyncDeltaReport,
    ) -> Result<(), CoreError> {
        let jobs = self
            .store
            .list_wanted_jobs(Some(LibraryKind::Radarr))
            .await?;
        let due: Vec<WantedJob> = jobs
            .into_iter()
            .filter(|j| is_rss_eligible_job(j, now_ms))
            .collect();
        if due.is_empty() {
            return Ok(());
        }
        let blocklist =
            load_active_blocklist(self.store.as_ref(), LibraryKind::Radarr, now_ms).await?;

        for job in due {
            let Some(mid) = job.movie_id else {
                continue;
            };
            let Some(movie) = self.store.get_movie(mid).await? else {
                continue;
            };
            if !movie.monitored || (movie.has_file && movie.cutoff_met) {
                continue;
            }
            report.inspected_targets += 1;
            let (media, aliases) = movie_media_and_aliases(&movie);
            let cands = executor
                .search(&AutomatedSearchRequest {
                    media: media.clone(),
                    target: Target::Movie,
                    aliases,
                    local_catalog_only: true,
                })
                .await?;
            if cands.is_empty() {
                continue;
            }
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
                blocklist: &blocklist,
                current_installed: current,
                runtime_minutes: movie.runtime_minutes,
            };
            match self
                .judge_and_apply_target(&ctx, std::slice::from_ref(&job), &cands, now_ms)
                .await?
            {
                TargetDecision::Grabbed(_) => report.grabbed += 1,
                TargetDecision::Held => report.held += 1,
                TargetDecision::NoMatch => {}
            }
        }
        Ok(())
    }

    async fn catalog_sync_series(
        &self,
        executor: &dyn super::ports::AutomatedSearchExecutor,
        now_ms: i64,
        report: &mut CatalogSyncDeltaReport,
    ) -> Result<(), CoreError> {
        let jobs = self
            .store
            .list_wanted_jobs(Some(LibraryKind::Sonarr))
            .await?;
        let due: Vec<WantedJob> = jobs
            .into_iter()
            .filter(|j| is_rss_eligible_job(j, now_ms))
            .collect();
        if due.is_empty() {
            return Ok(());
        }
        let blocklist =
            load_active_blocklist(self.store.as_ref(), LibraryKind::Sonarr, now_ms).await?;

        let mut by_season: BTreeMap<(i64, u32), Vec<WantedJob>> = BTreeMap::new();
        for job in due {
            if let (Some(sid), Some(sn)) = (job.series_id, job.season_number) {
                by_season.entry((sid, sn)).or_default().push(job);
            }
        }
        for ((series_id, season), season_jobs) in by_season {
            self.catalog_sync_one_season(
                executor,
                series_id,
                season,
                season_jobs,
                &blocklist,
                now_ms,
                report,
            )
            .await?;
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    async fn catalog_sync_one_season(
        &self,
        executor: &dyn super::ports::AutomatedSearchExecutor,
        series_id: i64,
        season: u32,
        season_jobs: Vec<WantedJob>,
        blocklist: &crate::app::embedded_arr::profiles::Blocklist,
        now_ms: i64,
        report: &mut CatalogSyncDeltaReport,
    ) -> Result<(), CoreError> {
        let Some(series) = self.store.get_series(series_id).await? else {
            return Ok(());
        };
        if !series.monitored {
            return Ok(());
        }
        let profile = load_profile_rules(
            self.store.as_ref(),
            LibraryKind::Sonarr,
            series.quality_profile_id,
            series.delay_profile_id,
        )
        .await?;
        let episodes = self.store.list_episodes(series_id).await?;
        let series_files = self.store.list_files_for_series(series_id).await?;
        let (media, aliases) = series_media_and_aliases(&series);

        if self
            .try_catalog_sync_season_pack(
                executor,
                &series,
                season,
                &media,
                &aliases,
                &profile,
                blocklist,
                &season_jobs,
                now_ms,
                report,
            )
            .await?
        {
            return Ok(());
        }

        self.catalog_sync_season_episodes(
            executor,
            &series,
            &media,
            &aliases,
            &profile,
            blocklist,
            &episodes,
            &series_files,
            season_jobs,
            now_ms,
            report,
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    async fn try_catalog_sync_season_pack(
        &self,
        executor: &dyn super::ports::AutomatedSearchExecutor,
        series: &CatalogSeries,
        season: u32,
        media: &crate::domain::media::MediaRef,
        aliases: &[String],
        profile: &crate::app::embedded_arr::profiles::ProfileRules,
        blocklist: &crate::app::embedded_arr::profiles::Blocklist,
        season_jobs: &[WantedJob],
        now_ms: i64,
        report: &mut CatalogSyncDeltaReport,
    ) -> Result<bool, CoreError> {
        let missing_count = season_jobs
            .iter()
            .filter(|j| {
                j.kind == WantedTargetKind::Episode
                    && matches!(
                        j.reason,
                        WantedReason::Missing | WantedReason::RetryAfterFail
                    )
            })
            .count();
        if season == 0 || missing_count < self.config.season_pack_threshold {
            return Ok(false);
        }
        report.inspected_targets += 1;
        let raw_packs = executor
            .search(&AutomatedSearchRequest {
                media: media.clone(),
                target: Target::Season { season },
                aliases: aliases.to_vec(),
                local_catalog_only: true,
            })
            .await?;
        let packs: Vec<AutomatedCandidate> = raw_packs
            .into_iter()
            .filter(|c| is_valid_season_pack(&c.candidate, season, missing_count))
            .collect();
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
            .judge_and_apply_target(&ctx, season_jobs, &packs, now_ms)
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
    async fn catalog_sync_season_episodes(
        &self,
        executor: &dyn super::ports::AutomatedSearchExecutor,
        series: &CatalogSeries,
        media: &crate::domain::media::MediaRef,
        aliases: &[String],
        profile: &crate::app::embedded_arr::profiles::ProfileRules,
        blocklist: &crate::app::embedded_arr::profiles::Blocklist,
        episodes: &[CatalogEpisode],
        series_files: &[CatalogFile],
        jobs: Vec<WantedJob>,
        now_ms: i64,
        report: &mut CatalogSyncDeltaReport,
    ) -> Result<(), CoreError> {
        for job in jobs {
            let Some(season) = job.season_number else {
                continue;
            };
            let (target, installed) = match (job.kind, job.episode_number) {
                (WantedTargetKind::Season, _) => (Target::Season { season }, None),
                (WantedTargetKind::Episode, Some(ep_num)) => {
                    let ep_row = episodes
                        .iter()
                        .find(|e| e.season_number == season && e.episode_number == ep_num);
                    let inst =
                        ep_row.and_then(|e| find_installed_episode_file(e, series_files, profile));
                    (
                        Target::Episode {
                            season,
                            episode: ep_num,
                        },
                        inst,
                    )
                }
                _ => continue,
            };
            report.inspected_targets += 1;
            let cands = executor
                .search(&AutomatedSearchRequest {
                    media: media.clone(),
                    target,
                    aliases: aliases.to_vec(),
                    local_catalog_only: true,
                })
                .await?;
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
            match self
                .judge_and_apply_target(&ctx, std::slice::from_ref(&job), &cands, now_ms)
                .await?
            {
                TargetDecision::Grabbed(_) => report.grabbed += 1,
                TargetDecision::Held => report.held += 1,
                TargetDecision::NoMatch => {}
            }
        }
        Ok(())
    }

    /// Supervised background loop running [`Self::tick_rss`] every `rss_interval` (`15 min`).
    pub async fn run_rss_loop(self: Arc<Self>, cancel: impl Future<Output = ()> + Send) {
        let interval = self.config.rss_interval;
        tokio::pin!(cancel);
        loop {
            tokio::select! {
                biased;
                () = &mut cancel => return,
                res = self.tick_rss() => {
                    if let Err(err) = res {
                        tracing::warn!(%err, "embedded-arr rss tick failed");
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

fn select_series_rss_hits(
    job: &WantedJob,
    series: &CatalogSeries,
    aliases: &[String],
    episodes: &[CatalogEpisode],
    series_files: &[CatalogFile],
    profile: &crate::app::embedded_arr::profiles::ProfileRules,
    unseen: &[UnseenParsedRss],
) -> Option<(
    u32,
    Target,
    Vec<AutomatedCandidate>,
    Option<crate::app::embedded_arr::profiles::InstalledFile>,
)> {
    let season = job.season_number?;
    match job.kind {
        WantedTargetKind::Season => {
            let hits: Vec<AutomatedCandidate> = unseen
                .iter()
                .filter(|e| rss_matches_season_pack(&e.raw, series, aliases, season))
                .map(|e| e.candidate.clone())
                .collect();
            Some((season, Target::Season { season }, hits, None))
        }
        WantedTargetKind::Episode => {
            let ep_num = job.episode_number?;
            let ep_row = episodes
                .iter()
                .find(|e| e.season_number == season && e.episode_number == ep_num);
            if ep_row.is_some_and(|e| e.has_file && e.cutoff_met) {
                return None;
            }
            let installed =
                ep_row.and_then(|e| find_installed_episode_file(e, series_files, profile));
            let hits: Vec<AutomatedCandidate> = unseen
                .iter()
                .filter(|e| rss_matches_episode(&e.raw, series, aliases, season, ep_num))
                .map(|e| e.candidate.clone())
                .collect();
            Some((
                season,
                Target::Episode {
                    season,
                    episode: ep_num,
                },
                hits,
                installed,
            ))
        }
        WantedTargetKind::Movie => None,
    }
}

fn is_rss_eligible_job(job: &WantedJob, now_ms: i64) -> bool {
    matches!(job.state, WantedState::Wanted | WantedState::Held) && job.eligible_at <= now_ms
}

fn build_rss_automated_candidate(
    item: &RawRssItem,
    idx: usize,
) -> Result<AutomatedCandidate, CoreError> {
    let source = sanitize_source_id(&item.source_id)?;
    let cid = CandidateId::new(format!("rss-cand-{idx}"))?;
    let info_hash = item
        .info_hash
        .clone()
        .or_else(|| item.locator.info_hash().cloned());
    let cand = ReleaseCandidate {
        id: cid,
        source,
        release: parse_release(&item.title, item.size_bytes),
        locator: item.locator.clone(),
        info_hash,
        seeders: item.seeders,
        cache: CacheState::Unknown,
        files: Vec::new(),
    };
    Ok(AutomatedCandidate::from_release_candidate(cand))
}

fn sanitize_source_id(raw: &str) -> Result<SourceId, CoreError> {
    if let Ok(valid) = SourceId::new(raw.trim()) {
        return Ok(valid);
    }
    let cleaned: String = raw
        .trim()
        .to_ascii_lowercase()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    let trimmed = cleaned.trim_matches(['-', '_']);
    if !trimmed.is_empty() {
        if let Ok(valid) = SourceId::new(trimmed) {
            return Ok(valid);
        }
    }
    SourceId::new("rss-feed")
}

fn rss_matches_movie(item: &RawRssItem, movie: &CatalogMovie) -> bool {
    // Reject obvious TV episodes unless explicit TMDB/IMDb movie IDs matched.
    let id_matched = (item.tmdb_id.is_some() && item.tmdb_id == Some(movie.tmdb_id))
        || match (&item.imdb_id, &movie.imdb_id) {
            (Some(a), Some(b)) if !a.is_empty() => a.eq_ignore_ascii_case(b),
            _ => false,
        };
    let parsed = smart_parse(&item.title);
    if id_matched {
        return parsed.media_type != MediaType::TvShow;
    }
    if item.tmdb_id.is_some() || item.tvdb_id.is_some() {
        return false;
    }
    let (_, aliases) = movie_media_and_aliases(movie);
    let target_year = movie.year.map(u32::from).or(parsed.year);
    movie_candidate_valid(
        &movie.title,
        &item.title,
        parsed.year,
        target_year,
        &aliases,
    )
}

fn rss_matches_episode(
    item: &RawRssItem,
    series: &CatalogSeries,
    aliases: &[String],
    season: u32,
    episode: u32,
) -> bool {
    if let Some(item_tvdb) = item.tvdb_id {
        if series.tvdb_id > 0 && item_tvdb != series.tvdb_id {
            return false;
        }
    }
    let id_matched = (item.tvdb_id.is_some() && item.tvdb_id == Some(series.tvdb_id))
        || (item.tmdb_id.is_some() && item.tmdb_id == series.tmdb_id);

    if let Some((s, eps)) = parse_episode_numbers(&item.title, None) {
        if s == season && eps.contains(&episode) {
            return id_matched
                || episode_candidate_valid(&series.title, &item.title, season, episode, aliases)
                || season_candidate_valid(&series.title, &item.title, season, aliases);
        }
        return false;
    }

    // Anime plain-episode fallback (e.g. `[SubsPlease] Frieren - 28 (1080p).mkv` -> S01E28).
    let parsed = smart_parse(&item.title);
    if season == 1 && parsed.season.is_none() && parsed.episode == Some(episode) {
        if id_matched {
            return true;
        }
        let with_marker = format!("{} S01E{episode:02}", parsed.title);
        return episode_candidate_valid(&series.title, &with_marker, 1, episode, aliases);
    }
    episode_candidate_valid(&series.title, &item.title, season, episode, aliases)
        || (rss_matches_season_pack(item, series, aliases, season))
}

fn rss_matches_season_pack(
    item: &RawRssItem,
    series: &CatalogSeries,
    aliases: &[String],
    season: u32,
) -> bool {
    let parsed = smart_parse(&item.title);
    if parsed.season != Some(season) || parsed.episode.is_some() {
        return false;
    }
    let id_matched = (item.tvdb_id.is_some() && item.tvdb_id == Some(series.tvdb_id))
        || (item.tmdb_id.is_some() && item.tmdb_id == series.tmdb_id);
    id_matched || season_candidate_valid(&series.title, &item.title, season, aliases)
}
