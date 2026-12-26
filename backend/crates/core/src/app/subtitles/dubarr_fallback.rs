//! Fallback [`SubtitleProvider`] backed by Dubarr's Whisper + Targeted Hardsub OCR + LLM
//! subtitle generation endpoint (`POST /api/v1/subtitles/generate`).
//!
//! Invoked by [`super::SubtitleService::ensure_subtitles_for_file`] only when primary
//! external subtitle providers (`OpenSubtitles`, `Subdl`, `Podnapisi`, `Bazarr`) fail to
//! satisfy a requested language, and also surfaced as an on-demand fallback option in
//! interactive subtitle search modals.

use std::sync::Arc;

use async_trait::async_trait;
use serde::{Deserialize, Serialize};

use crate::{
    app::dubbing::{DubbingMethod, DubbingService},
    domain::CoreError,
    ports::subtitles::{
        normalize_subtitle_languages, SubtitleCandidate, SubtitlePayload, SubtitleProvider,
        SubtitleQuery,
    },
};

/// Stable provider identifier for the Dubarr AI fallback subtitle generator.
pub const DUBARR_SUBTITLE_PROVIDER_ID: &str = "dubarr";

const DOWNLOAD_ID_PREFIX: &str = "dubarr_gen:";

#[derive(Debug, Clone, Serialize, Deserialize)]
struct DubarrGenerateToken {
    canonical_path: String,
    target_lang: String,
    #[serde(default = "default_mode")]
    mode: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    year: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    tmdb_id: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    season: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    episode: Option<u32>,
}

fn default_mode() -> String {
    "auto".to_owned()
}

/// [`SubtitleProvider`] adapter delegating missing subtitles to Dubarr (`Whisper + OCR`).
#[derive(Clone)]
pub struct DubarrSubtitleProvider {
    dubbing: Arc<DubbingService>,
}

impl DubarrSubtitleProvider {
    /// Creates a new Dubarr fallback subtitle provider backed by `dubbing`.
    pub fn new(dubbing: Arc<DubbingService>) -> Self {
        Self { dubbing }
    }
}

fn build_release_label(query: &SubtitleQuery) -> String {
    let base = query
        .release_name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| query.title.trim());
    match (query.season, query.episode) {
        (Some(s), Some(e)) => {
            let tag = format!("S{s:02}E{e:02}");
            if base.to_ascii_uppercase().contains(&tag) {
                format!("{base} [Dubarr AI Whisper+OCR]")
            } else {
                format!("{base} {tag} [Dubarr AI Whisper+OCR]")
            }
        }
        _ => format!("{base} [Dubarr AI Whisper+OCR]"),
    }
}

#[async_trait]
impl SubtitleProvider for DubarrSubtitleProvider {
    fn id(&self) -> &str {
        DUBARR_SUBTITLE_PROVIDER_ID
    }

    fn is_fallback(&self) -> bool {
        true
    }

    async fn search(&self, query: &SubtitleQuery) -> Result<Vec<SubtitleCandidate>, CoreError> {
        let Some(video_path) = query
            .video_path
            .as_deref()
            .map(str::trim)
            .filter(|p| !p.is_empty())
        else {
            return Ok(Vec::new());
        };

        if !self.dubbing.is_capability_active().await {
            return Ok(Vec::new());
        }

        let langs = normalize_subtitle_languages(&query.languages);
        if langs.is_empty() {
            return Ok(Vec::new());
        }

        let release_name = build_release_label(query);
        let mut out = Vec::with_capacity(langs.len());
        for lang in langs {
            let token = DubarrGenerateToken {
                canonical_path: video_path.to_owned(),
                target_lang: lang.clone(),
                mode: default_mode(),
                title: (!query.title.trim().is_empty()).then(|| query.title.clone()),
                year: query.year,
                tmdb_id: query.tmdb_id.or(query.media.ids.tmdb),
                season: query.season,
                episode: query.episode,
            };
            let encoded = serde_json::to_string(&token).map_err(|err| {
                CoreError::permanent(format!("Failed encoding Dubarr subtitle token: {err}"))
            })?;
            out.push(SubtitleCandidate {
                provider: DUBARR_SUBTITLE_PROVIDER_ID.to_owned(),
                download_id: format!("{DOWNLOAD_ID_PREFIX}{encoded}"),
                language: lang,
                release_name: release_name.clone(),
                format: "srt".to_owned(),
                hearing_impaired: false,
                forced: false,
                download_count: 0,
                hash_matched: false,
            });
        }
        Ok(out)
    }

    async fn download(&self, download_id: &str) -> Result<SubtitlePayload, CoreError> {
        let raw_json = download_id.strip_prefix(DOWNLOAD_ID_PREFIX).ok_or_else(|| {
            CoreError::invalid("Invalid Dubarr subtitle download_id prefix.".to_owned())
        })?;
        let token: DubarrGenerateToken = serde_json::from_str(raw_json).map_err(|err| {
            CoreError::invalid(format!("Invalid Dubarr subtitle download_id payload: {err}"))
        })?;
        let body = serde_json::to_value(&token).map_err(|err| {
            CoreError::permanent(format!("Failed serializing Dubarr subtitle request: {err}"))
        })?;

        let resp = self
            .dubbing
            .proxy_json(DubbingMethod::Post, "/api/v1/subtitles/generate", Some(body))
            .await?;

        if resp.status >= 400 {
            let detail = resp
                .body
                .get("detail")
                .and_then(|v| v.as_str())
                .unwrap_or("Dubarr subtitle generation returned an error");
            return Err(CoreError::transient(format!(
                "Dubarr subtitle generation failed (HTTP {}): {detail}",
                resp.status
            )));
        }

        let srt = resp
            .body
            .get("srt")
            .and_then(|v| v.as_str())
            .filter(|s| !s.trim().is_empty())
            .ok_or_else(|| {
                CoreError::transient("Dubarr subtitle generation returned empty SRT payload.")
            })?;

        Ok(SubtitlePayload {
            format: "srt".to_owned(),
            bytes: srt.as_bytes().to_vec(),
        })
    }
}
