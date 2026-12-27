//! Dubarr V2 BFF application service, 5-scope catalog expansion, and client port.
//!
//! Pure Rust with zero HTTP or database library dependencies (`ADR 0008`).

pub mod client;
pub mod expand;
pub mod models;
pub mod outbox;
pub mod service;

pub use client::DubbingClient;
pub use expand::expand_scope;
pub use models::{
    canonical_scope_key, DubbingBinaryResponse, DubbingBulkQueueAction, DubbingBulkQueueRequest,
    DubbingConfigView, DubbingGovernorSignals, DubbingJobStatus, DubbingJsonResponse,
    DubbingLanesTelemetry, DubbingMethod, DubbingPoolTelemetry, DubbingResourceGovernor,
    DubbingScope, DubbingWipLedger, ExpandedDubbingItem, ExpandedDubbingScope, ProbedTrackSummary,
    SyncRosterRequest, UpdateDubbingConfig, DUBBING_API_KEY_NAME, DUBBING_SECRET_SCOPE,
};
pub use outbox::{DubbingWebhookOutboxRow, DubbingWebhookOutboxStore};
pub use service::DubbingService;

#[cfg(test)]
mod tests;
