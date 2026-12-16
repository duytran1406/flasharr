//! `/api/acquisitions`: the list, one acquisition, creating one from a link and
//! the actions on it (`adr/0005`).
//!
//! Commands change the acquisition; the answer is the acquisition after the
//! change. Lists are paged newest first and filtered on the server. A link that
//! no configured account handles answers `422 unsupported_link`; one that is
//! already being fetched answers `409 conflict` with the existing id. An action
//! the current state does not allow answers `409 conflict` with that state.

use std::collections::HashSet;

use axum::{extract::State, http::StatusCode, Json};
use flasharr_core::{
    app::acquisition::{AcquisitionService, CreateOutcome, NewAcquisition},
    domain::{
        acquisition::{AcquisitionState, Origin},
        ids::AcquisitionId,
        locator::SensitiveUrl,
        media::{MediaRef, Target},
        CoreError, ErrorClass,
    },
    ports::{AcquisitionFilter, PageRequest},
};

use crate::http::{
    dto::acquisitions::{
        AcquisitionDto, AcquisitionListQuery, AcquisitionPage, BatchAction, BatchItemError,
        BatchItemResult, BatchRequest, BatchResponse, CreateAcquisitionRequest,
    },
    error::{ApiError, ErrorCode},
    extract::{ApiJson, ApiPath, ApiQuery},
    state::AppState,
};

/// The page size when the request names none.
const DEFAULT_LIMIT: u32 = 50;
/// The most rows one page may hold.
const MAX_LIMIT: u32 = 200;
/// The most ids one batch may name.
const MAX_BATCH: usize = 200;
/// The only sort the repository can do (`adr/0005`).
const ONLY_SORT: &str = "created_desc";

/// One page of acquisitions, newest first.
pub async fn list(
    State(state): State<AppState>,
    ApiQuery(query): ApiQuery<AcquisitionListQuery>,
) -> Result<Json<AcquisitionPage>, ApiError> {
    let filter = filter_of(&query)?;
    let page = PageRequest {
        limit: query.limit.unwrap_or(DEFAULT_LIMIT).clamp(1, MAX_LIMIT),
        cursor: query.cursor.clone(),
    };
    let (items, next_cursor) = state.acquisitions()?.list(&filter, &page).await?;
    Ok(Json(AcquisitionPage {
        items: items.iter().map(AcquisitionDto::from).collect(),
        next_cursor,
    }))
}

/// One acquisition.
pub async fn get(
    State(state): State<AppState>,
    ApiPath(id): ApiPath<String>,
) -> Result<Json<AcquisitionDto>, ApiError> {
    let acquisition = state.acquisitions()?.get(&id_of(&id)?).await?;
    Ok(Json(AcquisitionDto::from(&acquisition)))
}

/// Creates an acquisition from a pasted link.
pub async fn create(
    State(state): State<AppState>,
    ApiJson(body): ApiJson<CreateAcquisitionRequest>,
) -> Result<(StatusCode, Json<AcquisitionDto>), ApiError> {
    let service = state.acquisitions()?;
    let url = body.url.trim();
    let locator = service.locator_for_url(url).ok_or_else(|| {
        ApiError::new(
            ErrorCode::UnsupportedLink,
            format!(
                "No enabled account or plugin can fetch {}. Add or enable one in Settings.",
                SensitiveUrl::new(url).redacted()
            ),
        )
    })?;
    let (media, target) = parse_media_and_target(&body)?;
    let request = NewAcquisition {
        locator,
        origin: Origin::Ui,
        title: None,
        media,
        target,
        cache_hint: None,
        batch_id: body.batch_id.clone(),
        batch_name: body.batch_name.clone(),
    };
    match service.create(request).await? {
        CreateOutcome::Created(created) => {
            Ok((StatusCode::CREATED, Json(AcquisitionDto::from(&*created))))
        }
        CreateOutcome::Duplicate(existing) => Err(ApiError::conflict(
            "That link is already being downloaded.",
            serde_json::json!({ "existing_id": existing.id.as_str() }),
        )),
    }
}

fn parse_media_and_target(
    body: &CreateAcquisitionRequest,
) -> Result<(Option<MediaRef>, Option<Target>), ApiError> {
    let media = body
        .media
        .as_ref()
        .map(MediaRef::try_from)
        .transpose()
        .map_err(|message| ApiError::new(ErrorCode::Invalid, message))?;
    let target = body
        .target
        .as_ref()
        .map(Target::try_from)
        .transpose()
        .map_err(|message| ApiError::new(ErrorCode::Invalid, message))?;
    Ok((media, target))
}

/// Pauses a download that has not finished.
pub async fn pause(
    State(state): State<AppState>,
    ApiPath(id): ApiPath<String>,
) -> Result<Json<AcquisitionDto>, ApiError> {
    let service = state.acquisitions()?;
    let id = id_of(&id)?;
    let before = service.get(&id).await?;
    let after = service
        .pause(&id)
        .await
        .map_err(|e| action_error(e, before.state))?;
    Ok(Json(AcquisitionDto::from(&after)))
}

/// Resumes a paused download; it continues from the bytes on disk.
pub async fn resume(
    State(state): State<AppState>,
    ApiPath(id): ApiPath<String>,
) -> Result<Json<AcquisitionDto>, ApiError> {
    let service = state.acquisitions()?;
    let id = id_of(&id)?;
    let before = service.get(&id).await?;
    let after = service
        .resume(&id)
        .await
        .map_err(|e| action_error(e, before.state))?;
    Ok(Json(AcquisitionDto::from(&after)))
}

/// Cancels a download and removes what it downloaded.
pub async fn cancel(
    State(state): State<AppState>,
    ApiPath(id): ApiPath<String>,
) -> Result<Json<AcquisitionDto>, ApiError> {
    let service = state.acquisitions()?;
    let id = id_of(&id)?;
    let before = service.get(&id).await?;
    let after = service
        .cancel(&id)
        .await
        .map_err(|e| action_error(e, before.state))?;
    Ok(Json(AcquisitionDto::from(&after)))
}

/// Starts a failed or cancelled download again.
pub async fn retry(
    State(state): State<AppState>,
    ApiPath(id): ApiPath<String>,
) -> Result<Json<AcquisitionDto>, ApiError> {
    let service = state.acquisitions()?;
    let id = id_of(&id)?;
    let before = service.get(&id).await?;
    let after = service
        .retry(&id)
        .await
        .map_err(|e| action_error(e, before.state))?;
    Ok(Json(AcquisitionDto::from(&after)))
}

/// Runs placement again without downloading anything again.
pub async fn retry_placement(
    State(state): State<AppState>,
    ApiPath(id): ApiPath<String>,
) -> Result<Json<AcquisitionDto>, ApiError> {
    let service = state.acquisitions()?;
    let id = id_of(&id)?;
    let before = service.get(&id).await?;
    let after = service
        .retry_placement(&id)
        .await
        .map_err(|e| action_error(e, before.state))?;
    Ok(Json(AcquisitionDto::from(&after)))
}

/// Removes an acquisition from the list; a running one is stopped first.
pub async fn remove(
    State(state): State<AppState>,
    ApiPath(id): ApiPath<String>,
) -> Result<StatusCode, ApiError> {
    state.acquisitions()?.remove(&id_of(&id)?).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Runs one action on many acquisitions. Every item has its own result; a
/// partial failure is not an error of the request.
pub async fn batch(
    State(state): State<AppState>,
    ApiJson(body): ApiJson<BatchRequest>,
) -> Result<Json<BatchResponse>, ApiError> {
    if body.ids.len() > MAX_BATCH {
        return Err(ApiError::new(
            ErrorCode::Invalid,
            format!("A batch may name at most {MAX_BATCH} downloads."),
        ));
    }
    let service = state.acquisitions()?;
    let mut seen = HashSet::new();
    let mut results = Vec::with_capacity(body.ids.len());
    for raw in &body.ids {
        // A repeated id is handled once and reported once.
        if !seen.insert(raw.as_str()) {
            continue;
        }
        results.push(match run_one(service, body.action, raw).await {
            Ok(()) => BatchItemResult {
                id: raw.clone(),
                ok: true,
                error: None,
            },
            Err(error) => BatchItemResult {
                id: raw.clone(),
                ok: false,
                error: Some(BatchItemError {
                    code: error.code(),
                    message: error.message().to_owned(),
                }),
            },
        });
    }
    Ok(Json(BatchResponse { results }))
}

async fn run_one(
    service: &AcquisitionService,
    action: BatchAction,
    raw: &str,
) -> Result<(), ApiError> {
    let id = id_of(raw)?;
    let before = service.get(&id).await?;
    let outcome = match action {
        BatchAction::Pause => service.pause(&id).await.map(drop),
        BatchAction::Resume => service.resume(&id).await.map(drop),
        BatchAction::Cancel => service.cancel(&id).await.map(drop),
        BatchAction::Retry => service.retry(&id).await.map(drop),
        BatchAction::Remove => service.remove(&id).await,
    };
    outcome.map_err(|error| action_error(error, before.state))
}

/// A transition the current state does not allow is a conflict, not a bad
/// request: the same request can work once the state changes.
fn action_error(error: CoreError, state: AcquisitionState) -> ApiError {
    if error.class() != &ErrorClass::Invalid {
        return error.into();
    }
    ApiError::conflict(
        error.message().to_owned(),
        serde_json::json!({ "state": serde_json::to_value(state).unwrap_or_default() }),
    )
}

fn id_of(raw: &str) -> Result<AcquisitionId, ApiError> {
    AcquisitionId::new(raw).map_err(Into::into)
}

fn filter_of(query: &AcquisitionListQuery) -> Result<AcquisitionFilter, ApiError> {
    if let Some(sort) = query.sort.as_deref() {
        if sort != ONLY_SORT {
            return Err(ApiError::new(
                ErrorCode::Invalid,
                format!("Only sort={ONLY_SORT} is available."),
            )
            .with_details(serde_json::json!({
                "fields": [{ "field": "sort", "message": format!("only {ONLY_SORT} is available") }]
            })));
        }
    }
    Ok(AcquisitionFilter {
        states: states_of(query.state.as_deref())?,
        origin: query.origin.map(Into::into),
        text: query
            .q
            .as_deref()
            .map(str::trim)
            .filter(|text| !text.is_empty())
            .map(str::to_owned),
        batch: query
            .batch
            .as_deref()
            .map(str::trim)
            .filter(|batch| !batch.is_empty())
            .map(str::to_owned),
    })
}

/// `downloading,failed` becomes the two states, in the order written.
fn states_of(raw: Option<&str>) -> Result<Vec<AcquisitionState>, ApiError> {
    let Some(raw) = raw.map(str::trim).filter(|raw| !raw.is_empty()) else {
        return Ok(Vec::new());
    };
    raw.split(',')
        .map(str::trim)
        .map(|name| {
            serde_json::from_value::<AcquisitionState>(serde_json::Value::String(name.to_owned()))
                .map_err(|_| {
                    ApiError::new(ErrorCode::Invalid, format!("There is no state {name:?}."))
                })
        })
        .collect()
}

#[cfg(test)]
#[path = "acquisitions_tests.rs"]
mod tests;

#[cfg(test)]
mod create_media_tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use flasharr_core::domain::media::MediaKind;

    use super::*;

    #[test]
    fn create_request_parses_with_and_without_media_correlation() {
        let plain: CreateAcquisitionRequest =
            serde_json::from_value(serde_json::json!({ "url": "https://fshare.vn/file/X" }))
                .unwrap();
        let (media, target) = parse_media_and_target(&plain).unwrap();
        assert!(media.is_none());
        assert!(target.is_none());

        let with_media: CreateAcquisitionRequest = serde_json::from_value(serde_json::json!({
            "url": "https://fshare.vn/file/Y",
            "media": {
                "type": "movie",
                "tmdb": 603,
                "title": " The Matrix ",
                "year": 1999
            },
            "target": { "kind": "movie" }
        }))
        .unwrap();
        let (media, target) = parse_media_and_target(&with_media).unwrap();
        let media = media.unwrap();
        assert_eq!(media.kind, MediaKind::Movie);
        assert_eq!(media.ids.tmdb, Some(603));
        assert_eq!(media.title, "The Matrix");
        assert_eq!(target, Some(Target::Movie));

        // Blank title in media is rejected as 422 Invalid.
        let invalid: CreateAcquisitionRequest = serde_json::from_value(serde_json::json!({
            "url": "https://fshare.vn/file/Z",
            "media": { "type": "movie", "tmdb": 1, "title": "   " }
        }))
        .unwrap();
        let err = parse_media_and_target(&invalid).unwrap_err();
        assert_eq!(err.code(), ErrorCode::Invalid);
        assert_eq!(err.status(), 422);
    }
}
