//! TMDB image proxy source (task M7-1).
//!
//! Fetches one poster or backdrop through `image.tmdb.org`, with the same client
//! rules as every provider ([`build_client`]), and an allowlist of the sizes the
//! frontend may ask for. The route in `flasharr-server` keeps the HTTP shape; the
//! network call lives here because `reqwest` belongs to this crate.

use std::{sync::OnceLock, time::Duration};

use flasharr_core::domain::CoreError;
use reqwest::{Client, StatusCode};

use crate::common::http::{build_client, HttpProfile, RedirectRule};

/// Sizes the frontend may request. Anything else is refused.
pub const ALLOWED_SIZES: &[&str] = &["w92", "w154", "w185", "w342", "w500", "w780", "original"];

/// TMDB image host root.
pub const IMAGE_BASE: &str = "https://image.tmdb.org/t/p";

/// One fetched image.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImageBytes {
    pub content_type: String,
    pub bytes: Vec<u8>,
}

/// The shared client, built once.
fn client() -> Result<&'static Client, CoreError> {
    static CLIENT: OnceLock<Client> = OnceLock::new();
    if let Some(client) = CLIENT.get() {
        return Ok(client);
    }
    let profile = HttpProfile {
        name: "tmdb-images",
        timeout: Duration::from_secs(15),
        connect_timeout: Duration::from_secs(10),
        user_agent: "flasharr",
        redirects: RedirectRule::SameOriginOnly,
    };
    let built = build_client(&profile)?;
    Ok(CLIENT.get_or_init(|| built))
}

/// True when `size` is one the proxy serves.
pub fn size_allowed(size: &str) -> bool {
    ALLOWED_SIZES.contains(&size)
}

/// The path is a plain relative image key: no traversal, no absolute path.
pub fn path_allowed(path: &str) -> bool {
    !path.is_empty()
        && !path.starts_with('/')
        && !path.contains("..")
        && !path.contains('\\')
        && path
            .split('/')
            .all(|segment| !segment.is_empty() && segment != ".")
}

/// Fetches `size/path` from `image.tmdb.org`.
pub async fn fetch(size: &str, path: &str) -> Result<ImageBytes, CoreError> {
    if !size_allowed(size) {
        return Err(CoreError::invalid(format!(
            "Image size \"{size}\" is not allowed."
        )));
    }
    if !path_allowed(path) {
        return Err(CoreError::invalid("The image path is not allowed."));
    }
    let response = client()?
        .get(format!("{IMAGE_BASE}/{size}/{path}"))
        .send()
        .await
        .map_err(|error| CoreError::transient(format!("TMDB images: {error}")))?;
    if response.status() == StatusCode::NOT_FOUND {
        return Err(CoreError::not_found("TMDB has no such image."));
    }
    if !response.status().is_success() {
        return Err(CoreError::unavailable(format!(
            "TMDB images answered {}",
            response.status()
        )));
    }
    let content_type = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("image/jpeg")
        .to_owned();
    let bytes = response
        .bytes()
        .await
        .map_err(|error| CoreError::transient(format!("TMDB images: {error}")))?
        .to_vec();
    Ok(ImageBytes {
        content_type,
        bytes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_allowlist_is_exact() {
        for size in ["w92", "w154", "w185", "w342", "w500", "w780", "original"] {
            assert!(size_allowed(size), "{size}");
        }
        for bad in ["w45", "original2", "", "w1000", "../w92"] {
            assert!(!size_allowed(bad), "{bad}");
        }
    }

    #[test]
    fn traversal_and_absolute_paths_are_refused() {
        assert!(path_allowed("abc123.jpg"));
        assert!(path_allowed("sub/abc123.jpg"));
        for bad in ["/etc/passwd", "../x.jpg", "a/../../b", "a\\\\b", "", "a//b"] {
            assert!(!path_allowed(bad), "{bad:?}");
        }
    }
}
