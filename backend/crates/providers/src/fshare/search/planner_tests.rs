//! Tests of the season planner (ported from the legacy `season_search.rs`).

use std::collections::BTreeSet;

use async_trait::async_trait;

use super::*;

struct FakeRepo {
    folders: Vec<CatalogItem>,
    files: Vec<CatalogItem>,
    descendants: Vec<CatalogItem>,
}

impl FakeRepo {
    fn new() -> Self {
        Self {
            folders: Vec::new(),
            files: Vec::new(),
            descendants: Vec::new(),
        }
    }

    fn folder(&self, code: &str) -> CatalogItem {
        CatalogItem {
            linkcode: code.to_owned(),
            name: format!("{code} folder"),
            parent: None,
            is_directory: true,
            season: None,
            episode: None,
        }
    }

    fn file(&self, code: &str, name: &str) -> CatalogItem {
        CatalogItem {
            linkcode: code.to_owned(),
            name: name.to_owned(),
            parent: Some("ROOT".to_owned()),
            is_directory: false,
            season: Some(1),
            episode: None,
        }
    }
}

#[async_trait]
impl SeasonRepository for FakeRepo {
    async fn mapped_folders(&self, _tmdb_id: i64) -> Result<Vec<CatalogItem>, String> {
        Ok(self.folders.clone())
    }

    async fn search_folders(
        &self,
        query: &str,
        _tmdb_id: Option<i64>,
    ) -> Result<Vec<CatalogItem>, String> {
        Ok(self
            .folders
            .iter()
            .filter(|f| matches_query(&f.name, query))
            .cloned()
            .collect())
    }

    async fn descendants_batch(&self, _codes: &[String]) -> Result<Vec<CatalogItem>, String> {
        Ok(self.descendants.clone())
    }

    async fn search_files(&self, query: &str) -> Result<Vec<CatalogItem>, String> {
        Ok(self
            .files
            .iter()
            .filter(|f| matches_query(&f.name, query))
            .cloned()
            .collect())
    }

    async fn siblings(&self, _code: &str) -> Result<Vec<CatalogItem>, String> {
        Ok(Vec::new())
    }
}

/// Matches like the real index: dots and spaces both separate words.
fn matches_query(name: &str, query: &str) -> bool {
    let normalize = |text: &str| text.replace(['.', '_'], " ").to_lowercase();
    normalize(name).contains(&normalize(query))
}

fn request(targets: Vec<u32>) -> Request {
    Request {
        title: "Show".to_owned(),
        season: 1,
        targets: targets.into_iter().collect::<BTreeSet<_>>(),
        tmdb_id: None,
    }
}

#[tokio::test]
async fn covers_every_requested_episode() {
    let mut repo = FakeRepo::new();
    repo.folders.push(repo.folder("F1"));
    repo.descendants.push(repo.file("A", "Show.S01E01.1080p"));
    repo.descendants.push(repo.file("B", "Show.S01E02.1080p"));
    repo.descendants.push(repo.file("C", "Show.S01E03.1080p"));

    let plan = plan_full_season(&repo, request(vec![1, 2, 3])).await;

    assert_eq!(plan.covered, BTreeSet::from([1, 2, 3]));
    assert!(plan.missing.is_empty());
    assert_eq!(plan.errors, 0);
}

#[tokio::test]
async fn reports_missing_episodes() {
    let mut repo = FakeRepo::new();
    repo.folders.push(repo.folder("F1"));
    repo.descendants.push(repo.file("A", "Show.S01E01.1080p"));

    let plan = plan_full_season(&repo, request(vec![1, 2])).await;

    assert_eq!(plan.covered, BTreeSet::from([1]));
    assert_eq!(plan.missing, BTreeSet::from([2]));
}

#[tokio::test]
async fn the_file_fallback_finds_a_missing_episode() {
    let mut repo = FakeRepo::new();
    repo.folders.push(repo.folder("F1"));
    repo.descendants.push(repo.file("A", "Show.S01E01.1080p"));
    repo.files.push(repo.file("D", "Show.S01E02.1080p"));

    let plan = plan_full_season(&repo, request(vec![1, 2])).await;

    assert_eq!(plan.covered, BTreeSet::from([1, 2]));
    assert_eq!(plan.file_queries, 1);
}

#[tokio::test]
async fn a_release_group_with_a_letter_and_digits_is_not_ambiguous() {
    // Rule 54 (FIX): the legacy code counted "E3D3" as an episode marker.
    let mut repo = FakeRepo::new();
    repo.folders.push(repo.folder("F1"));
    repo.descendants
        .push(repo.file("A", "Show.S01E01.1080p.WEB-DL.E3D3"));

    let plan = plan_full_season(&repo, request(vec![1])).await;

    assert_eq!(plan.covered, BTreeSet::from([1]));
    assert!(plan.ambiguous.is_empty());
}

#[tokio::test]
async fn episodes_of_another_season_do_not_count() {
    let mut repo = FakeRepo::new();
    repo.folders.push(repo.folder("F1"));
    repo.descendants.push(repo.file("A", "Show.S02E01.1080p"));

    let plan = plan_full_season(&repo, request(vec![1])).await;

    assert!(plan.covered.is_empty());
    assert_eq!(plan.missing, BTreeSet::from([1]));
}
