//! TVDB records to the port's domain types.
//!
//! TVDB is primary for TV series. `specs/search.md` rule 14 says TVDB is
//! primary; TMDB fills gaps. The mapper here collects the enrichment a TVDB
//! record can supply: the official title, aliases and translated names, the
//! year, and the season list (from `/extended`, which carries the season list
//! directly, so there is no separate season-list call).

use flasharr_core::{
    domain::media::{ExternalIds, MediaKind, MediaRef},
    ports::{MediaDetails, MediaSummary, SeasonInfo},
};

use super::models::{first_name, year_of, Alias, SearchResult, SeriesRecord};

/// Details of one series from a TVDB record.
pub fn series_details(record: &SeriesRecord, tvdb_id: u64) -> MediaDetails {
    let title = record.name.as_deref().unwrap_or("").trim().to_owned();
    let media = MediaRef {
        kind: MediaKind::Series,
        ids: ExternalIds {
            tmdb: None,
            tvdb: u32::try_from(tvdb_id).ok(),
            imdb: None,
        },
        title: title.clone(),
        year: year_of(record),
    };
    let mut aliases = alias_names(&record.aliases);
    for name in translated_names(record) {
        aliases.push(name);
    }
    if let Some(original) = first_name(&record.name_translations) {
        aliases.push(original);
    }
    MediaDetails {
        media,
        original_title: first_name(&record.name_translations),
        aliases: dedupe(aliases),
        overview: None,
        poster: record.image.clone(),
        backdrop: None,
        release_date: None,
        vote_average: None,
        genre_ids: Vec::new(),
        seasons: seasons_of(record, &[]),
        ..Default::default()
    }
}

/// Details of one series, with the episode count of each season.
pub fn series_details_with_counts(
    record: &SeriesRecord,
    tvdb_id: u64,
    counts: &[(u32, u32)],
) -> MediaDetails {
    let mut details = series_details(record, tvdb_id);
    details.seasons = seasons_of(record, counts);
    details
}

/// A summary from a TVDB search result.
pub fn search_summary(result: &SearchResult) -> Option<MediaSummary> {
    let name = result.name.as_deref()?.trim();
    if name.is_empty() {
        return None;
    }
    let tvdb: Option<u32> = result
        .tvdb_id
        .as_deref()
        .and_then(|id| id.trim().parse().ok());
    Some(MediaSummary {
        media: MediaRef {
            kind: MediaKind::Series,
            ids: ExternalIds {
                tmdb: None,
                tvdb,
                imdb: None,
            },
            title: name.to_owned(),
            year: result.year.as_deref().and_then(|y| y.trim().parse().ok()),
        },
        original_title: None,
        overview: None,
        poster: result.image_url.clone(),
        backdrop: None,
        release_date: None,
        rating: None,
        genre_ids: Vec::new(),
    })
}

/// The season numbers of a series from the extended record, ignoring specials
/// (season 0), as the legacy episode index did.
pub fn season_numbers(record: &SeriesRecord) -> Vec<u32> {
    record
        .seasons
        .as_deref()
        .unwrap_or(&[])
        .iter()
        .filter(|season| season.number > 0)
        .map(|season| season.number)
        .collect()
}

/// The seasons of a series, with the episode count of each.
pub fn seasons_of(record: &SeriesRecord, counts: &[(u32, u32)]) -> Vec<SeasonInfo> {
    season_numbers(record)
        .into_iter()
        .map(|number| SeasonInfo {
            number,
            episode_count: counts
                .iter()
                .find(|(season, _)| *season == number)
                .map(|(_, count)| *count)
                .unwrap_or(0),
            name: None,
            overview: None,
            poster: None,
            air_date: None,
        })
        .collect()
}

fn alias_names(aliases: &[Alias]) -> Vec<String> {
    aliases
        .iter()
        .filter_map(|alias| alias.name.as_deref())
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
        .collect()
}

fn translated_names(record: &SeriesRecord) -> Vec<String> {
    record
        .translations
        .values()
        .filter_map(|translation| {
            translation["name"]
                .as_str()
                .map(str::trim)
                .filter(|name| !name.is_empty())
                .map(str::to_owned)
        })
        .collect()
}

fn dedupe(titles: Vec<String>) -> Vec<String> {
    let mut seen: Vec<String> = Vec::with_capacity(titles.len());
    for title in titles.into_iter().map(|t| t.trim().to_owned()) {
        if title.is_empty() || seen.contains(&title) {
            continue;
        }
        seen.push(title);
    }
    seen
}

#[cfg(test)]
mod tests {
    use super::*;

    fn got_record() -> SeriesRecord {
        serde_json::from_value(serde_json::json!({
            "id": 121361,
            "name": "Game of Thrones",
            "nameTranslations": ["Game of Thrones", "權力遊戲"],
            "image": "https://artworks.thetvdb.com/banners/posters/121361-1.jpg",
            "year": "2011",
            "aliases": [
                { "name": "권력의 게임", "language": "kor" }
            ],
            "translations": {
                "vie": { "name": "Cuộc chiến ngôi vương" },
                "kor": { "name": "" }
            },
            "seasons": [
                { "id": 1, "number": 0 },
                { "id": 2, "number": 1 },
                { "id": 3, "number": 2 }
            ]
        }))
        .unwrap()
    }

    #[test]
    fn series_maps_with_aliases_and_year() {
        let details = series_details(&got_record(), 121361);
        assert_eq!(details.media.title, "Game of Thrones");
        assert_eq!(details.media.year, Some(2011));
        assert_eq!(details.media.ids.tvdb, Some(121361));
        assert_eq!(details.media.ids.tmdb, None);
        assert!(
            details.seasons.len() == 2,
            "season 0 excluded, two regular seasons"
        );
        assert!(
            details.aliases.iter().any(|alias| alias == "권력의 게임"),
            "Korean alias present"
        );
        assert!(
            details
                .aliases
                .iter()
                .any(|alias| alias == "Cuộc chiến ngôi vương"),
            "Vietnamese translation present"
        );
        assert!(
            !details.aliases.iter().any(|alias| alias.is_empty()),
            "empty translations dropped"
        );
    }

    #[test]
    fn search_summary_maps_the_tvdb_id() {
        let result: SearchResult = serde_json::from_value(serde_json::json!({
            "tvdbId": "121361",
            "name": "Game of Thrones",
            "year": "2011"
        }))
        .unwrap();
        let summary = search_summary(&result).unwrap();
        assert_eq!(summary.media.ids.tvdb, Some(121361));
        assert_eq!(summary.media.year, Some(2011));
        let no_name: SearchResult =
            serde_json::from_value(serde_json::json!({ "name": null })).unwrap();
        assert!(search_summary(&no_name).is_none());
    }
}
