//! Adapters for external systems, one module per system.
//!
//! Depends on `flasharr-core` only (ARCHITECTURE section 2). Every provider
//! follows the layout Fshare set in task M2-1:
//!
//! - `src/<provider>/` holds everything about one system. A provider never
//!   imports another provider's module; shared helpers live in [`common`].
//! - `descriptor.rs` describes the plugin (its fields, which are secret, the
//!   ports it provides) and holds the factory the registry calls. The factory
//!   does no network I/O. The server registers the descriptor with one line in
//!   `bootstrap/wiring.rs`.
//! - `client.rs` has one method per endpoint and returns typed models from
//!   `models.rs`; `errors.rs` turns failures into `CoreError` classes and keeps
//!   their cause in the message, without secrets.
//! - Port implementations get a file each (`resolver.rs`, `health.rs`, ...).
//! - HTTP clients are built only with [`common::http::build_client`], so every
//!   request has a timeout and credentials never follow a redirect to another
//!   origin.
//! - Tests: unit tests next to the code; contract tests in
//!   `tests/<provider>_contract.rs` against a local fake server answering with
//!   the fixtures in `tests/fixtures/<provider>/`, which hold no real
//!   credentials, tokens, emails or session ids; one live test marked
//!   `#[ignore]` that reads credentials from the environment.

pub mod alerts;
pub mod arr_migrate;
pub mod common;
pub mod dubbing;
pub mod fshare;
pub mod http_host;
pub mod lists;
pub mod mediaserver;
pub mod prowlarr;
pub mod qbittorrent;
pub mod stremio;
pub mod subtitles;
pub mod tmdb;
pub mod torbox;
pub mod torznab;
pub mod trackers_anime;
pub mod trackers_general;
pub mod trash_guides;
pub mod tvdb;

pub mod nuvio;
pub mod stream_plugins;
pub mod web_stream;
pub mod youtube;
