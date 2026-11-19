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

/// A movie's full record (`/movie/{id}?append_to_response=alternative_titles,external_ids`).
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
    #[serde(default)]
    pub alternative_titles: AlternativeTitles,
    #[serde(default)]
    pub external_ids: ExternalIds,
}

/// A series' full record (`/tv/{id}?append_to_response=alternative_titles,translations,external_ids`).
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
    #[serde(default)]
    pub genres: Vec<Genre>,
    #[serde(default)]
    pub seasons: Vec<Season>,
    #[serde(default)]
    pub alternative_titles: AlternativeTitles,
    #[serde(default)]
    pub translations: Translations,
    #[serde(default)]
    pub external_ids: ExternalIds,
}

/// One genre a title belongs to.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct Genre {
    pub id: u32,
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
    pub iso_3166_1: String,
    #[serde(default)]
    pub data: TranslationData,
}

/// The translated text of one language.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct TranslationData {
    pub name: Option<String>,
}

/// One season in a series record.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct Season {
    pub season_number: u32,
    #[serde(default)]
    pub episode_count: u32,
}

/// The `external_ids` block of a movie or a series.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct ExternalIds {
    pub imdb_id: Option<String>,
    pub tvdb_id: Option<u32>,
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

/// Reads the year out of an ISO date such as `2010-07-16`.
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
        let page: Page<MovieSummary> = serde_json::from_str(r#"{"results":[]}"#).expect("a page");
        assert_eq!(page.page, 1);
        assert_eq!(page.total_pages, 0);
    }
}
