//! Response shapes of the TMDB v3 endpoints Flasharr calls.
//!
//! Only the fields used are declared, and every one that TMDB may omit is
//! `Option`. TMDB answers with `null` for a missing poster, an empty string for
//! a missing overview and, for some titles, no `external_ids` block at all; the
//! mapper treats those as "not known", never as a failure.
//!
//! Reference: `https://developer.themoviedb.org/reference`. These endpoints can
//! answer without a tagline, a runtime, a missing overview and, for some titles,
//! no `external_ids` block at all; the mapper treats those as "not known", never
//! as a failure. The field names are the ones the legacy reader consumed, kept
//! as typed serde models here.

use serde::Deserialize;

/// A page of results, as `/search`, `/discover`, `/trending` and `/find` share it.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct Page<T> {
    #[serde(default)]
    pub results: Vec<T>,
    #[serde(default = "one")]
    pub page: u32,
    #[serde(default)]
    pub total_pages: u32,
    #[serde(default)]
    pub total_results: u32,
}

fn one() -> u32 {
    1
}

/// One movie in a list or a search answer.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct MovieSummary {
    pub id: u32,
    #[serde(default)]
    pub title: String,
    pub original_title: Option<String>,
    pub overview: Option<String>,
    pub release_date: Option<String>,
    pub poster_path: Option<String>,
    pub backdrop_path: Option<String>,
    pub vote_average: Option<f32>,
    #[serde(default)]
    pub genre_ids: Vec<u32>,
}

/// One series in a list or a search answer.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct SeriesSummary {
    pub id: u32,
    #[serde(default)]
    pub name: String,
    pub original_name: Option<String>,
    pub overview: Option<String>,
    pub first_air_date: Option<String>,
    pub poster_path: Option<String>,
    pub backdrop_path: Option<String>,
    pub vote_average: Option<f32>,
    #[serde(default)]
    pub genre_ids: Vec<u32>,
}

/// A movie's full record
/// (`/movie/{id}?append_to_response=alternative_titles,external_ids,keywords,release_dates`).
#[derive(Debug, Clone, Default, Deserialize)]
pub struct MovieDetails {
    pub id: u32,
    #[serde(default)]
    pub title: String,
    pub original_title: Option<String>,
    pub overview: Option<String>,
    pub poster_path: Option<String>,
    pub backdrop_path: Option<String>,
    pub release_date: Option<String>,
    pub vote_average: Option<f32>,
    #[serde(default)]
    pub genres: Vec<Genre>,
    pub tagline: Option<String>,
    pub runtime: Option<u32>,
    pub status: Option<String>,
    pub revenue: Option<u64>,
    pub budget: Option<u64>,
    pub original_language: Option<String>,
    #[serde(default)]
    pub keywords: Keywords,
    #[serde(default)]
    pub release_dates: ReleaseDates,
    /// The collection this movie belongs to, when TMDB lists one.
    pub belongs_to_collection: Option<CollectionRef>,
    #[serde(default)]
    pub alternative_titles: AlternativeTitles,
    #[serde(default)]
    pub translations: Translations,
    #[serde(default)]
    pub external_ids: ExternalIds,
    #[serde(default)]
    pub origin_country: Vec<String>,
    #[serde(default)]
    pub production_countries: Vec<ProductionCountry>,
    #[serde(default, rename = "watch/providers")]
    pub watch_providers: WatchProviders,
}

/// A series' full record
/// (`/tv/{id}?append_to_response=alternative_titles,translations,external_ids,keywords,content_ratings`).
#[derive(Debug, Clone, Default, Deserialize)]
pub struct SeriesDetails {
    pub id: u32,
    #[serde(default)]
    pub name: String,
    pub original_name: Option<String>,
    pub overview: Option<String>,
    pub poster_path: Option<String>,
    pub backdrop_path: Option<String>,
    pub first_air_date: Option<String>,
    pub original_language: Option<String>,
    pub vote_average: Option<f32>,
    pub tagline: Option<String>,
    pub status: Option<String>,
    pub number_of_seasons: Option<u32>,
    pub number_of_episodes: Option<u32>,
    #[serde(default)]
    pub episode_run_time: Vec<u32>,
    #[serde(default)]
    pub genres: Vec<Genre>,
    #[serde(default)]
    pub keywords: Keywords,
    #[serde(default)]
    pub content_ratings: ContentRatings,
    #[serde(default)]
    pub seasons: Vec<Season>,
    #[serde(default)]
    pub alternative_titles: AlternativeTitles,
    #[serde(default)]
    pub translations: Translations,
    #[serde(default)]
    pub external_ids: ExternalIds,
    #[serde(default)]
    pub origin_country: Vec<String>,
    #[serde(default)]
    pub production_countries: Vec<ProductionCountry>,
    #[serde(default)]
    pub networks: Vec<NetworkRef>,
    #[serde(default, rename = "watch/providers")]
    pub watch_providers: WatchProviders,
}

/// One genre a title belongs to.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct Genre {
    pub id: u32,
    pub name: Option<String>,
}

/// The `belongs_to_collection` block of a movie: a banner, not the parts.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct CollectionRef {
    pub id: u32,
    #[serde(default)]
    pub name: String,
    pub poster_path: Option<String>,
    pub backdrop_path: Option<String>,
}

/// The answer to `/collection/{id}`.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct Collection {
    pub id: u32,
    #[serde(default)]
    pub name: String,
    pub overview: Option<String>,
    pub poster_path: Option<String>,
    pub backdrop_path: Option<String>,
    #[serde(default)]
    pub parts: Vec<MovieSummary>,
}

/// The `alternative_titles` block. Movies fill `titles`, series fill `results`;
/// the two carry the same fields under different names.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct AlternativeTitles {
    #[serde(default)]
    pub titles: Vec<AlternativeTitle>,
    #[serde(default)]
    pub results: Vec<AlternativeTitle>,
}

/// One alternative title.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct AlternativeTitle {
    /// A movie's alternative title.
    pub title: Option<String>,
    /// A series' alternative title (TMDB's `name`, with `title` as fallback).
    pub name: Option<String>,
    #[serde(default)]
    pub iso_3166_1: String,
}

/// The `translations` block of a series.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct Translations {
    #[serde(default)]
    pub translations: Vec<Translation>,
}

/// One translation. The name is inside `data`.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct Translation {
    #[serde(default)]
    pub iso_639_1: String,
    #[serde(default)]
    pub iso_3166_1: String,
    #[serde(default)]
    pub data: TranslationData,
}

/// The translated text of one language (`title` for movies, `name` for series).
#[derive(Debug, Clone, Default, Deserialize)]
pub struct TranslationData {
    pub title: Option<String>,
    pub name: Option<String>,
}

/// One season in a series record.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct Season {
    pub season_number: u32,
    #[serde(default)]
    pub episode_count: u32,
    pub name: Option<String>,
    pub overview: Option<String>,
    pub poster_path: Option<String>,
    pub air_date: Option<String>,
}

/// The answer to `/tv/{id}/season/{season}`: one season and its episodes.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct SeasonDetails {
    pub id: u32,
    pub name: Option<String>,
    pub overview: Option<String>,
    pub poster_path: Option<String>,
    pub season_number: u32,
    #[serde(default)]
    pub episodes: Vec<Episode>,
}

/// One episode of a season.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct Episode {
    pub id: Option<u32>,
    pub name: Option<String>,
    pub overview: Option<String>,
    pub still_path: Option<String>,
    pub air_date: Option<String>,
    pub episode_number: u32,
    pub season_number: u32,
    pub vote_average: Option<f32>,
}

/// The `external_ids` block of a movie or a series.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct ExternalIds {
    pub imdb_id: Option<String>,
    pub tvdb_id: Option<u32>,
    pub facebook_id: Option<String>,
    pub instagram_id: Option<String>,
    pub twitter_id: Option<String>,
}

/// The `keywords` block. Movies fill `keywords`, series fill `results`; the
/// two carry the same fields under different names.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct Keywords {
    #[serde(default)]
    pub keywords: Vec<Keyword>,
    #[serde(default)]
    pub results: Vec<Keyword>,
}

/// One keyword tag.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct Keyword {
    pub id: u32,
    pub name: Option<String>,
}

/// The `release_dates` block of a movie, grouped by country.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct ReleaseDates {
    #[serde(default)]
    pub results: Vec<CountryReleaseDates>,
}

/// The release dates of one country.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct CountryReleaseDates {
    #[serde(default)]
    pub iso_3166_1: String,
    #[serde(default)]
    pub release_dates: Vec<ReleaseDate>,
}

/// One dated release of a movie in a country.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct ReleaseDate {
    pub certification: Option<String>,
    pub iso_639_1: Option<String>,
    pub release_date: Option<String>,
    /// TMDB's release kind: 1 premiere, 2 theatrical (limited), 3 theatrical,
    /// 4 digital, 5 physical, 6 TV.
    pub r#type: Option<u32>,
    pub note: Option<String>,
}

/// The `content_ratings` block of a series, grouped by country.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct ContentRatings {
    #[serde(default)]
    pub results: Vec<ContentRating>,
}

/// The `/movie/{id}/videos` or `/tv/{id}/videos` response block (ADR 0020 P0.6).
#[derive(Debug, Clone, Default, Deserialize)]
pub struct Videos {
    #[serde(default)]
    pub results: Vec<Video>,
}

/// One video entry attached to a TMDB movie or TV series.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct Video {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub key: String,
    #[serde(default)]
    pub site: String,
    #[serde(default)]
    pub r#type: String,
    #[serde(default)]
    pub official: bool,
}

/// The TV rating of one country.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct ContentRating {
    #[serde(default)]
    pub iso_3166_1: String,
    pub rating: Option<String>,
}

/// The answer to `/find/{id}?external_source=...`.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct FindResults {
    #[serde(default)]
    pub movie_results: Vec<MovieSummary>,
    #[serde(default)]
    pub tv_results: Vec<SeriesSummary>,
    #[serde(default)]
    pub tv_episode_results: Vec<serde_json::Value>,
}

/// One production country attached to a movie or TV series.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct ProductionCountry {
    #[serde(default)]
    pub iso_3166_1: String,
}

/// One broadcast or streaming network attached to a TV series.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct NetworkRef {
    #[serde(default)]
    pub id: u32,
    pub name: Option<String>,
}

/// The `watch/providers` block returned via `append_to_response=...,watch/providers`.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct WatchProviders {
    #[serde(default)]
    pub results: std::collections::HashMap<String, CountryWatchProviders>,
}

/// Streaming / free / ad-supported availability in one country.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct CountryWatchProviders {
    #[serde(default)]
    pub flatrate: Vec<WatchProviderEntry>,
    #[serde(default)]
    pub free: Vec<WatchProviderEntry>,
    #[serde(default)]
    pub ads: Vec<WatchProviderEntry>,
}

/// One watch-provider entry in TMDB's `watch/providers` block.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct WatchProviderEntry {
    pub provider_id: u32,
}

/// Reads the year out of an ISO date such as `2010-07-16`.
/// One cast member entry from TMDB movie/episode credits.
#[derive(Debug, Clone, Deserialize)]
pub struct TmdbCastMember {
    pub id: u32,
    pub name: String,
    #[serde(default)]
    pub character: Option<String>,
    #[serde(default)]
    pub order: Option<u32>,
    #[serde(default)]
    pub known_for_department: Option<String>,
    #[serde(default)]
    pub profile_path: Option<String>,
    #[serde(default)]
    pub gender: Option<u8>,
}

/// Response of `GET /movie/{id}/credits`.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct TmdbMovieCreditsResponse {
    #[serde(default)]
    pub id: Option<u32>,
    #[serde(default)]
    pub cast: Vec<TmdbCastMember>,
}

/// Response of `GET /tv/{id}/season/{season}/episode/{episode}/credits`.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct TmdbEpisodeCreditsResponse {
    #[serde(default)]
    pub id: Option<u32>,
    #[serde(default)]
    pub cast: Vec<TmdbCastMember>,
    #[serde(default)]
    pub guest_stars: Vec<TmdbCastMember>,
}

/// One role entry from TMDB TV season `aggregate_credits`.
#[derive(Debug, Clone, Deserialize)]
pub struct TmdbAggregateRole {
    #[serde(default)]
    pub character: Option<String>,
    #[serde(default)]
    pub episode_count: Option<u32>,
}

/// One cast member from TMDB TV season `aggregate_credits`.
#[derive(Debug, Clone, Deserialize)]
pub struct TmdbAggregateCastMember {
    pub id: u32,
    pub name: String,
    #[serde(default)]
    pub roles: Vec<TmdbAggregateRole>,
    #[serde(default)]
    pub total_episode_count: Option<u32>,
    #[serde(default)]
    pub order: Option<u32>,
    #[serde(default)]
    pub known_for_department: Option<String>,
    #[serde(default)]
    pub profile_path: Option<String>,
    #[serde(default)]
    pub gender: Option<u8>,
}

/// Response of `GET /tv/{id}/season/{season}/aggregate_credits`.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct TmdbSeasonAggregateCreditsResponse {
    #[serde(default)]
    pub id: Option<u32>,
    #[serde(default)]
    pub cast: Vec<TmdbAggregateCastMember>,
}

pub fn year_of(date: Option<&str>) -> Option<u16> {
    let date = date?.trim();
    if date.len() < 4 {
        return None;
    }
    date.get(0..4)?.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn years_come_from_the_first_four_characters() {
        assert_eq!(year_of(Some("2010-07-16")), Some(2010));
        assert_eq!(year_of(Some("1999")), Some(1999));
        assert_eq!(year_of(Some("")), None);
        assert_eq!(year_of(Some("19x9-01-01")), None);
        assert_eq!(year_of(None), None);
    }

    #[test]
    fn absent_blocks_read_as_empty() {
        let movie: MovieDetails = serde_json::from_str(r#"{"id":550,"title":"Fight Club"}"#)
            .expect("a minimal movie record reads");
        assert!(movie.alternative_titles.titles.is_empty());
        assert_eq!(movie.external_ids.imdb_id, None);
        assert!(movie.keywords.keywords.is_empty());
        assert!(movie.release_dates.results.is_empty());
        assert!(movie.belongs_to_collection.is_none());
        assert_eq!(movie.tagline, None);
        let page: Page<MovieSummary> = serde_json::from_str(r#"{"results":[]}"#).expect("a page");
        assert_eq!(page.page, 1);
        assert_eq!(page.total_pages, 0);
    }

    #[test]
    fn movie_details_parse_every_new_field() {
        let movie: MovieDetails = serde_json::from_str(
            r#"{
                "id": 550,
                "title": "Fight Club",
                "genres": [{"id": 18, "name": "Drama"}],
                "tagline": "How much can you know about yourself?",
                "runtime": 139,
                "status": "Released",
                "revenue": 100853753,
                "budget": 63000000,
                "original_language": "en",
                "keywords": {"keywords": [{"id": 825, "name": "support group"}]},
                "release_dates": {"results": [{
                    "iso_3166_1": "US",
                    "release_dates": [{
                        "certification": "R",
                        "iso_639_1": "en",
                        "release_date": "1999-10-15T00:00:00.000Z",
                        "type": 3,
                        "note": "theatrical"
                    }]
                }]},
                "belongs_to_collection": null,
                "external_ids": {
                    "imdb_id": "tt0137523",
                    "tvdb_id": null,
                    "facebook_id": "fightclub",
                    "instagram_id": "fightclub",
                    "twitter_id": "fightclub"
                }
            }"#,
        )
        .expect("a full movie record reads");
        assert_eq!(
            movie.tagline.as_deref(),
            Some("How much can you know about yourself?")
        );
        assert_eq!(movie.runtime, Some(139));
        assert_eq!(movie.status.as_deref(), Some("Released"));
        assert_eq!(movie.revenue, Some(100_853_753));
        assert_eq!(movie.budget, Some(63_000_000));
        assert_eq!(movie.original_language.as_deref(), Some("en"));
        assert_eq!(movie.genres[0].name.as_deref(), Some("Drama"));
        assert_eq!(movie.keywords.keywords[0].id, 825);
        assert_eq!(
            movie.keywords.keywords[0].name.as_deref(),
            Some("support group")
        );
        let country = &movie.release_dates.results[0];
        assert_eq!(country.iso_3166_1, "US");
        let release = &country.release_dates[0];
        assert_eq!(release.certification.as_deref(), Some("R"));
        assert_eq!(release.iso_639_1.as_deref(), Some("en"));
        assert_eq!(
            release.release_date.as_deref(),
            Some("1999-10-15T00:00:00.000Z")
        );
        assert_eq!(release.r#type, Some(3));
        assert_eq!(release.note.as_deref(), Some("theatrical"));
        assert_eq!(movie.external_ids.facebook_id.as_deref(), Some("fightclub"));
        assert_eq!(
            movie.external_ids.instagram_id.as_deref(),
            Some("fightclub")
        );
        assert_eq!(movie.external_ids.twitter_id.as_deref(), Some("fightclub"));
    }

    #[test]
    fn movie_belongs_to_collection_parses() {
        let movie: MovieDetails = serde_json::from_str(
            r#"{
                "id": 27205,
                "belongs_to_collection": {
                    "id": 27205,
                    "name": "Inception Collection",
                    "poster_path": "/poster.jpg",
                    "backdrop_path": "/backdrop.jpg"
                }
            }"#,
        )
        .expect("a movie with a collection reads");
        let collection = movie.belongs_to_collection.expect("a collection ref");
        assert_eq!(collection.id, 27205);
        assert_eq!(collection.name, "Inception Collection");
        assert_eq!(collection.poster_path.as_deref(), Some("/poster.jpg"));
        assert_eq!(collection.backdrop_path.as_deref(), Some("/backdrop.jpg"));
    }

    #[test]
    fn series_details_parse_every_new_field() {
        let series: SeriesDetails = serde_json::from_str(
            r#"{
                "id": 1399,
                "name": "Game of Thrones",
                "tagline": "Winter is coming.",
                "number_of_seasons": 8,
                "number_of_episodes": 73,
                "episode_run_time": [57, 60],
                "keywords": {"results": [{"id": 818, "name": "based on novel"}]},
                "content_ratings": {"results": [
                    {"iso_3166_1": "US", "rating": "TV-MA"},
                    {"iso_3166_1": "GB", "rating": "18"}
                ]},
                "seasons": [{
                    "season_number": 1,
                    "episode_count": 10,
                    "name": "Season 1",
                    "overview": "The first season.",
                    "poster_path": "/season1.jpg",
                    "air_date": "2011-04-17"
                }],
                "external_ids": {
                    "imdb_id": "tt0944947",
                    "tvdb_id": 121361,
                    "facebook_id": "gameofthrones",
                    "instagram_id": "gameofthrones",
                    "twitter_id": "GameOfThrones"
                }
            }"#,
        )
        .expect("a full series record reads");
        assert_eq!(series.tagline.as_deref(), Some("Winter is coming."));
        assert_eq!(series.number_of_seasons, Some(8));
        assert_eq!(series.number_of_episodes, Some(73));
        assert_eq!(series.episode_run_time, vec![57, 60]);
        assert_eq!(series.keywords.results[0].id, 818);
        assert_eq!(
            series.keywords.results[0].name.as_deref(),
            Some("based on novel")
        );
        assert_eq!(series.content_ratings.results[0].iso_3166_1, "US");
        assert_eq!(
            series.content_ratings.results[0].rating.as_deref(),
            Some("TV-MA")
        );
        let season = &series.seasons[0];
        assert_eq!(season.name.as_deref(), Some("Season 1"));
        assert_eq!(season.overview.as_deref(), Some("The first season."));
        assert_eq!(season.poster_path.as_deref(), Some("/season1.jpg"));
        assert_eq!(season.air_date.as_deref(), Some("2011-04-17"));
        assert_eq!(
            series.external_ids.facebook_id.as_deref(),
            Some("gameofthrones")
        );
        assert_eq!(
            series.external_ids.twitter_id.as_deref(),
            Some("GameOfThrones")
        );
    }

    #[test]
    fn season_details_parse_every_episode_field() {
        let season: SeasonDetails = serde_json::from_str(
            r#"{
                "id": 3624,
                "name": "Season 1",
                "overview": "The first season.",
                "poster_path": "/season1.jpg",
                "season_number": 1,
                "episodes": [{
                    "id": 148054,
                    "name": "Winter Is Coming",
                    "overview": "Lord Eddard Stark is troubled.",
                    "still_path": "/still.jpg",
                    "air_date": "2011-04-17",
                    "episode_number": 1,
                    "season_number": 1,
                    "vote_average": 7.8
                }]
            }"#,
        )
        .expect("a season record reads");
        assert_eq!(season.id, 3624);
        assert_eq!(season.name.as_deref(), Some("Season 1"));
        assert_eq!(season.overview.as_deref(), Some("The first season."));
        assert_eq!(season.poster_path.as_deref(), Some("/season1.jpg"));
        assert_eq!(season.season_number, 1);
        let episode = &season.episodes[0];
        assert_eq!(episode.id, Some(148054));
        assert_eq!(episode.name.as_deref(), Some("Winter Is Coming"));
        assert_eq!(
            episode.overview.as_deref(),
            Some("Lord Eddard Stark is troubled.")
        );
        assert_eq!(episode.still_path.as_deref(), Some("/still.jpg"));
        assert_eq!(episode.air_date.as_deref(), Some("2011-04-17"));
        assert_eq!(episode.episode_number, 1);
        assert_eq!(episode.season_number, 1);
        assert_eq!(episode.vote_average, Some(7.8));
    }
}
