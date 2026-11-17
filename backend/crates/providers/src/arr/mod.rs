//! Adapters for Sonarr and Radarr.
//!
//! Shared HTTP layer in [`http`]. One file per manager implementing
//! [`LibraryManager`]: [`sonarr::SonarrManager`] (by TVDB id),
//! [`radarr::RadarrManager`] (by TMDB id).
//!
//! The import ticket encodes everything confirmation needs — the manager, the
//! command id, the wanted target, the file ids present before the import and
//! the acquisition id — so an import resumed after a restart confirms with
//! the stored ticket alone. See [`ticket`].
//!
//! Descriptors in [`descriptor`] register the library managers and health checks.

pub mod client;
pub mod dates;
pub mod descriptor;
pub mod health;
pub mod http;
pub mod metadata;
pub mod models;
pub mod radarr;
pub mod settings;
pub mod sonarr;
pub mod status;
pub mod ticket;
