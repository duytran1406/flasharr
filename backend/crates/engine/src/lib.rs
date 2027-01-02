//! The internal HTTP download engine (task M2-3).
//!
//! It implements the core's `DownloadClient` for jobs made of direct links: one
//! stream per file, resume from a `.part` file with `Range`, link refresh through
//! the job's `LinkResolver`, the legacy retry policy as typed errors, an exact
//! concurrency limit, a shared speed limit, a content check, and progress
//! published once per second.
//!
//! The engine keeps no database. After a restart the acquisition supervisor
//! resubmits each unfinished job, and the engine resumes from the partial file.
//!
//! Depends on `flasharr-core` only (ARCHITECTURE section 2).

pub mod bt;
mod client;
mod content;
pub mod headers;
pub mod hls;
mod job;
mod limits;
mod progress;
mod resume;
mod retry;
mod runner;
mod scheduler;
pub mod segment;
mod settings;
mod transfer;

pub use bt::{Bt, TorrentInspectSnapshot, TorrentPeerSnapshot};
pub use client::{Engine, EngineConfig, SeedingStatus, CONNECT_TIMEOUT, IDLE_TIMEOUT, USER_AGENT};
pub use progress::{PROGRESS_INTERVAL, SPEED_WINDOW};
pub use retry::MAX_DELAY;
pub use runner::ResolverLookup;
pub use settings::{follow_settings, DownloadSettings, MAX_CONCURRENT, MIN_CONCURRENT};
