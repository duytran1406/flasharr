//! The acquisition pipeline (ARCHITECTURE sections 3 and 7).
//!
//! An acquisition is one thing Flasharr is fetching, whichever executor does it.
//! This module owns its life:
//!
//! - [`AcquisitionService`] creates acquisitions (duplicate check, plan, store)
//!   and is what the HTTP layer calls.
//! - [`planner`] chooses the ways to fetch a locator from capabilities of the
//!   resolvers and clients that exist, never from provider names.
//! - [`Supervisor`] is the single writer of state: it resolves links, hands jobs
//!   to download clients, follows their reports, places finished files, reacts to
//!   failures by error class, and recovers what a restart interrupted.
//!
//! Nothing here names a provider. If a decision needs to know which provider it
//! is dealing with, a port is missing something.

mod advance;
mod client_events;
mod commands;
pub mod dedupe;
pub mod failure;
mod file_lifecycle;
pub mod labels;
pub mod placement;
pub mod planner;
pub mod progress;
pub mod providers;
mod reactions;
pub mod recovery;
mod service;
mod supervisor;

#[cfg(test)]
mod command_tests;
#[cfg(test)]
mod recovery_tests;
#[cfg(test)]
mod service_tests;
#[cfg(test)]
mod supervisor_tests;
#[cfg(test)]
mod test_support;

pub use failure::{Reaction, RetryPolicy};
pub use placement::{Downloaded, KeepInDownloadFolder, PlacementOutcome, PlacementStep};
pub use providers::{Providers, RegistryProviders};
pub use recovery::{Recovery, RecoveryReport, UNFINISHED};
pub use service::{AcquisitionService, CreateOutcome, NewAcquisition, TorrentLocatorResolver};
pub use supervisor::{PipelineConfig, PipelineParts, Supervisor};

pub mod stream_only_guard;
