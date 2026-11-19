//! Turning acquisitions into rows of `acquisitions` and back.
//!
//! JSON columns hold the serde form of the core types. Decoding errors name the
//! acquisition id and the column, never a stored value: a locator can carry a
//! provider key in its URL.

use flasharr_core::domain::{
    acquisition::{Acquisition, AcquisitionState, Origin},
    event::Progress,
    ids::AcquisitionId,
    time::Timestamp,
    CoreError,
};
use rusqlite::Row;
use serde_json::Value;

/// The columns read for one acquisition, in the order [`RawRow::read`] expects.
pub(super) const COLUMNS: &str = "seq, id, origin, title, media_json, target_json, \
     locator_json, state, plan_json, error_json, done_bytes, total_bytes, bytes_per_sec, \
     created_at, updated_at, batch_id, batch_name";

/// A row as SQLite returns it, before decoding.
pub(super) struct RawRow {
    pub(super) seq: i64,
    id: String,
    origin: String,
    title: String,
    media: Option<String>,
    target: Option<String>,
    locator: String,
    state: String,
    plan: String,
    error: Option<String>,
    done_bytes: Option<i64>,
    total_bytes: Option<i64>,
    bytes_per_sec: Option<i64>,
    created_at: i64,
    updated_at: i64,
    batch_id: Option<String>,
    batch_name: Option<String>,
}

impl RawRow {
    /// Reads the [`COLUMNS`] of one row.
    pub(super) fn read(row: &Row<'_>) -> rusqlite::Result<Self> {
        Ok(Self {
            seq: row.get(0)?,
            id: row.get(1)?,
            origin: row.get(2)?,
            title: row.get(3)?,
            media: row.get(4)?,
            target: row.get(5)?,
            locator: row.get(6)?,
            state: row.get(7)?,
            plan: row.get(8)?,
            error: row.get(9)?,
            done_bytes: row.get(10)?,
            total_bytes: row.get(11)?,
            bytes_per_sec: row.get(12)?,
            created_at: row.get(13)?,
            updated_at: row.get(14)?,
            batch_id: row.get(15)?,
            batch_name: row.get(16)?,
        })
    }

    /// The acquisition this row stores. An unknown state is an error naming the
    /// row; it is never read as queued (`specs/acquisition.md` rule 5).
    pub(super) fn decode(self) -> Result<Acquisition, CoreError> {
        let id = self.id;
        let bad = |column: &str| {
            CoreError::permanent(format!("acquisition {id}: stored {column} is not valid"))
        };
        let state = parse_state(&self.state).ok_or_else(|| {
            CoreError::permanent(format!(
                "acquisition {id} has an unknown state {:?}; it is not restarted",
                self.state
            ))
        })?;
        let origin = parse_origin(&self.origin).ok_or_else(|| bad("origin"))?;
        let media = match self.media {
            Some(json) => Some(serde_json::from_str(&json).map_err(|_| bad("media"))?),
            None => None,
        };
        let target = match self.target {
            Some(json) => Some(serde_json::from_str(&json).map_err(|_| bad("target"))?),
            None => None,
        };
        let error = match self.error {
            Some(json) => Some(serde_json::from_str(&json).map_err(|_| bad("error"))?),
            None => None,
        };
        let progress = decode_progress(self.done_bytes, self.total_bytes, self.bytes_per_sec)
            .map_err(|()| bad("progress"))?;
        Ok(Acquisition {
            id: AcquisitionId::new(id.clone()).map_err(|_| bad("id"))?,
            origin,
            title: self.title,
            media,
            target,
            locator: serde_json::from_str(&self.locator).map_err(|_| bad("locator"))?,
            state,
            progress,
            // Filled in from `acquisition_files` by `acquisition_files::attach_files`.
            files: Vec::new(),
            plan: serde_json::from_str(&self.plan).map_err(|_| bad("plan"))?,
            error,
            created_at: Timestamp(self.created_at),
            updated_at: Timestamp(self.updated_at),
            batch_id: self.batch_id,
            batch_name: self.batch_name,
        })
    }
}

/// The values written for one acquisition.
pub(super) struct Encoded {
    pub(super) id: String,
    pub(super) origin: String,
    pub(super) title: String,
    pub(super) title_folded: String,
    pub(super) media: Option<String>,
    pub(super) target: Option<String>,
    pub(super) locator: String,
    pub(super) dedupe_key: String,
    pub(super) state: String,
    pub(super) plan: String,
    pub(super) error: Option<String>,
    pub(super) progress: [Option<i64>; 3],
    pub(super) created_at: i64,
    pub(super) updated_at: i64,
    pub(super) batch_id: Option<String>,
    pub(super) batch_name: Option<String>,
}

/// Encodes an acquisition for an insert or a full update.
pub(super) fn encode(acquisition: &Acquisition) -> Result<Encoded, CoreError> {
    let id = acquisition.id.as_str();
    let bad = |what: &str| CoreError::permanent(format!("could not store the {what} of {id}"));
    Ok(Encoded {
        id: id.to_owned(),
        origin: origin_text(acquisition.origin).ok_or_else(|| bad("origin"))?,
        title: acquisition.title.clone(),
        title_folded: acquisition.title.to_lowercase(),
        media: match &acquisition.media {
            Some(media) => Some(serde_json::to_string(media).map_err(|_| bad("media"))?),
            None => None,
        },
        target: match &acquisition.target {
            Some(target) => Some(serde_json::to_string(target).map_err(|_| bad("target"))?),
            None => None,
        },
        locator: serde_json::to_string(&acquisition.locator).map_err(|_| bad("locator"))?,
        dedupe_key: acquisition.locator.dedupe_key(),
        state: state_text(acquisition.state).ok_or_else(|| bad("state"))?,
        plan: serde_json::to_string(&acquisition.plan).map_err(|_| bad("plan"))?,
        error: match &acquisition.error {
            Some(error) => Some(serde_json::to_string(error).map_err(|_| bad("error"))?),
            None => None,
        },
        progress: encode_progress(acquisition.progress).map_err(|()| bad("progress"))?,
        created_at: acquisition.created_at.millis(),
        updated_at: acquisition.updated_at.millis(),
        batch_id: acquisition.batch_id.clone(),
        batch_name: acquisition.batch_name.clone(),
    })
}

/// The stored text of a state, as serde writes it (`queued`, `downloading`, ...).
pub(super) fn state_text(state: AcquisitionState) -> Option<String> {
    match serde_json::to_value(state) {
        Ok(Value::String(text)) => Some(text),
        _ => None,
    }
}

fn parse_state(text: &str) -> Option<AcquisitionState> {
    serde_json::from_value(Value::String(text.to_owned())).ok()
}

/// The stored text of an origin.
pub(super) fn origin_text(origin: Origin) -> Option<String> {
    match serde_json::to_value(origin) {
        Ok(Value::String(text)) => Some(text),
        _ => None,
    }
}

fn parse_origin(text: &str) -> Option<Origin> {
    serde_json::from_value(Value::String(text.to_owned())).ok()
}

/// Progress as three nullable columns: done, total, speed.
pub(super) fn encode_progress(progress: Option<Progress>) -> Result<[Option<i64>; 3], ()> {
    let Some(progress) = progress else {
        return Ok([None, None, None]);
    };
    let total = match progress.total_bytes {
        Some(total) => Some(i64::try_from(total).map_err(|_| ())?),
        None => None,
    };
    Ok([
        Some(i64::try_from(progress.done_bytes).map_err(|_| ())?),
        total,
        Some(i64::try_from(progress.bytes_per_sec).map_err(|_| ())?),
    ])
}

fn decode_progress(
    done: Option<i64>,
    total: Option<i64>,
    speed: Option<i64>,
) -> Result<Option<Progress>, ()> {
    let Some(done) = done else {
        return Ok(None);
    };
    let total_bytes = match total {
        Some(total) => Some(u64::try_from(total).map_err(|_| ())?),
        None => None,
    };
    Ok(Some(Progress {
        done_bytes: u64::try_from(done).map_err(|_| ())?,
        total_bytes,
        bytes_per_sec: u64::try_from(speed.unwrap_or(0)).map_err(|_| ())?,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_state_round_trips_through_its_text() {
        for state in AcquisitionState::ALL {
            let text = state_text(state).unwrap();
            assert_eq!(parse_state(&text), Some(state), "{text}");
        }
        assert_eq!(parse_state("exploded"), None);
        assert_eq!(
            parse_state("QUEUED"),
            None,
            "legacy upper-case names are not states"
        );
    }

    #[test]
    fn progress_round_trips_and_rejects_negative_values() {
        let progress = Progress {
            done_bytes: 5,
            total_bytes: None,
            bytes_per_sec: 7,
        };
        let [done, total, speed] = encode_progress(Some(progress)).unwrap();
        assert_eq!(decode_progress(done, total, speed), Ok(Some(progress)));
        assert_eq!(encode_progress(None), Ok([None, None, None]));
        assert!(decode_progress(Some(-1), None, None).is_err());
        let too_big = Progress {
            done_bytes: u64::MAX,
            total_bytes: None,
            bytes_per_sec: 0,
        };
        assert!(encode_progress(Some(too_big)).is_err());
    }
}
