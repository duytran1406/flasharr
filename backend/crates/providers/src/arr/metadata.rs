//! `MetadataProvider` over Sonarr and Radarr.
//!
//! When no TVDB or TMDB instance is configured, the arr library managers can
//! still resolve a title from the id the *arr client sends (TVDB for Sonarr,
//! TMDB for Radarr). This is enough for the Newznab emulation's title
//! resolution in `tv_request` and `movie_request` (B-EMU-25, A-M5-2).
//!
//! `discover` is not supported: the arr API does not provide a trending list.
//! `resolve_ids` returns ids unchanged: the arr client does not cross-map
//! between catalogues.

use std::sync::Arc;

use async_trait::async_trait;
use flasharr_core::{
    domain::{
        media::{ExternalIds, MediaKind, MediaRef},
        CoreError,
    },
    ports::{DiscoverQuery, MediaDetails, MediaSummary, MetadataProvider, Page},
};

use super::{
    http::ArrClient,
    models::{ArrMovie, ArrSeries},
};

/// Metadata from a Sonarr instance (series only, by TVDB id).
pub struct SonarrMetadata {
    client: Arc<ArrClient>,
}

impl SonarrMetadata {
    pub fn new(client: Arc<ArrClient>) -> Self {
        Self { client }
    }
}

#[async_trait]
impl MetadataProvider for SonarrMetadata {
    async fn details(&self, media: &MediaRef) -> Result<MediaDetails, CoreError> {
        if media.kind != MediaKind::Series {
            return Err(CoreError::unavailable("Sonarr has no movies"));
        }
        let tvdb_id = media
            .ids
            .tvdb
            .ok_or_else(|| CoreError::not_found("Sonarr: no TVDB id to look up"))?;
        let series: ArrSeries = self
            .client
            .series_by_tvdb(tvdb_id)
            .await?
            .ok_or_else(|| CoreError::not_found("Sonarr: series not in library"))?;
        Ok(MediaDetails {
            media: MediaRef {
                kind: MediaKind::Series,
                ids: ExternalIds {
                    tvdb: Some(tvdb_id),
                    ..media.ids.clone()
                },
                title: series.title,
                year: if series.year > 0 {
                    Some(series.year)
                } else {
                    None
                },
            },
            original_title: None,
            aliases: Vec::new(),
            overview: None,
            poster: None,
            backdrop: None,
            release_date: None,
            vote_average: None,
            genre_ids: Vec::new(),
            seasons: Vec::new(),
        })
    }

    async fn discover(&self, query: &DiscoverQuery) -> Result<Page<MediaSummary>, CoreError> {
        // Sonarr and Radarr are lookup-only metadata providers; they answer
        // details and id resolution, not browse lists. Returning an empty
        // page lets the discovery service fall through to a real catalogue
        // provider (TMDB) or surface an empty list rather than 503.
        Ok(Page {
            items: Vec::new(),
            page: query.page,
            total_pages: 0,
            header: None,
        })
    }

    async fn resolve_ids(
        &self,
        _kind: MediaKind,
        ids: &ExternalIds,
    ) -> Result<ExternalIds, CoreError> {
        Ok(ids.clone())
    }
}

/// Metadata from a Radarr instance (movies only, by TMDB id).
pub struct RadarrMetadata {
    client: Arc<ArrClient>,
}

impl RadarrMetadata {
    pub fn new(client: Arc<ArrClient>) -> Self {
        Self { client }
    }
}

#[async_trait]
impl MetadataProvider for RadarrMetadata {
    async fn details(&self, media: &MediaRef) -> Result<MediaDetails, CoreError> {
        if media.kind != MediaKind::Movie {
            return Err(CoreError::unavailable("Radarr has no series"));
        }
        let tmdb_id = media
            .ids
            .tmdb
            .ok_or_else(|| CoreError::not_found("Radarr: no TMDB id to look up"))?;
        let movie: ArrMovie = self
            .client
            .movie_by_tmdb(tmdb_id)
            .await?
            .ok_or_else(|| CoreError::not_found("Radarr: movie not in library"))?;
        Ok(MediaDetails {
            media: MediaRef {
                kind: MediaKind::Movie,
                ids: ExternalIds {
                    tmdb: Some(tmdb_id),
                    ..media.ids.clone()
                },
                title: movie.title,
                year: if movie.year > 0 {
                    Some(movie.year)
                } else {
                    None
                },
            },
            original_title: None,
            aliases: Vec::new(),
            overview: None,
            poster: None,
            backdrop: None,
            release_date: None,
            vote_average: None,
            genre_ids: Vec::new(),
            seasons: Vec::new(),
        })
    }

    async fn discover(&self, query: &DiscoverQuery) -> Result<Page<MediaSummary>, CoreError> {
        // Radarr is a lookup-only metadata provider; see SonarrMetadata.
        Ok(Page {
            items: Vec::new(),
            page: query.page,
            total_pages: 0,
            header: None,
        })
    }

    async fn resolve_ids(
        &self,
        _kind: MediaKind,
        ids: &ExternalIds,
    ) -> Result<ExternalIds, CoreError> {
        Ok(ids.clone())
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use axum::{extract::Query, routing::get, Router};
    use flasharr_core::ports::Secret;
    use tokio::net::TcpListener;

    use super::*;

    /// Starts a fake Sonarr/Radarr answering the two lookup endpoints with
    /// one known title each, and returns its base URL.
    async fn fake_arr() -> String {
        let router = Router::new()
            .route(
                "/api/v3/series",
                get(
                    |Query(params): Query<std::collections::HashMap<String, String>>| async move {
                        if params.get("tvdbId").map(String::as_str) == Some("462838") {
                            axum::Json(serde_json::json!([{
                                "id": 109,
                                "monitored": true,
                                "statistics": {"episodeFileCount": 8, "seasonCount": 1},
                                "path": "/tv/dead-end-job",
                                "title": "Dead-End Job",
                                "year": 2026
                            }]))
                        } else {
                            axum::Json(serde_json::json!([]))
                        }
                    },
                ),
            )
            .route(
                "/api/v3/movie",
                get(
                    |Query(params): Query<std::collections::HashMap<String, String>>| async move {
                        if params.get("tmdbId").map(String::as_str) == Some("687163") {
                            axum::Json(serde_json::json!([{
                                "id": 199,
                                "monitored": true,
                                "hasFile": true,
                                "path": "/movies/project-hail-mary",
                                "title": "Project Hail Mary",
                                "year": 2026,
                                "runtime": 120
                            }]))
                        } else {
                            axum::Json(serde_json::json!([]))
                        }
                    },
                ),
            );
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move {
            axum::serve(listener, router).await.unwrap();
        });
        // Wait until the server answers.
        let client = reqwest::Client::new();
        for _ in 0..50 {
            if client
                .get(format!("{base}/api/v3/series"))
                .send()
                .await
                .is_ok()
            {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        base
    }

    fn media(kind: MediaKind, tvdb: Option<u32>, tmdb: Option<u32>) -> MediaRef {
        MediaRef {
            kind,
            ids: ExternalIds {
                tmdb,
                tvdb,
                imdb: None,
            },
            title: String::new(),
            year: None,
        }
    }

    #[tokio::test]
    async fn sonarr_resolves_a_series_title_from_its_tvdb_id() {
        let base = fake_arr().await;
        let client = Arc::new(ArrClient::new(&base, Secret::new("key")).unwrap());
        let provider = SonarrMetadata::new(client);
        let details = provider
            .details(&media(MediaKind::Series, Some(462838), None))
            .await
            .unwrap();
        assert_eq!(details.media.title, "Dead-End Job");
        assert_eq!(details.media.year, Some(2026));
        assert_eq!(details.media.ids.tvdb, Some(462838));
    }

    #[tokio::test]
    async fn sonarr_answers_not_found_for_an_unknown_series() {
        let base = fake_arr().await;
        let client = Arc::new(ArrClient::new(&base, Secret::new("key")).unwrap());
        let provider = SonarrMetadata::new(client);
        let error = provider
            .details(&media(MediaKind::Series, Some(999999), None))
            .await
            .unwrap_err();
        assert_eq!(*error.class(), flasharr_core::domain::ErrorClass::NotFound);
    }

    #[tokio::test]
    async fn sonarr_refuses_a_movie_request() {
        let base = fake_arr().await;
        let client = Arc::new(ArrClient::new(&base, Secret::new("key")).unwrap());
        let provider = SonarrMetadata::new(client);
        let error = provider
            .details(&media(MediaKind::Movie, None, Some(687163)))
            .await
            .unwrap_err();
        assert_eq!(
            *error.class(),
            flasharr_core::domain::ErrorClass::Unavailable
        );
    }

    #[tokio::test]
    async fn radarr_resolves_a_movie_title_from_its_tmdb_id() {
        let base = fake_arr().await;
        let client = Arc::new(ArrClient::new(&base, Secret::new("key")).unwrap());
        let provider = RadarrMetadata::new(client);
        let details = provider
            .details(&media(MediaKind::Movie, None, Some(687163)))
            .await
            .unwrap();
        assert_eq!(details.media.title, "Project Hail Mary");
        assert_eq!(details.media.year, Some(2026));
        assert_eq!(details.media.ids.tmdb, Some(687163));
    }

    #[tokio::test]
    async fn radarr_refuses_a_series_request() {
        let base = fake_arr().await;
        let client = Arc::new(ArrClient::new(&base, Secret::new("key")).unwrap());
        let provider = RadarrMetadata::new(client);
        let error = provider
            .details(&media(MediaKind::Series, Some(462838), None))
            .await
            .unwrap_err();
        assert_eq!(
            *error.class(),
            flasharr_core::domain::ErrorClass::Unavailable
        );
    }

    #[tokio::test]
    async fn a_request_without_the_matching_id_is_not_found() {
        let base = fake_arr().await;
        let client = Arc::new(ArrClient::new(&base, Secret::new("key")).unwrap());
        let sonarr = SonarrMetadata::new(Arc::clone(&client));
        let radarr = RadarrMetadata::new(client);
        let error = sonarr
            .details(&media(MediaKind::Series, None, None))
            .await
            .unwrap_err();
        assert_eq!(*error.class(), flasharr_core::domain::ErrorClass::NotFound);
        let error = radarr
            .details(&media(MediaKind::Movie, None, None))
            .await
            .unwrap_err();
        assert_eq!(*error.class(), flasharr_core::domain::ErrorClass::NotFound);
    }
}
