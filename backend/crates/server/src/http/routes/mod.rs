//! Route handlers, one module per resource, and the route table.
//!
//! [`table`] is the only place API routes are registered. The router is built
//! from it, and the router-walk test calls every entry without a session.

pub mod acquisitions;
pub mod auth;
#[cfg(test)]
mod auth_tests;
pub(crate) mod bazarr_catalog;
pub mod capabilities;
pub mod catalog;
pub mod discovery;
pub mod dubbing;
pub mod health;
pub mod images;
pub mod library_admin;
pub mod library_config;
pub mod library_migrate;
pub mod library_read;
pub mod library_write;
pub mod p0_features;
pub mod plugins;
pub mod searches;
pub mod settings;
pub mod setup;
pub mod sources;
pub mod subtitles;
pub mod system_doctor;
pub mod system_logs;

use axum::{
    handler::Handler,
    http::Method,
    routing::{MethodFilter, MethodRouter, on},
};

use super::state::AppState;

/// HTTP methods the API uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Verb {
    Get,
    Post,
    Put,
    Patch,
    Delete,
}

impl Verb {
    /// The HTTP method.
    pub fn method(self) -> Method {
        match self {
            Self::Get => Method::GET,
            Self::Post => Method::POST,
            Self::Put => Method::PUT,
            Self::Patch => Method::PATCH,
            Self::Delete => Method::DELETE,
        }
    }

    fn filter(self) -> MethodFilter {
        match self {
            Self::Get => MethodFilter::GET,
            Self::Post => MethodFilter::POST,
            Self::Put => MethodFilter::PUT,
            Self::Patch => MethodFilter::PATCH,
            Self::Delete => MethodFilter::DELETE,
        }
    }
}

/// One API route: method, path pattern and handler.
pub struct RouteEntry {
    pub verb: Verb,
    pub path: &'static str,
    pub handler: MethodRouter<AppState>,
}

/// Builds an entry whose handler answers only the given method.
pub fn entry<H, T>(verb: Verb, path: &'static str, handler: H) -> RouteEntry
where
    H: Handler<T, AppState>,
    T: 'static,
{
    RouteEntry {
        verb,
        path,
        handler: on(verb.filter(), handler),
    }
}

/// Every API route of this build. Later tasks append their entries here.
pub fn table() -> Vec<RouteEntry> {
    let mut entries = core_routes();
    entries.extend(settings_and_plugin_routes());
    entries.extend(acquisition_routes());
    entries.extend(auth_routes());
    entries.extend(catalog_routes());
    entries.extend(search_routes());
    entries.extend(source_routes());
    entries.extend(library_routes());
    entries.extend(bazarr_catalog::routes());
    entries.extend(library_admin_routes());
    entries.extend(library_config_routes());
    entries.extend(library_migrate_routes());
    entries.extend(discovery_routes());
    entries.extend(dubbing_routes());
    entries.extend(image_routes());
    entries.extend(subtitle_routes());
    entries.extend(system_routes());
    entries
}

/// The library API: what Sonarr and Radarr hold (M5-5, ADR 0010) and the
/// write surface Flasharr drives them through (M7-10, ADR 0013).
fn library_routes() -> Vec<RouteEntry> {
    vec![
        entry(Verb::Get, "/api/library/movies", library_read::movies),
        entry(
            Verb::Get,
            "/api/library/movies/:id",
            library_read::one_movie,
        ),
        entry(Verb::Get, "/api/library/series", library_read::series),
        entry(
            Verb::Get,
            "/api/library/series/:id",
            library_read::one_series,
        ),
        entry(Verb::Get, "/api/library/calendar", library_read::calendar),
        // --- M7-10 writes ---
        entry(Verb::Post, "/api/library/series", library_write::add_series),
        entry(Verb::Post, "/api/library/movies", library_write::add_movies),
        entry(
            Verb::Patch,
            "/api/library/series/:id",
            library_write::edit_series,
        ),
        entry(
            Verb::Patch,
            "/api/library/movies/:id",
            library_write::edit_movies,
        ),
        entry(
            Verb::Delete,
            "/api/library/series/:id",
            library_write::remove_series,
        ),
        entry(
            Verb::Delete,
            "/api/library/movies/:id",
            library_write::remove_movies,
        ),
        entry(
            Verb::Post,
            "/api/library/series/editor",
            library_write::bulk_edit_series,
        ),
        entry(
            Verb::Post,
            "/api/library/movies/editor",
            library_write::bulk_edit_movies,
        ),
        entry(
            Verb::Delete,
            "/api/library/series/editor",
            library_write::bulk_delete_series,
        ),
        entry(
            Verb::Delete,
            "/api/library/movies/editor",
            library_write::bulk_delete_movies,
        ),
        entry(
            Verb::Put,
            "/api/library/series/:id/monitor",
            library_write::monitor,
        ),
        entry(
            Verb::Post,
            "/api/library/series/:id/search",
            library_write::search_series,
        ),
        entry(
            Verb::Post,
            "/api/library/movies/:id/search",
            library_write::search_movies,
        ),
        entry(
            Verb::Post,
            "/api/library/series/:id/refresh",
            library_write::refresh_series,
        ),
        entry(
            Verb::Post,
            "/api/library/movies/:id/refresh",
            library_write::refresh_movies,
        ),
        entry(
            Verb::Post,
            "/api/library/series/:id/rename",
            library_write::rename_series,
        ),
        entry(
            Verb::Post,
            "/api/library/movies/:id/rename",
            library_write::rename_movies,
        ),
        entry(
            Verb::Post,
            "/api/library/series/import",
            library_write::import_series,
        ),
        entry(
            Verb::Post,
            "/api/library/movies/import",
            library_write::import_movies,
        ),
        entry(
            Verb::Delete,
            "/api/library/series/files/:id",
            library_write::remove_file_series,
        ),
        entry(
            Verb::Delete,
            "/api/library/movies/files/:id",
            library_write::remove_file_movies,
        ),
    ]
}

/// The library admin API: instance-level operations (M7-11, ADR 0013).
fn library_admin_routes() -> Vec<RouteEntry> {
    vec![
        entry(Verb::Get, "/api/arr/queue", library_admin::queue),
        entry(
            Verb::Delete,
            "/api/arr/queue/:id",
            library_admin::remove_queue_item,
        ),
        entry(
            Verb::Post,
            "/api/arr/queue/grab/:id",
            library_admin::grab_queue_item,
        ),
        entry(
            Verb::Post,
            "/api/arr/queue/sweep",
            library_admin::queue_sweep,
        ),
        entry(Verb::Get, "/api/arr/history", library_admin::history),
        entry(
            Verb::Post,
            "/api/arr/history/:id/failed",
            library_admin::mark_history_failed,
        ),
        entry(Verb::Get, "/api/arr/blocklist", library_admin::blocklist),
        entry(
            Verb::Delete,
            "/api/arr/blocklist/:id",
            library_admin::remove_blocklist_item,
        ),
        entry(
            Verb::Delete,
            "/api/arr/blocklist",
            library_admin::clear_blocklist,
        ),
        entry(
            Verb::Get,
            "/api/arr/wanted/missing",
            library_admin::wanted_missing,
        ),
        entry(
            Verb::Get,
            "/api/arr/wanted/cutoff",
            library_admin::wanted_cutoff,
        ),
        entry(
            Verb::Post,
            "/api/arr/wanted/search",
            library_admin::wanted_search,
        ),
        entry(Verb::Get, "/api/arr/disk-space", library_admin::disk_space),
        entry(Verb::Get, "/api/arr/health", library_admin::health),
        entry(Verb::Get, "/api/arr/status", library_admin::status),
        entry(Verb::Get, "/api/arr/tasks", library_admin::tasks),
        entry(Verb::Post, "/api/arr/tasks/run", library_admin::run_task),
        entry(Verb::Post, "/api/library/sync", library_admin::sync),
    ]
}

/// Library configuration: root folders, quality/delay profiles, tags,
/// Radarr collections (M7-12, ADR 0013).
fn library_config_routes() -> Vec<RouteEntry> {
    vec![
        entry(
            Verb::Get,
            "/api/arr/config/root-folders",
            library_config::root_folders,
        ),
        entry(
            Verb::Post,
            "/api/arr/config/root-folders",
            library_config::add_root_folder,
        ),
        entry(
            Verb::Delete,
            "/api/arr/config/root-folders/:id",
            library_config::delete_root_folder,
        ),
        entry(
            Verb::Get,
            "/api/arr/config/quality-profiles",
            library_config::quality_profiles,
        ),
        entry(
            Verb::Post,
            "/api/arr/config/quality-profiles",
            library_config::save_quality_profile,
        ),
        entry(
            Verb::Delete,
            "/api/arr/config/quality-profiles/:id",
            library_config::delete_quality_profile,
        ),
        entry(
            Verb::Get,
            "/api/arr/config/delay-profiles",
            library_config::delay_profiles,
        ),
        entry(
            Verb::Post,
            "/api/arr/config/delay-profiles",
            library_config::save_delay_profile,
        ),
        entry(
            Verb::Delete,
            "/api/arr/config/delay-profiles/:id",
            library_config::delete_delay_profile,
        ),
        entry(Verb::Get, "/api/arr/config/tags", library_config::tags),
        entry(Verb::Post, "/api/arr/config/tags", library_config::add_tag),
        entry(
            Verb::Put,
            "/api/arr/config/tags/:id",
            library_config::rename_tag,
        ),
        entry(
            Verb::Delete,
            "/api/arr/config/tags/:id",
            library_config::delete_tag,
        ),
        entry(
            Verb::Get,
            "/api/arr/config/collections",
            library_config::collections,
        ),
        entry(
            Verb::Put,
            "/api/arr/config/collections/:id",
            library_config::update_collection,
        ),
        entry(
            Verb::Put,
            "/api/arr/config/collections",
            library_config::bulk_update_collections,
        ),
        entry(
            Verb::Get,
            "/api/arr/config/quality-profiles/:id/rules",
            p0_features::get_profile_rules,
        ),
        entry(
            Verb::Put,
            "/api/arr/config/quality-profiles/:id/rules",
            p0_features::put_profile_rules,
        ),
        entry(
            Verb::Get,
            "/api/arr/config/trash-guides/presets",
            p0_features::list_trash_presets,
        ),
        entry(
            Verb::Post,
            "/api/arr/config/quality-profiles/:id/trash-sync",
            p0_features::sync_trash_into_profile,
        ),
        entry(Verb::Get, "/api/arr/lists", p0_features::list_outside_lists),
        entry(
            Verb::Post,
            "/api/arr/lists",
            p0_features::create_outside_list,
        ),
        entry(
            Verb::Put,
            "/api/arr/lists/:id",
            p0_features::update_outside_list,
        ),
        entry(
            Verb::Delete,
            "/api/arr/lists/:id",
            p0_features::delete_outside_list,
        ),
        entry(
            Verb::Post,
            "/api/arr/lists/:id/sync",
            p0_features::sync_outside_list_now,
        ),
    ]
}

/// 1-click external Sonarr/Radarr migration and existing-disk library scan
/// (KR4.2 & KR4.3).
fn library_migrate_routes() -> Vec<RouteEntry> {
    vec![
        entry(
            Verb::Post,
            "/api/library/migrate/arr/preview",
            library_migrate::preview_arr,
        ),
        entry(
            Verb::Post,
            "/api/library/migrate/arr",
            library_migrate::execute_arr,
        ),
        entry(Verb::Post, "/api/library/scan", library_migrate::scan_disk),
    ]
}

/// The discovery API: browse media with library state (M7-1).
fn discovery_routes() -> Vec<RouteEntry> {
    vec![
        entry(Verb::Get, "/api/discovery/trending", discovery::trending),
        entry(Verb::Get, "/api/discovery/popular", discovery::popular),
        entry(Verb::Get, "/api/discovery/discover", discovery::discover),
        entry(Verb::Get, "/api/discovery/search", discovery::search),
        entry(
            Verb::Get,
            "/api/discovery/movie/:id",
            discovery::movie_detail,
        ),
        entry(
            Verb::Get,
            "/api/discovery/series/:id",
            discovery::series_detail,
        ),
        entry(
            Verb::Get,
            "/api/discovery/related/:kind/:id",
            discovery::related,
        ),
        entry(
            Verb::Get,
            "/api/discovery/movie/:id/credits",
            discovery::movie_credits,
        ),
        entry(
            Verb::Get,
            "/api/discovery/series/:id/season/:season",
            discovery::season_detail,
        ),
        entry(
            Verb::Get,
            "/api/discovery/series/:id/season/:season/credits",
            discovery::season_credits,
        ),
        entry(
            Verb::Get,
            "/api/discovery/series/:id/season/:season/episode/:episode/credits",
            discovery::episode_credits,
        ),
        entry(
            Verb::Get,
            "/api/discovery/tv/resolve/:id",
            discovery::resolve_tv,
        ),
        entry(Verb::Get, "/api/discovery/calendar", discovery::calendar),
        entry(
            Verb::Get,
            "/api/discovery/calendar/feed-token",
            discovery::calendar_feed_token,
        ),
        entry(
            Verb::Get,
            "/api/discovery/calendar.ics",
            discovery::calendar_ics,
        ),
        entry(
            Verb::Get,
            "/api/discovery/trailer/:kind/:id",
            discovery::trailer,
        ),
        entry(
            Verb::Get,
            "/api/discovery/collections/incomplete",
            p0_features::incomplete_collections,
        ),
        entry(
            Verb::Get,
            "/api/discovery/collection/:id",
            discovery::collection,
        ),
    ]
}

/// Dubarr V2 BFF proxy routes (all behind `require_session`, never public).
fn dubbing_routes() -> Vec<RouteEntry> {
    vec![
        entry(Verb::Get, "/api/dubbing/settings", dubbing::get_settings),
        entry(Verb::Put, "/api/dubbing/settings", dubbing::put_settings),
        entry(Verb::Get, "/api/dubbing/health", dubbing::health),
        entry(
            Verb::Post,
            "/api/dubbing/scope/expand",
            dubbing::expand_scope,
        ),
        entry(Verb::Get, "/api/dubbing/voices", dubbing::voices),
        entry(
            Verb::Get,
            "/api/dubbing/voices/:voice_id/sample.mp3",
            dubbing::voice_sample,
        ),
        entry(
            Verb::Post,
            "/api/dubbing/probe-status",
            dubbing::probe_status,
        ),
        entry(
            Verb::Get,
            "/api/dubbing/rosters/:scope_key",
            dubbing::get_roster,
        ),
        entry(
            Verb::Put,
            "/api/dubbing/rosters/:scope_key",
            dubbing::put_roster,
        ),
        entry(
            Verb::Post,
            "/api/dubbing/rosters/:scope_key/sync",
            dubbing::sync_roster,
        ),
        entry(
            Verb::Get,
            "/api/dubbing/voice-mappings/:scope_key",
            dubbing::get_voice_mapping,
        ),
        entry(
            Verb::Post,
            "/api/dubbing/voice-mappings/:scope_key",
            dubbing::create_voice_mapping,
        ),
        entry(
            Verb::Get,
            "/api/dubbing/voice-mappings/:scope_key/resolve",
            dubbing::resolve_voice_mapping,
        ),
        entry(Verb::Post, "/api/dubbing/batches/plan", dubbing::plan_batch),
        entry(
            Verb::Post,
            "/api/dubbing/batches/reorder",
            dubbing::reorder_batches,
        ),
        entry(Verb::Get, "/api/dubbing/batches", dubbing::list_batches),
        entry(
            Verb::Get,
            "/api/dubbing/batches/:batch_id",
            dubbing::get_batch,
        ),
        entry(
            Verb::Post,
            "/api/dubbing/batches/:batch_id/jobs/reorder",
            dubbing::reorder_batch_jobs,
        ),
        entry(
            Verb::Put,
            "/api/dubbing/batches/:batch_id/casting",
            dubbing::update_batch_casting,
        ),
        entry(
            Verb::Post,
            "/api/dubbing/batches/:batch_id/approve",
            dubbing::approve_batch,
        ),
        entry(
            Verb::Post,
            "/api/dubbing/batches/:batch_id/cancel",
            dubbing::cancel_batch,
        ),
        entry(
            Verb::Post,
            "/api/dubbing/batches/:batch_id/pause",
            dubbing::pause_batch,
        ),
        entry(
            Verb::Post,
            "/api/dubbing/batches/:batch_id/resume",
            dubbing::resume_batch,
        ),
        entry(
            Verb::Get,
            "/api/dubbing/jobs/:job_id/cues",
            dubbing::get_job_cues,
        ),
        entry(
            Verb::Patch,
            "/api/dubbing/jobs/:job_id/cues",
            dubbing::patch_job_cues,
        ),
        entry(
            Verb::Get,
            "/api/dubbing/jobs/:job_id/review-items",
            dubbing::get_review_items,
        ),
        entry(
            Verb::Get,
            "/api/dubbing/jobs/:job_id/speakers/:speaker_file",
            dubbing::speaker_audio,
        ),
        entry(
            Verb::Post,
            "/api/dubbing/jobs/:job_id/preview",
            dubbing::preview_job,
        ),
        entry(
            Verb::Get,
            "/api/dubbing/jobs/:job_id/voice-recommendations",
            dubbing::voice_recommendations,
        ),
        entry(
            Verb::Get,
            "/api/dubbing/jobs/:job_id/export.vtt",
            dubbing::export_vtt,
        ),
        entry(
            Verb::Get,
            "/api/dubbing/jobs/:job_id/export.srt",
            dubbing::export_srt,
        ),
        entry(
            Verb::Delete,
            "/api/dubbing/artifacts",
            dubbing::delete_artifacts,
        ),
        entry(
            Verb::Get,
            "/api/dubbing/glossaries/:scope_key",
            dubbing::get_glossary,
        ),
        entry(
            Verb::Put,
            "/api/dubbing/glossaries/:scope_key",
            dubbing::put_glossary,
        ),
        entry(
            Verb::Get,
            "/api/dubbing/casting-profiles/:scope_key",
            dubbing::get_casting_profile,
        ),
        entry(
            Verb::Put,
            "/api/dubbing/casting-profiles/:scope_key",
            dubbing::put_casting_profile,
        ),
        entry(
            Verb::Get,
            "/api/dubbing/capabilities",
            dubbing::capabilities,
        ),
        entry(
            Verb::Get,
            "/api/dubbing/runtime-settings",
            dubbing::get_runtime_settings,
        ),
        entry(
            Verb::Put,
            "/api/dubbing/runtime-settings",
            dubbing::put_runtime_settings,
        ),
        entry(Verb::Get, "/api/dubbing/jobs", dubbing::list_jobs),
        entry(Verb::Post, "/api/dubbing/jobs/plan", dubbing::plan_job),
        entry(Verb::Get, "/api/dubbing/jobs/:job_id", dubbing::get_job),
        entry(
            Verb::Put,
            "/api/dubbing/jobs/:job_id/casting",
            dubbing::update_job_casting,
        ),
        entry(
            Verb::Post,
            "/api/dubbing/jobs/:job_id/approve",
            dubbing::approve_job,
        ),
        entry(
            Verb::Post,
            "/api/dubbing/jobs/:job_id/cancel",
            dubbing::cancel_job,
        ),
        entry(
            Verb::Post,
            "/api/dubbing/jobs/:job_id/pause",
            dubbing::pause_job,
        ),
        entry(
            Verb::Post,
            "/api/dubbing/jobs/:job_id/resume",
            dubbing::resume_job,
        ),
        entry(
            Verb::Post,
            "/api/dubbing/queue/bulk",
            dubbing::bulk_queue_action,
        ),
        entry(
            Verb::Post,
            "/api/dubbing/jobs/:job_id/retry",
            dubbing::retry_job,
        ),
        entry(
            Verb::Post,
            "/api/dubbing/jobs/:job_id/reconcile-tts",
            dubbing::reconcile_job_tts,
        ),
        entry(
            Verb::Delete,
            "/api/dubbing/jobs/:job_id",
            dubbing::delete_job,
        ),
        entry(
            Verb::Delete,
            "/api/dubbing/batches/:batch_id",
            dubbing::delete_batch,
        ),
        entry(
            Verb::Get,
            "/api/dubbing/jobs/:job_id/cues/:cue_id/original.wav",
            dubbing::cue_original_audio,
        ),
        entry(
            Verb::Get,
            "/api/dubbing/jobs/:job_id/cues/:cue_id/dub.wav",
            dubbing::cue_dub_audio,
        ),
        entry(
            Verb::Post,
            "/api/dubbing/jobs/:job_id/cues/:cue_id/resynth",
            dubbing::resynth_cue,
        ),
        entry(
            Verb::Get,
            "/api/dubbing/series-policies",
            dubbing::list_series_policies,
        ),
        entry(
            Verb::Get,
            "/api/dubbing/series-policies/:scope_key",
            dubbing::get_series_policy,
        ),
        entry(
            Verb::Put,
            "/api/dubbing/series-policies/:scope_key",
            dubbing::put_series_policy,
        ),
        entry(
            Verb::Delete,
            "/api/dubbing/series-policies/:scope_key",
            dubbing::delete_series_policy,
        ),
        entry(
            Verb::Post,
            "/api/dubbing/wizard/preflight",
            dubbing::wizard_preflight,
        ),
        entry(
            Verb::Post,
            "/api/dubbing/wizard/casting",
            dubbing::wizard_casting,
        ),
        entry(
            Verb::Post,
            "/api/dubbing/wizard/infer-genre",
            dubbing::wizard_infer_genre,
        ),
        entry(
            Verb::Patch,
            "/api/dubbing/jobs/:job_id/downstream-options",
            dubbing::patch_job_downstream_options,
        ),
        entry(
            Verb::Patch,
            "/api/dubbing/batches/:batch_id/pending-options",
            dubbing::patch_batch_pending_options,
        ),
        entry(
            Verb::Get,
            "/api/dubbing/providers/llm/models",
            dubbing::provider_llm_models,
        ),
        entry(
            Verb::Post,
            "/api/dubbing/providers/llm/test",
            dubbing::provider_llm_test,
        ),
        entry(
            Verb::Get,
            "/api/dubbing/providers/tts/models",
            dubbing::provider_tts_models,
        ),
        entry(
            Verb::Post,
            "/api/dubbing/providers/tts/test",
            dubbing::provider_tts_test,
        ),
        entry(
            Verb::Get,
            "/api/dubbing/series-bible/:scope_key",
            dubbing::get_series_bible,
        ),
        entry(
            Verb::Put,
            "/api/dubbing/series-bible/:scope_key",
            dubbing::put_series_bible,
        ),
        entry(
            Verb::Post,
            "/api/dubbing/series-bible/:scope_key/regenerate",
            dubbing::regenerate_series_bible,
        ),
        entry(Verb::Get, "/api/dubbing/titles", dubbing::list_titles),
        entry(
            Verb::Post,
            "/api/dubbing/titles/initialize",
            dubbing::initialize_title,
        ),
        entry(
            Verb::Post,
            "/api/dubbing/titles/:scope_key/evolve",
            dubbing::evolve_title,
        ),
        entry(
            Verb::Get,
            "/api/dubbing/titles/:scope_key/subtitles",
            dubbing::list_title_subtitles,
        ),
        entry(
            Verb::Patch,
            "/api/dubbing/titles/:scope_key/subtitles/:entry_id/approve",
            dubbing::approve_title_subtitle,
        ),
        entry(
            Verb::Get,
            "/api/dubbing/titles/:scope_key",
            dubbing::get_title,
        ),
        entry(
            Verb::Put,
            "/api/dubbing/titles/:scope_key",
            dubbing::put_title,
        ),
        entry(
            Verb::Get,
            "/api/dubbing/jobs/:job_id/subtitles/vi.srt",
            dubbing::job_archived_vi_srt,
        ),
        entry(
            Verb::Post,
            "/api/dubbing/subtitles/generate",
            dubbing::generate_subtitles,
        ),
        entry(
            Verb::Post,
            "/api/dubbing/jobs/:job_id/remix",
            dubbing::remix_job,
        ),
    ]
}

/// Image proxy for TMDB images (M7-1).
fn image_routes() -> Vec<RouteEntry> {
    vec![entry(
        Verb::Get,
        "/api/images/:size/*path",
        images::proxy_image,
    )]
}

/// Embedded Bazarr-lite subtitle inspection, search, download, and auto-fetch (`KR4.2`, `adr/0020`).
fn subtitle_routes() -> Vec<RouteEntry> {
    vec![
        entry(
            Verb::Get,
            "/api/subtitles/file/:file_id",
            subtitles::file_tracks,
        ),
        entry(Verb::Post, "/api/subtitles/search", subtitles::search),
        entry(Verb::Post, "/api/subtitles/download", subtitles::download),
        entry(
            Verb::Post,
            "/api/subtitles/auto/:file_id",
            subtitles::auto_ensure,
        ),
    ]
}

/// Live server log ring buffer and root filesystem storage readouts (KR1.4).
fn system_routes() -> Vec<RouteEntry> {
    vec![
        entry(Verb::Get, "/api/system/logs", system_logs::logs),
        entry(Verb::Get, "/api/system/storage", system_logs::storage),
        entry(Verb::Get, "/api/system/doctor", system_doctor::doctor),
        entry(Verb::Get, "/api/system/telemetry", system_doctor::telemetry),
    ]
}

/// The search API: one session per search, its events on `search:<id>`.
/// S2S Get-Source & Materialize API (ADR-0021). Authenticated.
fn source_routes() -> Vec<RouteEntry> {
    vec![
        entry(Verb::Get, "/api/youtube/search", youtube::search),
        entry(Verb::Get, "/api/youtube/video/:id", youtube::video),
        entry(
            Verb::Get,
            "/api/youtube/transcript/:id",
            youtube::transcript,
        ),
        entry(Verb::Post, "/api/youtube/test", youtube::test),
        entry(Verb::Get, "/api/sources/lookup", sources::lookup),
        entry(Verb::Post, "/api/sources/materialize", sources::materialize),
    ]
}

fn search_routes() -> Vec<RouteEntry> {
    vec![
        entry(Verb::Post, "/api/searches", searches::start),
        entry(Verb::Get, "/api/searches/:id", searches::status),
        entry(
            Verb::Get,
            "/api/searches/:id/verdicts",
            p0_features::search_verdicts,
        ),
        entry(Verb::Delete, "/api/searches/:id", searches::cancel),
        entry(Verb::Post, "/api/searches/:id/grab", searches::grab),
    ]
}

/// The catalog API: folder sources and the sync status.
fn catalog_routes() -> Vec<RouteEntry> {
    vec![
        entry(Verb::Get, "/api/catalog/sources", catalog::list_sources),
        entry(Verb::Post, "/api/catalog/sources", catalog::add_source),
        entry(
            Verb::Post,
            "/api/catalog/sources/import",
            catalog::import_sources,
        ),
        entry(
            Verb::Delete,
            "/api/catalog/sources/:id",
            catalog::remove_source,
        ),
        entry(Verb::Get, "/api/catalog/sync-status", catalog::sync_status),
        entry(Verb::Post, "/api/catalog/sync", catalog::sync_now),
    ]
}

/// Health, capabilities and the realtime feed.
fn core_routes() -> Vec<RouteEntry> {
    vec![
        entry(Verb::Get, "/api/health", health::health),
        entry(Verb::Get, "/api/capabilities", capabilities::capabilities),
        entry(Verb::Get, "/api/ws", crate::http::ws::upgrade),
    ]
}

/// Typed settings sections and plugin instances.
fn settings_and_plugin_routes() -> Vec<RouteEntry> {
    vec![
        entry(Verb::Get, "/api/settings/:section", settings::get_section),
        entry(Verb::Put, "/api/settings/:section", settings::put_section),
        entry(Verb::Get, "/api/plugins", plugins::list_plugins),
        entry(
            Verb::Post,
            "/api/plugins/stremio/manifest",
            plugins::inspect_stremio_manifest,
        ),
        entry(
            Verb::Post,
            "/api/plugins/:plugin/test",
            plugins::test_unsaved,
        ),
        entry(Verb::Get, "/api/plugin-instances", plugins::list_instances),
        entry(
            Verb::Post,
            "/api/plugin-instances",
            plugins::create_instance,
        ),
        entry(
            Verb::Get,
            "/api/plugin-instances/:id",
            plugins::get_instance,
        ),
        entry(
            Verb::Put,
            "/api/plugin-instances/:id",
            plugins::update_instance,
        ),
        entry(
            Verb::Delete,
            "/api/plugin-instances/:id",
            plugins::delete_instance,
        ),
        entry(
            Verb::Post,
            "/api/plugin-instances/:id/test",
            plugins::test_instance,
        ),
        entry(
            Verb::Post,
            "/api/plugin-instances/:id/stremio-sync",
            plugins::sync_stremio_instance,
        ),
        entry(
            Verb::Get,
            "/api/providers/status",
            plugins::provider_statuses,
        ),
        entry(
            Verb::Post,
            "/api/alerts/:id/test",
            p0_features::test_alert_channel,
        ),
    ]
}

/// The acquisitions API: the list, one row, creation and the actions on it.
fn acquisition_routes() -> Vec<RouteEntry> {
    vec![
        entry(Verb::Get, "/api/acquisitions", acquisitions::list),
        entry(Verb::Post, "/api/acquisitions", acquisitions::create),
        entry(Verb::Post, "/api/acquisitions/batch", acquisitions::batch),
        entry(Verb::Get, "/api/acquisitions/:id", acquisitions::get),
        entry(Verb::Delete, "/api/acquisitions/:id", acquisitions::remove),
        entry(
            Verb::Post,
            "/api/acquisitions/:id/pause",
            acquisitions::pause,
        ),
        entry(
            Verb::Post,
            "/api/acquisitions/:id/resume",
            acquisitions::resume,
        ),
        entry(
            Verb::Post,
            "/api/acquisitions/:id/cancel",
            acquisitions::cancel,
        ),
        entry(
            Verb::Post,
            "/api/acquisitions/:id/retry",
            acquisitions::retry,
        ),
        entry(
            Verb::Post,
            "/api/acquisitions/:id/files/retry-import",
            acquisitions::retry_file_import,
        ),
        entry(
            Verb::Post,
            "/api/acquisitions/:id/retry-placement",
            acquisitions::retry_placement,
        ),
        entry(
            Verb::Get,
            "/api/acquisitions/:id/evaluate",
            acquisitions::evaluate,
        ),
        entry(
            Verb::Post,
            "/api/acquisitions/:id/evaluate/resolve",
            acquisitions::resolve_evaluation,
        ),
        entry(
            Verb::Get,
            "/api/acquisitions/:id/torrent",
            acquisitions::torrent_info,
        ),
        entry(
            Verb::Post,
            "/api/acquisitions/:id/torrent/reannounce",
            acquisitions::torrent_reannounce,
        ),
        entry(
            Verb::Post,
            "/api/acquisitions/:id/torrent/recheck",
            acquisitions::torrent_recheck,
        ),
        entry(
            Verb::Post,
            "/api/acquisitions/:id/torrent/stop-seeding",
            acquisitions::torrent_stop_seeding,
        ),
    ]
}

/// Setup and the account.
fn auth_routes() -> Vec<RouteEntry> {
    vec![
        entry(Verb::Get, "/api/setup/status", setup::status),
        entry(Verb::Post, "/api/setup", setup::setup),
        entry(Verb::Post, "/api/auth/login", auth::login),
        entry(Verb::Post, "/api/auth/logout", auth::logout),
        entry(Verb::Get, "/api/auth/me", auth::me),
        entry(Verb::Put, "/api/auth/password", auth::change_password),
        entry(Verb::Get, "/api/auth/api-key", auth::api_key_status),
        entry(Verb::Post, "/api/auth/api-key/rotate", auth::rotate_api_key),
        entry(Verb::Get, "/api/auth/users", auth::list_users),
        entry(Verb::Post, "/api/auth/users", auth::create_viewer),
        entry(
            Verb::Put,
            "/api/auth/users/:id/password",
            auth::reset_viewer_password,
        ),
        entry(Verb::Delete, "/api/auth/users/:id", auth::delete_viewer),
    ]
}

/// Helpers for handler tests.
#[cfg(test)]
pub(crate) mod testing {
    use std::sync::Arc;

    use axum::{
        body::{Body, to_bytes},
        http::{Method, Request, StatusCode, header},
    };
    use serde_json::Value;
    use tower::ServiceExt;

    use crate::http::{api_router, auth_layer::RejectAllSessions, state::AppState};

    /// State with no session accepted and no features.
    pub fn state() -> AppState {
        AppState::new(Arc::new(RejectAllSessions), Vec::new())
    }

    /// Calls the API router without a session and parses the JSON body
    /// (`Value::Null` when the body is not JSON).
    pub async fn call(method: Method, path: &str) -> (StatusCode, Value) {
        let request = Request::builder()
            .method(method)
            .uri(path)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from("{}"))
            .unwrap();
        let response = api_router(state()).oneshot(request).await.unwrap();
        let status = response.status();
        let bytes = to_bytes(response.into_body(), 1024 * 1024).await.unwrap();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use axum::{
        body::{Body, to_bytes},
        http::{Request, StatusCode, header},
    };
    use serde_json::Value;
    use tower::ServiceExt;

    use super::{testing::call, *};
    use crate::http::{auth_layer::is_public, build_api};

    /// A concrete path for a pattern: every `:param` and `*rest` becomes `x`.
    fn sample_path(pattern: &str) -> String {
        pattern
            .split('/')
            .map(|segment| match segment.chars().next() {
                Some(':' | '*') => "x",
                _ => segment,
            })
            .collect::<Vec<_>>()
            .join("/")
    }

    #[tokio::test]
    async fn every_route_needs_a_session_unless_it_is_on_the_public_list() {
        for route in table() {
            let path = sample_path(route.path);
            let (status, body) = call(route.verb.method(), &path).await;
            if is_public(route.verb, route.path) {
                assert_ne!(status, StatusCode::UNAUTHORIZED, "{:?} {path}", route.verb);
            } else {
                assert_eq!(
                    status,
                    StatusCode::UNAUTHORIZED,
                    "{:?} {path} answered without a session",
                    route.verb
                );
                assert_eq!(
                    body["error"]["code"], "session_required",
                    "{:?} {path}",
                    route.verb
                );
            }
        }
    }

    #[test]
    fn the_table_has_no_duplicate_routes() {
        let mut seen = HashSet::new();
        for route in table() {
            assert!(
                seen.insert((route.verb, route.path)),
                "{:?} {}",
                route.verb,
                route.path
            );
        }
    }

    async fn status_of(entries: Vec<RouteEntry>, verb: Verb, path: &str) -> StatusCode {
        let request = Request::builder()
            .method(verb.method())
            .uri(path)
            .body(Body::empty())
            .unwrap();
        let response = build_api(testing::state(), entries)
            .oneshot(request)
            .await
            .unwrap();
        response.status()
    }

    #[tokio::test]
    async fn a_route_not_on_the_public_list_is_protected_even_beside_a_public_one() {
        async fn ok() -> &'static str {
            "ok"
        }
        let entries = || {
            vec![
                entry(Verb::Get, "/api/health", ok),
                entry(Verb::Post, "/api/health", ok),
                entry(Verb::Get, "/api/probe", ok),
            ]
        };
        assert_eq!(
            status_of(entries(), Verb::Get, "/api/health").await,
            StatusCode::OK
        );
        assert_eq!(
            status_of(entries(), Verb::Post, "/api/health").await,
            StatusCode::UNAUTHORIZED
        );
        assert_eq!(
            status_of(entries(), Verb::Get, "/api/probe").await,
            StatusCode::UNAUTHORIZED
        );
    }

    #[tokio::test]
    async fn unknown_api_paths_are_404_json_never_html() {
        for path in ["/api", "/api/", "/api/nope", "/api/nope/deeper?x=1"] {
            let (status, body) = call(Method::GET, path).await;
            assert_eq!(status, StatusCode::NOT_FOUND, "{path}");
            assert_eq!(body["error"]["code"], "not_found", "{path}");
        }
    }

    #[tokio::test]
    async fn a_wrong_method_is_405_in_the_error_shape_with_an_allow_header() {
        let request = Request::builder()
            .method(Method::DELETE)
            .uri("/api/health")
            .body(Body::empty())
            .unwrap();
        let response = crate::http::api_router(testing::state())
            .oneshot(request)
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::METHOD_NOT_ALLOWED);
        assert!(response.headers().contains_key(header::ALLOW));
        let bytes = to_bytes(response.into_body(), 64 * 1024).await.unwrap();
        let body: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(body["error"]["code"], "method_not_allowed");
    }
}

pub mod youtube;
