//! Category and tag management for the M6 torrent manager (spec 15.5).
//!
//! Every route passes straight through to one qBittorrent instance; Flasharr
//! stores nothing here. The instance is chosen by the `instance` query
//! parameter, defaulting to the first configured one.

use axum::{extract::State, Json};

use crate::http::{
    dto::torrents_admin::{
        CategoryCreateRequest, CategoryDto, CategoryListResponse, TagCreateRequest, TagListResponse,
    },
    error::{ApiError, ErrorCode},
    extract::{ApiJson, ApiPath, ApiQuery},
    state::AppState,
};

/// Which instance a management call applies to.
#[derive(Debug, Default, serde::Deserialize, ts_rs::TS)]
#[ts(export)]
pub struct InstanceQuery {
    /// The client id, for example `qbittorrent:qbit-1`. Default: the first.
    pub instance: Option<String>,
}

/// `GET /api/torrents/categories`.
pub async fn list_categories(
    State(state): State<AppState>,
    ApiQuery(query): ApiQuery<InstanceQuery>,
) -> Result<Json<CategoryListResponse>, ApiError> {
    let client = pick_client(&state, query.instance.as_deref()).await?;
    let categories = client.categories().await?;
    let mut items: Vec<CategoryDto> = categories
        .into_iter()
        .map(|(name, value)| CategoryDto {
            name: value
                .get("name")
                .and_then(|name| name.as_str())
                .unwrap_or(&name)
                .to_owned(),
            save_path: value
                .get("savePath")
                .and_then(|path| path.as_str())
                .unwrap_or_default()
                .to_owned(),
        })
        .collect();
    items.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(Json(CategoryListResponse { items }))
}

/// `POST /api/torrents/categories`.
pub async fn create_category(
    State(state): State<AppState>,
    ApiQuery(query): ApiQuery<InstanceQuery>,
    ApiJson(body): ApiJson<CategoryCreateRequest>,
) -> Result<Json<CategoryDto>, ApiError> {
    let name = body.name.trim();
    if name.is_empty() {
        return Err(ApiError::new(
            ErrorCode::Invalid,
            "A category needs a name.",
        ));
    }
    let client = pick_client(&state, query.instance.as_deref()).await?;
    client.create_category(name, body.save_path.trim()).await?;
    Ok(Json(CategoryDto {
        name: name.to_owned(),
        save_path: body.save_path.trim().to_owned(),
    }))
}

/// `DELETE /api/torrents/categories/:name`.
pub async fn remove_category(
    State(state): State<AppState>,
    ApiPath(name): ApiPath<String>,
    ApiQuery(query): ApiQuery<InstanceQuery>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let client = pick_client(&state, query.instance.as_deref()).await?;
    client.remove_categories(&[name.as_str()]).await?;
    Ok(Json(serde_json::json!({ "removed": name })))
}

/// `GET /api/torrents/tags`.
pub async fn list_tags(
    State(state): State<AppState>,
    ApiQuery(query): ApiQuery<InstanceQuery>,
) -> Result<Json<TagListResponse>, ApiError> {
    let client = pick_client(&state, query.instance.as_deref()).await?;
    let mut items = client.tags().await?;
    items.sort();
    Ok(Json(TagListResponse { items }))
}

/// `POST /api/torrents/tags`.
///
/// qBittorrent has no create-tag call: a tag exists once a torrent carries it.
/// The call validates the names and answers what was accepted, so the dialog
/// can offer the tag for the next set-tags action.
pub async fn create_tags(
    State(_state): State<AppState>,
    ApiJson(body): ApiJson<TagCreateRequest>,
) -> Result<Json<TagListResponse>, ApiError> {
    let items: Vec<String> = body
        .tags
        .into_iter()
        .map(|tag| tag.trim().to_owned())
        .filter(|tag| !tag.is_empty())
        .collect();
    if items.is_empty() {
        return Err(ApiError::new(
            ErrorCode::Invalid,
            "Give at least one tag name.",
        ));
    }
    Ok(Json(TagListResponse { items }))
}

/// `DELETE /api/torrents/tags/:name`.
pub async fn remove_tag(
    State(state): State<AppState>,
    ApiPath(name): ApiPath<String>,
    ApiQuery(query): ApiQuery<InstanceQuery>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let client = pick_client(&state, query.instance.as_deref()).await?;
    client.delete_tags(&[name.as_str()]).await?;
    Ok(Json(serde_json::json!({ "removed": name })))
}

/// The client of the named instance, or the first configured one.
async fn pick_client(
    state: &AppState,
    instance: Option<&str>,
) -> Result<flasharr_providers::qbittorrent::client::QBitClient, ApiError> {
    let syncs = state.torrent_syncs();
    if let Some(wanted) = instance {
        for sync in &syncs {
            if sync.client_id().await.as_str() == wanted {
                return Ok(sync.client());
            }
        }
        return Err(ApiError::not_found(format!(
            "No qBittorrent instance named {wanted}."
        )));
    }
    syncs.first().map(|sync| sync.client()).ok_or_else(|| {
        ApiError::new(
            ErrorCode::Unavailable,
            "No qBittorrent instance is configured.",
        )
    })
}

#[cfg(test)]
mod tests {
    use axum::http::{Method, StatusCode};

    use crate::http::routes::testing::call;

    #[tokio::test]
    async fn every_management_route_needs_a_session() {
        for path in ["/api/torrents/categories", "/api/torrents/tags"] {
            let (status, _) = call(Method::GET, path).await;
            assert_eq!(status, StatusCode::UNAUTHORIZED, "{path}");
        }
    }
}
