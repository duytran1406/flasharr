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
