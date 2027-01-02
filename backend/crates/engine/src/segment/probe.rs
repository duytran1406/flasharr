//! The transfer-mode probe: can this URL be fetched in segments?
//!
//! One cheap request (`Range: bytes=0-0`, fallback `bytes=0-1`) asks the
//! server whether it honours ranges and what the full size is. A link whose
//! resolver marked it single-use is never probed (ADR-0018): the probe would
//! burn the one fetch.

use std::time::Duration;

use reqwest::{header, StatusCode};
use tokio_util::sync::CancellationToken;

use crate::retry::Failure;

/// What one probe learned about a URL.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Probe {
    /// The full size when the server said one (Content-Range or
    /// Content-Length); `None` means unknown.
    pub total: Option<u64>,
    /// The server answered a range request with `206`.
    pub range_ok: bool,
}

/// Probes `url` with optional upstream headers. Never called for a single-use link.
pub async fn probe(
    http: &reqwest::Client,
    url: &str,
    idle_timeout: Duration,
    cancel: &CancellationToken,
) -> Result<Probe, Failure> {
    probe_with_headers(http, url, &[], idle_timeout, cancel).await
}

/// Probes `url` attaching sanitized upstream `headers`.
pub async fn probe_with_headers(
    http: &reqwest::Client,
    url: &str,
    headers: &[flasharr_core::domain::locator::StreamHeader],
    idle_timeout: Duration,
    cancel: &CancellationToken,
) -> Result<Probe, Failure> {
    for range in ["bytes=0-0", "bytes=0-1"] {
        let request = crate::headers::apply_link_headers(
            http.get(url).header(header::RANGE, range),
            url,
            url,
            headers,
        );
        let response = tokio::select! {
            () = cancel.cancelled() => return Err(Failure::Cancelled),
            sent = tokio::time::timeout(idle_timeout, request.send()) => match sent {
                Err(_) => return Err(Failure::Timeout),
                Ok(sent) => sent.map_err(|error| crate::transfer::classify(&error))?,
            },
        };
        let status = response.status();
        if status == StatusCode::PARTIAL_CONTENT {
            if let Some((start, total)) = crate::transfer::content_range(&response) {
                if start == 0 {
                    return Ok(Probe {
                        total,
                        range_ok: true,
                    });
                }
            }
            // A `206` for a range that did not start at 0 is nonsense for
            // our purpose: treat it as no range support.
            return Ok(Probe {
                total: response.content_length(),
                range_ok: false,
            });
        }
        if status.is_success() {
            // The server ignored the range: no segments, but the
            // Content-Length still tells the size.
            return Ok(Probe {
                total: response.content_length(),
                range_ok: false,
            });
        }
        if status != StatusCode::RANGE_NOT_SATISFIABLE {
            return Err(Failure::Status {
                code: status.as_u16(),
                retry_after: crate::transfer::retry_after(&response),
            });
        }
        // `416` on `0-0` happens for servers that reject zero-length ranges;
        // retry once with a one-byte range before giving up on ranges.
    }
    Err(Failure::RangeNotSatisfiable)
}
