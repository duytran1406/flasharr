//! In-memory fakes of every port, for tests of the core and of other crates.
//!
//! Compiled for this crate's tests and, for other crates, behind the `testing`
//! feature. Provider fakes are scriptable (queue a result for the next call, or
//! set a default) and record their calls. Storage fakes keep real behaviour
//! (compare-and-set, refusals, expiry) so app services can be tested against them.

mod acquisitions;
mod alerts;
mod auth;
mod catalog;
mod client;
mod clock;
mod directory;
mod files;
mod media;
mod providers;
mod script;
mod stores;

pub use acquisitions::{
    default_locator_key, filter_matches, InMemoryAcquisitionRepo, ListPosition,
};
pub use alerts::FakeAlertNotifier;
pub use auth::{InMemorySessionRepo, InMemoryUserRepo};
pub use catalog::InMemoryCatalogIndex;
pub use client::FakeDownloadClient;
pub use clock::{FakeClock, SequentialIds};
pub use directory::FixedProviders;
pub use files::{FakeFileOps, FileOp};
pub use media::{FakeLibraryAdmin, FakeLibraryManager, FakeMetadataProvider, FakeProviderHealth};
pub use providers::{FakeCacheChecker, FakeLinkResolver, FakeSearchSource};
pub use script::{Recorder, Script};
pub use stores::{InMemoryPluginInstanceRepo, InMemorySecretStore, InMemorySettingsRepo};
