//! `GET /api/discovery/…`: browse media from metadata providers with library
//! state merged in (task M7-1).
//!
//! Session required. One mount only at `/api/discovery` (AUDIT R17).

use axum::{
    extract::State,
    http::{header, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use flasharr_core::domain::media::MediaKind;

use crate::http::{
    auth_layer::CALENDAR_ICS_PURPOSE,
    dto::discovery::{
        CalendarFeedTokenDto, CollectionHeaderDto, ContentRatingDto, DiscoveryCalendarDto,
        DiscoveryDetailDto, DiscoveryEpisodeDto, DiscoveryItemDto, DiscoveryPageDto,
        DiscoverySeasonDetailDto, GenreDto, KeywordDto, MediaCollectionRefDto, MediaCreditsDto,
        ReleaseDateDto,
        SeasonDto, TrailerDto, TvResolutionDto,
    },
    error::{ApiError, ErrorCode},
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
    /// Inclusive start year filter (ADR 0020 P0.6).
    #[serde(default)]
    pub year_from: Option<u16>,
    /// Inclusive end year filter (ADR 0020 P0.6).
    #[serde(default)]
    pub year_to: Option<u16>,
    /// Minimum TMDB rating (`0.0`..`10.0`, ADR 0020 P0.6).
    #[serde(default)]
    pub min_rating: Option<f32>,
    /// Comma- or pipe-separated TMDB watch-provider IDs (`8` Netflix, `350` Apple TV+, etc.).
    #[serde(default)]
    pub watch_providers: String,
    /// Watch-provider ISO-3166-1 country region (defaults to `"US"` when providers set).
    #[serde(default)]
    pub watch_region: Option<String>,
    /// Origin country ISO-3166-1 alpha-2 filter (`KR`, `JP`, `VN`, `US`, `GB`, etc.).
    #[serde(default)]
    pub origin_country: Option<String>,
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
    let watch_providers = parse_u32_list(&query.watch_providers);
    let min_rating_tenths = query
        .min_rating
        .filter(|r| r.is_finite() && *r > 0.0)
        .map(|r| (r.clamp(0.0, 10.0) * 10.0).round() as u8);
    let dq = flasharr_core::ports::DiscoverQuery {
        kind,
        list: query.list,
        genre_ids,
        year: query.year,
        query: None,
        source_id: query.source_id,
        page: query.page.max(1),
        watch_providers,
        watch_region: query.watch_region.filter(|s| !s.trim().is_empty()),
        origin_country: query.origin_country.filter(|s| !s.trim().is_empty()),
        year_from: query.year_from,
        year_to: query.year_to,
        min_rating_tenths,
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
    let trailer_key = svc
        .trailer(&media)
        .await
        .ok()
        .flatten()
        .map(|v| v.youtube_key);
    let (watch_provider_ids, origin_countries) = svc
        .distribution_meta(&details.media)
        .await
        .unwrap_or_default();
    Ok(Json(detail_to_dto(
        details,
        library,
        acquisition,
        trailer_key,
        origin_countries,
        watch_provider_ids,
    )))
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
    let trailer_key = svc
        .trailer(&details.media)
        .await
        .ok()
        .flatten()
        .map(|v| v.youtube_key);
    let (watch_provider_ids, origin_countries) = svc
        .distribution_meta(&details.media)
        .await
        .unwrap_or_default();
    Ok(Json(detail_to_dto(
        details,
        library,
        acquisition,
        trailer_key,
        origin_countries,
        watch_provider_ids,
    )))
}

/// `GET /api/discovery/trailer/:kind/:id` — cached YouTube trailer key for hover & hero previews (ADR 0020 P0.6).
pub async fn trailer(
    State(state): State<AppState>,
    ApiPath((raw_kind, id)): ApiPath<(String, u32)>,
) -> Result<Json<TrailerDto>, ApiError> {
    let kind = parse_kind(&raw_kind)?;
    let media = flasharr_core::domain::media::MediaRef {
        kind,
        ids: flasharr_core::domain::media::ExternalIds {
            tmdb: Some(id),
            tvdb: None,
            imdb: None,
        },
        title: String::new(),
        year: None,
    };
    let svc = state.discovery()?;
    match svc.trailer(&media).await? {
        Some(video) => Ok(Json(TrailerDto {
            youtube_key: Some(video.youtube_key),
            name: Some(video.name),
            official: video.official,
        })),
        None => Ok(Json(TrailerDto {
            youtube_key: None,
            name: None,
            official: false,
        })),
    }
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

/// `GET /api/discovery/movie/:id/credits`
pub async fn movie_credits(
    State(state): State<AppState>,
    ApiPath(id): ApiPath<u32>,
) -> Result<Json<MediaCreditsDto>, ApiError> {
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
    let credits = svc.movie_credits(&media).await?;
    Ok(Json(MediaCreditsDto::from(credits)))
}

/// Optional query parameters for credits endpoints.
#[derive(Debug, Default, serde::Deserialize)]
pub struct CreditsQuery {
    pub tvdb_id: Option<u32>,
}

/// `GET /api/discovery/series/:id/season/:season/credits`
pub async fn season_credits(
    State(state): State<AppState>,
    ApiPath((id, season)): ApiPath<(u32, u32)>,
    ApiQuery(query): ApiQuery<CreditsQuery>,
) -> Result<Json<MediaCreditsDto>, ApiError> {
    let media = flasharr_core::domain::media::MediaRef {
        kind: MediaKind::Series,
        ids: flasharr_core::domain::media::ExternalIds {
            tmdb: Some(id),
            tvdb: query.tvdb_id,
            imdb: None,
        },
        title: String::new(),
        year: None,
    };
    let svc = state.discovery()?;
    let credits = svc.season_credits(&media, season).await?;
    Ok(Json(MediaCreditsDto::from(credits)))
}

/// `GET /api/discovery/series/:id/season/:season/episode/:episode/credits`
pub async fn episode_credits(
    State(state): State<AppState>,
    ApiPath((id, season, episode)): ApiPath<(u32, u32, u32)>,
    ApiQuery(query): ApiQuery<CreditsQuery>,
) -> Result<Json<MediaCreditsDto>, ApiError> {
    let media = flasharr_core::domain::media::MediaRef {
        kind: MediaKind::Series,
        ids: flasharr_core::domain::media::ExternalIds {
            tmdb: Some(id),
            tvdb: query.tvdb_id,
            imdb: None,
        },
        title: String::new(),
        year: None,
    };
    let svc = state.discovery()?;
    let credits = svc.episode_credits(&media, season, episode).await?;
    Ok(Json(MediaCreditsDto::from(credits)))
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

/// `GET /api/discovery/calendar/feed-token` — returns the scoped read-only `.ics` token (ADR 0020 P0.5).
pub async fn calendar_feed_token(
    State(state): State<AppState>,
) -> Result<Json<CalendarFeedTokenDto>, ApiError> {
    let key = state.secret_key.as_ref().ok_or_else(|| {
        ApiError::new(
            ErrorCode::Unavailable,
            "Calendar feed signing key is not configured.",
        )
    })?;
    let token = key.derive_scoped_token(CALENDAR_ICS_PURPOSE);
    let ics_path = format!("/api/discovery/calendar.ics?token={token}");
    Ok(Json(CalendarFeedTokenDto { token, ics_path }))
}

/// `GET /api/discovery/calendar.ics` — RFC 5545 iCalendar subscription feed (`-30d..+90d`, ADR 0020 P0.5).
pub async fn calendar_ics(State(state): State<AppState>) -> Result<Response, ApiError> {
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| i64::try_from(d.as_millis()).unwrap_or(0))
        .unwrap_or(0);
    let lo = now_ms - 30 * 86_400_000;
    let hi = now_ms + 90 * 86_400_000;

    let mut events = collect_embedded_ics_events(&state, lo, hi).await;
    if events.is_empty() {
        let svc = state.discovery()?;
        let from = flasharr_core::domain::time::Timestamp(lo);
        let to = flasharr_core::domain::time::Timestamp(hi);
        let items = svc.calendar(from, to).await?;
        events = discovery_items_to_ics_events(&items);
    }
    let body = render_ics_events(&events, now_ms);
    Ok((
        StatusCode::OK,
        [(header::CONTENT_TYPE, "text/calendar; charset=utf-8")],
        body,
    )
        .into_response())
}

struct IcsEvent {
    uid: String,
    start_ymd: String,
    end_ymd: String,
    summary: String,
    description: String,
}

async fn collect_embedded_ics_events(state: &AppState, lo: i64, hi: i64) -> Vec<IcsEvent> {
    use flasharr_core::app::embedded_arr::EmbeddedCatalogStore;
    let Some(repo) = state.embedded_library.as_ref() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    if let Ok(movies) = EmbeddedCatalogStore::list_movies(repo.as_ref()).await {
        for m in movies {
            let Some(at_ms) = m
                .digital_date_ms
                .or(m.release_date_ms)
                .or(m.physical_date_ms)
            else {
                continue;
            };
            if at_ms < lo || at_ms > hi {
                continue;
            }
            let (start_ymd, end_ymd) = ymd_and_next_from_ms(at_ms);
            let status_tag = if m.has_file { " [Acquired]" } else { "" };
            let year_tag = m.year.map(|y| format!(" ({y})")).unwrap_or_default();
            out.push(IcsEvent {
                uid: format!("flasharr-movie-{}@flasharr.local", m.id),
                start_ymd,
                end_ymd,
                summary: format!("{}{year_tag}{status_tag}", m.title),
                description: m
                    .overview
                    .unwrap_or_else(|| "Monitored movie in Flasharr".to_owned()),
            });
        }
    }
    if let Ok(series_list) = EmbeddedCatalogStore::list_series(repo.as_ref()).await {
        for s in series_list {
            let Ok(episodes) = EmbeddedCatalogStore::list_episodes(repo.as_ref(), s.id).await
            else {
                continue;
            };
            for ep in episodes {
                let Some(air_ms) = ep.air_date_ms else {
                    continue;
                };
                if air_ms < lo || air_ms > hi {
                    continue;
                }
                let (start_ymd, end_ymd) = ymd_and_next_from_ms(air_ms);
                let status_tag = if ep.has_file { " [Acquired]" } else { "" };
                let ep_title = ep.title.trim();
                let ep_suffix = if ep_title.is_empty() {
                    String::new()
                } else {
                    format!(" · {ep_title}")
                };
                out.push(IcsEvent {
                    uid: format!(
                        "flasharr-ep-{}-s{:02}e{:02}@flasharr.local",
                        s.id, ep.season_number, ep.episode_number
                    ),
                    start_ymd,
                    end_ymd,
                    summary: format!(
                        "{} — S{:02}E{:02}{ep_suffix}{status_tag}",
                        s.title, ep.season_number, ep.episode_number
                    ),
                    description: ep
                        .overview
                        .or_else(|| s.overview.clone())
                        .unwrap_or_else(|| "Monitored episode in Flasharr".to_owned()),
                });
            }
        }
    }
    out.sort_by(|a, b| {
        a.start_ymd
            .cmp(&b.start_ymd)
            .then_with(|| a.summary.cmp(&b.summary))
    });
    out
}

fn discovery_items_to_ics_events(
    items: &[flasharr_core::app::discovery::DiscoveryItem],
) -> Vec<IcsEvent> {
    let mut out = Vec::new();
    for (idx, item) in items.iter().enumerate() {
        let pair = if let Some(raw_date) = item.summary.release_date.as_deref() {
            let clean: String = raw_date
                .chars()
                .take(10)
                .filter(char::is_ascii_digit)
                .collect();
            (clean.len() == 8).then(|| {
                let end = next_ymd_from_compact(&clean).unwrap_or_else(|| clean.clone());
                (clean, end)
            })
        } else {
            item.air_date.map(|ts| ymd_and_next_from_ms(ts.millis()))
        };
        let Some((start_ymd, end_ymd)) = pair else {
            continue;
        };
        let uid = format!(
            "flasharr-{}-{}-{idx}@flasharr.local",
            match item.summary.media.kind {
                MediaKind::Movie => "movie",
                MediaKind::Series => "series",
            },
            item.summary
                .media
                .ids
                .tmdb
                .or_else(|| item
                    .library
                    .as_ref()
                    .and_then(|l| u32::try_from(l.library_id).ok()))
                .unwrap_or(0)
        );
        let status_tag = if item.library.as_ref().is_some_and(|l| l.has_file) {
            " [Acquired]"
        } else {
            ""
        };
        out.push(IcsEvent {
            uid,
            start_ymd,
            end_ymd,
            summary: format!("{}{status_tag}", item.summary.media.title),
            description: item
                .summary
                .overview
                .clone()
                .unwrap_or_else(|| "Monitored in Flasharr".to_owned()),
        });
    }
    out
}

fn render_ics_events(events: &[IcsEvent], now_ms: i64) -> String {
    let dtstamp = format_ics_utc_timestamp(now_ms);
    let mut out = String::from(
        "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//Flasharr//Cyber-Dark Media Schedule//EN\r\nCALSCALE:GREGORIAN\r\nMETHOD:PUBLISH\r\nX-WR-CALNAME:Flasharr Schedule\r\n",
    );
    for ev in events {
        let summary = escape_ics(&ev.summary);
        let desc = escape_ics(&ev.description);
        out.push_str("BEGIN:VEVENT\r\n");
        out.push_str(&format!("UID:{}\r\n", ev.uid));
        out.push_str(&format!("DTSTAMP:{dtstamp}\r\n"));
        out.push_str(&format!("DTSTART;VALUE=DATE:{}\r\n", ev.start_ymd));
        out.push_str(&format!("DTEND;VALUE=DATE:{}\r\n", ev.end_ymd));
        out.push_str(&format!("SUMMARY:{summary}\r\n"));
        out.push_str(&format!("DESCRIPTION:{desc}\r\n"));
        out.push_str("END:VEVENT\r\n");
    }
    out.push_str("END:VCALENDAR\r\n");
    out
}

#[cfg(test)]
fn render_vcalendar(items: &[flasharr_core::app::discovery::DiscoveryItem], now_ms: i64) -> String {
    let events = discovery_items_to_ics_events(items);
    render_ics_events(&events, now_ms)
}

pub(crate) fn format_iso_date_from_ms(ms: i64) -> String {
    let days = ms.div_euclid(86_400_000);
    let (year, month, day) = civil_from_days(days);
    format!("{year:04}-{month:02}-{day:02}")
}

fn ymd_and_next_from_ms(ms: i64) -> (String, String) {
    let days = ms.div_euclid(86_400_000);
    let (y1, m1, d1) = civil_from_days(days);
    let (y2, m2, d2) = civil_from_days(days + 1);
    (
        format!("{y1:04}{m1:02}{d1:02}"),
        format!("{y2:04}{m2:02}{d2:02}"),
    )
}

fn next_ymd_from_compact(ymd: &str) -> Option<String> {
    if ymd.len() != 8 {
        return None;
    }
    let y: i64 = ymd.get(0..4)?.parse().ok()?;
    let m: i64 = ymd.get(4..6)?.parse().ok()?;
    let d: i64 = ymd.get(6..8)?.parse().ok()?;
    let days = days_from_civil(y, m, d);
    let (ny, nm, nd) = civil_from_days(days + 1);
    Some(format!("{ny:04}{nm:02}{nd:02}"))
}

fn days_from_civil(y_raw: i64, m: i64, d: i64) -> i64 {
    let y = y_raw - i64::from(m <= 2);
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = m + if m > 2 { -3 } else { 9 };
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn escape_ics(text: &str) -> String {
    text.replace('\\', "\\\\")
        .replace(';', "\\;")
        .replace(',', "\\,")
        .replace('\r', "")
        .replace('\n', "\\n")
}

fn format_ics_utc_timestamp(ms: i64) -> String {
    let secs = (ms.max(0) / 1000) as u64;
    let days = secs / 86_400;
    let rem = secs % 86_400;
    let hour = rem / 3600;
    let min = (rem % 3600) / 60;
    let sec = rem % 60;
    let (year, month, day) = civil_from_days(days as i64);
    format!("{year:04}{month:02}{day:02}T{hour:02}{min:02}{sec:02}Z")
}

fn civil_from_days(z_raw: i64) -> (i64, u32, u32) {
    let z = z_raw + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u32;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = i64::from(yoe) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };
    (year, m, d)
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
    trailer_youtube_key: Option<String>,
    origin_countries: Vec<String>,
    watch_provider_ids: Vec<u32>,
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
        trailer_youtube_key,
        origin_countries,
        watch_provider_ids,
    }
}

fn parse_genres(text: &str) -> Vec<u32> {
    parse_u32_list(text)
}

fn parse_u32_list(text: &str) -> Vec<u32> {
    text.split([',', '|'])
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

    #[test]
    fn vcalendar_emits_vevents_when_only_air_date_timestamp_is_populated() {
        use flasharr_core::{
            app::discovery::{DiscoveryItem, LibraryState},
            domain::{
                media::{ExternalIds, MediaKind, MediaRef},
                time::Timestamp,
            },
            ports::MediaSummary,
        };

        // Mirrors `DiscoveryService::calendar`, which populates `air_date` and leaves
        // `summary.release_date = None`.
        let item = DiscoveryItem {
            air_date: Some(Timestamp(1_797_552_000_000)), // 2026-12-18 UTC
            summary: MediaSummary {
                media: MediaRef {
                    kind: MediaKind::Series,
                    ids: ExternalIds::default(),
                    title: "Severance".to_owned(),
                    year: Some(2022),
                },
                original_title: None,
                overview: None,
                poster: None,
                backdrop: None,
                release_date: None,
                rating: None,
                genre_ids: Vec::new(),
            },
            library: Some(LibraryState {
                library_id: 42,
                monitored: true,
                has_file: true,
                path: None,
                quality_profile: None,
                delay_profile: None,
                tags: Vec::new(),
                root_folder_path: None,
            }),
            acquisition_state: None,
        };
        let ics = super::render_vcalendar(&[item], 1_797_465_600_000);
        assert!(ics.contains("BEGIN:VEVENT\r\n"), "{ics}");
        assert!(ics.contains("DTSTART;VALUE=DATE:20261218\r\n"), "{ics}");
        assert!(ics.contains("DTEND;VALUE=DATE:20261219\r\n"), "{ics}");
        assert!(ics.contains("SUMMARY:Severance [Acquired]\r\n"), "{ics}");
    }
}
