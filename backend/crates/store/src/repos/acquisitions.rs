//! Acquisitions over the `acquisitions` table (task M2-4).

use async_trait::async_trait;
use flasharr_core::{
    domain::{
        acquisition::{Acquisition, AcquisitionState},
        event::Progress,
        ids::AcquisitionId,
        CoreError,
    },
    ports::{AcquisitionFilter, AcquisitionRepo, PageRequest, SaveOutcome},
};
use rusqlite::{params, params_from_iter, types::Value, Connection, OptionalExtension};

use super::{
    acquisition_files::{attach_files, write_files},
    acquisition_rows::{encode, encode_progress, origin_text, state_text, RawRow, COLUMNS},
};
use crate::{error::DbError, Store};

/// States that end an acquisition; `find_active_by_locator` skips them.
const FINISHED: [AcquisitionState; 3] = [
    AcquisitionState::Completed,
    AcquisitionState::Failed,
    AcquisitionState::Cancelled,
];

/// [`AcquisitionRepo`] over SQLite.
///
/// `save_if_state` writes the whole acquisition, its files included, so a caller
/// must save the version it loaded and changed, never one built from scratch.
#[derive(Clone, Debug)]
pub struct SqliteAcquisitionRepo {
    store: Store,
}

impl SqliteAcquisitionRepo {
    pub fn new(store: Store) -> Self {
        Self { store }
    }
}

/// A position in the newest-first order. Same cursor text as the in-memory fake.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Position {
    created_at: i64,
    seq: i64,
}

impl Position {
    const PREFIX: &'static str = "v1.";

    fn to_cursor(self) -> String {
        format!("{}{}.{}", Self::PREFIX, self.created_at, self.seq)
    }

    fn from_cursor(cursor: &str) -> Result<Self, CoreError> {
        let unknown = || CoreError::invalid("unknown cursor");
        let rest = cursor.strip_prefix(Self::PREFIX).ok_or_else(unknown)?;
        let (created, seq) = rest.split_once('.').ok_or_else(unknown)?;
        Ok(Self {
            created_at: created.parse().map_err(|_| unknown())?,
            seq: seq.parse().map_err(|_| unknown())?,
        })
    }
}

fn text_of(state: AcquisitionState) -> Result<String, DbError> {
    state_text(state).ok_or_else(|| CoreError::permanent("could not encode a state").into())
}

fn finished_texts() -> Result<[String; 3], DbError> {
    Ok([
        text_of(FINISHED[0])?,
        text_of(FINISHED[1])?,
        text_of(FINISHED[2])?,
    ])
}

fn insert_row(conn: &Connection, acquisition: &Acquisition) -> Result<(), DbError> {
    let row = encode(acquisition)?;
    let exists: Option<i64> = conn
        .query_row("SELECT 1 FROM acquisitions WHERE id = ?1", [&row.id], |r| {
            r.get(0)
        })
        .optional()?;
    if exists.is_some() {
        return Err(CoreError::invalid(format!("acquisition {} exists", row.id)).into());
    }
    conn.execute(
        "INSERT INTO acquisitions (id, origin, title, title_folded, media_json, target_json,
             locator_json, dedupe_key, state, plan_json, error_json, done_bytes, total_bytes,
             bytes_per_sec, created_at, updated_at, batch_id, batch_name)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18)",
        params![
            row.id,
            row.origin,
            row.title,
            row.title_folded,
            row.media,
            row.target,
            row.locator,
            row.dedupe_key,
            row.state,
            row.plan,
            row.error,
            row.progress[0],
            row.progress[1],
            row.progress[2],
            row.created_at,
            row.updated_at,
            row.batch_id,
            row.batch_name
        ],
    )?;
    write_files(conn, &row.id, &acquisition.files)?;
    Ok(())
}

fn update_if_state(
    conn: &Connection,
    acquisition: &Acquisition,
    expected: AcquisitionState,
) -> Result<SaveOutcome, DbError> {
    let row = encode(acquisition)?;
    let changed = conn.execute(
        "UPDATE acquisitions SET origin = ?2, title = ?3, title_folded = ?4, media_json = ?5,
             target_json = ?6, locator_json = ?7, dedupe_key = ?8, state = ?9, plan_json = ?10,
             error_json = ?11, done_bytes = ?12, total_bytes = ?13, bytes_per_sec = ?14,
             created_at = ?15, updated_at = ?16, batch_id = ?17, batch_name = ?18
         WHERE id = ?1 AND state = ?19",
        params![
            row.id,
            row.origin,
            row.title,
            row.title_folded,
            row.media,
            row.target,
            row.locator,
            row.dedupe_key,
            row.state,
            row.plan,
            row.error,
            row.progress[0],
            row.progress[1],
            row.progress[2],
            row.created_at,
            row.updated_at,
            row.batch_id,
            row.batch_name,
            text_of(expected)?
        ],
    )?;
    if changed == 1 {
        write_files(conn, &row.id, &acquisition.files)?;
        return Ok(SaveOutcome::Saved);
    }
    current_state(conn, &row.id)
}

/// After a lost compare-and-set: the state that won, or `NotFound`.
fn current_state(conn: &Connection, id: &str) -> Result<SaveOutcome, DbError> {
    let sql = format!("SELECT {COLUMNS} FROM acquisitions WHERE id = ?1");
    let raw = conn.query_row(&sql, [id], RawRow::read).optional()?;
    let Some(raw) = raw else {
        return Err(CoreError::not_found(format!("acquisition {id}")).into());
    };
    let actual = raw.decode()?.state;
    Ok(SaveOutcome::StateChanged { actual })
}

fn decode_all(raws: Vec<RawRow>) -> Result<Vec<(Acquisition, i64)>, DbError> {
    raws.into_iter()
        .map(|raw| {
            let seq = raw.seq;
            raw.decode().map(|acquisition| (acquisition, seq))
        })
        .collect::<Result<Vec<_>, CoreError>>()
        .map_err(DbError::from)
}

/// The WHERE clause and its values for a filter and a cursor position.
fn where_clause(
    filter: &AcquisitionFilter,
    after: Option<Position>,
) -> Result<(String, Vec<Value>), DbError> {
    let mut clauses = Vec::new();
    let mut values = Vec::new();
    if !filter.states.is_empty() {
        let marks = vec!["?"; filter.states.len()].join(", ");
        clauses.push(format!("state IN ({marks})"));
        for state in &filter.states {
            values.push(Value::Text(text_of(*state)?));
        }
    }
    if let Some(origin) = filter.origin {
        let text = origin_text(origin)
            .ok_or_else(|| DbError::from(CoreError::permanent("could not encode an origin")))?;
        clauses.push("origin = ?".to_owned());
        values.push(Value::Text(text));
    }
    if let Some(text) = &filter.text {
        clauses.push("instr(title_folded, ?) > 0".to_owned());
        values.push(Value::Text(text.to_lowercase()));
    }
    if let Some(batch) = &filter.batch {
        clauses.push("batch_id = ?".to_owned());
        values.push(Value::Text(batch.clone()));
    }
    if let Some(after) = after {
        clauses.push("(created_at < ? OR (created_at = ? AND seq < ?))".to_owned());
        values.extend([
            Value::Integer(after.created_at),
            Value::Integer(after.created_at),
            Value::Integer(after.seq),
        ]);
    }
    let sql = if clauses.is_empty() {
        String::new()
    } else {
        format!("WHERE {}", clauses.join(" AND "))
    };
    Ok((sql, values))
}

fn list_page(
    conn: &Connection,
    filter: &AcquisitionFilter,
    after: Option<Position>,
    limit: u32,
) -> Result<(Vec<Acquisition>, Option<String>), DbError> {
    let (clause, mut values) = where_clause(filter, after)?;
    values.push(Value::Integer(i64::from(limit) + 1));
    let sql = format!(
        "SELECT {COLUMNS} FROM acquisitions {clause}
         ORDER BY created_at DESC, seq DESC LIMIT ?"
    );
    let mut statement = conn.prepare(&sql)?;
    let raws = statement
        .query_map(params_from_iter(values), RawRow::read)?
        .collect::<Result<Vec<_>, _>>()?;
    let mut rows = decode_all(raws)?;
    let limit = usize::try_from(limit).unwrap_or(usize::MAX);
    let next = if rows.len() > limit {
        rows.truncate(limit);
        rows.last().map(|(acquisition, seq)| {
            Position {
                created_at: acquisition.created_at.millis(),
                seq: *seq,
            }
            .to_cursor()
        })
    } else {
        None
    };
    let mut items: Vec<Acquisition> = rows
        .into_iter()
        .map(|(acquisition, _)| acquisition)
        .collect();
    attach_files(conn, &mut items)?;
    Ok((items, next))
}

#[async_trait]
impl AcquisitionRepo for SqliteAcquisitionRepo {
    async fn insert(&self, acquisition: &Acquisition) -> Result<(), CoreError> {
        let acquisition = acquisition.clone();
        self.store.tx(move |tx| insert_row(tx, &acquisition)).await
    }

    async fn get(&self, id: &AcquisitionId) -> Result<Option<Acquisition>, CoreError> {
        let id = id.as_str().to_owned();
        self.store
            .run(move |conn| {
                let sql = format!("SELECT {COLUMNS} FROM acquisitions WHERE id = ?1");
                let raw = conn.query_row(&sql, [id], RawRow::read).optional()?;
                let mut found = raw.map(RawRow::decode).transpose()?;
                if let Some(acquisition) = found.as_mut() {
                    attach_files(conn, std::slice::from_mut(acquisition))?;
                }
                Ok(found)
            })
            .await
    }

    async fn save_if_state(
        &self,
        acquisition: &Acquisition,
        expected: AcquisitionState,
    ) -> Result<SaveOutcome, CoreError> {
        let acquisition = acquisition.clone();
        self.store
            .tx(move |tx| update_if_state(tx, &acquisition, expected))
            .await
    }

    async fn record_progress(
        &self,
        id: &AcquisitionId,
        progress: Progress,
    ) -> Result<(), CoreError> {
        let id = id.as_str().to_owned();
        self.store
            .run(move |conn| {
                let [done, total, speed] = encode_progress(Some(progress)).map_err(|()| {
                    DbError::from(CoreError::invalid("progress values are out of range"))
                })?;
                let changed = conn.execute(
                    "UPDATE acquisitions SET done_bytes = ?2, total_bytes = ?3,
                         bytes_per_sec = ?4
                     WHERE id = ?1",
                    params![id, done, total, speed],
                )?;
                if changed == 0 {
                    return Err(CoreError::not_found(format!("acquisition {id}")).into());
                }
                Ok(())
            })
            .await
    }

    async fn list(
        &self,
        filter: &AcquisitionFilter,
        page: &PageRequest,
    ) -> Result<(Vec<Acquisition>, Option<String>), CoreError> {
        if page.limit == 0 {
            return Err(CoreError::invalid("limit must be at least 1"));
        }
        let after = page
            .cursor
            .as_deref()
            .map(Position::from_cursor)
            .transpose()?;
        let filter = filter.clone();
        let limit = page.limit;
        self.store
            .run(move |conn| list_page(conn, &filter, after, limit))
            .await
    }

    async fn find_active_by_locator(
        &self,
        locator_key: &str,
    ) -> Result<Vec<Acquisition>, CoreError> {
        let key = locator_key.to_owned();
        self.store
            .run(move |conn| {
                let [completed, failed, cancelled] = finished_texts()?;
                let sql = format!(
                    "SELECT {COLUMNS} FROM acquisitions
                     WHERE dedupe_key = ?1 AND state NOT IN (?2, ?3, ?4)
                     ORDER BY created_at DESC, seq DESC"
                );
                let mut statement = conn.prepare(&sql)?;
                let raws = statement
                    .query_map(params![key, completed, failed, cancelled], RawRow::read)?
                    .collect::<Result<Vec<_>, _>>()?;
                let mut items: Vec<Acquisition> = decode_all(raws)?
                    .into_iter()
                    .map(|(acquisition, _)| acquisition)
                    .collect();
                attach_files(conn, &mut items)?;
                Ok(items)
            })
            .await
    }

    async fn delete(&self, id: &AcquisitionId) -> Result<(), CoreError> {
        let id = id.as_str().to_owned();
        self.store
            .run(move |conn| {
                conn.execute("DELETE FROM acquisitions WHERE id = ?1", [id])?;
                Ok(())
            })
            .await
    }
}

#[cfg(test)]
#[path = "acquisitions_tests.rs"]
mod tests;
