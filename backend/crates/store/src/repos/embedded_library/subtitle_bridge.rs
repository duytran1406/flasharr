//! [`SubtitleCatalogStore`] implementation for [`SqliteEmbeddedLibraryRepo`].
//!
//! Persists Bazarr-lite embedded and sidecar subtitle rows directly into
//! `library_subtitles` (`0006_embedded_arr.sql` table 15) off-runtime.

use async_trait::async_trait;
use flasharr_core::{
    domain::CoreError,
    ports::subtitles::{CatalogSubtitleRecord, SubtitleCatalogStore},
};
use rusqlite::{params, Connection, OptionalExtension};

use super::{
    automation::fetch_subtitle_by_id,
    models::{LibrarySubtitleRecord, SubtitleFormat},
    SqliteEmbeddedLibraryRepo,
};
use crate::error::DbError;

fn to_port_subtitle(row: LibrarySubtitleRecord) -> CatalogSubtitleRecord {
    CatalogSubtitleRecord {
        id: row.id,
        file_id: row.file_id,
        language: row.language,
        format: row.format.as_str().to_owned(),
        path: row.path,
        provider: row.provider,
        score: row.score,
        hearing_impaired: row.hearing_impaired,
        forced: row.forced,
        created_at: row.created_at.millis(),
    }
}

#[async_trait]
impl SubtitleCatalogStore for SqliteEmbeddedLibraryRepo {
    async fn list_subtitles_for_file(
        &self,
        file_id: i64,
    ) -> Result<Vec<CatalogSubtitleRecord>, CoreError> {
        let rows = self.subtitles_for_file(file_id).await?;
        Ok(rows.into_iter().map(to_port_subtitle).collect())
    }

    async fn upsert_subtitle(
        &self,
        record: &CatalogSubtitleRecord,
        now_ms: i64,
    ) -> Result<CatalogSubtitleRecord, CoreError> {
        let fmt = SubtitleFormat::parse(record.format.trim().to_ascii_lowercase().as_str())?;
        let r = record.clone();
        self.store
            .tx(move |tx| upsert_subtitle_tx(tx, &r, fmt, now_ms))
            .await
    }

    async fn delete_subtitles_for_file(&self, file_id: i64) -> Result<usize, CoreError> {
        SqliteEmbeddedLibraryRepo::delete_subtitles_for_file(self, file_id).await
    }
}

fn upsert_subtitle_tx(
    tx: &Connection,
    r: &CatalogSubtitleRecord,
    fmt: SubtitleFormat,
    now_ms: i64,
) -> Result<CatalogSubtitleRecord, DbError> {
    let lang = r.language.trim();
    if lang.is_empty() {
        return Err(CoreError::invalid("Subtitle language must not be empty.").into());
    }
    let existing_id: Option<i64> = if fmt == SubtitleFormat::Embedded {
        tx.query_row(
            "SELECT id FROM library_subtitles
             WHERE file_id = ?1 AND language = ?2 AND format = 'embedded'
             LIMIT 1",
            params![r.file_id, lang],
            |row| row.get(0),
        )
        .optional()?
    } else if let Some(path) = r.path.as_deref() {
        tx.query_row(
            "SELECT id FROM library_subtitles
             WHERE file_id = ?1 AND language = ?2 AND path = ?3
             LIMIT 1",
            params![r.file_id, lang, path],
            |row| row.get(0),
        )
        .optional()?
    } else {
        None
    };

    let target_id = if let Some(id) = existing_id {
        tx.execute(
            "UPDATE library_subtitles
             SET format = ?2, path = ?3, provider = ?4, score = ?5,
                 hearing_impaired = ?6, forced = ?7, created_at = ?8
             WHERE id = ?1",
            params![
                id,
                fmt.as_str(),
                r.path,
                r.provider,
                i64::from(r.score),
                i64::from(r.hearing_impaired),
                i64::from(r.forced),
                now_ms
            ],
        )?;
        id
    } else {
        tx.execute(
            "INSERT INTO library_subtitles (
                 file_id, language, format, path, provider, score,
                 hearing_impaired, forced, created_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                r.file_id,
                lang,
                fmt.as_str(),
                r.path,
                r.provider,
                i64::from(r.score),
                i64::from(r.hearing_impaired),
                i64::from(r.forced),
                now_ms
            ],
        )?;
        tx.last_insert_rowid()
    };

    let saved = fetch_subtitle_by_id(tx, target_id)?
        .ok_or_else(|| CoreError::permanent("upserted subtitle row missing"))?;
    Ok(to_port_subtitle(saved))
}
