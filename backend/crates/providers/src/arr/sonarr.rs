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
    domain::{media::MediaKind, time::Timestamp, CoreError},
    ports::{
        ImportStatus, ImportTicket, LibraryEntry, LibraryEpisode, LibraryItem, LibraryKind,
        LibraryManager, PlacedFiles,
    },
};

use super::{
    http::{errors, ArrClient},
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
    // Stub: returns "not available" until M7-9 replaces this with the real
    // Sonarr v3 call. Nothing calls these yet.

    async fn add(
        &self,
        _media: &flasharr_core::domain::media::MediaRef,
        _options: &flasharr_core::ports::AddOptions,
    ) -> Result<LibraryItem, CoreError> {
        Err(CoreError::unavailable("Sonarr: add is not implemented yet (M7-9)"))
    }

    async fn update(
        &self,
        _library_id: i64,
        _patch: &flasharr_core::ports::LibraryPatch,
    ) -> Result<LibraryItem, CoreError> {
        Err(CoreError::unavailable(
            "Sonarr: update is not implemented yet (M7-9)",
        ))
    }

    async fn remove(
        &self,
        _library_id: i64,
        _options: &flasharr_core::ports::RemoveOptions,
    ) -> Result<flasharr_core::ports::RemoveOutcome, CoreError> {
        Err(CoreError::unavailable(
            "Sonarr: remove is not implemented yet (M7-9)",
        ))
    }

    async fn bulk_update(
        &self,
        _ids: &[i64],
        _patch: &flasharr_core::ports::LibraryPatch,
    ) -> Result<usize, CoreError> {
        Err(CoreError::unavailable(
            "Sonarr: bulk_update is not implemented yet (M7-9)",
        ))
    }

    async fn bulk_remove(
        &self,
        _ids: &[i64],
        _options: &flasharr_core::ports::RemoveOptions,
    ) -> Result<flasharr_core::ports::RemoveOutcome, CoreError> {
        Err(CoreError::unavailable(
            "Sonarr: bulk_remove is not implemented yet (M7-9)",
        ))
    }

    async fn set_monitored(
        &self,
        _scope: &flasharr_core::ports::MonitorScope,
    ) -> Result<usize, CoreError> {
        Err(CoreError::unavailable(
            "Sonarr: set_monitored is not implemented yet (M7-9)",
        ))
    }

    async fn search(
        &self,
        _media: &flasharr_core::domain::media::MediaRef,
        _target: &flasharr_core::ports::SearchTarget,
    ) -> Result<flasharr_core::ports::CommandTicket, CoreError> {
        Err(CoreError::unavailable(
            "Sonarr: search is not implemented yet (M7-9)",
        ))
    }

    async fn refresh(
        &self,
        _library_id: i64,
    ) -> Result<flasharr_core::ports::CommandTicket, CoreError> {
        Err(CoreError::unavailable(
            "Sonarr: refresh is not implemented yet (M7-9)",
        ))
    }

    async fn rename(
        &self,
        _scope: &flasharr_core::ports::RenameScope,
    ) -> Result<flasharr_core::ports::CommandTicket, CoreError> {
        Err(CoreError::unavailable(
            "Sonarr: rename is not implemented yet (M7-9)",
        ))
    }

    async fn import_files(
        &self,
        _library_id: i64,
        _options: &flasharr_core::ports::ImportOptions,
    ) -> Result<Vec<flasharr_core::ports::ImportedFile>, CoreError> {
        Err(CoreError::unavailable(
            "Sonarr: import_files is not implemented yet (M7-9)",
        ))
    }

    async fn remove_file(&self, _library_id: i64, _file_id: i64) -> Result<(), CoreError> {
        Err(CoreError::unavailable(
            "Sonarr: remove_file is not implemented yet (M7-9)",
        ))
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

/// Converts a Sonarr series entry to a `LibraryEntry`.
fn series_to_entry(series: super::models::ArrSeries) -> LibraryEntry {
    let air_date = series
        .next_airing
        .as_deref()
        .and_then(super::dates::parse_rfc3339);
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
        path: series.path,
        season_count: series.statistics.as_ref().map(|st| st.season_count),
        episode_file_count: series.statistics.as_ref().map(|st| st.episode_file_count),
        total_episode_count: None, // M7-9: populate from statistics.episodeCount
        runtime_minutes: None,
        air_date,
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
        tvdb_id: None,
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
