//! Stremio add-ons as a search source (`specs/stremio.md`).
//!
//! A user installs add-ons by URL; each configured instance is one add-on.
//! For a movie, an episode or a whole season with a known id, Flasharr asks
//! every add-on for its streams and keeps only those that carry a BitTorrent
//! info hash, as torrent search results. Stremio is a discovery source only;
//! a grabbed result is downloaded through the torrent path.
//!
//! | File | Holds |
//! |---|---|
//! | `descriptor.rs` | the `stremio` plugin and its factory |
//! | `source.rs` | `SearchSource` for one add-on |
//! | `client.rs` | HTTPS client with address guard, redirect and size limits |
//! | `manifest.rs` | install URL normalisation, manifest parsing |
//! | `streams.rs` | stream parsing and hint sanitising |
//! | `season.rs` | season search waves |
//! | `episode.rs` | season/episode tags in file names |
//! | `coverage.rs` | episode coverage from stream candidates |
//! | `settings.rs` | the plugin's settings and the per-add-on limiter |

pub mod client;
pub mod coverage;
pub mod descriptor;
pub mod episode;
pub mod library;
pub mod manifest;
pub mod season;
pub mod settings;
pub mod source;
pub mod streams;

pub use descriptor::{descriptor, descriptor_with_library, StremioFactory};
pub use settings::{AddonLimiter, PLUGIN};
