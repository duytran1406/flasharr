//! The Fshare folder crawler, sync and search source (task M3-4 part B).
//!
//! | File | Holds |
//! |---|---|
//! | `model` | parsed source list, API item shape, name parsing |
//! | `parse` | folder and file API responses, JSON and XML |
//! | `client` | the folder API client: retries, back-off, concurrency |
//! | `crawler` | BFS crawl of one source, snapshots, FTS items |
//! | `sync` | one-at-a-time sync, startup reset, error persistence |
//! | `source` | `SearchSource` over `CatalogIndex` and query variants |
//!
//! Legacy `println!` calls are replaced with `tracing`.

pub mod client;
pub mod crawler;
pub mod model;
mod parse;
pub mod source;
pub mod sync;

pub use model::FolderSource;
