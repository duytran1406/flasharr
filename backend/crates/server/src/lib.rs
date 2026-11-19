//! The Flasharr server: HTTP API, realtime feed, Sonarr/Radarr emulation and wiring.
//!
//! This is the only crate that knows all the others (the composition root).

pub mod bootstrap;
pub mod build_info;
pub mod config;
pub mod emulation;
pub mod http;
pub mod infra;
