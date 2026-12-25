//! `MetadataProvider` over the TVDB client.
//!
//! TVDB is primary for series (`specs/search.md` rule 14). `details` of a
//! series answers from the extended record, with the episode count of each
//! season read from the episode pages. `details` of a movie answers
//! `Unavailable`: TVDB has no movies, and a provider that does not know a
//! kind says so instead of inventing a record.
//!
//! `resolve_ids` maps an IMDb id to a TVDB id, when TVDB knows the title.
//! TMDB does the same the other way round; the two never overwrite an id that
//! is already known.

use async_trait::async_trait;
use flasharr_core::{
    domain::{
        media::{ExternalIds, MediaKind, MediaRef},
        CoreError,
    },
    ports::{
        CharacterArtwork, DiscoverQuery, MediaDetails, MediaSummary, MetadataProvider, Page,
    },
};

use super::{client::TvdbClient, mapper::series_details_with_counts, PROVIDER};

/// `MetadataProvider` of one TVDB key.
pub struct TvdbProvider {
    client: TvdbClient,
}

impl TvdbProvider {
    pub fn new(client: TvdbClient) -> Self {
        Self { client }
    }

    /// The TVDB id of a series, from the ids it already has.
    async fn tvdb_id(&self, media: &MediaRef) -> Result<u64, CoreError> {
        if let Some(tvdb) = media.ids.tvdb {
            return Ok(u64::from(tvdb));
        }
        self.resolve_ids(media.kind, &media.ids)
            .await?
            .tvdb
            .map(u64::from)
            .ok_or_else(|| not_found(media))
    }
}

#[async_trait]
impl MetadataProvider for TvdbProvider {
    async fn details(&self, media: &MediaRef) -> Result<MediaDetails, CoreError> {
        if media.kind == MediaKind::Movie {
            return Err(CoreError::unavailable(format!("{PROVIDER} has no movies")));
        }
        let id = self.tvdb_id(media).await?;
        let record = self.client.series(id).await?;
        let seasons = super::mapper::season_numbers(&record);
        let mut counts = Vec::with_capacity(seasons.len());
        for season in seasons {
            let page = self.client.episodes(id, season).await?;
            let count = u32::try_from(page.episodes.len()).unwrap_or(u32::MAX);
            counts.push((season, count));
        }
        Ok(series_details_with_counts(&record, id, &counts))
    }

    async fn discover(&self, _query: &DiscoverQuery) -> Result<Page<MediaSummary>, CoreError> {
        // TVDB has no discover endpoint; the search index is the only list.
        Err(CoreError::unavailable(format!(
            "{PROVIDER} has no discover list"
        )))
    }

    async fn resolve_ids(
        &self,
        kind: MediaKind,
        ids: &ExternalIds,
    ) -> Result<ExternalIds, CoreError> {
        let mut out = ids.clone();
        if kind == MediaKind::Movie || out.tvdb.is_some() {
            return Ok(out);
        }
        let Some(imdb) = ids.imdb.as_deref().filter(|id| !id.trim().is_empty()) else {
            return Ok(out);
        };
        let page = self.client.search(imdb).await?;
        let tvdb = page.results.iter().find_map(|result| {
            result
                .tvdb_id
                .as_deref()
                .and_then(|id| id.trim().parse::<u32>().ok())
        });
        out.tvdb = tvdb;
        Ok(out)
    }

    async fn character_artwork(
        &self,
        media: &MediaRef,
    ) -> Result<Vec<CharacterArtwork>, CoreError> {
        if media.kind == MediaKind::Movie {
            return Ok(Vec::new());
        }
        let id = self.tvdb_id(media).await?;
        let record = self.client.series(id).await?;
        let mut chars = record.characters;
        chars.sort_by_key(|c| c.sort.unwrap_or(u32::MAX));
        let clean = |v: Option<&str>| {
            v.map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
        };
        Ok(chars
            .into_iter()
            .filter_map(|c| {
                let character_name = clean(c.name.as_deref())?;
                let character_image = clean(c.image.as_deref());
                let person_image = clean(c.person_img_url.as_deref());
                if character_image.is_none() && person_image.is_none() {
                    return None;
                }
                Some(CharacterArtwork {
                    character_name,
                    person_name: clean(c.person_name.as_deref()),
                    character_image,
                    person_image,
                })
            })
            .collect())
    }
}

fn not_found(media: &MediaRef) -> CoreError {
    let what = match media.kind {
        MediaKind::Movie => "movie",
        MediaKind::Series => "series",
    };
    CoreError::not_found(format!("{PROVIDER} has no {what} for this title"))
}
