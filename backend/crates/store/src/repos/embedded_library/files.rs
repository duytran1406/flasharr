//! `library_files` CRUD, atomic movie/episode import registration, and
//! safe upgrade file-swap bookkeeping.

use std::collections::HashSet;

use flasharr_core::domain::{CoreError, Timestamp};
use rusqlite::{params, Connection, OptionalExtension, Row};

use super::{
    helpers::{decode_string_list, encode_string_list, i64_to_i32, validate_json_text},
    models::{
        FileImportOutcome, LibraryFileKind, LibraryFileRecord, NewEpisodeFile, NewMovieFile,
        WantedTargetKind,
    },
    SqliteEmbeddedLibraryRepo,
};
use crate::{error::DbError, pool::now};

pub(super) const FILE_COLUMNS: &str = "
    id, kind, movie_id, series_id, relative_path, absolute_path, size_bytes,
    quality_name, quality_score, custom_format_score, resolution, source,
    video_codec, audio_codec, hdr_flags, languages_json, probed_json,
    release_group, original_release, acquisition_id, placed_kind, imported_at";

pub(super) fn read_library_file(row: &Row<'_>) -> Result<LibraryFileRecord, DbError> {
    let kind_str: String = row.get(1)?;
    let hdr_raw: String = row.get(14)?;
    let lang_raw: String = row.get(15)?;
    Ok(LibraryFileRecord {
        id: row.get(0)?,
        kind: LibraryFileKind::parse(&kind_str)?,
        movie_id: row.get(2)?,
        series_id: row.get(3)?,
        relative_path: row.get(4)?,
        absolute_path: row.get(5)?,
        size_bytes: row.get(6)?,
        quality_name: row.get(7)?,
        quality_score: i64_to_i32(row.get(8)?, "library_files.quality_score")?,
        custom_format_score: i64_to_i32(row.get(9)?, "library_files.custom_format_score")?,
        resolution: row.get(10)?,
        source: row.get(11)?,
        video_codec: row.get(12)?,
        audio_codec: row.get(13)?,
        hdr_flags: decode_string_list(&hdr_raw, "library_files.hdr_flags")?,
        languages: decode_string_list(&lang_raw, "library_files.languages_json")?,
        probed_json: row.get(16)?,
        release_group: row.get(17)?,
        original_release: row.get(18)?,
        acquisition_id: row.get(19)?,
        placed_kind: row.get(20)?,
        imported_at: Timestamp(row.get(21)?),
    })
}

pub(super) fn fetch_file_by_id(
    conn: &Connection,
    id: i64,
) -> Result<Option<LibraryFileRecord>, DbError> {
    let sql = format!("SELECT {FILE_COLUMNS} FROM library_files WHERE id = ?1");
    let mut stmt = conn.prepare(&sql)?;
    let mut rows = stmt.query([id])?;
    match rows.next()? {
        Some(row) => Ok(Some(read_library_file(row)?)),
        None => Ok(None),
    }
}

fn insert_movie_file_row(conn: &Connection, input: &NewMovieFile, ts: i64) -> Result<i64, DbError> {
    conn.execute(
        "DELETE FROM library_files WHERE movie_id = ?1 OR absolute_path = ?2",
        params![input.movie_id, input.absolute_path],
    )?;
    let hdr_json = encode_string_list(&input.hdr_flags)?;
    let lang_json = encode_string_list(&input.languages)?;
    conn.execute(
        "INSERT INTO library_files (
             kind, movie_id, series_id, relative_path, absolute_path, size_bytes,
             quality_name, quality_score, custom_format_score, resolution, source,
             video_codec, audio_codec, hdr_flags, languages_json, probed_json,
             release_group, original_release, acquisition_id, placed_kind, imported_at
         ) VALUES (
             'movie', ?1, NULL, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13,
             ?14, ?15, ?16, ?17, ?18, ?19
         )",
        params![
            input.movie_id,
            input.relative_path,
            input.absolute_path,
            input.size_bytes,
            input.quality_name,
            i64::from(input.quality_score),
            i64::from(input.custom_format_score),
            input.resolution,
            input.source,
            input.video_codec,
            input.audio_codec,
            hdr_json,
            lang_json,
            input.probed_json,
            input.release_group,
            input.original_release,
            input.acquisition_id,
            input.placed_kind,
            ts
        ],
    )?;
    Ok(conn.last_insert_rowid())
}

fn import_movie_file_tx(
    conn: &Connection,
    input: &NewMovieFile,
    cutoff_met: bool,
) -> Result<FileImportOutcome, DbError> {
    if input.size_bytes < 0 {
        return Err(CoreError::invalid("file size_bytes cannot be negative").into());
    }
    validate_json_text(&input.probed_json, "library_files.probed_json")?;
    let movie_exists: Option<i64> = conn
        .query_row(
            "SELECT 1 FROM library_movies WHERE id = ?1",
            [input.movie_id],
            |r| r.get(0),
        )
        .optional()?;
    if movie_exists.is_none() {
        return Err(CoreError::not_found(format!("movie {}", input.movie_id)).into());
    }
    let mut old_stmt = conn
        .prepare("SELECT id, absolute_path FROM library_files WHERE movie_id = ?1 ORDER BY id")?;
    let old_rows = old_stmt
        .query_map([input.movie_id], |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    drop(old_stmt);
    let upgraded = !old_rows.is_empty();
    let mut superseded_paths = Vec::new();
    for (_old_id, old_path) in old_rows {
        if old_path != input.absolute_path && !superseded_paths.contains(&old_path) {
            superseded_paths.push(old_path);
        }
    }
    let ts = now().millis();
    let new_id = insert_movie_file_row(conn, input, ts)?;
    conn.execute(
        "UPDATE library_movies
         SET has_file = 1, cutoff_met = ?2, size_on_disk = ?3, updated_at = ?4
         WHERE id = ?1",
        params![input.movie_id, i64::from(cutoff_met), input.size_bytes, ts],
    )?;
    sync_movie_wanted_after_import(conn, input.movie_id, cutoff_met, ts)?;
    let file = fetch_file_by_id(conn, new_id)?
        .ok_or_else(|| CoreError::permanent("imported movie file missing"))?;
    Ok(FileImportOutcome {
        file,
        upgraded,
        superseded_paths,
    })
}

fn sync_movie_wanted_after_import(
    conn: &Connection,
    movie_id: i64,
    cutoff_met: bool,
    ts: i64,
) -> Result<(), DbError> {
    let key = WantedTargetKind::movie_key(movie_id);
    if cutoff_met {
        conn.execute("DELETE FROM wanted_jobs WHERE target_key = ?1", [key])?;
    } else {
        conn.execute(
            "UPDATE wanted_jobs
             SET reason = 'cutoff_unmet', state = 'wanted', active_acq_id = NULL,
                 held_candidate_json = NULL, hold_until_ms = NULL, updated_at = ?2
             WHERE target_key = ?1 AND state != 'paused'",
            params![key, ts],
        )?;
    }
    Ok(())
}

fn collect_prior_episode_files(
    conn: &Connection,
    series_id: i64,
    episodes: &[(u32, u32)],
) -> Result<Vec<i64>, DbError> {
    let mut old_ids = Vec::new();
    for (season, episode) in episodes {
        let found: Option<Option<i64>> = conn
            .query_row(
                "SELECT file_id FROM library_episodes
                 WHERE series_id = ?1 AND season_number = ?2 AND episode_number = ?3",
                params![series_id, i64::from(*season), i64::from(*episode)],
                |r| r.get(0),
            )
            .optional()?;
        let Some(fid_opt) = found else {
            return Err(CoreError::not_found(format!(
                "episode S{season:02}E{episode:02} of series {series_id}"
            ))
            .into());
        };
        if let Some(fid) = fid_opt {
            if !old_ids.contains(&fid) {
                old_ids.push(fid);
            }
        }
    }
    Ok(old_ids)
}

fn insert_episode_file_row(
    conn: &Connection,
    input: &NewEpisodeFile,
    ts: i64,
) -> Result<i64, DbError> {
    conn.execute(
        "DELETE FROM library_files WHERE absolute_path = ?1",
        [&input.absolute_path],
    )?;
    let hdr_json = encode_string_list(&input.hdr_flags)?;
    let lang_json = encode_string_list(&input.languages)?;
    conn.execute(
        "INSERT INTO library_files (
             kind, movie_id, series_id, relative_path, absolute_path, size_bytes,
             quality_name, quality_score, custom_format_score, resolution, source,
             video_codec, audio_codec, hdr_flags, languages_json, probed_json,
             release_group, original_release, acquisition_id, placed_kind, imported_at
         ) VALUES (
             'episode', NULL, ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13,
             ?14, ?15, ?16, ?17, ?18, ?19
         )",
        params![
            input.series_id,
            input.relative_path,
            input.absolute_path,
            input.size_bytes,
            input.quality_name,
            i64::from(input.quality_score),
            i64::from(input.custom_format_score),
            input.resolution,
            input.source,
            input.video_codec,
            input.audio_codec,
            hdr_json,
            lang_json,
            input.probed_json,
            input.release_group,
            input.original_release,
            input.acquisition_id,
            input.placed_kind,
            ts
        ],
    )?;
    Ok(conn.last_insert_rowid())
}

fn import_episode_file_tx(
    conn: &Connection,
    input: &NewEpisodeFile,
    episodes: &[(u32, u32)],
    cutoff_met: bool,
) -> Result<FileImportOutcome, DbError> {
    if episodes.is_empty() {
        return Err(CoreError::invalid("episode file import requires at least one episode").into());
    }
    if input.size_bytes < 0 {
        return Err(CoreError::invalid("file size_bytes cannot be negative").into());
    }
    validate_json_text(&input.probed_json, "library_files.probed_json")?;
    let series_exists: Option<i64> = conn
        .query_row(
            "SELECT 1 FROM library_series WHERE id = ?1",
            [input.series_id],
            |r| r.get(0),
        )
        .optional()?;
    if series_exists.is_none() {
        return Err(CoreError::not_found(format!("series {}", input.series_id)).into());
    }
    let prior_file_ids = collect_prior_episode_files(conn, input.series_id, episodes)?;
    let upgraded = !prior_file_ids.is_empty();
    let ts = now().millis();
    let new_file_id = insert_episode_file_row(conn, input, ts)?;
    for (season, episode) in episodes {
        conn.execute(
            "UPDATE library_episodes
             SET has_file = 1, cutoff_met = ?4, file_id = ?5, updated_at = ?6
             WHERE series_id = ?1 AND season_number = ?2 AND episode_number = ?3",
            params![
                input.series_id,
                i64::from(*season),
                i64::from(*episode),
                i64::from(cutoff_met),
                new_file_id,
                ts
            ],
        )?;
        let ep_key = WantedTargetKind::episode_key(input.series_id, *season, *episode);
        if cutoff_met {
            conn.execute("DELETE FROM wanted_jobs WHERE target_key = ?1", [ep_key])?;
        } else {
            conn.execute(
                "UPDATE wanted_jobs
                 SET reason = 'cutoff_unmet', state = 'wanted', active_acq_id = NULL,
                     held_candidate_json = NULL, hold_until_ms = NULL, updated_at = ?2
                 WHERE target_key = ?1 AND state != 'paused'",
                params![ep_key, ts],
            )?;
        }
    }
    let superseded_paths =
        cleanup_orphaned_episode_files(conn, &prior_file_ids, new_file_id, &input.absolute_path)?;
    conn.execute(
        "UPDATE library_series SET updated_at = ?2 WHERE id = ?1",
        params![input.series_id, ts],
    )?;
    let file = fetch_file_by_id(conn, new_file_id)?
        .ok_or_else(|| CoreError::permanent("imported episode file missing"))?;
    Ok(FileImportOutcome {
        file,
        upgraded,
        superseded_paths,
    })
}

fn cleanup_orphaned_episode_files(
    conn: &Connection,
    prior_file_ids: &[i64],
    new_file_id: i64,
    new_abs_path: &str,
) -> Result<Vec<String>, DbError> {
    let mut superseded_paths = Vec::new();
    for &old_id in prior_file_ids {
        if old_id == new_file_id {
            continue;
        }
        let refs: i64 = conn.query_row(
            "SELECT COUNT(*) FROM library_episodes WHERE file_id = ?1",
            [old_id],
            |r| r.get(0),
        )?;
        if refs == 0 {
            let old_path: Option<String> = conn
                .query_row(
                    "SELECT absolute_path FROM library_files WHERE id = ?1",
                    [old_id],
                    |r| r.get(0),
                )
                .optional()?;
            if let Some(path) = old_path {
                if path != new_abs_path && !superseded_paths.contains(&path) {
                    superseded_paths.push(path);
                }
            }
            conn.execute("DELETE FROM library_files WHERE id = ?1", [old_id])?;
        }
    }
    Ok(superseded_paths)
}

fn remove_file_tx(conn: &Connection, file_id: i64) -> Result<Option<LibraryFileRecord>, DbError> {
    let Some(record) = fetch_file_by_id(conn, file_id)? else {
        return Ok(None);
    };
    let ts = now().millis();
    if record.kind == LibraryFileKind::Episode {
        conn.execute(
            "UPDATE library_episodes
             SET has_file = 0, cutoff_met = 0, file_id = NULL, updated_at = ?2
             WHERE file_id = ?1",
            params![file_id, ts],
        )?;
    }
    conn.execute("DELETE FROM library_files WHERE id = ?1", [file_id])?;
    if let Some(movie_id) = record.movie_id {
        let remaining_bytes: i64 = conn.query_row(
            "SELECT COALESCE(SUM(size_bytes), 0) FROM library_files WHERE movie_id = ?1",
            [movie_id],
            |r| r.get(0),
        )?;
        let has_remaining = i64::from(remaining_bytes > 0);
        conn.execute(
            "UPDATE library_movies
             SET has_file = ?2,
                 cutoff_met = CASE WHEN ?2 = 0 THEN 0 ELSE cutoff_met END,
                 size_on_disk = ?3,
                 updated_at = ?4
             WHERE id = ?1",
            params![movie_id, has_remaining, remaining_bytes, ts],
        )?;
    }
    Ok(Some(record))
}

impl SqliteEmbeddedLibraryRepo {
    pub async fn file_by_id(&self, id: i64) -> Result<Option<LibraryFileRecord>, CoreError> {
        self.store.run(move |conn| fetch_file_by_id(conn, id)).await
    }

    pub async fn file_by_path(
        &self,
        absolute_path: &str,
    ) -> Result<Option<LibraryFileRecord>, CoreError> {
        let path = absolute_path.to_owned();
        self.store
            .run(move |conn| {
                let sql =
                    format!("SELECT {FILE_COLUMNS} FROM library_files WHERE absolute_path = ?1");
                let mut stmt = conn.prepare(&sql)?;
                let mut rows = stmt.query([path])?;
                match rows.next()? {
                    Some(row) => Ok(Some(read_library_file(row)?)),
                    None => Ok(None),
                }
            })
            .await
    }

    pub async fn files_for_movie(
        &self,
        movie_id: i64,
    ) -> Result<Vec<LibraryFileRecord>, CoreError> {
        self.store
            .run(move |conn| {
                let sql = format!(
                    "SELECT {FILE_COLUMNS} FROM library_files
                     WHERE movie_id = ?1 ORDER BY id ASC"
                );
                let mut stmt = conn.prepare(&sql)?;
                let mut rows = stmt.query([movie_id])?;
                let mut out = Vec::new();
                while let Some(row) = rows.next()? {
                    out.push(read_library_file(row)?);
                }
                Ok(out)
            })
            .await
    }

    pub async fn files_for_series(
        &self,
        series_id: i64,
    ) -> Result<Vec<LibraryFileRecord>, CoreError> {
        self.store
            .run(move |conn| {
                let sql = format!(
                    "SELECT {FILE_COLUMNS} FROM library_files
                     WHERE series_id = ?1 ORDER BY relative_path ASC, id ASC"
                );
                let mut stmt = conn.prepare(&sql)?;
                let mut rows = stmt.query([series_id])?;
                let mut out = Vec::new();
                while let Some(row) = rows.next()? {
                    out.push(read_library_file(row)?);
                }
                Ok(out)
            })
            .await
    }

    pub async fn all_tracked_file_paths(&self) -> Result<HashSet<String>, CoreError> {
        self.store
            .run(|conn| {
                let mut stmt = conn.prepare("SELECT absolute_path FROM library_files")?;
                let paths = stmt
                    .query_map([], |row| row.get::<_, String>(0))?
                    .collect::<Result<HashSet<_>, _>>()?;
                Ok(paths)
            })
            .await
    }

    pub async fn import_movie_file(
        &self,
        input: &NewMovieFile,
        cutoff_met: bool,
    ) -> Result<FileImportOutcome, CoreError> {
        let input = input.clone();
        self.store
            .tx(move |tx| import_movie_file_tx(tx, &input, cutoff_met))
            .await
    }

    pub async fn import_episode_file(
        &self,
        input: &NewEpisodeFile,
        episodes: &[(u32, u32)],
        cutoff_met: bool,
    ) -> Result<FileImportOutcome, CoreError> {
        let input = input.clone();
        let episodes = episodes.to_vec();
        self.store
            .tx(move |tx| import_episode_file_tx(tx, &input, &episodes, cutoff_met))
            .await
    }

    pub async fn update_file_paths(
        &self,
        file_id: i64,
        relative_path: &str,
        absolute_path: &str,
    ) -> Result<LibraryFileRecord, CoreError> {
        let rel = relative_path.to_owned();
        let abs = absolute_path.to_owned();
        self.store
            .tx(move |tx| {
                let changed = tx.execute(
                    "UPDATE library_files SET relative_path = ?2, absolute_path = ?3 WHERE id = ?1",
                    params![file_id, rel, abs],
                )?;
                if changed == 0 {
                    return Err(CoreError::not_found(format!("library file {file_id}")).into());
                }
                fetch_file_by_id(tx, file_id)?
                    .ok_or_else(|| CoreError::permanent("updated library file missing").into())
            })
            .await
    }

    pub async fn update_file_probe(
        &self,
        file_id: i64,
        probed_json: &str,
    ) -> Result<LibraryFileRecord, CoreError> {
        let json = probed_json.to_owned();
        self.store
            .tx(move |tx| {
                validate_json_text(&json, "library_files.probed_json")?;
                let changed = tx.execute(
                    "UPDATE library_files SET probed_json = ?2 WHERE id = ?1",
                    params![file_id, json],
                )?;
                if changed == 0 {
                    return Err(CoreError::not_found(format!("library file {file_id}")).into());
                }
                fetch_file_by_id(tx, file_id)?
                    .ok_or_else(|| CoreError::permanent("probed library file missing").into())
            })
            .await
    }

    pub async fn remove_file(&self, file_id: i64) -> Result<Option<LibraryFileRecord>, CoreError> {
        self.store.tx(move |tx| remove_file_tx(tx, file_id)).await
    }
}
