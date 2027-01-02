//! Safe upstream HTTP header attachment for direct and HLS stream downloads.

use flasharr_core::domain::locator::StreamHeader;
use reqwest::{
    header::{HeaderName, HeaderValue},
    RequestBuilder, Url,
};

const BLOCKED_HEADERS: &[&str] = &[
    "host",
    "range",
    "content-length",
    "connection",
    "transfer-encoding",
    "te",
    "upgrade",
    "proxy-authorization",
];

/// Attaches sanitized `StreamHeader`s to an outgoing request.
///
/// Hop-by-hop and request-framing headers are always dropped. `Cookie` and
/// `Authorization` are only forwarded when `target_url` shares the same host
/// (or parent domain) as `origin_url`.
pub fn apply_link_headers(
    mut req: RequestBuilder,
    target_url: &str,
    origin_url: &str,
    headers: &[StreamHeader],
) -> RequestBuilder {
    if headers.is_empty() {
        return req;
    }
    let same_site = same_host_or_parent(origin_url, target_url);
    for h in headers {
        let lower = h.name.trim().to_ascii_lowercase();
        if lower.is_empty() || BLOCKED_HEADERS.contains(&lower.as_str()) {
            continue;
        }
        if !same_site && matches!(lower.as_str(), "cookie" | "authorization") {
            continue;
        }
        if let (Ok(name), Ok(value)) = (
            HeaderName::from_bytes(h.name.trim().as_bytes()),
            HeaderValue::from_str(h.value.trim()),
        ) {
            req = req.header(name, value);
        }
    }
    req
}

fn same_host_or_parent(origin_url: &str, target_url: &str) -> bool {
    let (Ok(origin), Ok(target)) = (Url::parse(origin_url), Url::parse(target_url)) else {
        return false;
    };
    let (Some(oh), Some(th)) = (origin.host_str(), target.host_str()) else {
        return false;
    };
    let oh = oh.trim_end_matches('.').to_ascii_lowercase();
    let th = th.trim_end_matches('.').to_ascii_lowercase();
    if oh == th {
        return true;
    }
    let o_parts: Vec<&str> = oh.split('.').collect();
    let t_parts: Vec<&str> = th.split('.').collect();
    if o_parts.len() >= 2 && t_parts.len() >= 2 {
        return o_parts[o_parts.len() - 2..] == t_parts[t_parts.len() - 2..];
    }
    false
}
