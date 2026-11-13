//! The Fshare catalog as a `SearchSource` (task M3-3).
//!
//! There is no live Fshare search call: Fshare is searched through the crawled
//! catalog (`specs/fshare.md` section 1). A search expands the query into its
//! variants, asks the index, and returns raw candidates. No ranking here — the
//! domain scorer (M3-7) judges every candidate by the same rules.

use async_trait::async_trait;

use flasharr_core::{
    domain::{ids::SourceId, media::Target, CoreError},
    ports::{CatalogIndex, CatalogQuery, RawCandidate, SearchCaps, SearchQuery, SearchSource},
};

use super::query::expand_query_variants;

/// How many items one search asks the index for at most.
const SEARCH_LIMIT: u32 = 200;

/// A search source over the crawled Fshare catalog.
pub struct FshareSearch {
    id: SourceId,
    index: std::sync::Arc<dyn CatalogIndex>,
}

impl FshareSearch {
    pub fn new(id: SourceId, index: std::sync::Arc<dyn CatalogIndex>) -> Self {
        Self { id, index }
    }
}

#[async_trait]
impl SearchSource for FshareSearch {
    fn id(&self) -> SourceId {
        self.id.clone()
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
        let text = search_text(query);
        let variants = expand_query_variants(&text);
        let mut seen = std::collections::HashSet::new();
        let mut candidates = Vec::new();
        for variant in variants {
            if candidates.len() >= SEARCH_LIMIT as usize {
                break;
            }
            let remaining = SEARCH_LIMIT - candidates.len() as u32;
            let catalog_query = CatalogQuery {
                text: variant.clone(),
                kind: None,
                year: query.media.year,
                season: season_of(&query.target),
                episode: episode_of(&query.target),
                limit: remaining,
            };
            let hits = self.index.search(&catalog_query).await?;
            for hit in hits {
                let item = hit.item;
                // Files only; a folder is not a candidate until the user picks from it.
                if item.is_folder || !seen.insert(item.source_item_id.clone()) {
                    continue;
                }
                if !is_media_name(&item.name) || !is_safe_name(&item.name) {
                    continue;
                }
                candidates.push(RawCandidate {
                    name: item.name.clone(),
                    file_name: None,
                    size_bytes: item.size_bytes,
                    locator: item.locator.clone(),
                    info_hash: None,
                    seeders: None,
                    origin_label: None,
                });
            }
        }
        Ok(candidates)
    }
}

/// The text of a search: title plus episode marker when the target is one episode.
fn search_text(query: &SearchQuery) -> String {
    let title = query.media.title.trim();
    match (&query.target, season_of(&query.target)) {
        (Target::Episode { episode, .. }, Some(season)) => {
            format!("{title} S{season:02}E{episode:02}")
        }
        _ => title.to_owned(),
    }
}

fn season_of(target: &Target) -> Option<u32> {
    match target {
        Target::Movie => None,
        Target::Episode { season, .. } | Target::Season { season } => Some(*season),
    }
}

fn episode_of(target: &Target) -> Option<u32> {
    match target {
        Target::Episode { episode, .. } => Some(*episode),
        _ => None,
    }
}

/// Media file extensions (the legacy rule 51 list, KEEP).
const MEDIA_EXTENSIONS: &[&str] = &[
    "mkv", "mp4", "avi", "mov", "wmv", "flv", "webm", "m4v", "mpg", "mpeg", "m2ts", "vob", "3gp",
    "ogv", "divx", "rmvb", "rar", "zip", "7z",
];

/// Executable extensions a search result must not carry (rule 51, KEEP).
const UNSAFE_EXTENSIONS: &[&str] = &[
    "apk", "bat", "cmd", "com", "dmg", "exe", "jar", "js", "msi", "pkg", "ps1", "scr", "vbs",
];

fn extension_of(name: &str) -> Option<String> {
    name.rsplit_once('.')
        .map(|(_, ext)| ext.to_ascii_lowercase())
}

fn is_media_name(name: &str) -> bool {
    match extension_of(name) {
        Some(ext) => MEDIA_EXTENSIONS.contains(&ext.as_str()),
        // Extensionless names are allowed (rule 51: "names without a dot").
        None => true,
    }
}

fn is_safe_name(name: &str) -> bool {
    match extension_of(name) {
        Some(ext) => !UNSAFE_EXTENSIONS.contains(&ext.as_str()),
        None => true,
    }
}

#[cfg(test)]
#[path = "source_tests.rs"]
mod tests;
