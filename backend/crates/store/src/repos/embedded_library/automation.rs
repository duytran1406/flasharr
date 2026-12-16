//! Queries and mutations for `release_history`, `blocklist`, and
//! `library_subtitles`.

use flasharr_core::domain::{CoreError, Timestamp};
use rusqlite::{params, Connection, OptionalExtension, Row};

use super::{
    helpers::{i64_to_i32, i64_to_u32, opt_ts, ts_ms},
    models::{
        BlocklistRecord, CatalogMediaKind, LibrarySubtitleRecord, NewBlocklistEntry,
        NewLibrarySubtitle, NewReleaseHistory, ReleaseHistoryEventType, ReleaseHistoryRecord,
        SubtitleFormat,
    },
    SqliteEmbeddedLibraryRepo,
};
use crate::{error::DbError, pool::now};

const HISTORY_COLUMNS: &str = "
    id, kind, movie_id, series_id, season_number, episode_number, event_type,
    release_title, quality_name, score, source_id, dedupe_key, info_hash,
    acquisition_id, file_path, message, created_at";

const BLOCKLIST_COLUMNS: &str = "
    id, kind, movie_id, series_id, release_title, quality_name, dedupe_key,
    info_hash, reason, expires_at, created_at";

const SUBTITLE_COLUMNS: &str = "
    id, file_id, language, format, path, provider, score, hearing_impaired,
    forced, created_at";

fn read_history(row: &Row<'_>) -> Result<ReleaseHistoryRecord, DbError> {
    let kind_str: String = row.get(1)?;
    let season_raw: Option<i64> = row.get(4)?;
    let ep_raw: Option<i64> = row.get(5)?;
    let event_str: String = row.get(6)?;
    let score_raw: Option<i64> = row.get(9)?;
    Ok(ReleaseHistoryRecord {
        id: row.get(0)?,
        kind: CatalogMediaKind::parse(&kind_str)?,
        movie_id: row.get(2)?,
        series_id: row.get(3)?,
        season_number: season_raw
            .map(|v| i64_to_u32(v, "release_history.season_number"))
            .transpose()?,
        episode_number: ep_raw
            .map(|v| i64_to_u32(v, "release_history.episode_number"))
            .transpose()?,
        event_type: ReleaseHistoryEventType::parse(&event_str)?,
        release_title: row.get(7)?,
        quality_name: row.get(8)?,
        score: score_raw
            .map(|v| i64_to_i32(v, "release_history.score"))
            .transpose()?,
        source_id: row.get(10)?,
        dedupe_key: row.get(11)?,
        info_hash: row.get(12)?,
        acquisition_id: row.get(13)?,
        file_path: row.get(14)?,
        message: row.get(15)?,
        created_at: Timestamp(row.get(16)?),
    })
}

fn read_blocklist(row: &Row<'_>) -> Result<BlocklistRecord, DbError> {
    let kind_str: String = row.get(1)?;
    Ok(BlocklistRecord {
        id: row.get(0)?,
        kind: CatalogMediaKind::parse(&kind_str)?,
        movie_id: row.get(2)?,
        series_id: row.get(3)?,
        release_title: row.get(4)?,
        quality_name: row.get(5)?,
        dedupe_key: row.get(6)?,
        info_hash: row.get(7)?,
        reason: row.get(8)?,
        expires_at: opt_ts(row.get(9)?),
        created_at: Timestamp(row.get(10)?),
    })
}

fn read_subtitle(row: &Row<'_>) -> Result<LibrarySubtitleRecord, DbError> {
    let fmt_str: String = row.get(3)?;
    Ok(LibrarySubtitleRecord {
        id: row.get(0)?,
        file_id: row.get(1)?,
        language: row.get(2)?,
        format: SubtitleFormat::parse(&fmt_str)?,
        path: row.get(4)?,
        provider: row.get(5)?,
        score: i64_to_i32(row.get(6)?, "library_subtitles.score")?,
        hearing_impaired: row.get::<_, i64>(7)? != 0,
        forced: row.get::<_, i64>(8)? != 0,
        created_at: Timestamp(row.get(9)?),
    })
}

pub(super) fn fetch_history_by_id(
    conn: &Connection,
    id: i64,
) -> Result<Option<ReleaseHistoryRecord>, DbError> {
    let sql = format!("SELECT {HISTORY_COLUMNS} FROM release_history WHERE id = ?1");
    let mut stmt = conn.prepare(&sql)?;
    let mut rows = stmt.query([id])?;
    match rows.next()? {
        Some(row) => Ok(Some(read_history(row)?)),
        None => Ok(None),
    }
}

pub(super) fn fetch_blocklist_by_id(
    conn: &Connection,
    id: i64,
) -> Result<Option<BlocklistRecord>, DbError> {
    let sql = format!("SELECT {BLOCKLIST_COLUMNS} FROM blocklist WHERE id = ?1");
    let mut stmt = conn.prepare(&sql)?;
    let mut rows = stmt.query([id])?;
    match rows.next()? {
        Some(row) => Ok(Some(read_blocklist(row)?)),
        None => Ok(None),
    }
}

pub(super) fn fetch_subtitle_by_id(
    conn: &Connection,
    id: i64,
) -> Result<Option<LibrarySubtitleRecord>, DbError> {
    let sql = format!("SELECT {SUBTITLE_COLUMNS} FROM library_subtitles WHERE id = ?1");
    let mut stmt = conn.prepare(&sql)?;
    let mut rows = stmt.query([id])?;
    match rows.next()? {
        Some(row) => Ok(Some(read_subtitle(row)?)),
        None => Ok(None),
    }
}

impl SqliteEmbeddedLibraryRepo {
    // --- release_history -------------------------------------------------

    pub async fn record_release_history(
        &self,
        input: &NewReleaseHistory,
    ) -> Result<ReleaseHistoryRecord, CoreError> {
        let input = input.clone();
        self.store
            .tx(move |tx| {
                let ts = now().millis();
                let norm_hash = input.info_hash.as_deref().map(str::to_ascii_lowercase);
                tx.execute(
                    "INSERT INTO release_history (
                         kind, movie_id, series_id, season_number, episode_number,
                         event_type, release_title, quality_name, score, source_id,
                         dedupe_key, info_hash, acquisition_id, file_path, message, created_at
                     ) VALUES (
                         ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16
                     )",
                    params![
                        input.kind.as_str(),
                        input.movie_id,
                        input.series_id,
                        input.season_number.map(i64::from),
                        input.episode_number.map(i64::from),
                        input.event_type.as_str(),
                        input.release_title,
                        input.quality_name,
                        input.score.map(i64::from),
                        input.source_id,
                        input.dedupe_key,
                        norm_hash,
                        input.acquisition_id,
                        input.file_path,
                        input.message,
                        ts
                    ],
                )?;
                let id = tx.last_insert_rowid();
                fetch_history_by_id(tx, id)?
                    .ok_or_else(|| CoreError::permanent("inserted release history missing").into())
            })
            .await
    }

    pub async fn release_history_by_id(
        &self,
        id: i64,
    ) -> Result<Option<ReleaseHistoryRecord>, CoreError> {
        self.store
            .run(move |conn| fetch_history_by_id(conn, id))
            .await
    }

    pub async fn list_release_history(
        &self,
        kind: Option<CatalogMediaKind>,
        limit: u32,
    ) -> Result<Vec<ReleaseHistoryRecord>, CoreError> {
        if limit == 0 {
            return Ok(Vec::new());
        }
        let lim = i64::from(limit);
        self.store
            .run(move |conn| {
                let mut out = Vec::new();
                if let Some(k) = kind {
                    let sql = format!(
                        "SELECT {HISTORY_COLUMNS} FROM release_history
                         WHERE kind = ?1 ORDER BY created_at DESC, id DESC LIMIT ?2"
                    );
                    let mut stmt = conn.prepare(&sql)?;
                    let mut rows = stmt.query(params![k.as_str(), lim])?;
                    while let Some(row) = rows.next()? {
                        out.push(read_history(row)?);
                    }
                } else {
                    let sql = format!(
                        "SELECT {HISTORY_COLUMNS} FROM release_history
                         ORDER BY created_at DESC, id DESC LIMIT ?1"
                    );
                    let mut stmt = conn.prepare(&sql)?;
                    let mut rows = stmt.query([lim])?;
                    while let Some(row) = rows.next()? {
                        out.push(read_history(row)?);
                    }
                }
                Ok(out)
            })
            .await
    }

    pub async fn release_history_for_acquisition(
        &self,
        acquisition_id: &str,
    ) -> Result<Vec<ReleaseHistoryRecord>, CoreError> {
        let acq = acquisition_id.to_owned();
        self.store
            .run(move |conn| {
                let sql = format!(
                    "SELECT {HISTORY_COLUMNS} FROM release_history
                     WHERE acquisition_id = ?1 ORDER BY created_at DESC, id DESC"
                );
                let mut stmt = conn.prepare(&sql)?;
                let mut rows = stmt.query([acq])?;
                let mut out = Vec::new();
                while let Some(row) = rows.next()? {
                    out.push(read_history(row)?);
                }
                Ok(out)
            })
            .await
    }

    // --- blocklist -------------------------------------------------------

    pub async fn add_blocklist(
        &self,
        input: &NewBlocklistEntry,
    ) -> Result<BlocklistRecord, CoreError> {
        if input.dedupe_key.trim().is_empty() {
            return Err(CoreError::invalid("blocklist dedupe_key cannot be empty"));
        }
        let input = input.clone();
        self.store
            .tx(move |tx| {
                let ts = now().millis();
                let norm_hash = input
                    .info_hash
                    .as_deref()
                    .map(|h| h.trim().to_ascii_lowercase())
                    .filter(|h| !h.is_empty());
                tx.execute(
                    "INSERT INTO blocklist (
                         kind, movie_id, series_id, release_title, quality_name,
                         dedupe_key, info_hash, reason, expires_at, created_at
                     ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                    params![
                        input.kind.as_str(),
                        input.movie_id,
                        input.series_id,
                        input.release_title,
                        input.quality_name,
                        input.dedupe_key.trim(),
                        norm_hash,
                        input.reason,
                        ts_ms(input.expires_at),
                        ts
                    ],
                )?;
                let id = tx.last_insert_rowid();
                fetch_blocklist_by_id(tx, id)?
                    .ok_or_else(|| CoreError::permanent("inserted blocklist entry missing").into())
            })
            .await
    }

    pub async fn blocklist_by_id(&self, id: i64) -> Result<Option<BlocklistRecord>, CoreError> {
        self.store
            .run(move |conn| fetch_blocklist_by_id(conn, id))
            .await
    }

    pub async fn list_blocklist(
        &self,
        kind: Option<CatalogMediaKind>,
    ) -> Result<Vec<BlocklistRecord>, CoreError> {
        self.store
            .run(move |conn| {
                let mut out = Vec::new();
                if let Some(k) = kind {
                    let sql = format!(
                        "SELECT {BLOCKLIST_COLUMNS} FROM blocklist
                         WHERE kind = ?1 ORDER BY created_at DESC, id DESC"
                    );
                    let mut stmt = conn.prepare(&sql)?;
                    let mut rows = stmt.query([k.as_str()])?;
                    while let Some(row) = rows.next()? {
                        out.push(read_blocklist(row)?);
                    }
                } else {
                    let sql = format!(
                        "SELECT {BLOCKLIST_COLUMNS} FROM blocklist
                         ORDER BY created_at DESC, id DESC"
                    );
                    let mut stmt = conn.prepare(&sql)?;
                    let mut rows = stmt.query([])?;
                    while let Some(row) = rows.next()? {
                        out.push(read_blocklist(row)?);
                    }
                }
                Ok(out)
            })
            .await
    }

    pub async fn remove_blocklist(&self, id: i64) -> Result<(), CoreError> {
        self.store
            .run(move |conn| {
                let changed = conn.execute("DELETE FROM blocklist WHERE id = ?1", [id])?;
                if changed == 0 {
                    return Err(CoreError::not_found(format!("blocklist entry {id}")).into());
                }
                Ok(())
            })
            .await
    }

    pub async fn clear_blocklist(
        &self,
        kind: Option<CatalogMediaKind>,
    ) -> Result<usize, CoreError> {
        self.store
            .run(move |conn| {
                let deleted = match kind {
                    Some(k) => {
                        conn.execute("DELETE FROM blocklist WHERE kind = ?1", [k.as_str()])?
                    }
                    None => conn.execute("DELETE FROM blocklist", [])?,
                };
                Ok(deleted)
            })
            .await
    }

    /// Checks whether a candidate release is currently blocked by `dedupe_key`
    /// or `info_hash` (ignoring rows whose `expires_at <= now_ts`).
    pub async fn is_blocked(
        &self,
        dedupe_key: Option<&str>,
        info_hash: Option<&str>,
        now_ts: Timestamp,
    ) -> Result<bool, CoreError> {
        let key_opt = dedupe_key
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned);
        let hash_opt = info_hash
            .map(|h| h.trim().to_ascii_lowercase())
            .filter(|s| !s.is_empty());
        if key_opt.is_none() && hash_opt.is_none() {
            return Ok(false);
        }
        let now_ms = now_ts.millis();
        self.store
            .run(move |conn| {
                if let Some(key) = &key_opt {
                    let hit: Option<i64> = conn
                        .query_row(
                            "SELECT 1 FROM blocklist
                             WHERE dedupe_key = ?1
                               AND (expires_at IS NULL OR expires_at > ?2)
                             LIMIT 1",
                            params![key, now_ms],
                            |r| r.get(0),
                        )
                        .optional()?;
                    if hit.is_some() {
                        return Ok(true);
                    }
                }
                if let Some(hash) = &hash_opt {
                    let hit: Option<i64> = conn
                        .query_row(
                            "SELECT 1 FROM blocklist
                             WHERE info_hash = ?1
                               AND (expires_at IS NULL OR expires_at > ?2)
                             LIMIT 1",
                            params![hash, now_ms],
                            |r| r.get(0),
                        )
                        .optional()?;
                    if hit.is_some() {
                        return Ok(true);
                    }
                }
                Ok(false)
            })
            .await
    }

    // --- library_subtitles -----------------------------------------------

    pub async fn add_subtitle(
        &self,
        input: &NewLibrarySubtitle,
    ) -> Result<LibrarySubtitleRecord, CoreError> {
        let lang = input.language.trim().to_ascii_lowercase();
        if lang.is_empty() {
            return Err(CoreError::invalid("subtitle language cannot be empty"));
        }
        let input = input.clone();
        self.store
            .tx(move |tx| {
                let file_exists: Option<i64> = tx
                    .query_row(
                        "SELECT 1 FROM library_files WHERE id = ?1",
                        [input.file_id],
                        |r| r.get(0),
                    )
                    .optional()?;
                if file_exists.is_none() {
                    return Err(
                        CoreError::not_found(format!("library file {}", input.file_id)).into(),
                    );
                }
                let ts = now().millis();
                tx.execute(
                    "INSERT INTO library_subtitles (
                         file_id, language, format, path, provider, score,
                         hearing_impaired, forced, created_at
                     ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                    params![
                        input.file_id,
                        lang,
                        input.format.as_str(),
                        input.path,
                        input.provider,
                        i64::from(input.score),
                        i64::from(input.hearing_impaired),
                        i64::from(input.forced),
                        ts
                    ],
                )?;
                let id = tx.last_insert_rowid();
                fetch_subtitle_by_id(tx, id)?
                    .ok_or_else(|| CoreError::permanent("inserted subtitle missing").into())
            })
            .await
    }

    pub async fn subtitle_by_id(
        &self,
        id: i64,
    ) -> Result<Option<LibrarySubtitleRecord>, CoreError> {
        self.store
            .run(move |conn| fetch_subtitle_by_id(conn, id))
            .await
    }

    pub async fn subtitles_for_file(
        &self,
        file_id: i64,
    ) -> Result<Vec<LibrarySubtitleRecord>, CoreError> {
        self.store
            .run(move |conn| {
                let sql = format!(
                    "SELECT {SUBTITLE_COLUMNS} FROM library_subtitles
                     WHERE file_id = ?1 ORDER BY language ASC, score DESC, id ASC"
                );
                let mut stmt = conn.prepare(&sql)?;
                let mut rows = stmt.query([file_id])?;
                let mut out = Vec::new();
                while let Some(row) = rows.next()? {
                    out.push(read_subtitle(row)?);
                }
                Ok(out)
            })
            .await
    }

    pub async fn subtitles_for_movie(
        &self,
        movie_id: i64,
    ) -> Result<Vec<LibrarySubtitleRecord>, CoreError> {
        self.store
            .run(move |conn| {
                let mut stmt = conn.prepare(
                    "SELECT sub.id, sub.file_id, sub.language, sub.format, sub.path,
                            sub.provider, sub.score, sub.hearing_impaired, sub.forced,
                            sub.created_at
                     FROM library_subtitles sub
                     JOIN library_files f ON f.id = sub.file_id
                     WHERE f.movie_id = ?1
                     ORDER BY sub.language ASC, sub.score DESC, sub.id ASC",
                )?;
                let mut rows = stmt.query([movie_id])?;
                let mut out = Vec::new();
                while let Some(row) = rows.next()? {
                    out.push(read_subtitle(row)?);
                }
                Ok(out)
            })
            .await
    }

    pub async fn subtitles_for_series(
        &self,
        series_id: i64,
    ) -> Result<Vec<LibrarySubtitleRecord>, CoreError> {
        self.store
            .run(move |conn| {
                let mut stmt = conn.prepare(
                    "SELECT sub.id, sub.file_id, sub.language, sub.format, sub.path,
                            sub.provider, sub.score, sub.hearing_impaired, sub.forced,
                            sub.created_at
                     FROM library_subtitles sub
                     JOIN library_files f ON f.id = sub.file_id
                     WHERE f.series_id = ?1
                     ORDER BY sub.file_id ASC, sub.language ASC, sub.score DESC",
                )?;
                let mut rows = stmt.query([series_id])?;
                let mut out = Vec::new();
                while let Some(row) = rows.next()? {
                    out.push(read_subtitle(row)?);
                }
                Ok(out)
            })
            .await
    }

    pub async fn delete_subtitle(&self, id: i64) -> Result<(), CoreError> {
        self.store
            .run(move |conn| {
                let changed = conn.execute("DELETE FROM library_subtitles WHERE id = ?1", [id])?;
                if changed == 0 {
                    return Err(CoreError::not_found(format!("subtitle {id}")).into());
                }
                Ok(())
            })
            .await
    }

    pub async fn delete_subtitles_for_file(&self, file_id: i64) -> Result<usize, CoreError> {
        self.store
            .run(move |conn| {
                let deleted = conn.execute(
                    "DELETE FROM library_subtitles WHERE file_id = ?1",
                    [file_id],
                )?;
                Ok(deleted)
            })
            .await
    }
}
