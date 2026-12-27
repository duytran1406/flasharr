//! Server-Sent Events (SSE) parser and streaming connector for Dubarr V2
//! (`GET /api/v1/events`).

use std::time::Duration;

use flasharr_core::{
    domain::{event::DomainEvent, CoreError},
    ports::Secret,
};
use reqwest::{header, redirect, Client, Response};
use serde_json::Value;

use crate::common::http::transport_error;

const SSE_CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
const USER_AGENT: &str = "flasharr-v3-dubbing-relay";

/// One parsed SSE event frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SseFrame {
    pub id: Option<String>,
    pub event: Option<String>,
    pub data: String,
}

/// Incremental SSE parser handling chunk boundaries, comments, `id:`, and multi-line `data:`.
#[derive(Debug, Default)]
pub struct SseParser {
    buffer: String,
    current_id: Option<String>,
    current_event: Option<String>,
    data_lines: Vec<String>,
}

impl SseParser {
    pub fn new() -> Self {
        Self::default()
    }

    /// Feeds a UTF-8 chunk and returns any completed SSE frames.
    pub fn push_chunk(&mut self, chunk: &str) -> Vec<SseFrame> {
        self.buffer.push_str(chunk);
        let mut frames = Vec::new();
        while let Some(pos) = self.buffer.find('\n') {
            let mut line = self.buffer.drain(..=pos).collect::<String>();
            if line.ends_with('\n') {
                line.pop();
            }
            if line.ends_with('\r') {
                line.pop();
            }
            if let Some(frame) = self.process_line(&line) {
                frames.push(frame);
            }
        }
        frames
    }

    fn process_line(&mut self, line: &str) -> Option<SseFrame> {
        if line.is_empty() {
            if self.data_lines.is_empty() {
                self.current_event = None;
                self.current_id = None;
                return None;
            }
            let frame = SseFrame {
                id: self.current_id.take(),
                event: self.current_event.take(),
                data: self.data_lines.join("\n"),
            };
            self.data_lines.clear();
            return Some(frame);
        }
        if line.starts_with(':') {
            return None;
        }
        let (field, value) = match line.split_once(':') {
            Some((f, v)) => (f, v.strip_prefix(' ').unwrap_or(v)),
            None => (line, ""),
        };
        match field {
            "id" if !value.contains('\0') => {
                self.current_id = Some(value.to_owned());
            }
            "event" => {
                self.current_event = (!value.is_empty()).then(|| value.to_owned());
            }
            "data" => self.data_lines.push(value.to_owned()),
            _ => {}
        }
        None
    }
}

/// Returns true for Dubarr SSE event types relayed onto WS `Topic::Dubbing`.
pub fn is_relayable_event(event_type: &str) -> bool {
    event_type.starts_with("job.")
        || event_type.starts_with("batch.")
        || event_type.starts_with("queue.")
        || event_type.starts_with("pool.")
        || event_type.starts_with("series_policy.")
        || matches!(event_type, "governor.zone_changed" | "settings.updated")
}

/// Infers a lifecycle status from `job.<status>` when the event payload omits `status`.
fn infer_job_status(event_type: &str) -> Option<String> {
    let raw = event_type.strip_prefix("job.")?;
    let known = matches!(
        raw,
        "queued"
            | "approved"
            | "queued_gpu"
            | "queued_cpu_dsp"
            | "queued_llm"
            | "queued_tts"
            | "queued_mix"
            | "queued_publish"
            | "held"
            | "probing"
            | "preparing"
            | "demucs"
            | "transcribing"
            | "diarizing"
            | "translating"
            | "awaiting_approval"
            | "needs_media_recheck"
            | "needs_auto_recheck"
            | "needs_gpu"
            | "needs_tts_reconciliation"
            | "needs_publish_recheck"
            | "synthesizing"
            | "qc_retake"
            | "mixing"
            | "qc"
            | "publishing"
            | "completed"
            | "published"
            | "partial"
            | "failed"
            | "cancelled"
            | "skipped"
    );
    known.then(|| raw.to_owned())
}

/// Converts a parsed [`SseFrame`] into [`DomainEvent::DubbingEvent`] when relayable.
pub fn parse_dubbing_event(frame: &SseFrame) -> Option<DomainEvent> {
    let payload: Value = serde_json::from_str(&frame.data).ok()?;
    let event_type = payload
        .get("type")
        .and_then(Value::as_str)
        .or(frame.event.as_deref())?
        .to_owned();
    if !is_relayable_event(&event_type) {
        return None;
    }
    let data = payload.get("data").unwrap_or(&payload);
    let status = str_field(data, "status").or_else(|| infer_job_status(&event_type));
    let progress_bps = data
        .get("progress")
        .and_then(Value::as_f64)
        .filter(|p| p.is_finite())
        .map(|p| (p.clamp(0.0, 1.0) * 10_000.0).round() as u16);
    Some(DomainEvent::DubbingEvent {
        event_type,
        batch_id: str_field(data, "batch_id"),
        job_id: str_field(data, "job_id"),
        status,
        progress_bps,
        label: str_field(data, "label"),
        message: str_field(data, "message"),
        error: str_field(data, "error"),
        payload_json: frame.data.clone(),
    })
}

fn str_field(obj: &Value, key: &str) -> Option<String> {
    obj.get(key).and_then(Value::as_str).map(ToOwned::to_owned)
}

/// Reusable HTTP client for long-lived Dubarr SSE streams.
pub type SseClient = Client;

/// Builds a reusable HTTP client for long-lived Dubarr SSE streams.
///
/// Uses a connect timeout and no total-request timeout so streams stay open
/// until dropped, idle-timed-out by the relay, or cancelled.
pub fn build_sse_client() -> Result<SseClient, CoreError> {
    Client::builder()
        .connect_timeout(SSE_CONNECT_TIMEOUT)
        .user_agent(USER_AGENT)
        .redirect(redirect::Policy::none())
        .build()
        .map_err(|_| CoreError::permanent("cannot build the dubarr SSE client"))
}

/// Opens an authenticated SSE stream to `{base_url}/api/v1/events` reusing `client`,
/// optionally sending `Last-Event-ID` for seamless reconnect replay.
pub async fn connect_sse_with_client(
    client: &Client,
    base_url: &str,
    api_key: &Secret,
    last_event_id: Option<&str>,
) -> Result<Response, CoreError> {
    let base = base_url.trim().trim_end_matches('/');
    if !(base.starts_with("http://") || base.starts_with("https://")) {
        return Err(CoreError::invalid(
            "Dubarr base URL must start with http:// or https://.",
        ));
    }
    let url = format!("{base}/api/v1/events");
    let mut req = client
        .get(url)
        .bearer_auth(api_key.expose())
        .header(header::ACCEPT, "text/event-stream");
    if let Some(id) = last_event_id.map(str::trim).filter(|s| !s.is_empty()) {
        req = req.header("Last-Event-ID", id);
    }
    let resp = req
        .send()
        .await
        .map_err(|err| transport_error("dubarr", "SSE connect", &err))?;
    if !resp.status().is_success() {
        return Err(CoreError::unavailable(format!(
            "dubarr: SSE stream returned HTTP {}",
            resp.status().as_u16()
        )));
    }
    Ok(resp)
}

/// Opens an authenticated SSE stream to `{base_url}/api/v1/events`.
///
/// Convenience wrapper that builds a single-use client; prefer
/// [`build_sse_client`] + [`connect_sse_with_client`] in reconnect loops.
pub async fn connect_sse(base_url: &str, api_key: &Secret) -> Result<Response, CoreError> {
    let client = build_sse_client()?;
    connect_sse_with_client(&client, base_url, api_key, None).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parser_handles_chunk_boundaries_comments_and_multiline_data() {
        let mut parser = SseParser::new();
        assert!(parser.push_chunk(": heartbeat\n\n").is_empty());
        assert!(parser.push_chunk("event: job.mixing\n").is_empty());
        assert!(parser.push_chunk("data: {\"type\":\"job.mixing\",").is_empty());
        let frames = parser.push_chunk(
            "\"data\":{\"batch_id\":\"b1\",\"job_id\":\"j1\",\"status\":\"mixing\",\"progress\":0.91,\"label\":\"S03E01\"}}\n\n",
        );
        assert_eq!(frames.len(), 1);
        let event = parse_dubbing_event(&frames[0]).unwrap();
        match event {
            DomainEvent::DubbingEvent {
                event_type,
                batch_id,
                job_id,
                status,
                progress_bps,
                label,
                ..
            } => {
                assert_eq!(event_type, "job.mixing");
                assert_eq!(batch_id.as_deref(), Some("b1"));
                assert_eq!(job_id.as_deref(), Some("j1"));
                assert_eq!(status.as_deref(), Some("mixing"));
                assert_eq!(progress_bps, Some(9100));
                assert_eq!(label.as_deref(), Some("S03E01"));
            }
            other => panic!("unexpected event: {other:?}"),
        }
    }

    #[test]
    fn filters_non_relayable_events_and_accepts_lifecycle_events() {
        let ignored = SseFrame {
            id: None,
            event: Some("ping".to_owned()),
            data: r#"{"type":"ping","data":{}}"#.to_owned(),
        };
        assert!(parse_dubbing_event(&ignored).is_none());

        for ev in [
            "job.queued",
            "job.updated",
            "job.delta",
            "job.options_patched",
            "job.deleted",
            "batch.updated",
            "batch.delta",
            "batch.options_patched",
            "batch.deleted",
            "queue.reordered",
            "pool.telemetry",
            "series_policy.updated",
            "series_policy.deleted",
            "settings.updated",
        ] {
            let frame = SseFrame {
                id: None,
                event: None,
                data: format!(
                    r#"{{"type":"{ev}","data":{{"batch_id":"b9","job_id":"j9"}}}}"#
                ),
            };
            assert!(
                parse_dubbing_event(&frame).is_some(),
                "expected {ev} to be relayable"
            );
        }

        let batch = SseFrame {
            id: None,
            event: None,
            data: r#"{"type":"batch.updated","data":{"batch_id":"b9"}}"#.to_owned(),
        };
        let event = parse_dubbing_event(&batch).unwrap();
        assert_eq!(event.item_key(), "dubbing:batch:b9");
    }

    #[test]
    fn infers_v63_queued_phase_and_held_statuses_and_relays_queue_events() {
        for (ev, expected_status) in [
            ("job.queued_gpu", "queued_gpu"),
            ("job.queued_cpu_dsp", "queued_cpu_dsp"),
            ("job.queued_llm", "queued_llm"),
            ("job.queued_tts", "queued_tts"),
            ("job.queued_mix", "queued_mix"),
            ("job.queued_publish", "queued_publish"),
            ("job.held", "held"),
        ] {
            let frame = SseFrame {
                id: None,
                event: Some(ev.to_owned()),
                data: format!(
                    r#"{{"type":"{ev}","data":{{"batch_id":"b63","job_id":"j63"}}}}"#
                ),
            };
            match parse_dubbing_event(&frame).expect(ev) {
                DomainEvent::DubbingEvent { status, .. } => {
                    assert_eq!(status.as_deref(), Some(expected_status), "for {ev}");
                }
                other => panic!("unexpected event: {other:?}"),
            }
        }

        for ev in [
            "batch.paused",
            "batch.resumed",
            "queue.bulk",
            "pool.updated",
            "governor.zone_changed",
        ] {
            let frame = SseFrame {
                id: None,
                event: Some(ev.to_owned()),
                data: format!(r#"{{"type":"{ev}","data":{{"batch_id":"b63"}}}}"#),
            };
            assert!(
                parse_dubbing_event(&frame).is_some(),
                "expected {ev} to be relayable"
            );
        }
    }

    #[test]
    fn parser_extracts_sse_event_id() {
        let mut parser = SseParser::new();
        let frames = parser.push_chunk(
            "id: 42\nevent: job.delta\ndata: {\"type\":\"job.delta\",\"data\":{\"job_id\":\"j1\"}}\n\n",
        );
        assert_eq!(frames.len(), 1);
        assert_eq!(frames[0].id.as_deref(), Some("42"));
        assert_eq!(frames[0].event.as_deref(), Some("job.delta"));
    }
}
