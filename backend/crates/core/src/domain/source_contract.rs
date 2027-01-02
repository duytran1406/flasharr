//! Pure domain contract for the S2S Get-Source & Materialize API (ADR-0021).
//!
//! Flasharr resolves, ranks, and materializes media sources for a downstream
//! Media Server / Player without proxying media bytes or storing watch-state.

use serde::{Deserialize, Serialize};

use super::{
    locator::{SensitiveUrl, StreamFormat, StreamHeader},
    media::MediaKind,
    media_probe::MediaProbeReport,
};

/// Search latency budget selector for `GET /api/sources/lookup`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceLookupMode {
    /// Interactive playback lookup with soft-grace early return (separate from ADR-0014).
    #[default]
    Fast,
    /// Thorough lookup waiting longer for slower sources and cache checks.
    Full,
}

/// Canonical source priority tier returned by `lookup`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceTier {
    /// Verified file already stored in Flasharr's local media library.
    Local = 0,
    /// Instant-cached torrent/file on a configured Debrid service (e.g. TorBox).
    DebridCached = 1,
    /// Direct HTTP/HLS/DASH streaming source (e.g. external Stremio addon).
    HttpStream = 2,
    /// Direct hosted file link requiring resolver materialization.
    HostedFile = 3,
}

/// Hint telling the downstream Media Server how egress IP affects playback.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IpAffinity {
    /// Local filesystem; IP affinity does not apply.
    #[default]
    None,
    /// Caller/Media Server should share the same egress IP as Flasharr (Debrid / IP-bound CDN).
    SameEgress,
    /// Caller may resolve directly from its own IP if preferred (open/unauthenticated stream).
    CallerPreferred,
}

/// Input query for `SourceLookupService::lookup`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceLookupQuery {
    pub kind: MediaKind,
    #[serde(default)]
    pub tmdb_id: Option<u32>,
    #[serde(default)]
    pub imdb_id: Option<String>,
    #[serde(default)]
    pub tvdb_id: Option<u32>,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub year: Option<u16>,
    #[serde(default)]
    pub season: Option<u32>,
    #[serde(default)]
    pub episode: Option<u32>,
    #[serde(default)]
    pub mode: SourceLookupMode,
}

impl SourceLookupQuery {
    /// Canonical cache and request-coalescing key for this lookup.
    pub fn cache_key(&self) -> String {
        let mode = match self.mode {
            SourceLookupMode::Fast => "fast",
            SourceLookupMode::Full => "full",
        };
        let kind = match self.kind {
            MediaKind::Movie => "movie",
            MediaKind::Series => "series",
        };
        let id_part = if let Some(tmdb) = self.tmdb_id.filter(|v| *v > 0) {
            format!("tmdb:{tmdb}")
        } else if let Some(imdb) = self
            .imdb_id
            .as_deref()
            .map(str::trim)
            .filter(|v| !v.is_empty())
        {
            format!("imdb:{}", imdb.to_ascii_lowercase())
        } else if let Some(tvdb) = self.tvdb_id.filter(|v| *v > 0) {
            format!("tvdb:{tvdb}")
        } else {
            let norm = self
                .title
                .as_deref()
                .unwrap_or("")
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .to_ascii_lowercase();
            format!("title:{norm}:{}", self.year.unwrap_or(0))
        };
        format!(
            "{kind}:{id_part}:s{}:e{}:{mode}",
            self.season.unwrap_or(0),
            self.episode.unwrap_or(0)
        )
    }
}

/// Sidecar subtitle file available alongside a local library video.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalSubtitleRef {
    pub language: String,
    pub format: String,
    pub path: String,
    #[serde(default)]
    pub forced: bool,
    #[serde(default)]
    pub hearing_impaired: bool,
}

/// Ranked source descriptor returned by `GET /api/sources/lookup`.
///
/// Remote URLs and credentials are intentionally withheld; callers pass
/// `materialize_id` to `POST /api/sources/materialize` when playback starts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceDescriptor {
    pub id: String,
    pub tier: SourceTier,
    pub provider: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size_bytes: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resolution: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub codec: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hdr: Option<String>,
    #[serde(default)]
    pub audio_languages: Vec<String>,
    #[serde(default)]
    pub is_hls: bool,
    #[serde(default)]
    pub is_dash: bool,
    #[serde(default)]
    pub ip_affinity: IpAffinity,
    #[serde(default)]
    pub ip_bound: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub local_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub media_probe: Option<MediaProbeReport>,
    #[serde(default)]
    pub subtitles: Vec<LocalSubtitleRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub materialize_id: Option<String>,
    pub score: i32,
}

/// Response payload of `GET /api/sources/lookup`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceLookupResponse {
    pub cache_hit: bool,
    pub mode: SourceLookupMode,
    pub sources: Vec<SourceDescriptor>,
    #[serde(default)]
    pub warnings: Vec<String>,
}

/// Request payload of `POST /api/sources/materialize`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct MaterializeRequest {
    #[serde(default)]
    pub materialize_id: Option<String>,
    #[serde(default)]
    pub refresh_handle: Option<String>,
    /// Reserved for multi-node deployments where the Media Server uses a different WAN IP.
    #[serde(default)]
    pub egress_proxy_url: Option<String>,
}

/// Fresh playback URL and metadata returned by `POST /api/sources/materialize`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MaterializedSource {
    pub url: SensitiveUrl,
    pub format: StreamFormat,
    #[serde(default)]
    pub is_hls: bool,
    #[serde(default)]
    pub is_dash: bool,
    #[serde(default)]
    pub required_headers: Vec<StreamHeader>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires_at_unix: Option<u64>,
    #[serde(default)]
    pub ip_bound: bool,
    pub egress_tag: String,
    pub refresh_handle: String,
}
