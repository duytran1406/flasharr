//! Stremio add-ons as a search source (`specs/stremio.md`).
//!
//! A user installs add-ons by URL; each configured instance is one add-on.
//! For a movie, an episode or a whole season with a known id, Flasharr asks
//! every add-on for its streams and keeps only those that carry a BitTorrent
//! info hash, as torrent search results. Stremio is a discovery source only;
//! a grabbed result is downloaded through the torrent path.
//!
//! | File | Holds |
//! |---|---|
//! | `descriptor.rs` | the `stremio` plugin and its factory |
//! | `source.rs` | `SearchSource` for one add-on |
//! | `client.rs` | HTTPS client with address guard, redirect and size limits |
//! | `manifest.rs` | install URL normalisation, manifest parsing |
//! | `streams.rs` | stream parsing and hint sanitising |
//! | `season.rs` | season search waves |
//! | `episode.rs` | season/episode tags in file names |
//! | `coverage.rs` | episode coverage from stream candidates |
//! | `settings.rs` | the plugin's settings and the per-add-on limiter |

use std::time::Instant;

use flasharr_core::domain::CoreError;

pub mod client;
pub mod coverage;
pub mod descriptor;
pub mod episode;
pub mod library;
pub mod manifest;
pub mod season;
pub mod settings;
pub mod source;
pub mod streams;

pub use descriptor::{descriptor, descriptor_with_library, StremioFactory};
pub use settings::{
    AddonLimiter, StremioSettings, INSTALL_URL_SECRET, MAX_ADDONS, PLUGIN, PRIORITY_SETTING,
};

/// Normalizes `install_url` (`https://` or `stremio://`), fetches & validates its
/// live Stremio manifest through the SSRF-checked [`client::StremioClient`], and
/// returns sanitized [`StremioSettings`] plus round-trip latency in milliseconds.
pub async fn fetch_and_inspect_manifest(
    install_url: &str,
) -> Result<(StremioSettings, u64), CoreError> {
    let url = manifest::parse_install_url(install_url)?;
    let client = client::StremioClient::new()?;
    let started = Instant::now();
    let fetched = client.manifest(&url).await?;
    let latency_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    manifest::validate_manifest(&fetched)?;
    Ok((
        StremioSettings::from_manifest_and_url(&fetched, &url),
        latency_ms,
    ))
}

/// Test-only manifest inspection supporting `http://127.0.0.1:<port>/...` loopback
/// fake add-on servers via [`client::StremioClient::for_test`].
#[doc(hidden)]
pub async fn inspect_loopback_manifest_for_test(
    install_url: &str,
    client: &client::StremioClient,
) -> Result<(StremioSettings, u64), CoreError> {
    let trimmed = install_url.trim();
    let normalized = if trimmed
        .to_ascii_lowercase()
        .starts_with("http://127.0.0.1:")
    {
        let mut parsed =
            reqwest::Url::parse(trimmed).map_err(|_| CoreError::invalid("Invalid install URL."))?;
        let path = parsed.path().trim_end_matches('/');
        let base = path.strip_suffix("/manifest.json").unwrap_or(path);
        parsed.set_path(&format!("{base}/manifest.json"));
        parsed.set_fragment(None);
        parsed
    } else {
        manifest::parse_install_url(trimmed)?
    };
    let started = Instant::now();
    let fetched = client.manifest(&normalized).await?;
    let latency_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    manifest::validate_manifest(&fetched)?;
    Ok((
        StremioSettings::from_manifest_and_url(&fetched, &normalized),
        latency_ms,
    ))
}
