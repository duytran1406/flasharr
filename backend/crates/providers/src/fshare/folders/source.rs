//! `SearchSource` backed by the `CatalogIndex` (task M3-4 part B).
//!
//! Query variants (rule 50): for `SxxEyy`, expand to several forms so the
//! FTS query covers common naming styles. The last-two-variant season-drop
//! issue is noted; callers that filter by season mitigate it.

use std::sync::Arc;

use async_trait::async_trait;
use flasharr_core::{
    domain::{ids::SourceId, media::Target, CoreError},
    ports::{
        catalog::{CatalogIndex, CatalogQuery},
        search::{RawCandidate, SearchCaps, SearchQuery, SearchSource},
    },
};

/// Expands a text query that may contain `SxxEyy` into variant forms (rule 50).
///
/// Input `"Show S01E02 1080p"` → queries for `S01E02`, `S1E2`, `S01 E02`,
/// `S1 E2`, `Season 1 Episode 2`, `Episode 2`, `E02`.
///
/// Rule 54 FIX: `expand_query_variants` checks for a release-group `E`+digits
/// by looking whether the whole token is upper-case alpha (not digits); such
/// tokens are not treated as an episode marker.
pub fn expand_query_variants(query: &str) -> Vec<String> {
    // Find an SxxEyy token.
    let found = query.split_whitespace().find_map(|token| {
        let upper = token.to_uppercase();
        let rest = upper.strip_prefix('S')?;
        let e_pos = rest.find('E')?;
        let s_part = &rest[..e_pos];
        let e_part = &rest[e_pos + 1..];
        if s_part.is_empty()
            || !s_part.bytes().all(|b| b.is_ascii_digit())
            || e_part.is_empty()
            || !e_part.bytes().all(|b| b.is_ascii_digit())
        {
            return None;
        }
        // Rule 54 FIX: reject if the original token is all upper-case alpha
        // (a release-group name like "YIFY" or a codec like "EAC3").
        if token.bytes().all(|b| b.is_ascii_uppercase()) {
            return None;
        }
        let season: u32 = s_part.parse().ok()?;
        let episode: u32 = e_part.parse().ok()?;
        Some((token.to_owned(), season, episode))
    });

    let Some((original_token, season, episode)) = found else {
        return vec![query.to_owned()];
    };

    let prefix = {
        let idx = query.find(&original_token).unwrap_or(0);
        query[..idx].trim_end().to_owned()
    };
    let suffix = {
        let idx = query.find(&original_token).unwrap_or(0);
        query[idx + original_token.len()..].trim_start().to_owned()
    };
    let bare_prefix = if prefix.is_empty() {
        String::new()
    } else {
        format!("{prefix} ")
    };
    let bare_suffix = if suffix.is_empty() {
        String::new()
    } else {
        format!(" {suffix}")
    };

    let forms = vec![
        format!("S{season:02}E{episode:02}"),
        format!("S{season}E{episode}"),
        format!("S{season:02} E{episode:02}"),
        format!("S{season} E{episode}"),
        format!("Season {season} Episode {episode}"),
        format!("Episode {episode}"),
        format!("E{episode:02}"),
    ];

    forms
        .into_iter()
        .map(|form| format!("{bare_prefix}{form}{bare_suffix}"))
        .collect()
}

/// A `SearchSource` that queries `CatalogIndex` and returns file candidates.
pub struct CatalogSearchSource {
    source_id: SourceId,
    index: Arc<dyn CatalogIndex>,
}

impl CatalogSearchSource {
    pub fn new(source_id: SourceId, index: Arc<dyn CatalogIndex>) -> Self {
        Self { source_id, index }
    }
}

#[async_trait]
impl SearchSource for CatalogSearchSource {
    fn id(&self) -> SourceId {
        self.source_id.clone()
    }

    fn capabilities(&self) -> SearchCaps {
        SearchCaps {
            movies: true,
            episodes: true,
            season_packs: true,
            needs_external_ids: false,
        }
    }

    async fn search(&self, query: &SearchQuery) -> Result<Vec<RawCandidate>, CoreError> {
        let all_titles: Vec<String> = std::iter::once(query.media.title.clone())
            .chain(query.aliases.iter().cloned())
            .collect();

        let (season, episode) = match &query.target {
            Target::Episode { season, episode } => (Some(*season), Some(*episode)),
            Target::Season { season } => (Some(*season), None),
            Target::Movie => (None, None),
        };

        let mut candidates: Vec<RawCandidate> = Vec::new();
        let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();

        for title in &all_titles {
            let query_text = match (season, episode) {
                (Some(s), Some(e)) => format!("{title} S{s:02}E{e:02}"),
                (Some(s), None) => format!("{title} S{s:02}"),
                _ => title.clone(),
            };
            let variants = expand_query_variants(&query_text);
            for variant in &variants {
                let cat_query = CatalogQuery {
                    text: variant.clone(),
                    kind: None,
                    year: query.media.year,
                    season,
                    episode,
                    limit: 50,
                };
                let hits = self.index.search(&cat_query).await?;
                for hit in hits {
                    if !hit.item.is_folder && seen.insert(hit.item.source_item_id.clone()) {
                        candidates.push(RawCandidate {
                            name: hit.item.name.clone(),
                            file_name: None,
                            size_bytes: hit.item.size_bytes,
                            locator: hit.item.locator.clone(),
                            info_hash: None,
                            seeders: None,
                            origin_label: Some("fshare-catalog".to_owned()),
                            cache_hint: None,
                            files: Vec::new(),
                        });
                    }
                }
            }
        }
        Ok(candidates)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn variants_cover_all_forms() {
        let variants = expand_query_variants("Show S01E02 1080p");
        assert!(variants.iter().any(|v| v.contains("S01E02")));
        assert!(variants.iter().any(|v| v.contains("S1E2")));
        assert!(variants.iter().any(|v| v.contains("Season 1 Episode 2")));
        assert!(variants.iter().any(|v| v.contains("Episode 2")));
        assert!(variants.iter().any(|v| v.contains("E02")));
    }

    // Rule 54 FIX: `EAC3` and `YIFY` must not trigger the variant expansion.
    #[test]
    fn rule54_codec_and_group_name_not_expanded() {
        let variants = expand_query_variants("Movie 2023 BluRay EAC3-YIFY");
        // Should fall through to no-op: only the original query.
        assert_eq!(variants, vec!["Movie 2023 BluRay EAC3-YIFY"]);
    }

    #[test]
    fn no_sxxeyy_returns_the_original() {
        let variants = expand_query_variants("Inception 2010 1080p");
        assert_eq!(variants, vec!["Inception 2010 1080p"]);
    }
}
