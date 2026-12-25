//! The files of an acquisition, in the table `acquisition_files` (task M2-6).
//!
//! They are written in the same transaction as the acquisition row, so a saved
//! acquisition and its files never disagree, and loaded together with it.

use std::collections::HashMap;

use flasharr_core::domain::{
    acquisition::{Acquisition, AcquisitionFile},
    CoreError,
};
use rusqlite::{params, params_from_iter, Connection};

use crate::error::DbError;

/// Rows are fetched this many acquisitions at a time, well below SQLite's limit
/// on bound variables.
const CHUNK: usize = 500;

/// Replaces the stored files of one acquisition with `files`.
pub(super) fn write_files(
    conn: &Connection,
    id: &str,
    files: &[AcquisitionFile],
) -> Result<(), DbError> {
    conn.execute(
        "DELETE FROM acquisition_files WHERE acquisition_id = ?1",
        [id],
    )?;
    for (position, file) in files.iter().enumerate() {
        let out_of_range = || CoreError::invalid(format!("a file of {id} is too large to store"));
        let position = i64::try_from(position).map_err(|_| out_of_range())?;
        let size = match file.size_bytes {
            Some(size) => Some(i64::try_from(size).map_err(|_| out_of_range())?),
            None => None,
        };
        conn.execute(
            "INSERT INTO acquisition_files (acquisition_id, position, name, size_bytes, placed_path, tracking)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![id, position, file.name, size, file.placed_path, file.tracking.as_ref().map(serde_json::to_string).transpose().map_err(|e| CoreError::permanent(e.to_string()))?],
        )?;
    }
    Ok(())
}

/// Fills in `files` of every acquisition in the slice, with one query per chunk.
pub(super) fn attach_files(
    conn: &Connection,
    acquisitions: &mut [Acquisition],
) -> Result<(), DbError> {
    for chunk in acquisitions.chunks_mut(CHUNK) {
        let mut found = load_chunk(conn, chunk)?;
        for acquisition in chunk {
            acquisition.files = found.remove(acquisition.id.as_str()).unwrap_or_default();
        }
    }
    Ok(())
}

fn load_chunk(
    conn: &Connection,
    chunk: &[Acquisition],
) -> Result<HashMap<String, Vec<AcquisitionFile>>, DbError> {
    let marks = vec!["?"; chunk.len()].join(", ");
    let sql = format!(
        "SELECT acquisition_id, name, size_bytes, placed_path, tracking FROM acquisition_files
         WHERE acquisition_id IN ({marks}) ORDER BY acquisition_id, position"
    );
    let mut statement = conn.prepare(&sql)?;
    let rows = statement.query_map(
        params_from_iter(chunk.iter().map(|a| a.id.as_str())),
        |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, Option<i64>>(2)?,
                row.get::<_, Option<String>>(3)?,
                row.get::<_, Option<String>>(4)?,
            ))
        },
    )?;
    let mut found: HashMap<String, Vec<AcquisitionFile>> = HashMap::new();
    for row in rows {
        let (id, name, size, placed_path, tracking) = row?;
        let size_bytes = match size {
            Some(size) => Some(u64::try_from(size).map_err(|_| {
                CoreError::permanent(format!("acquisition {id}: stored file size is not valid"))
            })?),
            None => None,
        };
        found.entry(id).or_default().push(AcquisitionFile {
            name,
            size_bytes,
            placed_path,
            tracking: tracking
                .map(|json| serde_json::from_str(&json))
                .transpose()
                .map_err(|e| CoreError::permanent(e.to_string()))?,
        });
    }
    Ok(found)
}
