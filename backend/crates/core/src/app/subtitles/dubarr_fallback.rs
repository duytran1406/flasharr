//! Fallback [`SubtitleProvider`] backed by Dubarr's Whisper + Targeted Hardsub OCR + LLM
//! subtitle generation endpoint (`POST /api/v1/subtitles/generate`).
//!
//! Invoked by [`super::SubtitleService::ensure_subtitles_for_file`] only when primary
//! external subtitle providers (`OpenSubtitles`, `Subdl`, `Podnapisi`, `Bazarr`) fail to
//! satisfy a requested language, and also surfaced as an on-demand fallback option in
//! interactive subtitle search modals.

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::Value;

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
const DEFAULT_POLL_INITIAL: Duration = Duration::from_secs(1);
const DEFAULT_POLL_MAX: Duration = Duration::from_secs(5);
const DEFAULT_POLL_TIMEOUT: Duration = Duration::from_secs(600);

#[derive(Debug, Clone, Serialize, Deserialize)]
struct DubarrGenerateToken {
    canonical_path: String,
    target_lang: String,
    #[serde(default = "default_mode")]
    mode: String,
    #[serde(default = "default_hardsub_ocr_mode")]
    hardsub_ocr_mode: String,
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

fn default_hardsub_ocr_mode() -> String {
    "auto".to_owned()
}

/// [`SubtitleProvider`] adapter delegating missing subtitles to Dubarr (`Whisper + OCR`).
#[derive(Clone)]
pub struct DubarrSubtitleProvider {
    dubbing: Arc<DubbingService>,
    poll_initial: Duration,
    poll_max: Duration,
    poll_timeout: Duration,
}

impl DubarrSubtitleProvider {
    /// Creates a new Dubarr fallback subtitle provider backed by `dubbing`.
    pub fn new(dubbing: Arc<DubbingService>) -> Self {
        Self {
            dubbing,
            poll_initial: DEFAULT_POLL_INITIAL,
            poll_max: DEFAULT_POLL_MAX,
            poll_timeout: DEFAULT_POLL_TIMEOUT,
        }
    }

    /// Creates a provider with custom async polling intervals and timeout (useful for tests).
    pub fn with_poll_config(
        dubbing: Arc<DubbingService>,
        poll_initial: Duration,
        poll_max: Duration,
        poll_timeout: Duration,
    ) -> Self {
        Self {
            dubbing,
            poll_initial,
            poll_max,
            poll_timeout,
        }
    }

    async fn poll_job_for_srt(&self, job_id: &str) -> Result<SubtitlePayload, CoreError> {
        let deadline = Instant::now() + self.poll_timeout;
        let mut delay = self.poll_initial;
        let job_path = format!("/api/v1/jobs/{job_id}");

        loop {
            if Instant::now() >= deadline {
                return Err(CoreError::transient(format!(
                    "Dubarr subtitle generation job '{job_id}' timed out after {:?}.",
                    self.poll_timeout
                )));
            }
            tokio::time::sleep(delay).await;
            delay = (delay * 2).min(self.poll_max);

            let poll = self
                .dubbing
                .proxy_json(DubbingMethod::Get, &job_path, None)
                .await?;
            if poll.status >= 400 {
                let detail = extract_error_detail(&poll.body)
                    .unwrap_or("Dubarr job status check returned an error");
                return Err(CoreError::transient(format!(
                    "Dubarr subtitle job '{job_id}' poll failed (HTTP {}): {detail}",
                    poll.status
                )));
            }

            let status = poll
                .body
                .get("status")
                .and_then(Value::as_str)
                .map(|s| s.trim().to_ascii_lowercase())
                .unwrap_or_default();

            match status.as_str() {
                "completed" | "done" | "succeeded" | "ready" => {
                    if let Some(srt) = extract_inline_srt(&poll.body) {
                        return Ok(SubtitlePayload {
                            format: "srt".to_owned(),
                            bytes: srt.as_bytes().to_vec(),
                        });
                    }
                    let export_path = format!("/api/v1/jobs/{job_id}/export.srt");
                    let export = self.dubbing.proxy_bytes(&export_path).await?;
                    if export.status >= 400 || export.bytes.is_empty() {
                        return Err(CoreError::transient(format!(
                            "Dubarr subtitle job '{job_id}' completed but SRT export failed (HTTP {}).",
                            export.status
                        )));
                    }
                    return Ok(SubtitlePayload {
                        format: "srt".to_owned(),
                        bytes: export.bytes,
                    });
                }
                "failed" | "error" | "cancelled" | "canceled" => {
                    let detail = extract_error_detail(&poll.body)
                        .unwrap_or("Dubarr subtitle generation job failed");
                    return Err(CoreError::transient(format!(
                        "Dubarr subtitle job '{job_id}' {status}: {detail}"
                    )));
                }
                _ => continue,
            }
        }
    }
}

fn extract_inline_srt(body: &Value) -> Option<&str> {
    body.get("srt")
        .or_else(|| body.get("artifacts").and_then(|a| a.get("srt")))
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
}

fn extract_error_detail(body: &Value) -> Option<&str> {
    body.get("detail")
        .or_else(|| body.get("error"))
        .or_else(|| body.get("message"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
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
                hardsub_ocr_mode: default_hardsub_ocr_mode(),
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
            let detail = extract_error_detail(&resp.body)
                .unwrap_or("Dubarr subtitle generation returned an error");
            return Err(CoreError::transient(format!(
                "Dubarr subtitle generation failed (HTTP {}): {detail}",
                resp.status
            )));
        }

        // Backward compatibility: synchronous 200 OK with inline SRT payload.
        if let Some(srt) = extract_inline_srt(&resp.body) {
            return Ok(SubtitlePayload {
                format: "srt".to_owned(),
                bytes: srt.as_bytes().to_vec(),
            });
        }

        // Async 202 Accepted { "job_id": ..., "status": ... } contract.
        if resp.status == 202 || resp.body.get("job_id").is_some() {
            let job_id = resp
                .body
                .get("job_id")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| {
                    CoreError::transient(
                        "Dubarr subtitle generation returned 202 without a job_id.",
                    )
                })?;
            return self.poll_job_for_srt(job_id).await;
        }

        Err(CoreError::transient(
            "Dubarr subtitle generation returned empty SRT payload.",
        ))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use async_trait::async_trait;
    use serde_json::{json, Value};

    use super::*;
    use crate::{
        app::{
            dubbing::{
                DubbingBinaryResponse, DubbingClient, DubbingJsonResponse, DubbingMethod,
                DubbingService, UpdateDubbingConfig,
            },
            embedded_arr::FakeEmbeddedCatalogStore,
            events::EventBus,
            settings::{DubbingSettings, SettingsService},
        },
        ports::Secret,
        testing::{InMemorySecretStore, InMemorySettingsRepo},
    };

    struct SeqDubarrClient {
        json_responses: Mutex<std::collections::VecDeque<DubbingJsonResponse>>,
        export_bytes: Mutex<Vec<u8>>,
        paths: Mutex<Vec<String>>,
    }

    #[async_trait]
    impl DubbingClient for SeqDubarrClient {
        async fn health(
            &self,
            _base_url: &str,
            _api_key: Option<&Secret>,
            _timeout_ms: u64,
        ) -> Result<DubbingJsonResponse, CoreError> {
            Ok(DubbingJsonResponse {
                status: 200,
                body: json!({ "status": "ok" }),
            })
        }

        async fn request_json(
            &self,
            _base_url: &str,
            _api_key: &Secret,
            _method: DubbingMethod,
            path_and_query: &str,
            _body: Option<Value>,
        ) -> Result<DubbingJsonResponse, CoreError> {
            self.paths.lock().unwrap().push(path_and_query.to_owned());
            Ok(self
                .json_responses
                .lock()
                .unwrap()
                .pop_front()
                .unwrap_or(DubbingJsonResponse {
                    status: 500,
                    body: json!({ "detail": "unexpected request" }),
                }))
        }

        async fn request_bytes(
            &self,
            _base_url: &str,
            _api_key: &Secret,
            path_and_query: &str,
        ) -> Result<DubbingBinaryResponse, CoreError> {
            self.paths.lock().unwrap().push(path_and_query.to_owned());
            Ok(DubbingBinaryResponse {
                status: 200,
                content_type: "application/x-subrip".to_owned(),
                bytes: self.export_bytes.lock().unwrap().clone(),
            })
        }
    }

    async fn build_provider(client: Arc<SeqDubarrClient>) -> DubarrSubtitleProvider {
        let bus = Arc::new(EventBus::new(16, 16));
        let settings = Arc::new(
            SettingsService::new(Arc::new(InMemorySettingsRepo::new()), bus)
                .with_section::<DubbingSettings>(),
        );
        let secrets = Arc::new(InMemorySecretStore::new());
        let catalog = Arc::new(FakeEmbeddedCatalogStore::with_seeded_defaults());
        let dubbing = Arc::new(DubbingService::new(settings, secrets, catalog, client, None));
        dubbing
            .update_config(UpdateDubbingConfig {
                enabled: true,
                url: "http://dubarr.local:8787".to_owned(),
                api_key: Some("k-test".to_owned()),
                ..UpdateDubbingConfig::default()
            })
            .await
            .unwrap();
        DubarrSubtitleProvider::with_poll_config(
            dubbing,
            Duration::from_millis(5),
            Duration::from_millis(10),
            Duration::from_secs(2),
        )
    }

    fn sample_download_id() -> String {
        let token = DubarrGenerateToken {
            canonical_path: "/data/media/tv/Show/S01E01.mkv".to_owned(),
            target_lang: "en".to_owned(),
            mode: "auto".to_owned(),
            hardsub_ocr_mode: default_hardsub_ocr_mode(),
            title: Some("Show".to_owned()),
            year: Some(2025),
            tmdb_id: Some(123),
            season: Some(1),
            episode: Some(1),
        };
        format!("{DOWNLOAD_ID_PREFIX}{}", serde_json::to_string(&token).unwrap())
    }

    #[tokio::test]
    async fn download_handles_sync_200_response() {
        let srt = "1\n00:00:01,000 --> 00:00:02,000\nHello\n";
        let client = Arc::new(SeqDubarrClient {
            json_responses: Mutex::new(
                vec![DubbingJsonResponse {
                    status: 200,
                    body: json!({ "srt": srt }),
                }]
                .into(),
            ),
            export_bytes: Mutex::new(Vec::new()),
            paths: Mutex::new(Vec::new()),
        });
        let provider = build_provider(client).await;
        let payload = provider.download(&sample_download_id()).await.unwrap();
        assert_eq!(payload.format, "srt");
        assert_eq!(String::from_utf8(payload.bytes).unwrap(), srt);
    }

    #[tokio::test]
    async fn download_polls_async_202_until_completed_and_exports_srt() {
        let srt = "1\n00:00:01,000 --> 00:00:02,000\nAsync Hello\n";
        let client = Arc::new(SeqDubarrClient {
            json_responses: Mutex::new(
                vec![
                    DubbingJsonResponse {
                        status: 202,
                        body: json!({ "job_id": "job-sub-1", "status": "queued_gpu" }),
                    },
                    DubbingJsonResponse {
                        status: 200,
                        body: json!({ "job_id": "job-sub-1", "status": "running" }),
                    },
                    DubbingJsonResponse {
                        status: 200,
                        body: json!({ "job_id": "job-sub-1", "status": "completed" }),
                    },
                ]
                .into(),
            ),
            export_bytes: Mutex::new(srt.as_bytes().to_vec()),
            paths: Mutex::new(Vec::new()),
        });
        let provider = build_provider(Arc::clone(&client)).await;
        let payload = provider.download(&sample_download_id()).await.unwrap();
        assert_eq!(payload.format, "srt");
        assert_eq!(String::from_utf8(payload.bytes).unwrap(), srt);
        assert_eq!(
            client.paths.lock().unwrap().as_slice(),
            &[
                "/api/v1/subtitles/generate",
                "/api/v1/jobs/job-sub-1",
                "/api/v1/jobs/job-sub-1",
                "/api/v1/jobs/job-sub-1/export.srt",
            ]
        );
    }

    #[tokio::test]
    async fn download_returns_error_when_async_job_fails() {
        let client = Arc::new(SeqDubarrClient {
            json_responses: Mutex::new(
                vec![
                    DubbingJsonResponse {
                        status: 202,
                        body: json!({ "job_id": "job-sub-err", "status": "queued_gpu" }),
                    },
                    DubbingJsonResponse {
                        status: 200,
                        body: json!({ "job_id": "job-sub-err", "status": "failed", "error": "GPU OOM" }),
                    },
                ]
                .into(),
            ),
            export_bytes: Mutex::new(Vec::new()),
            paths: Mutex::new(Vec::new()),
        });
        let provider = build_provider(client).await;
        let err = provider.download(&sample_download_id()).await.unwrap_err();
        assert!(err.message().contains("GPU OOM"), "{err}");
    }

    #[test]
    fn generate_token_defaults_hardsub_ocr_mode_to_auto() {
        let token: DubarrGenerateToken = serde_json::from_value(json!({
            "canonical_path": "/data/media/movies/Test.mkv",
            "target_lang": "vi",
            "mode": "auto"
        }))
        .unwrap();
        assert_eq!(token.hardsub_ocr_mode, "auto");
        let serialized = serde_json::to_value(&token).unwrap();
        assert_eq!(serialized["hardsub_ocr_mode"], "auto");
    }
}
