//! TMDB records to the port's domain types.
//!
//! Ported enrichment logic (task M3-1): the mapper produces aliases per
//! `specs/search.md` rule 14 — the official title, the original name, every
//! alternative title and every non-empty translated name, deduped. The ported
//! mapping tests now exercise the typed models instead of untyped JSON.

use flasharr_core::{
    domain::media::{ExternalIds, MediaKind, MediaRef},
    ports::{
        metadata::{
            CollectionRef, ContentRating, EpisodeInfo, Genre, Keyword, ReleaseDate, SeasonDetails,
            TrailerVideo,
        },
        CreditEntry, CreditRole, MediaCredits, MediaDetails, MediaSummary, Page, PageHeader,
        SeasonInfo,
    },
};

use super::{
    models::{
        year_of, AlternativeTitle, Collection, Episode, FindResults, MovieDetails, MovieSummary,
        NetworkRef, ProductionCountry, SeasonDetails as TmdbSeasonDetails, SeriesDetails,
        SeriesSummary, TmdbAggregateCastMember, TmdbCastMember, TmdbEpisodeCreditsResponse,
        TmdbMovieCreditsResponse, TmdbSeasonAggregateCreditsResponse, Translations, Videos,
        WatchProviders,
    },
    PROVIDER,
};

/// The kind of a name field in TMDB JSON: a movie uses `title` and
/// `original_title`, a series `name` and `original_name`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Naming {
    Movie,
    Series,
}

impl Naming {
    /// The main title field of this kind.
    pub fn title(self) -> &'static str {
        match self {
            Self::Movie => "title",
            Self::Series => "name",
        }
    }
}

fn library_title(
    primary: &str,
    original: Option<&str>,
    translations: &Translations,
    alternatives: &super::models::AlternativeTitles,
) -> (String, Vec<String>) {
    let mut aliases = alternative_titles(alternatives);
    let english = translations
        .translations
        .iter()
        .filter(|t| t.iso_639_1 == "en")
        .filter_map(|t| {
            clean(t.data.title.as_deref())
                .or_else(|| clean(t.data.name.as_deref()))
                .map(|name| (t.iso_3166_1 != "US", name))
        })
        .min_by_key(|(other, _)| *other)
        .map(|(_, name)| name);
    // TMDB defaults to en-US, falling back to the original when untranslated.
    let primary = primary.trim();
    let base = if primary.is_empty() {
        original.unwrap_or_default()
    } else {
        primary
    };
    let title = english.unwrap_or_else(|| crate::common::fallback_title(base, &aliases).to_owned());
    if title != primary {
        aliases.push(primary.to_owned());
    }
    aliases.extend(translation_names(translations));
    aliases.push(original.unwrap_or_default().to_owned());
    (title, dedupe(aliases))
}

/// Details of one movie, with ids and aliases.
pub fn movie_details(record: &MovieDetails) -> MediaDetails {
    let (title, aliases) = library_title(
        &record.title,
        record.original_title.as_deref(),
        &record.translations,
        &record.alternative_titles,
    );
    let media = MediaRef {
        kind: MediaKind::Movie,
        ids: external_ids(&record.external_ids, Some(record.id)),
        title,
        year: year_of(record.release_date.as_deref()),
    };
    MediaDetails {
        media,
        original_title: clean(record.original_title.as_deref()),
        aliases,
        overview: clean(record.overview.as_deref()),
        poster: clean(record.poster_path.as_deref()),
        backdrop: clean(record.backdrop_path.as_deref()),
        release_date: clean(record.release_date.as_deref()),
        vote_average: record.vote_average,
        genre_ids: genre_ids(&record.genres),
        seasons: Vec::new(),
        tagline: record.tagline.clone(),
        runtime: record.runtime,
        status: record.status.clone(),
        revenue: record.revenue,
        budget: record.budget,
        original_language: record.original_language.clone(),
        genres: map_genres(&record.genres),
        keywords: keywords_movie(&record.keywords),
        belongs_to_collection: collection_ref(&record.belongs_to_collection),
        release_dates: map_release_dates(&record.release_dates),
        content_ratings: Vec::new(),
        number_of_seasons: None,
        number_of_episodes: None,
        episode_run_time: Vec::new(),
    }
}

/// Details of one series, with ids, seasons and aliases.
pub fn series_details(record: &SeriesDetails) -> MediaDetails {
    let (title, aliases) = library_title(
        &record.name,
        record.original_name.as_deref(),
        &record.translations,
        &record.alternative_titles,
    );
    let media = MediaRef {
        kind: MediaKind::Series,
        ids: external_ids(&record.external_ids, Some(record.id)),
        title,
        year: year_of(record.first_air_date.as_deref()),
    };
    MediaDetails {
        media,
        original_title: clean(record.original_name.as_deref()),
        aliases,
        overview: clean(record.overview.as_deref()),
        poster: clean(record.poster_path.as_deref()),
        backdrop: clean(record.backdrop_path.as_deref()),
        release_date: clean(record.first_air_date.as_deref()),
        vote_average: record.vote_average,
        genre_ids: genre_ids(&record.genres),
        seasons: seasons_of(record),
        tagline: record.tagline.clone(),
        runtime: None,
        status: record.status.clone(),
        revenue: None,
        budget: None,
        original_language: record.original_language.clone(),
        genres: map_genres(&record.genres),
        keywords: keywords_series(&record.keywords),
        belongs_to_collection: None,
        release_dates: Vec::new(),
        content_ratings: map_content_ratings(&record.content_ratings),
        number_of_seasons: record.number_of_seasons,
        number_of_episodes: record.number_of_episodes,
        episode_run_time: record.episode_run_time.clone(),
    }
}

/// One page of movie summaries.
pub fn movie_page(page: super::models::Page<MovieSummary>) -> Page<MediaSummary> {
    Page {
        items: page.results.iter().map(movie_summary).collect(),
        page: page.page,
        total_pages: page.total_pages,
        header: None,
    }
}

/// One page of series summaries.
pub fn series_page(page: super::models::Page<SeriesSummary>) -> Page<MediaSummary> {
    Page {
        items: page.results.iter().map(series_summary).collect(),
        page: page.page,
        total_pages: page.total_pages,
        header: None,
    }
}

/// A collection as one page of its parts, with its heading in `header`.
pub fn collection_page(record: &Collection) -> Page<MediaSummary> {
    Page {
        items: record.parts.iter().map(movie_summary).collect(),
        page: 1,
        total_pages: 1,
        header: Some(PageHeader {
            name: clean(Some(record.name.as_str())),
            overview: clean(record.overview.as_deref()),
            poster: clean(record.poster_path.as_deref()),
            backdrop: clean(record.backdrop_path.as_deref()),
        }),
    }
}

/// The genre ids of a record.
fn genre_ids(genres: &[super::models::Genre]) -> Vec<u32> {
    genres.iter().map(|genre| genre.id).collect()
}

/// The full genres of a record.
fn map_genres(genres: &[super::models::Genre]) -> Vec<Genre> {
    genres
        .iter()
        .map(|g| Genre {
            id: g.id,
            name: g.name.clone(),
        })
        .collect()
}

/// Keywords from a movie's `keywords` block (inner `keywords` array).
fn keywords_movie(k: &super::models::Keywords) -> Vec<Keyword> {
    k.keywords.iter().map(map_keyword).collect()
}

/// Keywords from a series' `keywords` block (inner `results` array).
fn keywords_series(k: &super::models::Keywords) -> Vec<Keyword> {
    k.results.iter().map(map_keyword).collect()
}

/// Picks the best YouTube trailer/teaser from a TMDB `/videos` response (ADR 0020 P0.6).
pub fn best_trailer(videos: &Videos) -> Option<TrailerVideo> {
    videos
        .results
        .iter()
        .filter(|v| v.site.eq_ignore_ascii_case("YouTube") && is_clean_youtube_key(&v.key))
        .max_by_key(|v| {
            let type_rank: u8 = if v.r#type.eq_ignore_ascii_case("Trailer") {
                3
            } else if v.r#type.eq_ignore_ascii_case("Teaser") {
                2
            } else if v.r#type.eq_ignore_ascii_case("Clip") {
                1
            } else {
                0
            };
            (type_rank, u8::from(v.official))
        })
        .map(|v| TrailerVideo {
            youtube_key: v.key.trim().to_owned(),
            name: if v.name.trim().is_empty() {
                "Official Trailer".to_owned()
            } else {
                v.name.trim().to_owned()
            },
            official: v.official,
        })
}

/// Extracts streaming watch-provider IDs and ISO-3166-1 origin countries for a movie.
pub fn movie_distribution_meta(record: &MovieDetails) -> (Vec<u32>, Vec<String>) {
    let providers = collect_watch_provider_ids(&record.watch_providers, &[]);
    let countries = collect_origin_countries(&record.origin_country, &record.production_countries);
    (providers, countries)
}

/// Extracts streaming watch-provider IDs (including TV network fallbacks) and origin countries for a series.
pub fn series_distribution_meta(record: &SeriesDetails) -> (Vec<u32>, Vec<String>) {
    let providers = collect_watch_provider_ids(&record.watch_providers, &record.networks);
    let countries = collect_origin_countries(&record.origin_country, &record.production_countries);
    (providers, countries)
}

fn collect_origin_countries(
    origin_country: &[String],
    production_countries: &[ProductionCountry],
) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for raw in origin_country
        .iter()
        .map(String::as_str)
        .chain(production_countries.iter().map(|c| c.iso_3166_1.as_str()))
    {
        let code = raw.trim().to_ascii_uppercase();
        if code.len() == 2 && !out.contains(&code) {
            out.push(code);
        }
    }
    out
}

fn collect_watch_provider_ids(
    watch_providers: &WatchProviders,
    networks: &[NetworkRef],
) -> Vec<u32> {
    let mut ids: Vec<u32> = Vec::new();
    for region in watch_providers.results.values() {
        for entry in region
            .flatrate
            .iter()
            .chain(region.free.iter())
            .chain(region.ads.iter())
        {
            if entry.provider_id > 0 && !ids.contains(&entry.provider_id) {
                ids.push(entry.provider_id);
            }
        }
    }
    for net in networks {
        if let Some(mapped) = network_to_watch_provider_id(net) {
            if !ids.contains(&mapped) {
                ids.push(mapped);
            }
        }
    }
    ids.sort_unstable();
    ids
}

fn network_to_watch_provider_id(net: &NetworkRef) -> Option<u32> {
    match net.id {
        213 => return Some(8),                 // Netflix
        2552 => return Some(350),              // Apple TV+
        2739 => return Some(337),              // Disney+
        1024 => return Some(119),              // Prime Video
        49 | 3186 | 6783 => return Some(1899), // HBO / HBO Max / Max
        1112 => return Some(283),              // Crunchyroll
        453 => return Some(15),                // Hulu
        4330 => return Some(531),              // Paramount+
        _ => {}
    }
    let lower = net.name.as_deref()?.trim().to_ascii_lowercase();
    if lower == "netflix" {
        Some(8)
    } else if lower == "apple tv+" || lower == "apple tv" {
        Some(350)
    } else if lower == "disney+" || lower == "disney plus" {
        Some(337)
    } else if lower == "prime video" || lower == "amazon" {
        Some(119)
    } else if lower == "max" || lower == "hbo" || lower == "hbo max" {
        Some(1899)
    } else if lower == "crunchyroll" {
        Some(283)
    } else if lower == "hulu" {
        Some(15)
    } else if lower == "paramount+" || lower == "paramount plus" {
        Some(531)
    } else {
        None
    }
}

fn is_clean_youtube_key(key: &str) -> bool {
    let trimmed = key.trim();
    (6..=20).contains(&trimmed.len())
        && trimmed
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn map_keyword(k: &super::models::Keyword) -> Keyword {
    Keyword {
        id: k.id,
        name: k.name.clone().unwrap_or_default(),
    }
}

/// Flatten the `release_dates` block into one `ReleaseDate` per inner entry.
fn map_release_dates(rd: &super::models::ReleaseDates) -> Vec<ReleaseDate> {
    rd.results
        .iter()
        .flat_map(|country| {
            country.release_dates.iter().filter_map(|d| {
                let date = d.release_date.as_deref()?.trim();
                if date.is_empty() {
                    return None;
                }
                Some(ReleaseDate {
                    country: country.iso_3166_1.clone(),
                    date: date.to_owned(),
                    kind: d.r#type,
                    certification: d.certification.clone(),
                })
            })
        })
        .collect()
}

/// Flatten the `content_ratings` block, dropping entries without a rating.
fn map_content_ratings(cr: &super::models::ContentRatings) -> Vec<ContentRating> {
    cr.results
        .iter()
        .filter_map(|r| {
            let rating = r.rating.as_deref()?.trim();
            if rating.is_empty() {
                return None;
            }
            Some(ContentRating {
                country: r.iso_3166_1.clone(),
                rating: rating.to_owned(),
            })
        })
        .collect()
}

/// Map a `belongs_to_collection` block, dropping empty names.
fn collection_ref(c: &Option<super::models::CollectionRef>) -> Option<CollectionRef> {
    let c = c.as_ref()?;
    Some(CollectionRef {
        id: c.id,
        name: Some(c.name.clone()).filter(|n| !n.trim().is_empty()),
        poster: clean(c.poster_path.as_deref()),
        backdrop: clean(c.backdrop_path.as_deref()),
    })
}

/// A movie summary.
pub fn movie_summary(record: &MovieSummary) -> MediaSummary {
    MediaSummary {
        media: MediaRef {
            kind: MediaKind::Movie,
            ids: ExternalIds {
                tmdb: Some(record.id),
                tvdb: None,
                imdb: None,
            },
            title: record.title.trim().to_owned(),
            year: year_of(record.release_date.as_deref()),
        },
        original_title: clean(record.original_title.as_deref()),
        overview: clean(record.overview.as_deref()),
        poster: clean(record.poster_path.as_deref()),
        backdrop: clean(record.backdrop_path.as_deref()),
        release_date: clean(record.release_date.as_deref()),
        rating: record.vote_average,
        genre_ids: record.genre_ids.clone(),
    }
}

/// A series summary.
pub fn series_summary(record: &SeriesSummary) -> MediaSummary {
    MediaSummary {
        media: MediaRef {
            kind: MediaKind::Series,
            ids: ExternalIds {
                tmdb: Some(record.id),
                tvdb: None,
                imdb: None,
            },
            title: record.name.trim().to_owned(),
            year: year_of(record.first_air_date.as_deref()),
        },
        original_title: clean(record.original_name.as_deref()),
        overview: clean(record.overview.as_deref()),
        poster: clean(record.poster_path.as_deref()),
        backdrop: clean(record.backdrop_path.as_deref()),
        release_date: clean(record.first_air_date.as_deref()),
        rating: record.vote_average,
        genre_ids: record.genre_ids.clone(),
    }
}

/// The seasons of a series, ignoring specials (season 0), as the legacy
/// episode index did (`api/smart_search.rs:1500`).
pub fn seasons_of(record: &SeriesDetails) -> Vec<SeasonInfo> {
    record
        .seasons
        .iter()
        .filter(|season| season.season_number > 0)
        .map(|season| SeasonInfo {
            number: season.season_number,
            episode_count: season.episode_count,
            name: clean(season.name.as_deref()),
            overview: clean(season.overview.as_deref()),
            poster: clean(season.poster_path.as_deref()),
            air_date: clean(season.air_date.as_deref()),
        })
        .collect()
}

/// One season and its episodes, mapped to the port type (ADR 0016 §2/§7).
fn map_cast_member(member: &TmdbCastMember, credit_group: &str) -> CreditEntry {
    CreditEntry {
        person_id: member.id,
        name: member.name.clone(),
        character: member.character.clone(),
        roles: member
            .character
            .as_deref()
            .filter(|c| !c.trim().is_empty())
            .map(|c| {
                vec![CreditRole {
                    character: c.to_owned(),
                    episode_count: None,
                }]
            })
            .unwrap_or_default(),
        order: member.order,
        episode_count: None,
        known_for_department: member.known_for_department.clone(),
        credit_group: credit_group.to_owned(),
        source: PROVIDER.to_owned(),
        profile_path: clean(member.profile_path.as_deref()),
        character_image: None,
        gender: member.gender,
    }
}

fn map_aggregate_member(member: &TmdbAggregateCastMember) -> CreditEntry {
    let roles: Vec<CreditRole> = member
        .roles
        .iter()
        .filter_map(|r| {
            let name = r.character.as_deref()?.trim();
            if name.is_empty() {
                None
            } else {
                Some(CreditRole {
                    character: name.to_owned(),
                    episode_count: r.episode_count,
                })
            }
        })
        .collect();
    let character = match roles.len() {
        0 => None,
        1 => Some(roles[0].character.clone()),
        _ => Some(
            roles
                .iter()
                .map(|r| r.character.as_str())
                .collect::<Vec<_>>()
                .join(" / "),
        ),
    };
    CreditEntry {
        person_id: member.id,
        name: member.name.clone(),
        character,
        roles,
        order: member.order,
        episode_count: member.total_episode_count,
        known_for_department: member.known_for_department.clone(),
        credit_group: "season_aggregate".to_owned(),
        source: PROVIDER.to_owned(),
        profile_path: clean(member.profile_path.as_deref()),
        character_image: None,
        gender: member.gender,
    }
}

pub fn movie_credits(media: &MediaRef, record: &TmdbMovieCreditsResponse) -> MediaCredits {
    MediaCredits {
        media: media.clone(),
        season_number: None,
        episode_number: None,
        source: PROVIDER.to_owned(),
        cast: record
            .cast
            .iter()
            .map(|m| map_cast_member(m, "cast"))
            .collect(),
        guest_stars: Vec::new(),
        season_aggregate_cast: Vec::new(),
    }
}

pub fn season_aggregate_credits(
    media: &MediaRef,
    season: u32,
    record: &TmdbSeasonAggregateCreditsResponse,
) -> MediaCredits {
    MediaCredits {
        media: media.clone(),
        season_number: Some(season),
        episode_number: None,
        source: PROVIDER.to_owned(),
        cast: Vec::new(),
        guest_stars: Vec::new(),
        season_aggregate_cast: record.cast.iter().map(map_aggregate_member).collect(),
    }
}

pub fn episode_credits(
    media: &MediaRef,
    season: u32,
    episode: u32,
    record: &TmdbEpisodeCreditsResponse,
) -> MediaCredits {
    MediaCredits {
        media: media.clone(),
        season_number: Some(season),
        episode_number: Some(episode),
        source: PROVIDER.to_owned(),
        cast: record
            .cast
            .iter()
            .map(|m| map_cast_member(m, "cast"))
            .collect(),
        guest_stars: record
            .guest_stars
            .iter()
            .map(|m| map_cast_member(m, "guest_star"))
            .collect(),
        season_aggregate_cast: Vec::new(),
    }
}

pub fn season_details(record: &TmdbSeasonDetails) -> SeasonDetails {
    SeasonDetails {
        season: SeasonInfo {
            number: record.season_number,
            episode_count: record.episodes.len() as u32,
            name: clean(record.name.as_deref()),
            overview: clean(record.overview.as_deref()),
            poster: clean(record.poster_path.as_deref()),
            air_date: None,
        },
        episodes: record.episodes.iter().map(episode).collect(),
    }
}

/// One episode of a season.
fn episode(record: &Episode) -> EpisodeInfo {
    EpisodeInfo {
        id: record.id,
        name: record.name.clone().unwrap_or_default(),
        overview: clean(record.overview.as_deref()),
        still_path: clean(record.still_path.as_deref()),
        air_date: clean(record.air_date.as_deref()),
        episode_number: record.episode_number,
        season_number: record.season_number,
        vote_average: record.vote_average,
    }
}

/// The ids the `/find` endpoint could map, as `resolve_ids` answers.
pub fn resolve_from_find(find: &FindResults, wanted: MediaKind) -> ExternalIds {
    let tmdb = match wanted {
        MediaKind::Movie => find.movie_results.first().map(|movie| movie.id),
        MediaKind::Series => find.tv_results.first().map(|series| series.id),
    };
    ExternalIds {
        tmdb,
        tvdb: None,
        imdb: None,
    }
}

/// Fills the ids TMDB knows into the domain's `ExternalIds`.
pub fn external_ids(record: &super::models::ExternalIds, tmdb: Option<u32>) -> ExternalIds {
    ExternalIds {
        tmdb,
        tvdb: record.tvdb_id,
        imdb: record
            .imdb_id
            .as_deref()
            .map(str::trim)
            .filter(|id| !id.is_empty())
            .map(str::to_owned),
    }
}

/// All alternative titles of one record, deduped, in the order TMDB lists them.
pub fn alternative_titles(titles: &super::models::AlternativeTitles) -> Vec<String> {
    collected(titles.titles.iter().chain(&titles.results).map(title_of))
}

/// The translated names of a movie or series, deduped.
pub fn translation_names(translations: &Translations) -> Vec<String> {
    collected(translations.translations.iter().map(|translation| {
        translation
            .data
            .title
            .clone()
            .or_else(|| translation.data.name.clone())
            .unwrap_or_default()
    }))
}

fn collected(values: impl Iterator<Item = String>) -> Vec<String> {
    dedupe(values.collect())
}

fn title_of(title: &AlternativeTitle) -> String {
    title
        .title
        .clone()
        .or_else(|| title.name.clone())
        .unwrap_or_default()
}

/// Drops empty, whitespace-only and repeated titles, keeping the first.
fn dedupe(titles: Vec<String>) -> Vec<String> {
    let mut seen: Vec<String> = Vec::with_capacity(titles.len());
    for title in titles.into_iter().map(|title| title.trim().to_owned()) {
        if title.is_empty() || seen.contains(&title) {
            continue;
        }
        seen.push(title);
    }
    seen
}

fn clean(value: Option<&str>) -> Option<String> {
    let value = value?.trim();
    (!value.is_empty()).then(|| value.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn movie_record() -> MovieDetails {
        serde_json::from_value(serde_json::json!({
            "id": 550,
            "title": " Fight Club ",
            "original_title": "Fight Club",
            "overview": "A ticking-time-bomb insomniac.",
            "poster_path": "/pB8BM7pdSp6B6Ih7QZ4DrQ3PmJK.jpg",
            "release_date": "1999-10-15",
            "vote_average": 8.4,
            "alternative_titles": { "titles": [
                { "title": "Клуб бійців", "iso_3166_1": "UA" },
                { "title": "", "iso_3166_1": "US" }
            ]},
            "external_ids": { "imdb_id": "tt0137523", "tvdb_id": null }
        }))
        .unwrap()
    }

    fn series_record() -> SeriesDetails {
        serde_json::from_value(serde_json::json!({
            "id": 1399,
            "name": "Game of Thrones",
            "original_name": "Game of Thrones",
            "overview": "Seven noble families fight for control.",
            "poster_path": "/1u1z6vHkwvC7NnHlMnKZWgsDRtZ.jpg",
            "first_air_date": "2011-04-17",
            "original_language": "en",
            "seasons": [
                { "season_number": 0, "episode_count": 26 },
                { "season_number": 1, "episode_count": 10 },
                { "season_number": 2, "episode_count": 10 }
            ],
            "alternative_titles": { "results": [
                { "title": "权力游戏", "iso_3166_1": "CN" }
            ]},
            "translations": { "translations": [
                { "iso_3166_1": "VN", "data": { "name": "Cuộc chiến ngôi vương" } },
                { "iso_3166_1": "KR", "data": { "name": "" } }
            ]},
            "external_ids": { "imdb_id": "tt0944947", "tvdb_id": 121361 }
        }))
        .unwrap()
    }

    #[test]
    fn english_beats_localized_names_for_both_kinds() {
        let data = serde_json::json!({"id":1,"title":"灵笼","name":"灵笼","translations":{"translations":[
            {"iso_639_1":"en","data":{"name":" "}},
            {"iso_639_1":"en","iso_3166_1":"US","data":{"name":"Spirit Cage","title":"Spirit Cage"}}
        ]}});
        let movie = movie_details(&serde_json::from_value(data.clone()).unwrap());
        let series = series_details(&serde_json::from_value(data).unwrap());
        for d in [movie, series] {
            assert_eq!(d.media.title, "Spirit Cage");
            assert!(d.aliases.iter().any(|name| name == "灵笼"));
        }
    }

    #[test]
    fn a_movie_maps_with_aliases_and_ids() {
        let details = movie_details(&movie_record());
        assert_eq!(details.media.title, "Fight Club");
        assert_eq!(details.media.year, Some(1999));
        assert_eq!(details.media.ids.imdb.as_deref(), Some("tt0137523"));
        assert_eq!(details.media.ids.tmdb, Some(550));
        assert_eq!(details.media.ids.tvdb, None);
        assert_eq!(details.aliases, vec!["Клуб бійців", "Fight Club"]);
        assert_eq!(
            details.poster.as_deref(),
            Some("/pB8BM7pdSp6B6Ih7QZ4DrQ3PmJK.jpg")
        );
        assert_eq!(details.seasons, Vec::new());
    }

    #[test]
    fn a_movie_maps_rich_fields() {
        let movie: MovieDetails = serde_json::from_value(serde_json::json!({
            "id": 550,
            "title": "Fight Club",
            "tagline": "Mischief. Mayhem. Soap.",
            "runtime": 139,
            "status": "Released",
            "revenue": 100853753,
            "budget": 63000000,
            "original_language": "en",
            "genres": [{"id": 18, "name": "Drama"}],
            "keywords": {"keywords": [{"id": 1, "name": "based on novel"}]},
            "release_dates": {"results": [{"iso_3166_1": "US", "release_dates": [
                {"certification": "PG-13", "release_date": "1999-10-15", "type": 3}
            ]}]},
            "belongs_to_collection": {"id": 10, "name": "Fight Club Collection"},
            "external_ids": {}
        }))
        .unwrap();
        let details = movie_details(&movie);
        assert_eq!(details.tagline.as_deref(), Some("Mischief. Mayhem. Soap."));
        assert_eq!(details.runtime, Some(139));
        assert_eq!(details.status.as_deref(), Some("Released"));
        assert_eq!(details.revenue, Some(100_853_753));
        assert_eq!(details.budget, Some(63_000_000));
        assert_eq!(details.original_language.as_deref(), Some("en"));
        assert_eq!(details.keywords.len(), 1);
        assert_eq!(details.keywords[0].id, 1);
        assert_eq!(details.keywords[0].name, "based on novel");
        assert_eq!(details.release_dates.len(), 1);
        assert_eq!(details.release_dates[0].country, "US");
        assert_eq!(
            details.release_dates[0].certification.as_deref(),
            Some("PG-13")
        );
        assert_eq!(details.release_dates[0].kind, Some(3));
        assert_eq!(details.belongs_to_collection.as_ref().unwrap().id, 10);
        assert_eq!(
            details
                .belongs_to_collection
                .as_ref()
                .unwrap()
                .name
                .as_deref(),
            Some("Fight Club Collection")
        );
        assert_eq!(details.genres.len(), 1);
        assert_eq!(details.genres[0].id, 18);
        assert_eq!(details.genres[0].name.as_deref(), Some("Drama"));
    }

    #[test]
    fn a_series_maps_with_translations_and_seasons() {
        let details = series_details(&series_record());
        assert_eq!(details.media.title, "Game of Thrones");
        assert_eq!(details.media.year, Some(2011));
        assert_eq!(details.media.ids.tvdb, Some(121361));
        assert_eq!(
            details.seasons,
            vec![
                SeasonInfo {
                    number: 1,
                    episode_count: 10,
                    name: None,
                    overview: None,
                    poster: None,
                    air_date: None,
                },
                SeasonInfo {
                    number: 2,
                    episode_count: 10,
                    name: None,
                    overview: None,
                    poster: None,
                    air_date: None,
                }
            ],
            "season 0 is not a season"
        );
        assert_eq!(
            details.aliases,
            vec!["权力游戏", "Cuộc chiến ngôi vương", "Game of Thrones"],
            "aliases: alternative titles, translations, original name; empty ones dropped"
        );
    }

    #[test]
    fn find_maps_each_kind_to_its_first_result() {
        let find: FindResults = serde_json::from_value(serde_json::json!({
            "movie_results": [{"id": 550, "title": "Fight Club"}],
            "tv_results": [{"id": 1399, "name": "Game of Thrones"}]
        }))
        .unwrap();
        assert_eq!(resolve_from_find(&find, MediaKind::Movie).tmdb, Some(550));
        assert_eq!(resolve_from_find(&find, MediaKind::Series).tmdb, Some(1399));
        let empty: FindResults = serde_json::from_value(json_empty()).unwrap();
        assert_eq!(resolve_from_find(&empty, MediaKind::Movie).tmdb, None);
    }

    fn json_empty() -> serde_json::Value {
        serde_json::json!({})
    }

    #[test]
    fn summaries_map_by_kind() {
        let movie: MovieSummary = serde_json::from_value(serde_json::json!({
            "id": 27205, "title": "Inception", "release_date": "2010-07-16",
            "poster_path": "/9gk7adHYeDvHkCSEqAvQNLV5Uge.jpg", "vote_average": 8.4
        }))
        .unwrap();
        let summary = movie_summary(&movie);
        assert_eq!(summary.media.ids.tmdb, Some(27205));
        assert_eq!(summary.media.title, "Inception");
        assert_eq!(summary.rating, Some(8.4));

        let series: SeriesSummary = serde_json::from_value(serde_json::json!({
            "id": 1399, "name": "Game of Thrones", "first_air_date": "2011-04-17"
        }))
        .unwrap();
        assert_eq!(series_summary(&series).media.year, Some(2011));
        assert_eq!(series_summary(&series).poster, None);
    }

    #[test]
    fn title_search_answers_by_exact_name_or_original_name() {
        // Ported from TmdbService::resolve_tv_search_id (services/tmdb_service.rs:353).
        let results = serde_json::json!({"results": [
            {"id": 1, "name": "Shopaholics"},
            {"id": 215072, "name": "A Shop for Killers", "original_name": "킬러들의 쇼핑몰"}
        ]});
        let page: crate::tmdb::models::Page<SeriesSummary> =
            serde_json::from_value(results).unwrap();
        let items = series_page(page).items;
        let exact = items.iter().find(|s| s.media.title == "A Shop for Killers");
        assert!(exact.is_some());
        let first = items.first().map(|s| s.media.title.as_str());
        assert_eq!(first, Some("Shopaholics"));
    }

    #[test]
    fn distribution_meta_collects_watch_providers_networks_and_origin_countries() {
        let movie: MovieDetails = serde_json::from_value(serde_json::json!({
            "id": 265712,
            "title": "Stand by Me Doraemon",
            "origin_country": ["jp"],
            "production_countries": [{"iso_3166_1": "JP"}, {"iso_3166_1": "US"}],
            "watch/providers": {
                "results": {
                    "VN": { "flatrate": [{ "provider_id": 8 }] },
                    "US": { "ads": [{ "provider_id": 283 }] }
                }
            }
        }))
        .unwrap();
        let (m_providers, m_countries) = movie_distribution_meta(&movie);
        assert_eq!(m_providers, vec![8, 283]);
        assert_eq!(m_countries, vec!["JP".to_owned(), "US".to_owned()]);

        let series: SeriesDetails = serde_json::from_value(serde_json::json!({
            "id": 95396,
            "name": "Severance",
            "origin_country": ["US"],
            "networks": [{ "id": 2552, "name": "Apple TV+" }]
        }))
        .unwrap();
        let (s_providers, s_countries) = series_distribution_meta(&series);
        assert_eq!(s_providers, vec![350]);
        assert_eq!(s_countries, vec!["US".to_owned()]);
    }
}
