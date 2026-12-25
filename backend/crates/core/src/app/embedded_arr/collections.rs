//! Provider-confirmed collection membership; never adds movies or changes monitoring.

use std::sync::Arc;

use crate::{
    domain::{media::MediaKind, CoreError},
    ports::{DiscoverQuery, MetadataProvider},
};

use super::store_port::EmbeddedCatalogStore;

/// Links only already-tracked movies returned by provider collection discovery.
pub async fn attach_discovered_members(
    store: &dyn EmbeddedCatalogStore,
    providers: &[Arc<dyn MetadataProvider>],
    collection_id: i64,
    tmdb_id: u32,
    now_ms: i64,
) -> Result<(), CoreError> {
    if tmdb_id == 0 {
        return Ok(());
    }
    for provider in providers {
        let mut query = DiscoverQuery {
            kind: MediaKind::Movie,
            list: "collection".into(),
            source_id: Some(tmdb_id),
            ..Default::default()
        };
        loop {
            let page = match provider.discover(&query).await {
                Ok(page) => page,
                Err(_) => break, // Metadata outages must not prevent adding the known movie.
            };
            // ponytail: collections may span at most 100 pages; raise only for a verified provider contract.
            if page.total_pages > 100 || page.page != query.page {
                break;
            }
            let ids: Vec<u32> = page
                .items
                .iter()
                .filter(|item| item.media.kind == MediaKind::Movie)
                .filter_map(|item| item.media.ids.tmdb.filter(|id| *id > 0))
                .collect();
            store
                .attach_collection_movies(collection_id, &ids, now_ms)
                .await?;
            if query.page >= page.total_pages.max(1) {
                return Ok(());
            }
            query.page += 1;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        app::embedded_arr::FakeEmbeddedCatalogStore, ports::Page, testing::FakeMetadataProvider,
    };

    #[tokio::test]
    async fn unbounded_collection_pagination_stops_without_linking() {
        let store = FakeEmbeddedCatalogStore::with_seeded_defaults();
        let provider = Arc::new(FakeMetadataProvider::new());
        provider.pages.set_default(Ok(Page {
            items: Vec::new(),
            page: 1,
            total_pages: u32::MAX,
            header: None,
        }));
        let providers: Vec<Arc<dyn MetadataProvider>> = vec![provider.clone()];
        attach_discovered_members(&store, &providers, 123, 999, 1)
            .await
            .unwrap();
        assert_eq!(provider.discover_calls.count(), 1);
    }
}
