//! `GET /api/library/…`: what Sonarr and Radarr hold (task M5-5).
//!
//! Read-only, session required. Each list is served by
//! [`LibraryService`](flasharr_core::app::library::LibraryService), which reads
//! through `LibraryManager` with the manager's own short cache and marks each
//! row with the acquisition Flasharr has in flight for that title.

use std::collections::{BTreeMap, HashMap, HashSet};

use axum::{extract::State, Json};
use flasharr_core::{
    app::{
        embedded_arr::{
            expected_episode_relative_path, expected_movie_relative_path, CatalogBlocklistEntry,
            CatalogEpisode, CatalogFile, CatalogHistoryEntry, EmbeddedCatalogStore,
            HistoryEventType, WantedJob,
        },
        library::{ListKind, ListQuery},
    },
    domain::{time::Timestamp, CoreError},
    ports::LibraryKind,
};

use crate::http::{
    dto::library::{
        CalendarDto, EpisodeDto, LibraryFileDto, LibraryItemDto, LibraryListDto, MovieDetailDto,
        SeasonSummaryDto, SeriesDetailDto, TitleBlocklistItemDto, TitleHistoryItemDto,
        TitleWantedItemDto,
    },
    error::ApiError,
    extract::{ApiPath, ApiQuery},
    state::AppState,
};

/// Body of `GET /api/library/calendar`.
#[derive(Debug, Default, serde::Deserialize, ts_rs::TS)]
#[ts(export)]
pub struct CalendarQuery {
    /// First day, `YYYY-MM-DD` in UTC. Defaults to today.
    pub start: Option<String>,
    /// Last day, `YYYY-MM-DD` in UTC. Defaults to 30 days after `start`.
    pub end: Option<String>,
}

/// Every movie in Radarr, filtered and sorted by `query`.
pub async fn movies(
    State(state): State<AppState>,
    ApiQuery(query): ApiQuery<ListQuery>,
) -> Result<Json<LibraryListDto>, ApiError> {
    list(state, ListKind::Movies, query).await
}

/// Every series in Sonarr, filtered and sorted by `query`.
pub async fn series(
    State(state): State<AppState>,
    ApiQuery(query): ApiQuery<ListQuery>,
) -> Result<Json<LibraryListDto>, ApiError> {
    list(state, ListKind::Series, query).await
}

async fn list(
    state: AppState,
    kind: ListKind,
    query: ListQuery,
) -> Result<Json<LibraryListDto>, ApiError> {
    let query = query.non_empty().then_some(query);
    let rows = state.library()?.list(kind, query.as_ref()).await?;
    let items: Vec<LibraryItemDto> = rows.into_iter().map(LibraryItemDto::from).collect();
    Ok(Json(LibraryListDto {
        total: items.len() as u32,
        items,
    }))
}

/// One movie with its on-disk files, metadata details, and activity history.
pub async fn one_movie(
    State(state): State<AppState>,
    ApiPath(id): ApiPath<String>,
) -> Result<Json<MovieDetailDto>, ApiError> {
    let library_id = id
        .parse::<i64>()
        .map_err(|_| ApiError::from(CoreError::invalid("A movie id is a number.")))?;
    let row = state.library()?.movie(library_id).await?;
    let movie = LibraryItemDto::from(row);

    let Some(raw_repo) = &state.embedded_library else {
        return Ok(Json(MovieDetailDto {
            cutoff_met: movie.has_file,
            movie,
            quality_profile_id: None,
            root_folder_id: None,
            minimum_availability: "released".to_owned(),
            overview: None,
            imdb_id: None,
            files: Vec::new(),
            history: Vec::new(),
            blocklist: Vec::new(),
            wanted: Vec::new(),
        }));
    };
    let repo: &dyn EmbeddedCatalogStore = raw_repo.as_ref();

    let catalog_movie = repo.get_movie(library_id).await?;
    let raw_files = repo.list_files_for_movie(library_id).await?;
    let existing_rels: HashSet<(i64, String)> = raw_files
        .iter()
        .map(|f| (f.id, f.relative_path.clone()))
        .collect();
    let files = raw_files
        .into_iter()
        .map(|f| {
            let expected = catalog_movie
                .as_ref()
                .map(|m| expected_movie_relative_path(m, &f.absolute_path))
                .filter(|exp| {
                    !existing_rels
                        .iter()
                        .any(|(oid, orel)| *oid != f.id && orel == exp)
                });
            file_to_dto(f, expected, None, Vec::new())
        })
        .collect();

    let history = repo
        .list_history(LibraryKind::Radarr, 200)
        .await?
        .into_iter()
        .filter(|h| h.movie_id == Some(library_id))
        .map(history_to_dto)
        .collect();
    let blocklist = repo
        .list_blocklist(LibraryKind::Radarr)
        .await?
        .into_iter()
        .filter(|b| b.movie_id == Some(library_id))
        .map(blocklist_to_dto)
        .collect();
    let wanted = repo
        .list_wanted_jobs(Some(LibraryKind::Radarr))
        .await?
        .into_iter()
        .filter(|w| w.movie_id == Some(library_id))
        .map(wanted_to_dto)
        .collect();

    Ok(Json(MovieDetailDto {
        movie,
        quality_profile_id: catalog_movie.as_ref().map(|m| m.quality_profile_id),
        root_folder_id: catalog_movie.as_ref().map(|m| m.root_folder_id),
        cutoff_met: catalog_movie.as_ref().is_some_and(|m| m.cutoff_met),
        minimum_availability: catalog_movie
            .as_ref()
            .map(|m| m.minimum_availability.clone())
            .unwrap_or_else(|| "released".to_owned()),
        overview: catalog_movie.as_ref().and_then(|m| m.overview.clone()),
        imdb_id: catalog_movie.and_then(|m| m.imdb_id),
        files,
        history,
        blocklist,
        wanted,
    }))
}

/// One series with its episodes, files, season rollups, and activity history.
pub async fn one_series(
    State(state): State<AppState>,
    ApiPath(id): ApiPath<String>,
) -> Result<Json<SeriesDetailDto>, ApiError> {
    let library_id = id
        .parse::<i64>()
        .map_err(|_| ApiError::from(CoreError::invalid("A series id is a number.")))?;
    let (row, raw_episodes) = state.library()?.series(library_id).await?;
    let series = LibraryItemDto::from(row);
    let mut episodes: Vec<EpisodeDto> = raw_episodes.into_iter().map(EpisodeDto::from).collect();

    let Some(raw_repo) = &state.embedded_library else {
        return Ok(Json(SeriesDetailDto {
            series,
            episodes,
            quality_profile_id: None,
            root_folder_id: None,
            season_folder: None,
            series_type: None,
            network: None,
            overview: None,
            imdb_id: None,
            seasons: None,
            files: None,
            history: None,
            blocklist: None,
            wanted: None,
        }));
    };
    let repo: &dyn EmbeddedCatalogStore = raw_repo.as_ref();

    let catalog_series = repo.get_series(library_id).await?;
    let catalog_seasons = repo.list_seasons(library_id).await?;
    let catalog_episodes = repo.list_episodes(library_id).await?;
    let raw_files = repo.list_files_for_series(library_id).await?;

    let file_meta: HashMap<i64, (String, i64)> = raw_files
        .iter()
        .map(|f| (f.id, (f.quality_name.clone(), f.size_bytes)))
        .collect();
    for ep in &mut episodes {
        if let Some((q, sz)) = ep.file_id.and_then(|fid| file_meta.get(&fid)) {
            ep.quality_name = Some(q.clone());
            ep.size_bytes = Some(*sz);
        }
    }

    let mut covered_by_file: HashMap<i64, Vec<&CatalogEpisode>> = HashMap::new();
    for ep in &catalog_episodes {
        if let Some(fid) = ep.file_id {
            covered_by_file.entry(fid).or_default().push(ep);
        }
    }

    let seasons = build_season_summaries(
        &catalog_seasons,
        &catalog_episodes,
        &file_meta,
        series.monitored,
    );

    let existing_rels: HashSet<(i64, String)> = raw_files
        .iter()
        .map(|f| (f.id, f.relative_path.clone()))
        .collect();
    let files = raw_files
        .into_iter()
        .map(|f| {
            let covered = covered_by_file.get(&f.id);
            let season = covered.and_then(|eps| eps.first().map(|e| e.season_number));
            let mut ep_nums: Vec<u32> = covered
                .map(|eps| eps.iter().map(|e| e.episode_number).collect())
                .unwrap_or_default();
            ep_nums.sort_unstable();
            ep_nums.dedup();
            let expected = match (catalog_series.as_ref(), covered) {
                (Some(s), Some(eps)) if !eps.is_empty() => {
                    Some(expected_episode_relative_path(s, eps, &f.absolute_path))
                }
                _ => None,
            }
            .filter(|exp| {
                !existing_rels
                    .iter()
                    .any(|(oid, orel)| *oid != f.id && orel == exp)
            });
            file_to_dto(f, expected, season, ep_nums)
        })
        .collect();

    let history = repo
        .list_history(LibraryKind::Sonarr, 200)
        .await?
        .into_iter()
        .filter(|h| h.series_id == Some(library_id))
        .map(history_to_dto)
        .collect();
    let blocklist = repo
        .list_blocklist(LibraryKind::Sonarr)
        .await?
        .into_iter()
        .filter(|b| b.series_id == Some(library_id))
        .map(blocklist_to_dto)
        .collect();
    let wanted = repo
        .list_wanted_jobs(Some(LibraryKind::Sonarr))
        .await?
        .into_iter()
        .filter(|w| w.series_id == Some(library_id))
        .map(wanted_to_dto)
        .collect();

    Ok(Json(SeriesDetailDto {
        series,
        episodes,
        quality_profile_id: catalog_series.as_ref().map(|s| s.quality_profile_id),
        root_folder_id: catalog_series.as_ref().map(|s| s.root_folder_id),
        season_folder: catalog_series.as_ref().map(|s| s.season_folder),
        series_type: catalog_series.as_ref().map(|s| s.series_type.clone()),
        network: catalog_series.as_ref().and_then(|s| s.network.clone()),
        overview: catalog_series.as_ref().and_then(|s| s.overview.clone()),
        imdb_id: catalog_series.and_then(|s| s.imdb_id),
        seasons: Some(seasons),
        files: Some(files),
        history: Some(history),
        blocklist: Some(blocklist),
        wanted: Some(wanted),
    }))
}

fn build_season_summaries(
    catalog_seasons: &[flasharr_core::app::embedded_arr::CatalogSeason],
    catalog_episodes: &[CatalogEpisode],
    file_meta: &HashMap<i64, (String, i64)>,
    series_monitored: bool,
) -> Vec<SeasonSummaryDto> {
    let monitored_by_season: HashMap<u32, bool> = catalog_seasons
        .iter()
        .map(|s| (s.season_number, s.monitored))
        .collect();
    let mut by_season: BTreeMap<u32, (u32, u32, i64, HashSet<i64>)> = BTreeMap::new();
    for s in catalog_seasons {
        by_season
            .entry(s.season_number)
            .or_insert_with(|| (0, 0, 0, HashSet::new()));
    }
    for ep in catalog_episodes {
        let entry = by_season
            .entry(ep.season_number)
            .or_insert_with(|| (0, 0, 0, HashSet::new()));
        entry.0 += 1;
        if ep.has_file {
            entry.1 += 1;
        }
        if let Some(fid) = ep.file_id {
            if entry.3.insert(fid) {
                if let Some((_, sz)) = file_meta.get(&fid) {
                    entry.2 += *sz;
                }
            }
        }
    }
    by_season
        .into_iter()
        .map(
            |(season_number, (episode_count, episode_file_count, size_on_disk, _))| {
                SeasonSummaryDto {
                    season_number,
                    monitored: monitored_by_season
                        .get(&season_number)
                        .copied()
                        .unwrap_or(series_monitored),
                    episode_count,
                    episode_file_count,
                    size_on_disk,
                }
            },
        )
        .collect()
}

fn file_to_dto(
    f: CatalogFile,
    expected_relative_path: Option<String>,
    season: Option<u32>,
    episodes: Vec<u32>,
) -> LibraryFileDto {
    let needs_rename = expected_relative_path
        .as_deref()
        .is_some_and(|exp| exp != f.relative_path);
    LibraryFileDto {
        id: f.id,
        relative_path: f.relative_path,
        absolute_path: f.absolute_path,
        expected_relative_path,
        needs_rename,
        size_bytes: f.size_bytes,
        quality_name: f.quality_name,
        quality_score: f.quality_score,
        custom_format_score: f.custom_format_score,
        resolution: f.resolution,
        source: f.source,
        video_codec: f.video_codec,
        audio_codec: f.audio_codec,
        hdr_flags: f.hdr_flags,
        languages: f.languages,
        release_group: f.release_group,
        original_release: f.original_release,
        placed_kind: f.placed_kind,
        imported_at: f.imported_at,
        season,
        episodes,
    }
}

fn history_to_dto(h: CatalogHistoryEntry) -> TitleHistoryItemDto {
    TitleHistoryItemDto {
        id: h.id,
        event_type: h.event_type.as_str().to_owned(),
        release_title: h.release_title,
        quality_name: h.quality_name,
        score: h.score,
        season_number: h.season_number,
        episode_number: h.episode_number,
        file_path: h.file_path,
        message: h.message,
        failed: h.event_type == HistoryEventType::Failed,
        created_at: h.created_at,
    }
}

fn blocklist_to_dto(b: CatalogBlocklistEntry) -> TitleBlocklistItemDto {
    TitleBlocklistItemDto {
        id: b.id,
        release_title: b.release_title,
        quality_name: b.quality_name,
        reason: b.reason,
        created_at: b.created_at,
    }
}

fn wanted_to_dto(w: WantedJob) -> TitleWantedItemDto {
    TitleWantedItemDto {
        id: w.id,
        target_key: w.target_key,
        season_number: w.season_number,
        episode_number: w.episode_number,
        reason: w.reason.as_str().to_owned(),
        state: w.state.as_str().to_owned(),
        last_searched_at: w.last_searched_at,
        hold_until_ms: w.hold_until_ms,
        last_error: w.last_error,
    }
}

/// What airs or releases in the window, from both managers.
pub async fn calendar(
    State(state): State<AppState>,
    ApiQuery(query): ApiQuery<CalendarQuery>,
) -> Result<Json<CalendarDto>, ApiError> {
    let library = state.library()?;
    let today = library.now();
    let start = match &query.start {
        Some(text) => parse_day(text)?,
        None => midnight_of(today),
    };
    let end = match &query.end {
        Some(text) => parse_day(text)?,
        None => Timestamp(start.millis() + 30 * 86_400_000),
    };
    let rows = library.calendar(start, end).await?;
    Ok(Json(CalendarDto {
        items: rows.into_iter().map(LibraryItemDto::from).collect(),
    }))
}

/// `YYYY-MM-DD` as midnight UTC.
fn parse_day(text: &str) -> Result<Timestamp, ApiError> {
    parse_iso_day(text.trim())
        .map(midnight_of)
        .ok_or_else(|| ApiError::from(CoreError::invalid("A date is written YYYY-MM-DD.")))
}

fn parse_iso_day(value: &str) -> Option<Timestamp> {
    let date = value.get(..10)?;
    if value.len() > 10 && !value.get(10..)?.starts_with(['T', ' ']) {
        return None;
    }
    let mut parts = date.split('-');
    let year: i64 = parts.next()?.parse().ok()?;
    let month: i64 = parts.next()?.parse().ok()?;
    let day: i64 = parts.next()?.parse().ok()?;
    if parts.next().is_some() || !(1..=12).contains(&month) {
        return None;
    }
    let is_leap = (year % 4 == 0 && year % 100 != 0) || (year % 400 == 0);
    let max_day = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if is_leap => 29,
        2 => 28,
        _ => return None,
    };
    if !(1..=max_day).contains(&day) {
        return None;
    }
    Some(Timestamp(days_from_civil(year, month, day) * 86_400_000))
}

/// Howard Hinnant's `days_from_civil`: days since 1970-01-01.
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = if year >= 0 { year } else { year - 399 } / 400;
    let year_of_era = year - era * 400;
    let shifted_month = (month + 9) % 12;
    let day_of_year = (153 * shifted_month + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

/// The start of the UTC day a timestamp falls in.
fn midnight_of(at: Timestamp) -> Timestamp {
    Timestamp(at.millis().div_euclid(86_400_000) * 86_400_000)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bad_date_is_refused() {
        assert!(parse_day("tomorrow").is_err());
        assert!(parse_day("2020-13-01").is_err());
    }

    #[test]
    fn a_day_is_midnight_utc() {
        assert_eq!(parse_day("2024-02-29").unwrap().millis(), 1_709_164_800_000);
    }
}
