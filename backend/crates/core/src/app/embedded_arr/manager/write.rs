//! Per-title write operations (`add`, `update`, `remove`, `bulk_*`, `set_monitored`).

use std::path::{Path, PathBuf};

use crate::{
    app::import::title_with_year,
    domain::{
        media::{ExternalIds, MediaKind, MediaRef},
        CoreError,
    },
    ports::{
        AddOptions, LibraryItem, LibraryKind, LibraryPatch, LinkKind, MediaDetails,
        MetadataProvider, MonitorScope, RemoveOptions, RemoveOutcome, SearchTarget,
    },
};

use super::{
    super::{
        importer::fold_title,
        store_port::{
            is_cutoff_met, real_external_id, CatalogCollection, CatalogEpisode, CatalogFile,
            CatalogHistoryEntry, CatalogMovie, CatalogQualityProfile, CatalogRootFolder,
            CatalogSeason, CatalogSeries, HistoryEventType, WantedJob, WantedReason, WantedState,
            WantedTargetKind,
        },
    },
    read::{
        effective_movie_air_ms, movie_to_item, parse_iso_date_ms, series_to_item, year_from_date,
        LookupMaps,
    },
    EmbeddedLibraryManager,
};

impl EmbeddedLibraryManager {
    pub(super) async fn add_impl(
        &self,
        media: &MediaRef,
        options: &AddOptions,
    ) -> Result<LibraryItem, CoreError> {
        if media.kind != self.kind.media_kind() {
            return Err(CoreError::invalid(format!(
                "Cannot add {:?} through {:?} library manager.",
                media.kind, self.kind
            )));
        }
        let now_ms = self.now_ms();
        let root = self.resolve_root_folder(options.root_folder_id).await?;
        let profile = self
            .resolve_quality_profile(options.quality_profile_id)
            .await?;
        let tags = self.ensure_tag_labels(&options.tags, now_ms).await?;

        match self.kind {
            LibraryKind::Radarr => {
                self.add_movie_flow(media, options, &root, &profile, tags, now_ms)
                    .await
            }
            LibraryKind::Sonarr => {
                self.add_series_flow(media, options, &root, &profile, tags, now_ms)
                    .await
            }
        }
    }

    async fn add_movie_flow(
        &self,
        media: &MediaRef,
        options: &AddOptions,
        root: &CatalogRootFolder,
        profile: &CatalogQualityProfile,
        tags: Vec<String>,
        now_ms: i64,
    ) -> Result<LibraryItem, CoreError> {
        let (ids, details) = self.fetch_metadata(media).await?;
        let tmdb_id = ids
            .tmdb
            .ok_or_else(|| CoreError::invalid("Adding a movie requires a TMDB id."))?;
        let collection_id = self
            .upsert_movie_collection(details.as_ref(), root.id, profile.id, now_ms)
            .await?;

        let movie = build_movie_from_meta(
            media,
            tmdb_id,
            &ids,
            details.as_ref(),
            root,
            profile.id,
            collection_id,
            tags,
            options.monitored.unwrap_or(true),
        );
        let saved = self.store.save_movie(&movie, now_ms).await?;
        if saved.collection_id.is_some() {
            self.collection_updated();
        }
        let search_now = options.search_on_add.unwrap_or(false);
        self.sync_movie_wanted(&saved, search_now, now_ms).await?;

        if search_now {
            if let Some(trigger) = &self.automation {
                let full_ref = movie_media_ref(&saved);
                trigger
                    .trigger_search(
                        LibraryKind::Radarr,
                        saved.id,
                        &full_ref,
                        &SearchTarget::Movie,
                    )
                    .await?;
            }
        }
        let maps = LookupMaps::load(self.store.as_ref(), self.kind).await?;
        Ok(movie_to_item(&saved, &maps))
    }

    async fn add_series_flow(
        &self,
        media: &MediaRef,
        options: &AddOptions,
        root: &CatalogRootFolder,
        profile: &CatalogQualityProfile,
        tags: Vec<String>,
        now_ms: i64,
    ) -> Result<LibraryItem, CoreError> {
        let (ids, details) = self.fetch_metadata(media).await?;
        let tvdb_id = ids
            .tvdb
            .ok_or_else(|| CoreError::invalid("Adding a series requires a TVDB id."))?;
        let monitored = options.monitored.unwrap_or(true);
        let season_folder = options.season_folder.unwrap_or(true);

        let (seasons, episodes) = self
            .build_seasons_and_episodes(media, &ids, details.as_ref(), monitored)
            .await;
        let next_air = episodes
            .iter()
            .filter_map(|e| e.air_date_ms)
            .filter(|&ms| ms >= now_ms)
            .min();
        let series = build_series_from_meta(
            media,
            tvdb_id,
            &ids,
            details.as_ref(),
            root,
            profile.id,
            tags,
            monitored,
            season_folder,
            next_air,
        );
        let saved = self
            .store
            .insert_series(&series, &seasons, &episodes, now_ms)
            .await?;
        let search_now = options.search_on_add.unwrap_or(false);
        self.sync_all_series_wanted(&saved, search_now, now_ms)
            .await?;

        if search_now {
            if let Some(trigger) = &self.automation {
                let full_ref = series_media_ref(&saved);
                trigger
                    .trigger_search(
                        LibraryKind::Sonarr,
                        saved.id,
                        &full_ref,
                        &SearchTarget::Series,
                    )
                    .await?;
            }
        }
        let maps = LookupMaps::load(self.store.as_ref(), self.kind).await?;
        Ok(series_to_item(&saved, &maps))
    }

    pub(super) async fn update_impl(
        &self,
        library_id: i64,
        patch: &LibraryPatch,
    ) -> Result<LibraryItem, CoreError> {
        let now_ms = self.now_ms();
        match self.kind {
            LibraryKind::Radarr => self.update_movie_flow(library_id, patch, now_ms).await,
            LibraryKind::Sonarr => self.update_series_flow(library_id, patch, now_ms).await,
        }
    }

    async fn update_movie_flow(
        &self,
        library_id: i64,
        patch: &LibraryPatch,
        now_ms: i64,
    ) -> Result<LibraryItem, CoreError> {
        let mut movie = self
            .store
            .get_movie(library_id)
            .await?
            .ok_or_else(|| CoreError::not_found(format!("Movie {library_id} not found.")))?;
        if let Some(m) = patch.monitored {
            movie.monitored = m;
        }
        if let Some(qp_id) = patch.quality_profile_id {
            let profile = self.resolve_quality_profile(Some(qp_id)).await?;
            movie.quality_profile_id = profile.id;
            let files = self.store.list_files_for_movie(movie.id).await?;
            if let Some(f) = files.first() {
                movie.cutoff_met = is_cutoff_met(&profile, f.quality_score, f.custom_format_score);
            }
        }
        if let Some(raw_tags) = &patch.tags {
            movie.tags = self.ensure_tag_labels(raw_tags, now_ms).await?;
        }
        if let Some(avail) = &patch.minimum_availability {
            if let Some(normalized) = normalize_minimum_availability(avail) {
                movie.minimum_availability = normalized.to_owned();
            }
        }
        if let Some(rf_id) = patch.root_folder_id {
            if rf_id != movie.root_folder_id {
                let new_rf = self.resolve_root_folder(Some(rf_id)).await?;
                let new_folder = format_title_folder(&new_rf.path, &movie.title, movie.year);
                if patch.move_files.unwrap_or(true) {
                    let files = self.store.list_files_for_movie(movie.id).await?;
                    self.migrate_files_to_folder(&files, &movie.folder_path, &new_folder)
                        .await?;
                }
                movie.root_folder_id = new_rf.id;
                movie.folder_path = new_folder;
            }
        }
        let saved = self.store.save_movie(&movie, now_ms).await?;
        if saved.collection_id.is_some() {
            self.collection_updated();
        }
        self.sync_movie_wanted(&saved, false, now_ms).await?;
        let maps = LookupMaps::load(self.store.as_ref(), self.kind).await?;
        Ok(movie_to_item(&saved, &maps))
    }

    async fn update_series_flow(
        &self,
        library_id: i64,
        patch: &LibraryPatch,
        now_ms: i64,
    ) -> Result<LibraryItem, CoreError> {
        let mut series = self
            .store
            .get_series(library_id)
            .await?
            .ok_or_else(|| CoreError::not_found(format!("Series {library_id} not found.")))?;
        if let Some(m) = patch.monitored {
            series.monitored = m;
        }
        if let Some(qp_id) = patch.quality_profile_id {
            let profile = self.resolve_quality_profile(Some(qp_id)).await?;
            series.quality_profile_id = profile.id;
            let files = self.store.list_files_for_series(series.id).await?;
            for f in &files {
                let met = is_cutoff_met(&profile, f.quality_score, f.custom_format_score);
                self.store.set_file_cutoff_met(f.id, met, now_ms).await?;
            }
        }
        if let Some(raw_tags) = &patch.tags {
            series.tags = self.ensure_tag_labels(raw_tags, now_ms).await?;
        }
        if let Some(season_folder) = patch.season_folder {
            series.season_folder = season_folder;
        }
        if let Some(rf_id) = patch.root_folder_id {
            if rf_id != series.root_folder_id {
                let new_rf = self.resolve_root_folder(Some(rf_id)).await?;
                let new_folder = format_title_folder(&new_rf.path, &series.title, series.year);
                if patch.move_files.unwrap_or(true) {
                    let files = self.store.list_files_for_series(series.id).await?;
                    self.migrate_files_to_folder(&files, &series.folder_path, &new_folder)
                        .await?;
                }
                series.root_folder_id = new_rf.id;
                series.folder_path = new_folder;
            }
        }
        let saved = self
            .store
            .save_series(&series, now_ms)
            .await?
            .ok_or_else(|| CoreError::not_found(format!("Series {library_id} not found.")))?;
        self.sync_all_series_wanted(&saved, false, now_ms).await?;
        let maps = LookupMaps::load(self.store.as_ref(), self.kind).await?;
        Ok(series_to_item(&saved, &maps))
    }

    pub(super) async fn remove_impl(
        &self,
        library_id: i64,
        options: &RemoveOptions,
    ) -> Result<RemoveOutcome, CoreError> {
        let now_ms = self.now_ms();
        let (title, removed_files) = match self.kind {
            LibraryKind::Radarr => {
                let (movie, files) =
                    self.store.delete_movie(library_id).await?.ok_or_else(|| {
                        CoreError::not_found(format!("Movie {library_id} not found."))
                    })?;
                (movie.title, files)
            }
            LibraryKind::Sonarr => {
                let (series, files) =
                    self.store.delete_series(library_id).await?.ok_or_else(|| {
                        CoreError::not_found(format!("Series {library_id} not found."))
                    })?;
                (series.title, files)
            }
        };

        let mut files_removed = 0u32;
        if options.delete_files {
            for file in &removed_files {
                self.files
                    .remove_file(Path::new(&file.absolute_path))
                    .await?;
                files_removed += 1;
            }
            if files_removed > 0 {
                self.store
                    .append_history(
                        &CatalogHistoryEntry {
                            id: 0,
                            kind: self.kind,
                            movie_id: None,
                            series_id: None,
                            season_number: None,
                            episode_number: None,
                            event_type: HistoryEventType::Deleted,
                            release_title: title,
                            quality_name: None,
                            score: None,
                            source_id: None,
                            dedupe_key: None,
                            info_hash: None,
                            acquisition_id: None,
                            file_path: None,
                            message: Some(format!("Deleted {files_removed} file(s) with title.")),
                            created_at: now_ms,
                        },
                        now_ms,
                    )
                    .await?;
            }
        }
        Ok(RemoveOutcome { files_removed })
    }

    pub(super) async fn bulk_update_impl(
        &self,
        ids: &[i64],
        patch: &LibraryPatch,
    ) -> Result<usize, CoreError> {
        let mut count = 0usize;
        for &id in ids {
            self.update_impl(id, patch).await?;
            count += 1;
        }
        Ok(count)
    }

    pub(super) async fn bulk_remove_impl(
        &self,
        ids: &[i64],
        options: &RemoveOptions,
    ) -> Result<RemoveOutcome, CoreError> {
        let mut total_files = 0u32;
        for &id in ids {
            let out = self.remove_impl(id, options).await?;
            total_files = total_files.saturating_add(out.files_removed);
        }
        Ok(RemoveOutcome {
            files_removed: total_files,
        })
    }

    pub(super) async fn set_monitored_impl(
        &self,
        scope: &MonitorScope,
    ) -> Result<usize, CoreError> {
        let now_ms = self.now_ms();
        match (self.kind, scope) {
            (
                LibraryKind::Radarr,
                MonitorScope::Series {
                    library_id,
                    monitored,
                },
            ) => {
                let patch = LibraryPatch {
                    monitored: Some(*monitored),
                    ..LibraryPatch::default()
                };
                self.update_impl(*library_id, &patch).await?;
                Ok(1)
            }
            (LibraryKind::Radarr, _) => Err(CoreError::invalid(
                "Movies do not have seasons or episodes to monitor.",
            )),
            (
                LibraryKind::Sonarr,
                MonitorScope::Series {
                    library_id,
                    monitored,
                },
            ) => {
                let patch = LibraryPatch {
                    monitored: Some(*monitored),
                    ..LibraryPatch::default()
                };
                self.update_impl(*library_id, &patch).await?;
                Ok(1)
            }
            (
                LibraryKind::Sonarr,
                MonitorScope::Season {
                    library_id,
                    season,
                    monitored,
                },
            ) => {
                let changed = self
                    .store
                    .set_season_monitored(*library_id, *season, *monitored, now_ms)
                    .await?;
                let series = self
                    .store
                    .get_series(*library_id)
                    .await?
                    .ok_or_else(|| CoreError::not_found("Series not found."))?;
                self.sync_all_series_wanted(&series, false, now_ms).await?;
                Ok(changed)
            }
            (
                LibraryKind::Sonarr,
                MonitorScope::Episodes {
                    library_id,
                    episodes,
                    monitored,
                },
            ) => {
                let changed = self
                    .store
                    .set_episodes_monitored(*library_id, episodes, *monitored, now_ms)
                    .await?;
                let series = self
                    .store
                    .get_series(*library_id)
                    .await?
                    .ok_or_else(|| CoreError::not_found("Series not found."))?;
                self.sync_all_series_wanted(&series, false, now_ms).await?;
                Ok(changed)
            }
        }
    }

    // --- Shared metadata, folder, and wanted-job helpers -------------------

    pub(super) async fn resolve_root_folder(
        &self,
        requested: Option<i64>,
    ) -> Result<CatalogRootFolder, CoreError> {
        if let Some(id) = requested {
            let rf =
                self.store.get_root_folder(id).await?.ok_or_else(|| {
                    CoreError::invalid(format!("Root folder {id} does not exist."))
                })?;
            if rf.kind != self.kind {
                return Err(CoreError::invalid(format!(
                    "Root folder {id} belongs to {:?}, not {:?}.",
                    rf.kind, self.kind
                )));
            }
            return Ok(rf);
        }
        self.store
            .list_root_folders(self.kind)
            .await?
            .into_iter()
            .next()
            .ok_or_else(|| {
                CoreError::invalid("No root folder is configured; add a root folder first.")
            })
    }

    pub(super) async fn resolve_quality_profile(
        &self,
        requested: Option<i64>,
    ) -> Result<CatalogQualityProfile, CoreError> {
        if let Some(id) = requested {
            return self.store.get_quality_profile(id).await?.ok_or_else(|| {
                CoreError::invalid(format!("Quality profile {id} does not exist."))
            });
        }
        let all = self.store.list_quality_profiles(self.kind).await?;
        all.iter()
            .find(|p| p.is_default)
            .or_else(|| all.first())
            .cloned()
            .ok_or_else(|| CoreError::invalid("No quality profiles are configured."))
    }

    pub(super) async fn ensure_tag_labels(
        &self,
        labels: &[String],
        now_ms: i64,
    ) -> Result<Vec<String>, CoreError> {
        let mut out = Vec::with_capacity(labels.len());
        for raw in labels {
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                continue;
            }
            let tag = self.store.ensure_tag(trimmed, now_ms).await?;
            if !out
                .iter()
                .any(|t: &String| t.eq_ignore_ascii_case(&tag.label))
            {
                out.push(tag.label);
            }
        }
        Ok(out)
    }

    pub(super) async fn fetch_metadata(
        &self,
        media: &MediaRef,
    ) -> Result<(ExternalIds, Option<MediaDetails>), CoreError> {
        let Some(provider) = &self.metadata else {
            return Ok((media.ids.clone(), None));
        };
        let resolved = provider
            .resolve_ids(media.kind, &media.ids)
            .await
            .unwrap_or_else(|_| media.ids.clone());
        let merged_ids = merge_external_ids(&media.ids, &resolved);
        let lookup_ref = MediaRef {
            kind: media.kind,
            ids: merged_ids.clone(),
            title: media.title.clone(),
            year: media.year,
        };
        match provider.details(&lookup_ref).await {
            Ok(details) => {
                let final_ids = merge_external_ids(&merged_ids, &details.media.ids);
                Ok((final_ids, Some(details)))
            }
            Err(_) => Ok((merged_ids, None)),
        }
    }

    pub(super) async fn upsert_movie_collection(
        &self,
        details: Option<&MediaDetails>,
        root_folder_id: i64,
        quality_profile_id: i64,
        now_ms: i64,
    ) -> Result<Option<i64>, CoreError> {
        let Some(col_ref) = details.and_then(|d| d.belongs_to_collection.as_ref()) else {
            return Ok(None);
        };
        if col_ref.id == 0 {
            return Ok(None);
        }
        let title = col_ref
            .name
            .clone()
            .filter(|n| !n.trim().is_empty())
            .unwrap_or_else(|| format!("Collection {}", col_ref.id));
        let col = self
            .store
            .upsert_collection_by_tmdb(
                &CatalogCollection {
                    id: 0,
                    tmdb_id: col_ref.id,
                    title,
                    monitored: false,
                    root_folder_id: Some(root_folder_id),
                    quality_profile_id: Some(quality_profile_id),
                    overview: None,
                    poster: col_ref.poster.clone(),
                    movie_ids: Vec::new(),
                    updated_at: now_ms,
                },
                now_ms,
            )
            .await?;
        if let Some(provider) = self.metadata.as_ref() {
            super::super::collections::attach_discovered_members(
                self.store.as_ref(),
                std::slice::from_ref(provider),
                col.id,
                col_ref.id,
                now_ms,
            )
            .await?;
        }
        Ok(Some(col.id))
    }

    pub(super) async fn build_seasons_and_episodes(
        &self,
        media: &MediaRef,
        ids: &ExternalIds,
        details: Option<&MediaDetails>,
        series_monitored: bool,
    ) -> (Vec<CatalogSeason>, Vec<CatalogEpisode>) {
        let Some(details) = details else {
            return (Vec::new(), Vec::new());
        };
        let lookup_ref = MediaRef {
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
            collect_season_episodes(
                self.metadata.as_deref(),
                &lookup_ref,
                sn.number,
                sn.episode_count,
                mon,
                &mut episodes,
            )
            .await;
        }
        (seasons, episodes)
    }

    pub(super) async fn sync_movie_wanted(
        &self,
        movie: &CatalogMovie,
        force_immediate: bool,
        now_ms: i64,
    ) -> Result<(), CoreError> {
        let key = format!("movie:{}", movie.id);
        if movie.has_file && movie.cutoff_met {
            self.store.remove_wanted_job_by_key(&key).await?;
            return Ok(());
        }
        let eligible_at = effective_movie_air_ms(movie).unwrap_or(now_ms);
        let state = if !movie.monitored {
            WantedState::Paused
        } else if !force_immediate && eligible_at > now_ms && !movie.has_file {
            WantedState::WaitingAirDate
        } else {
            WantedState::Wanted
        };
        let reason = if movie.has_file {
            WantedReason::CutoffUnmet
        } else {
            WantedReason::Missing
        };
        self.store
            .upsert_wanted_job(
                &WantedJob {
                    target_key: key,
                    kind: WantedTargetKind::Movie,
                    movie_id: Some(movie.id),
                    reason,
                    state,
                    eligible_at,
                    next_search_at: now_ms,
                    ..WantedJob::default()
                },
                now_ms,
            )
            .await?;
        Ok(())
    }

    pub(super) async fn sync_all_series_wanted(
        &self,
        series: &CatalogSeries,
        force_immediate: bool,
        now_ms: i64,
    ) -> Result<(), CoreError> {
        let season_mon: std::collections::HashMap<u32, bool> = self
            .store
            .list_seasons(series.id)
            .await?
            .into_iter()
            .map(|s| (s.season_number, s.monitored))
            .collect();
        let eps = self.store.list_episodes(series.id).await?;

        for ep in &eps {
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
            let sn_mon = season_mon.get(&ep.season_number).copied().unwrap_or(true);
            let active_mon = series.monitored && sn_mon && ep.monitored;
            let eligible_at = ep.air_date_ms.unwrap_or(now_ms);
            let state = if !active_mon {
                WantedState::Paused
            } else if !force_immediate && eligible_at > now_ms && !ep.has_file {
                WantedState::WaitingAirDate
            } else {
                WantedState::Wanted
            };
            let reason = if ep.has_file {
                WantedReason::CutoffUnmet
            } else {
                WantedReason::Missing
            };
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
                        next_search_at: now_ms,
                        ..WantedJob::default()
                    },
                    now_ms,
                )
                .await?;
        }
        Ok(())
    }

    async fn migrate_files_to_folder(
        &self,
        files: &[CatalogFile],
        old_folder: &str,
        new_folder: &str,
    ) -> Result<(), CoreError> {
        for f in files {
            let rel = Path::new(&f.absolute_path)
                .strip_prefix(Path::new(old_folder))
                .ok()
                .map(Path::to_path_buf)
                .unwrap_or_else(|| PathBuf::from(&f.relative_path));
            let target = Path::new(new_folder).join(&rel);
            if let Some(parent) = target.parent() {
                self.files.create_dir_all(parent).await?;
            }
            let src = Path::new(&f.absolute_path);
            if self.files.exists(src).await? && src != target.as_path() {
                self.files.place(src, &target, LinkKind::Move).await?;
            }
            let rel_str = rel.to_string_lossy().into_owned();
            let abs_str = target.to_string_lossy().into_owned();
            self.store
                .update_file_path(f.id, &rel_str, &abs_str)
                .await?;
        }
        Ok(())
    }
}

async fn collect_season_episodes(
    provider: Option<&dyn MetadataProvider>,
    lookup_ref: &MediaRef,
    season_num: u32,
    episode_count: u32,
    monitored: bool,
    out: &mut Vec<CatalogEpisode>,
) {
    if let Some(p) = provider {
        if let Ok(sd) = p.season_details(lookup_ref, season_num).await {
            for ep in sd.episodes {
                let air_ms = ep.air_date.as_deref().and_then(parse_iso_date_ms);
                out.push(CatalogEpisode {
                    season_number: season_num,
                    episode_number: ep.episode_number,
                    title: ep.name,
                    overview: ep.overview,
                    air_date_ms: air_ms,
                    air_date_utc: ep.air_date,
                    monitored,
                    ..CatalogEpisode::default()
                });
            }
            return;
        }
    }
    for ep_num in 1..=episode_count {
        out.push(CatalogEpisode {
            season_number: season_num,
            episode_number: ep_num,
            title: format!("Episode {ep_num}"),
            monitored,
            ..CatalogEpisode::default()
        });
    }
}

fn merge_external_ids(base: &ExternalIds, extra: &ExternalIds) -> ExternalIds {
    ExternalIds {
        tmdb: base.tmdb.or(extra.tmdb),
        tvdb: base.tvdb.or(extra.tvdb),
        imdb: base.imdb.clone().or_else(|| extra.imdb.clone()),
    }
}

pub(super) fn format_title_folder(root_path: &str, title: &str, year: Option<u16>) -> String {
    let leaf = if title.trim().is_empty() {
        match year {
            Some(y) => format!("Unknown Title ({y})"),
            None => "Unknown Title".to_owned(),
        }
    } else {
        title_with_year(title, year)
    };
    let base = root_path.trim_end_matches('/');
    if base.is_empty() {
        format!("/{leaf}")
    } else {
        format!("{base}/{leaf}")
    }
}

#[allow(clippy::too_many_arguments)]
fn build_movie_from_meta(
    media: &MediaRef,
    tmdb_id: u32,
    ids: &ExternalIds,
    details: Option<&MediaDetails>,
    root: &CatalogRootFolder,
    quality_profile_id: i64,
    collection_id: Option<i64>,
    tags: Vec<String>,
    monitored: bool,
) -> CatalogMovie {
    let title = details
        .map(|d| d.media.title.as_str())
        .filter(|t| !t.trim().is_empty())
        .or_else(|| (!media.title.trim().is_empty()).then_some(media.title.as_str()))
        .map(str::to_owned)
        .unwrap_or_else(|| format!("Movie {tmdb_id}"));
    let year = details
        .and_then(|d| {
            d.media
                .year
                .or_else(|| year_from_date(d.release_date.as_deref()))
        })
        .or(media.year);
    let release_date_ms = details
        .and_then(|d| d.release_date.as_deref())
        .and_then(parse_iso_date_ms);
    let (digital_date_ms, physical_date_ms) = extract_movie_window_dates(details);
    let status = normalize_movie_status(details.and_then(|d| d.status.as_deref()));
    let genres = extract_genre_names(details);

    CatalogMovie {
        id: 0,
        tmdb_id,
        imdb_id: ids.imdb.clone(),
        title_folded: fold_title(&title),
        folder_path: format_title_folder(&root.path, &title, year),
        title,
        original_title: details.and_then(|d| d.original_title.clone()),
        aliases: details.map(|d| d.aliases.clone()).unwrap_or_default(),
        year,
        runtime_minutes: details.and_then(|d| d.runtime),
        status,
        minimum_availability: "released".to_owned(),
        release_date_ms,
        digital_date_ms,
        physical_date_ms,
        overview: details.and_then(|d| d.overview.clone()),
        poster: details.and_then(|d| d.poster.clone()),
        backdrop: details.and_then(|d| d.backdrop.clone()),
        genres,
        rating: details.and_then(|d| d.vote_average),
        collection_id,
        root_folder_id: root.id,
        quality_profile_id,
        delay_profile_id: None,
        tags,
        monitored,
        ..CatalogMovie::default()
    }
}

#[allow(clippy::too_many_arguments)]
fn build_series_from_meta(
    media: &MediaRef,
    tvdb_id: u32,
    ids: &ExternalIds,
    details: Option<&MediaDetails>,
    root: &CatalogRootFolder,
    quality_profile_id: i64,
    tags: Vec<String>,
    monitored: bool,
    season_folder: bool,
    next_air_date_ms: Option<i64>,
) -> CatalogSeries {
    let title = details
        .map(|d| d.media.title.as_str())
        .filter(|t| !t.trim().is_empty())
        .or_else(|| (!media.title.trim().is_empty()).then_some(media.title.as_str()))
        .map(str::to_owned)
        .unwrap_or_else(|| format!("Series {tvdb_id}"));
    let year = details
        .and_then(|d| {
            d.media
                .year
                .or_else(|| year_from_date(d.release_date.as_deref()))
        })
        .or(media.year);
    let status = normalize_series_status(details.and_then(|d| d.status.as_deref()));
    let runtime = details.and_then(|d| d.runtime.or_else(|| d.episode_run_time.first().copied()));

    CatalogSeries {
        id: 0,
        tvdb_id,
        tmdb_id: ids.tmdb,
        imdb_id: ids.imdb.clone(),
        title_folded: fold_title(&title),
        folder_path: format_title_folder(&root.path, &title, year),
        title,
        original_title: details.and_then(|d| d.original_title.clone()),
        aliases: details.map(|d| d.aliases.clone()).unwrap_or_default(),
        year,
        series_type: "standard".to_owned(),
        status,
        network: None,
        runtime_minutes: runtime,
        overview: details.and_then(|d| d.overview.clone()),
        poster: details.and_then(|d| d.poster.clone()),
        backdrop: details.and_then(|d| d.backdrop.clone()),
        genres: extract_genre_names(details),
        rating: details.and_then(|d| d.vote_average),
        root_folder_id: root.id,
        season_folder,
        quality_profile_id,
        delay_profile_id: None,
        tags,
        monitored,
        next_air_date_ms,
        ..CatalogSeries::default()
    }
}

pub(super) fn extract_movie_window_dates(
    details: Option<&MediaDetails>,
) -> (Option<i64>, Option<i64>) {
    let Some(details) = details else {
        return (None, None);
    };
    let digital = details
        .release_dates
        .iter()
        .filter(|r| r.kind == Some(4))
        .filter_map(|r| parse_iso_date_ms(&r.date))
        .min();
    let physical = details
        .release_dates
        .iter()
        .filter(|r| r.kind == Some(5))
        .filter_map(|r| parse_iso_date_ms(&r.date))
        .min();
    (digital, physical)
}

pub(super) fn extract_genre_names(details: Option<&MediaDetails>) -> Vec<String> {
    details
        .map(|d| {
            d.genres
                .iter()
                .filter_map(|g| g.name.clone())
                .filter(|n| !n.trim().is_empty())
                .collect()
        })
        .unwrap_or_default()
}

pub(super) fn normalize_movie_status(raw: Option<&str>) -> String {
    match raw.unwrap_or("released").to_ascii_lowercase().as_str() {
        "in production" | "post production" | "planned" | "rumored" | "announced" => {
            "announced".to_owned()
        }
        "in cinemas" | "incinemas" => "in_cinemas".to_owned(),
        _ => "released".to_owned(),
    }
}

fn normalize_minimum_availability(raw: &str) -> Option<&'static str> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "announced" => Some("announced"),
        "in_cinemas" | "incinemas" | "in cinemas" => Some("in_cinemas"),
        "released" | "digital" | "physical" => Some("released"),
        _ => None,
    }
}

pub(super) fn normalize_series_status(raw: Option<&str>) -> String {
    match raw.unwrap_or("continuing").to_ascii_lowercase().as_str() {
        "ended" | "canceled" | "cancelled" => "ended".to_owned(),
        "in production" | "planned" | "pilot" | "upcoming" => "upcoming".to_owned(),
        _ => "continuing".to_owned(),
    }
}

pub(super) fn movie_media_ref(m: &CatalogMovie) -> MediaRef {
    MediaRef {
        kind: MediaKind::Movie,
        ids: ExternalIds {
            tmdb: real_external_id(Some(m.tmdb_id)),
            tvdb: None,
            imdb: m.imdb_id.clone(),
        },
        title: m.title.clone(),
        year: m.year,
    }
}

pub(super) fn series_media_ref(s: &CatalogSeries) -> MediaRef {
    MediaRef {
        kind: MediaKind::Series,
        ids: ExternalIds {
            tmdb: real_external_id(s.tmdb_id),
            tvdb: real_external_id(Some(s.tvdb_id)),
            imdb: s.imdb_id.clone(),
        },
        title: s.title.clone(),
        year: s.year,
    }
}

#[cfg(test)]
mod format_title_folder_tests {
    use super::format_title_folder;

    #[test]
    fn format_title_folder_prevents_double_year_and_uses_smart_colons() {
        assert_eq!(
            format_title_folder("/tv", "Bluey (2018)", Some(2018)),
            "/tv/Bluey (2018)"
        );
        assert_eq!(
            format_title_folder("/tv/", "The Walking Dead: Dead City", Some(2023)),
            "/tv/The Walking Dead - Dead City (2023)"
        );
        assert_eq!(
            format_title_folder("/movies", "Doraemon: Nobita's Dinosaur", Some(2006)),
            "/movies/Doraemon - Nobita's Dinosaur (2006)"
        );
        assert_eq!(
            format_title_folder("/tv", "Re:Zero", Some(2016)),
            "/tv/Re-Zero (2016)"
        );
        assert_eq!(
            format_title_folder("/tv", "   ", Some(2024)),
            "/tv/Unknown Title (2024)"
        );
    }
}
