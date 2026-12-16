//! The Flasharr server: HTTP API, realtime feed, embedded library managers and wiring.
//!
//! This is the only crate that knows all the others (the composition root).

pub mod bootstrap;
pub mod build_info;
pub mod config;
pub mod http;
pub mod infra;
