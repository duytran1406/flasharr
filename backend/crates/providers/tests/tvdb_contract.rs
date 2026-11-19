//! Contract tests of the TVDB plugin against a local fake: login, the token,
//! series details with aliases and seasons, and id resolution.

// Test code: the workspace lints allow these only inside #[test] functions,
// but a fake server needs them in its helpers too.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::Arc;

use flasharr_core::{
    domain::{
        media::{ExternalIds, MediaKind, MediaRef},
        ErrorClass,
    },
    ports::{MetadataProvider, Secret},
};
use flasharr_providers::tvdb::{client::TvdbClient, provider::TvdbProvider};
use reqwest::Url;

mod common;
use common::fake_tvdb;

async fn provider() -> TvdbProvider {
    let base = Url::parse(&fake_tvdb::start().await).unwrap();
    let client = TvdbClient::new(base, Secret::new("test-key"), Arc::new(NoCache)).unwrap();
    TvdbProvider::new(client)
}

fn series_ref() -> MediaRef {
    MediaRef {
        kind: MediaKind::Series,
        ids: ExternalIds {
            tmdb: None,
            tvdb: Some(121361),
            imdb: None,
        },
        title: "Game of Thrones".to_owned(),
        year: Some(2011),
    }
}

/// A cache that keeps nothing.
struct NoCache;

#[async_trait::async_trait]
impl flasharr_core::ports::MetadataCache for NoCache {
    async fn get(&self, _key: &str) -> Result<Option<String>, flasharr_core::domain::CoreError> {
        Ok(None)
    }

    async fn put(
        &self,
        _key: &str,
        _value: &str,
        _expires_at: flasharr_core::domain::Timestamp,
    ) -> Result<(), flasharr_core::domain::CoreError> {
        Ok(())
    }

    async fn remove_expired(
        &self,
        _now: flasharr_core::domain::Timestamp,
    ) -> Result<u64, flasharr_core::domain::CoreError> {
        Ok(0)
    }
}

#[tokio::test]
async fn details_of_a_series_carry_aliases_and_season_counts() {
    let provider = provider().await;
    let details = provider.details(&series_ref()).await.unwrap();
    assert_eq!(details.media.title, "Game of Thrones");
    assert_eq!(details.media.year, Some(2011));
    assert_eq!(details.media.ids.tvdb, Some(121361));
    assert_eq!(
        details.seasons,
        vec![
            flasharr_core::ports::SeasonInfo {
                number: 1,
                episode_count: 2,
                ..Default::default()
            },
            flasharr_core::ports::SeasonInfo {
                number: 2,
                episode_count: 0,
                ..Default::default()
            }
        ]
    );
    assert!(details.aliases.contains(&"권력의 게임".to_owned()));
    assert!(details
        .aliases
        .contains(&"Cuộc chiến ngôi vương".to_owned()));
}

#[tokio::test]
async fn details_of_a_movie_is_unavailable_not_an_empty_record() {
    let provider = provider().await;
    let error = provider
        .details(&MediaRef {
            kind: MediaKind::Movie,
            ids: ExternalIds::default(),
            title: "Any".to_owned(),
            year: None,
        })
        .await
        .unwrap_err();
    assert_eq!(error.class(), &ErrorClass::Unavailable);
}

#[tokio::test]
async fn an_imdb_id_resolves_to_a_tvdb_id() {
    let provider = provider().await;
    let ids = ExternalIds {
        tmdb: None,
        tvdb: None,
        imdb: Some("tt0944947".to_owned()),
    };
    let resolved = provider.resolve_ids(MediaKind::Series, &ids).await.unwrap();
    assert_eq!(resolved.tvdb, Some(121361));
}

#[tokio::test]
async fn a_series_the_provider_does_not_know_is_not_found() {
    let provider = provider().await;
    let error = provider
        .details(&MediaRef {
            kind: MediaKind::Series,
            ids: ExternalIds {
                tvdb: Some(999_999),
                ..ExternalIds::default()
            },
            title: "Nothing".to_owned(),
            year: None,
        })
        .await
        .unwrap_err();
    assert_eq!(error.class(), &ErrorClass::NotFound);
}

#[tokio::test]
async fn a_wrong_key_is_an_auth_error() {
    let base = Url::parse(&fake_tvdb::start().await).unwrap();
    let client = TvdbClient::new(base, Secret::new("bad-key"), Arc::new(NoCache)).unwrap();
    let error = client.login().await.unwrap_err();
    assert_eq!(error.class(), &ErrorClass::Auth);
}

#[tokio::test]
async fn discover_is_unavailable_not_an_empty_list() {
    let provider = provider().await;
    let query = flasharr_core::ports::DiscoverQuery {
        kind: MediaKind::Series,
        list: "trending".to_owned(),
        genre_ids: vec![],
        year: None,
        query: None,
        source_id: None,
        page: 1,
    };
    let error = provider.discover(&query).await.unwrap_err();
    assert_eq!(error.class(), &ErrorClass::Unavailable);
}
