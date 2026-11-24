//! `GET /api/discovery/…`: browse media from metadata providers with library
//! state merged in (task M7-1).
//!
//! Session required. One mount only at `/api/discovery` (AUDIT R17).

use axum::{extract::State, Json};
use flasharr_core::domain::media::MediaKind;

use crate::http::{
    dto::discovery::{
        CollectionHeaderDto, ContentRatingDto, DiscoveryCalendarDto, DiscoveryDetailDto,
        DiscoveryEpisodeDto, DiscoveryItemDto, DiscoveryPageDto, DiscoverySeasonDetailDto,
        GenreDto, KeywordDto, MediaCollectionRefDto, ReleaseDateDto, SeasonDto, TvResolutionDto,
    },
    error::ApiError,
    extract::{ApiPath, ApiQuery},
    state::AppState,
};

/// Query parameters for list endpoints.
#[derive(Debug, Default, serde::Deserialize, ts_rs::TS)]
#[ts(export)]
pub struct DiscoveryListQuery {
    /// `movie` or `series`. Defaults to `movie`.
    #[serde(default = "default_kind")]
    pub kind: String,
    /// Page number, starting at 1.
    #[serde(default = "default_page")]
    pub page: u32,
}

/// Query parameters for search.
#[derive(Debug, Default, serde::Deserialize, ts_rs::TS)]
#[ts(export)]
pub struct SearchQuery {
    #[serde(default = "default_kind")]
    pub kind: String,
    /// The text to search for.
    #[serde(default)]
    pub q: String,
    #[serde(default = "default_page")]
    pub page: u32,
}

/// Query parameters for discover with filters.
#[derive(Debug, Default, serde::Deserialize, ts_rs::TS)]
#[ts(export)]
pub struct DiscoverFilterQuery {
    #[serde(default = "default_kind")]
    pub kind: String,
    /// Comma-separated genre ids.
    #[serde(default)]
    pub genres: String,
    /// Filter by year.
    #[serde(default)]
    pub year: Option<u16>,
    /// List name: `popular`, `trending`, `top_rated`, `upcoming`, `similar`,
    /// `recommended`, `collection`.
    #[serde(default = "default_list")]
    pub list: String,
    /// The TMDB id the list belongs to (required for `similar`, `recommended`
    /// and `collection`).
    #[serde(default)]
    pub source_id: Option<u32>,
    #[serde(default = "default_page")]
    pub page: u32,
}

/// Query parameters for calendar.
#[derive(Debug, Default, serde::Deserialize, ts_rs::TS)]
#[ts(export)]
pub struct CalendarQuery {
    /// Start date, milliseconds since epoch.
    #[serde(default)]
    pub from: Option<i64>,
    /// End date, milliseconds since epoch.
    #[serde(default)]
    pub to: Option<i64>,
}

fn default_kind() -> String {
    "movie".into()
}
fn default_page() -> u32 {
    1
}
fn default_list() -> String {
    "popular".into()
}

fn parse_kind(text: &str) -> Result<MediaKind, ApiError> {
    match text.trim().to_ascii_lowercase().as_str() {
        "movie" | "movies" => Ok(MediaKind::Movie),
        "series" | "tv" | "show" => Ok(MediaKind::Series),
        _ => Err(ApiError::bad_request("kind must be 'movie' or 'series'.")),
    }
}

/// `GET /api/discovery/trending`
pub async fn trending(
    State(state): State<AppState>,
    ApiQuery(query): ApiQuery<DiscoveryListQuery>,
) -> Result<Json<DiscoveryPageDto>, ApiError> {
    let kind = parse_kind(&query.kind)?;
    let svc = state.discovery()?;
    let page = svc.trending(kind, query.page.max(1)).await?;
    Ok(Json(to_page_dto(page)))
}

/// `GET /api/discovery/popular`
pub async fn popular(
    State(state): State<AppState>,
    ApiQuery(query): ApiQuery<DiscoveryListQuery>,
) -> Result<Json<DiscoveryPageDto>, ApiError> {
    let kind = parse_kind(&query.kind)?;
    let svc = state.discovery()?;
    let page = svc.popular(kind, query.page.max(1)).await?;
    Ok(Json(to_page_dto(page)))
}

/// `GET /api/discovery/discover`
pub async fn discover(
    State(state): State<AppState>,
    ApiQuery(query): ApiQuery<DiscoverFilterQuery>,
) -> Result<Json<DiscoveryPageDto>, ApiError> {
    let kind = parse_kind(&query.kind)?;
    let genre_ids = parse_genres(&query.genres);
    let dq = flasharr_core::ports::DiscoverQuery {
        kind,
        list: query.list,
        genre_ids,
        year: query.year,
        query: None,
        source_id: query.source_id,
        page: query.page.max(1),
    };
    let svc = state.discovery()?;
    let page = svc.discover(&dq).await?;
    Ok(Json(to_page_dto(page)))
}

/// `GET /api/discovery/search`
pub async fn search(
    State(state): State<AppState>,
    ApiQuery(query): ApiQuery<SearchQuery>,
) -> Result<Json<DiscoveryPageDto>, ApiError> {
    let kind = parse_kind(&query.kind)?;
    let svc = state.discovery()?;
    let page = svc.search(kind, &query.q, query.page.max(1)).await?;
    Ok(Json(to_page_dto(page)))
}

/// `GET /api/discovery/collection/:id`
pub async fn collection(
    State(state): State<AppState>,
    ApiPath(id): ApiPath<u32>,
) -> Result<Json<DiscoveryPageDto>, ApiError> {
    let svc = state.discovery()?;
    let page = svc.collection(id).await?;
    Ok(Json(to_page_dto(page)))
}

/// `GET /api/discovery/movie/:id`
pub async fn movie_detail(
    State(state): State<AppState>,
    ApiPath(id): ApiPath<u32>,
) -> Result<Json<DiscoveryDetailDto>, ApiError> {
    let media = flasharr_core::domain::media::MediaRef {
        kind: MediaKind::Movie,
        ids: flasharr_core::domain::media::ExternalIds {
            tmdb: Some(id),
            tvdb: None,
            imdb: None,
        },
        title: String::new(),
        year: None,
    };
    let svc = state.discovery()?;
    let (details, library, acquisition) = svc.movie_details(&media).await?;
    Ok(Json(detail_to_dto(details, library, acquisition)))
}

/// `GET /api/discovery/series/:id`
pub async fn series_detail(
    State(state): State<AppState>,
    ApiPath(id): ApiPath<u32>,
) -> Result<Json<DiscoveryDetailDto>, ApiError> {
    let media = flasharr_core::domain::media::MediaRef {
        kind: MediaKind::Series,
        ids: flasharr_core::domain::media::ExternalIds {
            tmdb: Some(id),
            tvdb: None,
            imdb: None,
        },
        title: String::new(),
        year: None,
    };
    let svc = state.discovery()?;
    let (details, library, acquisition) = svc.series_details(&media).await?;
    Ok(Json(detail_to_dto(details, library, acquisition)))
}

/// `GET /api/discovery/related/:kind/:id`
pub async fn related(
    State(state): State<AppState>,
    ApiPath((kind, id)): ApiPath<(String, u32)>,
) -> Result<Json<DiscoveryPageDto>, ApiError> {
    let media_kind = parse_kind(&kind)?;
    let media = flasharr_core::domain::media::MediaRef {
        kind: media_kind,
        ids: flasharr_core::domain::media::ExternalIds {
            tmdb: Some(id),
            tvdb: None,
            imdb: None,
        },
        title: String::new(),
        year: None,
    };
    let svc = state.discovery()?;
    let page = svc.related(&media, 1).await?;
    Ok(Json(to_page_dto(page)))
}

/// `GET /api/discovery/series/:id/season/:season` — one season and its
/// episodes (ADR 0016 §5). `:id` is a TMDB id, as in the series detail route.
pub async fn season_detail(
    State(state): State<AppState>,
    ApiPath((id, season)): ApiPath<(u32, u32)>,
) -> Result<Json<DiscoverySeasonDetailDto>, ApiError> {
    let media = flasharr_core::domain::media::MediaRef {
        kind: MediaKind::Series,
        ids: flasharr_core::domain::media::ExternalIds {
            tmdb: Some(id),
            tvdb: None,
            imdb: None,
        },
        title: String::new(),
        year: None,
    };
    let svc = state.discovery()?;
    let details = svc.season(&media, season).await?;
    Ok(Json(DiscoverySeasonDetailDto {
        season_number: details.season.number,
        name: details.season.name,
        overview: details.season.overview,
        poster_path: details.season.poster,
        episodes: details
            .episodes
            .into_iter()
            .map(|e| DiscoveryEpisodeDto {
                id: e.id,
                name: e.name,
                overview: e.overview,
                still_path: e.still_path,
                air_date: e.air_date,
                episode_number: e.episode_number,
                season_number: e.season_number,
                vote_average: e.vote_average,
            })
            .collect(),
    }))
}

/// `GET /api/discovery/tv/resolve/:id` — resolves a TV route id that may be
/// either a TMDB id or a TVDB id (ADR 0016 §4).
pub async fn resolve_tv(
    State(state): State<AppState>,
    ApiPath(id): ApiPath<u32>,
) -> Result<Json<TvResolutionDto>, ApiError> {
    let svc = state.discovery()?;
    let resolution = svc.resolve_tv(id).await?;
    Ok(Json(TvResolutionDto {
        canonical_tvdb_id: resolution.canonical_tvdb_id,
        legacy_tmdb_id: resolution.legacy_tmdb_id,
        is_canonical_tv_route: resolution.is_canonical_tv_route,
    }))
}

/// `GET /api/discovery/calendar`
pub async fn calendar(
    State(state): State<AppState>,
    ApiQuery(query): ApiQuery<CalendarQuery>,
) -> Result<Json<DiscoveryCalendarDto>, ApiError> {
    let svc = state.discovery()?;
    let now = flasharr_core::domain::time::Timestamp(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0),
    );
    let from = query
        .from
        .map(flasharr_core::domain::time::Timestamp)
        .unwrap_or(now);
    let to = query
        .to
        .map(flasharr_core::domain::time::Timestamp)
        .unwrap_or(flasharr_core::domain::time::Timestamp(
            from.millis() + 30 * 86_400_000,
        ));
    let items = svc.calendar(from, to).await?;
    Ok(Json(DiscoveryCalendarDto {
        items: items.into_iter().map(DiscoveryItemDto::from).collect(),
    }))
}

fn to_page_dto(
    page: flasharr_core::ports::Page<flasharr_core::app::discovery::DiscoveryItem>,
) -> DiscoveryPageDto {
    let header = page.header.map(|h| CollectionHeaderDto {
        name: h.name,
        overview: h.overview,
        poster_path: h.poster,
        backdrop_path: h.backdrop,
    });
    DiscoveryPageDto {
        items: page.items.into_iter().map(DiscoveryItemDto::from).collect(),
        page: page.page,
        total_pages: page.total_pages,
        header,
    }
}

fn detail_to_dto(
    details: flasharr_core::ports::MediaDetails,
    library: Option<flasharr_core::app::discovery::LibraryState>,
    acquisition: Option<flasharr_core::domain::acquisition::AcquisitionState>,
) -> DiscoveryDetailDto {
    use flasharr_core::domain::acquisition::AcquisitionState;
    let item = DiscoveryItemDto {
        tmdb_id: details.media.ids.tmdb,
        title: details.media.title,
        original_title: details.original_title,
        poster_path: details.poster,
        backdrop_path: details.backdrop,
        overview: details.overview,
        release_date: details.release_date,
        vote_average: details.vote_average,
        genre_ids: details.genre_ids,
        media_type: match details.media.kind {
            MediaKind::Movie => "movie".into(),
            MediaKind::Series => "series".into(),
        },
        library: library.map(crate::http::dto::discovery::LibraryStateDto::from),
        acquisition_state: acquisition.map(|s| {
            use AcquisitionState::*;
            match s {
                Queued => "queued",
                Resolving => "resolving",
                Downloading => "downloading",
                Placing => "placing",
                Importing => "importing",
                Completed => "completed",
                Paused => "paused",
                Waiting => "waiting",
                Failed => "failed",
                Cancelled => "cancelled",
            }
            .to_owned()
        }),
    };
    DiscoveryDetailDto {
        item,
        aliases: details.aliases,
        seasons: details
            .seasons
            .into_iter()
            .map(|s| SeasonDto {
                number: s.number,
                episode_count: s.episode_count,
                name: s.name,
                overview: s.overview,
                poster_path: s.poster,
                air_date: s.air_date,
            })
            .collect(),
        tagline: details.tagline,
        runtime: details.runtime,
        status: details.status,
        revenue: details.revenue,
        budget: details.budget,
        original_language: details.original_language,
        genres: details
            .genres
            .into_iter()
            .map(|g| GenreDto {
                id: g.id,
                name: g.name,
            })
            .collect(),
        keywords: details
            .keywords
            .into_iter()
            .map(|k| KeywordDto {
                id: k.id,
                name: k.name,
            })
            .collect(),
        belongs_to_collection: details
            .belongs_to_collection
            .map(|c| MediaCollectionRefDto {
                id: c.id,
                name: c.name,
                poster_path: c.poster,
                backdrop_path: c.backdrop,
            }),
        release_dates: details
            .release_dates
            .into_iter()
            .map(|r| ReleaseDateDto {
                country: r.country,
                date: r.date,
                kind: r.kind,
                certification: r.certification,
            })
            .collect(),
        content_ratings: details
            .content_ratings
            .into_iter()
            .map(|r| ContentRatingDto {
                country: r.country,
                rating: r.rating,
            })
            .collect(),
        number_of_seasons: details.number_of_seasons,
        number_of_episodes: details.number_of_episodes,
        episode_run_time: details.episode_run_time,
        imdb_id: details.media.ids.imdb,
        tvdb_id: details.media.ids.tvdb,
    }
}

fn parse_genres(text: &str) -> Vec<u32> {
    text.split(',')
        .filter_map(|s| s.trim().parse().ok())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::super::testing::call;
    use axum::http::{Method, StatusCode};

    #[tokio::test]
    async fn season_route_requires_session() {
        let (status, _) = call(Method::GET, "/api/discovery/series/1399/season/1").await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn resolve_tv_route_requires_session() {
        let (status, _) = call(Method::GET, "/api/discovery/tv/resolve/121361").await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }
}
