//! `wanted_jobs` state machine queries (air-date gates, due search claims,
//! delay-profile holds, and failure resets) plus `rss_seen` 7-day deduplication.

use std::collections::HashSet;

use flasharr_core::domain::{CoreError, Timestamp};
use rusqlite::{params, Connection, OptionalExtension, Row};

use super::{
    helpers::{i64_to_u32, opt_ts, validate_json_text},
    models::{UpsertWantedJob, WantedJobRecord, WantedReason, WantedState, WantedTargetKind},
    SqliteEmbeddedLibraryRepo,
};
use crate::{error::DbError, pool::now};

const SEVEN_DAYS_MS: i64 = 7 * 24 * 60 * 60 * 1000;

pub(super) const WANTED_COLUMNS: &str = "
    id, target_key, kind, movie_id, series_id, season_number, episode_number,
    reason, state, eligible_at, last_searched_at, next_search_at, attempts,
    active_acq_id, held_candidate_json, hold_until_ms, last_error, updated_at";

pub(super) fn read_wanted_job(row: &Row<'_>) -> Result<WantedJobRecord, DbError> {
    let kind_str: String = row.get(2)?;
    let season_raw: Option<i64> = row.get(5)?;
    let ep_raw: Option<i64> = row.get(6)?;
    let reason_str: String = row.get(7)?;
    let state_str: String = row.get(8)?;
    Ok(WantedJobRecord {
        id: row.get(0)?,
        target_key: row.get(1)?,
        kind: WantedTargetKind::parse(&kind_str)?,
        movie_id: row.get(3)?,
        series_id: row.get(4)?,
        season_number: season_raw
            .map(|v| i64_to_u32(v, "wanted_jobs.season_number"))
            .transpose()?,
        episode_number: ep_raw
            .map(|v| i64_to_u32(v, "wanted_jobs.episode_number"))
            .transpose()?,
        reason: WantedReason::parse(&reason_str)?,
        state: WantedState::parse(&state_str)?,
        eligible_at: Timestamp(row.get(9)?),
        last_searched_at: opt_ts(row.get(10)?),
        next_search_at: Timestamp(row.get(11)?),
        attempts: i64_to_u32(row.get(12)?, "wanted_jobs.attempts")?,
        active_acq_id: row.get(13)?,
        held_candidate_json: row.get(14)?,
        hold_until: opt_ts(row.get(15)?),
        last_error: row.get(16)?,
        updated_at: Timestamp(row.get(17)?),
    })
}

fn fetch_wanted_by_id(conn: &Connection, id: i64) -> Result<Option<WantedJobRecord>, DbError> {
    let sql = format!("SELECT {WANTED_COLUMNS} FROM wanted_jobs WHERE id = ?1");
    let mut stmt = conn.prepare(&sql)?;
    let mut rows = stmt.query([id])?;
    match rows.next()? {
        Some(row) => Ok(Some(read_wanted_job(row)?)),
        None => Ok(None),
    }
}

pub(super) fn fetch_wanted_by_key(
    conn: &Connection,
    key: &str,
) -> Result<Option<WantedJobRecord>, DbError> {
    let sql = format!("SELECT {WANTED_COLUMNS} FROM wanted_jobs WHERE target_key = ?1");
    let mut stmt = conn.prepare(&sql)?;
    let mut rows = stmt.query([key])?;
    match rows.next()? {
        Some(row) => Ok(Some(read_wanted_job(row)?)),
        None => Ok(None),
    }
}

impl SqliteEmbeddedLibraryRepo {
    // --- wanted_jobs -----------------------------------------------------

    pub async fn upsert_wanted_job(
        &self,
        input: &UpsertWantedJob,
    ) -> Result<WantedJobRecord, CoreError> {
        let input = input.clone();
        self.store
            .tx(move |tx| {
                let ts = now().millis();
                tx.execute(
                    "INSERT INTO wanted_jobs (
                         target_key, kind, movie_id, series_id, season_number,
                         episode_number, reason, state, eligible_at, last_searched_at,
                         next_search_at, attempts, active_acq_id, held_candidate_json,
                         hold_until_ms, last_error, updated_at
                     ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, NULL, ?10, 0, NULL, NULL, NULL, NULL, ?11)
                     ON CONFLICT (target_key) DO UPDATE SET
                         reason = excluded.reason,
                         state = excluded.state,
                         eligible_at = excluded.eligible_at,
                         next_search_at = excluded.next_search_at,
                         updated_at = excluded.updated_at",
                    params![
                        input.target_key,
                        input.kind.as_str(),
                        input.movie_id,
                        input.series_id,
                        input.season_number.map(i64::from),
                        input.episode_number.map(i64::from),
                        input.reason.as_str(),
                        input.state.as_str(),
                        input.eligible_at.millis(),
                        input.next_search_at.millis(),
                        ts
                    ],
                )?;
                fetch_wanted_by_key(tx, &input.target_key)?
                    .ok_or_else(|| CoreError::permanent("upserted wanted job missing").into())
            })
            .await
    }

    pub async fn wanted_job_by_id(&self, id: i64) -> Result<Option<WantedJobRecord>, CoreError> {
        self.store
            .run(move |conn| fetch_wanted_by_id(conn, id))
            .await
    }

    pub async fn wanted_job_by_key(
        &self,
        target_key: &str,
    ) -> Result<Option<WantedJobRecord>, CoreError> {
        let key = target_key.to_owned();
        self.store
            .run(move |conn| fetch_wanted_by_key(conn, &key))
            .await
    }

    pub async fn list_wanted_jobs(
        &self,
        state: Option<WantedState>,
    ) -> Result<Vec<WantedJobRecord>, CoreError> {
        self.store
            .run(move |conn| {
                let mut out = Vec::new();
                if let Some(st) = state {
                    let sql = format!(
                        "SELECT {WANTED_COLUMNS} FROM wanted_jobs
                         WHERE state = ?1 ORDER BY next_search_at ASC, id ASC"
                    );
                    let mut stmt = conn.prepare(&sql)?;
                    let mut rows = stmt.query([st.as_str()])?;
                    while let Some(row) = rows.next()? {
                        out.push(read_wanted_job(row)?);
                    }
                } else {
                    let sql = format!(
                        "SELECT {WANTED_COLUMNS} FROM wanted_jobs
                         ORDER BY next_search_at ASC, id ASC"
                    );
                    let mut stmt = conn.prepare(&sql)?;
                    let mut rows = stmt.query([])?;
                    while let Some(row) = rows.next()? {
                        out.push(read_wanted_job(row)?);
                    }
                }
                Ok(out)
            })
            .await
    }

    pub async fn delete_wanted_job(&self, id: i64) -> Result<(), CoreError> {
        self.store
            .run(move |conn| {
                conn.execute("DELETE FROM wanted_jobs WHERE id = ?1", [id])?;
                Ok(())
            })
            .await
    }

    /// Transitions `waiting_air_date` jobs whose `eligible_at <= now_ts` into `wanted`.
    pub async fn promote_due_gates(&self, now_ts: Timestamp) -> Result<usize, CoreError> {
        let now_ms = now_ts.millis();
        self.store
            .tx(move |tx| {
                let promoted = tx.execute(
                    "UPDATE wanted_jobs
                     SET state = 'wanted',
                         next_search_at = MIN(next_search_at, ?1),
                         updated_at = ?1
                     WHERE state = 'waiting_air_date' AND eligible_at <= ?1",
                    [now_ms],
                )?;
                Ok(promoted)
            })
            .await
    }

    /// Atomically claims up to `limit` due `wanted` jobs (`next_search_at <= now_ts`),
    /// transitioning them to `searching` and incrementing `attempts`.
    pub async fn claim_due_searches(
        &self,
        now_ts: Timestamp,
        limit: u32,
    ) -> Result<Vec<WantedJobRecord>, CoreError> {
        if limit == 0 {
            return Ok(Vec::new());
        }
        let now_ms = now_ts.millis();
        let lim = i64::from(limit);
        self.store
            .tx(move |tx| {
                let mut stmt = tx.prepare(
                    "SELECT id FROM wanted_jobs
                     WHERE state = 'wanted' AND next_search_at <= ?1
                     ORDER BY next_search_at ASC, id ASC LIMIT ?2",
                )?;
                let ids = stmt
                    .query_map(params![now_ms, lim], |r| r.get::<_, i64>(0))?
                    .collect::<Result<Vec<_>, _>>()?;
                drop(stmt);
                let mut claimed = Vec::with_capacity(ids.len());
                for id in ids {
                    tx.execute(
                        "UPDATE wanted_jobs
                         SET state = 'searching',
                             attempts = attempts + 1,
                             last_searched_at = ?2,
                             updated_at = ?2
                         WHERE id = ?1",
                        params![id, now_ms],
                    )?;
                    if let Some(job) = fetch_wanted_by_id(tx, id)? {
                        claimed.push(job);
                    }
                }
                Ok(claimed)
            })
            .await
    }

    /// Holds a delay-profile candidate on a `wanted_jobs` row until `hold_until`.
    pub async fn hold_wanted_job(
        &self,
        id: i64,
        candidate_json: &str,
        hold_until: Timestamp,
    ) -> Result<WantedJobRecord, CoreError> {
        let json = candidate_json.to_owned();
        let until_ms = hold_until.millis();
        self.store
            .tx(move |tx| {
                validate_json_text(&json, "wanted_jobs.held_candidate_json")?;
                let ts = now().millis();
                let changed = tx.execute(
                    "UPDATE wanted_jobs
                     SET state = 'held',
                         held_candidate_json = ?2,
                         hold_until_ms = ?3,
                         next_search_at = ?3,
                         updated_at = ?4
                     WHERE id = ?1",
                    params![id, json, until_ms, ts],
                )?;
                if changed == 0 {
                    return Err(CoreError::not_found(format!("wanted job {id}")).into());
                }
                fetch_wanted_by_id(tx, id)?
                    .ok_or_else(|| CoreError::permanent("held wanted job missing").into())
            })
            .await
    }

    /// Returns all `held` jobs whose `hold_until_ms <= now_ts`, ready for grab promotion.
    pub async fn due_held_jobs(
        &self,
        now_ts: Timestamp,
    ) -> Result<Vec<WantedJobRecord>, CoreError> {
        let now_ms = now_ts.millis();
        self.store
            .run(move |conn| {
                let sql = format!(
                    "SELECT {WANTED_COLUMNS} FROM wanted_jobs
                     WHERE state = 'held' AND hold_until_ms IS NOT NULL AND hold_until_ms <= ?1
                     ORDER BY hold_until_ms ASC, id ASC"
                );
                let mut stmt = conn.prepare(&sql)?;
                let mut rows = stmt.query([now_ms])?;
                let mut out = Vec::new();
                while let Some(row) = rows.next()? {
                    out.push(read_wanted_job(row)?);
                }
                Ok(out)
            })
            .await
    }

    /// Marks a wanted job as `grabbed` with `acquisition_id`.
    pub async fn mark_wanted_grabbed(
        &self,
        id: i64,
        acquisition_id: &str,
    ) -> Result<WantedJobRecord, CoreError> {
        let acq = acquisition_id.to_owned();
        self.store
            .tx(move |tx| {
                let ts = now().millis();
                let changed = tx.execute(
                    "UPDATE wanted_jobs
                     SET state = 'grabbed',
                         active_acq_id = ?2,
                         held_candidate_json = NULL,
                         hold_until_ms = NULL,
                         last_error = NULL,
                         updated_at = ?3
                     WHERE id = ?1",
                    params![id, acq, ts],
                )?;
                if changed == 0 {
                    return Err(CoreError::not_found(format!("wanted job {id}")).into());
                }
                fetch_wanted_by_id(tx, id)?
                    .ok_or_else(|| CoreError::permanent("grabbed wanted job missing").into())
            })
            .await
    }

    /// Reschedules a `searching` job back to `wanted` when no candidate was found.
    pub async fn reschedule_wanted(
        &self,
        id: i64,
        next_search_at: Timestamp,
    ) -> Result<WantedJobRecord, CoreError> {
        let next_ms = next_search_at.millis();
        self.store
            .tx(move |tx| {
                let ts = now().millis();
                let changed = tx.execute(
                    "UPDATE wanted_jobs
                     SET state = 'wanted', next_search_at = ?2, updated_at = ?3
                     WHERE id = ?1",
                    params![id, next_ms, ts],
                )?;
                if changed == 0 {
                    return Err(CoreError::not_found(format!("wanted job {id}")).into());
                }
                fetch_wanted_by_id(tx, id)?
                    .ok_or_else(|| CoreError::permanent("rescheduled wanted job missing").into())
            })
            .await
    }

    /// Resets a failed `wanted_jobs` row back to `wanted` (`reason = 'retry_after_fail'`).
    pub async fn reset_wanted_on_fail(
        &self,
        id: i64,
        error_message: &str,
        next_search_at: Timestamp,
    ) -> Result<WantedJobRecord, CoreError> {
        let err = error_message.to_owned();
        let next_ms = next_search_at.millis();
        self.store
            .tx(move |tx| {
                let ts = now().millis();
                let changed = tx.execute(
                    "UPDATE wanted_jobs
                     SET state = 'wanted',
                         reason = 'retry_after_fail',
                         active_acq_id = NULL,
                         held_candidate_json = NULL,
                         hold_until_ms = NULL,
                         last_error = ?2,
                         next_search_at = ?3,
                         updated_at = ?4
                     WHERE id = ?1",
                    params![id, err, next_ms, ts],
                )?;
                if changed == 0 {
                    return Err(CoreError::not_found(format!("wanted job {id}")).into());
                }
                fetch_wanted_by_id(tx, id)?
                    .ok_or_else(|| CoreError::permanent("reset wanted job missing").into())
            })
            .await
    }

    /// Resets any `wanted_jobs` rows tied to a failed `acquisition_id`.
    pub async fn reset_wanted_by_acquisition_on_fail(
        &self,
        acquisition_id: &str,
        error_message: &str,
        next_search_at: Timestamp,
    ) -> Result<Vec<WantedJobRecord>, CoreError> {
        let acq = acquisition_id.to_owned();
        let err = error_message.to_owned();
        let next_ms = next_search_at.millis();
        self.store
            .tx(move |tx| {
                let mut stmt = tx.prepare(
                    "SELECT id FROM wanted_jobs WHERE active_acq_id = ?1 ORDER BY id ASC",
                )?;
                let ids = stmt
                    .query_map([&acq], |r| r.get::<_, i64>(0))?
                    .collect::<Result<Vec<_>, _>>()?;
                drop(stmt);
                let ts = now().millis();
                let mut out = Vec::with_capacity(ids.len());
                for id in ids {
                    tx.execute(
                        "UPDATE wanted_jobs
                         SET state = 'wanted',
                             reason = 'retry_after_fail',
                             active_acq_id = NULL,
                             held_candidate_json = NULL,
                             hold_until_ms = NULL,
                             last_error = ?2,
                             next_search_at = ?3,
                             updated_at = ?4
                         WHERE id = ?1",
                        params![id, err, next_ms, ts],
                    )?;
                    if let Some(job) = fetch_wanted_by_id(tx, id)? {
                        out.push(job);
                    }
                }
                Ok(out)
            })
            .await
    }

    // --- rss_seen --------------------------------------------------------

    pub async fn is_rss_seen(&self, source_id: &str, guid: &str) -> Result<bool, CoreError> {
        let src = source_id.to_owned();
        let g = guid.to_owned();
        self.store
            .run(move |conn| {
                let found: Option<i64> = conn
                    .query_row(
                        "SELECT 1 FROM rss_seen WHERE source_id = ?1 AND guid = ?2",
                        params![src, g],
                        |r| r.get(0),
                    )
                    .optional()?;
                Ok(found.is_some())
            })
            .await
    }

    pub async fn filter_unseen_rss_guids(
        &self,
        source_id: &str,
        guids: &[String],
    ) -> Result<Vec<String>, CoreError> {
        if guids.is_empty() {
            return Ok(Vec::new());
        }
        let src = source_id.to_owned();
        let guids = guids.to_vec();
        self.store
            .run(move |conn| {
                let mut stmt = conn.prepare("SELECT guid FROM rss_seen WHERE source_id = ?1")?;
                let seen: HashSet<String> = stmt
                    .query_map([&src], |r| r.get::<_, String>(0))?
                    .collect::<Result<HashSet<_>, _>>()?;
                Ok(guids.into_iter().filter(|g| !seen.contains(g)).collect())
            })
            .await
    }

    /// Marks `(source_id, guid)` seen. Returns `true` when newly recorded.
    pub async fn mark_rss_seen(
        &self,
        source_id: &str,
        guid: &str,
        seen_at: Timestamp,
    ) -> Result<bool, CoreError> {
        let src = source_id.to_owned();
        let g = guid.to_owned();
        let ms = seen_at.millis();
        self.store
            .run(move |conn| {
                let inserted = conn.execute(
                    "INSERT OR IGNORE INTO rss_seen (source_id, guid, seen_at)
                     VALUES (?1, ?2, ?3)",
                    params![src, g, ms],
                )?;
                Ok(inserted == 1)
            })
            .await
    }

    pub async fn mark_rss_seen_batch(
        &self,
        source_id: &str,
        guids: &[String],
        seen_at: Timestamp,
    ) -> Result<usize, CoreError> {
        if guids.is_empty() {
            return Ok(0);
        }
        let src = source_id.to_owned();
        let guids = guids.to_vec();
        let ms = seen_at.millis();
        self.store
            .tx(move |tx| {
                let mut inserted = 0usize;
                for g in guids {
                    inserted += tx.execute(
                        "INSERT OR IGNORE INTO rss_seen (source_id, guid, seen_at)
                         VALUES (?1, ?2, ?3)",
                        params![src, g, ms],
                    )?;
                }
                Ok(inserted)
            })
            .await
    }

    pub async fn prune_rss_seen_older_than(&self, cutoff: Timestamp) -> Result<usize, CoreError> {
        let cutoff_ms = cutoff.millis();
        self.store
            .run(move |conn| {
                let deleted =
                    conn.execute("DELETE FROM rss_seen WHERE seen_at < ?1", [cutoff_ms])?;
                Ok(deleted)
            })
            .await
    }

    /// Prunes `rss_seen` entries strictly older than 7 days before `now_ts`.
    pub async fn prune_rss_seen_7d(&self, now_ts: Timestamp) -> Result<usize, CoreError> {
        let cutoff = Timestamp(now_ts.millis().saturating_sub(SEVEN_DAYS_MS));
        self.prune_rss_seen_older_than(cutoff).await
    }
}
