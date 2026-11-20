//! Discovery: browse media from metadata providers with library state merged in.

pub mod service;

#[cfg(test)]
mod service_tests;

pub use service::{DiscoveryItem, DiscoveryParts, DiscoveryService, LibraryState, TvResolution};
