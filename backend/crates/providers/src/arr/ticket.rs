//! The import ticket: what was asked of Sonarr or Radarr, encoded in a string.
//!
//! The frozen [`LibraryManager`](flasharr_core::ports::LibraryManager) port
//! carries the import's identity in an opaque [`ImportTicket`] and nothing
//! else, and the ticket is stored with the acquisition, so it has to survive a
//! restart. It therefore encodes everything confirmation needs (spec
//! `placement-import.md` rules 42 and 45):
//!
//! `v1:<kind>:<library id>:<command id>:<target>:<baseline>:<acquisition id>`
//!
//! * `kind` — `sonarr` or `radarr`, so a ticket handed to the wrong manager is
//!   rejected instead of being read as that manager's ids.
//! * `baseline` — the file ids the wanted part had when the import was
//!   requested, comma separated, or `-` for none. A file that already existed
//!   is not proof that *this* download was imported (rules 38 and 45), so
//!   confirmation requires a file id that is not in the baseline.
//! * `acquisition id` — last, and may itself contain `:`, so it is read as the
//!   whole remainder.
//!
//! `TicketBook` additionally remembers the ticket issued for an acquisition,
//! because the port says asking twice returns the same ticket.

use std::collections::HashMap;
use std::sync::Mutex;

use flasharr_core::{
    domain::{ids::AcquisitionId, CoreError},
    ports::{ImportTicket, LibraryKind, PlacedFiles},
};

use super::http::errors;

/// The prefix of every ticket this module writes.
const PREFIX: &str = "v1";

/// The part of a title an import was asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TicketTarget {
    Movie,
    Episode { season: u32, episode: u32 },
    Season { season: u32 },
}

/// Everything one import ticket carries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TicketSpec {
    pub kind: LibraryKind,
    /// The manager's id for the series or movie.
    pub library_id: i64,
    /// The manager's id for the rescan command.
    pub command_id: i64,
    pub target: TicketTarget,
    /// The file ids the wanted part had before the import (none = it had no
    /// file). A file id from this set never confirms the import.
    pub baseline_file_ids: Vec<i64>,
    pub acquisition: AcquisitionId,
}

impl TicketSpec {
    /// Writes the ticket in the format [`TicketSpec::parse`] reads.
    pub fn encode(&self) -> ImportTicket {
        let kind = match self.kind {
            LibraryKind::Sonarr => "sonarr",
            LibraryKind::Radarr => "radarr",
        };
        let target = match self.target {
            TicketTarget::Movie => "movie".to_owned(),
            TicketTarget::Season { season } => format!("s{season}"),
            TicketTarget::Episode { season, episode } => format!("s{season}e{episode}"),
        };
        let baseline = if self.baseline_file_ids.is_empty() {
            "-".to_owned()
        } else {
            self.baseline_file_ids
                .iter()
                .map(i64::to_string)
                .collect::<Vec<_>>()
                .join(",")
        };
        ImportTicket(format!(
            "{PREFIX}:{kind}:{}:{}:{target}:{baseline}:{}",
            self.library_id,
            self.command_id,
            self.acquisition.as_str()
        ))
    }

    /// Reads a ticket [`TicketSpec::encode`] wrote. Anything else is an error:
    /// a ticket is never guessed at.
    pub fn parse(ticket: &ImportTicket) -> Result<Self, CoreError> {
        let mut parts = ticket.0.splitn(7, ':');
        let prefix = parts.next();
        if prefix != Some(PREFIX) {
            return Err(errors::bad_body("the import ticket"));
        }
        let kind = match parts.next() {
            Some("sonarr") => LibraryKind::Sonarr,
            Some("radarr") => LibraryKind::Radarr,
            _ => return Err(errors::bad_body("the import ticket")),
        };
        let library_id = parse_id(parts.next())?;
        let command_id = parse_id(parts.next())?;
        let target = parse_target(parts.next())?;
        let baseline_file_ids = match parts.next() {
            Some("-") => Vec::new(),
            Some(value) => value
                .split(',')
                .map(|id| parse_id(Some(id)))
                .collect::<Result<Vec<_>, _>>()?,
            None => return Err(errors::bad_body("the import ticket")),
        };
        let acquisition = parts
            .next()
            .filter(|value| !value.is_empty())
            .and_then(|value| AcquisitionId::new(value).ok())
            .ok_or_else(|| errors::bad_body("the import ticket"))?;
        Ok(Self {
            kind,
            library_id,
            command_id,
            target,
            baseline_file_ids,
            acquisition,
        })
    }
}

fn parse_id(value: Option<&str>) -> Result<i64, CoreError> {
    value
        .and_then(|value| value.parse::<i64>().ok())
        .filter(|id| *id > 0)
        .ok_or_else(|| errors::bad_body("the import ticket"))
}

fn parse_target(value: Option<&str>) -> Result<TicketTarget, CoreError> {
    let value = value.ok_or_else(|| errors::bad_body("the import ticket"))?;
    if value == "movie" {
        return Ok(TicketTarget::Movie);
    }
    let rest = value
        .strip_prefix('s')
        .ok_or_else(|| errors::bad_body("the import ticket"))?;
    let (season, episode) = match rest.split_once('e') {
        Some((season, episode)) => (season, Some(episode)),
        None => (rest, None),
    };
    let season = season
        .parse::<u32>()
        .map_err(|_| errors::bad_body("the import ticket"))?;
    match episode {
        Some(episode) => Ok(TicketTarget::Episode {
            season,
            episode: episode
                .parse::<u32>()
                .map_err(|_| errors::bad_body("the import ticket"))?,
        }),
        None => Ok(TicketTarget::Season { season }),
    }
}

/// The tickets already issued, by acquisition.
///
/// The [`LibraryManager`](flasharr_core::ports::LibraryManager) contract says
/// asking twice for the same acquisition returns the same ticket. Sonarr and
/// Radarr create a new command on every `POST /api/v3/command`, so the first
/// ticket is remembered here and returned again.
///
/// `ponytail:` in-process only, unbounded. After a restart a second
/// `request_import` sends a second rescan; the ticket already stored with the
/// acquisition still confirms, because it carries everything confirmation
/// needs.
#[derive(Default)]
pub struct TicketBook {
    inner: Mutex<HashMap<String, ImportTicket>>,
}

impl TicketBook {
    /// The ticket for `placed` if one was already issued.
    pub fn get(&self, placed: &PlacedFiles) -> Option<ImportTicket> {
        self.inner
            .lock()
            .ok()
            .and_then(|map| map.get(placed.acquisition.as_str()).cloned())
    }

    /// Remembers `ticket` for `placed`.
    pub fn remember(&self, placed: &PlacedFiles, ticket: &ImportTicket) {
        if let Ok(mut map) = self.inner.lock() {
            map.insert(placed.acquisition.as_str().to_owned(), ticket.clone());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(target: TicketTarget, baseline_file_ids: Vec<i64>) -> TicketSpec {
        TicketSpec {
            kind: LibraryKind::Sonarr,
            library_id: 42,
            command_id: 123,
            target,
            baseline_file_ids,
            acquisition: AcquisitionId::new("acq:with:colons").unwrap(),
        }
    }

    #[test]
    fn every_target_round_trips() {
        for (target, baseline) in [
            (TicketTarget::Movie, vec![]),
            (TicketTarget::Movie, vec![7]),
            (TicketTarget::Season { season: 2 }, vec![]),
            (TicketTarget::Season { season: 2 }, vec![1, 2, 3]),
            (
                TicketTarget::Episode {
                    season: 2,
                    episode: 7,
                },
                vec![31],
            ),
        ] {
            let ticket = spec(target, baseline.clone()).encode();
            let parsed = TicketSpec::parse(&ticket).unwrap();
            assert_eq!(parsed, spec(target, baseline), "{ticket:?}");
        }
    }

    #[test]
    fn a_ticket_that_is_not_ours_is_rejected() {
        for raw in [
            "",
            "123",
            "v1",
            "v2:sonarr:42:1:movie:-:a",
            "v1:emby:42:1:movie:-:a",
        ] {
            assert!(
                TicketSpec::parse(&ImportTicket(raw.into())).is_err(),
                "{raw:?} must be rejected"
            );
        }
    }

    #[test]
    fn malformed_ids_and_targets_are_rejected() {
        for raw in [
            "v1:sonarr:0:1:movie:-:a",
            "v1:sonarr:42:x:movie:-:a",
            "v1:sonarr:42:1:season:-:a",
            "v1:sonarr:42:1:s2e:-:a",
            "v1:sonarr:42:1:movie:notanumber:a",
            "v1:sonarr:42:1:movie:1,,2:a",
            "v1:sonarr:42:1:movie:-:",
        ] {
            assert!(
                TicketSpec::parse(&ImportTicket(raw.into())).is_err(),
                "{raw:?} must be rejected"
            );
        }
    }
}
