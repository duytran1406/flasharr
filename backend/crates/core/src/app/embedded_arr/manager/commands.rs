//! Per-title action commands (`search`, `refresh`, `rename`, `import_files`, `remove_file`).

use std::{
    collections::{HashMap, HashSet},
    path::Path,
};

use crate::{
    app::import::{classify, normalize_video_extension, sanitize_name, FileKind},
    domain::{
        media::{MediaKind, MediaRef},
        release::smart_parse,
        CoreError,
    },
    ports::{
        CommandTicket, ImportOptions, ImportedFile, LibraryKind, LinkKind, RenameScope,
        SearchTarget,
    },
};

use super::{
    super::{
        importer::{
            basename_of, collect_placed_sizes, fold_title, import_single_episode_file,
            import_single_movie_file, parse_episode_numbers,
        },
        reconcile::{
            collect_occupied_file_paths, reconcile_movie_files, reconcile_series_files,
        },
        store_port::{
            CatalogEpisode, CatalogFile, CatalogHistoryEntry, CatalogMediaKind, CatalogMovie,
            CatalogSeries, HistoryEventType, WantedState,
        },
    },
    read::{parse_iso_date_ms, year_from_date},
    write::{
        extract_genre_names, extract_movie_window_dates, movie_media_ref, normalize_movie_status,
        normalize_series_status, series_media_ref,
    },
    EmbeddedLibraryManager,
};

impl EmbeddedLibraryManager {
    pub(super) async fn search_impl(
        &self,
        media: &MediaRef,
        target: &SearchTarget,
    ) -> Result<CommandTicket, CoreError> {
        let now_ms = self.now_ms();
        match (self.kind, media.kind, target) {
            (LibraryKind::Radarr, MediaKind::Movie, SearchTarget::Movie) => {
                let movie = self.find_movie_for_search(media).await?;
                self.sync_movie_wanted(&movie, true, now_ms).await?;
                if let Some(trigger) = &self.automation {
                    let full = movie_media_ref(&movie);
                    return trigger
                        .trigger_search(LibraryKind::Radarr, movie.id, &full, target)
                        .await;
                }
                Ok(self.next_command_ticket("search"))
            }
            (LibraryKind::Radarr, _, _) => Err(CoreError::invalid(
                "Embedded movie manager only supports movie searches.",
            )),
            (
                LibraryKind::Sonarr,
                MediaKind::Series,
                SearchTarget::Series | SearchTarget::Season { .. } | SearchTarget::Episode { .. },
            ) => {
                let series = self.find_series_for_search(media).await?;
                self.mark_series_target_due(&series, target, now_ms).await?;
                if let Some(trigger) = &self.automation {
                    let full = series_media_ref(&series);
                    return trigger
                        .trigger_search(LibraryKind::Sonarr, series.id, &full, target)
                        .await;
                }
                Ok(self.next_command_ticket("search"))
            }
            (LibraryKind::Sonarr, _, _) => Err(CoreError::invalid(
                "Embedded series manager only supports series, season, or episode searches.",
            )),
        }
    }

    async fn find_movie_for_search(&self, media: &MediaRef) -> Result<CatalogMovie, CoreError> {
        if let Some(tmdb) = media.ids.tmdb.filter(|&n| n > 0) {
            return self
                .store
                .get_movie_by_tmdb(tmdb)
                .await?
                .ok_or_else(|| CoreError::not_found(format!("Movie TMDB {tmdb} not in library.")));
        }
        let folded = fold_title(&media.title);
        if !folded.is_empty() {
            let movies = self.store.list_movies().await?;
            if let Some(found) = movies
                .iter()
                .find(|m| {
                    m.title_folded == folded && (media.year.is_none() || m.year == media.year)
                })
                .or_else(|| movies.iter().find(|m| m.title_folded == folded))
            {
                return Ok(found.clone());
            }
            return Err(CoreError::not_found("Movie not found in library."));
        }
        Err(CoreError::invalid("Movie search requires a TMDB id."))
    }

    async fn find_series_for_search(&self, media: &MediaRef) -> Result<CatalogSeries, CoreError> {
        let tvdb = media.ids.tvdb.filter(|&n| n > 0);
        let tmdb = media.ids.tmdb.filter(|&n| n > 0);
        if tvdb.is_some() || tmdb.is_some() {
            return self
                .store
                .get_series_by_external(tvdb, tmdb)
                .await?
                .ok_or_else(|| CoreError::not_found("Series not found in library."));
        }
        let folded = fold_title(&media.title);
        if !folded.is_empty() {
            let all = self.store.list_series().await?;
            if let Some(found) = all
                .iter()
                .find(|s| {
                    s.title_folded == folded && (media.year.is_none() || s.year == media.year)
                })
                .or_else(|| all.iter().find(|s| s.title_folded == folded))
            {
                return Ok(found.clone());
            }
            return Err(CoreError::not_found("Series not found in library."));
        }
        Err(CoreError::invalid(
            "Series search requires a TVDB or TMDB id.",
        ))
    }

    async fn mark_series_target_due(
        &self,
        series: &CatalogSeries,
        target: &SearchTarget,
        now_ms: i64,
    ) -> Result<(), CoreError> {
        if let SearchTarget::Episode { season, episode } = target {
            let eps = self.store.list_episodes(series.id).await?;
            if !eps
                .iter()
                .any(|e| e.season_number == *season && e.episode_number == *episode)
            {
                return Err(CoreError::not_found(format!(
                    "Episode S{season:02}E{episode:02} not found in series."
                )));
            }
        }
        let jobs = self
            .store
            .list_wanted_jobs(Some(LibraryKind::Sonarr))
            .await?;
        for mut job in jobs {
            if job.series_id != Some(series.id) {
                continue;
            }
            let matches = match target {
                SearchTarget::Series => true,
                SearchTarget::Season { season } => job.season_number == Some(*season),
                SearchTarget::Episode { season, episode } => {
                    job.season_number == Some(*season) && job.episode_number == Some(*episode)
                }
                SearchTarget::Movie => false,
            };
            if matches {
                job.state = WantedState::Wanted;
                job.next_search_at = now_ms;
                self.store.upsert_wanted_job(&job, now_ms).await?;
            }
        }
        Ok(())
    }

    pub(super) async fn refresh_impl(&self, library_id: i64) -> Result<CommandTicket, CoreError> {
        let now_ms = self.now_ms();
        match self.kind {
            LibraryKind::Radarr => self.refresh_movie_meta(library_id, now_ms).await?,
            LibraryKind::Sonarr => self.refresh_series_meta(library_id, now_ms).await?,
        }
        Ok(self.next_command_ticket("refresh"))
    }

    async fn refresh_movie_meta(&self, library_id: i64, now_ms: i64) -> Result<(), CoreError> {
        let initial = self
            .store
            .get_movie(library_id)
            .await?
            .ok_or_else(|| CoreError::not_found(format!("Movie {library_id} not found.")))?;
        self.rescan_movie_disk(&initial, now_ms).await?;

        let mut movie = self
            .store
            .get_movie(library_id)
            .await?
            .ok_or_else(|| CoreError::not_found(format!("Movie {library_id} not found.")))?;
        let media = movie_media_ref(&movie);
        let (ids, details) = if media.ids.tmdb.is_some() || media.ids.imdb.is_some() {
            self.fetch_metadata(&media).await?
        } else {
            (media.ids.clone(), None)
        };
        if ids.imdb.is_some() {
            movie.imdb_id = ids.imdb;
        }
        if let Some(d) = details.as_ref() {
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
            movie.overview = d.overview.clone().or(movie.overview);
            movie.poster = d.poster.clone().or(movie.poster);
            movie.backdrop = d.backdrop.clone().or(movie.backdrop);
            movie.rating = d.vote_average.or(movie.rating);
            let genres = extract_genre_names(Some(d));
            if !genres.is_empty() {
                movie.genres = genres;
            }
            if let Some(ms) = d.release_date.as_deref().and_then(parse_iso_date_ms) {
                movie.release_date_ms = Some(ms);
            }
            let (dig, phys) = extract_movie_window_dates(Some(d));
            movie.digital_date_ms = dig.or(movie.digital_date_ms);
            movie.physical_date_ms = phys.or(movie.physical_date_ms);
            if let Some(col_id) = self
                .upsert_movie_collection(
                    Some(d),
                    movie.root_folder_id,
                    movie.quality_profile_id,
                    now_ms,
                )
                .await?
            {
                movie.collection_id = Some(col_id);
            }
        }
        movie.refreshed_at = Some(now_ms);
        let saved = self.store.save_movie(&movie, now_ms).await?;
        if saved.collection_id.is_some() {
            self.collection_updated();
        }
        self.sync_movie_wanted(&saved, false, now_ms).await
    }

    async fn rescan_movie_disk(&self, movie: &CatalogMovie, now_ms: i64) -> Result<(), CoreError> {
        let mut occupied = collect_occupied_file_paths(self.store.as_ref()).await?;
        let _ = reconcile_movie_files(
            self.store.as_ref(),
            self.subtitle_store.as_deref(),
            self.files.as_ref(),
            movie,
            &mut occupied,
        )
        .await?;

        let tracked = self.store.list_files_for_movie(movie.id).await?;
        let mut live_paths = HashSet::new();
        for f in tracked {
            if self.files.exists(Path::new(&f.absolute_path)).await? {
                live_paths.insert(f.absolute_path);
            } else {
                self.store.delete_file(f.id, now_ms).await?;
            }
        }
        if !live_paths.is_empty() || movie.folder_path.trim().is_empty() {
            return Ok(());
        }
        let folder = Path::new(&movie.folder_path);
        if !self.files.exists(folder).await? {
            return Ok(());
        }
        let mut candidates: Vec<(String, i64)> = self
            .files
            .list_files(folder)
            .await?
            .into_iter()
            .filter_map(|(p, sz)| {
                let s = p.to_string_lossy().into_owned();
                (matches!(classify(&s), FileKind::Video { .. }) && !live_paths.contains(&s))
                    .then_some((s, i64::try_from(sz).unwrap_or(i64::MAX)))
            })
            .collect();
        candidates.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        if let Some((video_path, size_bytes)) = candidates.first() {
            let Some(fresh_movie) = self.store.get_movie(movie.id).await? else {
                return Ok(());
            };
            let profile = self
                .resolve_quality_profile(Some(fresh_movie.quality_profile_id))
                .await?;
            let ctx = self.importer_ctx();
            import_single_movie_file(
                &ctx,
                &fresh_movie,
                &profile,
                video_path,
                *size_bytes,
                None,
                None,
                now_ms,
            )
            .await?;
            self.sync_importer_tickets(&ctx);
        }
        Ok(())
    }

    async fn refresh_series_meta(&self, library_id: i64, now_ms: i64) -> Result<(), CoreError> {
        let mut series = self
            .store
            .get_series(library_id)
            .await?
            .ok_or_else(|| CoreError::not_found(format!("Series {library_id} not found.")))?;
        self.prune_missing_series_files(&series, now_ms).await?;

        let media = series_media_ref(&series);
        let has_real_id =
            media.ids.tvdb.is_some() || media.ids.tmdb.is_some() || media.ids.imdb.is_some();
        let (ids, details) = if has_real_id {
            self.fetch_metadata(&media).await?
        } else {
            (media.ids.clone(), None)
        };
        series.tmdb_id = series.tmdb_id.or(ids.tmdb);
        series.imdb_id = series.imdb_id.or(ids.imdb.clone());

        if let Some(d) = details.as_ref() {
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
            series.overview = d.overview.clone().or(series.overview);
            series.poster = d.poster.clone().or(series.poster);
            series.backdrop = d.backdrop.clone().or(series.backdrop);
            series.rating = d.vote_average.or(series.rating);
            let genres = extract_genre_names(Some(d));
            if !genres.is_empty() {
                series.genres = genres;
            }
            let (seasons, episodes) = self
                .build_seasons_and_episodes(&media, &ids, Some(d), series.monitored)
                .await;
            let synced = self
                .store
                .sync_series_episodes(series.id, &seasons, &episodes, now_ms)
                .await?;
            series.next_air_date_ms = synced
                .iter()
                .filter_map(|e| e.air_date_ms)
                .filter(|&ms| ms >= now_ms)
                .min();
        }
        series.refreshed_at = Some(now_ms);
        let _ = self.store.save_series(&series, now_ms).await?;
        self.adopt_untracked_series_files(series.id, now_ms).await?;
        if let Some(saved) = self.store.get_series(series.id).await? {
            self.sync_all_series_wanted(&saved, false, now_ms).await?;
        }
        Ok(())
    }

    async fn prune_missing_series_files(
        &self,
        series: &CatalogSeries,
        now_ms: i64,
    ) -> Result<(), CoreError> {
        let mut occupied = collect_occupied_file_paths(self.store.as_ref()).await?;
        let _ = reconcile_series_files(
            self.store.as_ref(),
            self.subtitle_store.as_deref(),
            self.files.as_ref(),
            series,
            &mut occupied,
        )
        .await?;

        let tracked = self.store.list_files_for_series(series.id).await?;
        for f in tracked {
            if !self.files.exists(Path::new(&f.absolute_path)).await? {
                self.store.delete_file(f.id, now_ms).await?;
            }
        }
        Ok(())
    }

    async fn adopt_untracked_series_files(
        &self,
        series_id: i64,
        now_ms: i64,
    ) -> Result<(), CoreError> {
        let Some(series) = self.store.get_series(series_id).await? else {
            return Ok(());
        };
        if series.folder_path.trim().is_empty() {
            return Ok(());
        }
        let folder = Path::new(&series.folder_path);
        if !self.files.exists(folder).await? {
            return Ok(());
        }
        let live_paths: HashSet<String> = self
            .store
            .list_files_for_series(series_id)
            .await?
            .into_iter()
            .map(|f| f.absolute_path)
            .collect();
        let mut candidates: Vec<(String, i64)> = self
            .files
            .list_files(folder)
            .await?
            .into_iter()
            .filter_map(|(p, sz)| {
                let s = p.to_string_lossy().into_owned();
                (matches!(classify(&s), FileKind::Video { .. }) && !live_paths.contains(&s))
                    .then_some((s, i64::try_from(sz).unwrap_or(i64::MAX)))
            })
            .collect();
        if candidates.is_empty() {
            return Ok(());
        }
        candidates.sort_by(|a, b| a.0.cmp(&b.0));
        let profile = self
            .resolve_quality_profile(Some(series.quality_profile_id))
            .await?;
        let ctx = self.importer_ctx();
        for (video_path, size_bytes) in &candidates {
            let Some((season, ep_nums)) = parse_episode_numbers(video_path, None) else {
                continue;
            };
            let pairs: Vec<(u32, u32)> = ep_nums.into_iter().map(|en| (season, en)).collect();
            import_single_episode_file(
                &ctx,
                &series,
                &profile,
                &pairs,
                video_path,
                *size_bytes,
                None,
                None,
                now_ms,
            )
            .await?;
        }
        self.sync_importer_tickets(&ctx);
        Ok(())
    }

    pub(super) async fn rename_impl(
        &self,
        scope: &RenameScope,
    ) -> Result<CommandTicket, CoreError> {
        match (self.kind, scope) {
            (LibraryKind::Radarr, RenameScope::Movie { library_id }) => {
                self.rename_movie_files(*library_id).await?;
            }
            (LibraryKind::Sonarr, RenameScope::Series { library_id }) => {
                self.rename_series_files(*library_id).await?;
            }
            _ => {
                return Err(CoreError::invalid(
                    "Rename scope does not match library manager kind.",
                ));
            }
        }
        Ok(self.next_command_ticket("rename"))
    }

    async fn rename_movie_files(&self, movie_id: i64) -> Result<(), CoreError> {
        let movie = self
            .store
            .get_movie(movie_id)
            .await?
            .ok_or_else(|| CoreError::not_found(format!("Movie {movie_id} not found.")))?;
        let files = self.store.list_files_for_movie(movie_id).await?;
        let mut occupied: HashSet<String> = files.iter().map(|f| f.absolute_path.clone()).collect();
        for f in files {
            let ext = file_extension_or_mkv(&f.absolute_path);
            let rel = canonical_movie_filename(&movie.title, movie.year, &ext);
            let dest = format!("{}/{rel}", movie.folder_path.trim_end_matches('/'));
            if f.absolute_path != dest && occupied.contains(&dest) {
                continue;
            }
            occupied.remove(&f.absolute_path);
            self.move_and_repoint_file(&f, &rel, &dest).await?;
            occupied.insert(dest);
        }
        Ok(())
    }

    async fn rename_series_files(&self, series_id: i64) -> Result<(), CoreError> {
        let series = self
            .store
            .get_series(series_id)
            .await?
            .ok_or_else(|| CoreError::not_found(format!("Series {series_id} not found.")))?;
        let eps = self.store.list_episodes(series_id).await?;
        let mut by_file: HashMap<i64, Vec<&CatalogEpisode>> = HashMap::new();
        for ep in &eps {
            if let Some(fid) = ep.file_id {
                by_file.entry(fid).or_default().push(ep);
            }
        }
        let files = self.store.list_files_for_series(series_id).await?;
        let mut occupied: HashSet<String> = files.iter().map(|f| f.absolute_path.clone()).collect();
        for f in files {
            let Some(covered) = by_file.get(&f.id) else {
                continue;
            };
            let ext = file_extension_or_mkv(&f.absolute_path);
            let rel = canonical_episode_relpath(&series, covered, &ext);
            let dest = format!("{}/{rel}", series.folder_path.trim_end_matches('/'));
            if f.absolute_path != dest && occupied.contains(&dest) {
                continue;
            }
            occupied.remove(&f.absolute_path);
            self.move_and_repoint_file(&f, &rel, &dest).await?;
            occupied.insert(dest);
        }
        Ok(())
    }

    async fn move_and_repoint_file(
        &self,
        file: &CatalogFile,
        new_rel: &str,
        new_abs: &str,
    ) -> Result<(), CoreError> {
        if file.absolute_path == new_abs {
            return Ok(());
        }
        let src = Path::new(&file.absolute_path);
        let dst = Path::new(new_abs);
        if let Some(parent) = dst.parent() {
            self.files.create_dir_all(parent).await?;
        }
        if self.files.exists(src).await? {
            if self.files.exists(dst).await? {
                return Err(CoreError::invalid(format!(
                    "Cannot rename '{}' to '{}': destination file already exists on disk.",
                    file.relative_path, new_rel
                )));
            }
            self.files.place(src, dst, LinkKind::Move).await?;
        }
        self.store
            .update_file_path(file.id, new_rel, new_abs)
            .await?;
        Ok(())
    }

    pub(super) async fn import_files_impl(
        &self,
        library_id: i64,
        options: &ImportOptions,
    ) -> Result<Vec<ImportedFile>, CoreError> {
        let candidates = self.discover_manual_import_files(options).await?;
        if candidates.is_empty() {
            return Ok(Vec::new());
        }
        let now_ms = self.now_ms();
        let ctx = self.importer_ctx();
        let out = match self.kind {
            LibraryKind::Radarr => {
                self.manual_import_movies(&ctx, library_id, &candidates, options.upgrade, now_ms)
                    .await?
            }
            LibraryKind::Sonarr => {
                self.manual_import_series(&ctx, library_id, &candidates, options.upgrade, now_ms)
                    .await?
            }
        };
        self.sync_importer_tickets(&ctx);
        Ok(out)
    }

    async fn discover_manual_import_files(
        &self,
        options: &ImportOptions,
    ) -> Result<Vec<(String, i64)>, CoreError> {
        let mut raw_paths: Vec<(String, i64)> = Vec::new();
        if let Some(folder) = &options.folder {
            let listed = self.files.list_files(Path::new(folder)).await?;
            for (p, sz) in listed {
                let s = p.to_string_lossy().into_owned();
                if matches!(classify(&s), FileKind::Video { .. })
                    && (options.files.is_empty()
                        || options
                            .files
                            .iter()
                            .any(|wanted| s == *wanted || s.ends_with(wanted)))
                {
                    raw_paths.push((s, i64::try_from(sz).unwrap_or(i64::MAX)));
                }
            }
        } else if !options.files.is_empty() {
            let sizes = collect_placed_sizes(self.files.as_ref(), &options.files).await?;
            for path in &options.files {
                if matches!(classify(path), FileKind::Video { .. }) {
                    raw_paths.push((path.clone(), sizes.get(path).copied().unwrap_or(0)));
                }
            }
        }
        raw_paths.sort_by(|a, b| a.0.cmp(&b.0));
        Ok(raw_paths)
    }

    async fn manual_import_movies(
        &self,
        ctx: &super::super::importer::ImporterContext,
        library_id: i64,
        candidates: &[(String, i64)],
        allow_upgrade: bool,
        now_ms: i64,
    ) -> Result<Vec<ImportedFile>, CoreError> {
        let all_movies =
            if library_id > 0 {
                vec![self.store.get_movie(library_id).await?.ok_or_else(|| {
                    CoreError::not_found(format!("Movie {library_id} not found."))
                })?]
            } else {
                self.store.list_movies().await?
            };

        let mut imported = Vec::new();
        for (src_path, size_bytes) in candidates {
            let base = basename_of(src_path);
            let parsed = smart_parse(base);
            let Some(movie) = match_movie_candidate(&all_movies, library_id, &parsed.title) else {
                continue;
            };
            if movie.has_file && !allow_upgrade {
                continue;
            }
            let ext = file_extension_or_mkv(src_path);
            let rel = canonical_movie_filename(&movie.title, movie.year, &ext);
            let dest = format!("{}/{rel}", movie.folder_path.trim_end_matches('/'));
            self.place_manual_file(src_path, &dest).await?;
            let profile = self
                .resolve_quality_profile(Some(movie.quality_profile_id))
                .await?;
            let swap = import_single_movie_file(
                ctx,
                movie,
                &profile,
                &dest,
                *size_bytes,
                Some(base),
                None,
                now_ms,
            )
            .await?;
            imported.push(ImportedFile {
                path: dest,
                quality: Some(swap.stored.quality_name),
            });
        }
        Ok(imported)
    }

    async fn manual_import_series(
        &self,
        ctx: &super::super::importer::ImporterContext,
        library_id: i64,
        candidates: &[(String, i64)],
        allow_upgrade: bool,
        now_ms: i64,
    ) -> Result<Vec<ImportedFile>, CoreError> {
        let all_series =
            if library_id > 0 {
                vec![self.store.get_series(library_id).await?.ok_or_else(|| {
                    CoreError::not_found(format!("Series {library_id} not found."))
                })?]
            } else {
                self.store.list_series().await?
            };

        let mut imported = Vec::new();
        for (src_path, size_bytes) in candidates {
            let base = basename_of(src_path);
            let parsed = smart_parse(base);
            let Some(series) = match_series_candidate(&all_series, library_id, &parsed.title)
            else {
                continue;
            };
            let Some((season, ep_nums)) = parse_episode_numbers(src_path, None) else {
                continue;
            };
            let existing_eps = self.store.list_episodes(series.id).await?;
            let already_owned = ep_nums.iter().any(|&en| {
                existing_eps
                    .iter()
                    .any(|e| e.season_number == season && e.episode_number == en && e.has_file)
            });
            if already_owned && !allow_upgrade {
                continue;
            }
            let pairs: Vec<(u32, u32)> = ep_nums.iter().map(|&en| (season, en)).collect();
            let ext = file_extension_or_mkv(src_path);
            let rel = canonical_episode_relpath_from_nums(series, season, &ep_nums, &ext);
            let dest = format!("{}/{rel}", series.folder_path.trim_end_matches('/'));
            self.place_manual_file(src_path, &dest).await?;
            let profile = self
                .resolve_quality_profile(Some(series.quality_profile_id))
                .await?;
            let swap = import_single_episode_file(
                ctx,
                series,
                &profile,
                &pairs,
                &dest,
                *size_bytes,
                Some(base),
                None,
                now_ms,
            )
            .await?;
            imported.push(ImportedFile {
                path: dest,
                quality: Some(swap.stored.quality_name),
            });
        }
        Ok(imported)
    }

    async fn place_manual_file(&self, src_path: &str, dest_path: &str) -> Result<(), CoreError> {
        if src_path == dest_path {
            return Ok(());
        }
        let (src, dst) = (Path::new(src_path), Path::new(dest_path));
        if let Some(parent) = dst.parent() {
            self.files.create_dir_all(parent).await?;
        }
        if self.files.exists(dst).await? {
            self.files.remove_file(dst).await?;
        }
        let kind = if self.files.same_filesystem(src, dst).await? {
            LinkKind::Hardlink
        } else {
            LinkKind::Copy
        };
        self.files.place(src, dst, kind).await
    }

    pub(super) async fn remove_file_impl(
        &self,
        library_id: i64,
        file_id: i64,
    ) -> Result<(), CoreError> {
        let file = self
            .store
            .get_file(file_id)
            .await?
            .ok_or_else(|| CoreError::not_found(format!("File {file_id} not found.")))?;

        let expected_kind = match self.kind {
            LibraryKind::Radarr => CatalogMediaKind::Movie,
            LibraryKind::Sonarr => CatalogMediaKind::Episode,
        };
        if file.kind != expected_kind {
            return Err(CoreError::not_found(format!(
                "File {file_id} does not belong to {:?}.",
                self.kind
            )));
        }
        if library_id > 0 && file.movie_id != Some(library_id) && file.series_id != Some(library_id)
        {
            return Err(CoreError::not_found(format!(
                "File {file_id} does not belong to title {library_id}."
            )));
        }

        let now_ms = self.now_ms();
        self.files
            .remove_file(Path::new(&file.absolute_path))
            .await?;
        self.store.delete_file(file_id, now_ms).await?;

        if let Some(mid) = file.movie_id {
            if let Some(movie) = self.store.get_movie(mid).await? {
                self.sync_movie_wanted(&movie, false, now_ms).await?;
            }
        }
        if let Some(sid) = file.series_id {
            if let Some(series) = self.store.get_series(sid).await? {
                self.sync_all_series_wanted(&series, false, now_ms).await?;
            }
        }
        self.store
            .append_history(
                &CatalogHistoryEntry {
                    id: 0,
                    kind: self.kind,
                    movie_id: file.movie_id,
                    series_id: file.series_id,
                    season_number: None,
                    episode_number: None,
                    event_type: HistoryEventType::Deleted,
                    release_title: basename_of(&file.absolute_path).to_owned(),
                    quality_name: Some(file.quality_name),
                    score: Some(file.quality_score + file.custom_format_score),
                    source_id: None,
                    dedupe_key: None,
                    info_hash: None,
                    acquisition_id: file.acquisition_id,
                    file_path: Some(file.absolute_path),
                    message: Some("File removed by user.".to_owned()),
                    created_at: now_ms,
                },
                now_ms,
            )
            .await?;
        Ok(())
    }
}

/// Canonical relative filename that `rename` assigns to a movie's video file.
pub fn expected_movie_relative_path(movie: &CatalogMovie, current_path: &str) -> String {
    let ext = file_extension_or_mkv(current_path);
    canonical_movie_filename(&movie.title, movie.year, &ext)
}

/// Canonical relative path that `rename` assigns to an episode's video file.
pub fn expected_episode_relative_path(
    series: &CatalogSeries,
    covered: &[&CatalogEpisode],
    current_path: &str,
) -> String {
    let ext = file_extension_or_mkv(current_path);
    canonical_episode_relpath(series, covered, &ext)
}

fn file_extension_or_mkv(path: &str) -> String {
    let base = basename_of(path);
    let raw_ext = base.rsplit_once('.').map_or("", |(_, ext)| ext);
    normalize_video_extension(raw_ext)
}

fn canonical_movie_filename(title: &str, year: Option<u16>, ext: &str) -> String {
    let clean = sanitize_name(title);
    match year {
        Some(y) => format!("{clean} ({y}).{ext}"),
        None => format!("{clean}.{ext}"),
    }
}

fn canonical_episode_relpath(
    series: &CatalogSeries,
    covered: &[&CatalogEpisode],
    ext: &str,
) -> String {
    let season = covered.first().map_or(1, |e| e.season_number);
    let mut nums: Vec<u32> = covered.iter().map(|e| e.episode_number).collect();
    nums.sort_unstable();
    nums.dedup();
    canonical_episode_relpath_from_nums(series, season, &nums, ext)
}

fn canonical_episode_relpath_from_nums(
    series: &CatalogSeries,
    season: u32,
    ep_nums: &[u32],
    ext: &str,
) -> String {
    let clean = sanitize_name(&series.title);
    let prefix = match series.year {
        Some(y) => format!("{clean} ({y})"),
        None => clean,
    };
    let ep_tag = match (ep_nums.first(), ep_nums.last()) {
        (Some(&a), Some(&b)) if a != b && ep_nums.len() > 1 => {
            format!("S{season:02}E{a:02}-E{b:02}")
        }
        (Some(&a), _) => format!("S{season:02}E{a:02}"),
        _ => format!("S{season:02}E01"),
    };
    let leaf = format!("{prefix} - {ep_tag}.{ext}");
    if series.season_folder {
        format!("Season {season}/{leaf}")
    } else {
        leaf
    }
}

fn match_movie_candidate<'a>(
    movies: &'a [CatalogMovie],
    library_id: i64,
    parsed_title: &str,
) -> Option<&'a CatalogMovie> {
    if library_id > 0 {
        return movies.first();
    }
    let folded = fold_title(parsed_title);
    if folded.is_empty() {
        return None;
    }
    movies
        .iter()
        .find(|m| m.title_folded == folded || m.aliases.iter().any(|a| fold_title(a) == folded))
}

fn match_series_candidate<'a>(
    series_list: &'a [CatalogSeries],
    library_id: i64,
    parsed_title: &str,
) -> Option<&'a CatalogSeries> {
    if library_id > 0 {
        return series_list.first();
    }
    let folded = fold_title(parsed_title);
    if folded.is_empty() {
        return None;
    }
    series_list
        .iter()
        .find(|s| s.title_folded == folded || s.aliases.iter().any(|a| fold_title(a) == folded))
}
