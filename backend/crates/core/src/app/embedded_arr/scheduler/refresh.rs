//! Loop 4 (`12 h` interval): Active movie and continuing/upcoming series metadata refresh
//! (`tick_metadata_refresh` / `run_metadata_refresh_loop`), plus existing-disk rescan
//! (`tick_library_rescan_for_kind`) for `run_task("library_rescan")`.

use std::{
    collections::{HashMap, HashSet},
    future::Future,
    path::Path,
    sync::Arc,
};

use crate::{
    app::embedded_arr::{
        importer::{build_catalog_file_record, fold_title},
        reconcile::reconcile_library_paths,
        scanner::{LibraryDiskScanner, ScannedMovie, ScannedSeries},
        store_port::{
            is_cutoff_met, CatalogCollection, CatalogEpisode, CatalogMediaKind, CatalogMovie,
            CatalogQualityProfile, CatalogSeason, CatalogSeries, WantedJob, WantedReason,
            WantedState, WantedTargetKind,
        },
    },
    domain::{
        media::{ExternalIds, MediaKind, MediaRef},
        CoreError,
    },
    ports::{LibraryKind, MediaDetails, MetadataProvider},
};

use super::{
    judge_support::{movie_media_and_aliases, series_media_and_aliases},
    ports::MetadataRefreshReport,
    EmbeddedArrScheduler,
};

impl EmbeddedArrScheduler {
    /// Single deterministic pass of the metadata refresh runner across both movies and series.
    pub async fn tick_metadata_refresh(&self) -> Result<MetadataRefreshReport, CoreError> {
        self.tick_metadata_refresh_for_kind(None).await
    }

    /// Refreshes active movies and continuing/upcoming series via [`MetadataProvider`],
    /// inserting newly announced episodes and updating air/release dates & `wanted_jobs`.
    pub async fn tick_metadata_refresh_for_kind(
        &self,
        filter_kind: Option<LibraryKind>,
    ) -> Result<MetadataRefreshReport, CoreError> {
        let now_ms = self.now_ms();
        self.record_task_execution("metadata_refresh", now_ms);

        let providers = self.all_metadata_providers();
        if providers.is_empty() {
            return Ok(MetadataRefreshReport::default());
        }

        let mut report = MetadataRefreshReport::default();
        if matches!(filter_kind, None | Some(LibraryKind::Radarr)) {
            report.refreshed_movies = self.refresh_active_movies(&providers, now_ms).await?;
        }
        if matches!(filter_kind, None | Some(LibraryKind::Sonarr)) {
            let (series_cnt, ep_cnt) = self
                .refresh_continuing_or_upcoming_series(&providers, now_ms)
                .await?;
            report.refreshed_series = series_cnt;
            report.synced_episodes = ep_cnt;
        }
        Ok(report)
    }

    async fn refresh_active_movies(
        &self,
        providers: &[Arc<dyn MetadataProvider>],
        now_ms: i64,
    ) -> Result<usize, CoreError> {
        let movies = self.store.list_movies().await?;
        let existing_jobs: HashMap<String, WantedJob> = self
            .store
            .list_wanted_jobs(Some(LibraryKind::Radarr))
            .await?
            .into_iter()
            .map(|j| (j.target_key.clone(), j))
            .collect();

        let mut refreshed = 0usize;
        for mut movie in movies {
            if !should_refresh_movie(&movie) {
                continue;
            }
            let (media, _) = movie_media_and_aliases(&movie);
            let (ids, details) = fetch_from_providers(providers, &media).await;
            let Some(details) = details else {
                continue;
            };
            apply_movie_details(&mut movie, &ids, &details);
            if let Some(col_id) = self
                .upsert_refreshed_collection(&movie, &details, now_ms)
                .await?
            {
                movie.collection_id = Some(col_id);
            } else if let Some(current) = self.store.get_movie_by_tmdb(movie.tmdb_id).await? {
                // A prior movie in this pass may have backfilled this member.
                movie.collection_id = current.collection_id;
            }
            movie.refreshed_at = Some(now_ms);
            let saved = self.store.save_movie(&movie, now_ms).await?;
            if saved.collection_id.is_some() {
                if let Some(bus) = &self.bus {
                    bus.publish(
                        crate::domain::event::Topic::Acquisition,
                        crate::domain::event::DomainEvent::SettingsChanged {
                            section: "library_collections".into(),
                        },
                    );
                }
            }
            let key = format!("movie:{}", saved.id);
            self.sync_refreshed_movie_wanted(&saved, existing_jobs.get(&key), now_ms)
                .await?;
            refreshed += 1;
        }
        Ok(refreshed)
    }

    async fn upsert_refreshed_collection(
        &self,
        movie: &CatalogMovie,
        details: &MediaDetails,
        now_ms: i64,
    ) -> Result<Option<i64>, CoreError> {
        let Some(col) = details.belongs_to_collection.as_ref() else {
            return Ok(None);
        };
        if col.id == 0 {
            return Ok(None);
        }
        let title = col
            .name
            .clone()
            .filter(|n| !n.trim().is_empty())
            .unwrap_or_else(|| format!("Collection {}", col.id));
        let saved = self
            .store
            .upsert_collection_by_tmdb(
                &CatalogCollection {
                    id: 0,
                    tmdb_id: col.id,
                    title,
                    monitored: false,
                    root_folder_id: Some(movie.root_folder_id),
                    quality_profile_id: Some(movie.quality_profile_id),
                    overview: None,
                    poster: col.poster.clone(),
                    movie_ids: Vec::new(),
                    updated_at: now_ms,
                },
                now_ms,
            )
            .await?;
        super::super::collections::attach_discovered_members(
            self.store.as_ref(),
            &self.all_metadata_providers(),
            saved.id,
            col.id,
            now_ms,
        )
        .await?;
        Ok(Some(saved.id))
    }

    async fn sync_refreshed_movie_wanted(
        &self,
        movie: &CatalogMovie,
        existing: Option<&WantedJob>,
        now_ms: i64,
    ) -> Result<(), CoreError> {
        let key = format!("movie:{}", movie.id);
        if movie.has_file && movie.cutoff_met {
            self.store.remove_wanted_job_by_key(&key).await?;
            return Ok(());
        }
        // Preserve in-flight Grabbed / Held / Searching jobs on metadata refresh.
        if existing.is_some_and(|j| {
            matches!(
                j.state,
                WantedState::Grabbed | WantedState::Held | WantedState::Searching
            )
        }) {
            return Ok(());
        }
        let eligible_at = effective_movie_air_ms(movie).unwrap_or(now_ms);
        let state = if !movie.monitored {
            WantedState::Paused
        } else if eligible_at > now_ms && !movie.has_file {
            WantedState::WaitingAirDate
        } else {
            WantedState::Wanted
        };
        let reason = existing
            .map(|j| j.reason)
            .filter(|&r| r == WantedReason::RetryAfterFail)
            .unwrap_or(if movie.has_file {
                WantedReason::CutoffUnmet
            } else {
                WantedReason::Missing
            });
        let next_search_at = existing.map_or(now_ms, |j| j.next_search_at.min(now_ms));
        self.store
            .upsert_wanted_job(
                &WantedJob {
                    target_key: key,
                    kind: WantedTargetKind::Movie,
                    movie_id: Some(movie.id),
                    reason,
                    state,
                    eligible_at,
                    next_search_at,
                    ..WantedJob::default()
                },
                now_ms,
            )
            .await?;
        Ok(())
    }

    async fn refresh_continuing_or_upcoming_series(
        &self,
        providers: &[Arc<dyn MetadataProvider>],
        now_ms: i64,
    ) -> Result<(usize, usize), CoreError> {
        let series_list = self.store.list_series().await?;
        let existing_jobs: HashMap<String, WantedJob> = self
            .store
            .list_wanted_jobs(Some(LibraryKind::Sonarr))
            .await?
            .into_iter()
            .map(|j| (j.target_key.clone(), j))
            .collect();

        let (mut refreshed_series, mut synced_episodes) = (0usize, 0usize);
        for mut series in series_list {
            if !should_refresh_series(&series) {
                continue;
            }
            let (media, _) = series_media_and_aliases(&series);
            let (ids, details) = fetch_from_providers(providers, &media).await;
            let Some(details) = details else {
                continue;
            };
            apply_series_details(&mut series, &ids, &details);
            let (seasons, episodes) =
                fetch_seasons_and_episodes(providers, &media, &ids, &details, series.monitored)
                    .await;
            let synced = self
                .store
                .sync_series_episodes(series.id, &seasons, &episodes, now_ms)
                .await?;
            synced_episodes += synced.len();
            series.next_air_date_ms = synced
                .iter()
                .filter_map(|e| e.air_date_ms)
                .filter(|&ms| ms >= now_ms)
                .min();
            series.refreshed_at = Some(now_ms);
            if let Some(saved) = self.store.save_series(&series, now_ms).await? {
                self.sync_refreshed_series_wanted(&saved, &synced, &existing_jobs, now_ms)
                    .await?;
                refreshed_series += 1;
            }
        }
        Ok((refreshed_series, synced_episodes))
    }

    async fn sync_refreshed_series_wanted(
        &self,
        series: &CatalogSeries,
        episodes: &[CatalogEpisode],
        existing_jobs: &HashMap<String, WantedJob>,
        now_ms: i64,
    ) -> Result<(), CoreError> {
        let season_mon: HashMap<u32, bool> = self
            .store
            .list_seasons(series.id)
            .await?
            .into_iter()
            .map(|s| (s.season_number, s.monitored))
            .collect();

        for ep in episodes {
            if ep.season_number == 0 {
                continue;
            }
            let key = format!(
                "ep:{}:{}:{}",
                series.id, ep.season_number, ep.episode_number
            );
            if ep.has_file && ep.cutoff_met {
                self.store.remove_wanted_job_by_key(&key).await?;
                continue;
            }
            let existing = existing_jobs.get(&key);
            if existing.is_some_and(|j| {
                matches!(
                    j.state,
                    WantedState::Grabbed | WantedState::Held | WantedState::Searching
                )
            }) {
                continue;
            }
            let sn_mon = season_mon.get(&ep.season_number).copied().unwrap_or(true);
            let active_mon = series.monitored && sn_mon && ep.monitored;
            let eligible_at = ep.air_date_ms.unwrap_or(now_ms);
            let state = if !active_mon {
                WantedState::Paused
            } else if eligible_at > now_ms && !ep.has_file {
                WantedState::WaitingAirDate
            } else {
                WantedState::Wanted
            };
            let reason = existing
                .map(|j| j.reason)
                .filter(|&r| r == WantedReason::RetryAfterFail)
                .unwrap_or(if ep.has_file {
                    WantedReason::CutoffUnmet
                } else {
                    WantedReason::Missing
                });
            let next_search_at = existing.map_or(now_ms, |j| j.next_search_at.min(now_ms));
            self.store
                .upsert_wanted_job(
                    &WantedJob {
                        target_key: key,
                        kind: WantedTargetKind::Episode,
                        series_id: Some(series.id),
                        season_number: Some(ep.season_number),
                        episode_number: Some(ep.episode_number),
                        reason,
                        state,
                        eligible_at,
                        next_search_at,
                        ..WantedJob::default()
                    },
                    now_ms,
                )
                .await?;
        }
        Ok(())
    }

    /// Executes `library_rescan` across configured root folders (`run_task("library_rescan")`).
    pub async fn tick_library_rescan(&self) -> Result<usize, CoreError> {
        self.tick_library_rescan_for_kind(None).await
    }

    /// Executes `library_rescan` filtered to `filter_kind`, adopting untracked disk files.
    pub async fn tick_library_rescan_for_kind(
        &self,
        filter_kind: Option<LibraryKind>,
    ) -> Result<usize, CoreError> {
        let now_ms = self.now_ms();
        self.record_task_execution("library_rescan", now_ms);

        if let Some(hook) = &self.rescan_hook {
            return hook.rescan(filter_kind).await;
        }
        let Some(files) = &self.files else {
            return Ok(0);
        };

        let reconciled = reconcile_library_paths(
            self.store.as_ref(),
            self.subtitle_store.as_deref(),
            files.as_ref(),
            filter_kind,
        )
        .await?;
        if reconciled.files_reconciled > 0
            || reconciled.relative_paths_repaired > 0
            || reconciled.subtitles_reconciled > 0
        {
            tracing::info!(
                files_reconciled = reconciled.files_reconciled,
                relative_paths_repaired = reconciled.relative_paths_repaired,
                subtitles_reconciled = reconciled.subtitles_reconciled,
                missing_unresolved = reconciled.missing_unresolved,
                "embedded-arr library rescan reconciled tracked catalog paths"
            );
        }

        let providers = self.all_metadata_providers();
        if providers.is_empty() {
            return Ok(reconciled.files_reconciled);
        }

        let tracked = self.collect_tracked_paths().await?;
        let scanner = LibraryDiskScanner::new(Arc::clone(files), providers);
        let mut adopted = 0usize;

        if matches!(filter_kind, None | Some(LibraryKind::Radarr)) {
            let roots = self.store.list_root_folders(LibraryKind::Radarr).await?;
            let profile = self.default_profile(LibraryKind::Radarr).await?;
            for rf in roots {
                let report = scanner.scan_movies(Path::new(&rf.path), &tracked).await?;
                for scanned in &report.adopted_movies {
                    self.adopt_scanned_movie(rf.id, &profile, scanned, now_ms)
                        .await?;
                    adopted += 1;
                }
            }
        }
        if matches!(filter_kind, None | Some(LibraryKind::Sonarr)) {
            let roots = self.store.list_root_folders(LibraryKind::Sonarr).await?;
            let profile = self.default_profile(LibraryKind::Sonarr).await?;
            for rf in roots {
                let report = scanner.scan_series(Path::new(&rf.path), &tracked).await?;
                for scanned in &report.adopted_series {
                    adopted += self
                        .adopt_scanned_series(rf.id, &profile, scanned, now_ms)
                        .await?;
                }
            }
        }
        Ok(reconciled.files_reconciled + adopted)
    }

    async fn collect_tracked_paths(&self) -> Result<HashSet<String>, CoreError> {
        let mut paths = HashSet::new();
        for movie in self.store.list_movies().await? {
            for f in self.store.list_files_for_movie(movie.id).await? {
                paths.insert(f.absolute_path);
            }
        }
        for series in self.store.list_series().await? {
            for f in self.store.list_files_for_series(series.id).await? {
                paths.insert(f.absolute_path);
            }
        }
        Ok(paths)
    }

    async fn default_profile(&self, kind: LibraryKind) -> Result<CatalogQualityProfile, CoreError> {
        let all = self.store.list_quality_profiles(kind).await?;
        Ok(all
            .iter()
            .find(|p| p.is_default)
            .or_else(|| all.first())
            .cloned()
            .unwrap_or_else(|| CatalogQualityProfile {
                id: 1,
                name: "Standard 1080p".to_owned(),
                cutoff_quality: "WEB-DL-1080p".to_owned(),
                upgrade_allowed: true,
                items: vec!["WEB-DL-1080p".to_owned()],
                rules_json: "{}".to_owned(),
                ..CatalogQualityProfile::default()
            }))
    }

    async fn adopt_scanned_movie(
        &self,
        root_folder_id: i64,
        profile: &CatalogQualityProfile,
        scanned: &ScannedMovie,
        now_ms: i64,
    ) -> Result<(), CoreError> {
        let Some(tmdb_id) = scanned.metadata.media.ids.tmdb else {
            return Ok(());
        };
        let movie = match self.store.get_movie_by_tmdb(tmdb_id).await? {
            Some(existing) => existing,
            None => {
                let mut m = CatalogMovie {
                    tmdb_id,
                    imdb_id: scanned.metadata.media.ids.imdb.clone(),
                    title: scanned.metadata.media.title.clone(),
                    title_folded: fold_title(&scanned.metadata.media.title),
                    year: scanned.metadata.media.year,
                    status: "released".to_owned(),
                    minimum_availability: "released".to_owned(),
                    root_folder_id,
                    folder_path: scanned.folder_path.to_string_lossy().into_owned(),
                    quality_profile_id: profile.id,
                    monitored: true,
                    ..CatalogMovie::default()
                };
                apply_movie_details(&mut m, &scanned.metadata.media.ids, &scanned.metadata);
                self.store.save_movie(&m, now_ms).await?
            }
        };
        let file_path = scanned.file_path.to_string_lossy().into_owned();
        let size_i64 = i64::try_from(scanned.size_bytes).unwrap_or(i64::MAX);
        let record = build_catalog_file_record(
            CatalogMediaKind::Movie,
            &movie.folder_path,
            &file_path,
            size_i64,
            None,
            None,
        );
        let cutoff = is_cutoff_met(profile, record.quality_score, record.custom_format_score);
        let _ = self
            .store
            .register_movie_file(movie.id, &record, cutoff, now_ms)
            .await?;
        Ok(())
    }

    async fn adopt_scanned_series(
        &self,
        root_folder_id: i64,
        profile: &CatalogQualityProfile,
        scanned: &ScannedSeries,
        now_ms: i64,
    ) -> Result<usize, CoreError> {
        let ids = &scanned.metadata.media.ids;
        let tvdb_id = ids.tvdb.or(ids.tmdb).unwrap_or(0);
        if tvdb_id == 0 {
            return Ok(0);
        }
        let series = match self
            .store
            .get_series_by_external(Some(tvdb_id), ids.tmdb)
            .await?
        {
            Some(existing) => existing,
            None => {
                let mut s = CatalogSeries {
                    tvdb_id,
                    tmdb_id: ids.tmdb,
                    imdb_id: ids.imdb.clone(),
                    title: scanned.metadata.media.title.clone(),
                    title_folded: fold_title(&scanned.metadata.media.title),
                    year: scanned.metadata.media.year,
                    series_type: "standard".to_owned(),
                    status: "continuing".to_owned(),
                    root_folder_id,
                    folder_path: scanned.folder_path.to_string_lossy().into_owned(),
                    season_folder: true,
                    quality_profile_id: profile.id,
                    monitored: true,
                    ..CatalogSeries::default()
                };
                apply_series_details(&mut s, ids, &scanned.metadata);
                self.store.insert_series(&s, &[], &[], now_ms).await?
            }
        };

        let mut seen_files = HashSet::new();
        for sn in &scanned.seasons {
            for ep in &sn.episodes {
                let file_path = ep.file_path.to_string_lossy().into_owned();
                if !seen_files.insert(file_path.clone()) {
                    continue;
                }
                let pairs: Vec<(u32, u32)> = ep
                    .covered_episodes
                    .iter()
                    .map(|&e| (sn.season_number, e))
                    .collect();
                let size_i64 = i64::try_from(ep.size_bytes).unwrap_or(i64::MAX);
                let record = build_catalog_file_record(
                    CatalogMediaKind::Episode,
                    &series.folder_path,
                    &file_path,
                    size_i64,
                    None,
                    None,
                );
                let cutoff =
                    is_cutoff_met(profile, record.quality_score, record.custom_format_score);
                let _ = self
                    .store
                    .register_episode_file(series.id, &pairs, &record, cutoff, now_ms)
                    .await?;
            }
        }
        Ok(seen_files.len())
    }

    /// Supervised background loop running [`Self::tick_metadata_refresh`] every `12 h`.
    pub async fn run_metadata_refresh_loop(
        self: Arc<Self>,
        cancel: impl Future<Output = ()> + Send,
    ) {
        let interval = self.config.metadata_refresh_interval;
        tokio::pin!(cancel);
        loop {
            tokio::select! {
                biased;
                () = &mut cancel => return,
                res = self.tick_metadata_refresh() => {
                    if let Err(err) = res {
                        tracing::warn!(%err, "embedded-arr metadata refresh tick failed");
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

fn should_refresh_movie(movie: &CatalogMovie) -> bool {
    if !movie.monitored {
        return false;
    }
    !movie.has_file || !movie.cutoff_met || movie.status != "released"
}

fn should_refresh_series(series: &CatalogSeries) -> bool {
    if !series.monitored {
        return false;
    }
    !series.status.eq_ignore_ascii_case("ended")
        || series.episode_file_count < series.total_episode_count
}

async fn fetch_from_providers(
    providers: &[Arc<dyn MetadataProvider>],
    media: &MediaRef,
) -> (ExternalIds, Option<MediaDetails>) {
    let mut ids = media.ids.clone();
    for p in providers {
        if let Ok(resolved) = p.resolve_ids(media.kind, &ids).await {
            ids = merge_ids(&ids, &resolved);
        }
    }
    let lookup = MediaRef {
        kind: media.kind,
        ids: ids.clone(),
        title: media.title.clone(),
        year: media.year,
    };
    for p in providers {
        if let Ok(details) = p.details(&lookup).await {
            let merged = merge_ids(&ids, &details.media.ids);
            return (merged, Some(details));
        }
    }
    (ids, None)
}

async fn fetch_seasons_and_episodes(
    providers: &[Arc<dyn MetadataProvider>],
    media: &MediaRef,
    ids: &ExternalIds,
    details: &MediaDetails,
    series_monitored: bool,
) -> (Vec<CatalogSeason>, Vec<CatalogEpisode>) {
    let lookup = MediaRef {
        kind: MediaKind::Series,
        ids: ids.clone(),
        title: details.media.title.clone(),
        year: details.media.year.or(media.year),
    };
    let mut seasons = Vec::new();
    let mut episodes = Vec::new();

    for sn in &details.seasons {
        let mon = series_monitored && sn.number > 0;
        seasons.push(CatalogSeason {
            series_id: 0,
            season_number: sn.number,
            monitored: mon,
            poster: sn.poster.clone(),
            overview: sn.overview.clone(),
        });
        let mut loaded_season = false;
        for p in providers {
            if let Ok(sd) = p.season_details(&lookup, sn.number).await {
                for ep in sd.episodes {
                    let air_ms = ep.air_date.as_deref().and_then(parse_iso_date_ms);
                    episodes.push(CatalogEpisode {
                        season_number: sn.number,
                        episode_number: ep.episode_number,
                        title: ep.name,
                        overview: ep.overview,
                        air_date_ms: air_ms,
                        air_date_utc: ep.air_date,
                        monitored: mon,
                        ..CatalogEpisode::default()
                    });
                }
                loaded_season = true;
                break;
            }
        }
        if !loaded_season {
            for ep_num in 1..=sn.episode_count {
                episodes.push(CatalogEpisode {
                    season_number: sn.number,
                    episode_number: ep_num,
                    title: format!("Episode {ep_num}"),
                    monitored: mon,
                    ..CatalogEpisode::default()
                });
            }
        }
    }
    (seasons, episodes)
}

fn apply_movie_details(movie: &mut CatalogMovie, ids: &ExternalIds, d: &MediaDetails) {
    if ids.imdb.is_some() {
        movie.imdb_id.clone_from(&ids.imdb);
    }
    if !d.media.title.trim().is_empty() {
        movie.title.clone_from(&d.media.title);
        movie.title_folded = fold_title(&movie.title);
    }
    if d.original_title.is_some() {
        movie.original_title.clone_from(&d.original_title);
    }
    if !d.aliases.is_empty() {
        movie.aliases.clone_from(&d.aliases);
    }
    movie.year = d
        .media
        .year
        .or_else(|| year_from_date(d.release_date.as_deref()))
        .or(movie.year);
    movie.status = normalize_movie_status(d.status.as_deref());
    movie.runtime_minutes = d.runtime.or(movie.runtime_minutes);
    movie.overview = d.overview.clone().or_else(|| movie.overview.clone());
    movie.poster = d.poster.clone().or_else(|| movie.poster.clone());
    movie.backdrop = d.backdrop.clone().or_else(|| movie.backdrop.clone());
    movie.rating = d.vote_average.or(movie.rating);
    let genres: Vec<String> = d
        .genres
        .iter()
        .filter_map(|g| g.name.clone())
        .filter(|n| !n.trim().is_empty())
        .collect();
    if !genres.is_empty() {
        movie.genres = genres;
    }
    if let Some(ms) = d.release_date.as_deref().and_then(parse_iso_date_ms) {
        movie.release_date_ms = Some(ms);
    }
    for rd in &d.release_dates {
        let Some(ms) = parse_iso_date_ms(&rd.date) else {
            continue;
        };
        match rd.kind {
            Some(4) => {
                movie.digital_date_ms = Some(movie.digital_date_ms.map_or(ms, |old| old.min(ms)));
            }
            Some(5) => {
                movie.physical_date_ms = Some(movie.physical_date_ms.map_or(ms, |old| old.min(ms)));
            }
            _ => {}
        }
    }
}

fn apply_series_details(series: &mut CatalogSeries, ids: &ExternalIds, d: &MediaDetails) {
    series.tmdb_id = series.tmdb_id.or(ids.tmdb);
    series.imdb_id = series.imdb_id.clone().or_else(|| ids.imdb.clone());
    if !d.media.title.trim().is_empty() {
        series.title.clone_from(&d.media.title);
        series.title_folded = fold_title(&series.title);
    }
    if d.original_title.is_some() {
        series.original_title.clone_from(&d.original_title);
    }
    if !d.aliases.is_empty() {
        series.aliases.clone_from(&d.aliases);
    }
    series.status = normalize_series_status(d.status.as_deref());
    series.overview = d.overview.clone().or_else(|| series.overview.clone());
    series.poster = d.poster.clone().or_else(|| series.poster.clone());
    series.backdrop = d.backdrop.clone().or_else(|| series.backdrop.clone());
    series.rating = d.vote_average.or(series.rating);
    if let Some(&rt) = d.episode_run_time.first() {
        series.runtime_minutes = Some(rt);
    }
    let genres: Vec<String> = d
        .genres
        .iter()
        .filter_map(|g| g.name.clone())
        .filter(|n| !n.trim().is_empty())
        .collect();
    if !genres.is_empty() {
        series.genres = genres;
    }
}

fn merge_ids(base: &ExternalIds, extra: &ExternalIds) -> ExternalIds {
    ExternalIds {
        tmdb: base.tmdb.or(extra.tmdb),
        tvdb: base.tvdb.or(extra.tvdb),
        imdb: base.imdb.clone().or_else(|| extra.imdb.clone()),
    }
}

fn normalize_movie_status(raw: Option<&str>) -> String {
    match raw
        .unwrap_or("released")
        .trim()
        .to_ascii_lowercase()
        .as_str()
    {
        "announced" | "rumored" | "planned" | "post production" | "in production" => {
            "announced".to_owned()
        }
        "in cinemas" | "in_cinemas" | "theatrical" => "in_cinemas".to_owned(),
        _ => "released".to_owned(),
    }
}

fn normalize_series_status(raw: Option<&str>) -> String {
    match raw
        .unwrap_or("continuing")
        .trim()
        .to_ascii_lowercase()
        .as_str()
    {
        "ended" | "canceled" | "cancelled" => "ended".to_owned(),
        "upcoming" | "in production" | "planned" | "pilot" => "upcoming".to_owned(),
        _ => "continuing".to_owned(),
    }
}

fn effective_movie_air_ms(movie: &CatalogMovie) -> Option<i64> {
    match movie.minimum_availability.as_str() {
        "announced" => Some(0),
        "in_cinemas" => movie
            .release_date_ms
            .or(movie.digital_date_ms)
            .or(movie.physical_date_ms),
        _ => movie
            .digital_date_ms
            .or(movie.physical_date_ms)
            .or(movie.release_date_ms),
    }
}

fn year_from_date(iso: Option<&str>) -> Option<u16> {
    let head = iso?.trim().get(..4)?;
    head.parse::<u16>().ok().filter(|&y| y >= 1880)
}

/// Pure civil calendar `YYYY-MM-DD` (or ISO-8601 prefix) parser to UTC epoch milliseconds.
fn parse_iso_date_ms(raw: &str) -> Option<i64> {
    let date_part = raw.trim().get(..10)?;
    let mut parts = date_part.split('-');
    let year: i64 = parts.next()?.parse().ok()?;
    let month: i64 = parts.next()?.parse().ok()?;
    let day: i64 = parts.next()?.parse().ok()?;
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let y = year - i64::from(month <= 2);
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = month + if month > 2 { -3 } else { 9 };
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some(days.saturating_mul(86_400_000))
}
