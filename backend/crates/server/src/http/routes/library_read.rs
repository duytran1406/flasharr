//! `GET /api/library/…`: what Sonarr and Radarr hold (task M5-5).
//!
//! Read-only, session required. Each list is served by
//! [`LibraryService`](flasharr_core::app::library::LibraryService), which reads
//! through `LibraryManager` with the manager's own short cache and marks each
//! row with the acquisition Flasharr has in flight for that title.
//!
//! The hook that tells Flasharr an import happened is in [`super::library`].

use axum::{extract::State, Json};
use flasharr_core::{
    app::library::{ListKind, ListQuery},
    domain::{time::Timestamp, CoreError},
};

use crate::http::{
    dto::library::{CalendarDto, EpisodeDto, LibraryItemDto, LibraryListDto, SeriesDetailDto},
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

/// One series with its episodes.
pub async fn one_series(
    State(state): State<AppState>,
    ApiPath(id): ApiPath<String>,
) -> Result<Json<SeriesDetailDto>, ApiError> {
    let library_id = id
        .parse::<i64>()
        .map_err(|_| ApiError::from(CoreError::invalid("A series id is a number.")))?;
    let (row, episodes) = state.library()?.series(library_id).await?;
    Ok(Json(SeriesDetailDto {
        series: LibraryItemDto::from(row),
        episodes: episodes.into_iter().map(EpisodeDto::from).collect(),
    }))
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
    flasharr_providers::arr::dates::parse_rfc3339(text.trim())
        .map(midnight_of)
        .ok_or_else(|| ApiError::from(CoreError::invalid("A date is written YYYY-MM-DD.")))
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
