//! Library managers: Sonarr and Radarr.

use std::time::Duration;

use async_trait::async_trait;

use crate::domain::{
    ids::AcquisitionId,
    media::{MediaRef, Target},
    time::Timestamp,
    CoreError,
};

/// Which library manager.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LibraryKind {
    Sonarr,
    Radarr,
}

/// A title as the library manager knows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LibraryItem {
    /// The manager's own id for the series or movie.
    pub library_id: i64,
    pub monitored: bool,
    /// True when the manager already has a file for the wanted part.
    pub has_file: bool,
    /// The manager's folder for this title, as the manager sees the path.
    pub path: Option<String>,
}

/// Files that were placed and should be imported.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlacedFiles {
    pub acquisition: AcquisitionId,
    pub media: MediaRef,
    pub target: Target,
    /// The placed files, as the library manager sees their paths.
    pub paths: Vec<String>,
}

/// The manager's handle for an import request.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ImportTicket(pub String);

/// Where an import stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImportStatus {
    Pending,
    Imported,
    Failed { message: String },
}

/// One title in the library, as a list shows it (ADR 0010).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LibraryEntry {
    /// The manager's own id for the series or movie.
    pub library_id: i64,
    pub kind: LibraryKind,
    pub title: String,
    pub year: Option<u16>,
    pub monitored: bool,
    /// True when the manager has at least one file for it.
    pub has_file: bool,
    /// The manager's folder for this title.
    pub path: Option<String>,
    /// Series only.
    pub season_count: Option<u32>,
    /// Series only: how many episodes have a file.
    pub episode_file_count: Option<u32>,
    /// Movies only.
    pub runtime_minutes: Option<u32>,
    /// When the next episode airs, or when the movie came out.
    pub air_date: Option<Timestamp>,
}

/// One episode of a series (ADR 0010).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LibraryEpisode {
    pub season: u32,
    pub episode: u32,
    pub title: String,
    pub air_date: Option<Timestamp>,
    pub has_file: bool,
}

/// One configured library manager.
#[async_trait]
pub trait LibraryManager: Send + Sync {
    /// Sonarr or Radarr.
    fn kind(&self) -> LibraryKind;

    /// The manager's entry for a title. `Ok(None)` only when the manager answered
    /// that it does not have it; any failure to ask is an error, never `None`.
    async fn lookup(&self, media: &MediaRef) -> Result<Option<LibraryItem>, CoreError>;

    /// Asks the manager to import placed files. Asking twice for the same
    /// acquisition returns the same ticket.
    async fn request_import(&self, placed: &PlacedFiles) -> Result<ImportTicket, CoreError>;

    /// Where an import stands. Read-only. An upgrade counts as imported only when
    /// the new file replaced the old one, not because a file already existed.
    async fn import_status(&self, ticket: &ImportTicket) -> Result<ImportStatus, CoreError>;

    /// The whole library of one kind. `kind` must be this manager's own; a
    /// mismatch is an error, never an empty list (ADR 0010).
    async fn all(&self, kind: LibraryKind) -> Result<Vec<LibraryEntry>, CoreError>;

    /// The episodes of one series. A movie manager has none.
    async fn episodes(&self, library_id: i64) -> Result<Vec<LibraryEpisode>, CoreError>;

    /// Titles airing (or releasing) between `from` and `to`, inclusive.
    async fn calendar(
        &self,
        from: Timestamp,
        to: Timestamp,
    ) -> Result<Vec<LibraryEntry>, CoreError>;

    /// How long a caller may hold a list from this manager before asking again.
    fn cache_ttl(&self) -> Duration;
}
