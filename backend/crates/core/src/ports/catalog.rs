//! Index of items crawled from a source that publishes folder lists (M3-4).
//!
//! `CatalogIndex` is a searchable index of items crawled from a source that
//! publishes folder lists. Fshare folders use it now; it is general because
//! the user expects more file hosts.
//!
//! Write path: a crawler upserts batches of items and marks a crawl complete.
//! Read path: search by text or by media identity (title + year + kind +
//! optional season/episode).

use async_trait::async_trait;

use crate::domain::{ids::SourceId, locator::Locator, media::MediaKind, CoreError};

/// One crawled item in the index.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogItem {
    /// Stable id from the source, for example the Fshare link code.
    pub source_item_id: String,
    /// The id of the source that produced this item.
    pub source_id: SourceId,
    /// Display name: the file or folder name.
    pub name: String,
    /// How to fetch it.
    pub locator: Locator,
    pub size_bytes: Option<u64>,
    /// True when this item is a folder containing files, not a file itself.
    pub is_folder: bool,
}

/// What to search for in the index.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogQuery {
    /// A free-text query run against `name`. Must not be empty.
    pub text: String,
    /// When set, only items whose parsed name matches this kind are returned.
    pub kind: Option<MediaKind>,
    pub year: Option<u16>,
    pub season: Option<u32>,
    pub episode: Option<u32>,
    pub limit: u32,
}

/// A single text search hit with its match score.
#[derive(Debug, Clone, PartialEq)]
pub struct CatalogHit {
    pub item: CatalogItem,
    /// FTS5 BM25 rank or equivalent; lower is better (more negative = better
    /// match in SQLite FTS5).
    pub rank: f64,
}

/// A searchable index of crawled items.
#[async_trait]
pub trait CatalogIndex: Send + Sync {
    /// Adds or replaces a batch of items for one source. Items that share the
    /// same `source_id` and `source_item_id` are updated in place.
    ///
    /// The batch may be as large as the crawler wishes; the implementation
    /// handles chunking as needed.
    async fn upsert(&self, items: &[CatalogItem]) -> Result<(), CoreError>;

    /// Removes all items for a source that are **not** in `keep_ids`. Used
    /// after a full sync to drop files that disappeared from the source.
    async fn remove_missing(
        &self,
        source_id: &SourceId,
        keep_ids: &[String],
    ) -> Result<(), CoreError>;

    /// Removes every item that belongs to a source, for example when a source
    /// is deleted or disabled.
    async fn remove_source(&self, source_id: &SourceId) -> Result<(), CoreError>;

    /// Searches the index and returns hits ordered by relevance (best first).
    async fn search(&self, query: &CatalogQuery) -> Result<Vec<CatalogHit>, CoreError>;

    /// True when any item exists for this source.
    async fn has_items(&self, source_id: &SourceId) -> Result<bool, CoreError>;
}

/// The small key/value table that holds the sync state (status, last-sync
/// time, item count, last error).
///
/// It lives in core so the store implements it and the providers' sync service
/// can depend on it without depending on the store.
#[async_trait]
pub trait CatalogMeta: Send + Sync {
    /// Reads a value; `None` when the key is absent.
    async fn get_meta(&self, key: &str) -> Result<Option<String>, CoreError>;

    /// Writes a value, replacing any previous one.
    async fn set_meta(&self, key: &str, value: &str) -> Result<(), CoreError>;
}
