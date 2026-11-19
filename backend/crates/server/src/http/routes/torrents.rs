//! `GET /api/torrents`: the M6 torrent manager list, detail, actions and
//! inspector sub-resources.
//!
//! The handlers compose the provider mirrors into the core query engine —
//! no port, no store writes, no qBittorrent calls on the list path.

use std::collections::HashMap;
use std::sync::Arc;

use axum::{extract::State, Json};
use flasharr_core::app::torrents::Query as TorrentQuery;
use flasharr_core::domain::ErrorClass;
use flasharr_providers::qbittorrent::{
    client::{AddOptions, AddOutcome, QBitClient},
    sync::QBitSync,
};

use crate::http::{
    dto::torrents::{
        ActionRequest, ActionResponse, AddRequest, AddResponse, ErrorItem, FacetsDto, InstanceDto,
        InstanceHealthInfo, PeerDto, SkippedItem, TorrentDetailResponse, TorrentFileDto,
        TorrentListQuery, TorrentListResponse, TorrentRowDto, TrackerDto,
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
    let (filter, sort, offset, limit) = query.into_query().map_err(ApiError::bad_request)?;

    let all_rows = collect_rows(&state).await;
    let mut instance_health: HashMap<String, InstanceHealthInfo> = HashMap::new();

    for sync in state.torrent_syncs() {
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
) -> Result<Json<Vec<TorrentFileDto>>, ApiError> {
    let client = find_client(&state, &instance).await?;
    let files = client.torrent_files(&hash).await?;
    Ok(Json(
        files
            .into_iter()
            .map(|file| TorrentFileDto {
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

/// One selected torrent, with the state and tags last seen for it.
struct Selected {
    instance_id: String,
    hash: String,
    state: String,
    tags: Vec<String>,
}

/// Body of `POST /api/torrents/actions`.
///
/// The selection is either an explicit hash list or a filter resolved on the
/// server at call time over every matching row, so "everything matching this
/// filter" never needs every row loaded in the browser and is never capped by
/// the page size. Rows whose state does not permit the action are skipped and
/// reported, not errored (spec section 7).
pub async fn actions(
    State(state): State<AppState>,
    ApiJson(request): ApiJson<ActionRequest>,
) -> Result<Json<ActionResponse>, ApiError> {
    let all_rows = collect_rows(&state).await;
    let mut selected: Vec<Selected> = Vec::new();
    let mut skipped = Vec::new();
    let mut errors = Vec::new();

    match (request.hashes, request.filter) {
        (Some(hashes), _) => {
            for qualified in hashes {
                // Instance ids are plugin-qualified (`qbittorrent:<id>`) and
                // contain a colon. Info hashes never do, so the split point is
                // the last colon — `split_once` (first colon) would misparse
                // `qbittorrent:578934c1…:a44881b…` as instance `qbittorrent`
                // and hash `578934c1…:a44881b…`, which is never a real row.
                let Some((instance_id, hash)) = qualified.rsplit_once(':') else {
                    errors.push(ErrorItem {
                        hash: qualified.clone(),
                        code: "bad_request".into(),
                        message: "A hash must be written as instance:hash.".into(),
                    });
                    continue;
                };
                if let Some(row) = all_rows
                    .iter()
                    .find(|row| row.instance_id.as_str() == instance_id && row.hash == hash)
                {
                    selected.push(Selected {
                        instance_id: instance_id.to_owned(),
                        hash: hash.to_owned(),
                        state: row.state.clone(),
                        tags: row.tags.clone(),
                    });
                    continue;
                }
                // The mirror has not seen this row yet: ask qBittorrent.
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
                match client.torrent_info(hash).await {
                    Ok(torrent) => selected.push(Selected {
                        instance_id: instance_id.to_owned(),
                        hash: hash.to_owned(),
                        state: torrent.state,
                        tags: split_tags(&torrent.tags),
                    }),
                    Err(error) if matches!(error.class(), ErrorClass::NotFound) => {
                        skipped.push(SkippedItem {
                            hash: hash.to_owned(),
                            reason: "not_found".into(),
                        });
                    }
                    Err(error) => errors.push(ErrorItem {
                        hash: hash.to_owned(),
                        code: format!("{:?}", error.class()).to_lowercase(),
                        message: error.to_string(),
                    }),
                }
            }
        }
        (None, Some(filter_query)) => {
            let (filter, _, _, _) = filter_query.into_query().map_err(ApiError::bad_request)?;
            selected.extend(
                all_rows
                    .iter()
                    .filter(|row| filter.matches(row))
                    .map(|row| Selected {
                        instance_id: row.instance_id.as_str().to_owned(),
                        hash: row.hash.clone(),
                        state: row.state.clone(),
                        tags: row.tags.clone(),
                    }),
            );
        }
        (None, None) => {
            return Err(ApiError::bad_request(
                "Give either a hash list or a filter.",
            ))
        }
    }

    let mut applied = 0usize;
    for pick in &selected {
        if let Some(reason) = prune_reason(&request.action, &pick.state) {
            skipped.push(SkippedItem {
                hash: pick.hash.clone(),
                reason: reason.to_owned(),
            });
            continue;
        }
        let client = match find_client(&state, &pick.instance_id).await {
            Ok(client) => client,
            Err(_) => {
                errors.push(ErrorItem {
                    hash: pick.hash.clone(),
                    code: "instance_unreachable".into(),
                    message: format!("No qBittorrent instance named {}.", pick.instance_id),
                });
                continue;
            }
        };
        let result = match request.action.as_str() {
            "pause" => client.pause(&pick.hash).await,
            "resume" => client.resume(&pick.hash).await,
            "delete" => {
                client
                    .delete(&pick.hash, request.delete_files.unwrap_or(false))
                    .await
            }
            "recheck" => client.recheck(&pick.hash).await,
            "set_category" => {
                client
                    .set_category(&pick.hash, request.category.as_deref().unwrap_or(""))
                    .await
            }
            "set_tags" => {
                replace_tags(&client, &pick.hash, &pick.tags, request.tags.as_deref()).await
            }
            other => {
                errors.push(ErrorItem {
                    hash: pick.hash.clone(),
                    code: "bad_request".into(),
                    message: format!("Unknown action {other}."),
                });
                continue;
            }
        };
        match result {
            Ok(()) => applied += 1,
            Err(error) => errors.push(ErrorItem {
                hash: pick.hash.clone(),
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
    let names = state.torrent_instance_names();
    let mut result = Vec::new();
    for sync in state.torrent_syncs() {
        let transfer = sync.transfer_info().await;
        let id = sync.client_id().await.to_string();
        let name = names.get(&id).cloned().unwrap_or_else(|| id.clone());
        result.push(InstanceDto {
            id,
            name,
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

/// Every torrent row of every configured instance, from the mirrors.
async fn collect_rows(state: &AppState) -> Vec<flasharr_core::app::torrents::TorrentRow> {
    let mut rows = Vec::new();
    for sync in state.torrent_syncs() {
        rows.extend(sync.torrent_rows().await);
    }
    rows
}

/// qBittorrent's comma-separated tag field as a list.
fn split_tags(tags: &str) -> Vec<String> {
    tags.split(',')
        .map(str::trim)
        .filter(|tag| !tag.is_empty())
        .map(str::to_owned)
        .collect()
}

/// Why a row must not take the action, per the spec's state-prune table.
///
/// An unknown or missing state never prunes: the outcome then comes from
/// qBittorrent itself.
fn prune_reason(action: &str, state: &str) -> Option<&'static str> {
    if state.is_empty() {
        return None;
    }
    match action {
        "pause" => {
            let paused = state.starts_with("paused") || state.starts_with("stopped");
            paused.then_some("wrong_state")
        }
        "resume" => {
            let resumable = state.starts_with("paused")
                || state.starts_with("stopped")
                || state.starts_with("queued")
                || state.starts_with("checking");
            (!resumable).then_some("wrong_state")
        }
        "recheck" => state.starts_with("checking").then_some("wrong_state"),
        _ => None,
    }
}

/// Sets a torrent's tags to exactly the given list (spec: replaces, not
/// appends). An empty list clears every tag.
async fn replace_tags(
    client: &QBitClient,
    hash: &str,
    current: &[String],
    wanted: Option<&[String]>,
) -> Result<(), flasharr_core::domain::CoreError> {
    let wanted: Vec<String> = wanted
        .unwrap_or_default()
        .iter()
        .map(|tag| tag.trim().to_owned())
        .filter(|tag| !tag.is_empty())
        .collect();
    let remove: Vec<&str> = current
        .iter()
        .filter(|tag| !wanted.contains(*tag))
        .map(String::as_str)
        .collect();
    let add: Vec<&str> = wanted
        .iter()
        .filter(|tag| !current.contains(*tag))
        .map(String::as_str)
        .collect();
    if !remove.is_empty() {
        client.remove_tags(hash, &remove.join(",")).await?;
    }
    if !add.is_empty() {
        client.add_tags(hash, &add.join(",")).await?;
    }
    Ok(())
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

    #[test]
    fn qualified_hashes_split_on_the_last_colon() {
        // Instance ids are plugin-qualified and contain a colon, so the
        // split point must be the last colon. Info hashes never contain
        // colons, so `rsplit_once` is unambiguous.
        let q = "qbittorrent:578934c1:a44881b97ce587f4a0c7be3104b4b70c50144a64";
        let (instance, hash) = q.rsplit_once(':').unwrap();
        assert_eq!(instance, "qbittorrent:578934c1");
        assert_eq!(hash, "a44881b97ce587f4a0c7be3104b4b70c50144a64");
        // A bare hash (no instance prefix) has no colon and is rejected by
        // the handler, not silently misparsed.
        assert!("a44881b97ce587f4a0c7be3104b4b70c50144a64"
            .rsplit_once(':')
            .is_none());
    }

    #[test]
    fn state_pruning_follows_the_spec_table() {
        // Pause prunes rows that are already paused or stopped.
        assert_eq!(prune_reason("pause", "pausedDL"), Some("wrong_state"));
        assert_eq!(prune_reason("pause", "stoppedDL"), Some("wrong_state"));
        assert_eq!(prune_reason("pause", "downloading"), None);
        assert_eq!(prune_reason("pause", "uploading"), None);

        // Resume prunes anything that is not paused, queued or checking.
        assert_eq!(prune_reason("resume", "pausedDL"), None);
        assert_eq!(prune_reason("resume", "queuedDL"), None);
        assert_eq!(prune_reason("resume", "checkingUP"), None);
        assert_eq!(prune_reason("resume", "downloading"), Some("wrong_state"));
        assert_eq!(prune_reason("resume", "uploading"), Some("wrong_state"));

        // Recheck prunes rows already checking.
        assert_eq!(prune_reason("recheck", "checkingDL"), Some("wrong_state"));
        assert_eq!(prune_reason("recheck", "downloading"), None);

        // Delete and the set actions never prune; unknown states never prune.
        assert_eq!(prune_reason("delete", "pausedDL"), None);
        assert_eq!(prune_reason("pause", ""), None);
        assert_eq!(prune_reason("pause", "someFutureState"), None);
    }
}
