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
    dto::library_admin::LibraryInstanceQuery,
    error::{ApiError, ErrorCode},
    extract::{ApiJson, ApiPath, ApiQuery},
    state::AppState,
};

/// The instance a configuration call applies to, by `library` query param.
///
/// Profiles, tags and root folders are per-instance, so a name is ambiguous
/// when Sonarr and Radarr are both configured: Sonarr and Radarr each have
/// their own tag 1 and their own profile 1. Omitting the filter acts on the
/// first configured instance, which is what a single-instance deployment
/// (the common case) wants.
fn one_admin(
    state: &AppState,
    library: Option<&str>,
) -> Result<std::sync::Arc<dyn flasharr_core::ports::LibraryAdmin>, ApiError> {
    let admins = state.config()?.registry.library_admins();
    let Some(name) = library else {
        return admins.into_iter().next().ok_or_else(|| {
            ApiError::new(
                ErrorCode::Unavailable,
                "No Sonarr or Radarr instance is configured.",
            )
        });
    };
    let kind = match name.to_ascii_lowercase().as_str() {
        "sonarr" => flasharr_core::ports::LibraryKind::Sonarr,
        "radarr" => flasharr_core::ports::LibraryKind::Radarr,
        other => {
            return Err(ApiError::bad_request(format!(
                "Unknown library `{other}`. Expected sonarr or radarr."
            )))
        }
    };
    admins
        .into_iter()
        .find(|admin| admin.kind() == kind)
        .ok_or_else(|| {
            let app = match kind {
                flasharr_core::ports::LibraryKind::Sonarr => "Sonarr",
                flasharr_core::ports::LibraryKind::Radarr => "Radarr",
            };
            ApiError::new(
                ErrorCode::Unavailable,
                format!("{app} is not configured on this server."),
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
pub async fn root_folders(
    State(state): State<AppState>,
    ApiQuery(query): ApiQuery<LibraryInstanceQuery>,
) -> Result<Json<Vec<RootFolderDto>>, ApiError> {
    let admin = one_admin(&state, query.library.as_deref())?;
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
    ApiQuery(query): ApiQuery<LibraryInstanceQuery>,
    ApiJson(body): ApiJson<AddRootFolderRequest>,
) -> Result<Json<RootFolderDto>, ApiError> {
    let admin = one_admin(&state, query.library.as_deref())?;
    Ok(Json(root_folder_dto(
        admin.add_root_folder(&body.path).await?,
    )))
}

/// `DELETE /api/arr/config/root-folders/:id`
pub async fn delete_root_folder(
    State(state): State<AppState>,
    ApiPath(id): ApiPath<i64>,
    ApiQuery(query): ApiQuery<LibraryInstanceQuery>,
) -> Result<Json<()>, ApiError> {
    let admin = one_admin(&state, query.library.as_deref())?;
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
    ApiQuery(query): ApiQuery<LibraryInstanceQuery>,
) -> Result<Json<Vec<QualityProfileDto>>, ApiError> {
    let admin = one_admin(&state, query.library.as_deref())?;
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
    ApiQuery(query): ApiQuery<LibraryInstanceQuery>,
    ApiJson(body): ApiJson<QualityProfileDto>,
) -> Result<Json<QualityProfileDto>, ApiError> {
    let admin = one_admin(&state, query.library.as_deref())?;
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
    ApiQuery(query): ApiQuery<LibraryInstanceQuery>,
) -> Result<Json<()>, ApiError> {
    let admin = one_admin(&state, query.library.as_deref())?;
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
    ApiQuery(query): ApiQuery<LibraryInstanceQuery>,
) -> Result<Json<Vec<DelayProfileDto>>, ApiError> {
    let admin = one_admin(&state, query.library.as_deref())?;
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
    ApiQuery(query): ApiQuery<LibraryInstanceQuery>,
    ApiJson(body): ApiJson<DelayProfileDto>,
) -> Result<Json<DelayProfileDto>, ApiError> {
    let admin = one_admin(&state, query.library.as_deref())?;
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
    ApiQuery(query): ApiQuery<LibraryInstanceQuery>,
) -> Result<Json<()>, ApiError> {
    let admin = one_admin(&state, query.library.as_deref())?;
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
pub async fn tags(
    State(state): State<AppState>,
    ApiQuery(query): ApiQuery<LibraryInstanceQuery>,
) -> Result<Json<Vec<TagDto>>, ApiError> {
    let admin = one_admin(&state, query.library.as_deref())?;
    Ok(Json(
        admin.tags().await?.into_iter().map(tag_dto).collect(),
    ))
}

/// `POST /api/arr/config/tags`
pub async fn add_tag(
    State(state): State<AppState>,
    ApiQuery(query): ApiQuery<LibraryInstanceQuery>,
    ApiJson(body): ApiJson<SaveTagRequest>,
) -> Result<Json<TagDto>, ApiError> {
    let admin = one_admin(&state, query.library.as_deref())?;
    Ok(Json(tag_dto(admin.add_tag(&body.label).await?)))
}

/// `PUT /api/arr/config/tags/:id`
pub async fn rename_tag(
    State(state): State<AppState>,
    ApiPath(id): ApiPath<i64>,
    ApiQuery(query): ApiQuery<LibraryInstanceQuery>,
    ApiJson(body): ApiJson<SaveTagRequest>,
) -> Result<Json<TagDto>, ApiError> {
    let admin = one_admin(&state, query.library.as_deref())?;
    Ok(Json(tag_dto(admin.rename_tag(id, &body.label).await?)))
}

/// `DELETE /api/arr/config/tags/:id`
pub async fn delete_tag(
    State(state): State<AppState>,
    ApiPath(id): ApiPath<i64>,
    ApiQuery(query): ApiQuery<LibraryInstanceQuery>,
) -> Result<Json<()>, ApiError> {
    let admin = one_admin(&state, query.library.as_deref())?;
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
pub async fn collections(
    State(state): State<AppState>,
    ApiQuery(query): ApiQuery<LibraryInstanceQuery>,
) -> Result<Json<Vec<CollectionDto>>, ApiError> {
    let admin = one_admin(&state, query.library.as_deref())?;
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
    ApiQuery(query): ApiQuery<LibraryInstanceQuery>,
    ApiJson(body): ApiJson<CollectionDto>,
) -> Result<Json<CollectionDto>, ApiError> {
    if body.id != id {
        return Err(ApiError::bad_request(
            "The collection id in the path must match the body.",
        ));
    }
    let admin = one_admin(&state, query.library.as_deref())?;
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
    ApiQuery(query): ApiQuery<LibraryInstanceQuery>,
    ApiJson(body): ApiJson<BulkCollectionRequest>,
) -> Result<Json<usize>, ApiError> {
    let admin = one_admin(&state, query.library.as_deref())?;
    Ok(Json(admin.bulk_update_collections(&body.ids).await?))
}
