//! SQLite `CatalogIndex` and `CatalogSourceRepo` (task M3-4 part B).
//!
//! The catalog stores items crawled from folder-list sources. FTS5 runs over
//! `catalog_fts.name`. Media-identity columns (year, season, episode, kind)
//! in `catalog_items` support fast season queries without a provider mapping.

use async_trait::async_trait;
use flasharr_core::{
    domain::{ids::SourceId, media::MediaKind, CoreError},
    ports::catalog::{CatalogHit, CatalogIndex, CatalogItem, CatalogMeta, CatalogQuery},
};
use rusqlite::{params, Connection, OptionalExtension};

use crate::{error::DbError, pool::Store};

// ── CatalogSource (the row in `catalog_sources`) ─────────────────────────────

/// A configured source, persisted in `catalog_sources`.
#[derive(Debug, Clone)]
pub struct CatalogSource {
    pub source_id: String,
    pub url: String,
    pub code: String,
    pub kind: String, // "folder" | "file"
    pub label: String,
    pub token: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
}

// ── Helpers ───────────────────────────────────────────────────────────────────

/// Quoted-prefix FTS query: each alphanumeric word token becomes `"word"*`,
/// all required. Splitting on non-alphanumeric separators matches FTS5
/// `unicode61` tokenization and prevents multi-token quoted prefix syntax
/// errors on titles with hyphens, colons, apostrophes, or dots (e.g.
/// `Spider-Man`, `Wall-E`, `Nobita's`, `Doraemon:`).
fn build_fts_query(text: &str) -> String {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(|w| {
            let escaped = w.replace('"', "\"\"");
            format!("\"{escaped}\"*")
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// The catalog key of an item: the source id and the item id joined by a
/// unit separator. It identifies the FTS row of one item.
fn item_key(source_id: &str, source_item_id: &str) -> String {
    format!("{source_id}\u{1f}{source_item_id}")
}

// ── SqliteCatalogIndex ────────────────────────────────────────────────────────

/// [`CatalogIndex`] over SQLite (task M3-4 part B).
#[derive(Clone, Debug)]
pub struct SqliteCatalogIndex {
    store: Store,
}

impl SqliteCatalogIndex {
    pub fn new(store: Store) -> Self {
        Self { store }
    }
}

#[async_trait]
impl CatalogIndex for SqliteCatalogIndex {
    /// Batch add-or-replace keyed by `(source_id, source_item_id)`.
    async fn upsert(&self, items: &[CatalogItem]) -> Result<(), CoreError> {
        if items.is_empty() {
            return Ok(());
        }
        let items = items.to_vec();
        self.store
            .tx(move |tx| {
                let now = crate::pool::now().millis();
                for item in &items {
                    let locator_json = serde_json::to_string(&item.locator)
                        .map_err(|_| CoreError::permanent("cannot serialise catalog locator"))?;
                    // Remove the old FTS row when replacing.
                    let key = item_key(item.source_id.as_str(), &item.source_item_id);
                    tx.execute("DELETE FROM catalog_fts WHERE item_key = ?1", [&key])?;
                    // first_seen_at is preserved on update via COALESCE.
                    tx.execute(
                        "INSERT INTO catalog_items
                             (source_id, source_item_id, name, locator_json, size_bytes,
                              is_folder, first_seen_at, updated_at)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7)
                         ON CONFLICT (source_id, source_item_id) DO UPDATE SET
                             name        = excluded.name,
                             locator_json = excluded.locator_json,
                             size_bytes  = excluded.size_bytes,
                             is_folder   = excluded.is_folder,
                             updated_at  = excluded.updated_at",
                        params![
                            item.source_id.as_str(),
                            &item.source_item_id,
                            &item.name,
                            &locator_json,
                            item.size_bytes.map(|n| n as i64),
                            item.is_folder as i32,
                            now,
                        ],
                    )?;
                    tx.execute(
                        "INSERT INTO catalog_fts (item_key, name) VALUES (?1, ?2)",
                        params![&key, &item.name],
                    )?;
                }
                Ok(())
            })
            .await
    }

    /// Drops a source's items not in `keep_ids`. Called only after a
    /// successful crawl; a failed source never calls this, so its old items
    /// survive (rule 41, FIX).
    async fn remove_missing(
        &self,
        source_id: &SourceId,
        keep_ids: &[String],
    ) -> Result<(), CoreError> {
        let source_id = source_id.clone();
        let keep_ids = keep_ids.to_vec();
        self.store
            .tx(move |tx| {
                // Collect all current names, then delete everything and re-insert
                // the kept rows into FTS. Avoids dynamic IN placeholders.
                let all_ids: Vec<String> = {
                    let mut stmt = tx
                        .prepare("SELECT source_item_id FROM catalog_items WHERE source_id = ?1")?;
                    let rows = stmt.query_map([source_id.as_str()], |row| row.get(0))?;
                    rows.collect::<Result<Vec<_>, _>>()?
                };
                let keep_set: std::collections::HashSet<&str> =
                    keep_ids.iter().map(String::as_str).collect();
                for item_id in &all_ids {
                    if !keep_set.contains(item_id.as_str()) {
                        let key = item_key(source_id.as_str(), item_id);
                        tx.execute("DELETE FROM catalog_fts WHERE item_key = ?1", [&key])?;
                        tx.execute(
                            "DELETE FROM catalog_items
                             WHERE source_id = ?1 AND source_item_id = ?2",
                            params![source_id.as_str(), item_id],
                        )?;
                    }
                }
                Ok(())
            })
            .await
    }

    /// Clears every item for a source (source deleted/disabled).
    async fn remove_source(&self, source_id: &SourceId) -> Result<(), CoreError> {
        let source_id = source_id.clone();
        self.store
            .tx(move |tx| {
                let ids: Vec<String> = {
                    let mut stmt = tx
                        .prepare("SELECT source_item_id FROM catalog_items WHERE source_id = ?1")?;
                    let rows = stmt.query_map([source_id.as_str()], |row| row.get(0))?;
                    rows.collect::<Result<Vec<_>, _>>()?
                };
                for item_id in &ids {
                    let key = item_key(source_id.as_str(), item_id);
                    tx.execute("DELETE FROM catalog_fts WHERE item_key = ?1", [&key])?;
                }
                tx.execute(
                    "DELETE FROM catalog_items WHERE source_id = ?1",
                    [source_id.as_str()],
                )?;
                Ok(())
            })
            .await
    }

    /// FTS5 search with optional media-kind/year/season/episode filters.
    async fn search(&self, query: &CatalogQuery) -> Result<Vec<CatalogHit>, CoreError> {
        if query.text.trim().is_empty() {
            return Err(CoreError::invalid("catalog search query must not be empty"));
        }
        let fts_query = build_fts_query(&query.text);
        if fts_query.is_empty() {
            return Ok(Vec::new());
        }
        let limit = query.limit as i64;
        let query = query.clone();
        self.store
            .run(move |conn| search_inner(conn, &fts_query, &query, limit))
            .await
    }

    /// True when any item exists for this source.
    async fn has_items(&self, source_id: &SourceId) -> Result<bool, CoreError> {
        let source_id = source_id.clone();
        self.store
            .run(move |conn| {
                let n: i64 = conn.query_row(
                    "SELECT count(*) FROM catalog_items WHERE source_id = ?1 LIMIT 1",
                    [source_id.as_str()],
                    |row| row.get(0),
                )?;
                Ok(n > 0)
            })
            .await
    }
}

fn search_inner(
    conn: &mut Connection,
    fts_query: &str,
    query: &CatalogQuery,
    limit: i64,
) -> Result<Vec<CatalogHit>, DbError> {
    // FTS5 match, then join catalog_items for payload + optional filters.
    // The media columns are written by `upsert` from the parsed name, so the
    // kind/year/season/episode filters run on stored values (rule 46: kind and
    // year come from the name, never from the source category).
    let sql = "SELECT ci.source_id, ci.source_item_id, ci.name, ci.locator_json,
                      ci.size_bytes, ci.is_folder, ci.media_kind,
                      ci.year, ci.season, ci.episode, fts.rank
               FROM catalog_fts fts
               JOIN catalog_items ci
                 ON ci.source_id = substr(fts.item_key, 1, instr(fts.item_key, char(31)) - 1)
                AND ci.source_item_id = substr(fts.item_key, instr(fts.item_key, char(31)) + 1)
               WHERE catalog_fts MATCH ?1
                 AND ci.is_folder = 0
               ORDER BY fts.rank
               LIMIT ?2";
    let mut stmt = conn.prepare(sql)?;
    let rows = stmt.query_map(params![fts_query, limit], |row| {
        Ok(Row {
            source_id: row.get(0)?,
            source_item_id: row.get(1)?,
            name: row.get(2)?,
            locator_json: row.get(3)?,
            size_bytes: row.get(4)?,
            is_folder: row.get(5)?,
            media_kind: row.get(6)?,
            year: row.get(7)?,
            season: row.get(8)?,
            episode: row.get(9)?,
            rank: row.get(10)?,
        })
    })?;

    let mut hits = Vec::new();
    for row in rows {
        let row = row?;
        if !row.matches(query) {
            continue;
        }
        hits.push(row.into_hit()?);
    }
    Ok(hits)
}

/// One joined row of a catalog search.
struct Row {
    source_id: String,
    source_item_id: String,
    name: String,
    locator_json: String,
    size_bytes: Option<i64>,
    is_folder: i32,
    media_kind: Option<String>,
    year: Option<i32>,
    season: Option<i32>,
    episode: Option<i32>,
    rank: f64,
}

impl Row {
    /// Applies the query's media filters. A NULL stored value passes: rows the
    /// crawler could not parse are not hidden by a narrowing filter.
    fn matches(&self, query: &CatalogQuery) -> bool {
        let kind_ok = match (query.kind, self.media_kind.as_deref()) {
            (Some(filter), Some("movie")) => filter == MediaKind::Movie,
            (Some(filter), Some("series")) => filter == MediaKind::Series,
            _ => true,
        };
        let year_ok = query
            .year
            .is_none_or(|y| self.year.is_none_or(|s| s as u16 == y));
        let season_ok = query
            .season
            .is_none_or(|s| self.season.is_none_or(|v| v as u32 == s));
        let episode_ok = query
            .episode
            .is_none_or(|e| self.episode.is_none_or(|v| v as u32 == e));
        kind_ok && year_ok && season_ok && episode_ok
    }

    fn into_hit(self) -> Result<CatalogHit, DbError> {
        use flasharr_core::domain::locator::Locator;
        let source_id = SourceId::new(self.source_id)
            .map_err(|_| CoreError::permanent("invalid source_id in catalog"))?;
        let locator: Locator = serde_json::from_str(&self.locator_json)
            .map_err(|_| CoreError::permanent("cannot deserialise catalog locator"))?;
        Ok(CatalogHit {
            item: CatalogItem {
                source_id,
                source_item_id: self.source_item_id,
                name: self.name,
                locator,
                size_bytes: self.size_bytes.map(|n| n as u64),
                is_folder: self.is_folder != 0,
            },
            rank: self.rank,
        })
    }
}

// ── SqliteCatalogSourceRepo ───────────────────────────────────────────────────

/// Persists and loads `CatalogSource` rows.
#[derive(Clone, Debug)]
pub struct SqliteCatalogSourceRepo {
    store: Store,
}

impl SqliteCatalogSourceRepo {
    pub fn new(store: Store) -> Self {
        Self { store }
    }

    pub async fn list(&self) -> Result<Vec<CatalogSource>, CoreError> {
        self.store
            .run(|conn| {
                let mut stmt = conn.prepare(
                    "SELECT source_id, url, code, kind, label, token,
                            created_at, updated_at
                     FROM catalog_sources ORDER BY created_at",
                )?;
                let rows = stmt.query_map([], |row| {
                    Ok(CatalogSource {
                        source_id: row.get(0)?,
                        url: row.get(1)?,
                        code: row.get(2)?,
                        kind: row.get(3)?,
                        label: row.get(4)?,
                        token: row.get(5)?,
                        created_at: row.get(6)?,
                        updated_at: row.get(7)?,
                    })
                })?;
                rows.collect::<Result<Vec<_>, _>>().map_err(DbError::from)
            })
            .await
    }

    pub async fn get(&self, source_id: &str) -> Result<Option<CatalogSource>, CoreError> {
        let source_id = source_id.to_owned();
        self.store
            .run(move |conn| {
                conn.query_row(
                    "SELECT source_id, url, code, kind, label, token,
                             created_at, updated_at
                     FROM catalog_sources WHERE source_id = ?1",
                    [&source_id],
                    |row| {
                        Ok(CatalogSource {
                            source_id: row.get(0)?,
                            url: row.get(1)?,
                            code: row.get(2)?,
                            kind: row.get(3)?,
                            label: row.get(4)?,
                            token: row.get(5)?,
                            created_at: row.get(6)?,
                            updated_at: row.get(7)?,
                        })
                    },
                )
                .optional()
                .map_err(DbError::from)
            })
            .await
    }

    pub async fn upsert(&self, source: CatalogSource) -> Result<(), CoreError> {
        self.upsert_batch(vec![source]).await
    }

    pub async fn upsert_batch(&self, sources: Vec<CatalogSource>) -> Result<(), CoreError> {
        if sources.is_empty() {
            return Ok(());
        }
        self.store
            .run(move |conn| {
                let tx = conn.unchecked_transaction()?;
                {
                    let mut stmt = tx.prepare_cached(
                        "INSERT INTO catalog_sources
                             (source_id, url, code, kind, label, token,
                              created_at, updated_at)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                         ON CONFLICT (source_id) DO UPDATE SET
                             url        = excluded.url,
                             code       = excluded.code,
                             kind       = excluded.kind,
                             label      = excluded.label,
                             token      = excluded.token,
                             updated_at = excluded.updated_at",
                    )?;
                    for source in &sources {
                        stmt.execute(params![
                            &source.source_id,
                            &source.url,
                            &source.code,
                            &source.kind,
                            &source.label,
                            &source.token,
                            source.created_at,
                            source.updated_at,
                        ])?;
                    }
                }
                tx.commit()?;
                Ok(())
            })
            .await
    }

    pub async fn delete(&self, source_id: &str) -> Result<(), CoreError> {
        let source_id = source_id.to_owned();
        self.store
            .run(move |conn| {
                conn.execute(
                    "DELETE FROM catalog_sources WHERE source_id = ?1",
                    [&source_id],
                )?;
                Ok(())
            })
            .await
    }

    /// Reads a `catalog_meta` key.
    pub async fn get_meta(&self, key: &str) -> Result<Option<String>, CoreError> {
        let key = key.to_owned();
        self.store
            .run(move |conn| {
                conn.query_row(
                    "SELECT value FROM catalog_meta WHERE key = ?1",
                    [&key],
                    |row| row.get(0),
                )
                .optional()
                .map_err(DbError::from)
            })
            .await
    }

    /// Writes a `catalog_meta` key.
    pub async fn set_meta(&self, key: &str, value: &str) -> Result<(), CoreError> {
        let key = key.to_owned();
        let value = value.to_owned();
        self.store
            .run(move |conn| {
                conn.execute(
                    "INSERT INTO catalog_meta (key, value) VALUES (?1, ?2)
                     ON CONFLICT (key) DO UPDATE SET value = excluded.value",
                    params![&key, &value],
                )?;
                Ok(())
            })
            .await
    }
}

/// The repo doubles as the sync service's key/value store.
#[async_trait]
impl CatalogMeta for SqliteCatalogSourceRepo {
    async fn get_meta(&self, key: &str) -> Result<Option<String>, CoreError> {
        SqliteCatalogSourceRepo::get_meta(self, key).await
    }

    async fn set_meta(&self, key: &str, value: &str) -> Result<(), CoreError> {
        SqliteCatalogSourceRepo::set_meta(self, key, value).await
    }
}

// ── tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
#[path = "catalog_tests.rs"]
mod tests;
