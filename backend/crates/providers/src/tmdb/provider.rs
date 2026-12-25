//! `MetadataProvider` over the TMDB client.
//!
//! `details` asks the endpoint that matches the kind and chooses the id it
//! knows: a TMDB id directly, otherwise one resolved from IMDb or TVDB first.
//! `resolve_ids` offers whatever is missing and returns the ids it could add;
//! it does not invent ids and does not fail when a mapping does not exist.
//! `discover` takes `trending`, `popular`, `top_rated` or `upcoming` in
//! `DiscoverQuery::list`, mapped to the matching TMDB endpoint.

use async_trait::async_trait;
use flasharr_core::{
    domain::{
        media::{ExternalIds, MediaKind, MediaRef},
        CoreError,
    },
    ports::{
        DiscoverQuery, MediaCredits, MediaDetails, MediaSummary, MetadataProvider, Page,
        SeasonDetails, TrailerVideo,
    },
};

use super::{
    client::TmdbClient,
    mapper::{
        best_trailer, collection_page, movie_page, season_details as map_season_details,
        series_page,
    },
    PROVIDER,
};

/// `MetadataProvider` of one TMDB key.
pub struct TmdbProvider {
    client: TmdbClient,
}

impl TmdbProvider {
    pub fn new(client: TmdbClient) -> Self {
        Self { client }
    }

    /// The TMDB id to use for `media`, resolving one from the ids it has.
    async fn tmdb_id(&self, media: &MediaRef) -> Result<u32, CoreError> {
        if let Some(id) = media.ids.tmdb {
            return Ok(id);
        }
        let resolved = self.resolve_ids(media.kind, &media.ids).await?;
        resolved.tmdb.ok_or_else(|| not_found(media))
    }

    /// The series id from a TVDB or IMDb id, through `/find`.
    async fn find_series(&self, ids: &ExternalIds) -> Result<Option<u32>, CoreError> {
        if let Some(tvdb) = ids.tvdb {
            let find = self.client.find(&tvdb.to_string(), "tvdb_id").await?;
            if let Some(id) = find.tv_results.first().map(|series| series.id) {
                return Ok(Some(id));
            }
        }
        if let Some(imdb) = ids.imdb.as_deref().filter(|id| !id.trim().is_empty()) {
            let find = self.client.find(imdb, "imdb_id").await?;
            if let Some(id) = find.tv_results.first().map(|series| series.id) {
                return Ok(Some(id));
            }
        }
        Ok(None)
    }

    /// The movie id from an IMDb id, through `/find`.
    async fn find_movie(&self, ids: &ExternalIds) -> Result<Option<u32>, CoreError> {
        let Some(imdb) = ids.imdb.as_deref().filter(|id| !id.trim().is_empty()) else {
            return Ok(None);
        };
        let find = self.client.find(imdb, "imdb_id").await?;
        Ok(find.movie_results.first().map(|movie| movie.id))
    }
}

#[async_trait]
impl MetadataProvider for TmdbProvider {
    async fn details(&self, media: &MediaRef) -> Result<MediaDetails, CoreError> {
        let id = self.tmdb_id(media).await?;
        match media.kind {
            MediaKind::Movie => Ok(super::mapper::movie_details(
                &self.client.movie_details(id).await?,
            )),
            MediaKind::Series => Ok(super::mapper::series_details(
                &self.client.series_details(id).await?,
            )),
        }
    }

    async fn discover(&self, query: &DiscoverQuery) -> Result<Page<MediaSummary>, CoreError> {
        let list = query.list.trim().to_ascii_lowercase();
        // Text search uses the /search endpoints.
        if list == "search" {
            let q = query.query.as_deref().unwrap_or("");
            if q.is_empty() {
                return Ok(empty_page(query.page));
            }
            return match query.kind {
                MediaKind::Movie => Ok(movie_page(self.client.search_movie(q).await?)),
                MediaKind::Series => Ok(series_page(self.client.search_series(q).await?)),
            };
        }
        // Trending uses the /trending endpoints, not discover.
        if list == "trending" {
            let window = "day";
            return match query.kind {
                MediaKind::Movie => Ok(movie_page(self.client.trending_movies(window).await?)),
                MediaKind::Series => Ok(series_page(self.client.trending_series(window).await?)),
            };
        }
        // Similar and recommended titles need the id they belong to.
        if list == "similar" || list == "recommended" {
            let id = query.source_id.ok_or_else(|| {
                CoreError::invalid("A similar list needs the TMDB id it belongs to.")
            })?;
            return match (query.kind, list.as_str()) {
                (MediaKind::Movie, "similar") => {
                    Ok(movie_page(self.client.similar_movies(id).await?))
                }
                (MediaKind::Movie, _) => Ok(movie_page(self.client.recommended_movies(id).await?)),
                (MediaKind::Series, "similar") => {
                    Ok(series_page(self.client.similar_series(id).await?))
                }
                (MediaKind::Series, _) => {
                    Ok(series_page(self.client.recommended_series(id).await?))
                }
            };
        }
        // A collection is one heading and its parts; it is always movies.
        if list == "collection" {
            let id = query
                .source_id
                .ok_or_else(|| CoreError::invalid("A collection needs its TMDB collection id."))?;
            return Ok(collection_page(&self.client.collection(id).await?));
        }
        let params = discover_params(query, &list);
        match query.kind {
            MediaKind::Movie => {
                let page = match trend_window(&list) {
                    Some(window) => self.client.trending_movies(window).await?,
                    None => self.client.discover_movies(&params).await?,
                };
                Ok(movie_page(page))
            }
            MediaKind::Series => {
                let page = match trend_window(&list) {
                    Some(window) => self.client.trending_series(window).await?,
                    None => self.client.discover_series(&params).await?,
                };
                Ok(series_page(page))
            }
        }
    }

    async fn resolve_ids(
        &self,
        kind: MediaKind,
        ids: &ExternalIds,
    ) -> Result<ExternalIds, CoreError> {
        let mut out = ids.clone();
        if out.tmdb.is_some() {
            return Ok(out);
        }
        let id = match kind {
            MediaKind::Movie => self.find_movie(ids).await?,
            MediaKind::Series => self.find_series(ids).await?,
        };
        out.tmdb = id;
        Ok(out)
    }

    async fn season_details(
        &self,
        media: &MediaRef,
        season: u32,
    ) -> Result<SeasonDetails, CoreError> {
        let id = self.tmdb_id(media).await?;
        let record = self.client.season_details(id, season).await?;
        Ok(map_season_details(&record))
    }

    async fn trailer(&self, media: &MediaRef) -> Result<Option<TrailerVideo>, CoreError> {
        let id = self.tmdb_id(media).await?;
        let videos = match media.kind {
            MediaKind::Movie => self.client.movie_videos(id).await?,
            MediaKind::Series => self.client.series_videos(id).await?,
        };
        Ok(best_trailer(&videos))
    }

    async fn distribution_meta(
        &self,
        media: &MediaRef,
    ) -> Result<(Vec<u32>, Vec<String>), CoreError> {
        let id = self.tmdb_id(media).await?;
        match media.kind {
            MediaKind::Movie => Ok(super::mapper::movie_distribution_meta(
                &self.client.movie_details(id).await?,
            )),
            MediaKind::Series => Ok(super::mapper::series_distribution_meta(
                &self.client.series_details(id).await?,
            )),
        }
    }

    async fn movie_credits(&self, media: &MediaRef) -> Result<MediaCredits, CoreError> {
        let id = self.tmdb_id(media).await?;
        let record = self.client.movie_credits(id).await?;
        let mut resolved = media.clone();
        resolved.ids.tmdb = Some(id);
        Ok(super::mapper::movie_credits(&resolved, &record))
    }

    async fn season_aggregate_credits(
        &self,
        media: &MediaRef,
        season: u32,
    ) -> Result<MediaCredits, CoreError> {
        let id = self.tmdb_id(media).await?;
        let record = self.client.season_aggregate_credits(id, season).await?;
        let mut resolved = media.clone();
        resolved.ids.tmdb = Some(id);
        Ok(super::mapper::season_aggregate_credits(
            &resolved, season, &record,
        ))
    }

    async fn episode_credits(
        &self,
        media: &MediaRef,
        season: u32,
        episode: u32,
    ) -> Result<MediaCredits, CoreError> {
        let id = self.tmdb_id(media).await?;
        let record = self.client.episode_credits(id, season, episode).await?;
        let mut resolved = media.clone();
        resolved.ids.tmdb = Some(id);
        Ok(super::mapper::episode_credits(
            &resolved, season, episode, &record,
        ))
    }
}

/// `trending` and `popular` map to TMDB lists; `None` means "use discover".
///
/// `trending` is TMDB's own `/trending/{kind}/{window}`; a list name of the
/// form `trending:week` selects the week window, `trending` or `trending:day`
/// the day.
fn trend_window(list: &str) -> Option<&'static str> {
    match list {
        "trending" | "trending:day" => Some("day"),
        "trending:week" => Some("week"),
        _ => None,
    }
}

/// The query string of a `/discover` call: filters, then the sort TMDB expects.
fn discover_params(query: &DiscoverQuery, list: &str) -> Vec<(String, String)> {
    let mut params = vec![("page".to_owned(), query.page.max(1).to_string())];
    if !query.genre_ids.is_empty() {
        let genres = query
            .genre_ids
            .iter()
            .map(u32::to_string)
            .collect::<Vec<_>>()
            .join(",");
        params.push(("with_genres".to_owned(), genres));
    }
    if let Some(year) = query.year {
        let key = match query.kind {
            MediaKind::Movie => "primary_release_year",
            MediaKind::Series => "first_air_date_year",
        };
        params.push((key.to_owned(), year.to_string()));
    }
    if let Some(from) = query.year_from {
        let key = match query.kind {
            MediaKind::Movie => "primary_release_date.gte",
            MediaKind::Series => "first_air_date.gte",
        };
        params.push((key.to_owned(), format!("{from:04}-01-01")));
    }
    if let Some(to) = query.year_to {
        let key = match query.kind {
            MediaKind::Movie => "primary_release_date.lte",
            MediaKind::Series => "first_air_date.lte",
        };
        params.push((key.to_owned(), format!("{to:04}-12-31")));
    }
    if let Some(tenths) = query.min_rating_tenths.filter(|&t| t > 0) {
        params.push((
            "vote_average.gte".to_owned(),
            format!("{:.1}", f32::from(tenths) / 10.0),
        ));
        params.push(("vote_count.gte".to_owned(), "25".to_owned()));
    }
    if !query.watch_providers.is_empty() {
        let joined = query
            .watch_providers
            .iter()
            .map(u32::to_string)
            .collect::<Vec<_>>()
            .join("|");
        let region = query
            .watch_region
            .as_deref()
            .map(str::trim)
            .filter(|r| r.len() == 2)
            .unwrap_or("US")
            .to_ascii_uppercase();
        params.push(("with_watch_providers".to_owned(), joined));
        params.push(("watch_region".to_owned(), region));
    }
    if let Some(country) = query
        .origin_country
        .as_deref()
        .map(str::trim)
        .filter(|c| !c.is_empty())
    {
        params.push((
            "with_origin_country".to_owned(),
            country.to_ascii_uppercase(),
        ));
    }
    params.push(("sort_by".to_owned(), sort_key(query.kind, list)));
    params
}

fn sort_key(kind: MediaKind, list: &str) -> String {
    let field = match list {
        "top_rated" => "vote_average.desc",
        "newest" | "release_date.desc" => "primary_release_date.desc",
        "upcoming" => "primary_release_date.asc",
        "popular" | "" => "popularity.desc",
        _ => "popularity.desc",
    };
    if kind == MediaKind::Series {
        if field == "primary_release_date.asc" {
            return "first_air_date.asc".to_owned();
        }
        if field == "primary_release_date.desc" {
            return "first_air_date.desc".to_owned();
        }
    }
    field.to_owned()
}

fn not_found(media: &MediaRef) -> CoreError {
    let what = match media.kind {
        MediaKind::Movie => "movie",
        MediaKind::Series => "series",
    };
    CoreError::not_found(format!("{PROVIDER} has no {what} for this title"))
}

fn empty_page(page: u32) -> Page<MediaSummary> {
    Page {
        items: Vec::new(),
        page,
        total_pages: 0,
        header: None,
    }
}
