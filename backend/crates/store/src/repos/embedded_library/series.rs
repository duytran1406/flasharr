//! CRUD, monitoring, calendar, missing, and cutoff-unmet queries for
//! `library_series`, `library_seasons`, and `library_episodes`.

use flasharr_core::{
    domain::{CoreError, Timestamp},
    ports::MonitorScope,
};
use rusqlite::{params, Connection, OptionalExtension, Row};

use super::{
    helpers::{
        decode_string_list, encode_string_list, fold_title, i64_to_u16, i64_to_u32, opt_f64_to_f32,
        opt_ts, ts_ms,
    },
    models::{
        DeletedSeriesOutcome, EpisodeRecord, EpisodeWithSeriesRecord, NewEpisode, NewSeason,
        NewSeries, SeasonRecord, SeriesPatch, SeriesRecord, SeriesStatus, SeriesType,
    },
    SqliteEmbeddedLibraryRepo,
};
use crate::{error::DbError, pool::now};

const SERIES_SELECT: &str = "
    SELECT s.id, s.tvdb_id, s.tmdb_id, s.imdb_id, s.title, s.title_folded,
           s.original_title, s.aliases_json, s.year, s.series_type, s.status,
           s.network, s.runtime_minutes, s.overview, s.poster, s.backdrop,
           s.genres_json, s.rating, s.root_folder_id, rf.path, s.folder_path,
           s.season_folder, s.quality_profile_id, qp.name, s.delay_profile_id,
           dp.name, s.tags_json, s.monitored, s.next_air_date_ms,
           COALESCE((SELECT SUM(f.size_bytes) FROM library_files f WHERE f.series_id = s.id), 0),
           (SELECT COUNT(*) FROM library_seasons sn WHERE sn.series_id = s.id),
           COUNT(ep.id) FILTER (WHERE ep.has_file = 1), COUNT(ep.id),
           COUNT(ep.id) FILTER (WHERE ep.season_number > 0 AND
               (ep.has_file = 1 OR ep.air_date_ms IS NULL OR
                ep.air_date_ms <= unixepoch('subsec') * 1000)),
           COUNT(ep.id) FILTER (WHERE ep.season_number > 0 AND ep.has_file = 1),
           s.refreshed_at, s.created_at, s.updated_at
    FROM library_series s
    LEFT JOIN library_root_folders rf ON rf.id = s.root_folder_id
    LEFT JOIN quality_profiles qp     ON qp.id = s.quality_profile_id
    LEFT JOIN delay_profiles dp       ON dp.id = s.delay_profile_id
    LEFT JOIN library_episodes ep     ON ep.series_id = s.id";

pub(super) const EPISODE_SELECT: &str = "
    SELECT ep.id, ep.series_id, ep.season_number, ep.episode_number,
           ep.absolute_number, ep.title, ep.overview, ep.air_date_ms,
           ep.air_date_utc, ep.monitored, ep.has_file, ep.cutoff_met,
           ep.file_id, f.absolute_path, f.quality_name, ep.updated_at
    FROM library_episodes ep
    LEFT JOIN library_files f ON f.id = ep.file_id";

fn read_series(row: &Row<'_>) -> Result<SeriesRecord, DbError> {
    let tvdb_raw: i64 = row.get(1)?;
    let tmdb_raw: Option<i64> = row.get(2)?;
    let aliases_raw: String = row.get(7)?;
    let year_raw: Option<i64> = row.get(8)?;
    let type_str: String = row.get(9)?;
    let status_str: String = row.get(10)?;
    let runtime_raw: Option<i64> = row.get(12)?;
    let genres_raw: String = row.get(16)?;
    let tags_raw: String = row.get(26)?;
    Ok(SeriesRecord {
        id: row.get(0)?,
        tvdb_id: i64_to_u32(tvdb_raw, "library_series.tvdb_id")?,
        tmdb_id: tmdb_raw
            .map(|v| i64_to_u32(v, "library_series.tmdb_id"))
            .transpose()?,
        imdb_id: row.get(3)?,
        title: row.get(4)?,
        title_folded: row.get(5)?,
        original_title: row.get(6)?,
        aliases: decode_string_list(&aliases_raw, "library_series.aliases_json")?,
        year: year_raw
            .map(|v| i64_to_u16(v, "library_series.year"))
            .transpose()?,
        series_type: SeriesType::parse(&type_str)?,
        status: SeriesStatus::parse(&status_str)?,
        network: row.get(11)?,
        runtime_minutes: runtime_raw
            .map(|v| i64_to_u32(v, "library_series.runtime_minutes"))
            .transpose()?,
        overview: row.get(13)?,
        poster: row.get(14)?,
        backdrop: row.get(15)?,
        genres: decode_string_list(&genres_raw, "library_series.genres_json")?,
        rating: opt_f64_to_f32(row.get(17)?),
        root_folder_id: row.get(18)?,
        root_folder_path: row.get(19)?,
        folder_path: row.get(20)?,
        season_folder: row.get::<_, i64>(21)? != 0,
        quality_profile_id: row.get(22)?,
        quality_profile_name: row.get(23)?,
        delay_profile_id: row.get(24)?,
        delay_profile_name: row.get(25)?,
        tags: decode_string_list(&tags_raw, "library_series.tags_json")?,
        monitored: row.get::<_, i64>(27)? != 0,
        next_air_date: opt_ts(row.get(28)?),
        size_on_disk: row.get(29)?,
        season_count: i64_to_u32(row.get(30)?, "season_count")?,
        episode_file_count: i64_to_u32(row.get(31)?, "episode_file_count")?,
        total_episode_count: i64_to_u32(row.get(32)?, "total_episode_count")?,
        coverage_episode_count: i64_to_u32(row.get(33)?, "coverage_episode_count")?,
        coverage_file_count: i64_to_u32(row.get(34)?, "coverage_file_count")?,
        refreshed_at: opt_ts(row.get(35)?),
        created_at: Timestamp(row.get(36)?),
        updated_at: Timestamp(row.get(37)?),
    })
}

fn read_season(row: &Row<'_>) -> Result<SeasonRecord, DbError> {
    Ok(SeasonRecord {
        series_id: row.get(0)?,
        season_number: i64_to_u32(row.get(1)?, "library_seasons.season_number")?,
        monitored: row.get::<_, i64>(2)? != 0,
        poster: row.get(3)?,
        overview: row.get(4)?,
    })
}

pub(super) fn read_episode(row: &Row<'_>) -> Result<EpisodeRecord, DbError> {
    let abs_raw: Option<i64> = row.get(4)?;
    Ok(EpisodeRecord {
        id: row.get(0)?,
        series_id: row.get(1)?,
        season_number: i64_to_u32(row.get(2)?, "library_episodes.season_number")?,
        episode_number: i64_to_u32(row.get(3)?, "library_episodes.episode_number")?,
        absolute_number: abs_raw
            .map(|v| i64_to_u32(v, "library_episodes.absolute_number"))
            .transpose()?,
        title: row.get(5)?,
        overview: row.get(6)?,
        air_date: opt_ts(row.get(7)?),
        air_date_utc: row.get(8)?,
        monitored: row.get::<_, i64>(9)? != 0,
        has_file: row.get::<_, i64>(10)? != 0,
        cutoff_met: row.get::<_, i64>(11)? != 0,
        file_id: row.get(12)?,
        file_path: row.get(13)?,
        file_quality: row.get(14)?,
        updated_at: Timestamp(row.get(15)?),
    })
}

fn read_episode_with_series(row: &Row<'_>) -> Result<EpisodeWithSeriesRecord, DbError> {
    let episode = read_episode(row)?;
    let year_raw: Option<i64> = row.get(17)?;
    let tvdb_raw: i64 = row.get(18)?;
    let tmdb_raw: Option<i64> = row.get(19)?;
    Ok(EpisodeWithSeriesRecord {
        episode,
        series_title: row.get(16)?,
        series_year: year_raw
            .map(|v| i64_to_u16(v, "library_series.year"))
            .transpose()?,
        tvdb_id: i64_to_u32(tvdb_raw, "library_series.tvdb_id")?,
        tmdb_id: tmdb_raw
            .map(|v| i64_to_u32(v, "library_series.tmdb_id"))
            .transpose()?,
    })
}

pub(super) fn fetch_series_by_id(
    conn: &Connection,
    id: i64,
) -> Result<Option<SeriesRecord>, DbError> {
    Ok(query_series_where(conn, "s.id = ?1", "", &[&id])?.pop())
}

fn query_series_where(
    conn: &Connection,
    predicate: &str,
    order: &str,
    params_slice: &[&dyn rusqlite::ToSql],
) -> Result<Vec<SeriesRecord>, DbError> {
    let sql = format!("{SERIES_SELECT} WHERE {predicate} GROUP BY s.id {order}");
    let mut stmt = conn.prepare(&sql)?;
    let mut rows = stmt.query(params_slice)?;
    let mut out = Vec::new();
    while let Some(row) = rows.next()? {
        out.push(read_series(row)?);
    }
    Ok(out)
}

fn upsert_seasons_episodes_tx(
    conn: &Connection,
    series_id: i64,
    seasons: &[NewSeason],
    episodes: &[NewEpisode],
    preserve_monitored: bool,
) -> Result<usize, DbError> {
    let ts = now().millis();
    for sn in seasons {
        if preserve_monitored {
            conn.execute(
                "INSERT INTO library_seasons (series_id, season_number, monitored, poster, overview)
                 VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT (series_id, season_number) DO UPDATE SET
                     poster = COALESCE(excluded.poster, library_seasons.poster),
                     overview = COALESCE(excluded.overview, library_seasons.overview)",
                params![
                    series_id,
                    i64::from(sn.season_number),
                    i64::from(sn.monitored),
                    sn.poster,
                    sn.overview
                ],
            )?;
        } else {
            conn.execute(
                "INSERT INTO library_seasons (series_id, season_number, monitored, poster, overview)
                 VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT (series_id, season_number) DO UPDATE SET
                     monitored = excluded.monitored,
                     poster = COALESCE(excluded.poster, library_seasons.poster),
                     overview = COALESCE(excluded.overview, library_seasons.overview)",
                params![
                    series_id,
                    i64::from(sn.season_number),
                    i64::from(sn.monitored),
                    sn.poster,
                    sn.overview
                ],
            )?;
        }
    }
    let mut touched = 0usize;
    for ep in episodes {
        touched += conn.execute(
            "INSERT INTO library_episodes (
                 series_id, season_number, episode_number, absolute_number, title,
                 overview, air_date_ms, air_date_utc, monitored, has_file, cutoff_met,
                 file_id, updated_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 0, 0, NULL, ?10)
             ON CONFLICT (series_id, season_number, episode_number) DO UPDATE SET
                 absolute_number = COALESCE(excluded.absolute_number, library_episodes.absolute_number),
                 title = CASE WHEN excluded.title != '' THEN excluded.title ELSE library_episodes.title END,
                 overview = COALESCE(excluded.overview, library_episodes.overview),
                 air_date_ms = COALESCE(excluded.air_date_ms, library_episodes.air_date_ms),
                 air_date_utc = COALESCE(excluded.air_date_utc, library_episodes.air_date_utc),
                 updated_at = excluded.updated_at",
            params![
                series_id,
                i64::from(ep.season_number),
                i64::from(ep.episode_number),
                ep.absolute_number.map(i64::from),
                ep.title,
                ep.overview,
                ts_ms(ep.air_date),
                ep.air_date_utc,
                i64::from(ep.monitored),
                ts
            ],
        )?;
    }
    Ok(touched)
}

fn insert_series_tx(
    conn: &Connection,
    input: &NewSeries,
    seasons: &[NewSeason],
    episodes: &[NewEpisode],
) -> Result<SeriesRecord, DbError> {
    let title = input.title.trim();
    if title.is_empty() {
        return Err(CoreError::invalid("series title cannot be empty").into());
    }
    let folded = fold_title(title);
    let aliases_json = encode_string_list(&input.aliases)?;
    let genres_json = encode_string_list(&input.genres)?;
    let tags_json = encode_string_list(&input.tags)?;
    let ts = now().millis();
    conn.execute(
        "INSERT INTO library_series (
             tvdb_id, tmdb_id, imdb_id, title, title_folded, original_title,
             aliases_json, year, series_type, status, network, runtime_minutes,
             overview, poster, backdrop, genres_json, rating, root_folder_id,
             folder_path, season_folder, quality_profile_id, delay_profile_id,
             tags_json, monitored, next_air_date_ms, refreshed_at, created_at, updated_at
         ) VALUES (
             ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12,
             ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22,
             ?23, ?24, ?25, ?26, ?26, ?26
         )",
        params![
            i64::from(input.tvdb_id),
            input.tmdb_id.map(i64::from),
            input.imdb_id,
            title,
            folded,
            input.original_title,
            aliases_json,
            input.year.map(i64::from),
            input.series_type.as_str(),
            input.status.as_str(),
            input.network,
            input.runtime_minutes.map(i64::from),
            input.overview,
            input.poster,
            input.backdrop,
            genres_json,
            input.rating.map(f64::from),
            input.root_folder_id,
            input.folder_path,
            i64::from(input.season_folder),
            input.quality_profile_id,
            input.delay_profile_id,
            tags_json,
            i64::from(input.monitored),
            ts_ms(input.next_air_date),
            ts
        ],
    )?;
    let series_id = conn.last_insert_rowid();
    upsert_seasons_episodes_tx(conn, series_id, seasons, episodes, false)?;
    fetch_series_by_id(conn, series_id)?
        .ok_or_else(|| CoreError::permanent("inserted series missing").into())
}

fn apply_series_patch(conn: &Connection, id: i64, patch: &SeriesPatch) -> Result<bool, DbError> {
    let Some(current) = fetch_series_by_id(conn, id)? else {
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
    let season_folder = patch.season_folder.unwrap_or(current.season_folder);
    let tags_json = match &patch.tags {
        Some(tags) => encode_string_list(tags)?,
        None => encode_string_list(&current.tags)?,
    };
    let status = patch.status.unwrap_or(current.status);
    let next_air_ms = ts_ms(patch.next_air_date.unwrap_or(current.next_air_date));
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
        "UPDATE library_series
         SET monitored = ?2, quality_profile_id = ?3, delay_profile_id = ?4,
             root_folder_id = ?5, folder_path = ?6, season_folder = ?7,
             tags_json = ?8, status = ?9, next_air_date_ms = ?10,
             overview = ?11, poster = ?12, rating = ?13, refreshed_at = ?14,
             updated_at = ?15
         WHERE id = ?1",
        params![
            id,
            i64::from(monitored),
            qp_id,
            dp_id,
            rf_id,
            folder,
            i64::from(season_folder),
            tags_json,
            status.as_str(),
            next_air_ms,
            overview,
            poster,
            rating,
            refreshed_ms,
            ts
        ],
    )?;
    sync_series_wanted_pause(conn, id, patch.monitored, None, ts)?;
    Ok(true)
}

fn sync_series_wanted_pause(
    conn: &Connection,
    series_id: i64,
    monitored_opt: Option<bool>,
    season_opt: Option<u32>,
    ts: i64,
) -> Result<(), DbError> {
    let Some(monitored) = monitored_opt else {
        return Ok(());
    };
    match (monitored, season_opt) {
        (false, None) => {
            conn.execute(
                "UPDATE wanted_jobs SET state = 'paused', updated_at = ?2
                 WHERE series_id = ?1 AND state IN ('waiting_air_date', 'wanted', 'held')",
                params![series_id, ts],
            )?;
        }
        (true, None) => {
            conn.execute(
                "UPDATE wanted_jobs SET state = 'wanted', updated_at = ?2
                 WHERE series_id = ?1 AND state = 'paused'",
                params![series_id, ts],
            )?;
        }
        (false, Some(sn)) => {
            conn.execute(
                "UPDATE wanted_jobs SET state = 'paused', updated_at = ?3
                 WHERE series_id = ?1 AND season_number = ?2
                   AND state IN ('waiting_air_date', 'wanted', 'held')",
                params![series_id, i64::from(sn), ts],
            )?;
        }
        (true, Some(sn)) => {
            conn.execute(
                "UPDATE wanted_jobs SET state = 'wanted', updated_at = ?3
                 WHERE series_id = ?1 AND season_number = ?2 AND state = 'paused'",
                params![series_id, i64::from(sn), ts],
            )?;
        }
    }
    Ok(())
}

fn set_monitored_tx(conn: &Connection, scope: &MonitorScope) -> Result<usize, DbError> {
    let ts = now().millis();
    match scope {
        MonitorScope::Series {
            library_id,
            monitored,
        } => {
            let changed = conn.execute(
                "UPDATE library_series SET monitored = ?2, updated_at = ?3 WHERE id = ?1",
                params![library_id, i64::from(*monitored), ts],
            )?;
            if changed == 0 {
                return Err(CoreError::not_found(format!("series {library_id}")).into());
            }
            sync_series_wanted_pause(conn, *library_id, Some(*monitored), None, ts)?;
            Ok(changed)
        }
        MonitorScope::Season {
            library_id,
            season,
            monitored,
        } => {
            let s_num = i64::from(*season);
            let mon = i64::from(*monitored);
            let sn_changed = conn.execute(
                "UPDATE library_seasons SET monitored = ?3
                 WHERE series_id = ?1 AND season_number = ?2",
                params![library_id, s_num, mon],
            )?;
            let ep_changed = conn.execute(
                "UPDATE library_episodes SET monitored = ?3, updated_at = ?4
                 WHERE series_id = ?1 AND season_number = ?2",
                params![library_id, s_num, mon, ts],
            )?;
            sync_series_wanted_pause(conn, *library_id, Some(*monitored), Some(*season), ts)?;
            Ok(ep_changed.max(sn_changed))
        }
        MonitorScope::Episodes {
            library_id,
            episodes,
            monitored,
        } => {
            let mon = i64::from(*monitored);
            let mut total = 0usize;
            for (season, episode) in episodes {
                total += conn.execute(
                    "UPDATE library_episodes SET monitored = ?4, updated_at = ?5
                     WHERE series_id = ?1 AND season_number = ?2 AND episode_number = ?3",
                    params![library_id, i64::from(*season), i64::from(*episode), mon, ts],
                )?;
                let target_state = if *monitored { "wanted" } else { "paused" };
                conn.execute(
                    "UPDATE wanted_jobs SET state = ?4, updated_at = ?5
                     WHERE series_id = ?1 AND season_number = ?2 AND episode_number = ?3
                       AND state IN ('waiting_air_date', 'wanted', 'held', 'paused')",
                    params![
                        library_id,
                        i64::from(*season),
                        i64::from(*episode),
                        target_state,
                        ts
                    ],
                )?;
            }
            Ok(total)
        }
    }
}

fn query_wanted_episodes(
    conn: &Connection,
    extra_predicate: &str,
) -> Result<Vec<EpisodeWithSeriesRecord>, DbError> {
    let sql = format!(
        "{EPISODE_SELECT}
         JOIN library_series s ON s.id = ep.series_id
         LEFT JOIN library_seasons sn
             ON sn.series_id = ep.series_id AND sn.season_number = ep.season_number
         WHERE s.monitored = 1
           AND COALESCE(sn.monitored, 1) = 1
           AND ep.monitored = 1
           AND {extra_predicate}
         ORDER BY ep.air_date_ms DESC, ep.series_id ASC,
                  ep.season_number ASC, ep.episode_number ASC"
    );
    // Select series metadata columns 16..19 right after EPISODE_SELECT's 16 columns.
    let enriched_sql = sql.replacen(
        "FROM library_episodes ep",
        ", s.title, s.year, s.tvdb_id, s.tmdb_id FROM library_episodes ep",
        1,
    );
    let mut stmt = conn.prepare(&enriched_sql)?;
    let mut rows = stmt.query([])?;
    let mut out = Vec::new();
    while let Some(row) = rows.next()? {
        out.push(read_episode_with_series(row)?);
    }
    Ok(out)
}

impl SqliteEmbeddedLibraryRepo {
    pub async fn insert_series_with_episodes(
        &self,
        series: &NewSeries,
        seasons: &[NewSeason],
        episodes: &[NewEpisode],
    ) -> Result<SeriesRecord, CoreError> {
        let series = series.clone();
        let seasons = seasons.to_vec();
        let episodes = episodes.to_vec();
        self.store
            .tx(move |tx| insert_series_tx(tx, &series, &seasons, &episodes))
            .await
    }

    pub async fn upsert_seasons_and_episodes(
        &self,
        series_id: i64,
        seasons: &[NewSeason],
        episodes: &[NewEpisode],
    ) -> Result<usize, CoreError> {
        let seasons = seasons.to_vec();
        let episodes = episodes.to_vec();
        self.store
            .tx(move |tx| {
                let exists: Option<i64> = tx
                    .query_row(
                        "SELECT 1 FROM library_series WHERE id = ?1",
                        [series_id],
                        |r| r.get(0),
                    )
                    .optional()?;
                if exists.is_none() {
                    return Err(CoreError::not_found(format!("series {series_id}")).into());
                }
                upsert_seasons_episodes_tx(tx, series_id, &seasons, &episodes, true)
            })
            .await
    }

    pub async fn series_by_id(&self, id: i64) -> Result<Option<SeriesRecord>, CoreError> {
        self.store
            .run(move |conn| fetch_series_by_id(conn, id))
            .await
    }

    pub async fn series_by_tvdb_id(&self, tvdb_id: u32) -> Result<Option<SeriesRecord>, CoreError> {
        self.store
            .run(move |conn| {
                let mut list =
                    query_series_where(conn, "s.tvdb_id = ?1", "", &[&i64::from(tvdb_id)])?;
                Ok(list.pop())
            })
            .await
    }

    pub async fn series_by_tvdb_or_tmdb(
        &self,
        tvdb_id: Option<u32>,
        tmdb_id: Option<u32>,
    ) -> Result<Option<SeriesRecord>, CoreError> {
        if tvdb_id.is_none() && tmdb_id.is_none() {
            return Ok(None);
        }
        self.store
            .run(move |conn| {
                if let Some(tvdb) = tvdb_id {
                    let mut list =
                        query_series_where(conn, "s.tvdb_id = ?1", "", &[&i64::from(tvdb)])?;
                    if let Some(found) = list.pop() {
                        return Ok(Some(found));
                    }
                }
                if let Some(tmdb) = tmdb_id {
                    let mut list = query_series_where(
                        conn,
                        "s.tmdb_id = ?1",
                        "ORDER BY s.id ASC LIMIT 1",
                        &[&i64::from(tmdb)],
                    )?;
                    return Ok(list.pop());
                }
                Ok(None)
            })
            .await
    }

    pub async fn all_series(&self) -> Result<Vec<SeriesRecord>, CoreError> {
        self.store
            .run(|conn| query_series_where(conn, "1", "ORDER BY s.title_folded ASC, s.id ASC", &[]))
            .await
    }

    pub async fn seasons_for_series(&self, series_id: i64) -> Result<Vec<SeasonRecord>, CoreError> {
        self.store
            .run(move |conn| {
                let mut stmt = conn.prepare(
                    "SELECT series_id, season_number, monitored, poster, overview
                     FROM library_seasons WHERE series_id = ?1 ORDER BY season_number ASC",
                )?;
                let mut rows = stmt.query([series_id])?;
                let mut out = Vec::new();
                while let Some(row) = rows.next()? {
                    out.push(read_season(row)?);
                }
                Ok(out)
            })
            .await
    }

    pub async fn episodes_for_series(
        &self,
        series_id: i64,
    ) -> Result<Vec<EpisodeRecord>, CoreError> {
        self.store
            .run(move |conn| {
                let sql = format!(
                    "{EPISODE_SELECT} WHERE ep.series_id = ?1
                     ORDER BY ep.season_number ASC, ep.episode_number ASC"
                );
                let mut stmt = conn.prepare(&sql)?;
                let mut rows = stmt.query([series_id])?;
                let mut out = Vec::new();
                while let Some(row) = rows.next()? {
                    out.push(read_episode(row)?);
                }
                Ok(out)
            })
            .await
    }

    pub async fn present_episode_numbers(
        &self,
        series_id: i64,
        season_number: u32,
    ) -> Result<Vec<u32>, CoreError> {
        self.store
            .run(move |conn| {
                let mut stmt = conn.prepare(
                    "SELECT episode_number FROM library_episodes
                     WHERE series_id = ?1 AND season_number = ?2 AND has_file = 1
                     ORDER BY episode_number ASC",
                )?;
                let mut rows = stmt.query(params![series_id, i64::from(season_number)])?;
                let mut out = Vec::new();
                while let Some(row) = rows.next()? {
                    out.push(i64_to_u32(row.get(0)?, "library_episodes.episode_number")?);
                }
                Ok(out)
            })
            .await
    }

    pub async fn set_monitored(&self, scope: &MonitorScope) -> Result<usize, CoreError> {
        let scope = scope.clone();
        self.store.tx(move |tx| set_monitored_tx(tx, &scope)).await
    }

    pub async fn series_calendar(
        &self,
        from: Timestamp,
        to: Timestamp,
    ) -> Result<Vec<SeriesRecord>, CoreError> {
        let from_ms = from.millis();
        let to_ms = to.millis();
        self.store
            .run(move |conn| {
                query_series_where(
                    conn,
                    "EXISTS (
                         SELECT 1 FROM library_episodes ep
                         WHERE ep.series_id = s.id AND ep.air_date_ms BETWEEN ?1 AND ?2
                     )",
                    "ORDER BY (
                         SELECT MIN(ep.air_date_ms) FROM library_episodes ep
                         WHERE ep.series_id = s.id AND ep.air_date_ms BETWEEN ?1 AND ?2
                     ) ASC, s.id ASC",
                    &[&from_ms, &to_ms],
                )
            })
            .await
    }

    pub async fn episodes_calendar(
        &self,
        from: Timestamp,
        to: Timestamp,
    ) -> Result<Vec<EpisodeWithSeriesRecord>, CoreError> {
        let from_ms = from.millis();
        let to_ms = to.millis();
        self.store
            .run(move |conn| {
                let base = EPISODE_SELECT.replacen(
                    "FROM library_episodes ep",
                    ", s.title, s.year, s.tvdb_id, s.tmdb_id FROM library_episodes ep",
                    1,
                );
                let sql = format!(
                    "{base}
                     JOIN library_series s ON s.id = ep.series_id
                     WHERE ep.air_date_ms BETWEEN ?1 AND ?2
                     ORDER BY ep.air_date_ms ASC, ep.series_id ASC,
                              ep.season_number ASC, ep.episode_number ASC"
                );
                let mut stmt = conn.prepare(&sql)?;
                let mut rows = stmt.query(params![from_ms, to_ms])?;
                let mut out = Vec::new();
                while let Some(row) = rows.next()? {
                    out.push(read_episode_with_series(row)?);
                }
                Ok(out)
            })
            .await
    }

    pub async fn missing_episodes(&self) -> Result<Vec<EpisodeWithSeriesRecord>, CoreError> {
        self.store
            .run(|conn| query_wanted_episodes(conn, "ep.has_file = 0"))
            .await
    }

    pub async fn cutoff_unmet_episodes(&self) -> Result<Vec<EpisodeWithSeriesRecord>, CoreError> {
        self.store
            .run(|conn| query_wanted_episodes(conn, "ep.has_file = 1 AND ep.cutoff_met = 0"))
            .await
    }

    pub async fn update_series(
        &self,
        id: i64,
        patch: &SeriesPatch,
    ) -> Result<SeriesRecord, CoreError> {
        let patch = patch.clone();
        self.store
            .tx(move |tx| {
                if !apply_series_patch(tx, id, &patch)? {
                    return Err(CoreError::not_found(format!("series {id}")).into());
                }
                fetch_series_by_id(tx, id)?
                    .ok_or_else(|| CoreError::permanent("updated series missing").into())
            })
            .await
    }

    pub async fn bulk_update_series(
        &self,
        ids: &[i64],
        patch: &SeriesPatch,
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
                    if apply_series_patch(tx, id, &patch)? {
                        count += 1;
                    }
                }
                Ok(count)
            })
            .await
    }

    pub async fn delete_series(&self, id: i64) -> Result<DeletedSeriesOutcome, CoreError> {
        self.store
            .tx(move |tx| {
                let Some(series) = fetch_series_by_id(tx, id)? else {
                    return Err(CoreError::not_found(format!("series {id}")).into());
                };
                let mut stmt = tx.prepare(
                    "SELECT absolute_path FROM library_files WHERE series_id = ?1 ORDER BY id ASC",
                )?;
                let file_paths = stmt
                    .query_map([id], |row| row.get::<_, String>(0))?
                    .collect::<Result<Vec<_>, _>>()?;
                drop(stmt);
                tx.execute("DELETE FROM library_series WHERE id = ?1", [id])?;
                Ok(DeletedSeriesOutcome { series, file_paths })
            })
            .await
    }
}
