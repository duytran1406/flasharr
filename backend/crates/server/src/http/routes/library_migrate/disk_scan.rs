//! Existing-disk library folder scanner, zero-key offline metadata fallback,
//! pure-Rust container probing, and idempotent catalog + sidecar subtitle adoption.

use std::{
    collections::{BTreeMap, HashMap, HashSet},
    path::PathBuf,
    sync::Arc,
};

use async_trait::async_trait;
use flasharr_core::{
    app::{
        embedded_arr::{
            importer::build_catalog_file_record,
            is_cutoff_met,
            reconcile::reconcile_library_paths,
            scanner::{
                LibraryDiskScanner, ScannedEpisode, ScannedMovie, ScannedSeries, SidecarSubtitle,
            },
            CatalogFile, CatalogMediaKind as CoreFileKind, CatalogQualityProfile,
            EmbeddedCatalogStore,
        },
        settings::LibrarySettings,
    },
    domain::{
        media::{ExternalIds, MediaKind, MediaRef},
        CoreError,
    },
    ports::{DiscoverQuery, LibraryKind, MediaDetails, MediaSummary, MetadataProvider, Page},
};
use flasharr_store::{
    embedded_library::{
        CatalogMediaKind as StoreMediaKind, MovieRecord, MovieStatus, NewEpisode,
        NewLibrarySubtitle, NewMovie, NewSeason, NewSeries, RootFolderRecord, SeriesRecord,
        SeriesStatus, SeriesType, SubtitleFormat, WantedTargetKind,
    },
    SqliteEmbeddedLibraryRepo,
};

use crate::{
    http::{
        dto::library_migrate::{LibraryDiskScanResponse, UnmatchedDiskFileDto},
        state::AppState,
    },
    infra::RealFileOps,
};

use super::helpers::{
    ensure_root_folder, find_enclosing_root, load_default_catalog_profile, load_root_folder_map,
    normalize_dir_path, now_epoch_ms, parse_iso_date_ms, probe_local_file_if_present,
    synthetic_external_id, unmatched_to_dto,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ScanScope {
    Movie,
    Series,
    All,
}

impl ScanScope {
    pub(super) fn parse(raw: Option<&str>) -> Result<Self, CoreError> {
        match raw
            .map(str::trim)
            .unwrap_or("all")
            .to_ascii_lowercase()
            .as_str()
        {
            "" | "all" => Ok(Self::All),
            "movie" | "movies" => Ok(Self::Movie),
            "series" | "tv" => Ok(Self::Series),
            other => Err(CoreError::invalid(format!(
                "Invalid scan kind '{other}'. Expected 'movie', 'series', or 'all'."
            ))),
        }
    }

    fn includes_movies(self) -> bool {
        matches!(self, Self::Movie | Self::All)
    }

    fn includes_series(self) -> bool {
        matches!(self, Self::Series | Self::All)
    }
}

pub(super) struct ScanTarget {
    kind: StoreMediaKind,
    root_folder_id: i64,
    scan_path: PathBuf,
}

struct GroupedEpisodeDiskFile {
    file_path: PathBuf,
    episode_pairs: Vec<(u32, u32)>,
    record: CatalogFile,
    sidecars: Vec<SidecarSubtitle>,
}

pub(super) async fn collect_scan_targets(
    state: &AppState,
    repo: &SqliteEmbeddedLibraryRepo,
    scope: ScanScope,
    path_override: Option<&str>,
) -> Result<Vec<ScanTarget>, CoreError> {
    let mut roots = load_root_folder_map(repo).await?;
    if let Some(cfg) = &state.config {
        let lib = cfg.settings.get::<LibrarySettings>().await?;
        if scope.includes_movies() && !lib.movies_root.trim().is_empty() {
            ensure_root_folder(
                repo,
                StoreMediaKind::Movie,
                &lib.movies_root,
                &mut roots,
                None,
            )
            .await?;
        }
        if scope.includes_series() && !lib.series_root.trim().is_empty() {
            ensure_root_folder(
                repo,
                StoreMediaKind::Series,
                &lib.series_root,
                &mut roots,
                None,
            )
            .await?;
        }
    }
    if let Some(raw_override) = path_override.map(str::trim).filter(|s| !s.is_empty()) {
        let single = resolve_override_scan_target(repo, scope, raw_override, &mut roots).await?;
        return Ok(vec![single]);
    }
    let mut ordered: Vec<RootFolderRecord> = roots.into_values().collect();
    ordered.sort_by_key(|r| r.id);
    Ok(ordered
        .into_iter()
        .filter(|r| match r.kind {
            StoreMediaKind::Movie => scope.includes_movies(),
            StoreMediaKind::Series => scope.includes_series(),
        })
        .map(|r| ScanTarget {
            kind: r.kind,
            root_folder_id: r.id,
            scan_path: PathBuf::from(r.path),
        })
        .collect())
}

async fn resolve_override_scan_target(
    repo: &SqliteEmbeddedLibraryRepo,
    scope: ScanScope,
    raw_override: &str,
    roots: &mut HashMap<String, RootFolderRecord>,
) -> Result<ScanTarget, CoreError> {
    let clean = normalize_dir_path(raw_override);
    if let Some(existing) = roots.get(&clean) {
        validate_root_matches_scope(existing.kind, scope, &clean)?;
        return Ok(ScanTarget {
            kind: existing.kind,
            root_folder_id: existing.id,
            scan_path: PathBuf::from(&clean),
        });
    }
    if let Some(parent_root) = find_enclosing_root(&clean, roots) {
        validate_root_matches_scope(parent_root.kind, scope, &clean)?;
        return Ok(ScanTarget {
            kind: parent_root.kind,
            root_folder_id: parent_root.id,
            scan_path: PathBuf::from(&clean),
        });
    }
    let register_kind = match scope {
        ScanScope::Movie => StoreMediaKind::Movie,
        ScanScope::Series => StoreMediaKind::Series,
        ScanScope::All => {
            return Err(CoreError::invalid(
                "Specify kind ('movie' or 'series') when scanning an unregistered folder path.",
            ));
        }
    };
    let (id, stored_path) = ensure_root_folder(repo, register_kind, &clean, roots, None).await?;
    Ok(ScanTarget {
        kind: register_kind,
        root_folder_id: id,
        scan_path: PathBuf::from(stored_path),
    })
}

fn validate_root_matches_scope(
    root_kind: StoreMediaKind,
    scope: ScanScope,
    path: &str,
) -> Result<(), CoreError> {
    let ok = match root_kind {
        StoreMediaKind::Movie => scope.includes_movies(),
        StoreMediaKind::Series => scope.includes_series(),
    };
    if ok {
        Ok(())
    } else {
        Err(CoreError::invalid(format!(
            "Folder '{path}' is registered as a {} root, conflicting with requested scan kind.",
            root_kind.as_str()
        )))
    }
}

pub(super) fn build_disk_scanner(state: &AppState) -> LibraryDiskScanner {
    let mut providers = state
        .config
        .as_ref()
        .map(|cfg| cfg.registry.metadata_providers())
        .unwrap_or_default();
    if providers.is_empty() {
        providers.push(Arc::new(OfflineParsedMetadataProvider));
    }
    LibraryDiskScanner::new(Arc::new(RealFileOps), providers)
}

pub(super) async fn run_disk_scan_adoption(
    repo: &SqliteEmbeddedLibraryRepo,
    scanner: &LibraryDiskScanner,
    targets: &[ScanTarget],
) -> Result<LibraryDiskScanResponse, CoreError> {
    if let Some(filter_kind) = reconcile_kind_for_targets(targets) {
        let files = RealFileOps;
        let rec = reconcile_library_paths(repo, Some(repo), &files, filter_kind).await?;
        if rec.files_reconciled > 0
            || rec.relative_paths_repaired > 0
            || rec.subtitles_reconciled > 0
        {
            tracing::info!(
                files_reconciled = rec.files_reconciled,
                relative_paths_repaired = rec.relative_paths_repaired,
                subtitles_reconciled = rec.subtitles_reconciled,
                missing_unresolved = rec.missing_unresolved,
                "disk scan reconciled tracked catalog paths before adoption"
            );
        }
    }
    let mut tracked_paths = repo.all_tracked_file_paths().await?;
    let movie_profiles =
        EmbeddedCatalogStore::list_quality_profiles(repo, LibraryKind::Radarr).await?;
    let series_profiles =
        EmbeddedCatalogStore::list_quality_profiles(repo, LibraryKind::Sonarr).await?;
    let movie_profile = load_default_catalog_profile(&movie_profiles);
    let series_profile = load_default_catalog_profile(&series_profiles);
    let now_ms = now_epoch_ms();
    let mut resp = LibraryDiskScanResponse::default();

    for target in targets {
        let report = match target.kind {
            StoreMediaKind::Movie => {
                scanner
                    .scan_movies(&target.scan_path, &tracked_paths)
                    .await?
            }
            StoreMediaKind::Series => {
                scanner
                    .scan_series(&target.scan_path, &tracked_paths)
                    .await?
            }
        };
        resp.skipped_existing += report.skipped_tracked;
        resp.unmatched_files
            .extend(report.unmatched_files.into_iter().map(unmatched_to_dto));
        for scanned_movie in &report.adopted_movies {
            adopt_scanned_movie(
                repo,
                target.root_folder_id,
                &movie_profile,
                scanned_movie,
                now_ms,
                &mut tracked_paths,
                &mut resp,
            )
            .await?;
        }
        for scanned_series in &report.adopted_series {
            adopt_scanned_series(
                repo,
                target.root_folder_id,
                &series_profile,
                scanned_series,
                now_ms,
                &mut tracked_paths,
                &mut resp,
            )
            .await?;
        }
    }
    Ok(resp)
}

fn reconcile_kind_for_targets(targets: &[ScanTarget]) -> Option<Option<LibraryKind>> {
    let has_movies = targets.iter().any(|t| t.kind == StoreMediaKind::Movie);
    let has_series = targets.iter().any(|t| t.kind == StoreMediaKind::Series);
    match (has_movies, has_series) {
        (true, true) => Some(None),
        (true, false) => Some(Some(LibraryKind::Radarr)),
        (false, true) => Some(Some(LibraryKind::Sonarr)),
        (false, false) => None,
    }
}

async fn adopt_scanned_movie(
    repo: &SqliteEmbeddedLibraryRepo,
    root_folder_id: i64,
    profile: &CatalogQualityProfile,
    scanned: &ScannedMovie,
    now_ms: i64,
    tracked_paths: &mut HashSet<String>,
    resp: &mut LibraryDiskScanResponse,
) -> Result<(), CoreError> {
    let file_str = scanned.file_path.to_string_lossy().into_owned();
    let folder_str = scanned.folder_path.to_string_lossy().into_owned();
    let size_i64 = i64::try_from(scanned.size_bytes).unwrap_or(i64::MAX);
    let mut record = build_catalog_file_record(
        CoreFileKind::Movie,
        &folder_str,
        &file_str,
        size_i64,
        None,
        None,
    );
    record.placed_kind = "adopted".to_owned();
    if let Err(err) = probe_local_file_if_present(&mut record, &scanned.file_path) {
        resp.unmatched_files.push(UnmatchedDiskFileDto {
            path: file_str,
            kind: "movie".to_owned(),
            parsed_title: Some(scanned.metadata.media.title.clone()),
            parsed_year: scanned.metadata.media.year,
            reason: format!("probe_rejected: {err}"),
        });
        return Ok(());
    }
    let (movie, created) =
        ensure_scanned_movie_row(repo, root_folder_id, profile.id, &folder_str, scanned).await?;
    if created {
        resp.movies_adopted += 1;
    }
    record.movie_id = Some(movie.id);
    let cutoff_met = is_cutoff_met(profile, record.quality_score, record.custom_format_score);
    let swap =
        EmbeddedCatalogStore::register_movie_file(repo, movie.id, &record, cutoff_met, now_ms)
            .await?;
    if cutoff_met {
        let key = WantedTargetKind::movie_key(movie.id);
        EmbeddedCatalogStore::remove_wanted_job_by_key(repo, &key).await?;
    }
    resp.files_adopted += 1;
    resp.subtitles_linked +=
        link_sidecar_subtitles(repo, swap.stored.id, &scanned.sidecar_subtitles).await?;
    tracked_paths.insert(file_str);
    Ok(())
}

async fn ensure_scanned_movie_row(
    repo: &SqliteEmbeddedLibraryRepo,
    root_folder_id: i64,
    quality_profile_id: i64,
    folder_str: &str,
    scanned: &ScannedMovie,
) -> Result<(MovieRecord, bool), CoreError> {
    let meta = &scanned.metadata;
    let tmdb_id = meta.media.ids.tmdb.filter(|&id| id > 0).unwrap_or_else(|| {
        synthetic_external_id(
            "movie",
            &meta.media.title,
            meta.media.year,
            meta.media.ids.imdb.as_deref(),
        )
    });
    // Provider metadata is authoritative; folder/title resemblance is not membership.
    let collection_id =
        if let Some(collection) = meta.belongs_to_collection.as_ref().filter(|c| c.id > 0) {
            let saved = if let Some(existing) = repo.collection_by_tmdb_id(collection.id).await? {
                existing
            } else {
                repo.upsert_collection(&flasharr_store::embedded_library::UpsertCollection {
                    tmdb_id: collection.id,
                    title: collection
                        .name
                        .clone()
                        .unwrap_or_else(|| format!("Collection {}", collection.id)),
                    monitored: false,
                    root_folder_id: Some(root_folder_id),
                    quality_profile_id: Some(quality_profile_id),
                    overview: None,
                    poster: collection.poster.clone(),
                })
                .await?
            };
            Some(saved.id)
        } else {
            None
        };
    if let Some(existing) = repo.movie_by_tmdb_id(tmdb_id).await? {
        if let Some(collection_id) = collection_id {
            EmbeddedCatalogStore::attach_collection_movies(
                repo,
                collection_id,
                &[tmdb_id],
                now_epoch_ms(),
            )
            .await?;
        }
        return Ok((existing, false));
    }
    if let Some(by_folder) = repo
        .all_movies()
        .await?
        .into_iter()
        .find(|m| m.folder_path == folder_str)
    {
        return Ok((by_folder, false));
    }
    let genres: Vec<String> = meta.genres.iter().filter_map(|g| g.name.clone()).collect();
    let inserted = repo
        .insert_movie(&NewMovie {
            tmdb_id,
            imdb_id: meta.media.ids.imdb.clone(),
            title: meta.media.title.clone(),
            original_title: meta.original_title.clone(),
            aliases: meta.aliases.clone(),
            year: meta.media.year,
            runtime_minutes: meta.runtime,
            status: MovieStatus::Released,
            minimum_availability: MovieStatus::Released,
            release_date: meta.release_date.as_deref().and_then(parse_iso_date_ms),
            digital_date: None,
            physical_date: None,
            overview: meta.overview.clone(),
            poster: meta.poster.clone(),
            backdrop: meta.backdrop.clone(),
            genres,
            rating: meta.vote_average,
            collection_id,
            root_folder_id,
            folder_path: folder_str.to_owned(),
            quality_profile_id,
            delay_profile_id: None,
            tags: Vec::new(),
            monitored: true,
        })
        .await?;
    Ok((inserted, true))
}

async fn adopt_scanned_series(
    repo: &SqliteEmbeddedLibraryRepo,
    root_folder_id: i64,
    profile: &CatalogQualityProfile,
    scanned: &ScannedSeries,
    now_ms: i64,
    tracked_paths: &mut HashSet<String>,
    resp: &mut LibraryDiskScanResponse,
) -> Result<(), CoreError> {
    let folder_str = scanned.folder_path.to_string_lossy().into_owned();
    let valid_files = collect_probed_series_files(scanned, &folder_str, &mut resp.unmatched_files);
    if valid_files.is_empty() {
        return Ok(());
    }
    let (series, created) = ensure_scanned_series_rows(
        repo,
        root_folder_id,
        profile.id,
        &folder_str,
        scanned,
        &valid_files,
    )
    .await?;
    if created {
        resp.series_adopted += 1;
    }
    for mut group in valid_files {
        group.record.series_id = Some(series.id);
        let cutoff_met = is_cutoff_met(
            profile,
            group.record.quality_score,
            group.record.custom_format_score,
        );
        let swap = EmbeddedCatalogStore::register_episode_file(
            repo,
            series.id,
            &group.episode_pairs,
            &group.record,
            cutoff_met,
            now_ms,
        )
        .await?;
        if cutoff_met {
            for &(sn, en) in &group.episode_pairs {
                let key = WantedTargetKind::episode_key(series.id, sn, en);
                EmbeddedCatalogStore::remove_wanted_job_by_key(repo, &key).await?;
            }
        }
        resp.files_adopted += 1;
        resp.episodes_linked += group.episode_pairs.len();
        resp.subtitles_linked +=
            link_sidecar_subtitles(repo, swap.stored.id, &group.sidecars).await?;
        tracked_paths.insert(group.file_path.to_string_lossy().into_owned());
    }
    Ok(())
}

type EpisodePathGroups<'a> = BTreeMap<PathBuf, (Vec<(u32, u32)>, &'a ScannedEpisode)>;

fn collect_probed_series_files(
    scanned: &ScannedSeries,
    folder_str: &str,
    unmatched: &mut Vec<UnmatchedDiskFileDto>,
) -> Vec<GroupedEpisodeDiskFile> {
    let mut grouped: EpisodePathGroups<'_> = BTreeMap::new();
    for season in &scanned.seasons {
        for ep in &season.episodes {
            let entry = grouped
                .entry(ep.file_path.clone())
                .or_insert_with(|| (Vec::new(), ep));
            let pair = (ep.season_number, ep.episode_number);
            if !entry.0.contains(&pair) {
                entry.0.push(pair);
            }
        }
    }
    let mut valid = Vec::with_capacity(grouped.len());
    for (file_path, (episode_pairs, sample_ep)) in grouped {
        let file_str = file_path.to_string_lossy().into_owned();
        let size_i64 = i64::try_from(sample_ep.size_bytes).unwrap_or(i64::MAX);
        let mut record = build_catalog_file_record(
            CoreFileKind::Episode,
            folder_str,
            &file_str,
            size_i64,
            None,
            None,
        );
        record.placed_kind = "adopted".to_owned();
        match probe_local_file_if_present(&mut record, &file_path) {
            Ok(()) => valid.push(GroupedEpisodeDiskFile {
                file_path,
                episode_pairs,
                record,
                sidecars: sample_ep.sidecar_subtitles.clone(),
            }),
            Err(err) => unmatched.push(UnmatchedDiskFileDto {
                path: file_str,
                kind: "series".to_owned(),
                parsed_title: Some(scanned.metadata.media.title.clone()),
                parsed_year: scanned.metadata.media.year,
                reason: format!("probe_rejected: {err}"),
            }),
        }
    }
    valid
}

async fn ensure_scanned_series_rows(
    repo: &SqliteEmbeddedLibraryRepo,
    root_folder_id: i64,
    quality_profile_id: i64,
    folder_str: &str,
    scanned: &ScannedSeries,
    valid_files: &[GroupedEpisodeDiskFile],
) -> Result<(SeriesRecord, bool), CoreError> {
    let meta = &scanned.metadata;
    let tvdb_id = meta.media.ids.tvdb.filter(|&id| id > 0).unwrap_or_else(|| {
        let hint = meta.media.ids.tmdb.map(|id| id.to_string());
        synthetic_external_id(
            "series",
            &meta.media.title,
            meta.media.year,
            hint.as_deref(),
        )
    });
    let (seasons, episodes) = build_scanned_seasons_and_episodes(scanned, valid_files);
    if let Some(found) =
        find_existing_scanned_series(repo, tvdb_id, meta.media.ids.tmdb, folder_str).await?
    {
        repo.upsert_seasons_and_episodes(found.id, &seasons, &episodes)
            .await?;
        return Ok((found, false));
    }
    let genres: Vec<String> = meta.genres.iter().filter_map(|g| g.name.clone()).collect();
    let inserted = repo
        .insert_series_with_episodes(
            &NewSeries {
                tvdb_id,
                tmdb_id: meta.media.ids.tmdb,
                imdb_id: meta.media.ids.imdb.clone(),
                title: meta.media.title.clone(),
                original_title: meta.original_title.clone(),
                aliases: meta.aliases.clone(),
                year: meta.media.year,
                series_type: SeriesType::Standard,
                status: SeriesStatus::Continuing,
                network: None,
                runtime_minutes: meta.runtime,
                overview: meta.overview.clone(),
                poster: meta.poster.clone(),
                backdrop: meta.backdrop.clone(),
                genres,
                rating: meta.vote_average,
                root_folder_id,
                folder_path: folder_str.to_owned(),
                season_folder: true,
                quality_profile_id,
                delay_profile_id: None,
                tags: Vec::new(),
                monitored: true,
                next_air_date: None,
            },
            &seasons,
            &episodes,
        )
        .await?;
    Ok((inserted, true))
}

async fn find_existing_scanned_series(
    repo: &SqliteEmbeddedLibraryRepo,
    tvdb_id: u32,
    tmdb_id: Option<u32>,
    folder_str: &str,
) -> Result<Option<SeriesRecord>, CoreError> {
    if let Some(existing) = repo.series_by_tvdb_or_tmdb(Some(tvdb_id), tmdb_id).await? {
        return Ok(Some(existing));
    }
    Ok(repo
        .all_series()
        .await?
        .into_iter()
        .find(|s| s.folder_path == folder_str))
}

fn build_scanned_seasons_and_episodes(
    scanned: &ScannedSeries,
    valid_files: &[GroupedEpisodeDiskFile],
) -> (Vec<NewSeason>, Vec<NewEpisode>) {
    let mut season_map: BTreeMap<u32, NewSeason> = BTreeMap::new();
    let mut ep_map: BTreeMap<(u32, u32), NewEpisode> = BTreeMap::new();
    for group in valid_files {
        for &(sn, en) in &group.episode_pairs {
            let info = scanned
                .seasons
                .iter()
                .find(|s| s.season_number == sn)
                .and_then(|s| s.season_info.as_ref());
            season_map.entry(sn).or_insert_with(|| NewSeason {
                season_number: sn,
                monitored: true,
                poster: info.and_then(|i| i.poster.clone()),
                overview: info.and_then(|i| i.overview.clone()),
            });
            ep_map.entry((sn, en)).or_insert_with(|| NewEpisode {
                season_number: sn,
                episode_number: en,
                absolute_number: None,
                title: format!("Episode {en}"),
                overview: None,
                air_date: None,
                air_date_utc: None,
                monitored: true,
            });
        }
    }
    (
        season_map.into_values().collect(),
        ep_map.into_values().collect(),
    )
}

async fn link_sidecar_subtitles(
    repo: &SqliteEmbeddedLibraryRepo,
    file_id: i64,
    sidecars: &[SidecarSubtitle],
) -> Result<usize, CoreError> {
    if sidecars.is_empty() {
        return Ok(0);
    }
    let existing = repo.subtitles_for_file(file_id).await?;
    let existing_paths: HashSet<&str> = existing.iter().filter_map(|s| s.path.as_deref()).collect();
    let mut linked = 0usize;
    for sub in sidecars {
        let Ok(format) = SubtitleFormat::parse(&sub.format) else {
            continue;
        };
        let path_str = sub.path.to_string_lossy().into_owned();
        if existing_paths.contains(path_str.as_str()) {
            continue;
        }
        let lang = if sub.language.trim().is_empty() {
            "und"
        } else {
            sub.language.trim()
        };
        repo.add_subtitle(&NewLibrarySubtitle {
            file_id,
            language: lang.to_owned(),
            format,
            path: Some(path_str),
            provider: Some("disk_scan".to_owned()),
            score: 100,
            hearing_impaired: sub.hearing_impaired,
            forced: sub.forced,
        })
        .await?;
        linked += 1;
    }
    Ok(linked)
}

/// Zero-key offline fallback [`MetadataProvider`] adopting folders and files
/// directly from their filename/folder-parsed `(title, year, external_ids)`.
struct OfflineParsedMetadataProvider;

#[async_trait]
impl MetadataProvider for OfflineParsedMetadataProvider {
    async fn details(&self, media: &MediaRef) -> Result<MediaDetails, CoreError> {
        let title = media.title.trim();
        let has_id =
            media.ids.tmdb.is_some() || media.ids.tvdb.is_some() || media.ids.imdb.is_some();
        if title.is_empty() && !has_id {
            return Err(CoreError::not_found("No offline title or external ID."));
        }
        let resolved_title = if title.is_empty() {
            fallback_title_from_ids(media.kind, &media.ids)
        } else {
            title.to_owned()
        };
        let ids = fill_offline_ids(media.kind, &resolved_title, media.year, &media.ids);
        Ok(MediaDetails {
            media: MediaRef {
                kind: media.kind,
                ids,
                title: resolved_title,
                year: media.year,
            },
            release_date: media.year.map(|y| format!("{y:04}-01-01")),
            ..MediaDetails::default()
        })
    }

    async fn discover(&self, query: &DiscoverQuery) -> Result<Page<MediaSummary>, CoreError> {
        let Some(title) = query
            .query
            .as_deref()
            .map(str::trim)
            .filter(|t| !t.is_empty())
        else {
            return Ok(Page {
                items: Vec::new(),
                page: 1,
                total_pages: 0,
                header: None,
            });
        };
        let ids = fill_offline_ids(query.kind, title, query.year, &ExternalIds::default());
        let summary = MediaSummary {
            media: MediaRef {
                kind: query.kind,
                ids,
                title: title.to_owned(),
                year: query.year,
            },
            original_title: None,
            overview: None,
            poster: None,
            backdrop: None,
            release_date: query.year.map(|y| format!("{y:04}-01-01")),
            rating: None,
            genre_ids: Vec::new(),
        };
        Ok(Page {
            items: vec![summary],
            page: 1,
            total_pages: 1,
            header: None,
        })
    }

    async fn resolve_ids(
        &self,
        _kind: MediaKind,
        ids: &ExternalIds,
    ) -> Result<ExternalIds, CoreError> {
        Ok(ids.clone())
    }
}

fn fill_offline_ids(
    kind: MediaKind,
    title: &str,
    year: Option<u16>,
    ids: &ExternalIds,
) -> ExternalIds {
    let mut out = ids.clone();
    match kind {
        MediaKind::Movie if out.tmdb.is_none() => {
            out.tmdb = Some(synthetic_external_id(
                "movie",
                title,
                year,
                out.imdb.as_deref(),
            ));
        }
        MediaKind::Series if out.tvdb.is_none() => {
            let hint = out.tmdb.map(|id| id.to_string());
            out.tvdb = Some(synthetic_external_id(
                "series",
                title,
                year,
                hint.as_deref().or(out.imdb.as_deref()),
            ));
        }
        _ => {}
    }
    out
}

fn fallback_title_from_ids(kind: MediaKind, ids: &ExternalIds) -> String {
    let prefix = match kind {
        MediaKind::Movie => "Movie",
        MediaKind::Series => "Series",
    };
    if let Some(tmdb) = ids.tmdb {
        format!("{prefix} {tmdb}")
    } else if let Some(tvdb) = ids.tvdb {
        format!("{prefix} {tvdb}")
    } else if let Some(imdb) = &ids.imdb {
        format!("{prefix} {imdb}")
    } else {
        prefix.to_owned()
    }
}

#[cfg(test)]
mod collection_tests {
    use super::*;
    use flasharr_core::{app::embedded_arr::CatalogMovie, ports::metadata::CollectionRef};

    #[tokio::test]
    async fn scan_keeps_authoritative_collection_and_existing_movie_settings() {
        let dir = tempfile::tempdir().unwrap();
        let repo =
            SqliteEmbeddedLibraryRepo::new(flasharr_store::Store::open(dir.path()).await.unwrap());
        let root = repo
            .add_root_folder(StoreMediaKind::Movie, "/movies")
            .await
            .unwrap();
        let profile = repo
            .default_quality_profile(StoreMediaKind::Movie)
            .await
            .unwrap()
            .unwrap();
        let existing = repo
            .save_movie(
                &CatalogMovie {
                    tmdb_id: 603,
                    title: "Old A".into(),
                    root_folder_id: root.id,
                    quality_profile_id: profile.id,
                    folder_path: "/movies/A".into(),
                    status: "released".into(),
                    minimum_availability: "released".into(),
                    monitored: false,
                    ..Default::default()
                },
                1,
            )
            .await
            .unwrap();
        let mut scanned = ScannedMovie {
            metadata: MediaDetails {
                media: MediaRef {
                    kind: MediaKind::Movie,
                    ids: ExternalIds {
                        tmdb: Some(603),
                        ..Default::default()
                    },
                    title: "Old A".into(),
                    year: None,
                },
                belongs_to_collection: Some(CollectionRef {
                    id: 974787,
                    name: Some("Confirmed".into()),
                    poster: None,
                    backdrop: None,
                }),
                ..Default::default()
            },
            folder_path: "/movies/A".into(),
            file_path: "/movies/A/movie.mkv".into(),
            size_bytes: 10,
            quality: Default::default(),
            sidecar_subtitles: vec![],
        };
        let (_, created) =
            ensure_scanned_movie_row(&repo, root.id, profile.id, "/movies/A", &scanned)
                .await
                .unwrap();
        assert!(!created);
        let saved = repo.movie_by_tmdb_id(603).await.unwrap().unwrap();
        assert_eq!(saved.collection_tmdb_id, Some(974787));
        assert!(!saved.monitored);
        assert_eq!(saved.folder_path, existing.folder_path);
        scanned.metadata.media.ids.tmdb = Some(604);
        scanned.metadata.media.title = "New B".into();
        let (saved, created) =
            ensure_scanned_movie_row(&repo, root.id, profile.id, "/movies/B", &scanned)
                .await
                .unwrap();
        assert!(created);
        assert_eq!(saved.collection_tmdb_id, Some(974787));
        assert_eq!(repo.list_collections().await.unwrap().len(), 1);
    }
}
