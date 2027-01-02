//! Synchronous post-`Placement` importer for Embedded Lite \*arr (`KR2.3`).
//!
//! Unlike external Sonarr/Radarr — which require asynchronous `DownloadedMoviesScan`
//! / `DownloadedEpisodesScan` HTTP commands and 8-second polling loops — Flasharr's
//! `Placement` has already hardlinked/copied/moved the media file(s) into the library
//! folder. [`EmbeddedImporter`] registers movie, single-episode, multi-episode, and
//! multi-file season-pack placements synchronously, unlinks superseded old files on
//! upgrade via [`FileOps`], updates `wanted_jobs`, appends `release_history`, and
//! returns `ImportTicket("embedded:<acq_id>")` whose status is immediately
//! [`ImportStatus::Imported`].

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

use regex::Regex;
use std::sync::OnceLock;

use crate::{
    app::import::{classify, is_inside, FileKind},
    domain::{
        media::{MediaKind, MediaRef, Target},
        media_probe::{self, ContainerFormat, MediaProbeReport, ProbeError},
        release::{
            explicit_season_in_path, normalize_vietnamese, parse_episode_coordinates, smart_parse,
            ParsedMedia, QualityAttributes,
        },
        CoreError, ErrorClass,
    },
    ports::{
        AcquisitionRepo, Clock, FileOps, ImportStatus, ImportTicket, LibraryKind, LinkKind,
        PlacedFiles,
    },
};

use super::store_port::{
    is_cutoff_met, real_external_id, CatalogFile, CatalogHistoryEntry, CatalogMediaKind,
    CatalogMovie, CatalogQualityProfile, CatalogSeries, EmbeddedCatalogStore, FileSwapOutcome,
    HistoryEventType, WantedJob, WantedReason, WantedState, WantedTargetKind,
};

const TICKET_PREFIX: &str = "embedded:";
const MAX_EPISODE_SPAN: u32 = 100;
const SIDECAR_EXTENSIONS: [&str; 8] = ["srt", "ass", "ssa", "vtt", "sub", "smi", "mka", "nfo"];

/// Context shared between [`super::manager::EmbeddedLibraryManager`] and the importer.
pub struct ImporterContext {
    pub kind: LibraryKind,
    pub store: Arc<dyn EmbeddedCatalogStore>,
    pub files: Arc<dyn FileOps>,
    pub clock: Arc<dyn Clock>,
    pub acquisitions: Option<Arc<dyn AcquisitionRepo>>,
    pub tickets: Mutex<HashMap<String, ImportStatus>>,
}

impl ImporterContext {
    pub fn ticket_for(acq_id: &str) -> ImportTicket {
        ImportTicket(format!("{TICKET_PREFIX}{acq_id}"))
    }

    fn remember_ticket(&self, ticket: &ImportTicket, status: ImportStatus) {
        if let Ok(mut guard) = self.tickets.lock() {
            guard.insert(ticket.0.clone(), status);
        }
    }

    fn cached_ticket(&self, ticket: &ImportTicket) -> Option<ImportStatus> {
        self.tickets
            .lock()
            .ok()
            .and_then(|guard| guard.get(&ticket.0).cloned())
    }
}

fn encode_files_ticket(acq_id: &str, paths: &[String]) -> Result<ImportTicket, CoreError> {
    Ok(ImportTicket(format!(
        "{TICKET_PREFIX}files:{}",
        serde_json::to_string(&(acq_id, paths))
            .map_err(|e| CoreError::permanent(e.to_string()))?
    )))
}

/// Executes synchronous post-placement file registration for movies and TV episodes.
pub async fn request_import(
    ctx: &ImporterContext,
    placed: &PlacedFiles,
) -> Result<ImportTicket, CoreError> {
    validate_placed_kind(ctx.kind, placed)?;
    let acq_str = placed.acquisition.as_str();
    let existing = ctx.store.find_files_by_acquisition(acq_str).await?;
    let mut already_registered = Vec::new();
    let mut remaining_paths = Vec::new();
    for path in &placed.paths {
        if let Some(found) = existing.iter().find(|file| file.absolute_path == *path) {
            already_registered.push(found.absolute_path.clone());
            continue;
        }
        if !ctx.files.exists(Path::new(path)).await? {
            if let Some(found) = existing
                .iter()
                .find(|file| basename_of(&file.absolute_path) == basename_of(path))
            {
                already_registered.push(found.absolute_path.clone());
                continue;
            }
        }
        remaining_paths.push(path.clone());
    }
    if !placed.paths.is_empty() && remaining_paths.is_empty() {
        let ticket = encode_files_ticket(acq_str, &already_registered)?;
        ctx.remember_ticket(&ticket, ImportStatus::Imported);
        return Ok(ticket);
    }
    if remaining_paths.is_empty() {
        return Err(CoreError::invalid(
            "No placed file paths were supplied for import.",
        ));
    }
    let remaining = PlacedFiles {
        paths: remaining_paths,
        ..placed.clone()
    };

    let release_hint = lookup_acquisition_title(ctx.acquisitions.as_deref(), &remaining).await;
    let sizes = collect_placed_sizes(ctx.files.as_ref(), &remaining.paths).await?;
    let now_ms = ctx.clock.now().millis();

    let imported_paths = match ctx.kind {
        LibraryKind::Radarr => {
            import_placed_movie(ctx, &remaining, release_hint.as_deref(), &sizes, now_ms).await?
        }
        LibraryKind::Sonarr => {
            import_placed_series(ctx, &remaining, release_hint.as_deref(), &sizes, now_ms).await?
        }
    };

    // Persist exact effective registered paths in the ticket so `import_status`
    // immediately confirms even when out-of-folder files were relocated.
    let mut effective_paths = already_registered;
    effective_paths.extend(imported_paths);
    let ticket = encode_files_ticket(acq_str, &effective_paths)?;
    ctx.remember_ticket(&ticket, ImportStatus::Imported);
    Ok(ticket)
}

/// Answers [`ImportStatus`] for an `"embedded:<acq_id>"` ticket.
pub async fn import_status(
    ctx: &ImporterContext,
    ticket: &ImportTicket,
) -> Result<ImportStatus, CoreError> {
    if let Some(encoded) = ticket.0.strip_prefix("embedded:files:") {
        let (acq_id, paths): (String, Vec<String>) = serde_json::from_str(encoded)
            .map_err(|_| CoreError::invalid("Invalid embedded file import ticket."))?;
        if paths.is_empty() {
            return Err(CoreError::invalid("Empty file import ticket."));
        }
        let files = ctx.store.find_files_by_acquisition(&acq_id).await?;
        return Ok(
            if paths
                .iter()
                .all(|path| files.iter().any(|file| file.absolute_path == *path))
            {
                ImportStatus::Imported
            } else {
                ImportStatus::Pending
            },
        );
    }
    let Some(acq_id) = ticket.0.strip_prefix(TICKET_PREFIX) else {
        return Err(CoreError::invalid(format!(
            "Unrecognized embedded import ticket '{}'.",
            ticket.0
        )));
    };
    if acq_id.is_empty() {
        return Err(CoreError::invalid(
            "Embedded import ticket has empty acquisition id.",
        ));
    }
    if let Some(status) = ctx.cached_ticket(ticket) {
        return Ok(status);
    }
    if !ctx
        .store
        .find_files_by_acquisition(acq_id)
        .await?
        .is_empty()
    {
        return Ok(ImportStatus::Imported);
    }
    let history = ctx.store.list_history(ctx.kind, 200).await?;
    if let Some(entry) = history
        .into_iter()
        .find(|h| h.acquisition_id.as_deref() == Some(acq_id))
    {
        if entry.event_type == HistoryEventType::Failed {
            return Ok(ImportStatus::Failed {
                message: entry
                    .message
                    .unwrap_or_else(|| "Embedded import failed.".to_owned()),
            });
        }
        return Ok(ImportStatus::Imported);
    }
    Err(CoreError::not_found(format!(
        "No import found for ticket '{}'.",
        ticket.0
    )))
}

fn validate_placed_kind(kind: LibraryKind, placed: &PlacedFiles) -> Result<(), CoreError> {
    match (kind, placed.media.kind, placed.target) {
        (LibraryKind::Radarr, MediaKind::Movie, Target::Movie) => Ok(()),
        (LibraryKind::Radarr, _, _) => Err(CoreError::invalid(
            "Embedded movie manager can only import movie placements.",
        )),
        (
            LibraryKind::Sonarr,
            MediaKind::Series,
            Target::Episode { .. } | Target::Season { .. },
        ) => Ok(()),
        (LibraryKind::Sonarr, _, _) => Err(CoreError::invalid(
            "Embedded series manager can only import episode or season placements.",
        )),
    }
}

async fn lookup_acquisition_title(
    repo: Option<&dyn AcquisitionRepo>,
    placed: &PlacedFiles,
) -> Option<String> {
    let repo = repo?;
    let acq = repo.get(&placed.acquisition).await.ok()??;
    (!acq.title.trim().is_empty()).then_some(acq.title)
}

/// Reads placed file sizes via [`FileOps::list_files`], grouping by parent directory
/// so multi-file season packs scan a `Season` directory only once.
pub async fn collect_placed_sizes(
    files: &dyn FileOps,
    paths: &[String],
) -> Result<HashMap<String, i64>, CoreError> {
    let mut folder_cache: HashMap<PathBuf, HashMap<PathBuf, u64>> = HashMap::new();
    let mut sizes = HashMap::with_capacity(paths.len());

    for raw in paths {
        let path = Path::new(raw);
        if !files.exists(path).await? {
            return Err(CoreError::not_found(format!(
                "Placed file '{}' does not exist on disk.",
                raw
            )));
        }
        let parent = path
            .parent()
            .unwrap_or_else(|| Path::new("/"))
            .to_path_buf();
        if !folder_cache.contains_key(&parent) {
            let entries = files.list_files(&parent).await?;
            folder_cache.insert(parent.clone(), entries.into_iter().collect());
        }
        let size = folder_cache
            .get(&parent)
            .and_then(|m| m.get(path))
            .copied()
            .unwrap_or(0);
        sizes.insert(raw.clone(), i64::try_from(size).unwrap_or(i64::MAX));
    }
    Ok(sizes)
}

async fn import_placed_movie(
    ctx: &ImporterContext,
    placed: &PlacedFiles,
    release_hint: Option<&str>,
    sizes: &HashMap<String, i64>,
    now_ms: i64,
) -> Result<Vec<String>, CoreError> {
    let movie = resolve_target_movie(ctx.store.as_ref(), placed).await?;
    let profile =
        load_profile_or_default(ctx.store.as_ref(), ctx.kind, movie.quality_profile_id).await?;
    let video_path = placed
        .paths
        .iter()
        .find(|p| matches!(classify(p), FileKind::Video { .. }))
        .ok_or_else(|| CoreError::invalid("No importable video file in movie placement."))?;

    let size_bytes = sizes.get(video_path).copied().unwrap_or(0);
    let swap = import_single_movie_file(
        ctx,
        &movie,
        &profile,
        video_path,
        size_bytes,
        release_hint,
        Some(placed.acquisition.as_str()),
        now_ms,
    )
    .await?;
    Ok(vec![swap.stored.absolute_path])
}

/// Registers one movie file, unlinks any superseded old file on upgrade, updates wanted
/// state, and records `imported` or `upgraded` in `release_history`.
#[allow(clippy::too_many_arguments)]
pub async fn import_single_movie_file(
    ctx: &ImporterContext,
    movie: &CatalogMovie,
    profile: &CatalogQualityProfile,
    video_path: &str,
    size_bytes: i64,
    release_hint: Option<&str>,
    acquisition_id: Option<&str>,
    now_ms: i64,
) -> Result<FileSwapOutcome, CoreError> {
    let probe_report = probe_media_file(video_path)?;
    let reloc = prepare_relocation(ctx.files.as_ref(), &movie.folder_path, video_path, None, false)
        .await?;
    let effective_path = match &reloc {
        RelocationPlan::Moved { effective_path } => effective_path.clone(),
        _ => video_path.to_owned(),
    };
    let mut record = build_catalog_file_record(
        CatalogMediaKind::Movie,
        &movie.folder_path,
        &effective_path,
        size_bytes,
        release_hint,
        acquisition_id,
    );
    if let Some(report) = probe_report.as_ref() {
        apply_probe_report(&mut record, report);
    }
    let cutoff_met = is_cutoff_met(profile, record.quality_score, record.custom_format_score);
    let mut swap = ctx
        .store
        .register_movie_file(movie.id, &record, cutoff_met, now_ms)
        .await?;

    unlink_superseded_files(ctx.files.as_ref(), &swap.replaced, &effective_path).await?;
    let final_path = finalize_deferred_relocation(
        ctx,
        CatalogMediaKind::Movie,
        &movie.folder_path,
        &reloc,
        &mut swap,
        effective_path,
    )
    .await?;
    settle_movie_wanted_job(ctx.store.as_ref(), movie, cutoff_met, now_ms).await?;

    let event_type = if swap.was_upgrade {
        HistoryEventType::Upgraded
    } else {
        HistoryEventType::Imported
    };
    let rel_title = record
        .original_release
        .clone()
        .unwrap_or_else(|| basename_of(&final_path).to_owned());
    ctx.store
        .append_history(
            &CatalogHistoryEntry {
                id: 0,
                kind: LibraryKind::Radarr,
                movie_id: Some(movie.id),
                series_id: None,
                season_number: None,
                episode_number: None,
                event_type,
                release_title: rel_title,
                quality_name: Some(record.quality_name.clone()),
                score: Some(record.quality_score + record.custom_format_score),
                source_id: None,
                dedupe_key: None,
                info_hash: None,
                acquisition_id: acquisition_id.map(str::to_owned),
                file_path: Some(final_path),
                message: None,
                created_at: now_ms,
            },
            now_ms,
        )
        .await?;
    Ok(swap)
}

async fn import_placed_series(
    ctx: &ImporterContext,
    placed: &PlacedFiles,
    release_hint: Option<&str>,
    sizes: &HashMap<String, i64>,
    now_ms: i64,
) -> Result<Vec<String>, CoreError> {
    let series = resolve_target_series(ctx.store.as_ref(), placed).await?;
    let profile =
        load_profile_or_default(ctx.store.as_ref(), ctx.kind, series.quality_profile_id).await?;

    let mut effective_paths = Vec::new();
    for path in &placed.paths {
        if !matches!(classify(path), FileKind::Video { .. }) {
            continue;
        }
        let Some((season, episodes)) = parse_episode_numbers(path, Some(placed.target)) else {
            continue;
        };
        let pairs: Vec<(u32, u32)> = episodes.into_iter().map(|ep| (season, ep)).collect();
        let size_bytes = sizes.get(path).copied().unwrap_or(0);
        let swap = import_single_episode_file(
            ctx,
            &series,
            &profile,
            &pairs,
            path,
            size_bytes,
            release_hint,
            Some(placed.acquisition.as_str()),
            now_ms,
        )
        .await?;
        effective_paths.push(swap.stored.absolute_path);
    }

    if effective_paths.is_empty() {
        return Err(CoreError::invalid(
            "Could not map any placed video file to a season and episode number.",
        ));
    }
    Ok(effective_paths)
}

/// Registers one single- or multi-episode file, unlinks any superseded old file on
/// upgrade, updates episode/season wanted jobs, and records `release_history`.
#[allow(clippy::too_many_arguments)]
pub async fn import_single_episode_file(
    ctx: &ImporterContext,
    series: &CatalogSeries,
    profile: &CatalogQualityProfile,
    episode_pairs: &[(u32, u32)],
    video_path: &str,
    size_bytes: i64,
    release_hint: Option<&str>,
    acquisition_id: Option<&str>,
    now_ms: i64,
) -> Result<FileSwapOutcome, CoreError> {
    let probe_report = probe_media_file(video_path)?;
    let episode_season = episode_pairs
        .first()
        .map(|(s, _)| *s)
        .or_else(|| extract_parent_season(video_path));
    let reloc = prepare_relocation(
        ctx.files.as_ref(),
        &series.folder_path,
        video_path,
        episode_season,
        series.season_folder,
    )
    .await?;
    let effective_path = match &reloc {
        RelocationPlan::Moved { effective_path } => effective_path.clone(),
        _ => video_path.to_owned(),
    };
    let mut record = build_catalog_file_record(
        CatalogMediaKind::Episode,
        &series.folder_path,
        &effective_path,
        size_bytes,
        release_hint,
        acquisition_id,
    );
    if let Some(report) = probe_report.as_ref() {
        apply_probe_report(&mut record, report);
    }
    let cutoff_met = is_cutoff_met(profile, record.quality_score, record.custom_format_score);
    let mut swap = ctx
        .store
        .register_episode_file(series.id, episode_pairs, &record, cutoff_met, now_ms)
        .await?;

    unlink_superseded_files(ctx.files.as_ref(), &swap.replaced, &effective_path).await?;
    let final_path = finalize_deferred_relocation(
        ctx,
        CatalogMediaKind::Episode,
        &series.folder_path,
        &reloc,
        &mut swap,
        effective_path,
    )
    .await?;
    settle_episode_wanted_jobs(
        ctx.store.as_ref(),
        series,
        episode_pairs,
        cutoff_met,
        now_ms,
    )
    .await?;

    let (first_s, first_e) = episode_pairs.first().copied().unwrap_or((1, 1));
    let event_type = if swap.was_upgrade {
        HistoryEventType::Upgraded
    } else {
        HistoryEventType::Imported
    };
    let rel_title = record
        .original_release
        .clone()
        .unwrap_or_else(|| basename_of(&final_path).to_owned());
    ctx.store
        .append_history(
            &CatalogHistoryEntry {
                id: 0,
                kind: LibraryKind::Sonarr,
                movie_id: None,
                series_id: Some(series.id),
                season_number: Some(first_s),
                episode_number: Some(first_e),
                event_type,
                release_title: rel_title,
                quality_name: Some(record.quality_name.clone()),
                score: Some(record.quality_score + record.custom_format_score),
                source_id: None,
                dedupe_key: None,
                info_hash: None,
                acquisition_id: acquisition_id.map(str::to_owned),
                file_path: Some(final_path),
                message: None,
                created_at: now_ms,
            },
            now_ms,
        )
        .await?;
    Ok(swap)
}

async fn unlink_superseded_files(
    files: &dyn FileOps,
    replaced: &[CatalogFile],
    kept_new_path: &str,
) -> Result<(), CoreError> {
    for old in replaced {
        if old.absolute_path != kept_new_path {
            files.remove_file(Path::new(&old.absolute_path)).await?;
        }
    }
    Ok(())
}

async fn settle_movie_wanted_job(
    store: &dyn EmbeddedCatalogStore,
    movie: &CatalogMovie,
    cutoff_met: bool,
    now_ms: i64,
) -> Result<(), CoreError> {
    let key = format!("movie:{}", movie.id);
    if cutoff_met || !movie.monitored {
        store.remove_wanted_job_by_key(&key).await?;
    } else {
        store
            .upsert_wanted_job(
                &WantedJob {
                    target_key: key,
                    kind: WantedTargetKind::Movie,
                    movie_id: Some(movie.id),
                    reason: WantedReason::CutoffUnmet,
                    state: WantedState::Wanted,
                    eligible_at: now_ms,
                    next_search_at: now_ms.saturating_add(21_600_000),
                    ..WantedJob::default()
                },
                now_ms,
            )
            .await?;
    }
    Ok(())
}

async fn settle_episode_wanted_jobs(
    store: &dyn EmbeddedCatalogStore,
    series: &CatalogSeries,
    episode_pairs: &[(u32, u32)],
    cutoff_met: bool,
    now_ms: i64,
) -> Result<(), CoreError> {
    let mut touched_seasons = Vec::new();
    for &(season, ep) in episode_pairs {
        if !touched_seasons.contains(&season) {
            touched_seasons.push(season);
        }
        let key = format!("ep:{}:{season}:{ep}", series.id);
        if cutoff_met || !series.monitored {
            store.remove_wanted_job_by_key(&key).await?;
        } else {
            store
                .upsert_wanted_job(
                    &WantedJob {
                        target_key: key,
                        kind: WantedTargetKind::Episode,
                        series_id: Some(series.id),
                        season_number: Some(season),
                        episode_number: Some(ep),
                        reason: WantedReason::CutoffUnmet,
                        state: WantedState::Wanted,
                        eligible_at: now_ms,
                        next_search_at: now_ms.saturating_add(21_600_000),
                        ..WantedJob::default()
                    },
                    now_ms,
                )
                .await?;
        }
    }
    let all_eps = store.list_episodes(series.id).await?;
    for season in touched_seasons {
        let season_complete = all_eps
            .iter()
            .filter(|e| e.season_number == season && e.monitored)
            .all(|e| e.has_file);
        if season_complete {
            let s_key = format!("season:{}:{season}", series.id);
            store.remove_wanted_job_by_key(&s_key).await?;
        }
    }
    Ok(())
}

async fn resolve_target_movie(
    store: &dyn EmbeddedCatalogStore,
    placed: &PlacedFiles,
) -> Result<CatalogMovie, CoreError> {
    find_catalog_movie(store, &placed.media)
        .await?
        .ok_or_else(|| CoreError::not_found("Target movie is not present in the embedded library."))
}

async fn resolve_target_series(
    store: &dyn EmbeddedCatalogStore,
    placed: &PlacedFiles,
) -> Result<CatalogSeries, CoreError> {
    find_catalog_series(store, &placed.media)
        .await?
        .ok_or_else(|| {
            CoreError::not_found("Target series is not present in the embedded library.")
        })
}

/// Resolves a tracked [`CatalogMovie`] by external IDs (TMDB -> IMDb) or unique
/// year-disambiguated [`fold_title`] fallback while refusing candidates with
/// conflicting real external IDs.
pub async fn find_catalog_movie(
    store: &dyn EmbeddedCatalogStore,
    media: &MediaRef,
) -> Result<Option<CatalogMovie>, CoreError> {
    let tmdb = real_external_id(media.ids.tmdb);
    if let Some(id) = tmdb {
        if let Some(found) = store.get_movie_by_tmdb(id).await? {
            return Ok(Some(found));
        }
    }
    let imdb = normalize_imdb(media.ids.imdb.as_deref());
    let folded = fold_title(&media.title);
    if imdb.is_none() && folded.is_empty() {
        return Ok(None);
    }
    let movies = store.list_movies().await?;
    let compatible: Vec<&CatalogMovie> = movies
        .iter()
        .filter(|m| !movie_has_conflicting_ids(m, tmdb, imdb.as_deref()))
        .collect();
    if let Some(imdb_id) = imdb.as_deref() {
        if let Some(found) = compatible
            .iter()
            .find(|m| normalize_imdb(m.imdb_id.as_deref()).as_deref() == Some(imdb_id))
        {
            return Ok(Some((*found).clone()));
        }
    }
    if folded.is_empty() {
        return Ok(None);
    }
    let matches: Vec<&CatalogMovie> = compatible
        .into_iter()
        .filter(|m| m.title_folded == folded)
        .collect();
    Ok(pick_unique_by_year(&matches, media.year, |m| m.year).cloned())
}

/// Resolves a tracked [`CatalogSeries`] by external IDs (TVDB/TMDB -> IMDb) or
/// unique year-disambiguated [`fold_title`] fallback while refusing candidates
/// with conflicting real external IDs.
pub async fn find_catalog_series(
    store: &dyn EmbeddedCatalogStore,
    media: &MediaRef,
) -> Result<Option<CatalogSeries>, CoreError> {
    let tvdb = real_external_id(media.ids.tvdb);
    let tmdb = real_external_id(media.ids.tmdb);
    if tvdb.is_some() || tmdb.is_some() {
        if let Some(found) = store.get_series_by_external(tvdb, tmdb).await? {
            return Ok(Some(found));
        }
    }
    let imdb = normalize_imdb(media.ids.imdb.as_deref());
    let folded = fold_title(&media.title);
    if imdb.is_none() && folded.is_empty() {
        return Ok(None);
    }
    let series_list = store.list_series().await?;
    let compatible: Vec<&CatalogSeries> = series_list
        .iter()
        .filter(|s| !series_has_conflicting_ids(s, tvdb, tmdb, imdb.as_deref()))
        .collect();
    if let Some(imdb_id) = imdb.as_deref() {
        if let Some(found) = compatible
            .iter()
            .find(|s| normalize_imdb(s.imdb_id.as_deref()).as_deref() == Some(imdb_id))
        {
            return Ok(Some((*found).clone()));
        }
    }
    if folded.is_empty() {
        return Ok(None);
    }
    let matches: Vec<&CatalogSeries> = compatible
        .into_iter()
        .filter(|s| s.title_folded == folded)
        .collect();
    Ok(pick_unique_by_year(&matches, media.year, |s| s.year).cloned())
}

fn normalize_imdb(raw: Option<&str>) -> Option<String> {
    raw.map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_ascii_lowercase)
}

fn movie_has_conflicting_ids(
    movie: &CatalogMovie,
    tmdb: Option<u32>,
    imdb: Option<&str>,
) -> bool {
    if let (Some(want), Some(have)) = (tmdb, real_external_id(Some(movie.tmdb_id))) {
        if want != have {
            return true;
        }
    }
    if let (Some(want), Some(have)) = (imdb, normalize_imdb(movie.imdb_id.as_deref()).as_deref()) {
        if want != have {
            return true;
        }
    }
    false
}

fn series_has_conflicting_ids(
    series: &CatalogSeries,
    tvdb: Option<u32>,
    tmdb: Option<u32>,
    imdb: Option<&str>,
) -> bool {
    if let (Some(want), Some(have)) = (tvdb, real_external_id(Some(series.tvdb_id))) {
        if want != have {
            return true;
        }
    }
    if let (Some(want), Some(have)) = (tmdb, real_external_id(series.tmdb_id)) {
        if want != have {
            return true;
        }
    }
    if let (Some(want), Some(have)) = (imdb, normalize_imdb(series.imdb_id.as_deref()).as_deref()) {
        if want != have {
            return true;
        }
    }
    false
}

/// Disambiguates title-folded matches using `wanted_year` without blindly picking
/// the first row when remakes share a title.
fn pick_unique_by_year<'a, T>(
    candidates: &[&'a T],
    wanted_year: Option<u16>,
    year_of: impl Fn(&T) -> Option<u16>,
) -> Option<&'a T> {
    if candidates.is_empty() {
        return None;
    }
    match wanted_year {
        Some(year) => {
            let exact: Vec<&'a T> = candidates
                .iter()
                .copied()
                .filter(|item| year_of(item) == Some(year))
                .collect();
            if exact.len() == 1 {
                return Some(exact[0]);
            }
            if exact.len() > 1 {
                return None;
            }
            if candidates.len() == 1 && year_of(candidates[0]).is_none() {
                return Some(candidates[0]);
            }
            None
        }
        None => (candidates.len() == 1).then(|| candidates[0]),
    }
}

async fn load_profile_or_default(
    store: &dyn EmbeddedCatalogStore,
    kind: LibraryKind,
    profile_id: i64,
) -> Result<CatalogQualityProfile, CoreError> {
    if let Some(p) = store.get_quality_profile(profile_id).await? {
        return Ok(p);
    }
    let all = store.list_quality_profiles(kind).await?;
    if let Some(def) = all.iter().find(|p| p.is_default).or_else(|| all.first()) {
        return Ok(def.clone());
    }
    Ok(CatalogQualityProfile {
        id: profile_id,
        name: "Standard 1080p".to_owned(),
        cutoff_quality: "WEB-DL-1080p".to_owned(),
        upgrade_allowed: true,
        items: vec!["WEB-DL-1080p".to_owned()],
        rules_json: "{}".to_owned(),
        ..CatalogQualityProfile::default()
    })
}

/// Builds a [`CatalogFile`] by combining `smart_parse` on the placed basename with
/// an optional original release title (used when `Placement` stripped quality tags
/// from the placed filename).
pub fn build_catalog_file_record(
    kind: CatalogMediaKind,
    title_folder: &str,
    video_path: &str,
    size_bytes: i64,
    release_hint: Option<&str>,
    acquisition_id: Option<&str>,
) -> CatalogFile {
    let base = basename_of(video_path);
    let parsed_file = smart_parse(base);
    let parsed_hint = release_hint.map(smart_parse);
    let effective = choose_richer_parse(&parsed_file, parsed_hint.as_ref());
    let attrs: QualityAttributes = effective.quality_attributes();

    let mut hdr_flags = Vec::new();
    if effective.dolby_vision {
        hdr_flags.push("DV".to_owned());
    }
    if effective.hdr {
        hdr_flags.push("HDR".to_owned());
    }
    let mut languages = Vec::new();
    if effective.viet_dub {
        languages.push("vi-dub".to_owned());
    }
    if effective.viet_sub {
        languages.push("vi-sub".to_owned());
    }

    let relative_path = compute_relative_path(kind, title_folder, video_path);

    CatalogFile {
        id: 0,
        kind,
        movie_id: None,
        series_id: None,
        relative_path,
        absolute_path: video_path.to_owned(),
        size_bytes,
        quality_name: attrs.quality_name(),
        quality_score: attrs.quality_score(),
        custom_format_score: attrs.custom_format_score(),
        resolution: effective.resolution.clone(),
        source: effective.source.clone(),
        video_codec: effective.video_codec.clone(),
        audio_codec: effective.audio_codec.clone(),
        hdr_flags,
        languages,
        release_group: effective.release_group.clone(),
        original_release: release_hint.map(str::to_owned),
        acquisition_id: acquisition_id.map(str::to_owned),
        placed_kind: "hardlink".to_owned(),
        probed_json: "{}".to_owned(),
        imported_at: 0,
    }
}

enum RelocationPlan {
    AlreadyInside,
    Moved { effective_path: String },
    DeferredForUpgrade { target_path: String },
    KeptOriginal,
}

fn canonical_target_in_folder(
    title_folder: &str,
    video_path: &str,
    episode_season: Option<u32>,
    season_folder: bool,
) -> Option<PathBuf> {
    let trimmed = title_folder.trim();
    if trimmed.is_empty() {
        return None;
    }
    let folder = Path::new(trimmed);
    if !folder.is_absolute() {
        return None;
    }
    let base = basename_of(video_path);
    if base.is_empty() || base == "." || base == ".." {
        return None;
    }
    let dest = match episode_season {
        Some(season) if season_folder => folder.join(format!("Season {season}")).join(base),
        _ => folder.join(base),
    };
    is_inside(folder, &dest).then_some(dest)
}

async fn prepare_relocation(
    files: &dyn FileOps,
    title_folder: &str,
    video_path: &str,
    episode_season: Option<u32>,
    season_folder: bool,
) -> Result<RelocationPlan, CoreError> {
    let trimmed = title_folder.trim();
    if trimmed.is_empty() {
        return Ok(RelocationPlan::KeptOriginal);
    }
    let folder = Path::new(trimmed);
    if !folder.is_absolute() {
        return Ok(RelocationPlan::KeptOriginal);
    }
    let src = Path::new(video_path);
    if src.strip_prefix(folder).is_ok() {
        return Ok(RelocationPlan::AlreadyInside);
    }
    let Some(dest) = canonical_target_in_folder(trimmed, video_path, episode_season, season_folder)
    else {
        return Ok(RelocationPlan::KeptOriginal);
    };
    if !files.exists(src).await? {
        return Ok(RelocationPlan::KeptOriginal);
    }
    let Some(parent) = dest.parent() else {
        return Ok(RelocationPlan::KeptOriginal);
    };
    files.create_dir_all(parent).await?;
    if !files.confined(folder, parent).await? {
        tracing::warn!(
            src = video_path,
            dst = %dest.display(),
            title_folder = trimmed,
            "refusing to relocate out-of-folder file outside canonical title folder"
        );
        return Ok(RelocationPlan::KeptOriginal);
    }
    if files.exists(&dest).await? {
        return Ok(RelocationPlan::DeferredForUpgrade {
            target_path: dest.to_string_lossy().into_owned(),
        });
    }
    match files.place(src, &dest, LinkKind::Move).await {
        Ok(()) => {
            relocate_matching_sidecars(files, src, &dest).await;
            Ok(RelocationPlan::Moved {
                effective_path: dest.to_string_lossy().into_owned(),
            })
        }
        Err(err) if is_non_regular_source_error(&err) => {
            tracing::warn!(
                %err,
                src = video_path,
                dst = %dest.display(),
                "skipping importer relocation for non-regular/symlink file"
            );
            Ok(RelocationPlan::KeptOriginal)
        }
        Err(err) => Err(err),
    }
}

async fn finalize_deferred_relocation(
    ctx: &ImporterContext,
    kind: CatalogMediaKind,
    title_folder: &str,
    reloc: &RelocationPlan,
    swap: &mut FileSwapOutcome,
    effective_path: String,
) -> Result<String, CoreError> {
    let RelocationPlan::DeferredForUpgrade { target_path } = reloc else {
        return Ok(effective_path);
    };
    let was_superseded = swap
        .replaced
        .iter()
        .any(|old| old.absolute_path == *target_path);
    if !was_superseded {
        tracing::warn!(
            src = %effective_path,
            dst = %target_path,
            "destination already exists and is not superseded; keeping original placed path"
        );
        return Ok(effective_path);
    }
    let src = Path::new(&effective_path);
    let dst = Path::new(target_path);
    if ctx.files.exists(dst).await? {
        tracing::warn!(
            src = %effective_path,
            dst = %target_path,
            "superseded destination still exists on disk; keeping original placed path"
        );
        return Ok(effective_path);
    }
    match ctx.files.place(src, dst, LinkKind::Move).await {
        Ok(()) => {
            relocate_matching_sidecars(ctx.files.as_ref(), src, dst).await;
            let new_rel = compute_relative_path(kind, title_folder, target_path);
            ctx.store
                .update_file_path(swap.stored.id, &new_rel, target_path)
                .await?;
            swap.stored.relative_path = new_rel;
            swap.stored.absolute_path.clone_from(target_path);
            Ok(target_path.clone())
        }
        Err(err) if is_non_regular_source_error(&err) => {
            tracing::warn!(
                %err,
                src = %effective_path,
                dst = %target_path,
                "skipping post-upgrade importer relocation for non-regular/symlink file"
            );
            Ok(effective_path)
        }
        Err(err) => Err(err),
    }
}

fn is_non_regular_source_error(err: &CoreError) -> bool {
    err.class() == &ErrorClass::Invalid && err.message().contains("not a regular file")
}

async fn relocate_matching_sidecars(files: &dyn FileOps, src_video: &Path, dst_video: &Path) {
    let (Some(src_dir), Some(dst_dir)) = (src_video.parent(), dst_video.parent()) else {
        return;
    };
    let Some(stem) = src_video.file_stem().and_then(|s| s.to_str()) else {
        return;
    };
    if stem.is_empty() {
        return;
    }
    let Ok(entries) = files.list_files(src_dir).await else {
        return;
    };
    for (path, _) in entries {
        if path.parent() != Some(src_dir) || path == src_video {
            continue;
        }
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if !is_matching_sidecar_name(name, stem) {
            continue;
        }
        let dst_sidecar = dst_dir.join(name);
        if files.exists(&dst_sidecar).await.unwrap_or(true) {
            continue;
        }
        if let Err(err) = files.place(&path, &dst_sidecar, LinkKind::Move).await {
            tracing::warn!(
                %err,
                src = %path.display(),
                dst = %dst_sidecar.display(),
                "could not relocate matching sidecar"
            );
        }
    }
}

fn is_matching_sidecar_name(file_name: &str, video_stem: &str) -> bool {
    let mut chars = file_name.chars();
    for expected in video_stem.chars() {
        let Some(actual) = chars.next() else {
            return false;
        };
        if !actual.to_lowercase().eq(expected.to_lowercase()) {
            return false;
        }
    }
    if chars.next() != Some('.') {
        return false;
    }
    let rest = chars.as_str();
    let ext = rest.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    SIDECAR_EXTENSIONS.contains(&ext.as_str())
}

fn compute_relative_path(kind: CatalogMediaKind, title_folder: &str, video_path: &str) -> String {
    let base = basename_of(video_path);
    let trimmed = title_folder.trim();
    if !trimmed.is_empty() {
        if let Ok(rel) = Path::new(video_path).strip_prefix(Path::new(trimmed)) {
            let s = rel.to_string_lossy().into_owned();
            if !s.is_empty() {
                return s;
            }
        }
    }
    if kind == CatalogMediaKind::Episode {
        if let Some(parent_name) = Path::new(video_path)
            .parent()
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str())
        {
            if is_season_dir_name(parent_name) {
                return format!("{parent_name}/{base}");
            }
        }
    }
    base.to_owned()
}

fn is_season_dir_name(name: &str) -> bool {
    if name.eq_ignore_ascii_case("specials") {
        return true;
    }
    static SEASON_DIR: OnceLock<Option<Regex>> = OnceLock::new();
    SEASON_DIR
        .get_or_init(|| Regex::new(r"(?i)^(?:season\s*|s)\d{1,2}$").ok())
        .as_ref()
        .is_some_and(|re| re.is_match(name))
}

/// Probes an on-disk media file with [`media_probe::probe_path`] when present on the
/// host filesystem, rejecting disguised executables/scripts/HTML or corrupt containers
/// before any file relocation or catalog registration occurs.
///
/// Virtual paths used by in-memory [`FileOps`] fakes (`NotFound` on the host OS) pass
/// filename extension safety checks and return `Ok(None)`.
fn probe_media_file(video_path: &str) -> Result<Option<MediaProbeReport>, CoreError> {
    media_probe::safety::check_filename_safety(basename_of(video_path))?;
    let report = match media_probe::probe_path(Path::new(video_path)) {
        Ok(report) => report,
        Err(ProbeError::Safety(err)) => return Err(err.into()),
        Err(ProbeError::MalformedContainer { container, reason }) => {
            return Err(CoreError::invalid(format!(
                "Malformed {container:?} container header in '{video_path}': {reason}"
            )));
        }
        Err(ProbeError::Io(_)) => return Ok(None),
    };
    Ok((report.container != ContainerFormat::Unknown).then_some(report))
}

fn apply_probe_report(record: &mut CatalogFile, report: &MediaProbeReport) {
    if let Ok(json) = serde_json::to_string(report) {
        record.probed_json = json;
    }
    if record.resolution.is_none() {
        record.resolution = report.primary_resolution_label().map(str::to_owned);
    }
    if let Some(v) = report.video_tracks.first() {
        if record.video_codec.is_none() && !v.codec.is_empty() {
            record.video_codec = Some(v.codec.clone());
        }
        if let Some(hdr) = v.hdr_hint.as_deref() {
            let flag = if hdr.eq_ignore_ascii_case("DolbyVision") {
                Some("DV")
            } else {
                Some("HDR")
            };
            if let Some(tag) = flag {
                if !record.hdr_flags.iter().any(|f| f == tag) {
                    record.hdr_flags.push(tag.to_owned());
                }
            }
        }
    }
    if record.audio_codec.is_none() {
        if let Some(a) = report.audio_tracks.first() {
            if !a.codec.is_empty() {
                record.audio_codec = Some(a.codec.clone());
            }
        }
    }
    for (present, tag) in [
        (report.has_audio_lang("vi"), "vi-dub"),
        (report.has_embedded_subtitle_lang("vi"), "vi-sub"),
        (report.has_embedded_subtitle_lang("en"), "en-sub"),
    ] {
        if present && !record.languages.iter().any(|l| l == tag) {
            record.languages.push(tag.to_owned());
        }
    }
}

fn choose_richer_parse<'a>(
    file_parse: &'a ParsedMedia,
    hint_parse: Option<&'a ParsedMedia>,
) -> &'a ParsedMedia {
    let Some(hint) = hint_parse else {
        return file_parse;
    };
    let file_has_q = file_parse.resolution.is_some() || file_parse.source.is_some();
    let hint_has_q = hint.resolution.is_some() || hint.source.is_some();
    if !file_has_q && hint_has_q {
        hint
    } else {
        file_parse
    }
}

/// Extracts `(season, Vec<episode>)` from a placed or scanned file path.
///
/// Supports single-episode (`S01E02`, `S01.E02`, `S01 - E02`), multi-episode
/// (`S01E01E02`, `S01E01+E02`, `S01E01-E03`, `S01E01-03`), `smart_parse` fallback,
/// parent `Season N` directory + `E02`, and single-episode [`Target`] fallback.
pub fn parse_episode_numbers(
    path: &str,
    fallback_target: Option<Target>,
) -> Option<(u32, Vec<u32>)> {
    let base = basename_of(path);
    if let Some(hit) = extract_sxxexx_claims(base) {
        return Some(hit);
    }
    // `smart_parse` defaults a bare episode to S01. Prefer real season evidence.
    let context = explicit_season_in_path(base)
        .or_else(|| extract_parent_season(path))
        .or(match fallback_target {
            Some(Target::Season { season } | Target::Episode { season, .. }) => Some(season),
            _ => None,
        });
    if let Some(season) = context {
        if let Some((explicit, episodes)) = parse_episode_coordinates(base) {
            return Some((explicit.unwrap_or(season), episodes));
        }
    }
    let parsed = smart_parse(base);
    if let Some(season) = context.or(parsed.season) {
        if let Some(ep) = parsed
            .episode
            .or_else(|| extract_bare_episode(base))
            .filter(|&e| e > 0)
        {
            return Some((season, vec![ep]));
        }
    }
    match fallback_target {
        Some(Target::Episode { season, episode }) if episode > 0 => Some((season, vec![episode])),
        _ => None,
    }
}

fn extract_sxxexx_claims(name: &str) -> Option<(u32, Vec<u32>)> {
    static RE: OnceLock<Option<Regex>> = OnceLock::new();
    let re = RE
        .get_or_init(|| {
            Regex::new(r"(?i)(?:^|[^A-Za-z0-9])S(\d{1,2})[ ._-]*E(\d{1,3})((?:[._+-]*E?\d{1,3})*)")
                .ok()
        })
        .as_ref()?;
    let caps = re.captures(name)?;
    let season: u32 = caps.get(1)?.as_str().parse().ok()?;
    let first_ep: u32 = caps.get(2)?.as_str().parse().ok()?;
    if first_ep == 0 {
        return None;
    }
    let tail = caps.get(3).map_or("", |m| m.as_str());
    let mut eps = expand_episode_tail(first_ep, tail);
    eps.retain(|&e| e > 0);
    eps.sort_unstable();
    eps.dedup();
    (!eps.is_empty()).then_some((season, eps))
}

fn expand_episode_tail(first_ep: u32, tail: &str) -> Vec<u32> {
    let trimmed = tail.trim_matches(|c: char| matches!(c, '.' | '_' | ' '));
    if trimmed.is_empty() {
        return vec![first_ep];
    }
    // Range form: `-E03` or `-03` (only when a single hyphen range is present).
    if let Some(rest) = trimmed.strip_prefix('-') {
        let digits = rest.strip_prefix(['e', 'E']).unwrap_or(rest);
        if !digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit()) {
            if let Ok(end_ep) = digits.parse::<u32>() {
                if end_ep >= first_ep && end_ep - first_ep < MAX_EPISODE_SPAN {
                    return (first_ep..=end_ep).collect();
                }
            }
        }
    }
    // Compound list form: `E02E03`, `+E02`, `-E02-E03`.
    static EP_TOKEN: OnceLock<Option<Regex>> = OnceLock::new();
    let mut list = vec![first_ep];
    if let Some(ep_re) = EP_TOKEN
        .get_or_init(|| Regex::new(r"(?i)[+._-]*E(\d{1,3})").ok())
        .as_ref()
    {
        for cap in ep_re.captures_iter(trimmed) {
            if let Some(num) = cap.get(1).and_then(|m| m.as_str().parse::<u32>().ok()) {
                list.push(num);
            }
        }
    }
    list
}

fn extract_parent_season(path: &str) -> Option<u32> {
    static SEASON_DIR: OnceLock<Option<Regex>> = OnceLock::new();
    let re = SEASON_DIR
        .get_or_init(|| Regex::new(r"(?i)^(?:season\s*|s)(\d{1,2})$").ok())
        .as_ref()?;
    Path::new(path)
        .parent()?
        .components()
        .rev()
        .find_map(|comp| {
            let s = comp.as_os_str().to_str()?;
            re.captures(s)?.get(1)?.as_str().parse().ok()
        })
}

fn extract_bare_episode(base: &str) -> Option<u32> {
    static BARE_EP: OnceLock<Option<Regex>> = OnceLock::new();
    let re = BARE_EP
        .get_or_init(|| {
            Regex::new(r"(?i)(?:^|[ ._-])(?:ep?|episode)[ ._-]*(\d{1,3})(?:[^0-9]|$)").ok()
        })
        .as_ref()?;
    re.captures(base)?.get(1)?.as_str().parse().ok()
}

pub(crate) fn basename_of(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

pub fn fold_title(title: &str) -> String {
    normalize_vietnamese(title)
        .chars()
        .filter(|c| c.is_alphanumeric() || c.is_whitespace())
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
#[path = "importer_tests.rs"]
mod tests;
