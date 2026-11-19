//! [`LibraryManager`] implementation for Radarr.
//!
//! Lookup uses `tmdbId`. The import ticket is built by [`TicketSpec`]: Radarr's
//! command id plus the movie id and the movie file id that was present before
//! the import, so confirmation can tell an import apart from a file that
//! already existed (spec `placement-import.md` 42-45).
//!
//! `request_import` sends `POST /api/v3/command` with `RescanMovie`. Radarr
//! then picks up all files in the movie folder and imports those it can parse.
//! `import_status` reads `GET /api/v3/command/{id}`, and once the command has
//! completed asks for the movie file or a matching history record.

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
        AddMovieRequest, AddRootFolderRequest, AddTagRequest, ArrMovie, BlocklistBulkDelete,
        CollectionUpdateAllRequest, CommandRequest, ManualImportReprocess, MonitorMoviesRequest,
        MovieBulkDeleteRequest, MovieEditorRequest, UpdateMovieRequest,
    },
    status,
    ticket::{TicketSpec, TicketTarget},
};

/// How long a library list may be held before Radarr is asked again.
const CACHE_TTL: std::time::Duration = std::time::Duration::from_secs(60);

/// The Radarr library manager.
pub struct RadarrManager {
    client: Arc<ArrClient>,
}

impl RadarrManager {
    pub fn new(client: Arc<ArrClient>) -> Self {
        Self { client }
    }
}

#[async_trait]
impl LibraryManager for RadarrManager {
    fn kind(&self) -> LibraryKind {
        LibraryKind::Radarr
    }

    async fn lookup(
        &self,
        media: &flasharr_core::domain::media::MediaRef,
    ) -> Result<Option<LibraryItem>, CoreError> {
        // Radarr identifies movies by TMDB id.
        let tmdb_id = match (media.kind, media.ids.tmdb) {
            (MediaKind::Movie, Some(id)) => id,
            (MediaKind::Movie, None) => {
                return Err(CoreError::invalid(
                    "Radarr: cannot look up a movie without a TMDB id",
                ))
            }
            (MediaKind::Series, _) => {
                return Err(CoreError::invalid(
                    "Radarr: cannot look up a series (use Sonarr)",
                ))
            }
        };

        let movie = self.client.movie_by_tmdb(tmdb_id).await?;
        match movie {
            Some(m) => Ok(Some(movie_to_item(m))),
            None => Ok(None),
        }
    }

    async fn request_import(&self, placed: &PlacedFiles) -> Result<ImportTicket, CoreError> {
        if placed.media.kind != MediaKind::Movie {
            return Err(CoreError::invalid("Radarr: can only import a movie"));
        }
        let tmdb_id = placed.media.ids.tmdb.ok_or_else(|| {
            CoreError::invalid("Radarr: import requires a TMDB id in the media reference")
        })?;

        let movie = self
            .client
            .movie_by_tmdb(tmdb_id)
            .await?
            .ok_or_else(|| errors::not_found("the movie"))?;

        // Record the file id before asking, so a file that was already there
        // (an upgrade) cannot confirm the import by itself.
        let baseline_file_ids = status::present_files(
            self.client.as_ref(),
            LibraryKind::Radarr,
            movie.id,
            TicketTarget::Movie,
        )
        .await?;

        let command = self.client.rescan_movie(movie.id).await?;
        Ok(TicketSpec {
            kind: LibraryKind::Radarr,
            library_id: movie.id,
            command_id: command.id,
            target: TicketTarget::Movie,
            baseline_file_ids,
            acquisition: placed.acquisition.clone(),
        }
        .encode())
    }

    async fn import_status(&self, ticket: &ImportTicket) -> Result<ImportStatus, CoreError> {
        status::import_status(self.client.as_ref(), LibraryKind::Radarr, ticket).await
    }

    async fn all(&self, kind: LibraryKind) -> Result<Vec<LibraryEntry>, CoreError> {
        if kind != LibraryKind::Radarr {
            return Err(CoreError::invalid("Radarr cannot list series"));
        }
        let movies = self.client.all_movies().await?;
        Ok(movies.into_iter().map(movie_to_entry).collect())
    }

    /// Radarr has no episodes; a movie manager always answers with none
    /// (ADR 0010).
    async fn episodes(&self, _library_id: i64) -> Result<Vec<LibraryEpisode>, CoreError> {
        Ok(Vec::new())
    }

    async fn calendar(
        &self,
        from: Timestamp,
        to: Timestamp,
    ) -> Result<Vec<LibraryEntry>, CoreError> {
        let start = super::dates::iso_day(from);
        let end = super::dates::iso_day(to);
        let movies = self.client.calendar_movies(&start, &end).await?;
        Ok(movies.into_iter().map(movie_to_entry).collect())
    }

    fn cache_ttl(&self) -> std::time::Duration {
        CACHE_TTL
    }

    // --- Per-title writes (M7-9 implements against /api/v3) -----------------

    async fn add(&self, media: &MediaRef, options: &AddOptions) -> Result<LibraryItem, CoreError> {
        let tmdb_id = match (media.kind, media.ids.tmdb) {
            (MediaKind::Movie, Some(id)) => id,
            (MediaKind::Movie, None) => {
                return Err(CoreError::invalid(
                    "Radarr: cannot add a movie without a TMDB id",
                ))
            }
            (MediaKind::Series, _) => {
                return Err(CoreError::invalid(
                    "Radarr: cannot add a series (use Sonarr)",
                ))
            }
        };

        let tag_ids = self.resolve_tag_ids(&options.tags).await?;

        let quality_profile_id = if let Some(qp_id) = options.quality_profile_id {
            qp_id
        } else {
            let profiles = self.client.quality_profiles().await?;
            profiles
                .first()
                .map(|p| p.id)
                .ok_or_else(|| CoreError::invalid("Radarr: no quality profiles configured"))?
        };

        let root_folder_path = if let Some(rf_id) = options.root_folder_id {
            let folders = self.client.root_folders().await?;
            folders
                .iter()
                .find(|f| f.id == rf_id)
                .map(|f| f.path.clone())
                .ok_or_else(|| CoreError::invalid("Radarr: root folder id not found"))?
        } else {
            return Err(CoreError::invalid(
                "Radarr: root_folder_id is required to add a movie",
            ));
        };

        let body = AddMovieRequest {
            tmdb_id,
            title: media.title.clone(),
            quality_profile_id,
            root_folder_path,
            monitored: options.monitored.unwrap_or(true),
            tags: tag_ids,
            search_for_movie: options.search_on_add.unwrap_or(false),
        };

        let movie = self.client.add_movie(&body).await?;
        Ok(movie_to_item(movie))
    }

    async fn update(
        &self,
        library_id: i64,
        patch: &LibraryPatch,
    ) -> Result<LibraryItem, CoreError> {
        let current = self.client.movie(library_id).await?;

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
                .ok_or_else(|| CoreError::invalid("Radarr: root folder id not found"))?
        } else {
            current.root_folder_path.clone().unwrap_or_default()
        };

        let move_files = patch.root_folder_id.map(|_| true);

        let body = UpdateMovieRequest {
            id: library_id,
            monitored: patch.monitored.unwrap_or(current.monitored),
            quality_profile_id,
            root_folder_path,
            tags: tag_ids,
            move_files,
        };

        let movie = self.client.update_movie(library_id, &body).await?;
        Ok(movie_to_item(movie))
    }

    async fn remove(
        &self,
        library_id: i64,
        options: &RemoveOptions,
    ) -> Result<RemoveOutcome, CoreError> {
        self.client
            .delete_movie(
                library_id,
                options.delete_files,
                options.add_import_list_exclusion,
            )
            .await?;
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

        let body = MovieEditorRequest {
            movie_ids: ids.to_vec(),
            monitored: patch.monitored,
            quality_profile_id: patch.quality_profile_id,
            root_folder_path,
            tags: tag_ids,
            move_files,
        };

        self.client.movie_editor(&body).await?;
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

        let body = MovieBulkDeleteRequest {
            movie_ids: ids.to_vec(),
            delete_files: options.delete_files,
            add_import_exclusion: options.add_import_list_exclusion,
        };

        self.client.delete_movies_bulk(&body).await?;
        Ok(RemoveOutcome { files_removed: 0 })
    }

    async fn set_monitored(&self, scope: &MonitorScope) -> Result<usize, CoreError> {
        let monitored = scope.monitored();
        match scope {
            MonitorScope::Series { library_id, .. } => {
                // Radarr: Series scope means the whole movie.
                let body = MonitorMoviesRequest {
                    movie_ids: vec![*library_id],
                    monitored,
                };
                self.client.movie_monitor(&body).await?;
                Ok(1)
            }
            MonitorScope::Season { .. } => Err(CoreError::invalid(
                "Radarr: movies have no seasons (use Series scope)",
            )),
            MonitorScope::Episodes { .. } => Err(CoreError::invalid(
                "Radarr: movies have no episodes (use Series scope)",
            )),
        }
    }

    async fn search(
        &self,
        media: &MediaRef,
        target: &SearchTarget,
    ) -> Result<CommandTicket, CoreError> {
        let tmdb_id = match (media.kind, media.ids.tmdb) {
            (MediaKind::Movie, Some(id)) => id,
            (MediaKind::Movie, None) => {
                return Err(CoreError::invalid(
                    "Radarr: cannot search a movie without a TMDB id",
                ))
            }
            (MediaKind::Series, _) => {
                return Err(CoreError::invalid(
                    "Radarr: cannot search a series (use Sonarr)",
                ))
            }
        };

        let movie = self
            .client
            .movie_by_tmdb(tmdb_id)
            .await?
            .ok_or_else(|| errors::not_found("the movie"))?;

        let command = match target {
            SearchTarget::Movie => CommandRequest::movies_search(movie.id),
            SearchTarget::Series | SearchTarget::Season { .. } | SearchTarget::Episode { .. } => {
                return Err(CoreError::invalid(
                    "Radarr: cannot search series/season/episode (use Sonarr)",
                ))
            }
        };

        let response = self.client.post_command(&command).await?;
        Ok(CommandTicket(response.id.to_string()))
    }

    async fn refresh(&self, library_id: i64) -> Result<CommandTicket, CoreError> {
        let command = CommandRequest::refresh_movie(library_id);
        let response = self.client.post_command(&command).await?;
        Ok(CommandTicket(response.id.to_string()))
    }

    async fn rename(&self, scope: &RenameScope) -> Result<CommandTicket, CoreError> {
        let command = match scope {
            RenameScope::Movie { library_id } => CommandRequest::rename_movie(*library_id),
            RenameScope::Series { .. } => {
                return Err(CoreError::invalid(
                    "Radarr: cannot rename a series (use Sonarr)",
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
        let scope = format!("movieId={library_id}");
        let candidates = self.client.manual_import_candidates(&scope).await?;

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

        let reprocess: Vec<ManualImportReprocess> = to_import
            .iter()
            .filter_map(|c| {
                c.path.as_ref().map(|p| ManualImportReprocess {
                    id: c.id,
                    path: p.clone(),
                    series_id: None,
                    movie_id: Some(library_id),
                    season_number: None,
                    episode_ids: None,
                })
            })
            .collect();

        // Radarr echoes the array; use manual_import which returns Vec<ManualImportItem>.
        let imported_items = self.client.manual_import(&reprocess).await?;

        let imported = imported_items
            .into_iter()
            .map(|item| ImportedFile {
                path: item.path.unwrap_or_default(),
                quality: item.quality.and_then(|q| q.quality).and_then(|q| q.name),
            })
            .collect();

        Ok(imported)
    }

    async fn remove_file(&self, _library_id: i64, file_id: i64) -> Result<(), CoreError> {
        self.client.delete_movie_file(file_id).await
    }
}

impl RadarrManager {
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
                let body = AddTagRequest {
                    label: label.clone(),
                };
                let new_tag = self.client.add_tag(&body).await?;
                ids.push(new_tag.id);
            }
        }

        Ok(ids)
    }
}

/// Converts a Radarr movie to a `LibraryItem`.
fn movie_to_item(movie: ArrMovie) -> LibraryItem {
    let poster = movie
        .images
        .iter()
        .find(|img| img.cover_type.as_deref() == Some("poster"))
        .and_then(|img| img.remote_url.clone());

    let collection = movie.collection.and_then(|c| {
        Some(flasharr_core::ports::CollectionRef {
            tmdb_id: c.tmdb_id?,
            name: c.title?,
        })
    });

    LibraryItem {
        library_id: movie.id,
        monitored: movie.monitored,
        has_file: movie.has_file,
        path: movie.path,
        quality_profile: None, // TODO(M7-9-optimize): lookup from qualityProfileId
        delay_profile: None,
        tags: Vec::new(), // TODO(M7-9-optimize): lookup from tags array
        root_folder_path: movie.root_folder_path,
        size_on_disk: movie.size_on_disk,
        status: movie.status,
        genres: movie.genres,
        rating: movie.ratings.and_then(|r| r.value),
        poster,
        tmdb_id: movie.tmdb_id,
        tvdb_id: None,
        collection,
    }
}

/// Converts a Radarr movie entry to a `LibraryEntry`.
fn movie_to_entry(movie: super::models::ArrMovie) -> LibraryEntry {
    let air_date = movie
        .digital_release
        .as_deref()
        .or(movie.in_cinemas.as_deref())
        .and_then(super::dates::parse_rfc3339);

    let poster = movie
        .images
        .iter()
        .find(|img| img.cover_type.as_deref() == Some("poster"))
        .and_then(|img| img.remote_url.clone());

    let collection = movie.collection.and_then(|c| {
        Some(flasharr_core::ports::CollectionRef {
            tmdb_id: c.tmdb_id?,
            name: c.title?,
        })
    });

    LibraryEntry {
        library_id: movie.id,
        kind: LibraryKind::Radarr,
        title: movie.title,
        year: (movie.year > 0).then_some(movie.year),
        monitored: movie.monitored,
        has_file: movie.has_file,
        path: movie.path,
        season_count: None,
        episode_file_count: None,
        total_episode_count: None,
        runtime_minutes: (movie.runtime > 0).then_some(movie.runtime),
        air_date,
        quality_profile: None, // TODO(M7-9-optimize): one-shot fetch of quality profiles
        delay_profile: None,
        tags: Vec::new(), // TODO(M7-9-optimize): one-shot fetch of tags
        root_folder_path: movie.root_folder_path,
        size_on_disk: movie.size_on_disk,
        status: movie.status,
        genres: movie.genres,
        rating: movie.ratings.and_then(|r| r.value),
        poster,
        tmdb_id: movie.tmdb_id,
        tvdb_id: None,
        collection,
    }
}

#[async_trait]
impl LibraryAdmin for RadarrManager {
    fn kind(&self) -> LibraryKind {
        LibraryKind::Radarr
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
                eta: 0,
                kind: LibraryKind::Radarr,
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
                kind: LibraryKind::Radarr,
                failed: false,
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
                kind: LibraryKind::Radarr,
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
                kind: LibraryKind::Radarr,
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
                kind: LibraryKind::Radarr,
                monitored: r.monitored,
                has_file: r.has_file,
            })
            .collect())
    }

    async fn search_missing(&self, cutoff: bool) -> Result<CommandTicket, CoreError> {
        let command = if cutoff {
            CommandRequest::cutoff_unmet_movies_search()
        } else {
            CommandRequest::missing_movies_search()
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
        let records = self.client.collections().await?;
        Ok(records
            .into_iter()
            .map(|r| Collection {
                id: r.id,
                title: r.title.unwrap_or_default(),
                tmdb_id: r.tmdb_id,
                movie_ids: r.movies.iter().filter_map(|m| m.id).collect(),
            })
            .collect())
    }

    async fn update_collection(&self, collection: &Collection) -> Result<Collection, CoreError> {
        let record = super::models::CollectionRecord {
            id: collection.id,
            title: Some(collection.title.clone()),
            tmdb_id: collection.tmdb_id,
            movies: collection
                .movie_ids
                .iter()
                .map(|id| super::models::CollectionMovieRecord { id: Some(*id) })
                .collect(),
        };
        let saved = self.client.update_collection(&record).await?;
        Ok(Collection {
            id: saved.id,
            title: saved.title.unwrap_or_default(),
            tmdb_id: saved.tmdb_id,
            movie_ids: saved.movies.iter().filter_map(|m| m.id).collect(),
        })
    }

    async fn bulk_update_collections(&self, ids: &[i64]) -> Result<usize, CoreError> {
        if ids.is_empty() {
            return Ok(0);
        }
        let body = CollectionUpdateAllRequest {
            collection_ids: ids.to_vec(),
        };
        self.client.bulk_update_collections(&body).await?;
        Ok(ids.len())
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
        let tasks = self.client.system_tasks().await?;
        let valid = tasks
            .iter()
            .any(|t| t.task_name.as_deref() == Some(task_name) || t.name == task_name);
        if !valid {
            return Err(CoreError::invalid(format!(
                "Radarr: task '{task_name}' is not a scheduled task"
            )));
        }

        let command = CommandRequest::task(task_name);
        let response = self.client.post_command(&command).await?;
        Ok(CommandTicket(response.id.to_string()))
    }
}
