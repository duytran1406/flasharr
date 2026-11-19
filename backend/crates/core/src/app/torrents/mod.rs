//! Torrent query engine: filter, sort, facet and paginate torrent rows.
//!
//! All functions are pure — no ports, no I/O, no traits. The caller provides
//! an iterator of [`TorrentRow`] values; the engine returns a window, facets
//! and a total count.

mod facets;
mod filter;
mod query;
mod sort;

pub use facets::{build_facets, Facets};
pub use filter::{Filter, TextField, TextFilter};
pub use query::{Query, Window, DEFAULT_LIMIT, MAX_LIMIT};
pub use sort::{apply_sort, Sort, SortDir, SortKey};

use crate::domain::ids::ClientId;

/// qBittorrent's ETA value for "infinity" (about 100 days).
///
/// Any ETA at or above this value is treated as "no ETA" and sorts last
/// when ascending.
pub const ETA_INFINITY: i64 = 8_640_000;

/// One row in the torrent table: richer than [`crate::ports::ClientItem`],
/// carrying every field the UI columns display or the query engine filters on.
#[derive(Clone, Debug, PartialEq)]
pub struct TorrentRow {
    /// The qBittorrent instance that holds this torrent.
    pub instance_id: ClientId,
    /// Lower-case info hash. Stable row id and sort tie-break.
    pub hash: String,
    pub name: String,
    /// Size in bytes.
    pub size: i64,
    /// Fraction complete, 0.0 to 1.0.
    pub progress: f64,
    /// Download speed, bytes per second.
    pub dlspeed: i64,
    /// Upload speed, bytes per second.
    pub upspeed: i64,
    /// Seconds remaining. Values >= [`ETA_INFINITY`] mean "no ETA".
    pub eta: i64,
    /// qBittorrent state word (e.g. `downloading`, `stalledUP`, `pausedDL`).
    pub state: String,
    pub category: String,
    /// Tags, already split from qBittorrent's comma-separated field.
    pub tags: Vec<String>,
    /// Primary tracker host, extracted upstream.
    pub tracker_host: Option<String>,
    pub save_path: String,
    pub content_path: String,
    pub downloaded: i64,
    pub amount_left: i64,
    pub num_seeds: i64,
    pub num_leechs: i64,
    /// Unix seconds when the torrent was added. 0 means unknown.
    pub added_on: i64,
    /// Unix seconds when the torrent completed. 0 or -1 means not yet.
    pub completion_on: i64,
}
