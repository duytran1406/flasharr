//! Prowlarr: torrent search through a Prowlarr server
//! (`specs/torrent-debrid.md` rules P1-P12, S1-S7).
//!
//! | File | Holds |
//! |---|---|
//! | `descriptor.rs` | the `prowlarr` plugin and its factory |
//! | `client.rs` | one method per endpoint, timeouts, the API-key header |
//! | `models.rs` | response shapes and the Torznab XML parser |
//! | `errors.rs` | failures to `CoreError` classes |
//! | `source.rs` | `SearchSource`, lanes and dedupe |
//! | `download_ref.rs` | opaque download references and the `.torrent` fetch |

pub mod client;
pub mod descriptor;
pub mod download_ref;
pub mod errors;
pub mod models;
pub mod resolver;
pub mod source;

pub use descriptor::{descriptor, ProwlarrFactory, PLUGIN};
