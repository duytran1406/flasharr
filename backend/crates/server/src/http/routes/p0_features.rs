//! HolyArrs P0 API routes (ADR 0020):
//! - `POST /api/alerts/:id/test` (P0.2 outbound push notification test)
//! - `GET /api/arr/config/quality-profiles/:id/rules` & `PUT /api/arr/config/quality-profiles/:id/rules` (P0.3)
//! - `GET /api/arr/config/trash-guides/presets` & `POST /api/arr/config/quality-profiles/:id/trash-sync` (P0.3)
//! - `GET /api/searches/:id/verdicts` (P0.3 explainable release verdicts against any quality profile)
//! - `GET /api/arr/lists`, `POST /api/arr/lists`, `PUT /api/arr/lists/:id`, `DELETE /api/arr/lists/:id`, `POST /api/arr/lists/:id/sync` (P0.5)
//! - `GET /api/discovery/collections/incomplete` (P0.6 "Finish the Collection" shelf)

use axum::{extract::State, http::StatusCode, Json};
use flasharr_core::{
    app::{
        embedded_arr::profiles::{
            explain_candidate_verdict, Blocklist, ProfileRules, QualityRung, SourceTier,
        },
        settings::{OutsideListEntry, OutsideListsSettings},
    },
    domain::{ids::SearchId, media::MediaKind},
    ports::{AddOptions, AlertEvent, AlertKind, LibraryKind, Secret, SecretStore},
};
use flasharr_providers::{
    alerts::registered_alert_notifiers,
    lists::fetch_outside_list,
    trash_guides::{builtin_packs, fetch_remote_trash_rules, find_pack, merge_custom_format_rules},
};
use flasharr_store::embedded_library::{CatalogMediaKind, SaveQualityProfile};

use crate::http::{
    dto::{
        discovery::{DiscoveryItemDto, IncompleteCollectionDto},
        events::ReleaseVerdictDto,
        p0_features::{
            parse_outside_kind, AlertTestResponseDto, CustomFormatRuleDto, OutsideListDto,
            OutsideListSyncResponseDto, ProfileScoringRulesDto, SearchRowVerdictEntryDto,
            SearchVerdictsQueryDto, TrashGuidePackDto, TrashSyncRequestDto, TrashSyncResponseDto,
            UpsertOutsideListRequestDto,
        },
    },
    error::{ApiError, ErrorCode},
    extract::{ApiJson, ApiPath, ApiQuery},
    state::AppState,
};

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| i64::try_from(d.as_millis()).unwrap_or(0))
        .unwrap_or(0)
}

// ---- P0.2: Outbound Push Alert Test ---------------------------------------

/// `POST /api/alerts/:id/test`
pub async fn test_alert_channel(
    State(state): State<AppState>,
    ApiPath(instance_id): ApiPath<String>,
) -> Result<Json<AlertTestResponseDto>, ApiError> {
    let config = state.config()?;
    let target = registered_alert_notifiers(&config.registry)
        .into_iter()
        .find(|(id, _, _)| id == instance_id.trim());
    let Some((_, name, notifier)) = target else {
        return Err(ApiError::new(
            ErrorCode::NotFound,
            "No enabled push alert channel exists with that instance ID.",
        ));
    };
    let event = AlertEvent {
        kind: AlertKind::Test,
        title: format!("Flasharr Push Channel Verified ({name})"),
        summary: "Outbound push alerts are connected and ready for Grab, Import, Upgrade, and Health events.".to_owned(),
        fields: vec![
            ("Channel".to_owned(), notifier.provider_kind().to_owned()),
            ("Engine".to_owned(), "Flasharr v3 Cyber-Dark Suite".to_owned()),
        ],
        poster_url: None,
        timestamp_ms: now_ms(),
    };
    notifier.notify(&event).await?;
    Ok(Json(AlertTestResponseDto {
        ok: true,
        provider: notifier.provider_kind().to_owned(),
        message: format!("Test notification delivered to {name}."),
    }))
}

// ---- P0.3: Profile Scoring Rules, TRaSH Guides Sync & Search Verdicts -----

/// `GET /api/arr/config/quality-profiles/:id/rules`
pub async fn get_profile_rules(
    State(state): State<AppState>,
    ApiPath(id): ApiPath<i64>,
) -> Result<Json<ProfileScoringRulesDto>, ApiError> {
    let repo = state.embedded_library()?;
    let record = repo
        .quality_profile_by_id(id)
        .await?
        .ok_or_else(|| ApiError::new(ErrorCode::NotFound, "Quality profile was not found."))?;
    let mut rules = ProfileRules::from_rules_json(&record.rules_json)
        .unwrap_or_else(|_| ProfileRules::default());
    rules.name = record.name;
    if let Some(q) = QualityRung::parse_flexible(&record.cutoff_quality) {
        rules.cutoff_quality = q;
    }
    rules.upgrade_allowed = record.upgrade_allowed;
    Ok(Json(ProfileScoringRulesDto::from_rules(record.id, &rules)))
}

/// `PUT /api/arr/config/quality-profiles/:id/rules`
pub async fn put_profile_rules(
    State(state): State<AppState>,
    ApiPath(id): ApiPath<i64>,
    ApiJson(body): ApiJson<ProfileScoringRulesDto>,
) -> Result<Json<ProfileScoringRulesDto>, ApiError> {
    let repo = state.embedded_library()?;
    let record = repo
        .quality_profile_by_id(id)
        .await?
        .ok_or_else(|| ApiError::new(ErrorCode::NotFound, "Quality profile was not found."))?;
    let mut rules = ProfileRules::from_rules_json(&record.rules_json)
        .unwrap_or_else(|_| ProfileRules::default());
    let name = if body.name.trim().is_empty() {
        record.name.clone()
    } else {
        body.name.trim().to_owned()
    };
    rules.name.clone_from(&name);
    if let Some(q) = QualityRung::parse_flexible(&body.cutoff_quality) {
        rules.cutoff_quality = q;
    }
    rules.upgrade_allowed = body.upgrade_allowed;
    rules.min_custom_score = body.min_custom_score;
    rules.cutoff_custom_score = body.cutoff_custom_score;
    rules.custom_weights.viet_dub = body.viet_dub;
    rules.custom_weights.viet_sub = body.viet_sub;
    rules.custom_weights.dolby_vision = body.dolby_vision;
    rules.custom_weights.hdr10_plus = body.hdr10_plus;
    rules.custom_weights.hdr = body.hdr;
    rules.custom_weights.av1 = body.av1;
    rules.custom_weights.hevc = body.hevc;
    rules.custom_weights.atmos = body.atmos;
    rules.custom_formats = body.custom_formats.into_iter().map(Into::into).collect();

    let rules_json = serde_json::to_string(&rules)
        .map_err(|_| ApiError::new(ErrorCode::Failed, "Could not serialize profile rules."))?;
    let saved = repo
        .save_quality_profile(&SaveQualityProfile {
            id: Some(record.id),
            kind: record.kind,
            name,
            cutoff_quality: rules.cutoff_quality.as_str().to_owned(),
            upgrade_allowed: rules.upgrade_allowed,
            items: record.items,
            rules_json,
            is_default: record.is_default,
        })
        .await?;
    Ok(Json(ProfileScoringRulesDto::from_rules(saved.id, &rules)))
}

/// `GET /api/arr/config/trash-guides/presets`
pub async fn list_trash_presets() -> Json<Vec<TrashGuidePackDto>> {
    let items = builtin_packs()
        .into_iter()
        .map(|pack| {
            let rules: Vec<CustomFormatRuleDto> =
                pack.rules.iter().map(CustomFormatRuleDto::from).collect();
            TrashGuidePackDto {
                id: pack.id.to_owned(),
                name: pack.name.to_owned(),
                target_kind: pack.target_kind.to_owned(),
                description: pack.description.to_owned(),
                rule_count: rules.len(),
                rules,
            }
        })
        .collect();
    Json(items)
}

/// `POST /api/arr/config/quality-profiles/:id/trash-sync`
pub async fn sync_trash_into_profile(
    State(state): State<AppState>,
    ApiPath(id): ApiPath<i64>,
    ApiJson(body): ApiJson<TrashSyncRequestDto>,
) -> Result<Json<TrashSyncResponseDto>, ApiError> {
    let repo = state.embedded_library()?;
    let record = repo
        .quality_profile_by_id(id)
        .await?
        .ok_or_else(|| ApiError::new(ErrorCode::NotFound, "Quality profile was not found."))?;
    let incoming = if let Some(pack_id) = body
        .pack_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let pack = find_pack(pack_id).ok_or_else(|| {
            ApiError::bad_request(format!("Unknown TRaSH Guides preset '{pack_id}'."))
        })?;
        let mut rules = pack.rules;
        if let Some(score) = body.score_override {
            for r in &mut rules {
                r.score = score;
            }
        }
        rules
    } else if let Some(url) = body
        .remote_url
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        fetch_remote_trash_rules(url, body.score_override).await?
    } else {
        return Err(ApiError::bad_request(
            "Provide either pack_id or remote_url to import TRaSH Guides rules.",
        ));
    };

    let mut rules = ProfileRules::from_rules_json(&record.rules_json)
        .unwrap_or_else(|_| ProfileRules::default());
    rules.name.clone_from(&record.name);
    let applied_rules = merge_custom_format_rules(&mut rules.custom_formats, incoming);
    let rules_json = serde_json::to_string(&rules)
        .map_err(|_| ApiError::new(ErrorCode::Failed, "Could not serialize updated rules."))?;
    let saved = repo
        .save_quality_profile(&SaveQualityProfile {
            id: Some(record.id),
            kind: record.kind,
            name: record.name,
            cutoff_quality: record.cutoff_quality,
            upgrade_allowed: record.upgrade_allowed,
            items: record.items,
            rules_json,
            is_default: record.is_default,
        })
        .await?;
    Ok(Json(TrashSyncResponseDto {
        applied_rules,
        profile: ProfileScoringRulesDto::from_rules(saved.id, &rules),
    }))
}

/// `GET /api/searches/:id/verdicts`
pub async fn search_verdicts(
    State(state): State<AppState>,
    ApiPath(raw_id): ApiPath<String>,
    ApiQuery(query): ApiQuery<SearchVerdictsQueryDto>,
) -> Result<Json<Vec<SearchRowVerdictEntryDto>>, ApiError> {
    let searches = state.searches()?;
    let search_id = SearchId::new(raw_id.trim()).map_err(ApiError::from)?;
    let session = searches
        .session(&search_id)
        .ok_or_else(|| ApiError::new(ErrorCode::NotFound, "That search session has ended."))?;

    let (profile, blocklist, profile_id, profile_name) =
        load_profile_and_blocklist(&state, query.profile_id, query.library.as_deref()).await;
    let mut out = Vec::new();
    for group in session.all_groups() {
        let Some(lead) = group.candidates.first() else {
            continue;
        };
        let best_offer = group
            .candidates
            .iter()
            .max_by_key(|cand| SourceTier::from_candidate(cand))
            .unwrap_or(lead);
        let verdict = explain_candidate_verdict(best_offer, None, &profile, &blocklist, None);
        out.push(SearchRowVerdictEntryDto {
            row_id: lead.id.to_string(),
            verdict: ReleaseVerdictDto::from(&verdict),
            profile_id,
            profile_name: profile_name.clone(),
        });
    }
    Ok(Json(out))
}

async fn load_profile_and_blocklist(
    state: &AppState,
    profile_id: Option<i64>,
    library: Option<&str>,
) -> (ProfileRules, Blocklist, Option<i64>, Option<String>) {
    let mut profile = ProfileRules::vietnamese_vip_preferred();
    let mut resolved_profile_id: Option<i64> = None;
    let mut resolved_profile_name: Option<String> = None;
    let mut blocklist = Blocklist::new();
    let Some(repo) = state.embedded_library.as_ref() else {
        return (profile, blocklist, resolved_profile_id, resolved_profile_name);
    };
    let cat_kind = match library.map(|s| s.trim().to_ascii_lowercase()).as_deref() {
        Some("sonarr" | "series" | "tv") => CatalogMediaKind::Series,
        _ => CatalogMediaKind::Movie,
    };
    let record_opt = match profile_id {
        Some(id) => repo.quality_profile_by_id(id).await.ok().flatten(),
        None => repo.default_quality_profile(cat_kind).await.ok().flatten(),
    };
    if let Some(rec) = record_opt {
        resolved_profile_id = Some(rec.id);
        resolved_profile_name = Some(rec.name.clone());
        let mut parsed =
            ProfileRules::from_rules_json(&rec.rules_json).unwrap_or_else(|_| ProfileRules::default());
        parsed.name = rec.name;
        let parsed_items: Vec<QualityRung> = rec
            .items
            .iter()
            .filter_map(|item| QualityRung::parse_flexible(item))
            .collect();
        if !parsed_items.is_empty() {
            parsed.allowed_qualities = parsed_items;
        }
        if let Some(q) = QualityRung::parse_flexible(&rec.cutoff_quality) {
            parsed.cutoff_quality = q;
        }
        parsed.upgrade_allowed = rec.upgrade_allowed;
        profile = parsed;
    }
    if let Ok(blocked) = repo.list_blocklist(Some(cat_kind)).await {
        for item in blocked {
            blocklist.insert_dedupe_key(item.dedupe_key);
            if let Some(hash) = item.info_hash {
                blocklist.insert_info_hash(hash);
            }
        }
    }
    (profile, blocklist, resolved_profile_id, resolved_profile_name)
}

// ---- P0.5: Outside Watchlists CRUD & Manual Sync --------------------------

fn outside_list_secret_scope(id: i64) -> String {
    format!("outside-list-{id}")
}

fn secret_store_from_state(state: &AppState) -> Option<flasharr_store::SqliteSecretStore> {
    let (st, key) = (state.store.as_ref()?, state.secret_key.as_ref()?);
    Some(flasharr_store::SqliteSecretStore::new(
        st.clone(),
        key.clone(),
    ))
}

async fn has_outside_list_api_key(
    secrets: Option<&flasharr_store::SqliteSecretStore>,
    id: i64,
) -> bool {
    let Some(store) = secrets else {
        return false;
    };
    SecretStore::is_set(store, &outside_list_secret_scope(id), "api_key")
        .await
        .unwrap_or(false)
}

/// `GET /api/arr/lists`
pub async fn list_outside_lists(
    State(state): State<AppState>,
) -> Result<Json<Vec<OutsideListDto>>, ApiError> {
    let section = state
        .config()?
        .settings
        .get::<OutsideListsSettings>()
        .await?;
    let secrets = secret_store_from_state(&state);
    let mut out = Vec::with_capacity(section.items.len());
    for entry in &section.items {
        let mut dto = OutsideListDto::from(entry);
        dto.has_api_key = has_outside_list_api_key(secrets.as_ref(), entry.id).await;
        out.push(dto);
    }
    Ok(Json(out))
}

/// `POST /api/arr/lists`
pub async fn create_outside_list(
    State(state): State<AppState>,
    ApiJson(body): ApiJson<UpsertOutsideListRequestDto>,
) -> Result<(StatusCode, Json<OutsideListDto>), ApiError> {
    let kind = parse_outside_kind(&body.kind).map_err(ApiError::bad_request)?;
    let settings = &state.config()?.settings;
    let mut section = settings.get::<OutsideListsSettings>().await?;
    let next_id = section
        .next_id
        .max(section.items.iter().map(|i| i.id).max().unwrap_or(0))
        + 1;
    let ts = now_ms();
    let entry = OutsideListEntry {
        id: next_id,
        name: body.name.trim().to_owned(),
        kind,
        list_ref: body.list_ref.trim().to_owned(),
        media_kind: normalize_media_kind(&body.media_kind)?,
        root_folder_id: body.root_folder_id,
        quality_profile_id: body.quality_profile_id,
        monitor_scope: body.monitor_scope.trim().to_owned(),
        search_on_add: body.search_on_add,
        sync_interval_hours: body.sync_interval_hours,
        enabled: body.enabled,
        last_synced_at: None,
        last_sync_count: 0,
        last_error: None,
        created_at: ts,
        updated_at: ts,
    };
    let mut dto = OutsideListDto::from(&entry);
    let secrets = secret_store_from_state(&state);
    if let (Some(sec_store), Some(raw_key)) = (
        secrets.as_ref(),
        body.api_key
            .as_deref()
            .map(str::trim)
            .filter(|k| !k.is_empty()),
    ) {
        SecretStore::put(
            sec_store,
            &outside_list_secret_scope(next_id),
            "api_key",
            &Secret::new(raw_key),
        )
        .await?;
        dto.has_api_key = true;
    }
    section.next_id = next_id;
    section.items.push(entry);
    settings.set(section).await?;
    Ok((StatusCode::CREATED, Json(dto)))
}

/// `PUT /api/arr/lists/:id`
pub async fn update_outside_list(
    State(state): State<AppState>,
    ApiPath(id): ApiPath<i64>,
    ApiJson(body): ApiJson<UpsertOutsideListRequestDto>,
) -> Result<Json<OutsideListDto>, ApiError> {
    let kind = parse_outside_kind(&body.kind).map_err(ApiError::bad_request)?;
    let settings = &state.config()?.settings;
    let mut section = settings.get::<OutsideListsSettings>().await?;
    let slot = section
        .items
        .iter_mut()
        .find(|item| item.id == id)
        .ok_or_else(|| ApiError::new(ErrorCode::NotFound, "Outside watchlist not found."))?;
    slot.name = body.name.trim().to_owned();
    slot.kind = kind;
    slot.list_ref = body.list_ref.trim().to_owned();
    slot.media_kind = normalize_media_kind(&body.media_kind)?;
    slot.root_folder_id = body.root_folder_id;
    slot.quality_profile_id = body.quality_profile_id;
    slot.monitor_scope = body.monitor_scope.trim().to_owned();
    slot.search_on_add = body.search_on_add;
    slot.sync_interval_hours = body.sync_interval_hours;
    slot.enabled = body.enabled;
    slot.updated_at = now_ms();
    let mut dto = OutsideListDto::from(&*slot);
    settings.set(section).await?;
    let secrets = secret_store_from_state(&state);
    if let (Some(sec_store), Some(raw_key)) = (
        secrets.as_ref(),
        body.api_key
            .as_deref()
            .map(str::trim)
            .filter(|k| !k.is_empty()),
    ) {
        SecretStore::put(
            sec_store,
            &outside_list_secret_scope(id),
            "api_key",
            &Secret::new(raw_key),
        )
        .await?;
    }
    dto.has_api_key = has_outside_list_api_key(secrets.as_ref(), id).await;
    Ok(Json(dto))
}

/// `DELETE /api/arr/lists/:id`
pub async fn delete_outside_list(
    State(state): State<AppState>,
    ApiPath(id): ApiPath<i64>,
) -> Result<StatusCode, ApiError> {
    let settings = &state.config()?.settings;
    let mut section = settings.get::<OutsideListsSettings>().await?;
    let before = section.items.len();
    section.items.retain(|item| item.id != id);
    if section.items.len() == before {
        return Err(ApiError::new(
            ErrorCode::NotFound,
            "Outside watchlist not found.",
        ));
    }
    settings.set(section).await?;
    if let Some(sec_store) = secret_store_from_state(&state) {
        let _ = SecretStore::delete_scope(&sec_store, &outside_list_secret_scope(id)).await;
    }
    Ok(StatusCode::NO_CONTENT)
}

/// `POST /api/arr/lists/:id/sync`
pub async fn sync_outside_list_now(
    State(state): State<AppState>,
    ApiPath(id): ApiPath<i64>,
) -> Result<Json<OutsideListSyncResponseDto>, ApiError> {
    let config = state.config()?;
    let section = config.settings.get::<OutsideListsSettings>().await?;
    let target = section
        .items
        .iter()
        .find(|item| item.id == id)
        .cloned()
        .ok_or_else(|| ApiError::new(ErrorCode::NotFound, "Outside watchlist not found."))?;

    let outcome = execute_single_list_sync(
        config,
        &state.all_library_managers(),
        state.store.as_ref(),
        state.secret_key.as_ref(),
        &target,
    )
    .await;

    let secrets = secret_store_from_state(&state);
    let has_key = has_outside_list_api_key(secrets.as_ref(), id).await;
    let mut refreshed = config.settings.get::<OutsideListsSettings>().await?;
    let ts = now_ms();
    match outcome {
        Ok((fetched_items, newly_added, already_present, partial_error)) => {
            let mut updated_dto = OutsideListDto::from(&target);
            if let Some(slot) = refreshed.items.iter_mut().find(|item| item.id == id) {
                slot.last_synced_at = Some(ts);
                slot.last_sync_count = newly_added;
                slot.last_error = partial_error;
                slot.updated_at = ts;
                updated_dto = OutsideListDto::from(&*slot);
            }
            updated_dto.has_api_key = has_key;
            let _ = config.settings.set(refreshed).await;
            Ok(Json(OutsideListSyncResponseDto {
                list: updated_dto,
                fetched_items,
                newly_added,
                already_present,
            }))
        }
        Err(err) => {
            if let Some(slot) = refreshed.items.iter_mut().find(|item| item.id == id) {
                slot.last_synced_at = Some(ts);
                slot.last_error = Some(err.message().to_owned());
                slot.updated_at = ts;
            }
            let _ = config.settings.set(refreshed).await;
            Err(ApiError::from(err))
        }
    }
}

pub(crate) async fn execute_single_list_sync(
    config: &crate::http::state::ConfigServices,
    managers: &[std::sync::Arc<dyn flasharr_core::ports::LibraryManager>],
    store: Option<&flasharr_store::Store>,
    secret_key: Option<&flasharr_store::SecretKey>,
    entry: &OutsideListEntry,
) -> Result<(usize, u32, usize, Option<String>), flasharr_core::domain::CoreError> {
    let media_kind = if entry.media_kind == "series" {
        MediaKind::Series
    } else {
        MediaKind::Movie
    };
    let lib_kind = match media_kind {
        MediaKind::Movie => LibraryKind::Radarr,
        MediaKind::Series => LibraryKind::Sonarr,
    };
    let manager = managers
        .iter()
        .find(|m| m.kind() == lib_kind)
        .ok_or_else(|| {
            flasharr_core::domain::CoreError::unavailable(
                "No embedded library manager is active for this media kind.",
            )
        })?;

    let tmdb_api_key = lookup_tmdb_secret(config, store, secret_key).await;
    let list_api_key = lookup_outside_list_secret(store, secret_key, entry.id).await;
    let candidates = fetch_outside_list(
        entry.kind,
        &entry.list_ref,
        media_kind,
        tmdb_api_key.as_deref(),
        list_api_key.as_deref(),
    )
    .await?;
    let fetched_total = candidates.len();
    let resolved_root_id = resolve_root_folder_id(entry.root_folder_id, store, media_kind).await?;
    let resolved_profile_id =
        resolve_quality_profile_id(entry.quality_profile_id, store, media_kind).await?;

    let mut newly_added = 0u32;
    let mut already_present = 0usize;
    let mut add_failures = 0usize;
    let mut first_add_error: Option<String> = None;
    let auto_grab_enabled = config
        .settings
        .get::<flasharr_core::app::settings::LibrarySettings>()
        .await
        .map(|cfg| cfg.auto_grab_enabled)
        .unwrap_or(false);
    let monitored = !matches!(
        entry.monitor_scope.trim().to_ascii_lowercase().as_str(),
        "none" | "unmonitored"
    );

    for cand in candidates {
        if let Ok(Some(_)) = manager.lookup(&cand.media).await {
            already_present += 1;
            continue;
        }
        let opts = AddOptions {
            root_folder_id: resolved_root_id,
            quality_profile_id: resolved_profile_id,
            monitored: Some(monitored),
            tags: vec!["outside-list".to_owned()],
            season_folder: Some(true),
            search_on_add: Some(entry.search_on_add && auto_grab_enabled),
        };
        match manager.add(&cand.media, &opts).await {
            Ok(_) => newly_added += 1,
            Err(err) => {
                add_failures += 1;
                if first_add_error.is_none() {
                    first_add_error = Some(format!("{}: {}", cand.media.title, err.message()));
                }
            }
        }
    }
    let partial_error = first_add_error
        .map(|reason| format!("{add_failures} item(s) could not be added ({reason})"));
    Ok((fetched_total, newly_added, already_present, partial_error))
}

async fn resolve_root_folder_id(
    root_folder_id: i64,
    store: Option<&flasharr_store::Store>,
    media_kind: MediaKind,
) -> Result<Option<i64>, flasharr_core::domain::CoreError> {
    if let Some(st) = store {
        let repo = flasharr_store::SqliteEmbeddedLibraryRepo::new(st.clone());
        let cat = match media_kind {
            MediaKind::Movie => CatalogMediaKind::Movie,
            MediaKind::Series => CatalogMediaKind::Series,
        };
        let folders = repo.list_root_folders(Some(cat)).await?;
        if let Some(found) = folders.iter().find(|f| f.id == root_folder_id) {
            return Ok(Some(found.id));
        }
        if let Some(first) = folders.first() {
            return Ok(Some(first.id));
        }
    }
    if root_folder_id > 0 {
        Ok(Some(root_folder_id))
    } else {
        Ok(None)
    }
}

async fn resolve_quality_profile_id(
    quality_profile_id: i64,
    store: Option<&flasharr_store::Store>,
    media_kind: MediaKind,
) -> Result<Option<i64>, flasharr_core::domain::CoreError> {
    if let Some(st) = store {
        let repo = flasharr_store::SqliteEmbeddedLibraryRepo::new(st.clone());
        let cat = match media_kind {
            MediaKind::Movie => CatalogMediaKind::Movie,
            MediaKind::Series => CatalogMediaKind::Series,
        };
        let profiles = repo.list_quality_profiles(Some(cat)).await?;
        if let Some(found) = profiles.iter().find(|p| p.id == quality_profile_id) {
            return Ok(Some(found.id));
        }
        if let Some(def) = profiles
            .iter()
            .find(|p| p.is_default)
            .or_else(|| profiles.first())
        {
            return Ok(Some(def.id));
        }
    }
    if quality_profile_id > 0 {
        Ok(Some(quality_profile_id))
    } else {
        Ok(None)
    }
}

async fn lookup_outside_list_secret(
    store: Option<&flasharr_store::Store>,
    secret_key: Option<&flasharr_store::SecretKey>,
    list_id: i64,
) -> Option<String> {
    let (st, key) = (store?, secret_key?);
    let secrets = flasharr_store::SqliteSecretStore::new(st.clone(), key.clone());
    SecretStore::get(&secrets, &outside_list_secret_scope(list_id), "api_key")
        .await
        .ok()
        .flatten()
        .map(|s| s.expose().to_owned())
}

async fn lookup_tmdb_secret(
    config: &crate::http::state::ConfigServices,
    store: Option<&flasharr_store::Store>,
    secret_key: Option<&flasharr_store::SecretKey>,
) -> Option<String> {
    let (st, key) = (store?, secret_key?);
    let secrets = flasharr_store::SqliteSecretStore::new(st.clone(), key.clone());
    let instances = config.plugins.list().await.ok()?;
    for inst in instances {
        if inst.plugin == "tmdb" && inst.enabled {
            if let Ok(Some(sec)) =
                flasharr_core::ports::SecretStore::get(&secrets, &inst.id, "api_key").await
            {
                return Some(sec.expose().to_owned());
            }
        }
    }
    None
}

fn normalize_media_kind(raw: &str) -> Result<String, ApiError> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "movie" | "movies" => Ok("movie".to_owned()),
        "series" | "tv" => Ok("series".to_owned()),
        other => Err(ApiError::bad_request(format!(
            "media_kind must be 'movie' or 'series', got '{other}'."
        ))),
    }
}

// ---- P0.6: "Finish the Collection" Incomplete Collections Shelf ------------

/// `GET /api/discovery/collections/incomplete`
pub async fn incomplete_collections(
    State(state): State<AppState>,
) -> Result<Json<Vec<IncompleteCollectionDto>>, ApiError> {
    let Some(repo) = state.embedded_library.as_ref() else {
        return Ok(Json(Vec::new()));
    };
    let svc = state.discovery()?;
    let collections = repo.list_collections().await?;
    let today_iso = crate::http::routes::discovery::format_iso_date_from_ms(now_ms());
    let mut out = Vec::new();
    for col in collections.into_iter().take(16) {
        if col.tmdb_id == 0 {
            continue;
        }
        let Ok(page) = svc.collection(col.tmdb_id).await else {
            continue;
        };
        if page.items.len() < 2 {
            continue;
        }
        let mut owned_count = 0u32;
        let mut released_total = 0u32;
        let mut missing_parts = Vec::new();
        for item in page.items {
            let in_lib = item
                .library
                .as_ref()
                .is_some_and(|lib| lib.has_file || lib.monitored);
            if in_lib {
                owned_count += 1;
                released_total += 1;
                continue;
            }
            // Skip unannounced or far-future sequels that have not been released yet.
            let is_released = item
                .summary
                .release_date
                .as_deref()
                .map(str::trim)
                .is_some_and(|d| d.len() >= 10 && d[..10] <= *today_iso);
            if is_released {
                released_total += 1;
                missing_parts.push(DiscoveryItemDto::from(item));
            }
        }
        if owned_count >= 1 && !missing_parts.is_empty() && released_total >= 2 {
            let header = page.header.unwrap_or_default();
            out.push(IncompleteCollectionDto {
                tmdb_collection_id: col.tmdb_id,
                name: header.name.unwrap_or(col.title),
                poster_path: header.poster.or(col.poster),
                backdrop_path: header.backdrop,
                owned_count,
                total_parts: released_total,
                missing_parts,
            });
        }
        if out.len() >= 6 {
            break;
        }
    }
    Ok(Json(out))
}
