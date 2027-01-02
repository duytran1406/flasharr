//! The sandbox's only IO capability: bounded, pinned public HTTPS GETs.
use flasharr_core::domain::CoreError;
use futures_util::StreamExt;
use reqwest::{Url, redirect::Policy};
use serde::Serialize;

use super::limits::{FETCH_TIMEOUT, MAX_FETCH_BYTES};
use crate::common::net_guard::{check_resolved, resolve};

#[derive(Serialize)]
pub struct FetchResponse {
    pub status: u16,
    pub body: String,
}

/// No caller headers, cookies, proxy, redirect following, or URL credentials.
pub async fn fetch(url: &str) -> Result<FetchResponse, CoreError> {
    tokio::time::timeout(FETCH_TIMEOUT, fetch_inner(url))
        .await
        .map_err(|_| CoreError::transient("nuvio fetch timed out"))?
}

pub fn validate_url(raw: &str) -> Result<Url, CoreError> {
    if raw.len() > 8192 {
        return Err(CoreError::invalid("nuvio fetch URL too long"));
    }
    let url = Url::parse(raw).map_err(|_| CoreError::invalid("nuvio fetch URL invalid"))?;
    if url.scheme() != "https"
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.port_or_known_default() != Some(443)
    {
        return Err(CoreError::invalid(
            "nuvio fetch requires public HTTPS on port 443",
        ));
    }
    if let Some(host) = url.host_str() {
        let literal = host.trim_start_matches('[').trim_end_matches(']');
        if let Ok(ip) = literal.parse::<std::net::IpAddr>() {
            check_resolved([ip])?;
        }
    }
    Ok(url)
}

async fn fetch_inner(raw: &str) -> Result<FetchResponse, CoreError> {
    let url = validate_url(raw)?;
    let host = url
        .host_str()
        .ok_or_else(|| CoreError::invalid("nuvio host missing"))?;
    let addrs = resolve(host.trim_start_matches('[').trim_end_matches(']'), 443).await?;
    check_resolved(addrs.iter().map(std::net::SocketAddr::ip))?;
    let client = reqwest::Client::builder()
        .no_proxy()
        .redirect(Policy::none())
        .timeout(FETCH_TIMEOUT)
        .resolve_to_addrs(host, &addrs)
        .build()
        .map_err(|_| CoreError::unavailable("nuvio fetch client unavailable"))?;
    let response = client
        .get(url.clone())
        .send()
        .await
        .map_err(|_| CoreError::unavailable("nuvio fetch request failed"))?;
    if matches!(response.status().as_u16(), 401 | 403 | 429)
        || response.headers().contains_key("cf-mitigated")
        || response
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| {
                v.split(';')
                    .next()
                    .is_some_and(|v| v.trim().eq_ignore_ascii_case("text/html"))
            })
    {
        return Err(CoreError::unavailable(
            "nuvio fetch access denied or HTML challenge unsupported",
        ));
    }
    if response.status().is_redirection() {
        return Err(CoreError::invalid("nuvio fetch redirects unsupported"));
    }
    if response
        .content_length()
        .is_some_and(|size| size > MAX_FETCH_BYTES as u64)
    {
        return Err(CoreError::invalid("nuvio fetch response too large"));
    }
    let status = response.status().as_u16();
    let mut stream = response.bytes_stream();
    let mut body = Vec::new();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|_| CoreError::unavailable("nuvio fetch body failed"))?;
        if chunk.len() > MAX_FETCH_BYTES.saturating_sub(body.len()) {
            return Err(CoreError::invalid("nuvio fetch response too large"));
        }
        body.extend_from_slice(&chunk);
    }
    let body =
        String::from_utf8(body).map_err(|_| CoreError::invalid("nuvio fetch body is not UTF-8"))?;
    Ok(FetchResponse { status, body })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_non_public_or_credentialled_urls() {
        for url in [
            "file:///etc/passwd",
            "http://example.com",
            "https://u:p@example.com",
            "https://127.0.0.1",
            "https://[::1]",
            "https://169.254.169.254",
            "https://100.64.0.1",
            "https://example.com:8443",
        ] {
            assert!(validate_url(url).is_err(), "accepted {url}");
        }
        assert!(validate_url("https://example.com/path").is_ok());
    }
}
