//! 5-scope catalog expansion (`movie`, `episode`, `season`, `series`, `collection`).
//!
//! Strictly separates `library_movie_id` / `library_series_id` / `library_file_id`
//! from external IDs (`tmdb_id`, `tvdb_id`) and episode numbering (`season_number`,
//! `episode_number`). Synthetic disk-scan external IDs are filtered out.

use std::collections::BTreeMap;

use super::models::{DubbingScope, ExpandedDubbingItem, ExpandedDubbingScope, ProbedTrackSummary};
use crate::{
    app::embedded_arr::{
        real_external_id, CatalogEpisode, CatalogFile, CatalogMovie, CatalogSeries,
        EmbeddedCatalogStore,
    },
    domain::{media_probe::MediaProbeReport, CoreError},
};

/// Expands a handover scope reference against [`EmbeddedCatalogStore`].
pub async fn expand_scope(
    catalog: &dyn EmbeddedCatalogStore,
    scope: DubbingScope,
    scope_ref: &str,
) -> Result<ExpandedDubbingScope, CoreError> {
    let trimmed = scope_ref.trim();
    if trimmed.is_empty() {
        return Err(CoreError::invalid("scope_ref must not be empty."));
    }
    match scope {
        DubbingScope::Movie => expand_movie(catalog, trimmed).await,
        DubbingScope::Episode => expand_episode(catalog, trimmed).await,
        DubbingScope::Season => expand_season(catalog, trimmed).await,
        DubbingScope::Series => expand_series(catalog, trimmed).await,
        DubbingScope::Collection => expand_collection(catalog, trimmed).await,
    }
}

async fn expand_movie(
    catalog: &dyn EmbeddedCatalogStore,
    scope_ref: &str,
) -> Result<ExpandedDubbingScope, CoreError> {
    let movie_id = parse_prefixed_i64(scope_ref, "movie:")?;
    let movie = catalog
        .get_movie(movie_id)
        .await?
        .ok_or_else(|| CoreError::not_found(format!("Movie {movie_id} not found.")))?;
    let files = catalog.list_files_for_movie(movie.id).await?;
    let items = files
        .into_iter()
        .map(|file| movie_item(&movie, &file))
        .collect();
    Ok(ExpandedDubbingScope {
        scope: DubbingScope::Movie,
        scope_ref: scope_ref.to_owned(),
        title: movie.title,
        items,
    })
}

async fn expand_episode(
    catalog: &dyn EmbeddedCatalogStore,
    scope_ref: &str,
) -> Result<ExpandedDubbingScope, CoreError> {
    if let Some(raw_file_id) = scope_ref.strip_prefix("ep:") {
        let file_id = parse_positive_i64(raw_file_id, scope_ref)?;
        return expand_episode_by_file(catalog, scope_ref, file_id).await;
    }
    let (series_id, season_number, episode_number) = parse_series_season_episode(scope_ref)?;
    let series = load_series(catalog, series_id).await?;
    let episodes = catalog.list_episodes(series.id).await?;
    let episode = episodes
        .into_iter()
        .find(|ep| ep.season_number == season_number && ep.episode_number == episode_number)
        .ok_or_else(|| {
            CoreError::not_found(format!(
                "Episode S{season_number:02}E{episode_number:02} not found for series {series_id}."
            ))
        })?;
    let file_id = episode.file_id.ok_or_else(|| {
        CoreError::not_found(format!(
            "Episode S{season_number:02}E{episode_number:02} has no file on disk."
        ))
    })?;
    let file = load_file(catalog, file_id).await?;
    Ok(ExpandedDubbingScope {
        scope: DubbingScope::Episode,
        scope_ref: scope_ref.to_owned(),
        title: format!(
            "{} — S{:02}E{:02}",
            series.title, episode.season_number, episode.episode_number
        ),
        items: vec![episode_item(&series, &episode, &file)],
    })
}

async fn expand_episode_by_file(
    catalog: &dyn EmbeddedCatalogStore,
    scope_ref: &str,
    file_id: i64,
) -> Result<ExpandedDubbingScope, CoreError> {
    let file = load_file(catalog, file_id).await?;
    let series_id = file
        .series_id
        .ok_or_else(|| CoreError::invalid(format!("File {file_id} does not belong to a series.")))?;
    let series = load_series(catalog, series_id).await?;
    let episodes = catalog.list_episodes(series.id).await?;
    let episode = episodes
        .into_iter()
        .find(|ep| ep.file_id == Some(file_id))
        .ok_or_else(|| {
            CoreError::not_found(format!(
                "No episode linked to file {file_id} in series {series_id}."
            ))
        })?;
    Ok(ExpandedDubbingScope {
        scope: DubbingScope::Episode,
        scope_ref: scope_ref.to_owned(),
        title: format!(
            "{} — S{:02}E{:02}",
            series.title, episode.season_number, episode.episode_number
        ),
        items: vec![episode_item(&series, &episode, &file)],
    })
}

async fn expand_season(
    catalog: &dyn EmbeddedCatalogStore,
    scope_ref: &str,
) -> Result<ExpandedDubbingScope, CoreError> {
    let (series_id, season_number) = parse_series_season(scope_ref)?;
    let series = load_series(catalog, series_id).await?;
    let mut episodes: Vec<CatalogEpisode> = catalog
        .list_episodes(series.id)
        .await?
        .into_iter()
        .filter(|ep| ep.season_number == season_number && ep.file_id.is_some())
        .collect();
    episodes.sort_by_key(|ep| ep.episode_number);
    let files_by_id = load_series_file_map(catalog, series.id).await?;
    let items = build_episode_items(&series, &episodes, &files_by_id);
    Ok(ExpandedDubbingScope {
        scope: DubbingScope::Season,
        scope_ref: scope_ref.to_owned(),
        title: format!("{} — Season {season_number:02}", series.title),
        items,
    })
}

async fn expand_series(
    catalog: &dyn EmbeddedCatalogStore,
    scope_ref: &str,
) -> Result<ExpandedDubbingScope, CoreError> {
    let series_id = parse_prefixed_i64(scope_ref, "tv:")?;
    let series = load_series(catalog, series_id).await?;
    let mut episodes: Vec<CatalogEpisode> = catalog
        .list_episodes(series.id)
        .await?
        .into_iter()
        .filter(|ep| ep.file_id.is_some())
        .collect();
    episodes.sort_by_key(|ep| (ep.season_number, ep.episode_number));
    let files_by_id = load_series_file_map(catalog, series.id).await?;
    let items = build_episode_items(&series, &episodes, &files_by_id);
    Ok(ExpandedDubbingScope {
        scope: DubbingScope::Series,
        scope_ref: scope_ref.to_owned(),
        title: series.title,
        items,
    })
}

async fn expand_collection(
    catalog: &dyn EmbeddedCatalogStore,
    scope_ref: &str,
) -> Result<ExpandedDubbingScope, CoreError> {
    let col_id = parse_prefixed_i64(scope_ref, "col:")?;
    let collections = catalog.list_collections().await?;
    let collection = collections
        .into_iter()
        .find(|c| c.id == col_id || u32::try_from(col_id).is_ok_and(|t| c.tmdb_id == t))
        .ok_or_else(|| CoreError::not_found(format!("Collection {col_id} not found.")))?;
    let mut movie_ids = collection.movie_ids;
    movie_ids.sort_unstable();
    movie_ids.dedup();
    let mut items = Vec::new();
    for movie_id in movie_ids {
        let Some(movie) = catalog.get_movie(movie_id).await? else {
            continue;
        };
        let files = catalog.list_files_for_movie(movie.id).await?;
        items.extend(files.into_iter().map(|file| movie_item(&movie, &file)));
    }
    Ok(ExpandedDubbingScope {
        scope: DubbingScope::Collection,
        scope_ref: scope_ref.to_owned(),
        title: collection.title,
        items,
    })
}

fn normalize_imdb_id(raw: Option<&str>) -> Option<String> {
    raw.map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

fn movie_item(movie: &CatalogMovie, file: &CatalogFile) -> ExpandedDubbingItem {
    let (audio_tracks, subtitle_tracks) = parse_tracks(&file.probed_json);
    ExpandedDubbingItem {
        library_movie_id: Some(movie.id),
        library_series_id: None,
        library_file_id: file.id,
        tmdb_id: real_external_id(Some(movie.tmdb_id)),
        tvdb_id: None,
        imdb_id: normalize_imdb_id(movie.imdb_id.as_deref()),
        season_number: None,
        episode_number: None,
        canonical_path: file.absolute_path.clone(),
        label: movie.title.clone(),
        media_type: "movie".to_owned(),
        audio_tracks,
        subtitle_tracks,
    }
}

fn episode_item(
    series: &CatalogSeries,
    episode: &CatalogEpisode,
    file: &CatalogFile,
) -> ExpandedDubbingItem {
    let (audio_tracks, subtitle_tracks) = parse_tracks(&file.probed_json);
    ExpandedDubbingItem {
        library_movie_id: None,
        library_series_id: Some(series.id),
        library_file_id: file.id,
        tmdb_id: real_external_id(series.tmdb_id),
        tvdb_id: real_external_id(Some(series.tvdb_id)),
        imdb_id: normalize_imdb_id(series.imdb_id.as_deref()),
        season_number: Some(episode.season_number),
        episode_number: Some(episode.episode_number),
        canonical_path: file.absolute_path.clone(),
        label: format!("S{:02}E{:02}", episode.season_number, episode.episode_number),
        media_type: "episode".to_owned(),
        audio_tracks,
        subtitle_tracks,
    }
}

fn build_episode_items(
    series: &CatalogSeries,
    episodes: &[CatalogEpisode],
    files_by_id: &BTreeMap<i64, CatalogFile>,
) -> Vec<ExpandedDubbingItem> {
    episodes
        .iter()
        .filter_map(|ep| {
            let file = ep.file_id.and_then(|id| files_by_id.get(&id))?;
            Some(episode_item(series, ep, file))
        })
        .collect()
}

fn parse_tracks(probed_json: &str) -> (Vec<ProbedTrackSummary>, Vec<ProbedTrackSummary>) {
    let trimmed = probed_json.trim();
    if trimmed.is_empty() || trimmed == "{}" {
        return (Vec::new(), Vec::new());
    }
    let Ok(report) = serde_json::from_str::<MediaProbeReport>(trimmed) else {
        return (Vec::new(), Vec::new());
    };
    let audio = report
        .audio_tracks
        .into_iter()
        .enumerate()
        .map(|(idx, track)| ProbedTrackSummary {
            index: u32::try_from(idx).unwrap_or(0),
            codec: track.codec,
            language: track.language,
            title: track.title,
        })
        .collect();
    let subtitles = report
        .subtitle_tracks
        .into_iter()
        .enumerate()
        .map(|(idx, track)| ProbedTrackSummary {
            index: u32::try_from(idx).unwrap_or(0),
            codec: track.codec,
            language: track.language,
            title: track.title,
        })
        .collect();
    (audio, subtitles)
}

async fn load_series(
    catalog: &dyn EmbeddedCatalogStore,
    series_id: i64,
) -> Result<CatalogSeries, CoreError> {
    catalog
        .get_series(series_id)
        .await?
        .ok_or_else(|| CoreError::not_found(format!("Series {series_id} not found.")))
}

async fn load_file(
    catalog: &dyn EmbeddedCatalogStore,
    file_id: i64,
) -> Result<CatalogFile, CoreError> {
    catalog
        .get_file(file_id)
        .await?
        .ok_or_else(|| CoreError::not_found(format!("File {file_id} not found.")))
}

async fn load_series_file_map(
    catalog: &dyn EmbeddedCatalogStore,
    series_id: i64,
) -> Result<BTreeMap<i64, CatalogFile>, CoreError> {
    let files = catalog.list_files_for_series(series_id).await?;
    Ok(files.into_iter().map(|f| (f.id, f)).collect())
}

fn parse_prefixed_i64(scope_ref: &str, prefix: &str) -> Result<i64, CoreError> {
    let raw = scope_ref
        .strip_prefix(prefix)
        .ok_or_else(|| CoreError::invalid(format!("Invalid scope_ref '{scope_ref}'; expected '{prefix}<id>'.")))?;
    parse_positive_i64(raw, scope_ref)
}

fn parse_positive_i64(raw: &str, scope_ref: &str) -> Result<i64, CoreError> {
    let id = raw
        .parse::<i64>()
        .map_err(|_| CoreError::invalid(format!("Invalid numeric id in scope_ref '{scope_ref}'.")))?;
    if id <= 0 {
        return Err(CoreError::invalid(format!(
            "Id must be positive in scope_ref '{scope_ref}'."
        )));
    }
    Ok(id)
}

fn parse_series_season(scope_ref: &str) -> Result<(i64, u32), CoreError> {
    let parts: Vec<&str> = scope_ref.split(':').collect();
    if parts.len() != 3 || parts[0] != "tv" {
        return Err(CoreError::invalid(format!(
            "Invalid season scope_ref '{scope_ref}'; expected 'tv:<series_id>:s<NN>'."
        )));
    }
    let series_id = parse_positive_i64(parts[1], scope_ref)?;
    let season_raw = parts[2]
        .strip_prefix('s')
        .or_else(|| parts[2].strip_prefix('S'))
        .ok_or_else(|| CoreError::invalid(format!("Invalid season segment in '{scope_ref}'.")))?;
    let season = season_raw
        .parse::<u32>()
        .map_err(|_| CoreError::invalid(format!("Invalid season number in '{scope_ref}'.")))?;
    Ok((series_id, season))
}

fn parse_series_season_episode(scope_ref: &str) -> Result<(i64, u32, u32), CoreError> {
    let parts: Vec<&str> = scope_ref.split(':').collect();
    if parts.len() != 3 || parts[0] != "tv" {
        return Err(CoreError::invalid(format!(
            "Invalid episode scope_ref '{scope_ref}'; expected 'ep:<file_id>' or 'tv:<series_id>:s<NN>e<MM>'."
        )));
    }
    let series_id = parse_positive_i64(parts[1], scope_ref)?;
    let tail = parts[2].to_ascii_lowercase();
    let Some(rest) = tail.strip_prefix('s') else {
        return Err(CoreError::invalid(format!(
            "Invalid episode segment in '{scope_ref}'."
        )));
    };
    let Some((season_raw, ep_raw)) = rest.split_once('e') else {
        return Err(CoreError::invalid(format!(
            "Invalid episode segment in '{scope_ref}'."
        )));
    };
    let season = season_raw
        .parse::<u32>()
        .map_err(|_| CoreError::invalid(format!("Invalid season number in '{scope_ref}'.")))?;
    let episode = ep_raw
        .parse::<u32>()
        .map_err(|_| CoreError::invalid(format!("Invalid episode number in '{scope_ref}'.")))?;
    Ok((series_id, season, episode))
}
