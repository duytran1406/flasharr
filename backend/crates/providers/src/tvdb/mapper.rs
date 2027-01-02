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

use super::models::{year_of, Alias, SearchResult, SeriesRecord};

/// Details of one series from a TVDB record.
pub fn series_details(record: &SeriesRecord, tvdb_id: u64) -> MediaDetails {
    let original = record.name.as_deref().unwrap_or_default().trim();
    let mut aliases = alias_names(&record.aliases);
    let alternate_count = aliases.len();
    let mut english = None;
    // TVDB v4 nests translated records under translations.nameTranslations.
    // The top-level nameTranslations contains language codes, not titles.
    for (key, value) in &record.translations {
        let entries = match key.as_str() {
            "nameTranslations" => value.as_array().map(Vec::as_slice).unwrap_or_default(),
            _ => std::slice::from_ref(value),
        };
        for entry in entries {
            let Some(name) = entry["name"]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            else {
                continue;
            };
            if matches!(entry["language"].as_str().unwrap_or(key), "eng" | "en") {
                english.get_or_insert(name);
            }
            aliases.push(name.to_owned());
        }
    }
    let title = english
        .or_else(|| {
            record
                .aliases
                .iter()
                .filter(|a| matches!(a.language.as_deref(), Some("eng" | "en")))
                .filter_map(|a| a.name.as_deref())
                .map(str::trim)
                .find(|s| !s.is_empty())
        })
        .unwrap_or_else(|| crate::common::fallback_title(original, &aliases[..alternate_count]))
        .to_owned();
    aliases.push(original.to_owned());
    let media = MediaRef {
        kind: MediaKind::Series,
        ids: ExternalIds {
            tmdb: None,
            tvdb: u32::try_from(tvdb_id).ok(),
            imdb: imdb_id_of(record),
        },
        title,
        year: year_of(record),
    };
    MediaDetails {
        media,
        original_title: (!original.is_empty()).then(|| original.to_owned()),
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
/// (season 0) and deduplicating across season orders (Aired, Absolute, DVD).
pub fn season_numbers(record: &SeriesRecord) -> Vec<u32> {
    let mut numbers: Vec<u32> = record
        .seasons
        .as_deref()
        .unwrap_or(&[])
        .iter()
        .filter(|season| season.number > 0)
        .map(|season| season.number)
        .collect();
    numbers.sort_unstable();
    numbers.dedup();
    numbers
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

fn imdb_id_of(record: &SeriesRecord) -> Option<String> {
    let is_imdb_id = |raw: &str| {
        let trimmed = raw.trim();
        trimmed.len() >= 4
            && trimmed.starts_with("tt")
            && trimmed[2..].bytes().all(|b| b.is_ascii_digit())
    };
    let preferred = record.remote_ids.iter().find(|entry| {
        let matches_source = entry
            .source_name
            .as_deref()
            .is_some_and(|s| s.trim().eq_ignore_ascii_case("imdb"))
            || entry.kind == Some(2);
        matches_source && entry.id.as_deref().is_some_and(is_imdb_id)
    });
    preferred
        .or_else(|| {
            record
                .remote_ids
                .iter()
                .find(|entry| entry.id.as_deref().is_some_and(is_imdb_id))
        })
        .and_then(|entry| entry.id.as_deref().map(|s| s.trim().to_owned()))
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

    #[test]
    fn english_then_romanized_then_original() {
        let mut record: SeriesRecord = serde_json::from_value(serde_json::json!({
            "name":"灵笼", "nameTranslations":["deu","eng"],
            "aliases":[{"name":"Ling Long","language":"zho"}],
            "translations":{"nameTranslations":[{"language":"eng","name":" Spirit Cage "}]}
        }))
        .unwrap();
        let d = series_details(&record, 1);
        assert_eq!(d.media.title, "Spirit Cage");
        assert_eq!(d.original_title.as_deref(), Some("灵笼"));
        assert!(!d.aliases.iter().any(|a| a == "deu"));
        record.translations.clear();
        assert_eq!(series_details(&record, 1).media.title, "Ling Long");
        record.aliases.clear();
        assert_eq!(series_details(&record, 1).media.title, "灵笼");
    }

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

    #[test]
    fn series_extracts_imdb_id_from_remote_ids() {
        let record: SeriesRecord = serde_json::from_value(serde_json::json!({
            "id": 332463,
            "name": "Chi's Sweet Adventure",
            "remoteIds": [
                { "id": "tt6356032", "type": 2, "sourceName": "IMDB" },
                { "id": "115785", "type": 12, "sourceName": "TheMovieDB.com" }
            ]
        }))
        .unwrap();
        let details = series_details(&record, 332463);
        assert_eq!(details.media.ids.imdb.as_deref(), Some("tt6356032"));
    }

    #[test]
    fn season_numbers_are_deduplicated_and_sorted() {
        let record: SeriesRecord = serde_json::from_value(serde_json::json!({
            "id": 332463,
            "name": "Chi's Sweet Adventure",
            "seasons": [
                { "id": 1, "number": 0 },
                { "id": 2, "number": 1 },
                { "id": 3, "number": 2 },
                { "id": 4, "number": 1 },
                { "id": 5, "number": 0 },
                { "id": 6, "number": 3 }
            ]
        }))
        .unwrap();
        assert_eq!(season_numbers(&record), vec![1, 2, 3]);
    }
}
