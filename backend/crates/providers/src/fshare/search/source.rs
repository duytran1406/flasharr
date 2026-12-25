//! The Fshare catalog as a `SearchSource` (task M3-3).
//!
//! There is no live Fshare search call: Fshare is searched through the crawled
//! catalog (`specs/fshare.md` section 1). A search expands the query into its
//! variants, asks the index, and returns raw candidates. No ranking here — the
//! domain scorer (M3-7) judges every candidate by the same rules.

use async_trait::async_trait;

use flasharr_core::{
    domain::{
        ids::SourceId,
        media::Target,
        release::{extract_core_title, normalize_vietnamese},
        CoreError,
    },
    ports::{CatalogIndex, CatalogQuery, RawCandidate, SearchCaps, SearchQuery, SearchSource},
};

use super::query::expand_query_variants;

/// How many items one catalog query asks the index for at most.
const SEARCH_LIMIT: u32 = 200;
/// Upper bound on total deduplicated candidates returned across all title/alias variants.
const MAX_CANDIDATES: usize = 400;
/// Upper bound on catalog query variants executed per search.
const MAX_QUERY_VARIANTS: usize = 24;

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

    fn label(&self) -> String {
        "Fshare".to_owned()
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
        let variants = build_catalog_variants(query);
        let mut seen = std::collections::HashSet::new();
        let mut candidates = Vec::new();
        for variant in variants {
            if candidates.len() >= MAX_CANDIDATES {
                break;
            }
            let catalog_query = CatalogQuery {
                text: variant,
                kind: None,
                year: query.media.year,
                season: season_of(&query.target),
                episode: episode_of(&query.target),
                limit: SEARCH_LIMIT,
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
                    origin_label: Some("Fshare".to_owned()),
                    cache_hint: None,
                    files: Vec::new(),
                });
                if candidates.len() >= MAX_CANDIDATES {
                    break;
                }
            }
        }
        Ok(candidates)
    }
}

/// Builds prioritized FTS query strings across primary title, year-qualified
/// movie queries (preventing sequel crowding), and TMDB/TVDB aliases
/// (including Vietnamese diacritic-folded forms).
fn build_catalog_variants(query: &SearchQuery) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();

    let mut push = |raw: String| {
        if out.len() >= MAX_QUERY_VARIANTS {
            return;
        }
        let normalized = raw.split_whitespace().collect::<Vec<_>>().join(" ");
        let key = normalized.to_lowercase();
        if !normalized.is_empty() && seen.insert(key) {
            out.push(normalized);
        }
    };

    let mut titles = Vec::new();
    let mut seen_titles = std::collections::HashSet::new();
    let mut record_title = |candidate: String| {
        let collapsed = candidate.split_whitespace().collect::<Vec<_>>().join(" ");
        if !collapsed.is_empty() && seen_titles.insert(collapsed.to_lowercase()) {
            titles.push(collapsed);
        }
    };
    let sanitize_words = |s: &str| -> String {
        s.chars()
            .map(|c| if c.is_alphanumeric() { c } else { ' ' })
            .collect::<String>()
    };
    let mut push_title = |raw: &str| {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return;
        }
        record_title(trimmed.to_owned());
        record_title(sanitize_words(trimmed));
        let folded = normalize_vietnamese(trimmed);
        if !folded.is_empty() {
            record_title(sanitize_words(&folded));
            record_title(folded);
        }
        let core = extract_core_title(trimmed);
        if !core.is_empty() {
            record_title(core.clone());
            let folded_core = normalize_vietnamese(&core);
            if !folded_core.is_empty() {
                record_title(sanitize_words(&folded_core));
            }
        }
    };

    push_title(&query.media.title);
    for alias in &query.aliases {
        push_title(alias);
    }

    match query.target {
        Target::Movie => {
            if let Some(year) = query.media.year {
                let year_str = year.to_string();
                for t in &titles {
                    if !t.contains(&year_str) {
                        push(format!("{t} {year_str}"));
                    }
                }
            }
            for t in &titles {
                push(t.clone());
            }
        }
        Target::Episode { season, episode } => {
            for (idx, t) in titles.iter().enumerate() {
                let marker_query = format!("{t} S{season:02}E{episode:02}");
                if idx <= 2 {
                    for variant in expand_query_variants(&marker_query) {
                        push(variant);
                    }
                } else {
                    push(marker_query);
                }
                push(format!("{t} S{season:02}"));
            }
        }
        Target::Season { season } => {
            for t in &titles {
                push(format!("{t} S{season:02}"));
                push(format!("{t} Season {season}"));
                push(t.clone());
            }
        }
    }

    out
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
