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
        AcquisitionDto, AcquisitionEvaluationDto, AcquisitionListQuery, AcquisitionPage,
        BatchAction, BatchItemError, BatchItemResult, BatchRequest, BatchResponse,
        CreateAcquisitionRequest, ResolveEvaluationRequest, TorrentActionResponseDto,
        TorrentInspectDto, TorrentPeerDto,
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
        initial_files: Vec::new(),
        selected_files: body.selected_files.unwrap_or_default(),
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

/// Evaluates an acquisition's placement plan and compares any existing target
/// files against the incoming downloaded files and quality profile.
pub async fn evaluate(
    State(state): State<AppState>,
    ApiPath(id): ApiPath<String>,
) -> Result<Json<AcquisitionEvaluationDto>, ApiError> {
    let acquisition = state.acquisitions()?.get(&id_of(&id)?).await?;
    let placement = state.placement()?;
    let catalog = state
        .embedded_library
        .as_deref()
        .map(|repo| repo as &dyn flasharr_core::app::embedded_arr::EmbeddedCatalogStore);
    let eval = flasharr_core::app::import::evaluate::evaluate_acquisition(
        &acquisition,
        placement,
        catalog,
    )
    .await?;
    Ok(Json(AcquisitionEvaluationDto::from(eval)))
}

/// Persists per-file conflict resolution decisions (`overwrite` or `skip`) and
/// resumes placement without re-downloading.
pub async fn resolve_evaluation(
    State(state): State<AppState>,
    ApiPath(id): ApiPath<String>,
    ApiJson(body): ApiJson<ResolveEvaluationRequest>,
) -> Result<Json<AcquisitionDto>, ApiError> {
    if body.decisions.is_empty() {
        return Err(ApiError::new(
            ErrorCode::Invalid,
            "Provide at least one conflict resolution decision.",
        ));
    }
    let mut decisions = std::collections::BTreeMap::new();
    for item in body.decisions {
        let name = item.file_name.trim().to_owned();
        if name.is_empty() || name.len() > 4096 || name.contains('\0') {
            return Err(ApiError::new(
                ErrorCode::Invalid,
                "Invalid acquisition file name.",
            ));
        }
        let action: flasharr_core::domain::plan::ConflictResolution = item.action.into();
        if let Some(prev) = decisions.insert(name.clone(), action) {
            if prev != action {
                return Err(ApiError::new(
                    ErrorCode::Invalid,
                    format!("Conflicting decisions provided for file '{name}'."),
                ));
            }
        }
    }
    let service = state.acquisitions()?;
    let id = id_of(&id)?;
    let before = service.get(&id).await?;
    let after = service
        .resolve_conflicts(&id, decisions)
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

async fn require_torrent_acquisition(
    state: &AppState,
    raw_id: &str,
) -> Result<
    (
        flasharr_core::domain::acquisition::Acquisition,
        std::sync::Arc<flasharr_engine::Engine>,
    ),
    ApiError,
> {
    let id = id_of(raw_id)?;
    let acq = state.acquisitions()?.get(&id).await?;
    if !matches!(acq.locator, Locator::Torrent { .. }) {
        return Err(ApiError::conflict(
            "Torrent controls are only available for BitTorrent downloads.",
            serde_json::json!({ "kind": "not_torrent" }),
        ));
    }
    let engine = state.engine.clone().ok_or_else(|| {
        ApiError::new(
            ErrorCode::Unavailable,
            "Download engine is not available.",
        )
    })?;
    Ok((acq, engine))
}

fn torrent_dto_from_snapshot(
    acquisition_id: &str,
    snap: flasharr_engine::TorrentInspectSnapshot,
    seeding: bool,
) -> TorrentInspectDto {
    let ratio = if snap.total_bytes > 0 {
        snap.uploaded_bytes as f64 / snap.total_bytes as f64
    } else {
        0.0
    };
    let peers = snap
        .peers
        .into_iter()
        .map(|p| TorrentPeerDto {
            addr: p.addr,
            state: p.state,
            conn_kind: p.conn_kind,
            client_name: p.client_name,
            incoming: p.incoming,
            fetched_bytes: p.fetched_bytes,
            uploaded_bytes: p.uploaded_bytes,
            errors: p.errors,
        })
        .collect();
    TorrentInspectDto {
        acquisition_id: acquisition_id.to_owned(),
        info_hash: Some(snap.info_hash),
        state: snap.state,
        is_private: snap.is_private,
        seeding,
        listen_port: snap.listen_port,
        piece_length: snap.piece_length,
        total_pieces: snap.total_pieces,
        downloaded_pieces: snap.downloaded_pieces,
        downloaded_bytes: snap.downloaded_bytes,
        uploaded_bytes: snap.uploaded_bytes,
        total_bytes: snap.total_bytes,
        ratio,
        download_speed_bps: snap.download_speed_bps,
        upload_speed_bps: snap.upload_speed_bps,
        peers_live: snap.peers_live,
        peers_seeders: snap.peers_seeders,
        peers_connecting: snap.peers_connecting,
        peers_queued: snap.peers_queued,
        peers_dead: snap.peers_dead,
        peers_seen: snap.peers_seen,
        peers_live_tcp: snap.peers_live_tcp,
        peers_live_utp: snap.peers_live_utp,
        trackers: snap.trackers,
        peers,
    }
}

async fn external_qbit_for(
    state: &AppState,
    acq: &flasharr_core::domain::acquisition::Acquisition,
) -> Option<(
    std::sync::Arc<flasharr_providers::qbittorrent::client::QBitClient>,
    String,
)> {
    let step = acq.plan.current()?;
    let flasharr_core::domain::plan::Executor::External { client } = &step.executor else {
        return None;
    };
    let hash = step.remote_id.clone()?;
    let registry = state.config.as_ref()?.registry.clone();
    let qbit = flasharr_providers::qbittorrent::client_for(&registry, client)?;
    Some((qbit, hash))
}

fn map_qbit_peers(
    peers_raw: Option<flasharr_providers::qbittorrent::models::PeersData>,
) -> (Vec<TorrentPeerDto>, u32, u32) {
    let mut peers = Vec::new();
    let mut peers_live_tcp: u32 = 0;
    let mut peers_live_utp: u32 = 0;
    if let Some(data) = peers_raw {
        for (addr, peer) in data.peers {
            let conn = peer.connection.trim();
            let conn_kind = if conn.to_ascii_lowercase().contains("utp") {
                peers_live_utp = peers_live_utp.saturating_add(1);
                "utp".to_owned()
            } else {
                peers_live_tcp = peers_live_tcp.saturating_add(1);
                "tcp".to_owned()
            };
            peers.push(TorrentPeerDto {
                addr,
                state: peer.flags_desc,
                conn_kind: Some(conn_kind),
                client_name: (!peer.client.trim().is_empty()).then_some(peer.client),
                incoming: peer.flags.contains('I'),
                fetched_bytes: u64::try_from(peer.downloaded.max(0)).unwrap_or(0),
                uploaded_bytes: u64::try_from(peer.uploaded.max(0)).unwrap_or(0),
                errors: 0,
            });
        }
    }
    (peers, peers_live_tcp, peers_live_utp)
}

async fn qbit_inspect_dto(
    acquisition_id: &str,
    qbit: &flasharr_providers::qbittorrent::client::QBitClient,
    hash: &str,
) -> Result<TorrentInspectDto, ApiError> {
    let info = qbit.torrent_info(hash).await?;
    let props = qbit.torrent_properties(hash).await.ok();
    let trackers = qbit
        .torrent_trackers(hash)
        .await
        .unwrap_or_default()
        .into_iter()
        .filter(|tr| !tr.url.starts_with("**"))
        .map(|tr| flasharr_providers::qbittorrent::models::redact_tracker_url(&tr.url))
        .collect();
    let (peers, peers_live_tcp, peers_live_utp) =
        map_qbit_peers(qbit.torrent_peers(hash, 0).await.ok());

    let state_word = info.state.trim().to_ascii_lowercase();
    let seeding = matches!(
        state_word.as_str(),
        "uploading" | "stalledup" | "forcedup" | "queuedup" | "checkingup"
    );
    let total_bytes = u64::try_from(info.size.max(0)).unwrap_or(0);
    let left_bytes = u64::try_from(info.amount_left.max(0)).unwrap_or(0);
    let downloaded_bytes = total_bytes.saturating_sub(left_bytes).min(total_bytes);
    let uploaded_bytes = props
        .as_ref()
        .map(|p| u64::try_from(p.total_uploaded.max(0)).unwrap_or(0))
        .unwrap_or(0);
    let ratio = props
        .as_ref()
        .map(|p| p.share_ratio)
        .filter(|r| r.is_finite() && *r >= 0.0)
        .unwrap_or_else(|| {
            if total_bytes > 0 {
                uploaded_bytes as f64 / total_bytes as f64
            } else {
                0.0
            }
        });

    Ok(TorrentInspectDto {
        acquisition_id: acquisition_id.to_owned(),
        info_hash: Some(info.hash),
        state: info.state,
        is_private: props.as_ref().is_some_and(|p| p.is_private),
        seeding,
        listen_port: None,
        piece_length: props
            .as_ref()
            .map(|p| u64::try_from(p.piece_size.max(0)).unwrap_or(0))
            .unwrap_or(0),
        total_pieces: props
            .as_ref()
            .map(|p| u32::try_from(p.pieces_num.max(0)).unwrap_or(u32::MAX))
            .unwrap_or(0),
        downloaded_pieces: props
            .as_ref()
            .map(|p| u64::try_from(p.pieces_have.max(0)).unwrap_or(0))
            .unwrap_or(0),
        downloaded_bytes,
        uploaded_bytes,
        total_bytes,
        ratio,
        download_speed_bps: u64::try_from(info.dlspeed.max(0)).unwrap_or(0),
        upload_speed_bps: u64::try_from(info.upspeed.max(0)).unwrap_or(0),
        peers_live: u32::try_from(peers.len()).unwrap_or(u32::MAX),
        peers_seeders: u32::try_from(info.num_seeds.max(0)).unwrap_or(u32::MAX),
        peers_connecting: 0,
        peers_queued: 0,
        peers_dead: 0,
        peers_seen: u32::try_from((info.num_seeds + info.num_leechs).max(0)).unwrap_or(u32::MAX),
        peers_live_tcp,
        peers_live_utp,
        trackers,
        peers,
    })
}

/// Returns live swarm, peer, tracker, and piece telemetry for a torrent acquisition.
pub async fn torrent_info(
    State(state): State<AppState>,
    ApiPath(id): ApiPath<String>,
) -> Result<Json<TorrentInspectDto>, ApiError> {
    let id_parsed = id_of(&id)?;
    let acq = state.acquisitions()?.get(&id_parsed).await?;
    if !matches!(acq.locator, Locator::Torrent { .. }) {
        return Err(ApiError::conflict(
            "Torrent controls are only available for BitTorrent downloads.",
            serde_json::json!({ "kind": "not_torrent" }),
        ));
    }
    if let Some((qbit, hash)) = external_qbit_for(&state, &acq).await {
        let dto = qbit_inspect_dto(acq.id.as_str(), &qbit, &hash).await?;
        return Ok(Json(dto));
    }
    let (acq, engine) = require_torrent_acquisition(&state, &id).await?;
    let dto = if let Some((snap, seeding)) = engine.inspect_torrent(acq.id.as_str(), Some(&acq.locator))
    {
        torrent_dto_from_snapshot(acq.id.as_str(), snap, seeding)
    } else {
        TorrentInspectDto {
            acquisition_id: acq.id.as_str().to_owned(),
            info_hash: acq.locator.info_hash().map(|h| h.as_str().to_owned()),
            state: "inactive".to_owned(),
            is_private: false,
            seeding: false,
            listen_port: None,
            piece_length: 0,
            total_pieces: 0,
            downloaded_pieces: 0,
            downloaded_bytes: acq.progress.as_ref().map_or(0, |p| p.done_bytes),
            uploaded_bytes: 0,
            total_bytes: acq
                .progress
                .as_ref()
                .and_then(|p| p.total_bytes)
                .unwrap_or(0),
            ratio: 0.0,
            download_speed_bps: 0,
            upload_speed_bps: 0,
            peers_live: 0,
            peers_seeders: 0,
            peers_connecting: 0,
            peers_queued: 0,
            peers_dead: 0,
            peers_seen: 0,
            peers_live_tcp: 0,
            peers_live_utp: 0,
            trackers: Vec::new(),
            peers: Vec::new(),
        }
    };
    Ok(Json(dto))
}

/// Forces an immediate tracker re-announce for a live torrent acquisition.
pub async fn torrent_reannounce(
    State(state): State<AppState>,
    ApiPath(id): ApiPath<String>,
) -> Result<Json<TorrentActionResponseDto>, ApiError> {
    let id_parsed = id_of(&id)?;
    let acq = state.acquisitions()?.get(&id_parsed).await?;
    if !matches!(acq.locator, Locator::Torrent { .. }) {
        return Err(ApiError::conflict(
            "Torrent controls are only available for BitTorrent downloads.",
            serde_json::json!({ "kind": "not_torrent" }),
        ));
    }
    if let Some((qbit, hash)) = external_qbit_for(&state, &acq).await {
        qbit.reannounce(&hash)
            .await
            .map_err(|err| action_error(err, acq.state))?;
        let dto = qbit_inspect_dto(acq.id.as_str(), &qbit, &hash).await.ok();
        return Ok(Json(TorrentActionResponseDto {
            ok: true,
            action: "reannounce".to_owned(),
            message: "Re-announced to tracker(s) via qBittorrent.".to_owned(),
            torrent: dto,
        }));
    }
    let (acq, engine) = require_torrent_acquisition(&state, &id).await?;
    let (snap, seeding) = engine
        .reannounce_torrent(acq.id.as_str(), Some(&acq.locator))
        .await
        .map_err(|err| action_error(err, acq.state))?;
    Ok(Json(TorrentActionResponseDto {
        ok: true,
        action: "reannounce".to_owned(),
        message: "Re-announced to tracker(s).".to_owned(),
        torrent: Some(torrent_dto_from_snapshot(acq.id.as_str(), snap, seeding)),
    }))
}

/// Detaches a torrent (preserving files on disk) and re-queues it for SHA-1 recheck.
pub async fn torrent_recheck(
    State(state): State<AppState>,
    ApiPath(id): ApiPath<String>,
) -> Result<Json<TorrentActionResponseDto>, ApiError> {
    let id_parsed = id_of(&id)?;
    let acq = state.acquisitions()?.get(&id_parsed).await?;
    if !matches!(acq.locator, Locator::Torrent { .. }) {
        return Err(ApiError::conflict(
            "Torrent controls are only available for BitTorrent downloads.",
            serde_json::json!({ "kind": "not_torrent" }),
        ));
    }
    if let Some((qbit, hash)) = external_qbit_for(&state, &acq).await {
        qbit.recheck(&hash)
            .await
            .map_err(|err| action_error(err, acq.state))?;
        return Ok(Json(TorrentActionResponseDto {
            ok: true,
            action: "recheck".to_owned(),
            message: "Queued full file integrity recheck in qBittorrent.".to_owned(),
            torrent: None,
        }));
    }
    let (acq, engine) = require_torrent_acquisition(&state, &id).await?;
    engine
        .recheck_torrent(acq.id.as_str(), Some(&acq.locator))
        .await
        .map_err(|err| action_error(err, acq.state))?;
    Ok(Json(TorrentActionResponseDto {
        ok: true,
        action: "recheck".to_owned(),
        message: "Queued full file integrity recheck.".to_owned(),
        torrent: None,
    }))
}

/// Stops post-completion seeding immediately for a torrent acquisition.
pub async fn torrent_stop_seeding(
    State(state): State<AppState>,
    ApiPath(id): ApiPath<String>,
) -> Result<Json<TorrentActionResponseDto>, ApiError> {
    let id_parsed = id_of(&id)?;
    let acq = state.acquisitions()?.get(&id_parsed).await?;
    if !matches!(acq.locator, Locator::Torrent { .. }) {
        return Err(ApiError::conflict(
            "Torrent controls are only available for BitTorrent downloads.",
            serde_json::json!({ "kind": "not_torrent" }),
        ));
    }
    if let Some((qbit, hash)) = external_qbit_for(&state, &acq).await {
        qbit.pause(&hash)
            .await
            .map_err(|err| action_error(err, acq.state))?;
        return Ok(Json(TorrentActionResponseDto {
            ok: true,
            action: "stop_seeding".to_owned(),
            message: "Seeding paused in qBittorrent.".to_owned(),
            torrent: None,
        }));
    }
    let (acq, engine) = require_torrent_acquisition(&state, &id).await?;
    let stopped = engine
        .stop_seeding_torrent(acq.id.as_str())
        .await
        .map_err(|err| action_error(err, acq.state))?;
    let message = if stopped {
        "Seeding stopped.".to_owned()
    } else {
        "This torrent is not currently seeding.".to_owned()
    };
    Ok(Json(TorrentActionResponseDto {
        ok: stopped,
        action: "stop_seeding".to_owned(),
        message,
        torrent: None,
    }))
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
