//! Wire types of the Embedded Bazarr-lite subtitles API (`KR4.2`, `KR4.3`, `adr/0020`).
//!
//! Every request and response struct derives [`ts_rs::TS`] with `#[ts(export)]`
//! so `scripts/generate-api-types.sh` exports TypeScript bindings into
//! `frontend/src/lib/api/generated/`.

use flasharr_core::{
    app::subtitles::{ScoredSubtitleCandidate, SubtitleSatisfied, SubtitleScoreBreakdown},
    domain::media_probe::{
        AudioTrackInfo, ContainerFormat, MediaProbeReport, SubtitleTrackInfo, VideoTrackInfo,
    },
    ports::subtitles::{normalize_subtitle_lang, CatalogSubtitleRecord, SubtitleLang},
};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

fn default_subtitle_languages() -> Vec<String> {
    SubtitleLang::default_codes()
}

/// Detected media container format from pure-Rust `media_probe`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ContainerFormatDto {
    Matroska,
    #[serde(rename = "webm")]
    WebM,
    Mp4,
    MpegTs,
    Avi,
    #[default]
    Unknown,
}

impl From<ContainerFormat> for ContainerFormatDto {
    fn from(format: ContainerFormat) -> Self {
        match format {
            ContainerFormat::Matroska => Self::Matroska,
            ContainerFormat::WebM => Self::WebM,
            ContainerFormat::Mp4 => Self::Mp4,
            ContainerFormat::MpegTs => Self::MpegTs,
            ContainerFormat::Avi => Self::Avi,
            ContainerFormat::Unknown => Self::Unknown,
        }
    }
}

/// Probed video stream metadata from container headers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct VideoTrackDto {
    pub codec: String,
    pub width: u32,
    pub height: u32,
    pub hdr_hint: Option<String>,
}

impl From<VideoTrackInfo> for VideoTrackDto {
    fn from(track: VideoTrackInfo) -> Self {
        Self {
            codec: track.codec,
            width: track.width,
            height: track.height,
            hdr_hint: track.hdr_hint,
        }
    }
}

/// Probed audio stream metadata from container headers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct AudioTrackDto {
    pub codec: String,
    pub channels: Option<u32>,
    pub language: Option<String>,
    pub title: Option<String>,
}

impl From<AudioTrackInfo> for AudioTrackDto {
    fn from(track: AudioTrackInfo) -> Self {
        Self {
            codec: track.codec,
            channels: track.channels,
            language: track.language,
            title: track.title,
        }
    }
}

/// Probed embedded subtitle stream metadata from container headers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SubtitleTrackDto {
    pub codec: String,
    pub language: Option<String>,
    pub title: Option<String>,
    pub forced: bool,
    pub hearing_impaired: bool,
}

impl From<SubtitleTrackInfo> for SubtitleTrackDto {
    fn from(track: SubtitleTrackInfo) -> Self {
        Self {
            codec: track.codec,
            language: track.language,
            title: track.title,
            forced: track.forced,
            hearing_impaired: track.hearing_impaired,
        }
    }
}

/// Parsed `MediaProbeReport` (`library_files.probed_json`) showing embedded tracks.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct MediaProbeReportDto {
    pub container: ContainerFormatDto,
    pub video_tracks: Vec<VideoTrackDto>,
    pub audio_tracks: Vec<AudioTrackDto>,
    pub subtitle_tracks: Vec<SubtitleTrackDto>,
}

impl From<MediaProbeReport> for MediaProbeReportDto {
    fn from(report: MediaProbeReport) -> Self {
        Self {
            container: report.container.into(),
            video_tracks: report
                .video_tracks
                .into_iter()
                .map(VideoTrackDto::from)
                .collect(),
            audio_tracks: report
                .audio_tracks
                .into_iter()
                .map(AudioTrackDto::from)
                .collect(),
            subtitle_tracks: report
                .subtitle_tracks
                .into_iter()
                .map(SubtitleTrackDto::from)
                .collect(),
        }
    }
}

/// Stored `library_subtitles` catalog record (sidecar or embedded).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SubtitleRecordDto {
    #[ts(type = "number")]
    pub id: i64,
    #[ts(type = "number")]
    pub file_id: i64,
    pub language: String,
    /// `"srt"`, `"ass"`, `"ssa"`, `"vtt"`, `"sub"`, `"pgs"`, or `"embedded"`.
    pub format: String,
    pub path: Option<String>,
    pub provider: Option<String>,
    pub score: i32,
    pub hearing_impaired: bool,
    pub forced: bool,
    #[ts(type = "number")]
    pub created_at: i64,
}

impl From<CatalogSubtitleRecord> for SubtitleRecordDto {
    fn from(record: CatalogSubtitleRecord) -> Self {
        let language = normalize_subtitle_lang(&record.language).unwrap_or(record.language);
        Self {
            id: record.id,
            file_id: record.file_id,
            language,
            format: record.format,
            path: record.path,
            provider: record.provider,
            score: record.score,
            hearing_impaired: record.hearing_impaired,
            forced: record.forced,
            created_at: record.created_at,
        }
    }
}

/// Response of `GET /api/subtitles/file/:file_id`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct FileMediaTracksResponse {
    #[ts(type = "number")]
    pub file_id: i64,
    pub relative_path: String,
    #[ts(type = "number")]
    pub size_bytes: i64,
    pub quality_name: String,
    pub probe: MediaProbeReportDto,
    pub subtitles: Vec<SubtitleRecordDto>,
}

/// Request body for `POST /api/subtitles/search`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SubtitleSearchRequest {
    #[serde(default)]
    #[ts(optional = nullable, type = "number | null")]
    pub file_id: Option<i64>,
    #[serde(default)]
    #[ts(optional = nullable, type = "number | null")]
    pub movie_id: Option<i64>,
    #[serde(default)]
    #[ts(optional = nullable, type = "number | null")]
    pub series_id: Option<i64>,
    #[serde(default)]
    #[ts(optional = nullable)]
    pub season: Option<u32>,
    #[serde(default)]
    #[ts(optional = nullable)]
    pub episode: Option<u32>,
    /// Target ISO subtitle languages; defaults to `["vi", "en"]` when omitted or empty.
    #[serde(default = "default_subtitle_languages")]
    pub languages: Vec<String>,
    #[serde(default)]
    #[ts(optional = nullable)]
    pub include_hearing_impaired: Option<bool>,
    /// Optional provider IDs to skip (case-insensitive, e.g. `["dubarr"]`).
    #[serde(default)]
    #[ts(optional = nullable)]
    pub exclude_providers: Option<Vec<String>>,
}

impl Default for SubtitleSearchRequest {
    fn default() -> Self {
        Self {
            file_id: None,
            movie_id: None,
            series_id: None,
            season: None,
            episode: None,
            languages: default_subtitle_languages(),
            include_hearing_impaired: None,
            exclude_providers: None,
        }
    }
}

/// Component breakdown of a ranked [`SubtitleCandidateDto`]'s deterministic score.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SubtitleScoreBreakdownDto {
    pub hash_bonus: i32,
    pub episode_bonus: i32,
    pub release_overlap_bonus: i32,
    pub format_bonus: i32,
    pub hearing_impaired_adjustment: i32,
    pub forced_penalty: i32,
    pub popularity_bonus: i32,
}

impl From<SubtitleScoreBreakdown> for SubtitleScoreBreakdownDto {
    fn from(b: SubtitleScoreBreakdown) -> Self {
        Self {
            hash_bonus: b.hash_bonus,
            episode_bonus: b.episode_bonus,
            release_overlap_bonus: b.release_overlap_bonus,
            format_bonus: b.format_bonus,
            hearing_impaired_adjustment: b.hearing_impaired_adjustment,
            forced_penalty: b.forced_penalty,
            popularity_bonus: b.popularity_bonus,
        }
    }
}

/// Ranked subtitle candidate returned by `POST /api/subtitles/search`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SubtitleCandidateDto {
    pub provider: String,
    pub download_id: String,
    pub language: String,
    pub release_name: String,
    pub format: String,
    pub hearing_impaired: bool,
    pub forced: bool,
    #[ts(type = "number")]
    pub download_count: u64,
    pub hash_matched: bool,
    pub score: i32,
    pub breakdown: SubtitleScoreBreakdownDto,
}

impl From<ScoredSubtitleCandidate> for SubtitleCandidateDto {
    fn from(scored: ScoredSubtitleCandidate) -> Self {
        Self {
            provider: scored.candidate.provider,
            download_id: scored.candidate.download_id,
            language: scored.normalized_language,
            release_name: scored.candidate.release_name,
            format: scored.normalized_format,
            hearing_impaired: scored.candidate.hearing_impaired,
            forced: scored.candidate.forced,
            download_count: scored.candidate.download_count,
            hash_matched: scored.candidate.hash_matched,
            score: scored.score,
            breakdown: scored.breakdown.into(),
        }
    }
}

/// Request body for `POST /api/subtitles/download`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SubtitleDownloadRequest {
    #[ts(type = "number")]
    pub file_id: i64,
    pub provider: String,
    pub download_id: String,
    pub language: String,
    #[serde(default)]
    #[ts(optional = nullable)]
    pub hearing_impaired: Option<bool>,
    #[serde(default)]
    #[ts(optional = nullable)]
    pub release_name: Option<String>,
    #[serde(default)]
    #[ts(optional = nullable)]
    pub format: Option<String>,
    #[serde(default)]
    #[ts(optional = nullable)]
    pub forced: Option<bool>,
    #[serde(default)]
    #[ts(optional = nullable, type = "number | null")]
    pub download_count: Option<u64>,
    #[serde(default)]
    #[ts(optional = nullable)]
    pub hash_matched: Option<bool>,
}

/// Optional request body for `POST /api/subtitles/auto/:file_id`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SubtitleAutoRequest {
    #[serde(default)]
    #[ts(optional = nullable)]
    pub languages: Option<Vec<String>>,
    #[serde(default)]
    #[ts(optional = nullable)]
    pub force: Option<bool>,
    #[serde(default)]
    #[ts(optional = nullable)]
    pub include_hearing_impaired: Option<bool>,
}

/// Per-language outcome returned by `POST /api/subtitles/auto/:file_id`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "status", rename_all = "snake_case")]
#[ts(export)]
pub enum SubtitleEnsureOutcomeDto {
    AlreadyEmbedded {
        language: String,
    },
    AlreadySidecar {
        language: String,
        path: String,
        format: String,
    },
    Downloaded {
        language: String,
        path: String,
        format: String,
        provider: String,
        score: i32,
        #[ts(type = "number")]
        record_id: i64,
    },
    Missing {
        language: String,
    },
}

impl From<SubtitleSatisfied> for SubtitleEnsureOutcomeDto {
    fn from(outcome: SubtitleSatisfied) -> Self {
        match outcome {
            SubtitleSatisfied::AlreadyEmbedded { language } => Self::AlreadyEmbedded { language },
            SubtitleSatisfied::AlreadySidecar {
                language,
                path,
                format,
            } => Self::AlreadySidecar {
                language,
                path: path.to_string_lossy().into_owned(),
                format,
            },
            SubtitleSatisfied::Downloaded {
                language,
                path,
                format,
                provider,
                score,
                record_id,
            } => Self::Downloaded {
                language,
                path: path.to_string_lossy().into_owned(),
                format,
                provider,
                score,
                record_id,
            },
            SubtitleSatisfied::Missing { language } => Self::Missing { language },
        }
    }
}
