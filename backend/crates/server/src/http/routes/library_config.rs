//! Library configuration routes (M7-12, ADR 0013).
//!
//! Root folders, quality profiles, delay profiles, tags and Radarr
//! collections. A save does `POST` when the id is new and `PUT` when it
//! exists, so the UI does not branch.
//!
//! Everything is instance-level, so these read through `LibraryAdmin`.

use axum::{extract::State, Json};
use flasharr_core::ports::{
    Collection, DelayProfile, QualityProfile, RootFolder, Tag,
};

use crate::http::{
    dto::library_config::{
        AddRootFolderRequest, BulkCollectionRequest, CollectionDto, DelayProfileDto,
        QualityProfileDto, RootFolderDto, SaveTagRequest, TagDto,
    },
    error::ApiError,
    extract::{ApiJson, ApiPath},
    state::AppState,
};

fn one_admin(state: &AppState) -> Result<std::sync::Arc<dyn flasharr_core::ports::LibraryAdmin>, ApiError> {
    state
        .config()?
        .registry
        .library_admins()
        .into_iter()
        .next()
        .ok_or_else(|| {
            ApiError::new(
                crate::http::error::ErrorCode::Unavailable,
                "No Sonarr or Radarr instance is configured.",
            )
        })
}

// --- Root folders ----------------------------------------------------------

fn root_folder_dto(f: RootFolder) -> RootFolderDto {
    RootFolderDto {
        id: f.id,
        path: f.path,
        free_space: f.free_space,
    }
}

/// `GET /api/arr/config/root-folders`
pub async fn root_folders(State(state): State<AppState>) -> Result<Json<Vec<RootFolderDto>>, ApiError> {
    let admin = one_admin(&state)?;
    Ok(Json(
        admin
            .root_folders()
            .await?
            .into_iter()
            .map(root_folder_dto)
            .collect(),
    ))
}

/// `POST /api/arr/config/root-folders`
pub async fn add_root_folder(
    State(state): State<AppState>,
    ApiJson(body): ApiJson<AddRootFolderRequest>,
) -> Result<Json<RootFolderDto>, ApiError> {
    let admin = one_admin(&state)?;
    Ok(Json(root_folder_dto(
        admin.add_root_folder(&body.path).await?,
    )))
}

/// `DELETE /api/arr/config/root-folders/:id`
pub async fn delete_root_folder(
    State(state): State<AppState>,
    ApiPath(id): ApiPath<i64>,
) -> Result<Json<()>, ApiError> {
    let admin = one_admin(&state)?;
    admin.remove_root_folder(id).await?;
    Ok(Json(()))
}

// --- Quality profiles ------------------------------------------------------

fn quality_profile_dto(p: QualityProfile) -> QualityProfileDto {
    QualityProfileDto {
        id: p.id,
        name: p.name,
        items: p.items,
    }
}

/// `GET /api/arr/config/quality-profiles`
pub async fn quality_profiles(
    State(state): State<AppState>,
) -> Result<Json<Vec<QualityProfileDto>>, ApiError> {
    let admin = one_admin(&state)?;
    Ok(Json(
        admin
            .quality_profiles()
            .await?
            .into_iter()
            .map(quality_profile_dto)
            .collect(),
    ))
}

/// `POST /api/arr/config/quality-profiles`
pub async fn save_quality_profile(
    State(state): State<AppState>,
    ApiJson(body): ApiJson<QualityProfileDto>,
) -> Result<Json<QualityProfileDto>, ApiError> {
    let admin = one_admin(&state)?;
    let profile = QualityProfile {
        id: body.id,
        name: body.name,
        items: body.items,
    };
    Ok(Json(quality_profile_dto(
        admin.save_quality_profile(&profile).await?,
    )))
}

/// `DELETE /api/arr/config/quality-profiles/:id`
pub async fn delete_quality_profile(
    State(state): State<AppState>,
    ApiPath(id): ApiPath<i64>,
) -> Result<Json<()>, ApiError> {
    let admin = one_admin(&state)?;
    admin.delete_quality_profile(id).await?;
    Ok(Json(()))
}

// --- Delay profiles --------------------------------------------------------

fn delay_profile_dto(p: DelayProfile) -> DelayProfileDto {
    DelayProfileDto {
        id: p.id,
        name: p.name,
        delay_seconds: p.delay_seconds,
        preferred_protocol: p.preferred_protocol,
    }
}

/// `GET /api/arr/config/delay-profiles`
pub async fn delay_profiles(
    State(state): State<AppState>,
) -> Result<Json<Vec<DelayProfileDto>>, ApiError> {
    let admin = one_admin(&state)?;
    Ok(Json(
        admin
            .delay_profiles()
            .await?
            .into_iter()
            .map(delay_profile_dto)
            .collect(),
    ))
}

/// `POST /api/arr/config/delay-profiles`
pub async fn save_delay_profile(
    State(state): State<AppState>,
    ApiJson(body): ApiJson<DelayProfileDto>,
) -> Result<Json<DelayProfileDto>, ApiError> {
    let admin = one_admin(&state)?;
    let profile = DelayProfile {
        id: body.id,
        name: body.name,
        delay_seconds: body.delay_seconds,
        preferred_protocol: body.preferred_protocol,
    };
    Ok(Json(delay_profile_dto(
        admin.save_delay_profile(&profile).await?,
    )))
}

/// `DELETE /api/arr/config/delay-profiles/:id`
pub async fn delete_delay_profile(
    State(state): State<AppState>,
    ApiPath(id): ApiPath<i64>,
) -> Result<Json<()>, ApiError> {
    let admin = one_admin(&state)?;
    admin.delete_delay_profile(id).await?;
    Ok(Json(()))
}

// --- Tags ------------------------------------------------------------------

fn tag_dto(t: Tag) -> TagDto {
    TagDto {
        id: t.id,
        label: t.label,
    }
}

/// `GET /api/arr/config/tags`
pub async fn tags(State(state): State<AppState>) -> Result<Json<Vec<TagDto>>, ApiError> {
    let admin = one_admin(&state)?;
    Ok(Json(
        admin.tags().await?.into_iter().map(tag_dto).collect(),
    ))
}

/// `POST /api/arr/config/tags`
pub async fn add_tag(
    State(state): State<AppState>,
    ApiJson(body): ApiJson<SaveTagRequest>,
) -> Result<Json<TagDto>, ApiError> {
    let admin = one_admin(&state)?;
    Ok(Json(tag_dto(admin.add_tag(&body.label).await?)))
}

/// `PUT /api/arr/config/tags/:id`
pub async fn rename_tag(
    State(state): State<AppState>,
    ApiPath(id): ApiPath<i64>,
    ApiJson(body): ApiJson<SaveTagRequest>,
) -> Result<Json<TagDto>, ApiError> {
    let admin = one_admin(&state)?;
    Ok(Json(tag_dto(admin.rename_tag(id, &body.label).await?)))
}

/// `DELETE /api/arr/config/tags/:id`
pub async fn delete_tag(
    State(state): State<AppState>,
    ApiPath(id): ApiPath<i64>,
) -> Result<Json<()>, ApiError> {
    let admin = one_admin(&state)?;
    admin.remove_tag(id).await?;
    Ok(Json(()))
}

// --- Collections (Radarr only) ---------------------------------------------

fn collection_dto(c: Collection) -> CollectionDto {
    CollectionDto {
        id: c.id,
        title: c.title,
        tmdb_id: c.tmdb_id,
        movie_ids: c.movie_ids,
    }
}

/// `GET /api/arr/config/collections`
pub async fn collections(State(state): State<AppState>) -> Result<Json<Vec<CollectionDto>>, ApiError> {
    let admin = one_admin(&state)?;
    Ok(Json(
        admin
            .collections()
            .await?
            .into_iter()
            .map(collection_dto)
            .collect(),
    ))
}

/// `PUT /api/arr/config/collections/:id`
pub async fn update_collection(
    State(state): State<AppState>,
    ApiPath(id): ApiPath<i64>,
    ApiJson(body): ApiJson<CollectionDto>,
) -> Result<Json<CollectionDto>, ApiError> {
    if body.id != id {
        return Err(ApiError::bad_request(
            "The collection id in the path must match the body.",
        ));
    }
    let admin = one_admin(&state)?;
    let collection = Collection {
        id: body.id,
        title: body.title,
        tmdb_id: body.tmdb_id,
        movie_ids: body.movie_ids,
    };
    Ok(Json(collection_dto(
        admin.update_collection(&collection).await?,
    )))
}

/// `PUT /api/arr/config/collections` — bulk update by id.
pub async fn bulk_update_collections(
    State(state): State<AppState>,
    ApiJson(body): ApiJson<BulkCollectionRequest>,
) -> Result<Json<usize>, ApiError> {
    let admin = one_admin(&state)?;
    Ok(Json(admin.bulk_update_collections(&body.ids).await?))
}
