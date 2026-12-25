//! Pure mapping and transaction helpers bridging [`super::SqliteEmbeddedLibraryRepo`]
//! to [`flasharr_core::app::embedded_arr::EmbeddedCatalogStore`].

use flasharr_core::{
    app::embedded_arr::store_port::{
        CatalogBlocklistEntry, CatalogCollection, CatalogDelayProfile, CatalogEpisode, CatalogFile,
        CatalogHistoryEntry, CatalogMediaKind as CoreFileMediaKind, CatalogMovie,
        CatalogQualityProfile, CatalogRootFolder, CatalogSeason, CatalogSeries, CatalogTag,
        HistoryEventType, WantedJob, WantedReason as CoreWantedReason,
        WantedState as CoreWantedState, WantedTargetKind as CoreWantedTargetKind,
    },
    domain::{media_probe::MediaProbeReport, release::normalize_vietnamese},
    ports::LibraryKind,
};
use rusqlite::{params, Connection};

use super::{
    helpers::{decode_string_list, encode_string_list},
    models::{
        BlocklistRecord, CatalogMediaKind as StoreMediaKind, CollectionRecord, DelayProfileRecord,
        EpisodeRecord, LibraryFileKind, LibraryFileRecord, MovieRecord, MovieStatus, ProfileKind,
        QualityProfileRecord, ReleaseHistoryEventType, ReleaseHistoryRecord, RootFolderRecord,
        SeasonRecord, SeriesRecord, SeriesStatus, SeriesType, TagRecord, WantedJobRecord,
        WantedReason as StoreWantedReason, WantedState as StoreWantedState,
        WantedTargetKind as StoreWantedTargetKind,
    },
};
use crate::error::DbError;

pub(super) fn to_catalog_root_folder(row: RootFolderRecord) -> CatalogRootFolder {
    CatalogRootFolder {
        id: row.id,
        kind: row.kind.to_library_kind(),
        path: row.path,
        created_at: row.created_at.millis(),
    }
}

pub(super) fn to_catalog_quality_profile(row: QualityProfileRecord) -> CatalogQualityProfile {
    let kind = match row.kind {
        ProfileKind::Movie => Some(LibraryKind::Radarr),
        ProfileKind::Series => Some(LibraryKind::Sonarr),
        ProfileKind::Any => None,
    };
    CatalogQualityProfile {
        id: row.id,
        kind,
        name: row.name,
        cutoff_quality: row.cutoff_quality,
        upgrade_allowed: row.upgrade_allowed,
        items: row.items,
        rules_json: row.rules_json,
        is_default: row.is_default,
        created_at: row.created_at.millis(),
        updated_at: row.updated_at.millis(),
    }
}

pub(super) fn to_profile_kind(kind: Option<LibraryKind>) -> ProfileKind {
    match kind {
        Some(LibraryKind::Radarr) => ProfileKind::Movie,
        Some(LibraryKind::Sonarr) => ProfileKind::Series,
        None => ProfileKind::Any,
    }
}

pub(super) fn to_catalog_delay_profile(row: DelayProfileRecord) -> CatalogDelayProfile {
    CatalogDelayProfile {
        id: row.id,
        name: row.name,
        preferred_protocol: row.preferred_protocol,
        delay_seconds: row.delay_seconds,
        created_at: row.created_at.millis(),
        updated_at: row.updated_at.millis(),
    }
}

pub(super) fn to_catalog_tag(row: TagRecord) -> CatalogTag {
    CatalogTag {
        id: row.id,
        label: row.label,
        created_at: row.created_at.millis(),
    }
}

pub(super) fn to_catalog_collection(row: CollectionRecord) -> CatalogCollection {
    CatalogCollection {
        id: row.id,
        tmdb_id: row.tmdb_id,
        title: row.title,
        monitored: row.monitored,
        root_folder_id: row.root_folder_id,
        quality_profile_id: row.quality_profile_id,
        overview: row.overview,
        poster: row.poster,
        movie_ids: row.movie_ids,
        updated_at: row.updated_at.millis(),
    }
}

pub(super) fn to_catalog_movie(row: MovieRecord) -> CatalogMovie {
    CatalogMovie {
        id: row.id,
        tmdb_id: row.tmdb_id,
        imdb_id: row.imdb_id,
        title: row.title,
        title_folded: row.title_folded,
        original_title: row.original_title,
        aliases: row.aliases,
        year: row.year,
        runtime_minutes: row.runtime_minutes,
        status: row.status.as_str().to_owned(),
        minimum_availability: row.minimum_availability.as_str().to_owned(),
        release_date_ms: row.release_date.map(|t| t.millis()),
        digital_date_ms: row.digital_date.map(|t| t.millis()),
        physical_date_ms: row.physical_date.map(|t| t.millis()),
        overview: row.overview,
        poster: row.poster,
        backdrop: row.backdrop,
        genres: row.genres,
        rating: row.rating,
        collection_id: row.collection_id,
        root_folder_id: row.root_folder_id,
        folder_path: row.folder_path,
        quality_profile_id: row.quality_profile_id,
        delay_profile_id: row.delay_profile_id,
        tags: row.tags,
        monitored: row.monitored,
        has_file: row.has_file,
        cutoff_met: row.cutoff_met,
        size_on_disk: row.size_on_disk,
        refreshed_at: row.refreshed_at.map(|t| t.millis()),
        created_at: row.created_at.millis(),
        updated_at: row.updated_at.millis(),
    }
}

pub(super) fn to_catalog_series(row: SeriesRecord) -> CatalogSeries {
    CatalogSeries {
        id: row.id,
        tvdb_id: row.tvdb_id,
        tmdb_id: row.tmdb_id,
        imdb_id: row.imdb_id,
        title: row.title,
        title_folded: row.title_folded,
        original_title: row.original_title,
        aliases: row.aliases,
        year: row.year,
        series_type: row.series_type.as_str().to_owned(),
        status: row.status.as_str().to_owned(),
        network: row.network,
        runtime_minutes: row.runtime_minutes,
        overview: row.overview,
        poster: row.poster,
        backdrop: row.backdrop,
        genres: row.genres,
        rating: row.rating,
        root_folder_id: row.root_folder_id,
        folder_path: row.folder_path,
        season_folder: row.season_folder,
        quality_profile_id: row.quality_profile_id,
        delay_profile_id: row.delay_profile_id,
        tags: row.tags,
        monitored: row.monitored,
        next_air_date_ms: row.next_air_date.map(|t| t.millis()),
        season_count: row.season_count,
        episode_file_count: row.episode_file_count,
        total_episode_count: row.total_episode_count,
        coverage_episode_count: row.coverage_episode_count,
        coverage_file_count: row.coverage_file_count,
        size_on_disk: row.size_on_disk,
        refreshed_at: row.refreshed_at.map(|t| t.millis()),
        created_at: row.created_at.millis(),
        updated_at: row.updated_at.millis(),
    }
}

pub(super) fn to_catalog_season(row: SeasonRecord) -> CatalogSeason {
    CatalogSeason {
        series_id: row.series_id,
        season_number: row.season_number,
        monitored: row.monitored,
        poster: row.poster,
        overview: row.overview,
    }
}

pub(super) fn to_catalog_episode(row: EpisodeRecord) -> CatalogEpisode {
    CatalogEpisode {
        id: row.id,
        series_id: row.series_id,
        season_number: row.season_number,
        episode_number: row.episode_number,
        absolute_number: row.absolute_number,
        title: row.title,
        overview: row.overview,
        air_date_ms: row.air_date.map(|t| t.millis()),
        air_date_utc: row.air_date_utc,
        monitored: row.monitored,
        has_file: row.has_file,
        cutoff_met: row.cutoff_met,
        file_id: row.file_id,
        updated_at: row.updated_at.millis(),
    }
}

pub(super) fn to_catalog_file(row: LibraryFileRecord) -> CatalogFile {
    let kind = match row.kind {
        LibraryFileKind::Movie => CoreFileMediaKind::Movie,
        LibraryFileKind::Episode => CoreFileMediaKind::Episode,
    };
    CatalogFile {
        id: row.id,
        kind,
        movie_id: row.movie_id,
        series_id: row.series_id,
        relative_path: row.relative_path,
        absolute_path: row.absolute_path,
        size_bytes: row.size_bytes,
        quality_name: row.quality_name,
        quality_score: row.quality_score,
        custom_format_score: row.custom_format_score,
        resolution: row.resolution,
        source: row.source,
        video_codec: row.video_codec,
        audio_codec: row.audio_codec,
        hdr_flags: row.hdr_flags,
        languages: row.languages,
        release_group: row.release_group,
        original_release: row.original_release,
        acquisition_id: row.acquisition_id,
        placed_kind: row.placed_kind,
        probed_json: row.probed_json,
        imported_at: row.imported_at.millis(),
    }
}

pub(super) fn to_wanted_job(row: WantedJobRecord) -> WantedJob {
    let kind = match row.kind {
        StoreWantedTargetKind::Movie => CoreWantedTargetKind::Movie,
        StoreWantedTargetKind::Season => CoreWantedTargetKind::Season,
        StoreWantedTargetKind::Episode => CoreWantedTargetKind::Episode,
    };
    let reason = match row.reason {
        StoreWantedReason::Missing => CoreWantedReason::Missing,
        StoreWantedReason::CutoffUnmet => CoreWantedReason::CutoffUnmet,
        StoreWantedReason::Upgrade => CoreWantedReason::Upgrade,
        StoreWantedReason::RetryAfterFail => CoreWantedReason::RetryAfterFail,
    };
    let state = match row.state {
        StoreWantedState::WaitingAirDate => CoreWantedState::WaitingAirDate,
        StoreWantedState::Wanted => CoreWantedState::Wanted,
        StoreWantedState::Searching => CoreWantedState::Searching,
        StoreWantedState::Held => CoreWantedState::Held,
        StoreWantedState::Grabbed => CoreWantedState::Grabbed,
        StoreWantedState::Paused => CoreWantedState::Paused,
    };
    WantedJob {
        id: row.id,
        target_key: row.target_key,
        kind,
        movie_id: row.movie_id,
        series_id: row.series_id,
        season_number: row.season_number,
        episode_number: row.episode_number,
        reason,
        state,
        eligible_at: row.eligible_at.millis(),
        last_searched_at: row.last_searched_at.map(|t| t.millis()),
        next_search_at: row.next_search_at.millis(),
        attempts: row.attempts,
        active_acq_id: row.active_acq_id,
        held_candidate_json: row.held_candidate_json,
        hold_until_ms: row.hold_until.map(|t| t.millis()),
        last_error: row.last_error,
        updated_at: row.updated_at.millis(),
    }
}

pub(super) fn wanted_target_str(kind: CoreWantedTargetKind) -> &'static str {
    match kind {
        CoreWantedTargetKind::Movie => "movie",
        CoreWantedTargetKind::Season => "season",
        CoreWantedTargetKind::Episode => "episode",
    }
}

pub(super) fn to_catalog_history(row: ReleaseHistoryRecord) -> CatalogHistoryEntry {
    let event_type = match row.event_type {
        ReleaseHistoryEventType::Grabbed => HistoryEventType::Grabbed,
        ReleaseHistoryEventType::Imported => HistoryEventType::Imported,
        ReleaseHistoryEventType::Upgraded => HistoryEventType::Upgraded,
        ReleaseHistoryEventType::Failed => HistoryEventType::Failed,
        ReleaseHistoryEventType::Deleted => HistoryEventType::Deleted,
        ReleaseHistoryEventType::Ignored => HistoryEventType::Ignored,
    };
    CatalogHistoryEntry {
        id: row.id,
        kind: row.kind.to_library_kind(),
        movie_id: row.movie_id,
        series_id: row.series_id,
        season_number: row.season_number,
        episode_number: row.episode_number,
        event_type,
        release_title: row.release_title,
        quality_name: row.quality_name,
        score: row.score,
        source_id: row.source_id,
        dedupe_key: row.dedupe_key,
        info_hash: row.info_hash,
        acquisition_id: row.acquisition_id,
        file_path: row.file_path,
        message: row.message,
        created_at: row.created_at.millis(),
    }
}

pub(super) fn to_catalog_blocklist(row: BlocklistRecord) -> CatalogBlocklistEntry {
    CatalogBlocklistEntry {
        id: row.id,
        kind: row.kind.to_library_kind(),
        movie_id: row.movie_id,
        series_id: row.series_id,
        release_title: row.release_title,
        quality_name: row.quality_name,
        dedupe_key: row.dedupe_key,
        info_hash: row.info_hash,
        reason: row.reason,
        expires_at: row.expires_at.map(|t| t.millis()),
        created_at: row.created_at.millis(),
    }
}

pub(super) fn normalize_movie_status_str(raw: &str) -> &'static str {
    MovieStatus::parse(raw.trim().to_ascii_lowercase().as_str())
        .unwrap_or(MovieStatus::Released)
        .as_str()
}

pub(super) fn normalize_series_type_str(raw: &str) -> &'static str {
    SeriesType::parse(raw.trim().to_ascii_lowercase().as_str())
        .unwrap_or(SeriesType::Standard)
        .as_str()
}

pub(super) fn normalize_series_status_str(raw: &str) -> &'static str {
    SeriesStatus::parse(raw.trim().to_ascii_lowercase().as_str())
        .unwrap_or(SeriesStatus::Continuing)
        .as_str()
}

pub(super) fn fold_or_keep(folded: &str, title: &str) -> String {
    if !folded.trim().is_empty() {
        return folded.to_owned();
    }
    normalize_vietnamese(title)
        .chars()
        .filter(|c| c.is_alphanumeric() || c.is_whitespace())
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

pub(super) fn store_kind(kind: LibraryKind) -> StoreMediaKind {
    StoreMediaKind::from(kind)
}

/// Rewrites or removes `old_label` inside `tags_json` on `library_movies` and `library_series`.
pub(super) fn rewrite_tag_across_titles(
    conn: &Connection,
    old_label: &str,
    replacement: Option<&str>,
) -> Result<(), DbError> {
    for table in ["library_movies", "library_series"] {
        let select_sql = format!("SELECT id, tags_json FROM {table}");
        let mut stmt = conn.prepare(&select_sql)?;
        let rows = stmt
            .query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?
            .collect::<Result<Vec<_>, _>>()?;
        drop(stmt);
        let update_sql = format!("UPDATE {table} SET tags_json = ?2 WHERE id = ?1");
        for (id, raw) in rows {
            let mut tags = decode_string_list(&raw, "tags_json")?;
            let mut dirty = false;
            match replacement {
                Some(new_lbl) => {
                    for tag in &mut tags {
                        if tag.eq_ignore_ascii_case(old_label) {
                            *tag = new_lbl.to_owned();
                            dirty = true;
                        }
                    }
                }
                None => {
                    let before = tags.len();
                    tags.retain(|t| !t.eq_ignore_ascii_case(old_label));
                    dirty = tags.len() != before;
                }
            }
            if dirty {
                conn.execute(&update_sql, params![id, encode_string_list(&tags)?])?;
            }
        }
    }
    Ok(())
}

/// Records embedded subtitle tracks discovered in `probed_json` into `library_subtitles`.
pub(super) fn sync_embedded_subtitles_tx(
    conn: &Connection,
    file_id: i64,
    probed_json: &str,
    now_ms: i64,
) -> Result<(), DbError> {
    if probed_json.trim().is_empty() || probed_json.trim() == "{}" {
        return Ok(());
    }
    let Ok(report) = serde_json::from_str::<MediaProbeReport>(probed_json) else {
        return Ok(());
    };
    conn.execute(
        "DELETE FROM library_subtitles WHERE file_id = ?1 AND format = 'embedded'",
        [file_id],
    )?;
    for track in &report.subtitle_tracks {
        let lang = track
            .language
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("und");
        conn.execute(
            "INSERT INTO library_subtitles (
                 file_id, language, format, path, provider, score,
                 hearing_impaired, forced, created_at
             ) VALUES (?1, ?2, 'embedded', NULL, 'embedded', 100, ?3, ?4, ?5)",
            params![
                file_id,
                lang,
                i64::from(track.hearing_impaired),
                i64::from(track.forced),
                now_ms
            ],
        )?;
    }
    Ok(())
}
