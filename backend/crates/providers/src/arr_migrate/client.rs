//! One-shot HTTP migration exporter for external Radarr (v3/v5) and Sonarr
//! (v3/v4) instances, routed exclusively through
//! [`crate::common::net_guard::fetch_checked`].

use std::{collections::HashMap, time::Duration};

use flasharr_core::{domain::CoreError, ports::Secret};
use futures_util::stream::{self, StreamExt};
use reqwest::Url;
use serde::de::DeserializeOwned;

use super::models::{
    ArrMigrationPreview, ArrMigrationSnapshot, ArrSourceKind, LookupContext, MigratedMovie,
    MigratedQualityProfile, MigratedRootFolder, MigratedSeries, MigratedSystemInfo, MigratedTag,
    WireEpisode, WireMediaFile, WireMovie, WireQualityProfile, WireRootFolder, WireSeries,
    WireSystemStatus, WireTag,
};
use crate::common::net_guard::{fetch_checked, FetchPolicy};

/// Upper bound on a single `/api/v3/*` JSON payload (64 MiB covers thousands of
/// movies or series while bounding memory).
pub const MAX_SNAPSHOT_RESPONSE_BYTES: u64 = 64 * 1024 * 1024;

/// Maximum concurrent per-series episode + episodefile pairs during a Sonarr
/// snapshot export.
const SERIES_FETCH_CONCURRENCY: usize = 4;

/// Default retry delay when the remote instance answers HTTP 429.
const RATE_LIMIT_BACKOFF: Duration = Duration::from_secs(30);

/// JSON content types accepted from Sonarr/Radarr `/api/v3/` endpoints.
const ACCEPTED_CONTENT_TYPES: &[&str] =
    &["application/json", "application/problem+json", "text/json"];

/// One-shot client that previews and exports an external Radarr or Sonarr v3+
/// library over `/api/v3/*`.
#[derive(Debug, Clone)]
pub struct ArrMigrationClient {
    kind: ArrSourceKind,
    base: Url,
    api_key: Secret,
    allow_private_lan: bool,
}

impl ArrMigrationClient {
    /// Validates `base_url` and constructs a one-shot migration client.
    ///
    /// By default `allow_private_lan` is `true` so homelab LAN / Docker /
    /// loopback admin URLs pass [`fetch_checked`] pinned to the configured
    /// origin while still blocking cross-origin redirects and credential leaks.
    /// Call [`Self::with_private_lan`] with `false` to enforce public-IP-only
    /// resolution.
    pub fn new(kind: ArrSourceKind, base_url: &str, api_key: Secret) -> Result<Self, CoreError> {
        let base = normalize_base_url(kind, base_url)?;
        if api_key.expose().chars().any(char::is_control) {
            return Err(CoreError::invalid(format!(
                "{}: API key contains invalid control characters",
                kind.display_name()
            )));
        }
        Ok(Self {
            kind,
            base,
            api_key,
            allow_private_lan: true,
        })
    }

    /// Controls whether the configured origin may resolve to private/LAN or
    /// loopback addresses when fetched through [`fetch_checked`].
    pub fn with_private_lan(mut self, allow_private_lan: bool) -> Self {
        self.allow_private_lan = allow_private_lan;
        self
    }

    /// Whether this client targets Radarr or Sonarr.
    pub fn kind(&self) -> ArrSourceKind {
        self.kind
    }

    /// Normalized base URL (always trailing-slash terminated).
    pub fn base_url(&self) -> &Url {
        &self.base
    }

    /// Whether private-LAN resolution is permitted for the configured origin.
    pub fn allows_private_lan(&self) -> bool {
        self.allow_private_lan
    }

    /// Validates `/api/v3/system/status` and gathers dry-run counts of root
    /// folders, quality profiles, tags, titles, monitored items, and existing
    /// on-disk files.
    pub async fn preview(&self) -> Result<ArrMigrationPreview, CoreError> {
        let system = self.fetch_system_status().await?;
        let (roots, profiles, tags) = tokio::try_join!(
            self.fetch_root_folders(),
            self.fetch_quality_profiles(),
            self.fetch_tags(),
        )?;
        let root_folders: Vec<String> = roots.into_iter().map(|r| r.path).collect();
        let counts = match self.kind {
            ArrSourceKind::Radarr => self.preview_radarr_counts().await?,
            ArrSourceKind::Sonarr => self.preview_sonarr_counts().await?,
        };
        Ok(ArrMigrationPreview {
            source_kind: self.kind,
            system,
            root_folder_count: root_folders.len(),
            root_folders,
            quality_profile_count: profiles.len(),
            tag_count: tags.len(),
            movie_count: counts.movie_count,
            series_count: counts.series_count,
            episode_count: counts.episode_count,
            monitored_count: counts.monitored_count,
            existing_file_count: counts.existing_file_count,
            total_size_bytes: counts.total_size_bytes,
        })
    }

    /// Exports a full library snapshot, applying optional `(from_prefix,
    /// to_prefix)` container path mappings across root folders, title folders,
    /// and media file paths.
    pub async fn export_snapshot(
        &self,
        path_mappings: &[(String, String)],
    ) -> Result<ArrMigrationSnapshot, CoreError> {
        let system = self.fetch_system_status().await?;
        let (wire_roots, wire_profiles, wire_tags) = tokio::try_join!(
            self.fetch_root_folders(),
            self.fetch_quality_profiles(),
            self.fetch_tags(),
        )?;
        let normalized_mappings = sanitize_mappings(path_mappings);
        let root_folders: Vec<MigratedRootFolder> = wire_roots
            .into_iter()
            .map(|r| r.into_migrated(&normalized_mappings))
            .collect();
        let quality_profiles: Vec<MigratedQualityProfile> = wire_profiles
            .into_iter()
            .map(WireQualityProfile::into_migrated)
            .collect();
        let tags: Vec<MigratedTag> = wire_tags.into_iter().map(WireTag::into_migrated).collect();
        let profile_names: HashMap<i64, String> = quality_profiles
            .iter()
            .map(|p| (p.id, p.name.clone()))
            .collect();
        let tag_names: HashMap<i64, String> =
            tags.iter().map(|t| (t.id, t.label.clone())).collect();
        let ctx = LookupContext {
            root_folders: &root_folders,
            profile_names: &profile_names,
            tag_names: &tag_names,
            path_mappings: &normalized_mappings,
        };
        let (movies, series) = match self.kind {
            ArrSourceKind::Radarr => (self.export_radarr_movies(&ctx).await?, Vec::new()),
            ArrSourceKind::Sonarr => (Vec::new(), self.export_sonarr_series(&ctx).await?),
        };
        Ok(ArrMigrationSnapshot {
            source_kind: self.kind,
            system,
            path_mappings: normalized_mappings,
            root_folders,
            quality_profiles,
            tags,
            movies,
            series,
        })
    }

    async fn preview_radarr_counts(&self) -> Result<PreviewCounts, CoreError> {
        let movies = self.fetch_movies().await?;
        let movie_count = movies.len();
        let monitored_count = movies.iter().filter(|m| m.monitored).count();
        let existing_file_count = movies.iter().filter(|m| m.has_existing_file()).count();
        let total_size_bytes = movies.iter().map(WireMovie::disk_bytes).sum();
        Ok(PreviewCounts {
            movie_count,
            series_count: 0,
            episode_count: 0,
            monitored_count,
            existing_file_count,
            total_size_bytes,
        })
    }

    async fn preview_sonarr_counts(&self) -> Result<PreviewCounts, CoreError> {
        let series_list = self.fetch_series().await?;
        let series_count = series_list.len();
        let monitored_count = series_list.iter().filter(|s| s.monitored).count();
        let mut episode_count: usize = 0;
        let mut existing_file_count: usize = 0;
        let mut total_size_bytes: u64 = 0;
        for series in &series_list {
            if let Some(stats) = &series.statistics {
                let eps = if stats.total_episode_count > 0 {
                    stats.total_episode_count as usize
                } else {
                    stats.episode_count as usize
                };
                episode_count = episode_count.saturating_add(eps);
                existing_file_count =
                    existing_file_count.saturating_add(stats.episode_file_count as usize);
                let disk = stats
                    .size_on_disk
                    .and_then(|v| u64::try_from(v).ok())
                    .unwrap_or(0);
                total_size_bytes = total_size_bytes.saturating_add(disk);
            } else {
                let episodes = self.fetch_series_episodes(series.id).await?;
                episode_count = episode_count.saturating_add(episodes.len());
                let with_files = episodes
                    .iter()
                    .filter(|e| e.has_file || e.episode_file_id.unwrap_or(0) > 0)
                    .count();
                existing_file_count = existing_file_count.saturating_add(with_files);
            }
        }
        Ok(PreviewCounts {
            movie_count: 0,
            series_count,
            episode_count,
            monitored_count,
            existing_file_count,
            total_size_bytes,
        })
    }

    async fn export_radarr_movies(
        &self,
        ctx: &LookupContext<'_>,
    ) -> Result<Vec<MigratedMovie>, CoreError> {
        let wire_movies = self.fetch_movies().await?;
        Ok(wire_movies
            .into_iter()
            .map(|m| m.into_migrated(ctx))
            .collect())
    }

    async fn export_sonarr_series(
        &self,
        ctx: &LookupContext<'_>,
    ) -> Result<Vec<MigratedSeries>, CoreError> {
        let wire_series = self.fetch_series().await?;
        let mut stream = stream::iter(wire_series)
            .map(|series| async move {
                let (episodes, files) = tokio::try_join!(
                    self.fetch_series_episodes(series.id),
                    self.fetch_series_episode_files(series.id),
                )?;
                Ok::<_, CoreError>((series, episodes, files))
            })
            .buffered(SERIES_FETCH_CONCURRENCY);
        let mut out = Vec::new();
        while let Some(item) = stream.next().await {
            let (series, episodes, files) = item?;
            out.push(series.into_migrated(episodes, files, ctx));
        }
        Ok(out)
    }

    async fn fetch_system_status(&self) -> Result<MigratedSystemInfo, CoreError> {
        let wire: WireSystemStatus = self
            .get_json("api/v3/system/status", &[], "system status")
            .await?;
        let info = wire.into_migrated();
        if info.version.is_empty() {
            return Err(CoreError::unavailable(format!(
                "{}: /api/v3/system/status did not report a version",
                self.kind.display_name()
            )));
        }
        validate_app_kind(self.kind, &info)?;
        Ok(info)
    }

    async fn fetch_root_folders(&self) -> Result<Vec<WireRootFolder>, CoreError> {
        self.get_json("api/v3/rootfolder", &[], "root folders")
            .await
    }

    async fn fetch_quality_profiles(&self) -> Result<Vec<WireQualityProfile>, CoreError> {
        self.get_json("api/v3/qualityprofile", &[], "quality profiles")
            .await
    }

    async fn fetch_tags(&self) -> Result<Vec<WireTag>, CoreError> {
        self.get_json("api/v3/tag", &[], "tags").await
    }

    async fn fetch_movies(&self) -> Result<Vec<WireMovie>, CoreError> {
        self.get_json("api/v3/movie", &[], "movies").await
    }

    async fn fetch_series(&self) -> Result<Vec<WireSeries>, CoreError> {
        self.get_json("api/v3/series", &[], "series").await
    }

    async fn fetch_series_episodes(&self, series_id: i64) -> Result<Vec<WireEpisode>, CoreError> {
        let id_str = series_id.to_string();
        self.get_json("api/v3/episode", &[("seriesId", &id_str)], "episodes")
            .await
    }

    async fn fetch_series_episode_files(
        &self,
        series_id: i64,
    ) -> Result<Vec<WireMediaFile>, CoreError> {
        let id_str = series_id.to_string();
        self.get_json(
            "api/v3/episodefile",
            &[("seriesId", &id_str)],
            "episode files",
        )
        .await
    }

    async fn get_json<T: DeserializeOwned>(
        &self,
        relative_path: &str,
        query: &[(&str, &str)],
        what: &str,
    ) -> Result<T, CoreError> {
        let url = self.endpoint_url(relative_path, query)?;
        let policy = FetchPolicy {
            allow_private_origin: if self.allow_private_lan {
                Some(&self.base)
            } else {
                None
            },
            allow_cross_origin: false,
            api_key: Some(self.api_key.expose()),
            max_bytes: MAX_SNAPSHOT_RESPONSE_BYTES,
            content_types: ACCEPTED_CONTENT_TYPES,
        };
        let fetched = fetch_checked(url.as_str(), &policy)
            .await
            .map_err(|err| map_fetch_error(self.kind, what, err))?;
        serde_json::from_slice(&fetched.bytes).map_err(|_| {
            CoreError::unavailable(format!(
                "{}: unexpected JSON payload for {what}",
                self.kind.display_name()
            ))
        })
    }

    fn endpoint_url(&self, relative_path: &str, query: &[(&str, &str)]) -> Result<Url, CoreError> {
        let mut url = self.base.join(relative_path).map_err(|_| {
            CoreError::invalid(format!(
                "{}: invalid API endpoint path",
                self.kind.display_name()
            ))
        })?;
        if !query.is_empty() {
            let mut pairs = url.query_pairs_mut();
            for (key, value) in query {
                pairs.append_pair(key, value);
            }
        }
        Ok(url)
    }
}

struct PreviewCounts {
    movie_count: usize,
    series_count: usize,
    episode_count: usize,
    monitored_count: usize,
    existing_file_count: usize,
    total_size_bytes: u64,
}

fn normalize_base_url(kind: ArrSourceKind, raw: &str) -> Result<Url, CoreError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(CoreError::invalid(format!(
            "{}: base URL must not be empty",
            kind.display_name()
        )));
    }
    let mut url = Url::parse(trimmed).map_err(|_| {
        CoreError::invalid(format!(
            "{}: base URL is not a valid URL",
            kind.display_name()
        ))
    })?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err(CoreError::invalid(format!(
            "{}: base URL scheme must be http or https",
            kind.display_name()
        )));
    }
    if url.host_str().is_none_or(str::is_empty) {
        return Err(CoreError::invalid(format!(
            "{}: base URL is missing a host",
            kind.display_name()
        )));
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err(CoreError::invalid(format!(
            "{}: base URL must not embed credentials",
            kind.display_name()
        )));
    }
    if url.query().is_some() || url.fragment().is_some() {
        return Err(CoreError::invalid(format!(
            "{}: base URL must not include a query string or fragment",
            kind.display_name()
        )));
    }
    if !url.path().ends_with('/') {
        let normalized_path = format!("{}/", url.path().trim_end_matches('/'));
        url.set_path(&normalized_path);
    }
    Ok(url)
}

fn validate_app_kind(
    expected: ArrSourceKind,
    system: &MigratedSystemInfo,
) -> Result<(), CoreError> {
    let Some(reported) = system.app_name.as_deref() else {
        return Ok(());
    };
    let mismatch = match expected {
        ArrSourceKind::Radarr => reported.eq_ignore_ascii_case("sonarr"),
        ArrSourceKind::Sonarr => reported.eq_ignore_ascii_case("radarr"),
    };
    if mismatch {
        return Err(CoreError::invalid(format!(
            "{}: remote instance reported appName '{reported}'",
            expected.display_name()
        )));
    }
    Ok(())
}

fn sanitize_mappings(mappings: &[(String, String)]) -> Vec<(String, String)> {
    mappings
        .iter()
        .filter_map(|(from, to)| {
            let f = from.trim();
            let t = to.trim();
            if f.is_empty() || t.is_empty() {
                None
            } else {
                Some((f.to_owned(), t.to_owned()))
            }
        })
        .collect()
}

fn map_fetch_error(kind: ArrSourceKind, what: &str, err: CoreError) -> CoreError {
    let app = kind.display_name();
    if let Some(code) = err
        .message()
        .strip_prefix("the fetch answered HTTP ")
        .and_then(|raw| raw.trim().parse::<u16>().ok())
    {
        return match code {
            401 | 403 => CoreError::auth(format!("{app}: API key rejected (HTTP {code})")),
            404 => CoreError::not_found(format!("{app}: {what} endpoint not found (HTTP 404)")),
            429 => CoreError::rate_limited(
                RATE_LIMIT_BACKOFF,
                format!("{app}: rate limited while reading {what} (HTTP 429)"),
            ),
            500..=599 => CoreError::transient(format!(
                "{app}: server error while reading {what} (HTTP {code})"
            )),
            _ => CoreError::unavailable(format!(
                "{app}: unexpected HTTP {code} while reading {what}"
            )),
        };
    }
    CoreError::new(
        err.class().clone(),
        format!("{app}: {} ({what})", err.message()),
    )
}
