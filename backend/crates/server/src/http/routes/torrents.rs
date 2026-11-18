//! `GET /api/torrents`: the M6 torrent manager list, detail, actions and
//! inspector sub-resources.
//!
//! The handlers compose the provider mirrors into the core query engine —
//! no port, no store writes, no qBittorrent calls on the list path.

use std::collections::HashMap;
use std::sync::Arc;

use axum::{extract::State, Json};
use flasharr_core::app::torrents::Query as TorrentQuery;
use flasharr_providers::qbittorrent::{
    client::{AddOptions, AddOutcome, QBitClient},
    sync::QBitSync,
};

use crate::http::{
    dto::torrents::{
        ActionRequest, ActionResponse, AddRequest, AddResponse, ErrorItem, FacetsDto, FileDto,
        InstanceDto, InstanceHealthInfo, PeerDto, TorrentDetailResponse, TorrentListQuery,
        TorrentListResponse, TorrentRowDto, TrackerDto,
    },
    error::{ApiError, ErrorCode},
    extract::{ApiJson, ApiPath, ApiQuery},
    state::AppState,
};

/// Body of `GET /api/torrents`.
pub async fn list(
    State(state): State<AppState>,
    ApiQuery(query): ApiQuery<TorrentListQuery>,
) -> Result<Json<TorrentListResponse>, ApiError> {
    let (filter, sort, offset, limit) = query
        .into_query()
        .map_err(|message| ApiError::bad_request(message))?;

    let mut all_rows = Vec::new();
    let mut instance_health: HashMap<String, InstanceHealthInfo> = HashMap::new();

    for sync in state.torrent_syncs() {
        all_rows.extend(sync.torrent_rows().await);
        let id = sync.client_id().await.to_string();
        let transfer = sync.transfer_info().await;
        instance_health.insert(
            id,
            InstanceHealthInfo {
                healthy: transfer.is_some(),
                message: if transfer.is_some() {
                    String::new()
                } else {
                    "Not connected".to_owned()
                },
                dl_speed: transfer.as_ref().map(|t| t.dl_info_speed).unwrap_or(0),
                ul_speed: transfer.as_ref().map(|t| t.up_info_speed).unwrap_or(0),
                connection_status: transfer
                    .as_ref()
                    .map(|t| t.connection_status.clone())
                    .unwrap_or_default(),
            },
        );
    }

    let query = TorrentQuery {
        filter,
        sort,
        window: flasharr_core::app::torrents::Window { offset, limit },
    };
    let (page, facets, total) = query.apply(all_rows.into_iter());
    let facets_dto = FacetsDto::from_core(facets, &instance_health);

    Ok(Json(TorrentListResponse {
        items: page.into_iter().map(TorrentRowDto::from).collect(),
        total,
        facets: facets_dto,
    }))
}

/// Body of `GET /api/torrents/:instance/:hash`.
pub async fn detail(
    State(state): State<AppState>,
    ApiPath((instance, hash)): ApiPath<(String, String)>,
) -> Result<Json<TorrentDetailResponse>, ApiError> {
    let sync = find_sync(&state, &instance).await?;
    let row = sync
        .torrent_rows()
        .await
        .into_iter()
        .find(|row| row.hash == hash)
        .ok_or_else(|| ApiError::not_found("That torrent is not on this instance."))?;
    Ok(Json(TorrentDetailResponse {
        torrent: TorrentRowDto::from(row),
    }))
}

/// Body of `GET /api/torrents/:instance/:hash/files`.
pub async fn files(
    State(state): State<AppState>,
    ApiPath((instance, hash)): ApiPath<(String, String)>,
) -> Result<Json<Vec<FileDto>>, ApiError> {
    let client = find_client(&state, &instance).await?;
    let files = client.torrent_files(&hash).await?;
    Ok(Json(
        files
            .into_iter()
            .map(|file| FileDto {
                index: file.index,
                name: file.name,
                size: file.size,
                progress: file.progress,
                priority: file.priority,
                availability: file.availability,
            })
            .collect(),
    ))
}

/// Body of `GET /api/torrents/:instance/:hash/trackers`.
pub async fn trackers(
    State(state): State<AppState>,
    ApiPath((instance, hash)): ApiPath<(String, String)>,
) -> Result<Json<Vec<TrackerDto>>, ApiError> {
    let client = find_client(&state, &instance).await?;
    let trackers = client.torrent_trackers(&hash).await?;
    Ok(Json(
        trackers
            .into_iter()
            .map(|tracker| TrackerDto {
                url: tracker.url,
                status: tracker.status,
                msg: tracker.msg,
                tier: tracker.tier,
                num_peers: tracker.num_peers,
                num_seeds: tracker.num_seeds,
                num_leeches: tracker.num_leeches,
                num_downloaded: tracker.num_downloaded,
            })
            .collect(),
    ))
}

/// Body of `GET /api/torrents/:instance/:hash/peers`.
pub async fn peers(
    State(state): State<AppState>,
    ApiPath((instance, hash)): ApiPath<(String, String)>,
) -> Result<Json<Vec<PeerDto>>, ApiError> {
    let client = find_client(&state, &instance).await?;
    let data = client.torrent_peers(&hash, 0).await?;
    Ok(Json(
        data.peers
            .into_values()
            .map(|peer| PeerDto {
                ip: peer.ip,
                port: peer.port,
                country: peer.country,
                country_code: peer.country_code,
                client: peer.client,
                progress: peer.progress,
                dl_speed: peer.dl_speed,
                up_speed: peer.up_speed,
                downloaded: peer.downloaded,
                uploaded: peer.uploaded,
                relevance: peer.relevance,
                flags: peer.flags,
            })
            .collect(),
    ))
}

/// Body of `POST /api/torrents/actions`.
///
/// The selection is either an explicit hash list or a filter resolved on the
/// server at call time, so "everything matching this filter" never needs every
/// row loaded in the browser.
pub async fn actions(
    State(state): State<AppState>,
    ApiJson(request): ApiJson<ActionRequest>,
) -> Result<Json<ActionResponse>, ApiError> {
    let hashes = match (request.hashes, request.filter) {
        (Some(hashes), _) => hashes,
        (None, Some(filter_query)) => {
            let (filter, sort, _, _) = filter_query
                .into_query()
                .map_err(|message| ApiError::bad_request(message))?;
            let query = TorrentQuery {
                filter,
                sort,
                window: flasharr_core::app::torrents::Window {
                    offset: 0,
                    limit: flasharr_core::app::torrents::MAX_LIMIT,
                },
            };
            let mut all_rows = Vec::new();
            for sync in state.torrent_syncs() {
                all_rows.extend(sync.torrent_rows().await);
            }
            let (page, _, _) = query.apply(all_rows.into_iter());
            page.iter()
                .map(|row| format!("{}:{}", row.instance_id.as_str(), row.hash))
                .collect()
        }
        (None, None) => {
            return Err(ApiError::bad_request(
                "Give either a hash list or a filter.",
            ))
        }
    };

    let mut applied = 0usize;
    let skipped = Vec::new();
    let mut errors = Vec::new();

    for qualified in &hashes {
        let Some((instance_id, hash)) = qualified.split_once(':') else {
            errors.push(ErrorItem {
                hash: qualified.clone(),
                code: "bad_request".into(),
                message: "A hash must be written as instance:hash.".into(),
            });
            continue;
        };

        let client = match find_client(&state, instance_id).await {
            Ok(client) => client,
            Err(_) => {
                errors.push(ErrorItem {
                    hash: hash.to_owned(),
                    code: "instance_unreachable".into(),
                    message: format!("No qBittorrent instance named {instance_id}."),
                });
                continue;
            }
        };

        let result = match request.action.as_str() {
            "pause" => client.pause(hash).await,
            "resume" => client.resume(hash).await,
            "delete" => {
                client
                    .delete(hash, request.delete_files.unwrap_or(false))
                    .await
            }
            "recheck" => client.recheck(hash).await,
            "set_category" => {
                client
                    .set_category(hash, request.category.as_deref().unwrap_or(""))
                    .await
            }
            "set_tags" => {
                let tags = request.tags.as_ref().map_or_else(String::new, |tags| tags.join(","));
                client.add_tags(hash, &tags).await
            }
            other => {
                errors.push(ErrorItem {
                    hash: hash.to_owned(),
                    code: "bad_request".into(),
                    message: format!("Unknown action {other}."),
                });
                continue;
            }
        };

        match result {
            Ok(()) => applied += 1,
            Err(error) => errors.push(ErrorItem {
                hash: hash.to_owned(),
                code: format!("{:?}", error.class()).to_lowercase(),
                message: error.to_string(),
            }),
        }
    }

    // Ask every instance for a sync now, so the change shows without waiting a
    // poll interval.
    for sync in state.torrent_syncs() {
        sync.poke();
    }

    Ok(Json(ActionResponse {
        applied,
        skipped,
        errors,
    }))
}

/// Body of `POST /api/torrents`: adds a torrent by magnet.
pub async fn add(
    State(state): State<AppState>,
    ApiJson(request): ApiJson<AddRequest>,
) -> Result<Json<AddResponse>, ApiError> {
    let client = match request.instance.as_deref() {
        Some(instance) => find_client(&state, instance).await?,
        None => state
            .torrent_syncs()
            .first()
            .map(|sync| sync.client())
            .ok_or_else(|| {
                ApiError::new(
                    ErrorCode::Unavailable,
                    "No qBittorrent instance is configured.",
                )
            })?,
    };

    let options = AddOptions {
        tags: request.tags,
        category: request.category,
        save_path: request.save_path,
    };

    match client.add_by_url(&request.magnet, &options).await? {
        AddOutcome::Added => {
            for sync in state.torrent_syncs() {
                sync.poke();
            }
            Ok(Json(AddResponse {
                hash: magnet_info_hash(&request.magnet),
                // qBittorrent's add call returns no name; the row arrives on
                // the next sync.
                name: String::new(),
            }))
        }
        AddOutcome::Duplicate => Err(ApiError::conflict(
            "That torrent is already in qBittorrent.",
            serde_json::json!({ "hash": magnet_info_hash(&request.magnet) }),
        )),
    }
}

/// Body of `GET /api/torrents/instances`.
pub async fn instances(State(state): State<AppState>) -> Result<Json<Vec<InstanceDto>>, ApiError> {
    let mut result = Vec::new();
    for sync in state.torrent_syncs() {
        let transfer = sync.transfer_info().await;
        let id = sync.client_id().await.to_string();
        result.push(InstanceDto {
            id: id.clone(),
            // The plugin instance's own name is not carried on the sync task;
            // the id is what the UI keys on, so it stands in until settings
            // expose a display name.
            name: id,
            healthy: transfer.is_some(),
            message: if transfer.is_some() {
                String::new()
            } else {
                "Not connected".to_owned()
            },
            dl_speed: transfer.as_ref().map(|t| t.dl_info_speed).unwrap_or(0),
            ul_speed: transfer.as_ref().map(|t| t.up_info_speed).unwrap_or(0),
            connection_status: transfer
                .as_ref()
                .map(|t| t.connection_status.clone())
                .unwrap_or_default(),
        });
    }
    Ok(Json(result))
}

// ---- helpers ---------------------------------------------------------------

/// The v1 info hash of a magnet URI, or an empty string when it has none.
fn magnet_info_hash(magnet: &str) -> String {
    flasharr_core::domain::info_hash::InfoHash::from_magnet(magnet)
        .map(|hash| hash.as_str().to_owned())
        .unwrap_or_default()
}

/// The sync task of one instance, by its id.
async fn find_sync(state: &AppState, instance: &str) -> Result<Arc<QBitSync>, ApiError> {
    for sync in state.torrent_syncs() {
        if sync.client_id().await.as_str() == instance {
            return Ok(sync);
        }
    }
    Err(ApiError::not_found(format!(
        "No qBittorrent instance named {instance}."
    )))
}

/// The HTTP client of one instance, by its id.
async fn find_client(state: &AppState, instance: &str) -> Result<QBitClient, ApiError> {
    Ok(find_sync(state, instance).await?.client())
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::{Method, StatusCode};

    use crate::http::routes::testing::call;

    #[tokio::test]
    async fn every_torrent_route_needs_a_session() {
        for path in [
            "/api/torrents",
            "/api/torrents/instances",
            "/api/torrents/x/x",
            "/api/torrents/x/x/files",
            "/api/torrents/x/x/trackers",
            "/api/torrents/x/x/peers",
        ] {
            let (status, _) = call(Method::GET, path).await;
            assert_eq!(status, StatusCode::UNAUTHORIZED, "{path}");
        }
    }

    #[test]
    fn a_magnet_info_hash_is_extracted_case_insensitively() {
        let magnet = "magnet:?xt=urn:BTIH:MFRGGZDFMZTWQ2LKNNWG23TPOBYXE43U&dn=test";
        assert_eq!(
            magnet_info_hash(magnet),
            "6162636465666768696a6b6c6d6e6f7071727374"
        );
        assert_eq!(magnet_info_hash("magnet:?dn=no-hash"), "");
        assert_eq!(magnet_info_hash("not a magnet"), "");
    }
}
