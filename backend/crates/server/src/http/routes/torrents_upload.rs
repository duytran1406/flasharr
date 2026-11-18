//! File upload for `POST /api/torrents/upload` (spec 15.4).
//!
//! Multipart form: `file` (the .torrent bytes, required), `instance`
//! (optional), `category`, `tags`, `save_path`, `paused`, `skip_checking`,
//! `root_folder`. Mirrors the shape of `AddRequest` but carries the binary
//! payload instead of a magnet.

use axum::{
    extract::{Multipart, State},
    Json,
};
use flasharr_providers::qbittorrent::client::{AddOptions, AddOutcome};

use crate::http::{
    dto::torrents::AddResponse,
    error::{ApiError, ErrorCode},
    state::AppState,
};

/// Largest .torrent the server will accept. 10 MiB matches the spec.
const MAX_UPLOAD: usize = 10 * 1024 * 1024;

/// `POST /api/torrents/upload`.
pub async fn upload(
    State(state): State<AppState>,
    mut multipart: Multipart,
) -> Result<Json<AddResponse>, ApiError> {
    let mut bytes: Option<Vec<u8>> = None;
    let mut name: Option<String> = None;
    let mut instance: Option<String> = None;
    let mut category: Option<String> = None;
    let mut tags: Option<String> = None;
    let mut save_path: Option<String> = None;

    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|_| ApiError::bad_request("The multipart body could not be read."))?
    {
        let Some(field_name) = field.name().map(str::to_owned) else {
            continue;
        };
        match field_name.as_str() {
            "file" => {
                // `file_name` borrows the field; capture it before `bytes()`
                // consumes the body.
                let file_name = field.file_name().map(str::to_owned);
                let raw = field
                    .bytes()
                    .await
                    .map_err(|_| ApiError::bad_request("The file part could not be read."))?;
                if raw.len() > MAX_UPLOAD {
                    return Err(ApiError::new(
                        ErrorCode::Invalid,
                        format!("The .torrent file is too large (max {} bytes).", MAX_UPLOAD),
                    ));
                }
                name = file_name;
                bytes = Some(raw.to_vec());
            }
            "instance" => instance = field.text().await.ok(),
            "category" => category = field.text().await.ok(),
            "tags" => tags = field.text().await.ok(),
            "save_path" | "savePath" => save_path = field.text().await.ok(),
            // `paused`, `skip_checking`, `root_folder` are accepted but not
            // forwarded: qBittorrent's `add_by_file` does not expose them
            // through Flasharr's client today.
            _ => {
                let _ = field.bytes().await;
            }
        }
    }

    let Some(bytes) = bytes else {
        return Err(ApiError::bad_request("No `file` part in the upload."));
    };

    let syncs = state.torrent_syncs();
    let sync = match instance.as_deref() {
        Some(wanted) => {
            let mut found = None;
            for candidate in &syncs {
                if candidate.client_id().await.as_str() == wanted {
                    found = Some(candidate);
                    break;
                }
            }
            found.ok_or_else(|| {
                ApiError::not_found(format!("No qBittorrent instance named {wanted}."))
            })?
        }
        None => syncs.first().ok_or_else(|| {
            ApiError::new(
                ErrorCode::Unavailable,
                "No qBittorrent instance is configured.",
            )
        })?,
    };

    let options = AddOptions {
        tags,
        category,
        save_path,
    };
    let file_name = name.unwrap_or_else(|| "flasharr.torrent".to_owned());
    let client = sync.client();
    match client.add_by_file(bytes, &file_name, &options).await? {
        AddOutcome::Added => {
            for sync in state.torrent_syncs() {
                sync.poke();
            }
            Ok(Json(AddResponse {
                // The info hash is not known until qBittorrent parses the
                // upload; the row arrives on the next sync.
                hash: String::new(),
                name: String::new(),
            }))
        }
        AddOutcome::Duplicate => Err(ApiError::conflict(
            "That torrent is already in qBittorrent.",
            serde_json::json!({}),
        )),
    }
}

#[cfg(test)]
mod tests {
    use axum::http::StatusCode;

    use crate::http::routes::testing::call;

    #[tokio::test]
    async fn upload_needs_a_session() {
        let (status, _) = call(axum::http::Method::POST, "/api/torrents/upload").await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }
}
