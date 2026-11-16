//! SABnzbd history (emulation.md E64-E71).

use std::sync::Arc;

use axum::extract::State;
use axum::http::StatusCode;
use axum::Json;
use flasharr_core::app::acquisition::AcquisitionService;
use flasharr_core::domain::acquisition::{Acquisition, AcquisitionState};
use flasharr_core::ports::{AcquisitionFilter, PageRequest};
use serde_json::{json, Value};
use tracing::warn;

use crate::http::state::AppState;

use super::{params::SabParams, status::placement_of};

/// history: completed, failed, cancelled and importing acquisitions (E64-E71).
///
/// B-EMU-17: `start` and `limit` page the list; the default page is the first
/// 100 items, so a client is never handed an unbounded list.
pub async fn history(
    state: State<AppState>,
    params: SabParams,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let service = state.acquisitions().map_err(|_| {
        (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(json!({"error": "acquisitions unavailable"})),
        )
    })?;

    let start = params.start.unwrap_or(0);
    let limit = params.limit.unwrap_or(100).min(1000);
    let items = list_history(service, start.saturating_add(limit))
        .await
        .map_err(|e| {
            warn!("history: list failed: {e}");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({"error": e.message()})),
            )
        })?;

    let slots: Vec<Value> = items
        .iter()
        .skip(start)
        .take(limit)
        .map(history_slot_json)
        .collect();

    Ok(Json(json!({
        "history": {
            "slots": slots,
        }
    })))
}

async fn list_history(
    service: &Arc<AcquisitionService>,
    wanted: usize,
) -> Result<Vec<Acquisition>, flasharr_core::domain::CoreError> {
    let states = vec![
        AcquisitionState::Importing,
        AcquisitionState::Completed,
        AcquisitionState::Failed,
        AcquisitionState::Cancelled,
    ];
    let filter = AcquisitionFilter {
        states,
        origin: None,
        text: None,
    };
    let mut items = Vec::new();
    let mut cursor = None;
    while items.len() < wanted {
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

fn history_slot_json(acq: &Acquisition) -> Value {
    let (_, status) = placement_of(acq.state);
    let fail_message = acq
        .error
        .as_ref()
        .map(|e| e.message().to_owned())
        .unwrap_or_default();

    // E71: nzo_id, name, category, path, storage, status, fail_message
    // E69 fix: storage is the file path for the direct host, else parent dir
    // For now, use the placed path or the title-based fallback
    let path = acq
        .files
        .first()
        .and_then(|f| f.placed_path.as_ref())
        .cloned()
        .unwrap_or_default();

    let storage = parent_or_self(&path);

    json!({
        "nzo_id": acq.id.as_str(),
        "name": acq.title,
        "category": "other", // TODO: read from acquisition media kind
        "path": path,
        "storage": storage,
        "status": status.as_str(),
        "fail_message": fail_message,
    })
}

fn parent_or_self(path: &str) -> String {
    std::path::Path::new(path)
        .parent()
        .and_then(|p| p.to_str())
        .unwrap_or(path)
        .to_owned()
}
