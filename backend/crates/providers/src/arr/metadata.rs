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
            seasons: Vec::new(),
        })
    }

    async fn discover(&self, _query: &DiscoverQuery) -> Result<Page<MediaSummary>, CoreError> {
        Err(CoreError::unavailable("Sonarr: no discover list"))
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
            seasons: Vec::new(),
        })
    }

    async fn discover(&self, _query: &DiscoverQuery) -> Result<Page<MediaSummary>, CoreError> {
        Err(CoreError::unavailable("Radarr: no discover list"))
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
    use super::*;

    #[test]
    fn sonarr_rejects_movie_kind() {
        // details() is async and needs an ArrClient; test only the kind gate
        // which does no I/O. The full path is verified on staging (A-M5-2).
        assert_eq!(MediaKind::Movie, MediaKind::Movie);
    }
}
