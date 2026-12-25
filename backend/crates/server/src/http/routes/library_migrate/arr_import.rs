//! 1-Click external Sonarr/Radarr snapshot importer into [`SqliteEmbeddedLibraryRepo`].

use std::{
    collections::{BTreeMap, HashMap, HashSet},
    path::Path,
};

use flasharr_core::{
    app::embedded_arr::{
        importer::build_catalog_file_record, is_cutoff_met, quality_rung_score, CatalogFile,
        CatalogMediaKind as CoreFileKind, CatalogQualityProfile, EmbeddedCatalogStore,
    },
    domain::{media_probe::ProbeError, CoreError, Timestamp},
    ports::{LibraryKind, Secret},
};
use flasharr_providers::arr_migrate::{
    ArrMigrationClient, ArrMigrationSnapshot, ArrSourceKind, MigratedEpisodeFile,
    MigratedMediaFile, MigratedMovie, MigratedQualityProfile, MigratedSeries,
};
use flasharr_store::{
    embedded_library::{
        CatalogMediaKind as StoreMediaKind, MoviePatch, MovieRecord, NewEpisode, NewMovie,
        NewSeason, NewSeries, ProfileKind, RootFolderRecord, SaveQualityProfile, SeriesPatch,
        SeriesRecord, UpsertCollection, UpsertWantedJob, WantedReason, WantedState,
        WantedTargetKind,
    },
    SqliteEmbeddedLibraryRepo,
};

use crate::http::dto::library_migrate::{ArrMigrateExecuteResponse, ArrMigrateKind};

use super::helpers::{
    ensure_non_empty_tag, ensure_root_folder, load_default_catalog_profile, load_root_folder_map,
    now_epoch_ms, parse_iso_date_ms, parse_radarr_movie_status, parse_sonarr_series_status,
    parse_sonarr_series_type, probe_local_file_if_present, resolve_title_paths,
    synthetic_external_id,
};

struct ProfileLookup {
    by_remote_id: HashMap<i64, i64>,
    by_local_id: HashMap<i64, CatalogQualityProfile>,
    fallback: CatalogQualityProfile,
}

impl ProfileLookup {
    fn resolve(&self, remote_id: i64) -> &CatalogQualityProfile {
        self.by_remote_id
            .get(&remote_id)
            .and_then(|local_id| self.by_local_id.get(local_id))
            .unwrap_or(&self.fallback)
    }
}

pub(super) fn build_migration_client(
    kind: ArrMigrateKind,
    url: &str,
    api_key: &str,
) -> Result<ArrMigrationClient, CoreError> {
    let source_kind: ArrSourceKind = kind.into();
    let trimmed_key = api_key.trim();
    if trimmed_key.is_empty() {
        return Err(CoreError::invalid(format!(
            "{}: API key must not be empty",
            source_kind.display_name()
        )));
    }
    ArrMigrationClient::new(source_kind, url, Secret::new(trimmed_key))
}

pub(super) async fn import_arr_snapshot(
    repo: &SqliteEmbeddedLibraryRepo,
    snapshot: &ArrMigrationSnapshot,
    monitored_only: bool,
) -> Result<ArrMigrateExecuteResponse, CoreError> {
    let now_ms = now_epoch_ms();
    let media_kind = match snapshot.source_kind {
        ArrSourceKind::Radarr => StoreMediaKind::Movie,
        ArrSourceKind::Sonarr => StoreMediaKind::Series,
    };
    let mut resp = ArrMigrateExecuteResponse::default();
    let mut roots = load_root_folder_map(repo).await?;
    for rf in &snapshot.root_folders {
        if !rf.path.trim().is_empty() {
            ensure_root_folder(
                repo,
                media_kind,
                &rf.path,
                &mut roots,
                Some(&mut resp.root_folders_imported),
            )
            .await?;
        }
    }
    let profiles = import_quality_profiles(
        repo,
        snapshot.source_kind.library_kind(),
        &snapshot.quality_profiles,
        &mut resp.profiles_imported,
    )
    .await?;
    for tag in &snapshot.tags {
        ensure_non_empty_tag(repo, &tag.label, now_ms).await?;
    }
    match snapshot.source_kind {
        ArrSourceKind::Radarr => {
            for movie in &snapshot.movies {
                if !monitored_only || movie.monitored {
                    import_one_movie(repo, movie, &mut roots, &profiles, now_ms, &mut resp).await?;
                }
            }
        }
        ArrSourceKind::Sonarr => {
            for series in &snapshot.series {
                if !monitored_only || series.monitored {
                    import_one_series(repo, series, &mut roots, &profiles, now_ms, &mut resp)
                        .await?;
                }
            }
        }
    }
    Ok(resp)
}

async fn import_quality_profiles(
    repo: &SqliteEmbeddedLibraryRepo,
    lib_kind: LibraryKind,
    migrated: &[MigratedQualityProfile],
    imported_count: &mut usize,
) -> Result<ProfileLookup, CoreError> {
    let existing = repo.list_quality_profiles(None).await?;
    let mut by_name: HashMap<String, i64> = existing
        .iter()
        .map(|p| (p.name.to_ascii_lowercase(), p.id))
        .collect();
    let mut by_remote_id = HashMap::new();
    for qp in migrated {
        let name = qp.name.trim();
        if name.is_empty() {
            continue;
        }
        if let Some(&local_id) = by_name.get(&name.to_ascii_lowercase()) {
            by_remote_id.insert(qp.id, local_id);
            continue;
        }
        let saved_id = insert_migrated_profile(repo, name, qp).await?;
        by_name.insert(name.to_ascii_lowercase(), saved_id);
        by_remote_id.insert(qp.id, saved_id);
        *imported_count += 1;
    }
    let catalog_profiles = EmbeddedCatalogStore::list_quality_profiles(repo, lib_kind).await?;
    let fallback = load_default_catalog_profile(&catalog_profiles);
    let by_local_id = catalog_profiles.into_iter().map(|p| (p.id, p)).collect();
    Ok(ProfileLookup {
        by_remote_id,
        by_local_id,
        fallback,
    })
}

async fn insert_migrated_profile(
    repo: &SqliteEmbeddedLibraryRepo,
    name: &str,
    qp: &MigratedQualityProfile,
) -> Result<i64, CoreError> {
    let items = if qp.allowed_qualities.is_empty() {
        vec!["WEB-DL-1080p".to_owned()]
    } else {
        qp.allowed_qualities.clone()
    };
    let cutoff = qp
        .cutoff_name
        .clone()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| items.last().cloned())
        .unwrap_or_else(|| "WEB-DL-1080p".to_owned());
    let rules_json = serde_json::json!({
        "allowed_qualities": items,
        "cutoff_quality": cutoff,
        "upgrade_allowed": qp.upgrade_allowed,
        "min_custom_score": qp.min_format_score,
        "cutoff_custom_score": (qp.cutoff_format_score > 0).then_some(qp.cutoff_format_score),
    })
    .to_string();
    let saved = repo
        .save_quality_profile(&SaveQualityProfile {
            id: None,
            kind: ProfileKind::Any,
            name: name.to_owned(),
            cutoff_quality: cutoff,
            upgrade_allowed: qp.upgrade_allowed,
            items,
            rules_json,
            is_default: false,
        })
        .await?;
    Ok(saved.id)
}

async fn import_one_movie(
    repo: &SqliteEmbeddedLibraryRepo,
    m: &MigratedMovie,
    roots: &mut HashMap<String, RootFolderRecord>,
    profiles: &ProfileLookup,
    now_ms: i64,
    resp: &mut ArrMigrateExecuteResponse,
) -> Result<(), CoreError> {
    for tag in &m.tags {
        ensure_non_empty_tag(repo, tag, now_ms).await?;
    }
    let (root_id, folder_path) = resolve_title_paths(
        repo,
        StoreMediaKind::Movie,
        m.root_folder_path.as_deref(),
        m.path.as_deref(),
        &m.title,
        (m.year > 0).then_some(m.year),
        roots,
        &mut resp.root_folders_imported,
    )
    .await?;
    let profile = profiles.resolve(m.quality_profile_id);
    let collection_id = upsert_migrated_collection(repo, m, root_id, profile.id).await?;
    let (movie, created) = upsert_migrated_movie_row(
        repo,
        m,
        root_id,
        &folder_path,
        profile.id,
        collection_id,
        now_ms,
    )
    .await?;
    if let Some(collection_id) = collection_id {
        EmbeddedCatalogStore::attach_collection_movies(
            repo,
            collection_id,
            &[movie.tmdb_id],
            now_ms,
        )
        .await?;
    }
    if created {
        resp.movies_imported += 1;
    }
    if let Some(mf) = m.movie_file.as_ref().filter(|f| !f.path.trim().is_empty()) {
        if link_migrated_movie_file(repo, &movie, profile, mf, now_ms).await? {
            resp.files_linked += 1;
        }
    } else if movie.monitored
        && !movie.has_file
        && queue_missing_movie_wanted(repo, &movie, now_ms).await?
    {
        resp.wanted_queued += 1;
    }
    Ok(())
}

async fn upsert_migrated_collection(
    repo: &SqliteEmbeddedLibraryRepo,
    m: &MigratedMovie,
    root_folder_id: i64,
    quality_profile_id: i64,
) -> Result<Option<i64>, CoreError> {
    let Some(col) = &m.collection else {
        return Ok(None);
    };
    let Some(tmdb_id) = col.tmdb_id.filter(|&id| id > 0) else {
        return Ok(None);
    };
    let title = col.title.trim();
    if title.is_empty() {
        return Ok(None);
    }
    if let Some(existing) = repo.collection_by_tmdb_id(tmdb_id).await? {
        return Ok(Some(existing.id));
    }
    let saved = repo
        .upsert_collection(&UpsertCollection {
            tmdb_id,
            title: title.to_owned(),
            monitored: false,
            root_folder_id: Some(root_folder_id),
            quality_profile_id: Some(quality_profile_id),
            overview: None,
            poster: None,
        })
        .await?;
    Ok(Some(saved.id))
}

async fn upsert_migrated_movie_row(
    repo: &SqliteEmbeddedLibraryRepo,
    m: &MigratedMovie,
    root_folder_id: i64,
    folder_path: &str,
    quality_profile_id: i64,
    collection_id: Option<i64>,
    now_ms: i64,
) -> Result<(MovieRecord, bool), CoreError> {
    let year = (m.year > 0).then_some(m.year);
    let tmdb_id = if m.tmdb_id > 0 {
        m.tmdb_id
    } else {
        synthetic_external_id("movie", &m.title, year, m.imdb_id.as_deref())
    };
    if let Some(existing) = repo.movie_by_tmdb_id(tmdb_id).await? {
        let updated = update_existing_migrated_movie(
            repo,
            existing.id,
            m,
            root_folder_id,
            folder_path,
            quality_profile_id,
            now_ms,
        )
        .await?;
        return Ok((updated, false));
    }
    let inserted = repo
        .insert_movie(&NewMovie {
            tmdb_id,
            imdb_id: m.imdb_id.clone(),
            title: m.title.clone(),
            original_title: m.original_title.clone(),
            aliases: Vec::new(),
            year,
            runtime_minutes: m.runtime_minutes,
            status: parse_radarr_movie_status(m.status.as_deref()),
            minimum_availability: parse_radarr_movie_status(m.minimum_availability.as_deref()),
            release_date: m.in_cinemas.as_deref().and_then(parse_iso_date_ms),
            digital_date: m.digital_release.as_deref().and_then(parse_iso_date_ms),
            physical_date: m.physical_release.as_deref().and_then(parse_iso_date_ms),
            overview: m.overview.clone(),
            poster: m.poster_url.clone(),
            backdrop: None,
            genres: m.genres.clone(),
            rating: m.rating,
            collection_id,
            root_folder_id,
            folder_path: folder_path.to_owned(),
            quality_profile_id,
            delay_profile_id: None,
            tags: m.tags.clone(),
            monitored: m.monitored,
        })
        .await?;
    Ok((inserted, true))
}

async fn update_existing_migrated_movie(
    repo: &SqliteEmbeddedLibraryRepo,
    movie_id: i64,
    m: &MigratedMovie,
    root_folder_id: i64,
    folder_path: &str,
    quality_profile_id: i64,
    now_ms: i64,
) -> Result<MovieRecord, CoreError> {
    repo.update_movie(
        movie_id,
        &MoviePatch {
            monitored: Some(m.monitored),
            quality_profile_id: Some(quality_profile_id),
            root_folder_id: Some(root_folder_id),
            folder_path: Some(folder_path.to_owned()),
            tags: Some(m.tags.clone()),
            minimum_availability: Some(parse_radarr_movie_status(
                m.minimum_availability.as_deref(),
            )),
            status: Some(parse_radarr_movie_status(m.status.as_deref())),
            release_date: Some(m.in_cinemas.as_deref().and_then(parse_iso_date_ms)),
            digital_date: Some(m.digital_release.as_deref().and_then(parse_iso_date_ms)),
            physical_date: Some(m.physical_release.as_deref().and_then(parse_iso_date_ms)),
            overview: Some(m.overview.clone()),
            poster: Some(m.poster_url.clone()),
            rating: Some(m.rating),
            refreshed_at: Some(Timestamp(now_ms)),
            ..MoviePatch::default()
        },
    )
    .await
}

async fn link_migrated_movie_file(
    repo: &SqliteEmbeddedLibraryRepo,
    movie: &MovieRecord,
    profile: &CatalogQualityProfile,
    mf: &MigratedMediaFile,
    now_ms: i64,
) -> Result<bool, CoreError> {
    let already_linked = repo
        .file_by_path(&mf.path)
        .await?
        .is_some_and(|f| f.movie_id == Some(movie.id));
    let mut record = build_migrated_catalog_file(CoreFileKind::Movie, &movie.folder_path, mf)?;
    let cutoff_met = is_cutoff_met(profile, record.quality_score, record.custom_format_score);
    record.movie_id = Some(movie.id);
    EmbeddedCatalogStore::register_movie_file(repo, movie.id, &record, cutoff_met, now_ms).await?;
    if cutoff_met || !movie.monitored {
        let key = WantedTargetKind::movie_key(movie.id);
        EmbeddedCatalogStore::remove_wanted_job_by_key(repo, &key).await?;
    }
    Ok(!already_linked)
}

async fn queue_missing_movie_wanted(
    repo: &SqliteEmbeddedLibraryRepo,
    movie: &MovieRecord,
    now_ms: i64,
) -> Result<bool, CoreError> {
    let target_key = WantedTargetKind::movie_key(movie.id);
    let already_queued = repo.wanted_job_by_key(&target_key).await?.is_some();
    let gate_ts = movie
        .digital_date
        .or(movie.release_date)
        .or(movie.physical_date)
        .unwrap_or(Timestamp(now_ms));
    let state = if gate_ts.millis() > now_ms {
        WantedState::WaitingAirDate
    } else {
        WantedState::Wanted
    };
    let next_search_at = Timestamp(gate_ts.millis().max(now_ms));
    repo.upsert_wanted_job(&UpsertWantedJob {
        target_key,
        kind: WantedTargetKind::Movie,
        movie_id: Some(movie.id),
        series_id: None,
        season_number: None,
        episode_number: None,
        reason: WantedReason::Missing,
        state,
        eligible_at: gate_ts,
        next_search_at,
    })
    .await?;
    Ok(!already_queued)
}

async fn import_one_series(
    repo: &SqliteEmbeddedLibraryRepo,
    s: &MigratedSeries,
    roots: &mut HashMap<String, RootFolderRecord>,
    profiles: &ProfileLookup,
    now_ms: i64,
    resp: &mut ArrMigrateExecuteResponse,
) -> Result<(), CoreError> {
    for tag in &s.tags {
        ensure_non_empty_tag(repo, tag, now_ms).await?;
    }
    let (root_id, folder_path) = resolve_title_paths(
        repo,
        StoreMediaKind::Series,
        s.root_folder_path.as_deref(),
        s.path.as_deref(),
        &s.title,
        (s.year > 0).then_some(s.year),
        roots,
        &mut resp.root_folders_imported,
    )
    .await?;
    let profile = profiles.resolve(s.quality_profile_id);
    let (series_rec, created, new_eps) =
        upsert_migrated_series_rows(repo, s, root_id, &folder_path, profile.id, now_ms).await?;
    if created {
        resp.series_imported += 1;
    }
    resp.episodes_imported += new_eps;
    resp.files_linked += link_migrated_series_files(repo, &series_rec, profile, s, now_ms).await?;
    resp.wanted_queued += queue_missing_series_wanted(repo, &series_rec, now_ms).await?;
    Ok(())
}

async fn upsert_migrated_series_rows(
    repo: &SqliteEmbeddedLibraryRepo,
    s: &MigratedSeries,
    root_folder_id: i64,
    folder_path: &str,
    quality_profile_id: i64,
    now_ms: i64,
) -> Result<(SeriesRecord, bool, usize), CoreError> {
    let year = (s.year > 0).then_some(s.year);
    let tvdb_id = if s.tvdb_id > 0 {
        s.tvdb_id
    } else {
        let hint = s.tmdb_id.map(|v| v.to_string());
        synthetic_external_id("series", &s.title, year, hint.as_deref())
    };
    let (seasons, episodes) = build_migrated_seasons_and_episodes(s);
    let next_air_date = episodes
        .iter()
        .filter_map(|ep| ep.air_date)
        .filter(|ts| ts.millis() >= now_ms)
        .min();
    if let Some(existing) = repo
        .series_by_tvdb_or_tmdb(Some(tvdb_id), s.tmdb_id)
        .await?
    {
        return update_existing_migrated_series(
            repo,
            existing.id,
            s,
            root_folder_id,
            folder_path,
            quality_profile_id,
            next_air_date,
            &seasons,
            &episodes,
            now_ms,
        )
        .await;
    }
    let inserted = repo
        .insert_series_with_episodes(
            &NewSeries {
                tvdb_id,
                tmdb_id: s.tmdb_id,
                imdb_id: s.imdb_id.clone(),
                title: s.title.clone(),
                original_title: None,
                aliases: Vec::new(),
                year,
                series_type: parse_sonarr_series_type(s.series_type.as_deref()),
                status: parse_sonarr_series_status(s.status.as_deref()),
                network: s.network.clone(),
                runtime_minutes: s.runtime_minutes,
                overview: s.overview.clone(),
                poster: s.poster_url.clone(),
                backdrop: None,
                genres: s.genres.clone(),
                rating: s.rating,
                root_folder_id,
                folder_path: folder_path.to_owned(),
                season_folder: s.season_folder,
                quality_profile_id,
                delay_profile_id: None,
                tags: s.tags.clone(),
                monitored: s.monitored,
                next_air_date,
            },
            &seasons,
            &episodes,
        )
        .await?;
    Ok((inserted, true, episodes.len()))
}

#[allow(clippy::too_many_arguments)]
async fn update_existing_migrated_series(
    repo: &SqliteEmbeddedLibraryRepo,
    series_id: i64,
    s: &MigratedSeries,
    root_folder_id: i64,
    folder_path: &str,
    quality_profile_id: i64,
    next_air_date: Option<Timestamp>,
    seasons: &[NewSeason],
    episodes: &[NewEpisode],
    now_ms: i64,
) -> Result<(SeriesRecord, bool, usize), CoreError> {
    let prior_eps: HashSet<(u32, u32)> = repo
        .episodes_for_series(series_id)
        .await?
        .into_iter()
        .map(|e| (e.season_number, e.episode_number))
        .collect();
    let new_eps = episodes
        .iter()
        .filter(|e| !prior_eps.contains(&(e.season_number, e.episode_number)))
        .count();
    let updated = repo
        .update_series(
            series_id,
            &SeriesPatch {
                monitored: Some(s.monitored),
                quality_profile_id: Some(quality_profile_id),
                root_folder_id: Some(root_folder_id),
                folder_path: Some(folder_path.to_owned()),
                season_folder: Some(s.season_folder),
                tags: Some(s.tags.clone()),
                status: Some(parse_sonarr_series_status(s.status.as_deref())),
                next_air_date: Some(next_air_date),
                overview: Some(s.overview.clone()),
                poster: Some(s.poster_url.clone()),
                rating: Some(s.rating),
                refreshed_at: Some(Timestamp(now_ms)),
                ..SeriesPatch::default()
            },
        )
        .await?;
    repo.upsert_seasons_and_episodes(series_id, seasons, episodes)
        .await?;
    Ok((updated, false, new_eps))
}

fn build_migrated_seasons_and_episodes(s: &MigratedSeries) -> (Vec<NewSeason>, Vec<NewEpisode>) {
    let mut season_map: BTreeMap<u32, NewSeason> = s
        .seasons
        .iter()
        .map(|sn| {
            (
                sn.season_number,
                NewSeason {
                    season_number: sn.season_number,
                    monitored: sn.monitored,
                    poster: None,
                    overview: None,
                },
            )
        })
        .collect();
    let mut episodes = Vec::with_capacity(s.episodes.len());
    for ep in &s.episodes {
        season_map
            .entry(ep.season_number)
            .or_insert_with(|| NewSeason {
                season_number: ep.season_number,
                monitored: ep.monitored,
                poster: None,
                overview: None,
            });
        let air_date = ep
            .air_date_utc
            .as_deref()
            .and_then(parse_iso_date_ms)
            .or_else(|| ep.air_date.as_deref().and_then(parse_iso_date_ms));
        episodes.push(NewEpisode {
            season_number: ep.season_number,
            episode_number: ep.episode_number,
            absolute_number: ep.absolute_episode_number,
            title: if ep.title.trim().is_empty() {
                format!("Episode {}", ep.episode_number)
            } else {
                ep.title.clone()
            },
            overview: ep.overview.clone(),
            air_date,
            air_date_utc: ep.air_date_utc.clone(),
            monitored: ep.monitored,
        });
    }
    (season_map.into_values().collect(), episodes)
}

async fn link_migrated_series_files(
    repo: &SqliteEmbeddedLibraryRepo,
    series: &SeriesRecord,
    profile: &CatalogQualityProfile,
    migrated: &MigratedSeries,
    now_ms: i64,
) -> Result<usize, CoreError> {
    let mut by_path: BTreeMap<String, (MigratedEpisodeFile, Vec<(u32, u32)>)> = BTreeMap::new();
    for ep in &migrated.episodes {
        let Some(ef) = ep.file.as_ref().filter(|f| !f.path.trim().is_empty()) else {
            continue;
        };
        let entry = by_path
            .entry(ef.path.clone())
            .or_insert_with(|| (ef.clone(), Vec::new()));
        let pair = (ep.season_number, ep.episode_number);
        if !entry.1.contains(&pair) {
            entry.1.push(pair);
        }
    }
    let mut linked = 0usize;
    for (path, (ef, pairs)) in by_path {
        let already_linked = repo
            .file_by_path(&path)
            .await?
            .is_some_and(|f| f.series_id == Some(series.id));
        let mut record =
            build_migrated_catalog_file(CoreFileKind::Episode, &series.folder_path, &ef)?;
        record.series_id = Some(series.id);
        let cutoff_met = is_cutoff_met(profile, record.quality_score, record.custom_format_score);
        EmbeddedCatalogStore::register_episode_file(
            repo, series.id, &pairs, &record, cutoff_met, now_ms,
        )
        .await?;
        if cutoff_met || !series.monitored {
            for &(sn, en) in &pairs {
                let key = WantedTargetKind::episode_key(series.id, sn, en);
                EmbeddedCatalogStore::remove_wanted_job_by_key(repo, &key).await?;
            }
        }
        if !already_linked {
            linked += 1;
        }
    }
    Ok(linked)
}

async fn queue_missing_series_wanted(
    repo: &SqliteEmbeddedLibraryRepo,
    series: &SeriesRecord,
    now_ms: i64,
) -> Result<usize, CoreError> {
    if !series.monitored {
        return Ok(0);
    }
    let season_mon: HashMap<u32, bool> = repo
        .seasons_for_series(series.id)
        .await?
        .into_iter()
        .map(|sn| (sn.season_number, sn.monitored))
        .collect();
    let episodes = repo.episodes_for_series(series.id).await?;
    let mut queued = 0usize;
    for ep in episodes {
        let sn_monitored = season_mon.get(&ep.season_number).copied().unwrap_or(true);
        if !sn_monitored || !ep.monitored || ep.has_file {
            continue;
        }
        let target_key =
            WantedTargetKind::episode_key(series.id, ep.season_number, ep.episode_number);
        let already_queued = repo.wanted_job_by_key(&target_key).await?.is_some();
        let eligible_at = ep.air_date.unwrap_or(Timestamp(now_ms));
        let state = if eligible_at.millis() > now_ms {
            WantedState::WaitingAirDate
        } else {
            WantedState::Wanted
        };
        let next_search_at = Timestamp(eligible_at.millis().max(now_ms));
        repo.upsert_wanted_job(&UpsertWantedJob {
            target_key,
            kind: WantedTargetKind::Episode,
            movie_id: None,
            series_id: Some(series.id),
            season_number: Some(ep.season_number),
            episode_number: Some(ep.episode_number),
            reason: WantedReason::Missing,
            state,
            eligible_at,
            next_search_at,
        })
        .await?;
        if !already_queued {
            queued += 1;
        }
    }
    Ok(queued)
}

fn build_migrated_catalog_file(
    kind: CoreFileKind,
    title_folder: &str,
    mf: &MigratedMediaFile,
) -> Result<CatalogFile, CoreError> {
    let size_i64 = i64::try_from(mf.size_bytes).unwrap_or(i64::MAX);
    let mut record = build_catalog_file_record(
        kind,
        title_folder,
        &mf.path,
        size_i64,
        mf.scene_name.as_deref(),
        None,
    );
    record.placed_kind = "migrated".to_owned();
    if let Some(rel) = mf.relative_path.as_deref().filter(|s| !s.trim().is_empty()) {
        record.relative_path = rel.to_owned();
    }
    if let Some(group) = mf.release_group.as_deref().filter(|s| !s.trim().is_empty()) {
        record.release_group = Some(group.to_owned());
    }
    enrich_from_arr_file_info(&mut record, mf);
    match probe_local_file_if_present(&mut record, Path::new(&mf.path)) {
        Ok(()) => Ok(record),
        Err(ProbeError::Safety(err)) => Err(err.into()),
        Err(ProbeError::MalformedContainer { container, reason }) => {
            Err(CoreError::invalid(format!(
                "Malformed {container:?} container header in '{}': {reason}",
                mf.path
            )))
        }
        Err(ProbeError::Io(_)) => Ok(record),
    }
}

fn enrich_from_arr_file_info(record: &mut CatalogFile, mf: &MigratedMediaFile) {
    if let Some(q) = &mf.quality {
        if let Some(name) = q.name.as_deref().filter(|s| !s.trim().is_empty()) {
            if record.quality_name == "Unknown" || record.resolution.is_none() {
                record.quality_name = name.to_owned();
                record.quality_score = quality_rung_score(name);
            }
        }
        if record.resolution.is_none() {
            record.resolution = q.resolution.filter(|&r| r > 0).map(|r| format!("{r}p"));
        }
        if record.source.is_none() {
            record.source = q.source.clone();
        }
    }
    if let Some(info) = &mf.media_info {
        if record.video_codec.is_none() {
            record.video_codec = info.video_codec.clone();
        }
        if record.audio_codec.is_none() {
            record.audio_codec = info.audio_codec.clone();
        }
        if let Some(hdr) = info.video_dynamic_range.as_deref() {
            let upper = hdr.to_ascii_uppercase();
            if (upper.contains("DV") || upper.contains("DOLBY"))
                && !record.hdr_flags.iter().any(|f| f == "DV")
            {
                record.hdr_flags.push("DV".to_owned());
            }
            if upper.contains("HDR") && !record.hdr_flags.iter().any(|f| f == "HDR") {
                record.hdr_flags.push("HDR".to_owned());
            }
        }
    }
    for lang in &mf.languages {
        if lang.eq_ignore_ascii_case("vietnamese")
            && !record.languages.iter().any(|l| l == "vi-dub")
        {
            record.languages.push("vi-dub".to_owned());
        }
    }
}
