//! TVDB and IMDb → TMDB id resolution via the frozen MetadataProvider port.
//!
//! Each lookup is bounded by a timeout; a failure logs and returns `None` so
//! the search continues without the id (X3 fix).

use std::{sync::Arc, time::Duration};

use flasharr_core::{
    domain::media::{ExternalIds, MediaKind},
    ports::MetadataProvider,
};
use tracing::warn;

/// How long a single id lookup may take.
pub const ID_LOOKUP_TIMEOUT: Duration = Duration::from_secs(5);

/// Resolves any missing TMDB id from TVDB or IMDb ids using the first metadata
/// provider that answers.
///
/// Returns the enriched `ExternalIds`. Missing providers or timeouts return the
/// input unchanged.
pub async fn resolve_ids(
    ids: ExternalIds,
    kind: MediaKind,
    providers: &[Arc<dyn MetadataProvider>],
) -> ExternalIds {
    if ids.tmdb.is_some() || providers.is_empty() {
        return ids;
    }
    if ids.tvdb.is_none() && ids.imdb.is_none() {
        return ids;
    }

    for provider in providers {
        let result =
            tokio::time::timeout(ID_LOOKUP_TIMEOUT, provider.resolve_ids(kind, &ids)).await;
        match result {
            Ok(Ok(resolved)) => {
                if resolved.tmdb.is_some() {
                    return resolved;
                }
            }
            Ok(Err(err)) => {
                warn!(error = %err, "id resolution failed; continuing without tmdb_id");
            }
            Err(_elapsed) => {
                warn!("id resolution timed out after {:?}", ID_LOOKUP_TIMEOUT);
            }
        }
    }

    ids
}

/// Formats an IMDb id: adds `tt` prefix when it is missing.
pub fn normalize_imdb_id(raw: &str) -> String {
    let raw = raw.trim();
    if raw.starts_with("tt") {
        raw.to_owned()
    } else {
        format!("tt{raw}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use flasharr_core::domain::media::MediaKind;

    #[test]
    fn normalize_adds_tt_prefix_when_missing() {
        assert_eq!(normalize_imdb_id("1234567"), "tt1234567");
        assert_eq!(normalize_imdb_id("tt1234567"), "tt1234567");
        assert_eq!(normalize_imdb_id("  tt42  "), "tt42");
    }

    #[tokio::test]
    async fn no_providers_returns_input() {
        let ids = ExternalIds {
            tmdb: None,
            tvdb: Some(99),
            imdb: None,
        };
        let result = resolve_ids(ids.clone(), MediaKind::Series, &[]).await;
        assert_eq!(result, ids);
    }

    #[tokio::test]
    async fn tmdb_already_set_skips_resolution() {
        let ids = ExternalIds {
            tmdb: Some(10),
            tvdb: Some(99),
            imdb: None,
        };
        // No providers needed — the function returns early
        let result = resolve_ids(ids.clone(), MediaKind::Series, &[]).await;
        assert_eq!(result.tmdb, Some(10));
    }
}
