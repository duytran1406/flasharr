//! The `torbox` plugin: TorBox debrid service.
//!
//! Provides [`CacheChecker`] (is a torrent cached) and [`LinkResolver`] (turn a
//! cached torrent into direct HTTP links). The base URL is fixed to the public
//! TorBox API (T2); the stored setting is ignored, so there is one source of
//! truth and one default (B-TOR-11).

pub mod cache;
pub mod client;
pub mod descriptor;
pub mod errors;
pub mod health;
pub mod models;
pub mod resolver;
pub mod selection;
pub mod source;

pub use descriptor::{descriptor, PLUGIN};
