//! Tests of `FshareSearch` against the in-memory `CatalogIndex`.

use std::sync::Arc;

use flasharr_core::{
    domain::{
        ids::SourceId,
        locator::{Locator, SensitiveUrl},
        media::{ExternalIds, MediaKind, MediaRef, Target},
    },
    ports::{search::SearchQuery, CatalogIndex, CatalogItem, SearchSource},
    testing::InMemoryCatalogIndex,
};

use super::*;

fn index() -> Arc<InMemoryCatalogIndex> {
    Arc::new(InMemoryCatalogIndex::new())
}

fn item(id: &str, name: &str, is_folder: bool) -> CatalogItem {
    CatalogItem {
        source_item_id: id.to_owned(),
        source_id: SourceId::new("fshare-1").unwrap(),
        name: name.to_owned(),
        locator: Locator::HostedFile {
            url: SensitiveUrl::new(format!("https://www.fshare.vn/file/{id}")),
        },
        size_bytes: Some(1_000),
        is_folder,
    }
}

fn query(title: &str, target: Target) -> SearchQuery {
    SearchQuery {
        media: MediaRef {
            kind: MediaKind::Series,
            ids: ExternalIds::default(),
            title: title.to_owned(),
            year: None,
        },
        target,
        aliases: Vec::new(),
    }
}

fn search_over(index: &Arc<InMemoryCatalogIndex>) -> FshareSearch {
    FshareSearch::new(
        SourceId::new("fshare-1").unwrap(),
        Arc::clone(index) as Arc<dyn CatalogIndex>,
    )
}

#[tokio::test]
async fn a_movie_query_returns_file_candidates() {
    let index = index();
    index
        .upsert(&[item("A", "Inception.2010.1080p.mkv", false)])
        .await
        .unwrap();

    let results = search_over(&index)
        .search(&query("Inception", Target::Movie))
        .await
        .unwrap();

    assert_eq!(results.len(), 1);
    assert_eq!(results[0].name, "Inception.2010.1080p.mkv");
    assert!(matches!(results[0].locator, Locator::HostedFile { .. }));
}

#[tokio::test]
async fn non_media_and_unsafe_names_are_skipped() {
    let index = index();
    index
        .upsert(&[
            item("A", "Inception.2010.exe", false),
            item("B", "Inception.2010.nfo", false),
            item("C", "Inception.2010.mkv", false),
            item("D", "Inception.2010.zip", false),
        ])
        .await
        .unwrap();

    let results = search_over(&index)
        .search(&query("Inception", Target::Movie))
        .await
        .unwrap();

    assert_eq!(results.len(), 2);
    assert!(results
        .iter()
        .all(|c| c.name.ends_with(".mkv") || c.name.ends_with(".zip")));
}

#[tokio::test]
async fn folders_are_not_candidates() {
    let index = index();
    index
        .upsert(&[
            item("F", "Inception folder", true),
            item("C", "Inception.2010.mkv", false),
        ])
        .await
        .unwrap();

    let results = search_over(&index)
        .search(&query("Inception", Target::Movie))
        .await
        .unwrap();

    assert_eq!(results.len(), 1);
    assert_eq!(results[0].name, "Inception.2010.mkv");
}

#[tokio::test]
async fn an_episode_query_is_expanded_into_variants() {
    let index = index();
    // The index holds "Show S1 E2", which only a variant of "Show S01E02" finds.
    index
        .upsert(&[item("A", "Show S1 E2 1080p.mkv", false)])
        .await
        .unwrap();

    let target = Target::Episode {
        season: 1,
        episode: 2,
    };
    let results = search_over(&index)
        .search(&query("Show", target))
        .await
        .unwrap();

    assert_eq!(results.len(), 1);
}

#[tokio::test]
async fn duplicates_are_deduplicated_across_variants() {
    let index = index();
    index
        .upsert(&[item("A", "Show.S01E02.1080p.mkv", false)])
        .await
        .unwrap();

    let target = Target::Episode {
        season: 1,
        episode: 2,
    };
    let results = search_over(&index)
        .search(&query("Show", target))
        .await
        .unwrap();

    assert_eq!(results.len(), 1);
}

#[test]
fn the_capabilities_cover_movies_episodes_and_packs() {
    let index = index();
    let source = search_over(&index);
    let caps = source.capabilities();
    assert!(caps.movies && caps.episodes && caps.season_packs);
    assert!(!caps.needs_external_ids);
}

#[tokio::test]
async fn an_episode_query_does_not_match_season_only_or_other_episode_items() {
    let index = index();
    index
        .upsert(&[
            item("E2", "Show S01E02 1080p.mkv", false),
            item("E3", "Show S01E03 1080p.mkv", false),
            item("S1", "Show S01 1080p.mkv", false),
        ])
        .await
        .unwrap();

    let target = Target::Episode {
        season: 1,
        episode: 2,
    };
    let results = search_over(&index)
        .search(&query("Show", target))
        .await
        .unwrap();

    assert_eq!(results.len(), 1);
    assert_eq!(results[0].name, "Show S01E02 1080p.mkv");
}

#[tokio::test]
async fn an_empty_result_is_empty_not_an_error() {
    let index = index();
    let results = search_over(&index)
        .search(&query("Nothing", Target::Movie))
        .await
        .unwrap();
    assert!(results.is_empty());
}

#[tokio::test]
async fn movie_search_prioritizes_year_variant_over_sequel_crowding_and_checks_aliases() {
    let index = index();
    let mut items = Vec::new();
    for i in 0..220 {
        items.push(item(
            &format!("SEQ-{i}"),
            &format!("Stand.by.Me.Doraemon.2.2020.1080p.Copy{i}.mkv"),
            false,
        ));
    }
    items.push(item(
        "TARGET-2014",
        "Stand.by.Me.Doraemon.2014.1080p.BluRay.mkv",
        false,
    ));
    items.push(item(
        "TARGET-VN",
        "Doraemon.Doi.Ban.Than.2014.ViE.1080p.BluRay.mkv",
        false,
    ));
    index.upsert(&items).await.unwrap();

    let doraemon_query = SearchQuery {
        media: MediaRef {
            kind: MediaKind::Movie,
            ids: ExternalIds {
                tmdb: Some(265712),
                tvdb: None,
                imdb: Some("tt3331846".to_owned()),
            },
            title: "Stand by Me Doraemon".to_owned(),
            year: Some(2014),
        },
        target: Target::Movie,
        aliases: vec!["Doraemon: Đôi Bạn Thân".to_owned()],
    };

    let source = search_over(&index);
    assert_eq!(source.label(), "Fshare");
    let results = source.search(&doraemon_query).await.unwrap();
    assert!(
        results
            .iter()
            .any(|c| c.name == "Stand.by.Me.Doraemon.2014.1080p.BluRay.mkv"),
        "year-qualified query must surface 2014 movie before 220 sequel copies"
    );
    assert!(
        results
            .iter()
            .any(|c| c.name == "Doraemon.Doi.Ban.Than.2014.ViE.1080p.BluRay.mkv"),
        "diacritic-folded Vietnamese alias must match ASCII Vietnamese Fshare release"
    );
}
