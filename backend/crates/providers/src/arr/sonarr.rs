//! [`LibraryManager`] implementation for Sonarr.
//!
//! Lookup uses `tvdbId`. The import ticket is built by [`TicketSpec`]: Sonarr's
//! command id plus the series id, the wanted target and the episode file ids
//! that were present before the import, so confirmation can tell an import
//! apart from a file that already existed (spec `placement-import.md` 42-45).
//!
//! `request_import` sends `POST /api/v3/command` with `RescanSeries`. Sonarr
//! then picks up all files in the series folder and imports those it can parse.
//! `import_status` reads `GET /api/v3/command/{id}`, and once the command has
//! completed asks for the episode file or a matching history record.

use std::sync::Arc;

use async_trait::async_trait;
use flasharr_core::{
    domain::{
        media::{MediaKind, MediaRef},
        time::Timestamp,
        CoreError,
    },
    ports::{
        AddOptions, BlocklistItem, Collection, CommandTicket, DelayProfile, DiskSpace, HistoryItem,
        ImportOptions, ImportStatus, ImportTicket, ImportedFile, InstanceHealth, InstanceStatus,
        LibraryAdmin, LibraryEntry, LibraryEpisode, LibraryItem, LibraryKind, LibraryManager,
        LibraryPatch, MonitorScope, PlacedFiles, QualityProfile, QueueItem, RemoveOptions,
        RemoveOutcome, RenameScope, RootFolder, ScheduledTask, SearchTarget, Tag, WantedItem,
    },
};

use super::{
    http::{errors, ArrClient},
    models::{
        AddRootFolderRequest, AddSeriesRequest, AddTagRequest, ArrSeries, BlocklistBulkDelete,
        CommandRequest, ManualImportReprocess, MonitorEpisodesRequest, SeasonPassRequest,
        SeasonPassSeason, SeasonPassSeries, SeriesBulkDeleteRequest, SeriesEditorRequest,
        UpdateSeriesRequest,
    },
    status,
    ticket::{TicketBook, TicketSpec, TicketTarget},
};

/// How long a library list may be held before Sonarr is asked again.
const CACHE_TTL: std::time::Duration = std::time::Duration::from_secs(60);

/// The Sonarr library manager.
pub struct SonarrManager {
    client: Arc<ArrClient>,
    tickets: TicketBook,
}

impl SonarrManager {
    pub fn new(client: Arc<ArrClient>) -> Self {
        Self {
            client,
            tickets: TicketBook::default(),
        }
    }
}

#[async_trait]
impl LibraryManager for SonarrManager {
    fn kind(&self) -> LibraryKind {
        LibraryKind::Sonarr
    }

    async fn lookup(
        &self,
        media: &flasharr_core::domain::media::MediaRef,
    ) -> Result<Option<LibraryItem>, CoreError> {
        // Sonarr identifies series by TVDB id.
        let tvdb_id = match (media.kind, media.ids.tvdb) {
            (MediaKind::Series, Some(id)) => id,
            (MediaKind::Series, None) => {
                return Err(CoreError::invalid(
                    "Sonarr: cannot look up a series without a TVDB id",
                ))
            }
            (MediaKind::Movie, _) => {
                return Err(CoreError::invalid(
                    "Sonarr: cannot look up a movie (use Radarr)",
                ))
            }
        };

        let series = self.client.series_by_tvdb(tvdb_id).await?;
        Ok(series.map(|s| LibraryItem {
            library_id: s.id,
            monitored: s.monitored,
            has_file: s
                .statistics
                .map(|st| st.episode_file_count > 0)
                .unwrap_or(false),
            path: s.path,
            // M7-9: populate from the v3 series detail response.
            quality_profile: None,
            delay_profile: None,
            tags: Vec::new(),
            root_folder_path: None,
            size_on_disk: None,
            status: None,
            genres: Vec::new(),
            rating: None,
            poster: None,
            tmdb_id: None,
            tvdb_id: Some(tvdb_id),
            collection: None,
        }))
    }

    async fn request_import(&self, placed: &PlacedFiles) -> Result<ImportTicket, CoreError> {
        // The port says asking twice returns the same ticket.
        if let Some(ticket) = self.tickets.get(placed) {
            return Ok(ticket);
        }
        if placed.media.kind != MediaKind::Series {
            return Err(CoreError::invalid("Sonarr: can only import a series"));
        }
        let tvdb = placed.media.ids.tvdb.ok_or_else(|| {
            CoreError::invalid("Sonarr: import requires a TVDB id in the media reference")
        })?;
        let target = ticket_target(&placed.target)?;
        // Find the Sonarr id via tvdb, so the import always refers to the
        // right series even when the caller did not cache the id.
        let series = self
            .client
            .series_by_tvdb(tvdb)
            .await?
            .ok_or_else(|| errors::not_found("the series"))?;

        // Record the file ids before asking, so a file that was already there
        // (an upgrade) cannot confirm the import by itself.
        let baseline_file_ids =
            status::present_files(self.client.as_ref(), LibraryKind::Sonarr, series.id, target)
                .await?;

        let command = self.client.rescan_series(series.id).await?;
        let ticket = TicketSpec {
            kind: LibraryKind::Sonarr,
            library_id: series.id,
            command_id: command.id,
            target,
            baseline_file_ids,
            acquisition: placed.acquisition.clone(),
        }
        .encode();
        self.tickets.remember(placed, &ticket);
        Ok(ticket)
    }

    async fn import_status(&self, ticket: &ImportTicket) -> Result<ImportStatus, CoreError> {
        status::import_status(self.client.as_ref(), LibraryKind::Sonarr, ticket).await
    }

    async fn all(&self, kind: LibraryKind) -> Result<Vec<LibraryEntry>, CoreError> {
        if kind != LibraryKind::Sonarr {
            return Err(CoreError::invalid("Sonarr cannot list movies"));
        }
        let series = self.client.all_series().await?;
        Ok(series.into_iter().map(series_to_entry).collect())
    }

    async fn episodes(&self, library_id: i64) -> Result<Vec<LibraryEpisode>, CoreError> {
        let episodes = self.client.episodes(library_id).await?;
        Ok(episodes.into_iter().map(episode_to_entry).collect())
    }

    async fn calendar(
        &self,
        from: Timestamp,
        to: Timestamp,
    ) -> Result<Vec<LibraryEntry>, CoreError> {
        let start = iso_date(from);
        let end = iso_date(to);
        let series = self.client.calendar_series(&start, &end).await?;
        Ok(series.into_iter().map(series_to_entry).collect())
    }

    fn cache_ttl(&self) -> std::time::Duration {
        CACHE_TTL
    }

    // --- Per-title writes (M7-9 implements against /api/v3) -----------------

    async fn add(&self, media: &MediaRef, options: &AddOptions) -> Result<LibraryItem, CoreError> {
        let tvdb_id = match (media.kind, media.ids.tvdb) {
            (MediaKind::Series, Some(id)) => id,
            (MediaKind::Series, None) => {
                return Err(CoreError::invalid(
                    "Sonarr: cannot add a series without a TVDB id",
                ))
            }
            (MediaKind::Movie, _) => {
                return Err(CoreError::invalid(
                    "Sonarr: cannot add a movie (use Radarr)",
                ))
            }
        };

        // Resolve tag labels to ids.
        let tag_ids = self.resolve_tag_ids(&options.tags).await?;

        // Fetch quality profile id if not provided.
        let quality_profile_id = if let Some(qp_id) = options.quality_profile_id {
            qp_id
        } else {
            let profiles = self.client.quality_profiles().await?;
            profiles
                .first()
                .map(|p| p.id)
                .ok_or_else(|| CoreError::invalid("Sonarr: no quality profiles configured"))?
        };

        // Fetch root folder path from id.
        let root_folder_path = if let Some(rf_id) = options.root_folder_id {
            let folders = self.client.root_folders().await?;
            folders
                .iter()
                .find(|f| f.id == rf_id)
                .map(|f| f.path.clone())
                .ok_or_else(|| CoreError::invalid("Sonarr: root folder id not found"))?
        } else {
            return Err(CoreError::invalid(
                "Sonarr: root_folder_id is required to add a series",
            ));
        };

        let body = AddSeriesRequest {
            tvdb_id,
            title: media.title.clone(),
            quality_profile_id,
            root_folder_path,
            monitored: options.monitored.unwrap_or(true),
            tags: tag_ids,
            season_folder: options.season_folder.unwrap_or(true),
            search_for_missing_episodes: options.search_on_add.unwrap_or(false),
        };

        let series = self.client.add_series(&body).await?;
        self.series_to_item(series).await
    }

    async fn update(
        &self,
        library_id: i64,
        patch: &LibraryPatch,
    ) -> Result<LibraryItem, CoreError> {
        // Fetch current series to preserve fields.
        let current = self.client.series(library_id).await?;

        let tag_ids = if let Some(ref tags) = patch.tags {
            self.resolve_tag_ids(tags).await?
        } else {
            current.tags.clone()
        };

        let quality_profile_id = patch
            .quality_profile_id
            .unwrap_or_else(|| current.quality_profile_id.unwrap_or(1));

        let root_folder_path = if let Some(rf_id) = patch.root_folder_id {
            let folders = self.client.root_folders().await?;
            folders
                .iter()
                .find(|f| f.id == rf_id)
                .map(|f| f.path.clone())
                .ok_or_else(|| CoreError::invalid("Sonarr: root folder id not found"))?
        } else {
            current.root_folder_path.clone().unwrap_or_default()
        };

        let move_files = patch.root_folder_id.map(|_| true);

        let body = UpdateSeriesRequest {
            id: library_id,
            monitored: patch.monitored.unwrap_or(current.monitored),
            quality_profile_id,
            root_folder_path,
            tags: tag_ids,
            move_files,
        };

        let series = self.client.update_series(library_id, &body).await?;
        self.series_to_item(series).await
    }

    async fn remove(
        &self,
        library_id: i64,
        options: &RemoveOptions,
    ) -> Result<RemoveOutcome, CoreError> {
        self.client
            .delete_series(
                library_id,
                options.delete_files,
                options.add_import_list_exclusion,
            )
            .await?;
        // Sonarr does not report how many files were deleted; report 0.
        Ok(RemoveOutcome { files_removed: 0 })
    }

    async fn bulk_update(&self, ids: &[i64], patch: &LibraryPatch) -> Result<usize, CoreError> {
        if ids.is_empty() {
            return Ok(0);
        }

        let tag_ids = if let Some(ref tags) = patch.tags {
            Some(self.resolve_tag_ids(tags).await?)
        } else {
            None
        };

        let root_folder_path = if let Some(rf_id) = patch.root_folder_id {
            let folders = self.client.root_folders().await?;
            folders
                .iter()
                .find(|f| f.id == rf_id)
                .map(|f| f.path.clone())
        } else {
            None
        };

        let move_files = patch.root_folder_id.map(|_| true);

        let body = SeriesEditorRequest {
            series_ids: ids.to_vec(),
            monitored: patch.monitored,
            quality_profile_id: patch.quality_profile_id,
            root_folder_path,
            tags: tag_ids,
            move_files,
        };

        self.client.series_editor(&body).await?;
        Ok(ids.len())
    }

    async fn bulk_remove(
        &self,
        ids: &[i64],
        options: &RemoveOptions,
    ) -> Result<RemoveOutcome, CoreError> {
        if ids.is_empty() {
            return Ok(RemoveOutcome { files_removed: 0 });
        }

        let body = SeriesBulkDeleteRequest {
            series_ids: ids.to_vec(),
            delete_files: options.delete_files,
            add_import_list_exclusion: options.add_import_list_exclusion,
        };

        self.client.delete_series_bulk(&body).await?;
        Ok(RemoveOutcome { files_removed: 0 })
    }

    async fn set_monitored(&self, scope: &MonitorScope) -> Result<usize, CoreError> {
        let monitored = scope.monitored();
        match scope {
            MonitorScope::Series { library_id, .. } => {
                // Update the series monitored flag.
                let current = self.client.series(*library_id).await?;
                let body = UpdateSeriesRequest {
                    id: *library_id,
                    monitored,
                    quality_profile_id: current.quality_profile_id.unwrap_or(1),
                    root_folder_path: current.root_folder_path.unwrap_or_default(),
                    tags: current.tags,
                    move_files: None,
                };
                self.client.update_series(*library_id, &body).await?;
                Ok(1)
            }
            MonitorScope::Season {
                library_id, season, ..
            } => {
                // Use season pass for season-level monitoring.
                let body = SeasonPassRequest {
                    series: vec![SeasonPassSeries {
                        id: *library_id,
                        monitored: None,
                        seasons: vec![SeasonPassSeason {
                            season_number: *season,
                            monitored,
                        }],
                    }],
                };
                self.client.season_pass(&body).await?;
                Ok(1)
            }
            MonitorScope::Episodes { episodes, .. } => {
                // Fetch episodes to map (season, episode) to episode ids.
                let all_episodes = self.client.episodes(scope.library_id()).await?;
                let episode_ids: Vec<i64> = episodes
                    .iter()
                    .filter_map(|(s, e)| {
                        all_episodes
                            .iter()
                            .find(|ep| ep.season_number == *s && ep.episode_number == *e)
                            .and_then(|ep| ep.id)
                    })
                    .collect();

                if episode_ids.is_empty() {
                    return Ok(0);
                }

                let body = MonitorEpisodesRequest {
                    episode_ids,
                    monitored,
                };
                self.client.monitor_episodes(&body).await?;
                Ok(episodes.len())
            }
        }
    }

    async fn search(
        &self,
        media: &MediaRef,
        target: &SearchTarget,
    ) -> Result<CommandTicket, CoreError> {
        let tvdb_id = match (media.kind, media.ids.tvdb) {
            (MediaKind::Series, Some(id)) => id,
            (MediaKind::Series, None) => {
                return Err(CoreError::invalid(
                    "Sonarr: cannot search a series without a TVDB id",
                ))
            }
            (MediaKind::Movie, _) => {
                return Err(CoreError::invalid(
                    "Sonarr: cannot search a movie (use Radarr)",
                ))
            }
        };

        let series = self
            .client
            .series_by_tvdb(tvdb_id)
            .await?
            .ok_or_else(|| errors::not_found("the series"))?;

        let command = match target {
            SearchTarget::Series => CommandRequest::series_search(series.id),
            SearchTarget::Season { season } => CommandRequest::season_search(series.id, *season),
            SearchTarget::Episode { season, episode } => {
                // Fetch episodes to find the episode id.
                let all_episodes = self.client.episodes(series.id).await?;
                let episode_id = all_episodes
                    .iter()
                    .find(|ep| ep.season_number == *season && ep.episode_number == *episode)
                    .and_then(|ep| ep.id)
                    .ok_or_else(|| {
                        CoreError::not_found(format!(
                            "Sonarr: episode S{:02}E{:02} not found",
                            season, episode
                        ))
                    })?;
                CommandRequest::episode_search(vec![episode_id])
            }
            SearchTarget::Movie => {
                return Err(CoreError::invalid(
                    "Sonarr: cannot search a movie (use Radarr)",
                ))
            }
        };

        let response = self.client.post_command(&command).await?;
        Ok(CommandTicket(response.id.to_string()))
    }

    async fn refresh(&self, library_id: i64) -> Result<CommandTicket, CoreError> {
        let command = CommandRequest::refresh_series(library_id);
        let response = self.client.post_command(&command).await?;
        Ok(CommandTicket(response.id.to_string()))
    }

    async fn rename(&self, scope: &RenameScope) -> Result<CommandTicket, CoreError> {
        let command = match scope {
            RenameScope::Series { library_id } => CommandRequest::rename_series(*library_id),
            RenameScope::Movie { .. } => {
                return Err(CoreError::invalid(
                    "Sonarr: cannot rename a movie (use Radarr)",
                ))
            }
        };

        let response = self.client.post_command(&command).await?;
        Ok(CommandTicket(response.id.to_string()))
    }

    async fn import_files(
        &self,
        library_id: i64,
        options: &ImportOptions,
    ) -> Result<Vec<ImportedFile>, CoreError> {
        // Get candidates.
        let scope = format!("seriesId={library_id}");
        let candidates = self.client.manual_import_candidates(&scope).await?;

        // Filter to requested files if specified.
        let to_import: Vec<_> = if options.files.is_empty() {
            candidates
        } else {
            candidates
                .into_iter()
                .filter(|c| {
                    c.path
                        .as_ref()
                        .map(|p| options.files.iter().any(|f| p.contains(f)))
                        .unwrap_or(false)
                })
                .collect()
        };

        if to_import.is_empty() {
            return Ok(Vec::new());
        }

        // Build reprocess request.
        let reprocess: Vec<ManualImportReprocess> = to_import
            .iter()
            .filter_map(|c| {
                c.path.as_ref().map(|p| ManualImportReprocess {
                    id: c.id,
                    path: p.clone(),
                    series_id: Some(library_id),
                    movie_id: None,
                    season_number: None,
                    episode_ids: None,
                })
            })
            .collect();

        // Sonarr answers with empty body for manual import.
        self.client
            .post_empty_body("manualimport", &reprocess, "the manual import")
            .await?;

        // Return what was imported.
        let imported = reprocess
            .into_iter()
            .map(|r| ImportedFile {
                path: r.path,
                quality: None,
            })
            .collect();

        Ok(imported)
    }

    async fn remove_file(&self, _library_id: i64, file_id: i64) -> Result<(), CoreError> {
        self.client.delete_episode_file(file_id).await
    }
}

/// The Sonarr side of a [`Target`](flasharr_core::domain::media::Target).
fn ticket_target(target: &flasharr_core::domain::media::Target) -> Result<TicketTarget, CoreError> {
    use flasharr_core::domain::media::Target;
    Ok(match target {
        Target::Episode { season, episode } => TicketTarget::Episode {
            season: *season,
            episode: *episode,
        },
        Target::Season { season } => TicketTarget::Season { season: *season },
        Target::Movie => {
            return Err(CoreError::invalid(
                "Sonarr: cannot import a movie (use Radarr)",
            ))
        }
    })
}

impl SonarrManager {
    /// Converts a Sonarr series to a LibraryItem with full field population.
    async fn series_to_item(&self, series: ArrSeries) -> Result<LibraryItem, CoreError> {
        let quality_profile = if let Some(qp_id) = series.quality_profile_id {
            let profiles = self.client.quality_profiles().await?;
            profiles
                .iter()
                .find(|p| p.id == qp_id)
                .map(|p| p.name.clone())
        } else {
            None
        };

        let tags = self.resolve_tag_labels(&series.tags).await?;

        let poster = series
            .images
            .iter()
            .find(|img| img.cover_type.as_deref() == Some("poster"))
            .and_then(|img| img.remote_url.clone());

        let size_on_disk = series.statistics.as_ref().and_then(|st| st.size_on_disk);

        Ok(LibraryItem {
            library_id: series.id,
            monitored: series.monitored,
            has_file: series
                .statistics
                .map(|st| st.episode_file_count > 0)
                .unwrap_or(false),
            path: series.path,
            quality_profile,
            delay_profile: None, // Sonarr has per-series delay profiles but they aren't on the series resource
            tags,
            root_folder_path: series.root_folder_path,
            size_on_disk,
            status: series.status,
            genres: series.genres,
            rating: series.ratings.and_then(|r| r.value),
            poster,
            tmdb_id: None, // Sonarr is TVDB-only
            tvdb_id: series.tvdb_id,
            collection: None, // Sonarr has no collection concept
        })
    }

    /// Resolves tag labels to tag ids.
    async fn resolve_tag_ids(&self, labels: &[String]) -> Result<Vec<i64>, CoreError> {
        if labels.is_empty() {
            return Ok(Vec::new());
        }

        let all_tags = self.client.tags().await?;
        let mut ids = Vec::new();

        for label in labels {
            if let Some(tag) = all_tags.iter().find(|t| t.label == *label) {
                ids.push(tag.id);
            } else {
                // Tag does not exist; create it.
                let body = AddTagRequest {
                    label: label.clone(),
                };
                let new_tag = self.client.add_tag(&body).await?;
                ids.push(new_tag.id);
            }
        }

        Ok(ids)
    }

    /// Resolves tag ids to tag labels.
    async fn resolve_tag_labels(&self, ids: &[i64]) -> Result<Vec<String>, CoreError> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }

        let all_tags = self.client.tags().await?;
        let labels = ids
            .iter()
            .filter_map(|id| {
                all_tags
                    .iter()
                    .find(|t| t.id == *id)
                    .map(|t| t.label.clone())
            })
            .collect();

        Ok(labels)
    }
}

/// Converts a Sonarr series entry to a `LibraryEntry`.
fn series_to_entry(series: super::models::ArrSeries) -> LibraryEntry {
    let air_date = series
        .next_airing
        .as_deref()
        .and_then(super::dates::parse_rfc3339);

    let poster = series
        .images
        .iter()
        .find(|img| img.cover_type.as_deref() == Some("poster"))
        .and_then(|img| img.remote_url.clone());

    let size_on_disk = series.statistics.as_ref().and_then(|st| st.size_on_disk);

    LibraryEntry {
        library_id: series.id,
        kind: LibraryKind::Sonarr,
        title: series.title,
        year: if series.year > 0 {
            Some(series.year)
        } else {
            None
        },
        monitored: series.monitored,
        has_file: series
            .statistics
            .as_ref()
            .map(|st| st.episode_file_count > 0)
            .unwrap_or(false),
        path: series.path.clone(),
        season_count: series.statistics.as_ref().map(|st| st.season_count),
        episode_file_count: series.statistics.as_ref().map(|st| st.episode_file_count),
        total_episode_count: series.statistics.as_ref().map(|st| st.total_episode_count),
        runtime_minutes: None,
        air_date,
        quality_profile: None, // TODO(M7-9-optimize): one-shot fetch of quality profiles
        delay_profile: None,
        tags: Vec::new(), // TODO(M7-9-optimize): one-shot fetch of tags
        root_folder_path: series.root_folder_path,
        size_on_disk,
        status: series.status,
        genres: series.genres,
        rating: series.ratings.and_then(|r| r.value),
        poster,
        tmdb_id: None,
        tvdb_id: series.tvdb_id,
        collection: None,
    }
}

/// Converts a Sonarr episode to a `LibraryEpisode`.
fn episode_to_entry(episode: super::models::ArrEpisode) -> LibraryEpisode {
    LibraryEpisode {
        season: episode.season_number,
        episode: episode.episode_number,
        title: episode.title,
        air_date: parse_iso_datetime(&episode.air_date_utc),
        has_file: episode.has_file,
        file_id: episode.episode_file_id,
        file_path: None, // M7-9: populate via episodefile lookup when needed.
    }
}

/// Converts a `Timestamp` to `YYYY-MM-DD` for the calendar API.
fn iso_date(ts: Timestamp) -> String {
    super::dates::iso_day(ts)
}

/// Parses an ISO 8601 datetime string (UTC) as a `Timestamp`.
fn parse_iso_datetime(s: &Option<String>) -> Option<Timestamp> {
    super::dates::parse_rfc3339(s.as_deref()?)
}

#[async_trait]
impl LibraryAdmin for SonarrManager {
    fn kind(&self) -> LibraryKind {
        LibraryKind::Sonarr
    }

    async fn queue(&self) -> Result<Vec<QueueItem>, CoreError> {
        let page = self.client.queue().await?;
        Ok(page
            .records
            .into_iter()
            .map(|r| QueueItem {
                id: r.id,
                title: r.title.unwrap_or_default(),
                status: r.status.unwrap_or_default(),
                progress: if r.size.unwrap_or(0.0) > 0.0 {
                    (1.0 - r.sizeleft.unwrap_or(0.0) / r.size.unwrap_or(1.0)) * 100.0
                } else {
                    0.0
                },
                size: r.size.unwrap_or(0.0) as i64,
                size_left: r.sizeleft.unwrap_or(0.0) as i64,
                eta: 0, // Sonarr does not provide ETA in queue records
                kind: LibraryKind::Sonarr,
            })
            .collect())
    }

    async fn remove_from_queue(&self, queue_id: i64) -> Result<(), CoreError> {
        self.client.delete_queue_item(queue_id).await
    }

    async fn grab(&self, queue_id: i64) -> Result<(), CoreError> {
        self.client.grab_queue_item(queue_id).await
    }

    async fn clear_blocklist(&self) -> Result<usize, CoreError> {
        let page = self.client.blocklist().await?;
        let ids: Vec<i64> = page.records.iter().map(|r| r.id).collect();
        let count = ids.len();
        if !ids.is_empty() {
            let body = BlocklistBulkDelete { ids };
            self.client.blocklist_bulk_delete(&body).await?;
        }
        Ok(count)
    }

    async fn history(&self) -> Result<Vec<HistoryItem>, CoreError> {
        let page = self.client.recent_history().await?;
        Ok(page
            .records
            .into_iter()
            .map(|r| HistoryItem {
                id: r.id.unwrap_or(0),
                title: r.source_title.unwrap_or_default(),
                event_type: r.event_type.unwrap_or_default(),
                quality: r.quality.and_then(|q| q.quality).and_then(|q| q.name),
                downloaded: r.download_id,
                kind: LibraryKind::Sonarr,
                failed: false, // HistoryRecord does not have a failed field
            })
            .collect())
    }

    async fn resolve_failed_import(&self, history_id: i64) -> Result<(), CoreError> {
        self.client.mark_history_failed(history_id).await
    }

    async fn blocklist(&self) -> Result<Vec<BlocklistItem>, CoreError> {
        let page = self.client.blocklist().await?;
        Ok(page
            .records
            .into_iter()
            .map(|r| BlocklistItem {
                id: r.id,
                title: r.source_title.unwrap_or_default(),
                quality: r.quality.and_then(|q| q.quality).and_then(|q| q.name),
                kind: LibraryKind::Sonarr,
            })
            .collect())
    }

    async fn remove_blocklist(&self, blocklist_id: i64) -> Result<(), CoreError> {
        self.client.delete_blocklist_item(blocklist_id).await
    }

    async fn missing(&self) -> Result<Vec<WantedItem>, CoreError> {
        let page = self.client.wanted_missing().await?;
        Ok(page
            .records
            .into_iter()
            .map(|r| WantedItem {
                id: r.id,
                title: r.title.unwrap_or_default(),
                year: r.year,
                kind: LibraryKind::Sonarr,
                monitored: r.monitored,
                has_file: r.has_file,
            })
            .collect())
    }

    async fn cutoff(&self) -> Result<Vec<WantedItem>, CoreError> {
        let page = self.client.wanted_cutoff().await?;
        Ok(page
            .records
            .into_iter()
            .map(|r| WantedItem {
                id: r.id,
                title: r.title.unwrap_or_default(),
                year: r.year,
                kind: LibraryKind::Sonarr,
                monitored: r.monitored,
                has_file: r.has_file,
            })
            .collect())
    }

    async fn search_missing(&self, cutoff: bool) -> Result<CommandTicket, CoreError> {
        let command = if cutoff {
            CommandRequest::cutoff_unmet_episode_search()
        } else {
            CommandRequest::missing_episode_search()
        };
        let response = self.client.post_command(&command).await?;
        Ok(CommandTicket(response.id.to_string()))
    }

    async fn root_folders(&self) -> Result<Vec<RootFolder>, CoreError> {
        let folders = self.client.root_folders().await?;
        Ok(folders
            .into_iter()
            .map(|f| RootFolder {
                id: f.id,
                path: f.path,
                free_space: f.free_space,
            })
            .collect())
    }

    async fn add_root_folder(&self, path: &str) -> Result<RootFolder, CoreError> {
        let body = AddRootFolderRequest {
            path: path.to_owned(),
        };
        let folder = self.client.add_root_folder(&body).await?;
        Ok(RootFolder {
            id: folder.id,
            path: folder.path,
            free_space: folder.free_space,
        })
    }

    async fn remove_root_folder(&self, id: i64) -> Result<(), CoreError> {
        self.client.delete_root_folder(id).await
    }

    async fn quality_profiles(&self) -> Result<Vec<QualityProfile>, CoreError> {
        let profiles = self.client.quality_profiles().await?;
        Ok(profiles
            .into_iter()
            .map(|p| QualityProfile {
                id: p.id,
                name: p.name,
                items: p
                    .items
                    .into_iter()
                    .filter_map(|i| i.name.or_else(|| i.quality.and_then(|q| q.name)))
                    .collect(),
            })
            .collect())
    }

    async fn save_quality_profile(
        &self,
        profile: &QualityProfile,
    ) -> Result<QualityProfile, CoreError> {
        // Convert domain QualityProfile to QualityProfileRecord.
        let record = super::models::QualityProfileRecord {
            id: profile.id,
            name: profile.name.clone(),
            items: profile
                .items
                .iter()
                .map(|name| super::models::QualityProfileItem {
                    name: Some(name.clone()),
                    quality: None,
                })
                .collect(),
        };
        let saved = self.client.save_quality_profile(&record).await?;
        Ok(QualityProfile {
            id: saved.id,
            name: saved.name,
            items: saved
                .items
                .into_iter()
                .filter_map(|i| i.name.or_else(|| i.quality.and_then(|q| q.name)))
                .collect(),
        })
    }

    async fn delete_quality_profile(&self, id: i64) -> Result<(), CoreError> {
        self.client.delete_quality_profile(id).await
    }

    async fn delay_profiles(&self) -> Result<Vec<DelayProfile>, CoreError> {
        let profiles = self.client.delay_profiles().await?;
        Ok(profiles
            .into_iter()
            .map(|p| DelayProfile {
                id: p.id,
                name: format!("Delay Profile {}", p.id),
                delay_seconds: p.usenet_delay.unwrap_or(0) as u64,
                preferred_protocol: p.preferred_protocol.unwrap_or_default(),
            })
            .collect())
    }

    async fn save_delay_profile(&self, profile: &DelayProfile) -> Result<DelayProfile, CoreError> {
        let record = super::models::DelayProfileRecord {
            id: profile.id,
            preferred_protocol: Some(profile.preferred_protocol.clone()),
            usenet_delay: Some(profile.delay_seconds as i64),
            torrent_delay: Some(profile.delay_seconds as i64),
        };
        let saved = self.client.save_delay_profile(&record).await?;
        Ok(DelayProfile {
            id: saved.id,
            name: format!("Delay Profile {}", saved.id),
            delay_seconds: saved.usenet_delay.unwrap_or(0) as u64,
            preferred_protocol: saved.preferred_protocol.unwrap_or_default(),
        })
    }

    async fn delete_delay_profile(&self, id: i64) -> Result<(), CoreError> {
        self.client.delete_delay_profile(id).await
    }

    async fn tags(&self) -> Result<Vec<Tag>, CoreError> {
        let tags = self.client.tags().await?;
        Ok(tags
            .into_iter()
            .map(|t| Tag {
                id: t.id,
                label: t.label,
            })
            .collect())
    }

    async fn add_tag(&self, label: &str) -> Result<Tag, CoreError> {
        let body = AddTagRequest {
            label: label.to_owned(),
        };
        let tag = self.client.add_tag(&body).await?;
        Ok(Tag {
            id: tag.id,
            label: tag.label,
        })
    }

    async fn rename_tag(&self, id: i64, label: &str) -> Result<Tag, CoreError> {
        let body = super::models::TagRecord {
            id,
            label: label.to_owned(),
        };
        let tag = self.client.rename_tag(&body).await?;
        Ok(Tag {
            id: tag.id,
            label: tag.label,
        })
    }

    async fn remove_tag(&self, id: i64) -> Result<(), CoreError> {
        self.client.delete_tag(id).await
    }

    async fn collections(&self) -> Result<Vec<Collection>, CoreError> {
        // Sonarr has no collection concept; return empty list.
        Ok(Vec::new())
    }

    async fn update_collection(&self, _collection: &Collection) -> Result<Collection, CoreError> {
        Err(CoreError::invalid(
            "Sonarr: collections are not supported (use Radarr)",
        ))
    }

    async fn bulk_update_collections(&self, _ids: &[i64]) -> Result<usize, CoreError> {
        Err(CoreError::invalid(
            "Sonarr: collections are not supported (use Radarr)",
        ))
    }

    async fn disk_space(&self) -> Result<Vec<DiskSpace>, CoreError> {
        let spaces = self.client.disk_space().await?;
        Ok(spaces
            .into_iter()
            .map(|s| DiskSpace {
                path: s.path,
                free_space: s.free_space,
                total_space: s.total_space,
            })
            .collect())
    }

    async fn health(&self) -> Result<Vec<InstanceHealth>, CoreError> {
        let records = self.client.health().await?;
        Ok(records
            .into_iter()
            .map(|r| InstanceHealth {
                source: r.source.unwrap_or_default(),
                message: r.message.unwrap_or_default(),
                kind: r.kind.unwrap_or_default(),
            })
            .collect())
    }

    async fn status(&self) -> Result<InstanceStatus, CoreError> {
        let status = self.client.system_status().await?;
        Ok(InstanceStatus {
            version: status.version,
            build_time: status.build_time,
            os: status.os_name,
            branch: status.branch,
        })
    }

    async fn tasks(&self) -> Result<Vec<ScheduledTask>, CoreError> {
        let tasks = self.client.system_tasks().await?;
        Ok(tasks
            .into_iter()
            .map(|t| ScheduledTask {
                name: t.task_name.unwrap_or(t.name),
                interval: t.interval.map(|i| format!("{i} minutes")),
                last_execution: t
                    .last_execution
                    .as_deref()
                    .and_then(super::dates::parse_rfc3339),
                next_execution: t
                    .next_execution
                    .as_deref()
                    .and_then(super::dates::parse_rfc3339),
            })
            .collect())
    }

    async fn run_task(&self, task_name: &str) -> Result<CommandTicket, CoreError> {
        // Validate task_name exists.
        let tasks = self.client.system_tasks().await?;
        let valid = tasks
            .iter()
            .any(|t| t.task_name.as_deref() == Some(task_name) || t.name == task_name);
        if !valid {
            return Err(CoreError::invalid(format!(
                "Sonarr: task '{task_name}' is not a scheduled task"
            )));
        }

        let command = CommandRequest::task(task_name);
        let response = self.client.post_command(&command).await?;
        Ok(CommandTicket(response.id.to_string()))
    }
}
