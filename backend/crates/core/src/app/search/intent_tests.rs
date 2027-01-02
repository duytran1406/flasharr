#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Tests of query building (B-SRCH-05: a source that cannot answer is never
//! called; B-SRCH-27's needs_external_ids rule).

use super::*;
use crate::domain::media::{ExternalIds, MediaKind, MediaRef, Target};

fn movie_ref() -> MediaRef {
    MediaRef {
        kind: MediaKind::Movie,
        ids: ExternalIds {
            tmdb: Some(27205),
            tvdb: None,
            imdb: None,
        },
        title: "Inception".into(),
        year: Some(2010),
    }
}

fn series_ref() -> MediaRef {
    MediaRef {
        kind: MediaKind::Series,
        ids: ExternalIds::default(),
        title: " Severance ".into(),
        year: None,
    }
}

fn all_caps() -> SearchCaps {
    SearchCaps {
        movies: true,
        episodes: true,
        season_packs: true,
        needs_external_ids: false,
    }
}

#[test]
fn a_source_that_can_answer_gets_the_query_unchanged() {
    let intent = SearchIntent::from_media(movie_ref(), Target::Movie, vec!["Khatarnak".into()]);
    let query = intent.query_for(&all_caps()).unwrap();
    assert_eq!(query.media.title, "Inception");
    assert_eq!(query.target, Target::Movie);
    assert_eq!(query.aliases, vec!["Khatarnak".to_owned()]);
}

#[test]
fn a_source_without_the_capability_is_skipped() {
    let movie = SearchIntent::from_media(movie_ref(), Target::Movie, Vec::new());
    let mut caps = all_caps();
    caps.movies = false;
    assert!(movie.query_for(&caps).is_none());

    let episode = SearchIntent::from_media(
        series_ref(),
        Target::Episode {
            season: 1,
            episode: 2,
        },
        Vec::new(),
    );
    let mut caps = all_caps();
    caps.episodes = false;
    assert!(episode.query_for(&caps).is_none());

    let season = SearchIntent::from_media(series_ref(), Target::Season { season: 1 }, Vec::new());
    let mut caps = all_caps();
    caps.season_packs = false;
    assert!(season.query_for(&caps).is_none());
}

#[test]
fn a_source_that_needs_ids_is_skipped_when_none_is_known() {
    // B-SRCH-27: never send an IMDb id to an add-on that declares only TMDB
    // prefixes; the search service's half is to not call it at all.
    let intent = SearchIntent::from_media(series_ref(), Target::Season { season: 1 }, Vec::new());
    let mut caps = all_caps();
    caps.needs_external_ids = true;
    assert!(intent.query_for(&caps).is_none());
}

#[test]
fn a_source_that_needs_ids_is_called_when_one_is_known() {
    let intent = SearchIntent::from_media(movie_ref(), Target::Movie, Vec::new());
    let mut caps = all_caps();
    caps.needs_external_ids = true;
    let query = intent.query_for(&caps).unwrap();
    assert_eq!(query.media.ids.tmdb, Some(27205));
}

#[test]
fn free_text_is_a_movie_intent_without_ids_or_aliases() {
    let intent = SearchIntent::free_text("anything the user typed".into());
    let query = intent.query_for(&all_caps()).unwrap();
    assert_eq!(query.media.title, "anything the user typed");
    assert_eq!(query.media.ids.tmdb, None);
    assert!(query.aliases.is_empty());
}

#[test]
fn a_season_is_expanded_into_one_query_per_episode_for_an_episode_only_source() {
    // B-SRCH-15: a source that cannot search season packs but can search
    // episodes is asked once per episode of the wanted season.
    let intent = SearchIntent {
        media: series_ref(),
        target: Target::Season { season: 2 },
        aliases: Vec::new(),
        season_episodes: Some(3),
        collection: None,
    };
    let mut caps = all_caps();
    caps.season_packs = false;
    let queries = intent.queries_for(&caps);
    assert_eq!(queries.len(), 3);
    for (index, query) in queries.iter().enumerate() {
        assert_eq!(
            query.target,
            Target::Episode {
                season: 2,
                episode: index as u32 + 1
            }
        );
    }
}

#[test]
fn a_season_without_an_episode_count_skips_the_episode_only_source() {
    // Without the metadata's episode count the source is not asked blindly.
    let intent = SearchIntent {
        media: series_ref(),
        target: Target::Season { season: 2 },
        aliases: Vec::new(),
        season_episodes: None,
        collection: None,
    };
    let mut caps = all_caps();
    caps.season_packs = false;
    assert!(intent.queries_for(&caps).is_empty());
}

#[test]
fn a_source_that_searches_seasons_gets_one_season_query() {
    let intent = SearchIntent {
        media: series_ref(),
        target: Target::Season { season: 2 },
        aliases: Vec::new(),
        season_episodes: Some(3),
        collection: None,
    };
    let queries = intent.queries_for(&all_caps());
    assert_eq!(queries.len(), 1);
    assert_eq!(queries[0].target, Target::Season { season: 2 });
}

#[test]
fn the_details_add_the_aliases_and_the_season_episode_count() {
    // B-SRCH-06/B-SRCH-07: the resolved aliases and the episode count reach
    // the intent, so the fan-out never asks again.
    let details = crate::ports::MediaDetails {
        media: series_ref(),
        original_title: None,
        aliases: vec!["Severed".into(), "  ".into(), "Severance".into()],
        overview: None,
        poster: None,
        backdrop: None,
        release_date: None,
        vote_average: None,
        genre_ids: Vec::new(),
        seasons: vec![crate::ports::SeasonInfo {
            number: 1,
            episode_count: 9,
            ..Default::default()
        }],
        ..Default::default()
    };
    let intent = SearchIntent::from_media(series_ref(), Target::Season { season: 1 }, Vec::new())
        .with_details(&details);
    assert_eq!(intent.aliases, vec!["Severed".to_owned()]);
    assert_eq!(intent.season_episodes, Some(9));
}

#[test]
fn with_details_merges_missing_external_ids_year_and_original_title() {
    let detail_page_ref = MediaRef {
        kind: MediaKind::Movie,
        ids: ExternalIds {
            tmdb: Some(265712),
            tvdb: None,
            imdb: None,
        },
        title: "Stand by Me Doraemon".into(),
        year: Some(2014),
    };
    let details = crate::ports::MediaDetails {
        media: MediaRef {
            kind: MediaKind::Movie,
            ids: ExternalIds {
                tmdb: Some(265712),
                tvdb: None,
                imdb: Some("tt3331846".into()),
            },
            title: "Stand by Me Doraemon".into(),
            year: Some(2014),
        },
        original_title: Some("STAND BY ME ドラえもん".into()),
        aliases: vec!["Doraemon: Đôi Bạn Thân".into()],
        ..Default::default()
    };
    let intent =
        SearchIntent::from_media(detail_page_ref, Target::Movie, Vec::new()).with_details(&details);
    assert_eq!(intent.media.ids.tmdb, Some(265712));
    assert_eq!(intent.media.ids.imdb.as_deref(), Some("tt3331846"));
    assert_eq!(intent.media.year, Some(2014));
    assert_eq!(
        intent.aliases,
        vec![
            "STAND BY ME ドラえもん".to_owned(),
            "Doraemon: Đôi Bạn Thân".to_owned(),
        ]
    );
}

#[test]
fn zero_episode_count_from_tvdb_does_not_overwrite_positive_tmdb_count() {
    let tmdb = crate::ports::MediaDetails {
        media: MediaRef {
            kind: MediaKind::Series,
            ids: ExternalIds {
                tmdb: Some(115785),
                tvdb: None,
                imdb: Some("tt6356032".into()),
            },
            title: "Chi's Sweet Adventure".into(),
            year: Some(2016),
        },
        seasons: vec![crate::ports::SeasonInfo {
            number: 3,
            episode_count: 12,
            ..Default::default()
        }],
        ..Default::default()
    };
    let tvdb_zero = crate::ports::MediaDetails {
        media: MediaRef {
            kind: MediaKind::Series,
            ids: ExternalIds {
                tmdb: None,
                tvdb: Some(332463),
                imdb: Some("tt6356032".into()),
            },
            title: "Chi's Sweet Adventure".into(),
            year: Some(2016),
        },
        seasons: vec![crate::ports::SeasonInfo {
            number: 3,
            episode_count: 0,
            ..Default::default()
        }],
        ..Default::default()
    };

    let tmdb_first = SearchIntent::from_media(series_ref(), Target::Season { season: 3 }, Vec::new())
        .with_details(&tmdb)
        .with_details(&tvdb_zero);
    assert_eq!(tmdb_first.season_episodes, Some(12));

    let tvdb_first = SearchIntent::from_media(series_ref(), Target::Season { season: 3 }, Vec::new())
        .with_details(&tvdb_zero)
        .with_details(&tmdb);
    assert_eq!(tvdb_first.season_episodes, Some(12));
}
