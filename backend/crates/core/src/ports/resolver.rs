//! Link resolvers: turn a locator into direct HTTP links for the engine.

use std::time::Duration;

use async_trait::async_trait;

use crate::domain::{
    ids::ProviderId,
    locator::{Locator, SensitiveUrl},
    time::Timestamp,
    CoreError,
};

/// How the download engine fetches a [`DirectLink`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DirectLinkKind {
    /// A single HTTP file (segmented or single-stream).
    #[default]
    File,
    /// An HLS (`.m3u8`) VOD playlist downloaded as parallel segments and remuxed to MKV.
    Hls,
}

/// A link the engine can download with plain HTTP.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DirectLink {
    pub url: SensitiveUrl,
    /// Path of the file relative to the acquisition's folder.
    pub file_name: String,
    pub size_bytes: Option<u64>,
    /// When the provider says the link stops working, if it says.
    pub expires_at: Option<Timestamp>,
    /// Whether the URL answers repeated requests (ADR-0018). `false` means
    /// the link may be one-time: the engine downloads it without probing or
    /// range requests, so the single fetch is never burned. Resolvers set
    /// `true` only for URLs known to serve ranges again and again.
    pub reusable: bool,
    /// Hex digest of the file the provider supplies for verification, when
    /// it says the algorithm (`sha256:<hex>`; `None` when it does not).
    /// The engine checks it before finalizing and re-downloads on mismatch.
    pub checksum: Option<String>,
    /// Optional upstream HTTP headers required by the stream CDN
    /// (`Referer`, `Origin`, `User-Agent`, `Cookie`).
    pub headers: Vec<crate::domain::locator::StreamHeader>,
    /// How the engine fetches this link: single-file HTTP or HLS playlist + remux.
    pub stream_kind: DirectLinkKind,
}

/// The result of asking a resolver for links.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResolveOutcome {
    /// The links are ready.
    Ready(Vec<DirectLink>),
    /// The remote side is preparing them (for example a debrid service fetching a
    /// cached torrent). Ask again after `retry_after`.
    Pending { retry_after: Duration },
}

/// One configured file host or debrid account.
#[async_trait]
pub trait LinkResolver: Send + Sync {
    /// The configured instance.
    fn id(&self) -> ProviderId;

    /// True when this resolver can resolve the locator. Pure and cheap.
    fn handles(&self, locator: &Locator) -> bool;

    /// Resolves the locator. Calling it again for the same locator continues the
    /// same remote work; it must not create a second remote item.
    /// `Unavailable` means this resolver cannot fetch it (not cached, file gone).
    async fn resolve(&self, locator: &Locator) -> Result<ResolveOutcome, CoreError>;

    /// Resolves the locator scoped to an optional media [`crate::domain::media::Target`]
    /// (e.g. picking only `S01E01` or `Season 1` from a multi-file pack).
    async fn resolve_for_target(
        &self,
        locator: &Locator,
        _target: Option<&crate::domain::media::Target>,
    ) -> Result<ResolveOutcome, CoreError> {
        self.resolve(locator).await
    }

    /// Resolves the locator scoped to an optional media target and explicit
    /// torrent-relative file selection.
    async fn resolve_for_selection(
        &self,
        locator: &Locator,
        target: Option<&crate::domain::media::Target>,
        _selected_files: &[String],
    ) -> Result<ResolveOutcome, CoreError> {
        self.resolve_for_target(locator, target).await
    }

    /// Resolves the locator with optional acquisition media/title context
    /// (used by `StreamResolver` to name output files deterministically and
    /// re-materialize expired stream URLs from the originating search source).
    async fn resolve_with_context(
        &self,
        locator: &Locator,
        _media: Option<&crate::domain::media::MediaRef>,
        target: Option<&crate::domain::media::Target>,
        _title: Option<&str>,
        selected_files: &[String],
    ) -> Result<ResolveOutcome, CoreError> {
        self.resolve_for_selection(locator, target, selected_files)
            .await
    }

    /// A fresh link for one that expired or was refused.
    async fn refresh(&self, link: &DirectLink) -> Result<DirectLink, CoreError>;

    /// Removes anything the resolver created remotely for this locator.
    /// Idempotent: releasing twice, or releasing something never resolved, is `Ok`.
    async fn release(&self, locator: &Locator) -> Result<(), CoreError>;
}
