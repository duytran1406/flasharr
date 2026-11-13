//! Fshare season search planner (specs/fshare.md rules 53–54).

use std::collections::{BTreeSet, HashSet};

use async_trait::async_trait;

use super::{markers::markers_in_name, query::expand_query_variants};

/// One episode-file the repository hands back.
#[derive(Debug, Clone)]
pub struct CatalogItem {
    pub linkcode: String,
    pub name: String,
    pub parent: Option<String>,
    pub is_directory: bool,
    pub season: Option<u32>,
    pub episode: Option<u32>,
}

/// The planner's repository trait (implemented by the catalog index).
#[async_trait]
pub trait SeasonRepository {
    async fn mapped_folders(&self, tmdb_id: i64) -> Result<Vec<CatalogItem>, String>;
    async fn search_folders(
        &self,
        query: &str,
        tmdb_id: Option<i64>,
    ) -> Result<Vec<CatalogItem>, String>;
    async fn descendants_batch(&self, codes: &[String]) -> Result<Vec<CatalogItem>, String>;
    async fn search_files(&self, query: &str) -> Result<Vec<CatalogItem>, String>;
    async fn siblings(&self, code: &str) -> Result<Vec<CatalogItem>, String>;
}

/// What the user wants.
#[derive(Debug, Clone)]
pub struct Request {
    pub title: String,
    pub season: u32,
    pub targets: BTreeSet<u32>,
    pub tmdb_id: Option<i64>,
}

impl Request {
    /// Folder-search queries in the order they are run.
    pub fn folder_queries(&self) -> Vec<String> {
        let base = format!("{} S{:02}", self.title, self.season);
        expand_query_variants(&base)
    }

    /// The file-fallback query for one episode.
    fn file_query(&self, episode: u32) -> String {
        format!("{} S{:02}E{:02}", self.title, self.season, episode)
    }
}

/// What the planner found.
#[derive(Debug)]
pub struct Plan {
    pub alternatives: Vec<Alternative>,
    pub covered: BTreeSet<u32>,
    pub missing: BTreeSet<u32>,
    pub ambiguous: BTreeSet<u32>,
    pub folder_queries: usize,
    pub folder_hits: usize,
    pub file_queries: usize,
    pub parent_expansions: usize,
    pub errors: usize,
}

/// One candidate file and the episode(s) it carries.
#[derive(Debug, Clone)]
pub struct Alternative {
    pub linkcode: String,
    pub name: String,
    pub episodes: BTreeSet<u32>,
}

/// Discover alternatives that cover the season request.
pub async fn plan_full_season<R: SeasonRepository>(repo: &R, request: Request) -> Plan {
    let mut folder_queries = 0;
    let mut folder_hits = 0;
    let mut file_queries = 0;
    let mut parent_expansions = 0;
    let mut errors = 0;
    let mut seen_folders = HashSet::new();

    // Metadata fast path: folders mapped to this TMDB id.
    if let Some(tmdb_id) = request.tmdb_id {
        match repo.mapped_folders(tmdb_id).await {
            Ok(folders) => {
                for folder in folders.into_iter().filter(|item| item.is_directory) {
                    seen_folders.insert(folder.linkcode);
                }
            }
            Err(_) => errors += 1,
        }
    }

    // Exhaust every folder-search variant.
    for query in request.folder_queries() {
        folder_queries += 1;
        match repo.search_folders(&query, request.tmdb_id).await {
            Ok(hits) => {
                for folder in hits.into_iter().filter(|x| x.is_directory) {
                    folder_hits += 1;
                    seen_folders.insert(folder.linkcode);
                }
            }
            Err(_) => errors += 1,
        }
    }

    // One batch fetch for everything under the folders.
    let roots: Vec<String> = seen_folders.into_iter().collect();
    let candidates = match repo.descendants_batch(&roots).await {
        Ok(items) => items,
        Err(_) => {
            errors += 1;
            Vec::new()
        }
    };

    let mut mapped = map_candidates(&request, candidates);
    let mut pending: BTreeSet<u32> = request
        .targets
        .difference(&mapped.covered)
        .filter(|episode| !mapped.ambiguous.contains(episode))
        .copied()
        .collect();

    // File-level fallback for episodes not yet covered.
    while let Some(episode) = pending.iter().next().copied() {
        pending.remove(&episode);
        file_queries += 1;
        match repo.search_files(&request.file_query(episode)).await {
            Ok(hits) => {
                let mut expanded = hits.clone();
                for hit in hits {
                    parent_expansions += 1;
                    match repo.siblings(&hit.linkcode).await {
                        Ok(items) => expanded.extend(items),
                        Err(_) => errors += 1,
                    }
                }
                mapped.merge(map_candidates(&request, expanded));
                pending.retain(|e| !mapped.covered.contains(e));
            }
            Err(_) => errors += 1,
        }
    }

    let missing = request
        .targets
        .difference(&mapped.covered)
        .copied()
        .collect();

    Plan {
        alternatives: mapped.alternatives,
        covered: mapped.covered,
        missing,
        ambiguous: mapped.ambiguous,
        folder_queries,
        folder_hits,
        file_queries,
        parent_expansions,
        errors,
    }
}

#[derive(Default)]
struct MappedCandidates {
    alternatives: Vec<Alternative>,
    covered: BTreeSet<u32>,
    ambiguous: BTreeSet<u32>,
}

impl MappedCandidates {
    fn merge(&mut self, other: MappedCandidates) {
        self.alternatives.extend(other.alternatives);
        self.covered.extend(other.covered);
        self.ambiguous.extend(other.ambiguous);
    }
}

fn map_candidates(request: &Request, items: Vec<CatalogItem>) -> MappedCandidates {
    let mut alternatives = Vec::new();
    let mut covered = BTreeSet::new();
    let mut ambiguous = BTreeSet::new();

    for item in items {
        if item.is_directory {
            continue;
        }
        let episodes = episodes_in_name(&item.name, request.season);
        if episodes.is_empty() {
            continue;
        }
        if episodes_are_ambiguous(&item.name) {
            ambiguous.extend(&episodes);
            continue;
        }
        for episode in &episodes {
            if request.targets.contains(episode) {
                covered.insert(*episode);
            }
        }
        alternatives.push(Alternative {
            linkcode: item.linkcode,
            name: item.name,
            episodes,
        });
    }

    MappedCandidates {
        alternatives,
        covered,
        ambiguous,
    }
}

/// Episodes the name carries, filtered to the season.
fn episodes_in_name(name: &str, season: u32) -> BTreeSet<u32> {
    markers_in_name(name)
        .into_iter()
        .filter_map(|(marker_season, episode)| match marker_season {
            Some(marker_season) if marker_season == season => Some(episode),
            None => Some(episode),
            _ => None,
        })
        .collect()
}

/// Rule 54: a release group name containing `E` + digits must not be treated
/// as an episode marker. The legacy `episode_markers` counted every `SxxEyy`
/// pattern; the domain parser is more careful and never parses the group.
fn episodes_are_ambiguous(name: &str) -> bool {
    markers_in_name(name).len() > 1
}

#[cfg(test)]
#[path = "planner_tests.rs"]
mod tests;
