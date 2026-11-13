//! In-memory fake of `CatalogIndex`, for tests.

use std::sync::{Mutex, PoisonError};

use async_trait::async_trait;

use crate::{
    domain::{ids::SourceId, CoreError},
    ports::catalog::{CatalogHit, CatalogIndex, CatalogItem, CatalogQuery},
};

/// An in-memory `CatalogIndex` backed by a `Mutex<Vec<CatalogItem>>`.
#[derive(Debug, Default)]
pub struct InMemoryCatalogIndex {
    items: Mutex<Vec<CatalogItem>>,
}

impl InMemoryCatalogIndex {
    pub fn new() -> Self {
        Self::default()
    }

    /// All items currently in the index; for tests.
    pub fn all(&self) -> Vec<CatalogItem> {
        self.items
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

#[async_trait]
impl CatalogIndex for InMemoryCatalogIndex {
    async fn upsert(&self, batch: &[CatalogItem]) -> Result<(), CoreError> {
        let mut items = self.items.lock().unwrap_or_else(PoisonError::into_inner);
        for item in batch {
            if let Some(pos) = items.iter().position(|existing| {
                existing.source_id == item.source_id
                    && existing.source_item_id == item.source_item_id
            }) {
                items[pos] = item.clone();
            } else {
                items.push(item.clone());
            }
        }
        Ok(())
    }

    async fn remove_missing(
        &self,
        source_id: &SourceId,
        keep_ids: &[String],
    ) -> Result<(), CoreError> {
        let keep: std::collections::HashSet<&str> = keep_ids.iter().map(String::as_str).collect();
        let mut items = self.items.lock().unwrap_or_else(PoisonError::into_inner);
        items.retain(|item| {
            &item.source_id != source_id || keep.contains(item.source_item_id.as_str())
        });
        Ok(())
    }

    async fn remove_source(&self, source_id: &SourceId) -> Result<(), CoreError> {
        let mut items = self.items.lock().unwrap_or_else(PoisonError::into_inner);
        items.retain(|item| &item.source_id != source_id);
        Ok(())
    }

    async fn search(&self, query: &CatalogQuery) -> Result<Vec<CatalogHit>, CoreError> {
        let items = self.items.lock().unwrap_or_else(PoisonError::into_inner);
        let needle = normalize(&query.text);
        let mut hits: Vec<CatalogHit> = items
            .iter()
            .filter(|item| normalize(&item.name).contains(&needle))
            .map(|item| CatalogHit {
                item: item.clone(),
                // Simple fake rank: longer name = lower relevance, to give a
                // stable ordering. Real implementations use FTS5 BM25.
                rank: -(1.0 / (1.0 + item.name.len() as f64)),
            })
            .collect();
        // Best rank first (more negative = more relevant in this fake).
        hits.sort_by(|a, b| {
            a.rank
                .partial_cmp(&b.rank)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        if query.limit > 0 {
            hits.truncate(query.limit as usize);
        }
        Ok(hits)
    }

    async fn has_items(&self, source_id: &SourceId) -> Result<bool, CoreError> {
        let items = self.items.lock().unwrap_or_else(PoisonError::into_inner);
        Ok(items.iter().any(|item| &item.source_id == source_id))
    }
}

/// Separators the real index treats as word boundaries: a dot or underscore
/// between words is not part of a word.
fn normalize(text: &str) -> String {
    text.replace(['.', '_'], " ").to_lowercase()
}

#[cfg(test)]
mod tests {
    use crate::domain::{
        ids::SourceId,
        locator::{Locator, SensitiveUrl},
    };

    use super::*;

    fn source() -> SourceId {
        SourceId::new("src-1").unwrap()
    }

    fn item(id: &str, name: &str) -> CatalogItem {
        CatalogItem {
            source_item_id: id.to_owned(),
            source_id: source(),
            name: name.to_owned(),
            locator: Locator::HostedFile {
                url: SensitiveUrl::new("https://fshare.vn/file/ABC"),
            },
            size_bytes: None,
            is_folder: false,
        }
    }

    #[tokio::test]
    async fn upsert_and_search() {
        let index = InMemoryCatalogIndex::new();
        index
            .upsert(&[item("1", "Inception.2010.mkv")])
            .await
            .unwrap();
        let results = index
            .search(&CatalogQuery {
                text: "inception".to_owned(),
                kind: None,
                year: None,
                season: None,
                episode: None,
                limit: 10,
            })
            .await
            .unwrap();
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].item.source_item_id, "1");
    }

    #[tokio::test]
    async fn upsert_replaces_by_source_and_item_id() {
        let index = InMemoryCatalogIndex::new();
        index.upsert(&[item("1", "original")]).await.unwrap();
        index.upsert(&[item("1", "replaced")]).await.unwrap();
        assert_eq!(index.all().len(), 1);
        assert_eq!(index.all()[0].name, "replaced");
    }

    #[tokio::test]
    async fn remove_missing_keeps_listed_items() {
        let index = InMemoryCatalogIndex::new();
        index
            .upsert(&[item("1", "keep"), item("2", "drop")])
            .await
            .unwrap();
        index
            .remove_missing(&source(), &["1".to_owned()])
            .await
            .unwrap();
        let all = index.all();
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].source_item_id, "1");
    }

    #[tokio::test]
    async fn remove_source_clears_all_its_items() {
        let index = InMemoryCatalogIndex::new();
        index
            .upsert(&[item("1", "a"), item("2", "b")])
            .await
            .unwrap();
        index.remove_source(&source()).await.unwrap();
        assert!(index.all().is_empty());
    }

    #[tokio::test]
    async fn has_items_reflects_state() {
        let index = InMemoryCatalogIndex::new();
        assert!(!index.has_items(&source()).await.unwrap());
        index.upsert(&[item("1", "a")]).await.unwrap();
        assert!(index.has_items(&source()).await.unwrap());
        index.remove_source(&source()).await.unwrap();
        assert!(!index.has_items(&source()).await.unwrap());
    }
}
