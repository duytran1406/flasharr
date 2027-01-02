//! CRUD and calendar/missing/cutoff-unmet queries for `library_movies`.

use flasharr_core::domain::{CoreError, Timestamp};
use rusqlite::{params, Connection, Row};

use super::{
    helpers::{
        decode_string_list, encode_string_list, fold_title, i64_to_u16, i64_to_u32, opt_f64_to_f32,
        opt_ts, ts_ms,
    },
    models::{DeletedMovieOutcome, MoviePatch, MovieRecord, MovieStatus, NewMovie},
    SqliteEmbeddedLibraryRepo,
};
use crate::{error::DbError, pool::now};

const MOVIE_SELECT: &str = "
    SELECT m.id, m.tmdb_id, m.imdb_id, m.title, m.title_folded, m.original_title,
           m.aliases_json, m.year, m.runtime_minutes, m.status, m.minimum_availability,
           m.release_date_ms, m.digital_date_ms, m.physical_date_ms, m.overview,
           m.poster, m.backdrop, m.genres_json, m.rating, m.collection_id,
           c.tmdb_id, c.title, m.root_folder_id, rf.path, m.folder_path,
           m.quality_profile_id, qp.name, m.delay_profile_id, dp.name, m.tags_json,
           m.monitored, m.has_file, m.cutoff_met, m.size_on_disk, m.refreshed_at,
           m.created_at, m.updated_at
    FROM library_movies m
    LEFT JOIN library_collections c  ON c.id  = m.collection_id
    LEFT JOIN library_root_folders rf ON rf.id = m.root_folder_id
    LEFT JOIN quality_profiles qp     ON qp.id = m.quality_profile_id
    LEFT JOIN delay_profiles dp       ON dp.id = m.delay_profile_id";

fn read_movie(row: &Row<'_>) -> Result<MovieRecord, DbError> {
    let tmdb_raw: i64 = row.get(1)?;
    let aliases_raw: String = row.get(6)?;
    let year_raw: Option<i64> = row.get(7)?;
    let runtime_raw: Option<i64> = row.get(8)?;
    let status_str: String = row.get(9)?;
    let min_avail_str: String = row.get(10)?;
    let genres_raw: String = row.get(17)?;
    let col_tmdb_raw: Option<i64> = row.get(20)?;
    let tags_raw: String = row.get(29)?;
    Ok(MovieRecord {
        id: row.get(0)?,
        tmdb_id: i64_to_u32(tmdb_raw, "library_movies.tmdb_id")?,
        imdb_id: row.get(2)?,
        title: row.get(3)?,
        title_folded: row.get(4)?,
        original_title: row.get(5)?,
        aliases: decode_string_list(&aliases_raw, "library_movies.aliases_json")?,
        year: year_raw
            .map(|v| i64_to_u16(v, "library_movies.year"))
            .transpose()?,
        runtime_minutes: runtime_raw
            .map(|v| i64_to_u32(v, "library_movies.runtime_minutes"))
            .transpose()?,
        status: MovieStatus::parse(&status_str)?,
        minimum_availability: MovieStatus::parse(&min_avail_str)?,
        release_date: opt_ts(row.get(11)?),
        digital_date: opt_ts(row.get(12)?),
        physical_date: opt_ts(row.get(13)?),
        overview: row.get(14)?,
        poster: row.get(15)?,
        backdrop: row.get(16)?,
        genres: decode_string_list(&genres_raw, "library_movies.genres_json")?,
        rating: opt_f64_to_f32(row.get(18)?),
        collection_id: row.get(19)?,
        collection_tmdb_id: col_tmdb_raw
            .map(|v| i64_to_u32(v, "library_collections.tmdb_id"))
            .transpose()?,
        collection_title: row.get(21)?,
        root_folder_id: row.get(22)?,
        root_folder_path: row.get(23)?,
        folder_path: row.get(24)?,
        quality_profile_id: row.get(25)?,
        quality_profile_name: row.get(26)?,
        delay_profile_id: row.get(27)?,
        delay_profile_name: row.get(28)?,
        tags: decode_string_list(&tags_raw, "library_movies.tags_json")?,
        monitored: row.get::<_, i64>(30)? != 0,
        has_file: row.get::<_, i64>(31)? != 0,
        cutoff_met: row.get::<_, i64>(32)? != 0,
        size_on_disk: row.get(33)?,
        refreshed_at: opt_ts(row.get(34)?),
        created_at: Timestamp(row.get(35)?),
        updated_at: Timestamp(row.get(36)?),
    })
}

pub(super) fn fetch_movie_by_id(
    conn: &Connection,
    id: i64,
) -> Result<Option<MovieRecord>, DbError> {
    let sql = format!("{MOVIE_SELECT} WHERE m.id = ?1");
    let mut stmt = conn.prepare(&sql)?;
    let mut rows = stmt.query([id])?;
    match rows.next()? {
        Some(row) => Ok(Some(read_movie(row)?)),
        None => Ok(None),
    }
}

fn apply_movie_patch(conn: &Connection, id: i64, patch: &MoviePatch) -> Result<bool, DbError> {
    let Some(current) = fetch_movie_by_id(conn, id)? else {
        return Ok(false);
    };
    let monitored = patch.monitored.unwrap_or(current.monitored);
    let qp_id = patch
        .quality_profile_id
        .unwrap_or(current.quality_profile_id);
    let dp_id = patch.delay_profile_id.unwrap_or(current.delay_profile_id);
    let rf_id = patch.root_folder_id.unwrap_or(current.root_folder_id);
    let folder = patch
        .folder_path
        .clone()
        .unwrap_or_else(|| current.folder_path.clone());
    let tags_json = match &patch.tags {
        Some(tags) => encode_string_list(tags)?,
        None => encode_string_list(&current.tags)?,
    };
    let min_avail = patch
        .minimum_availability
        .unwrap_or(current.minimum_availability);
    let status = patch.status.unwrap_or(current.status);
    let rel_ms = ts_ms(patch.release_date.unwrap_or(current.release_date));
    let dig_ms = ts_ms(patch.digital_date.unwrap_or(current.digital_date));
    let phy_ms = ts_ms(patch.physical_date.unwrap_or(current.physical_date));
    let overview = match &patch.overview {
        Some(v) => v.clone(),
        None => current.overview,
    };
    let poster = match &patch.poster {
        Some(v) => v.clone(),
        None => current.poster,
    };
    let rating = patch.rating.unwrap_or(current.rating).map(f64::from);
    let refreshed_ms = ts_ms(patch.refreshed_at.or(current.refreshed_at));
    let ts = now().millis();
    conn.execute(
        "UPDATE library_movies
         SET monitored = ?2, quality_profile_id = ?3, delay_profile_id = ?4,
             root_folder_id = ?5, folder_path = ?6, tags_json = ?7,
             minimum_availability = ?8, status = ?9, release_date_ms = ?10,
             digital_date_ms = ?11, physical_date_ms = ?12, overview = ?13,
             poster = ?14, rating = ?15, refreshed_at = ?16, updated_at = ?17
         WHERE id = ?1",
        params![
            id,
            i64::from(monitored),
            qp_id,
            dp_id,
            rf_id,
            folder,
            tags_json,
            min_avail.as_str(),
            status.as_str(),
            rel_ms,
            dig_ms,
            phy_ms,
            overview,
            poster,
            rating,
            refreshed_ms,
            ts
        ],
    )?;
    if patch.monitored == Some(false) {
        conn.execute(
            "UPDATE wanted_jobs SET state = 'paused', updated_at = ?2
             WHERE movie_id = ?1 AND state IN ('waiting_air_date', 'wanted', 'held')",
            params![id, ts],
        )?;
    } else if patch.monitored == Some(true) {
        conn.execute(
            "UPDATE wanted_jobs SET state = 'wanted', updated_at = ?2
             WHERE movie_id = ?1 AND state = 'paused'",
            params![id, ts],
        )?;
    }
    Ok(true)
}

fn insert_movie_tx(conn: &Connection, input: &NewMovie) -> Result<MovieRecord, DbError> {
    let title = input.title.trim();
    if title.is_empty() {
        return Err(CoreError::invalid("movie title cannot be empty").into());
    }
    let folded = fold_title(title);
    let aliases_json = encode_string_list(&input.aliases)?;
    let genres_json = encode_string_list(&input.genres)?;
    let tags_json = encode_string_list(&input.tags)?;
    let ts = now().millis();
    conn.execute(
        "INSERT INTO library_movies (
             tmdb_id, imdb_id, title, title_folded, original_title, aliases_json,
             year, runtime_minutes, status, minimum_availability, release_date_ms,
             digital_date_ms, physical_date_ms, overview, poster, backdrop,
             genres_json, rating, collection_id, root_folder_id, folder_path,
             quality_profile_id, delay_profile_id, tags_json, monitored,
             has_file, cutoff_met, size_on_disk, refreshed_at, created_at, updated_at
         ) VALUES (
             ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16,
             ?17, ?18, ?19, ?20, ?21, ?22, ?23, ?24, ?25, 0, 0, 0, ?26, ?26, ?26
         )",
        params![
            i64::from(input.tmdb_id),
            input.imdb_id,
            title,
            folded,
            input.original_title,
            aliases_json,
            input.year.map(i64::from),
            input.runtime_minutes.map(i64::from),
            input.status.as_str(),
            input.minimum_availability.as_str(),
            ts_ms(input.release_date),
            ts_ms(input.digital_date),
            ts_ms(input.physical_date),
            input.overview,
            input.poster,
            input.backdrop,
            genres_json,
            input.rating.map(f64::from),
            input.collection_id,
            input.root_folder_id,
            input.folder_path,
            input.quality_profile_id,
            input.delay_profile_id,
            tags_json,
            i64::from(input.monitored),
            ts
        ],
    )?;
    let id = conn.last_insert_rowid();
    fetch_movie_by_id(conn, id)?
        .ok_or_else(|| CoreError::permanent("inserted movie missing").into())
}

pub(super) fn query_movies_where(
    conn: &Connection,
    where_and_order: &str,
    params_slice: &[&dyn rusqlite::ToSql],
) -> Result<Vec<MovieRecord>, DbError> {
    let sql = format!("{MOVIE_SELECT} {where_and_order}");
    let mut stmt = conn.prepare(&sql)?;
    let mut rows = stmt.query(params_slice)?;
    let mut out = Vec::new();
    while let Some(row) = rows.next()? {
        out.push(read_movie(row)?);
    }
    Ok(out)
}

impl SqliteEmbeddedLibraryRepo {
    pub async fn insert_movie(&self, input: &NewMovie) -> Result<MovieRecord, CoreError> {
        let input = input.clone();
        self.store.tx(move |tx| insert_movie_tx(tx, &input)).await
    }

    pub async fn movie_by_id(&self, id: i64) -> Result<Option<MovieRecord>, CoreError> {
        self.store
            .run(move |conn| fetch_movie_by_id(conn, id))
            .await
    }

    pub async fn movie_by_tmdb_id(&self, tmdb_id: u32) -> Result<Option<MovieRecord>, CoreError> {
        self.store
            .run(move |conn| {
                let mut list =
                    query_movies_where(conn, "WHERE m.tmdb_id = ?1", &[&i64::from(tmdb_id)])?;
                Ok(list.pop())
            })
            .await
    }

    /// Current, confirmed collection membership for one acquisition page.
    /// Returns external TMDB collection ids, never local database ids.
    pub async fn movie_collections_by_tmdb_ids(
        &self,
        tmdb_ids: &[u32],
    ) -> Result<Vec<(u32, u32, String)>, CoreError> {
        if tmdb_ids.is_empty() {
            return Ok(Vec::new());
        }
        let ids = tmdb_ids.to_vec();
        self.store
            .run(move |conn| {
                let placeholders = vec!["?"; ids.len()].join(",");
                let mut stmt = conn.prepare(&format!(
                    "SELECT m.tmdb_id, c.tmdb_id, c.title FROM library_movies m \
                     JOIN library_collections c ON c.id = m.collection_id \
                     WHERE m.tmdb_id IN ({placeholders}) AND c.tmdb_id > 0"
                ))?;
                let rows = stmt.query_map(rusqlite::params_from_iter(ids), |row| {
                    Ok((row.get(0)?, row.get(1)?, row.get(2)?))
                })?;
                Ok(rows.collect::<Result<Vec<_>, _>>()?)
            })
            .await
    }

    pub async fn all_movies(&self) -> Result<Vec<MovieRecord>, CoreError> {
        self.store
            .run(|conn| query_movies_where(conn, "ORDER BY m.title_folded ASC, m.id ASC", &[]))
            .await
    }

    pub async fn movies_calendar(
        &self,
        from: Timestamp,
        to: Timestamp,
    ) -> Result<Vec<MovieRecord>, CoreError> {
        let from_ms = from.millis();
        let to_ms = to.millis();
        self.store
            .run(move |conn| {
                query_movies_where(
                    conn,
                    "WHERE COALESCE(m.digital_date_ms, m.release_date_ms, m.physical_date_ms)
                           BETWEEN ?1 AND ?2
                     ORDER BY COALESCE(m.digital_date_ms, m.release_date_ms, m.physical_date_ms) ASC,
                              m.id ASC",
                    &[&from_ms, &to_ms],
                )
            })
            .await
    }

    pub async fn missing_movies(&self) -> Result<Vec<MovieRecord>, CoreError> {
        self.store
            .run(|conn| {
                query_movies_where(
                    conn,
                    "WHERE m.monitored = 1 AND m.has_file = 0
                     ORDER BY m.title_folded ASC, m.id ASC",
                    &[],
                )
            })
            .await
    }

    pub async fn cutoff_unmet_movies(&self) -> Result<Vec<MovieRecord>, CoreError> {
        self.store
            .run(|conn| {
                query_movies_where(
                    conn,
                    "WHERE m.monitored = 1 AND m.has_file = 1 AND m.cutoff_met = 0
                     ORDER BY m.title_folded ASC, m.id ASC",
                    &[],
                )
            })
            .await
    }

    pub async fn update_movie(
        &self,
        id: i64,
        patch: &MoviePatch,
    ) -> Result<MovieRecord, CoreError> {
        let patch = patch.clone();
        self.store
            .tx(move |tx| {
                if !apply_movie_patch(tx, id, &patch)? {
                    return Err(CoreError::not_found(format!("movie {id}")).into());
                }
                fetch_movie_by_id(tx, id)?
                    .ok_or_else(|| CoreError::permanent("updated movie missing").into())
            })
            .await
    }

    pub async fn bulk_update_movies(
        &self,
        ids: &[i64],
        patch: &MoviePatch,
    ) -> Result<usize, CoreError> {
        if ids.is_empty() {
            return Ok(0);
        }
        let ids = ids.to_vec();
        let patch = patch.clone();
        self.store
            .tx(move |tx| {
                let mut count = 0usize;
                for id in ids {
                    if apply_movie_patch(tx, id, &patch)? {
                        count += 1;
                    }
                }
                Ok(count)
            })
            .await
    }

    pub async fn delete_movie(&self, id: i64) -> Result<DeletedMovieOutcome, CoreError> {
        self.store
            .tx(move |tx| {
                let Some(movie) = fetch_movie_by_id(tx, id)? else {
                    return Err(CoreError::not_found(format!("movie {id}")).into());
                };
                let mut stmt = tx.prepare(
                    "SELECT absolute_path FROM library_files WHERE movie_id = ?1 ORDER BY id ASC",
                )?;
                let file_paths = stmt
                    .query_map([id], |row| row.get::<_, String>(0))?
                    .collect::<Result<Vec<_>, _>>()?;
                drop(stmt);
                tx.execute("DELETE FROM library_movies WHERE id = ?1", [id])?;
                Ok(DeletedMovieOutcome { movie, file_paths })
            })
            .await
    }
}
