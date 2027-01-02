//! S2S Get-Source & Materialize application service (ADR-0021).
//!
//! Pure domain/ports layer inside `flasharr-core` (zero I/O dependencies).

pub mod service;
#[cfg(test)]
mod tests;

use async_trait::async_trait;

use crate::domain::source_contract::{SourceDescriptor, SourceLookupQuery};

pub use service::{SourceLookupService, LOOKUP_CACHE_TTL, MATERIALIZE_TTL};

/// Supplies verified local library files (with optional MediaProbe & sidecar subtitles).
#[async_trait]
pub trait LocalSourceProvider: Send + Sync {
    async fn find_local(&self, query: &SourceLookupQuery) -> Vec<SourceDescriptor>;
}

/// Default no-op local source provider for minimal tests or builds without a library repo.
pub struct NoLocalSources;

#[async_trait]
impl LocalSourceProvider for NoLocalSources {
    async fn find_local(&self, _query: &SourceLookupQuery) -> Vec<SourceDescriptor> {
        Vec::new()
    }
}

/// Reports the non-sensitive egress tag associated with Flasharr's outbound resolver route.
pub trait EgressInfoProvider: Send + Sync {
    fn egress_tag(&self) -> String;
}

/// Default direct egress reporter.
pub struct DirectEgressInfo;

impl EgressInfoProvider for DirectEgressInfo {
    fn egress_tag(&self) -> String {
        "direct".to_owned()
    }
}
