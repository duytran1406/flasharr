//! `/api/acquisitions`: the list, one acquisition, creating one from a link and
//! the actions on it (`adr/0005`).
//!
//! Commands change the acquisition; the answer is the acquisition after the
//! change. Lists are paged newest first and filtered on the server. A link that
//! no configured account handles answers `422 unsupported_link`; one that is
//! already being fetched answers `409 conflict` with the existing id. An action
//! the current state does not allow answers `409 conflict` with that state.

use std::collections::{HashMap, HashSet};

use axum::{extract::State, http::StatusCode, Json};
use flasharr_core::{
    app::acquisition::{AcquisitionService, CreateOutcome, NewAcquisition},
    domain::{
        acquisition::{AcquisitionState, Origin},
        ids::AcquisitionId,
        locator::{locator_from_torrent_base64, Locator, SensitiveUrl},
        media::{MediaKind, MediaRef, Target},
        CoreError, ErrorClass,
    },
    ports::{AcquisitionFilter, AddOptions, LibraryKind, PageRequest},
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

fn dto_of(
    state: &AppState,
    acquisition: &flasharr_core::domain::acquisition::Acquisition,
) -> AcquisitionDto {
    let registry = state.config.as_ref().map(|cfg| cfg.registry.as_ref());
    AcquisitionDto::from_with_registry(acquisition, registry)
}

/// Project current Library metadata without changing acquisition state or batch labels.
async fn hydrate_collections(
    state: &AppState,
    items: &mut [AcquisitionDto],
) -> Result<(), ApiError> {
    let Some(repo) = state.embedded_library.as_ref() else {
        return Ok(());
    };
    let ids: HashSet<u32> = items
        .iter()
        .filter_map(|item| item.media_ref.as_ref())
        .filter(|media| matches!(media.kind, crate::http::dto::searches::MediaKindDto::Movie))
        .filter_map(|media| media.tmdb)
        .collect();
    let collections: HashMap<_, _> = repo
        .movie_collections_by_tmdb_ids(&ids.into_iter().collect::<Vec<_>>())
        .await?
        .into_iter()
        .map(|(movie, id, name)| (movie, (id, name)))
        .collect();
    for item in items {
        if let Some(media) = item.media_ref.as_mut() {
            let collection = matches!(media.kind, crate::http::dto::searches::MediaKindDto::Movie)
                .then(|| media.tmdb.and_then(|id| collections.get(&id)))
                .flatten();
            media.collection_id = collection.map(|(id, _)| *id);
            media.collection_name = collection.map(|(_, name)| name.clone());
        }
    }
    Ok(())
}

async fn hydrated_dto(
    state: &AppState,
    acquisition: &flasharr_core::domain::acquisition::Acquisition,
) -> Result<AcquisitionDto, ApiError> {
    let mut dto = dto_of(state, acquisition);
    hydrate_collections(state, std::slice::from_mut(&mut dto)).await?;
    Ok(dto)
}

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
    let mut items: Vec<_> = items.iter().map(|item| dto_of(&state, item)).collect();
    hydrate_collections(&state, &mut items).await?;
    Ok(Json(AcquisitionPage { items, next_cursor }))
}

/// One acquisition.
pub async fn get(
    State(state): State<AppState>,
    ApiPath(id): ApiPath<String>,
) -> Result<Json<AcquisitionDto>, ApiError> {
    let acquisition = state.acquisitions()?.get(&id_of(&id)?).await?;
    Ok(Json(hydrated_dto(&state, &acquisition).await?))
}

/// Creates an acquisition from a pasted link or an uploaded `.torrent` file.
pub async fn create(
    State(state): State<AppState>,
    ApiJson(body): ApiJson<CreateAcquisitionRequest>,
) -> Result<(StatusCode, Json<AcquisitionDto>), ApiError> {
    let service = state.acquisitions()?;
    let (locator, title) = resolve_intake(service, &body)?;
    let (media, target) = parse_media_and_target(&body)?;
    if let Some(media) = &media {
        ensure_library_title(&state, media).await?;
    }
    let (batch_id, batch_name) = if body.batch_id.is_none() && body.batch_name.is_none() {
        if let Some(ref media_ref) = media {
            let collection = body
                .media
                .as_ref()
                .map(|dto| (dto.collection_id, dto.collection_name.as_deref()));
            flasharr_core::app::acquisition::labels::canonical_title_batch(media_ref, collection)
                .map_or((None, None), |(id, name)| (Some(id), Some(name)))
        } else {
            (None, None)
        }
    } else {
        (body.batch_id.clone(), body.batch_name.clone())
    };
    let request = NewAcquisition {
        locator,
        origin: Origin::Ui,
        title,
        media,
        target,
        cache_hint: None,
        batch_id,
        batch_name,
    };
    match service.create(request).await? {
        CreateOutcome::Created(created) => Ok((
            StatusCode::CREATED,
            Json(hydrated_dto(&state, &created).await?),
        )),
        CreateOutcome::Duplicate(existing) => Err(ApiError::conflict(
            "That link is already being downloaded.",
            serde_json::json!({ "existing_id": existing.id.as_str() }),
        )),
    }
}

/// A title grab must be tracked before any acquisition can start. Existing
/// titles remain untouched, including monitoring and per-title configuration.
pub(super) async fn ensure_library_title(
    state: &AppState,
    media: &MediaRef,
) -> Result<(), ApiError> {
    let (kind, identity) = match media.kind {
        MediaKind::Movie => (LibraryKind::Radarr, "TMDB"),
        MediaKind::Series => (LibraryKind::Sonarr, "TVDB"),
    };
    if !media.ids.tmdb.is_some_and(|id| id > 0)
        && !media.ids.tvdb.is_some_and(|id| id > 0)
        && !media
            .ids
            .imdb
            .as_deref()
            .is_some_and(|id| !id.trim().is_empty())
    {
        return Err(ApiError::new(
            ErrorCode::Invalid,
            format!("Cannot grab this title without a {identity} ID. Select an identified title and search again."),
        ));
    }
    let manager = state.library_manager(kind).ok_or_else(|| ApiError::new(
        ErrorCode::Unavailable,
        "Cannot grab before adding this title to Library. Configure its Library manager and try again.",
    ))?;
    // Smart Grab submits several candidates concurrently. Serialize lookup/add
    // so a second add cannot overwrite the first title's saved configuration.
    let _guard = state.manual_grab_library_lock.lock().await;
    let tracking_error = |error: CoreError| {
        let message = format!("Cannot track this title in Library; no download was queued. Check Library settings and try again. {}", error.message());
        let api = ApiError::from(error);
        ApiError::new(api.code(), message)
    };
    let item = if let Some(existing) = manager.lookup(media).await.map_err(tracking_error)? {
        existing
    } else {
        let added = manager
            .add(
                media,
                &AddOptions {
                    monitored: Some(false),
                    search_on_add: Some(false),
                    ..AddOptions::default()
                },
            )
            .await
            .map_err(tracking_error)?;
        if let Some(library) = &state.library {
            library.invalidate();
        }
        added
    };
    if item.library_id <= 0
        || media
            .ids
            .tmdb
            .zip(item.tmdb_id)
            .is_some_and(|(expected, actual)| expected != actual)
        || media
            .ids
            .tvdb
            .zip(item.tvdb_id)
            .is_some_and(|(expected, actual)| expected != actual)
    {
        return Err(ApiError::new(ErrorCode::Conflict,
            "Library returned a different title; no download was queued. Check the title IDs in Library and search again."));
    }
    Ok(())
}

fn resolve_intake(
    service: &AcquisitionService,
    body: &CreateAcquisitionRequest,
) -> Result<(Locator, Option<String>), ApiError> {
    if let Some(raw_b64) = body.torrent_base64.as_deref() {
        let trimmed = raw_b64.trim();
        if !trimmed.is_empty() {
            return locator_from_torrent_base64(trimmed, body.torrent_filename.as_deref())
                .map_err(ApiError::from);
        }
        if body.url.trim().is_empty() {
            return Err(ApiError::new(
                ErrorCode::Invalid,
                "Upload a valid .torrent file or paste a link to download.",
            ));
        }
    }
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
    Ok((locator, None))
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
    Ok(Json(hydrated_dto(&state, &after).await?))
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
    Ok(Json(hydrated_dto(&state, &after).await?))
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
    Ok(Json(hydrated_dto(&state, &after).await?))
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
    Ok(Json(hydrated_dto(&state, &after).await?))
}

/// Retries one file's placement/import without resubmitting the shared transfer.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RetryFileImportRequest {
    pub name: String,
}

pub async fn retry_file_import(
    State(state): State<AppState>,
    ApiPath(id): ApiPath<String>,
    ApiJson(body): ApiJson<RetryFileImportRequest>,
) -> Result<Json<AcquisitionDto>, ApiError> {
    if body.name.is_empty() || body.name.len() > 4096 || body.name.contains('\0') {
        return Err(ApiError::new(
            ErrorCode::Invalid,
            "Invalid acquisition file name.",
        ));
    }
    let service = state.acquisitions()?;
    let id = id_of(&id)?;
    let after = service
        .supervisor()
        .retry_file_import(&id, &body.name)
        .await?;
    Ok(Json(hydrated_dto(&state, &after).await?))
}

#[cfg(test)]
mod file_retry_request_tests {
    use super::RetryFileImportRequest;

    #[test]
    fn retry_names_one_file_and_rejects_unknown_fields() {
        let parsed = serde_json::from_value::<RetryFileImportRequest>(serde_json::json!({
            "name": "Season 01/S01E01.mkv"
        }));
        assert!(parsed.is_ok());
        assert!(serde_json::from_value::<RetryFileImportRequest>(serde_json::json!({})).is_err());
        assert!(
            serde_json::from_value::<RetryFileImportRequest>(serde_json::json!({
                "name": "S01E01.mkv", "redownload": true
            }))
            .is_err()
        );
    }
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
    Ok(Json(hydrated_dto(&state, &after).await?))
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

        // Uploaded `.torrent` request with empty `url` deserializes cleanly.
        let torrent_req: CreateAcquisitionRequest = serde_json::from_value(serde_json::json!({
            "url": "",
            "torrent_base64": "ZDQ6aW5mb2Q2Omxlbmd0aGkxMjNlNDpuYW1lNDp0ZXN0ZWU=",
            "torrent_filename": "Ubuntu.torrent"
        }))
        .unwrap();
        assert_eq!(
            torrent_req.torrent_filename.as_deref(),
            Some("Ubuntu.torrent")
        );
        let (loc, title) = locator_from_torrent_base64(
            torrent_req.torrent_base64.as_deref().unwrap(),
            torrent_req.torrent_filename.as_deref(),
        )
        .unwrap();
        assert_eq!(title.as_deref(), Some("test"));
        assert_eq!(
            loc.info_hash().map(|h| h.as_str()),
            Some("6eaf2d89d7a8e1ea1c640340f6b49e9126cc3df1")
        );
    }
}
