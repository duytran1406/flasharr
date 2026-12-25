//! Fshare: login, direct links for file links, account health, and the folder
//! catalog crawler and search source (`specs/fshare.md`).
//!
//! | File | Holds |
//! |---|---|
//! | `descriptor.rs` | the `fshare` plugin and its factory |
//! | `client.rs` | one method per API endpoint, timeouts, session types |
//! | `web.rs` | the web site tier: form login, profile check, download form |
//! | `session.rs` | login, reuse, re-login and back-off |
//! | `links.rs` | the one parser for Fshare links |
//! | `models.rs` | response shapes |
//! | `errors.rs` | failures to `CoreError` classes |
//! | `resolver.rs` | `LinkResolver` |
//! | `health.rs` | `ProviderHealth` |
//! | `folders/` | folder crawler, sync, catalog search source (M3-4) |

pub mod client;
pub mod descriptor;
pub mod errors;
pub mod folders;
pub mod health;
pub mod links;
pub mod models;
pub mod resolver;
pub mod search;
pub mod session;
pub mod web;

pub use descriptor::{descriptor, descriptor_with_secrets, FshareFactory, PLUGIN};
