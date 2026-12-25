//! Contract tests of the TMDB plugin against a local fake: the mapping, the
//! caching and the failure answers.

// Test code: the workspace lints allow these only inside #[test] functions,
// but a fake server needs them in its helpers too.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use flasharr_core::{
    domain::{
        media::{ExternalIds, MediaKind, MediaRef},
        time::Timestamp,
        CoreError,
    },
    ports::{MetadataCache, MetadataProvider, Secret},
};
use flasharr_providers::tmdb::{client::TmdbClient, provider::TmdbProvider};
use reqwest::Url;

mod common;
use common::fake_tmdb;

/// A cache that keeps everything in memory and counts the reads and writes.
#[derive(Default)]
struct FakeCache {
    entries: Mutex<Vec<(String, String, i64)>>,
    reads: Mutex<usize>,
    writes: Mutex<usize>,
}

#[async_trait]
impl MetadataCache for FakeCache {
    async fn get(&self, key: &str) -> Result<Option<String>, CoreError> {
        *self.reads.lock().unwrap() += 1;
        let entries = self.entries.lock().unwrap();
        Ok(entries
            .iter()
            .find(|(stored, _, _)| stored == key)
            .map(|(_, value, _)| value.clone()))
    }

    async fn put(&self, key: &str, value: &str, expires_at: Timestamp) -> Result<(), CoreError> {
        *self.writes.lock().unwrap() += 1;
        let mut entries = self.entries.lock().unwrap();
        entries.retain(|(stored, _, _)| stored != key);
        entries.push((key.to_owned(), value.to_owned(), expires_at.millis()));
        Ok(())
    }

    async fn remove_expired(&self, now: Timestamp) -> Result<u64, CoreError> {
        let mut entries = self.entries.lock().unwrap();
        let before = entries.len();
        entries.retain(|(_, _, expires_at)| *expires_at > now.millis());
        Ok(u64::try_from(before - entries.len()).unwrap_or(0))
    }
}

async fn provider(cache: Arc<FakeCache>) -> TmdbProvider {
    let base = Url::parse(&fake_tmdb::start().await).unwrap();
    let client = TmdbClient::new(base, Secret::new("test-key"), cache).unwrap();
    TmdbProvider::new(client)
}

fn movie_ref() -> MediaRef {
    MediaRef {
        kind: MediaKind::Movie,
        ids: ExternalIds {
            tmdb: Some(550),
            tvdb: None,
            imdb: None,
        },
        title: "Fight Club".to_owned(),
        year: Some(1999),
    }
}

#[tokio::test]
async fn details_of_a_movie_carry_aliases_and_ids() {
    let cache = Arc::new(FakeCache::default());
    let provider = provider(Arc::clone(&cache)).await;
    let details = provider.details(&movie_ref()).await.unwrap();
    assert_eq!(details.media.title, "Fight Club");
    assert_eq!(details.media.year, Some(1999));
    assert_eq!(details.media.ids.imdb.as_deref(), Some("tt0137523"));
    assert!(details.aliases.contains(&"Клуб бійців".to_owned()));
}

#[tokio::test]
async fn details_of_a_series_carry_seasons_and_translations() {
    let cache = Arc::new(FakeCache::default());
    let provider = provider(cache).await;
    let media = MediaRef {
        kind: MediaKind::Series,
        ids: ExternalIds {
            tmdb: Some(1399),
            tvdb: None,
            imdb: None,
        },
        title: "Game of Thrones".to_owned(),
        year: Some(2011),
    };
    let details = provider.details(&media).await.unwrap();
    assert_eq!(details.media.ids.tvdb, Some(121361));
    assert_eq!(details.seasons.len(), 2, "season 0 is not a season");
    assert!(details
        .aliases
        .contains(&"Cuộc chiến ngôi vương".to_owned()));
}

#[tokio::test]
async fn season_details_parses_fixture_and_maps_episodes() {
    let cache = Arc::new(FakeCache::default());
    let provider = provider(cache).await;
    let media = MediaRef {
        kind: MediaKind::Series,
        ids: ExternalIds {
            tmdb: Some(1399),
            tvdb: None,
            imdb: None,
        },
        title: "Game of Thrones".to_owned(),
        year: Some(2011),
    };
    let details = provider.season_details(&media, 1).await.unwrap();
    assert_eq!(details.season.number, 1);
    assert_eq!(details.season.name.as_deref(), Some("Season 1"));
    assert_eq!(details.episodes.len(), 2);
    let first = &details.episodes[0];
    assert_eq!(first.id, Some(63056));
    assert_eq!(first.name, "Winter Is Coming");
    assert_eq!(
        first.overview.as_deref(),
        Some("Lord Eddard Stark is troubled by the arrival of King Robert Baratheon.")
    );
    assert_eq!(
        first.still_path.as_deref(),
        Some("/x7kdJwPjMlYKjFqZlVYlVYlVYlV.jpg")
    );
    assert_eq!(first.air_date.as_deref(), Some("2011-04-17"));
    assert_eq!(first.episode_number, 1);
    assert_eq!(first.season_number, 1);
    assert_eq!(first.vote_average, Some(7.8));
}

#[tokio::test]
async fn a_second_call_comes_from_the_cache() {
    let cache = Arc::new(FakeCache::default());
    let provider = provider(Arc::clone(&cache)).await;
    provider.details(&movie_ref()).await.unwrap();
    assert_eq!(*cache.writes.lock().unwrap(), 1);
    provider.details(&movie_ref()).await.unwrap();
    assert_eq!(
        *cache.writes.lock().unwrap(),
        1,
        "the second call did not reach the provider again"
    );
    assert_eq!(*cache.reads.lock().unwrap(), 2);
}

#[tokio::test]
async fn a_title_without_a_tmdb_id_is_resolved_first() {
    let cache = Arc::new(FakeCache::default());
    let provider = provider(cache).await;
    let media = MediaRef {
        kind: MediaKind::Movie,
        ids: ExternalIds {
            tmdb: None,
            tvdb: None,
            imdb: Some("tt0137523".to_owned()),
        },
        title: "Fight Club".to_owned(),
        year: None,
    };
    let details = provider.details(&media).await.unwrap();
    assert_eq!(details.media.ids.tmdb, Some(550));
}

#[tokio::test]
async fn a_title_the_provider_does_not_know_is_not_found() {
    let cache = Arc::new(FakeCache::default());
    let provider = provider(cache).await;
    let media = MediaRef {
        kind: MediaKind::Movie,
        ids: ExternalIds {
            tmdb: Some(999_999),
            tvdb: None,
            imdb: None,
        },
        title: "Nothing".to_owned(),
        year: None,
    };
    let error = provider.details(&media).await.unwrap_err();
    assert_eq!(error.class(), &flasharr_core::domain::ErrorClass::NotFound);
}

#[tokio::test]
async fn resolve_ids_returns_what_the_provider_knows() {
    let cache = Arc::new(FakeCache::default());
    let provider = provider(cache).await;
    let ids = ExternalIds {
        tmdb: None,
        tvdb: None,
        imdb: Some("tt0944947".to_owned()),
    };
    let resolved = provider.resolve_ids(MediaKind::Series, &ids).await.unwrap();
    assert_eq!(resolved.tmdb, Some(1399));
    assert_eq!(resolved.imdb.as_deref(), Some("tt0944947"), "no id is lost");
}


#[tokio::test]
async fn credits_endpoints_map_movie_season_aggregate_and_episode() {
    let cache = Arc::new(FakeCache::default());
    let provider = provider(cache).await;

    let m = provider.movie_credits(&movie_ref()).await.unwrap();
    assert_eq!(m.source, "TMDB");
    assert_eq!(m.cast.len(), 1);
    assert_eq!(m.cast[0].name, "Edward Norton");
    assert_eq!(m.cast[0].character.as_deref(), Some("The Narrator"));
    assert_eq!(m.cast[0].credit_group, "cast");
    assert_eq!(
        m.cast[0].profile_path.as_deref(),
        Some("/5XBzD5WuTyVQZeS4VI25z2moMeY.jpg")
    );
    assert_eq!(m.cast[0].gender, Some(2));

    let peppa = MediaRef {
        kind: MediaKind::Series,
        ids: ExternalIds {
            tmdb: Some(12225),
            tvdb: None,
            imdb: None,
        },
        title: "Peppa Pig".to_owned(),
        year: None,
    };

    let agg = provider.season_aggregate_credits(&peppa, 3).await.unwrap();
    assert_eq!(agg.season_number, Some(3));
    assert_eq!(agg.season_aggregate_cast.len(), 3);
    assert_eq!(agg.season_aggregate_cast[0].name, "Morwenna Banks");
    assert_eq!(agg.season_aggregate_cast[0].roles.len(), 2);
    assert_eq!(agg.season_aggregate_cast[0].credit_group, "season_aggregate");
    assert_eq!(
        agg.season_aggregate_cast[0].profile_path.as_deref(),
        Some("/morwenna.jpg")
    );
    assert_eq!(agg.season_aggregate_cast[0].gender, Some(1));

    let ep = provider.episode_credits(&peppa, 3, 1).await.unwrap();
    assert_eq!(ep.season_number, Some(3));
    assert_eq!(ep.episode_number, Some(1));
    assert_eq!(ep.cast.len(), 2);
    assert_eq!(ep.guest_stars.len(), 1);
    assert_eq!(ep.guest_stars[0].credit_group, "guest_star");
}
