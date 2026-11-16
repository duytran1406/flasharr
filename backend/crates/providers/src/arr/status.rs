//! Confirming that Sonarr or Radarr actually imported the placed files.
//!
//! Spec `placement-import.md` rules 42 to 45. Two signals, either sufficient:
//!
//! * **history** — a `downloadFolderImported` record whose `downloadId` is the
//!   acquisition id. Sonarr and Radarr record it against the id the download
//!   client reported, which is ours. This is the only signal that covers an
//!   upgrade unambiguously.
//! * **the file** — the wanted episode or movie now has an episode file or
//!   movie file id that it did not have when the import was requested. A file
//!   that was already there (rule 38, an upgrade) is therefore *not* proof, so
//!   the ids seen at request time are stored in the ticket as the baseline
//!   (rule 45).
//!
//! A completed rescan command proves only that the scan ran, never that the
//! file was imported.

use flasharr_core::{
    domain::CoreError,
    ports::{ImportStatus, ImportTicket, LibraryKind},
};

use super::{
    http::{errors, ArrClient},
    models::{CommandStatus, HistoryPage},
    ticket::{TicketSpec, TicketTarget},
};

/// The file ids of the wanted part right now, and whether the whole part is
/// present.
#[derive(Debug, Clone, Default)]
pub struct Present {
    pub file_ids: Vec<i64>,
    pub complete: bool,
}

/// Where an import stands, from the manager's point of view.
pub async fn import_status(
    client: &ArrClient,
    expected: LibraryKind,
    ticket: &ImportTicket,
) -> Result<ImportStatus, CoreError> {
    let spec = TicketSpec::parse(ticket)?;
    if spec.kind != expected {
        return Err(errors::bad_body("the import ticket"));
    }
    let command = client.command(spec.command_id).await?;
    match command.status {
        CommandStatus::Failed | CommandStatus::Aborted | CommandStatus::Cancelled => {
            Ok(ImportStatus::Failed {
                message: match expected {
                    LibraryKind::Sonarr => "Sonarr rejected the import request.",
                    LibraryKind::Radarr => "Radarr rejected the import request.",
                }
                .into(),
            })
        }
        CommandStatus::Queued | CommandStatus::Started => Ok(ImportStatus::Pending),
        CommandStatus::Unknown => Err(CoreError::unavailable(
            "Sonarr/Radarr: the import command returned an unknown status",
        )),
        CommandStatus::Completed => confirm(client, &spec).await,
    }
}

/// The two confirmation signals, checked in order of strength.
async fn confirm(client: &ArrClient, spec: &TicketSpec) -> Result<ImportStatus, CoreError> {
    if history_confirms(client, spec).await? {
        return Ok(ImportStatus::Imported);
    }
    let present = read_present(client, spec.kind, spec.library_id, spec.target).await?;
    let replaced = present
        .file_ids
        .iter()
        .any(|id| !spec.baseline_file_ids.contains(id));
    if present.complete && replaced {
        return Ok(ImportStatus::Imported);
    }
    Ok(ImportStatus::Pending)
}

/// The file ids the wanted part holds now, for the baseline written into the
/// ticket at request time.
pub async fn present_files(
    client: &ArrClient,
    kind: LibraryKind,
    library_id: i64,
    target: TicketTarget,
) -> Result<Vec<i64>, CoreError> {
    let present = read_present(client, kind, library_id, target).await?;
    if present.complete {
        Ok(present.file_ids)
    } else {
        Ok(Vec::new())
    }
}

async fn read_present(
    client: &ArrClient,
    kind: LibraryKind,
    library_id: i64,
    target: TicketTarget,
) -> Result<Present, CoreError> {
    match (kind, target) {
        (LibraryKind::Radarr, _) => {
            let movie = client.movie(library_id).await?;
            Ok(Present {
                file_ids: movie
                    .movie_file
                    .map(|file| vec![file.id])
                    .unwrap_or_default(),
                complete: movie.has_file,
            })
        }
        (LibraryKind::Sonarr, TicketTarget::Movie) => Err(errors::bad_body("the import ticket")),
        (LibraryKind::Sonarr, target) => {
            let episodes = client.episodes(library_id).await?;
            let wanted: Vec<_> = episodes
                .into_iter()
                .filter(|entry| match target {
                    TicketTarget::Movie => false,
                    TicketTarget::Season { season } => entry.season_number == season,
                    TicketTarget::Episode { season, episode } => {
                        entry.season_number == season && entry.episode_number == episode
                    }
                })
                .collect();
            if wanted.is_empty() {
                // The series does not list that episode at all: nothing to
                // confirm, and not an error to retry.
                return Ok(Present::default());
            }
            Ok(Present {
                file_ids: wanted.iter().filter_map(|e| e.episode_file_id).collect(),
                complete: wanted.iter().all(|episode| episode.has_file),
            })
        }
    }
}

/// True when the manager's history holds a `downloadFolderImported` record for
/// this acquisition (rule 42).
async fn history_confirms(client: &ArrClient, spec: &TicketSpec) -> Result<bool, CoreError> {
    let page: HistoryPage = match spec.kind {
        LibraryKind::Sonarr => {
            client
                .history(&format!("seriesId={}", spec.library_id))
                .await?
        }
        LibraryKind::Radarr => {
            client
                .history(&format!("movieId={}", spec.library_id))
                .await?
        }
    };
    Ok(page.records.into_iter().any(|record| {
        record.event_type.as_deref() == Some("downloadFolderImported")
            && record
                .download_id
                .is_some_and(|id| id.eq_ignore_ascii_case(spec.acquisition.as_str()))
    }))
}
