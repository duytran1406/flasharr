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
    domain::{media::MediaKind, time::Timestamp, CoreError},
    ports::{
        ImportStatus, ImportTicket, LibraryEntry, LibraryEpisode, LibraryItem, LibraryKind,
        LibraryManager, PlacedFiles,
    },
};

/// How long a library list may be held before Radarr is asked again.
const CACHE_TTL: std::time::Duration = std::time::Duration::from_secs(60);

use super::{
    http::{errors, ArrClient},
    status,
    ticket::{TicketSpec, TicketTarget},
};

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
        Ok(movie.map(|m| LibraryItem {
            library_id: m.id,
            monitored: m.monitored,
            has_file: m.has_file,
            path: m.path,
            // M7-9: populate from the v3 movie detail response.
            quality_profile: None,
            delay_profile: None,
            tags: Vec::new(),
            root_folder_path: None,
            size_on_disk: None,
            status: None,
            genres: Vec::new(),
            rating: None,
            poster: None,
            tmdb_id: Some(tmdb_id),
            tvdb_id: None,
            collection: None,
        }))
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
    // Stub: returns "not available" until M7-9 replaces this with the real
    // Radarr v3 call. Nothing calls these yet.

    async fn add(
        &self,
        _media: &flasharr_core::domain::media::MediaRef,
        _options: &flasharr_core::ports::AddOptions,
    ) -> Result<LibraryItem, CoreError> {
        Err(CoreError::unavailable(
            "Radarr: add is not implemented yet (M7-9)",
        ))
    }

    async fn update(
        &self,
        _library_id: i64,
        _patch: &flasharr_core::ports::LibraryPatch,
    ) -> Result<LibraryItem, CoreError> {
        Err(CoreError::unavailable(
            "Radarr: update is not implemented yet (M7-9)",
        ))
    }

    async fn remove(
        &self,
        _library_id: i64,
        _options: &flasharr_core::ports::RemoveOptions,
    ) -> Result<flasharr_core::ports::RemoveOutcome, CoreError> {
        Err(CoreError::unavailable(
            "Radarr: remove is not implemented yet (M7-9)",
        ))
    }

    async fn bulk_update(
        &self,
        _ids: &[i64],
        _patch: &flasharr_core::ports::LibraryPatch,
    ) -> Result<usize, CoreError> {
        Err(CoreError::unavailable(
            "Radarr: bulk_update is not implemented yet (M7-9)",
        ))
    }

    async fn bulk_remove(
        &self,
        _ids: &[i64],
        _options: &flasharr_core::ports::RemoveOptions,
    ) -> Result<flasharr_core::ports::RemoveOutcome, CoreError> {
        Err(CoreError::unavailable(
            "Radarr: bulk_remove is not implemented yet (M7-9)",
        ))
    }

    async fn set_monitored(
        &self,
        _scope: &flasharr_core::ports::MonitorScope,
    ) -> Result<usize, CoreError> {
        Err(CoreError::unavailable(
            "Radarr: set_monitored is not implemented yet (M7-9)",
        ))
    }

    async fn search(
        &self,
        _media: &flasharr_core::domain::media::MediaRef,
        _target: &flasharr_core::ports::SearchTarget,
    ) -> Result<flasharr_core::ports::CommandTicket, CoreError> {
        Err(CoreError::unavailable(
            "Radarr: search is not implemented yet (M7-9)",
        ))
    }

    async fn refresh(
        &self,
        _library_id: i64,
    ) -> Result<flasharr_core::ports::CommandTicket, CoreError> {
        Err(CoreError::unavailable(
            "Radarr: refresh is not implemented yet (M7-9)",
        ))
    }

    async fn rename(
        &self,
        _scope: &flasharr_core::ports::RenameScope,
    ) -> Result<flasharr_core::ports::CommandTicket, CoreError> {
        Err(CoreError::unavailable(
            "Radarr: rename is not implemented yet (M7-9)",
        ))
    }

    async fn import_files(
        &self,
        _library_id: i64,
        _options: &flasharr_core::ports::ImportOptions,
    ) -> Result<Vec<flasharr_core::ports::ImportedFile>, CoreError> {
        Err(CoreError::unavailable(
            "Radarr: import_files is not implemented yet (M7-9)",
        ))
    }

    async fn remove_file(&self, _library_id: i64, _file_id: i64) -> Result<(), CoreError> {
        Err(CoreError::unavailable(
            "Radarr: remove_file is not implemented yet (M7-9)",
        ))
    }
}

/// Converts a Radarr movie entry to a `LibraryEntry`.
fn movie_to_entry(movie: super::models::ArrMovie) -> LibraryEntry {
    let air_date = movie
        .digital_release
        .as_deref()
        .or(movie.in_cinemas.as_deref())
        .and_then(super::dates::parse_rfc3339);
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
        // M7-9: populate from the v3 movie detail response.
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
        tvdb_id: None,
        collection: None,
    }
}
