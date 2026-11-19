//! SABnzbd queue, qstatus, fullstatus, and control actions (emulation.md E59-E63).

use std::sync::Arc;

use axum::extract::State;
use axum::http::StatusCode;
use axum::Json;
use flasharr_core::app::acquisition::AcquisitionService;
use flasharr_core::domain::acquisition::{Acquisition, AcquisitionState};
use flasharr_core::domain::event::Progress;
use flasharr_core::domain::ids::AcquisitionId;
use flasharr_core::ports::{AcquisitionFilter, PageRequest};
use serde_json::{json, Value};
use tracing::warn;

use crate::http::state::AppState;

use super::params::SabParams;
use super::status::{placement_of, Placement, SabStatus};

/// queue / qstatus: list acquisitions currently downloading (E59-E62).
pub async fn queue(state: State<AppState>) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let service = state.acquisitions().map_err(|_| {
        (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(json!({"error": "acquisitions unavailable"})),
        )
    })?;

    let items = list_by_placement(service, Placement::Queue)
        .await
        .map_err(|e| {
            warn!("queue: list failed: {e}");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({"error": e.message()})),
            )
        })?;

    // Aggregate stats
    let paused_all = false; // E62: paused is always false
    let status_str = if items.is_empty() {
        "Idle"
    } else {
        "Downloading"
    };
    let total_mb: f64 = items
        .iter()
        .filter_map(|a| a.progress.and_then(|p| p.total_bytes))
        .sum::<u64>() as f64
        / 1_048_576.0;
    let done_mb: f64 = items
        .iter()
        .filter_map(|a| a.progress.map(|p| p.done_bytes))
        .sum::<u64>() as f64
        / 1_048_576.0;
    let sizeleft_mb = total_mb - done_mb;
    let speed_bps: u64 = items
        .iter()
        .filter_map(|a| a.progress.map(|p| p.bytes_per_sec))
        .sum();
    let speed_str = format!("{:.2} MB/s", speed_bps as f64 / 1_048_576.0);

    let slots: Vec<Value> = items
        .iter()
        .map(|acq| slot_json(acq, &placement_of(acq.state).1))
        .collect();

    Ok(Json(json!({
        "queue": {
            "paused": paused_all,
            "status": status_str,
            "noofslots": slots.len(),
            "slots": slots,
            "speed": speed_str,
            "size": format!("{:.2} MB", total_mb),
            "sizeleft": format!("{:.2} MB", sizeleft_mb),
        }
    })))
}

/// fullstatus: the same slots under `status` instead of `queue` (E63).
pub async fn fullstatus(state: State<AppState>) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let queue_resp = queue(state).await?;
    let queue_obj = queue_resp
        .0
        .get("queue")
        .and_then(|v| v.as_object())
        .cloned()
        .unwrap_or_default();

    Ok(Json(json!({
        "status": {
            "state": queue_obj.get("status").and_then(|v| v.as_str()).unwrap_or("Idle"),
            "paused": queue_obj.get("paused").and_then(|v| v.as_bool()).unwrap_or(false),
            "noofslots": queue_obj.get("noofslots").and_then(|v| v.as_u64()).unwrap_or(0),
            "slots": queue_obj.get("slots").cloned().unwrap_or(json!([])),
            "speed": queue_obj.get("speed").and_then(|v| v.as_str()).unwrap_or("0.00 MB/s"),
            "size": queue_obj.get("size").and_then(|v| v.as_str()).unwrap_or("0.00 MB"),
            "sizeleft": queue_obj.get("sizeleft").and_then(|v| v.as_str()).unwrap_or("0.00 MB"),
        }
    })))
}

/// pause: pauses an acquisition (E57 fix: check nzo_id validity).
pub async fn pause(
    state: State<AppState>,
    params: SabParams,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let service = state.acquisitions().map_err(|_| {
        (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(json!({"status": false})),
        )
    })?;

    if let Some(nzo_id) = params.nzo_id {
        let id = AcquisitionId::new(nzo_id).map_err(|_| {
            (
                StatusCode::OK,
                Json(json!({"status": false, "error": "invalid nzo_id"})),
            )
        })?;

        match service.pause(&id).await {
            Ok(_) => Ok(Json(json!({"status": true}))),
            Err(_e) => Ok(Json(json!({"status": false}))),
        }
    } else {
        Ok(Json(json!({"status": false, "error": "nzo_id required"})))
    }
}

/// resume: resumes a paused acquisition.
pub async fn resume(
    state: State<AppState>,
    params: SabParams,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let service = state.acquisitions().map_err(|_| {
        (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(json!({"status": false})),
        )
    })?;

    if let Some(nzo_id) = params.nzo_id {
        let id = AcquisitionId::new(nzo_id).map_err(|_| {
            (
                StatusCode::OK,
                Json(json!({"status": false, "error": "invalid nzo_id"})),
            )
        })?;

        match service.resume(&id).await {
            Ok(_) => Ok(Json(json!({"status": true}))),
            Err(_) => Ok(Json(json!({"status": false}))),
        }
    } else {
        Ok(Json(json!({"status": false, "error": "nzo_id required"})))
    }
}

/// delete: cancels and removes an acquisition (E57-E58 fixes).
pub async fn delete(
    state: State<AppState>,
    params: SabParams,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let service = state.acquisitions().map_err(|_| {
        (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(json!({"status": false})),
        )
    })?;

    if let Some(nzo_id) = params.nzo_id {
        let id = AcquisitionId::new(nzo_id).map_err(|_| {
            (
                StatusCode::OK,
                Json(json!({"status": false, "error": "invalid nzo_id"})),
            )
        })?;

        // E58 fix: cancel the acquisition (which stops any running transfer) before removal
        match service.cancel(&id).await {
            Ok(_) => {}
            Err(e) => {
                warn!("delete: cancel failed for {id}: {e}");
            }
        }

        // Then remove
        match service.remove(&id).await {
            Ok(_) => Ok(Json(json!({"status": true}))),
            Err(e) => {
                warn!("delete: remove failed for {id}: {e}");
                Ok(Json(json!({"status": false})))
            }
        }
    } else {
        Ok(Json(json!({"status": false, "error": "nzo_id required"})))
    }
}

// ---- Helpers ----

async fn list_by_placement(
    service: &Arc<AcquisitionService>,
    placement: Placement,
) -> Result<Vec<Acquisition>, flasharr_core::domain::CoreError> {
    // E59, E64: Paused must appear in queue with status Paused
    // We list all acquisitions, then filter by placement
    let states_queue = vec![
        AcquisitionState::Queued,
        AcquisitionState::Resolving,
        AcquisitionState::Downloading,
        AcquisitionState::Placing,
        AcquisitionState::Waiting,
        AcquisitionState::Paused, // E59 fix
    ];

    let states_history = vec![
        AcquisitionState::Importing,
        AcquisitionState::Completed,
        AcquisitionState::Failed,
        AcquisitionState::Cancelled,
    ];

    let filter = AcquisitionFilter {
        states: match placement {
            Placement::Queue => states_queue,
            Placement::History => states_history,
        },
        origin: None, // include all origins
        text: None,
        batch: None,
    };

    let mut cursor = None;
    let mut items = Vec::new();
    loop {
        let page = PageRequest {
            limit: 1000,
            cursor,
        };
        let (batch, next) = service.list(&filter, &page).await?;
        items.extend(
            batch
                .into_iter()
                .filter(|item| item.origin != flasharr_core::domain::acquisition::Origin::Ui),
        );
        match next {
            Some(next) => cursor = Some(next),
            None => break,
        }
    }
    Ok(items)
}

fn slot_json(acq: &Acquisition, status: &SabStatus) -> Value {
    let progress = acq.progress.unwrap_or(Progress {
        done_bytes: 0,
        total_bytes: None,
        bytes_per_sec: 0,
    });

    let percentage = if let Some(total) = progress.total_bytes {
        if total > 0 {
            ((progress.done_bytes as f64 / total as f64) * 100.0) as u64
        } else {
            0
        }
    } else {
        0
    };

    let mb = progress.total_bytes.unwrap_or(0) as f64 / 1_048_576.0;
    let mb_done = progress.done_bytes as f64 / 1_048_576.0;
    let mb_left = mb - mb_done;

    let remaining_bytes = progress
        .total_bytes
        .unwrap_or(0)
        .saturating_sub(progress.done_bytes);
    let timeleft = if let Some(secs) = remaining_bytes.checked_div(progress.bytes_per_sec) {
        let h = secs / 3600;
        let m = (secs % 3600) / 60;
        let s = secs % 60;
        format!("{h}:{m:02}:{s:02}")
    } else {
        "0:00:00".to_owned()
    };

    // Radarr's `GetItems` drops queue slots whose `cat` does not match
    // `Settings.MovieCategory` (default `"movies"`). Without this field the
    // slot is silently filtered out, leaving Radarr's queue empty even when
    // a grab is downloading (A-M5-3).
    let cat = match &acq.media {
        Some(media) => match media.kind {
            flasharr_core::domain::media::MediaKind::Series => "tv",
            flasharr_core::domain::media::MediaKind::Movie => "movies",
        },
        None => "movies",
    };

    json!({
        "nzo_id": acq.id.as_str(),
        "filename": acq.title,
        "cat": cat,
        "percentage": percentage,
        "mb": format!("{:.2}", mb),
        "mbleft": format!("{:.2}", mb_left),
        "status": status.as_str(),
        "timeleft": timeleft,
    })
}
