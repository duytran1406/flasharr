//! Wire DTOs for the S2S Get-Source & Materialize API (ADR-0021).

use flasharr_core::domain::{
    locator::StreamFormat,
    media::MediaKind,
    media_probe::MediaProbeReport,
    source_contract::{
        IpAffinity, LocalSubtitleRef, MaterializeRequest, MaterializedSource, SourceDescriptor,
        SourceLookupMode, SourceLookupQuery, SourceLookupResponse, SourceTier,
    },
};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Query parameters for `GET /api/sources/lookup`.
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct SourceLookupQueryDto {
    pub kind: String,
    pub tmdb_id: Option<u32>,
    pub imdb_id: Option<String>,
    pub tvdb_id: Option<u32>,
    pub title: Option<String>,
    pub year: Option<u16>,
    pub season: Option<u32>,
    pub episode: Option<u32>,
    pub mode: Option<String>,
}

impl SourceLookupQueryDto {
    /// Converts the wire query into a domain [`SourceLookupQuery`].
    pub fn into_domain(self) -> Result<SourceLookupQuery, String> {
        let kind = match self.kind.trim().to_ascii_lowercase().as_str() {
            "movie" => MediaKind::Movie,
            "series" | "tv" | "show" => MediaKind::Series,
            other => {
                return Err(format!(
                    "Unsupported media kind '{other}'. Use 'movie' or 'series'."
                ))
            }
        };
        let mode = match self
            .mode
            .as_deref()
            .map(str::trim)
            .map(str::to_ascii_lowercase)
            .as_deref()
        {
            None | Some("") | Some("fast") => SourceLookupMode::Fast,
            Some("full") => SourceLookupMode::Full,
            Some(other) => {
                return Err(format!(
                    "Unsupported lookup mode '{other}'. Use 'fast' or 'full'."
                ))
            }
        };
        Ok(SourceLookupQuery {
            kind,
            tmdb_id: self.tmdb_id,
            imdb_id: self.imdb_id,
            tvdb_id: self.tvdb_id,
            title: self.title,
            year: self.year,
            season: self.season,
            episode: self.episode,
            mode,
        })
    }
}

/// Sidecar subtitle metadata attached to a local source descriptor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct LocalSubtitleRefDto {
    pub language: String,
    pub format: String,
    pub path: String,
    pub forced: bool,
    pub hearing_impaired: bool,
}

impl From<LocalSubtitleRef> for LocalSubtitleRefDto {
    fn from(s: LocalSubtitleRef) -> Self {
        Self {
            language: s.language,
            format: s.format,
            path: s.path,
            forced: s.forced,
            hearing_impaired: s.hearing_impaired,
        }
    }
}

/// Ranked source descriptor returned by `GET /api/sources/lookup`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SourceDescriptorDto {
    pub id: String,
    pub tier: &'static str,
    pub provider: String,
    pub title: String,
    pub file_name: Option<String>,
    #[ts(type = "number | null")]
    pub size_bytes: Option<u64>,
    pub resolution: Option<String>,
    pub codec: Option<String>,
    pub hdr: Option<String>,
    pub audio_languages: Vec<String>,
    pub is_hls: bool,
    pub is_dash: bool,
    pub ip_affinity: &'static str,
    pub ip_bound: bool,
    pub local_path: Option<String>,
    #[ts(type = "Record<string, unknown> | null")]
    pub media_probe: Option<MediaProbeReport>,
    pub subtitles: Vec<LocalSubtitleRefDto>,
    pub materialize_id: Option<String>,
    pub score: i32,
}

impl From<SourceDescriptor> for SourceDescriptorDto {
    fn from(d: SourceDescriptor) -> Self {
        Self {
            id: d.id,
            tier: tier_str(d.tier),
            provider: d.provider,
            title: d.title,
            file_name: d.file_name,
            size_bytes: d.size_bytes,
            resolution: d.resolution,
            codec: d.codec,
            hdr: d.hdr,
            audio_languages: d.audio_languages,
            is_hls: d.is_hls,
            is_dash: d.is_dash,
            ip_affinity: affinity_str(d.ip_affinity),
            ip_bound: d.ip_bound,
            local_path: d.local_path,
            media_probe: d.media_probe,
            subtitles: d.subtitles.into_iter().map(Into::into).collect(),
            materialize_id: d.materialize_id,
            score: d.score,
        }
    }
}

/// Response payload of `GET /api/sources/lookup`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SourceLookupResponseDto {
    pub cache_hit: bool,
    pub mode: &'static str,
    pub sources: Vec<SourceDescriptorDto>,
    pub warnings: Vec<String>,
}

impl From<SourceLookupResponse> for SourceLookupResponseDto {
    fn from(r: SourceLookupResponse) -> Self {
        let mode = match r.mode {
            SourceLookupMode::Fast => "fast",
            SourceLookupMode::Full => "full",
        };
        Self {
            cache_hit: r.cache_hit,
            mode,
            sources: r.sources.into_iter().map(Into::into).collect(),
            warnings: r.warnings,
        }
    }
}

/// Request body of `POST /api/sources/materialize`.
#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct MaterializeRequestDto {
    pub materialize_id: Option<String>,
    pub refresh_handle: Option<String>,
    pub egress_proxy_url: Option<String>,
}

impl From<MaterializeRequestDto> for MaterializeRequest {
    fn from(r: MaterializeRequestDto) -> Self {
        Self {
            materialize_id: r.materialize_id,
            refresh_handle: r.refresh_handle,
            egress_proxy_url: r.egress_proxy_url,
        }
    }
}

/// Upstream HTTP header entry returned on authenticated S2S materialize calls.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct StreamHeaderDto {
    pub name: String,
    pub value: String,
}

/// Response body of `POST /api/sources/materialize`.
///
/// Returned strictly over authenticated S2S calls; never log this payload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct MaterializedSourceDto {
    pub url: String,
    pub format: &'static str,
    pub is_hls: bool,
    pub is_dash: bool,
    pub required_headers: Vec<StreamHeaderDto>,
    #[ts(type = "number | null")]
    pub expires_at_unix: Option<u64>,
    pub ip_bound: bool,
    pub egress_tag: String,
    pub refresh_handle: String,
}

impl From<MaterializedSource> for MaterializedSourceDto {
    fn from(m: MaterializedSource) -> Self {
        Self {
            url: m.url.expose().to_owned(),
            format: format_str(m.format),
            is_hls: m.is_hls,
            is_dash: m.is_dash,
            required_headers: m
                .required_headers
                .into_iter()
                .map(|h| StreamHeaderDto {
                    name: h.name,
                    value: h.value,
                })
                .collect(),
            expires_at_unix: m.expires_at_unix,
            ip_bound: m.ip_bound,
            egress_tag: m.egress_tag,
            refresh_handle: m.refresh_handle,
        }
    }
}

fn tier_str(t: SourceTier) -> &'static str {
    match t {
        SourceTier::Local => "local",
        SourceTier::DebridCached => "debrid_cached",
        SourceTier::HttpStream => "http_stream",
        SourceTier::HostedFile => "hosted_file",
    }
}

fn affinity_str(a: IpAffinity) -> &'static str {
    match a {
        IpAffinity::None => "none",
        IpAffinity::SameEgress => "same_egress",
        IpAffinity::CallerPreferred => "caller_preferred",
    }
}

fn format_str(f: StreamFormat) -> &'static str {
    match f {
        StreamFormat::Hls => "hls",
        StreamFormat::Dash => "dash",
        StreamFormat::Mp4 => "mp4",
        StreamFormat::Mkv => "mkv",
        StreamFormat::Unknown => "unknown",
    }
}
