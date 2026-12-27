//! Background SSE → WebSocket relay (`GET {DUBBING_URL}/api/v1/events` → `Topic::Dubbing`).
//!
//! Automatically connects when Dubarr is enabled with a URL and API key, reloads
//! on `SettingsChanged { section: "dubbing" }`, and reconnects with capped
//! exponential backoff when Dubarr restarts or drops the stream.

use std::{sync::Arc, time::Duration};

use flasharr_core::{
    app::{
        dubbing::{DUBBING_API_KEY_NAME, DUBBING_SECRET_SCOPE},
        events::EventBus,
        settings::{DubbingSettings, SettingsSection, SettingsService},
    },
    domain::event::{DomainEvent, Topic},
    ports::{Secret, SecretStore},
};
use flasharr_providers::dubbing::{
    build_sse_client, connect_sse_with_client, parse_dubbing_event, SseClient, SseParser,
};
use futures_util::StreamExt;
use tokio::sync::broadcast::error::RecvError;
use tokio_util::sync::CancellationToken;

const INITIAL_BACKOFF: Duration = Duration::from_secs(1);
const MAX_BACKOFF: Duration = Duration::from_secs(30);
const SSE_IDLE_TIMEOUT: Duration = Duration::from_secs(45);

/// Runs the Dubarr SSE relay until `token` is cancelled.
pub async fn run_dubbing_relay(
    settings: Arc<SettingsService>,
    secrets: Arc<dyn SecretStore>,
    bus: Arc<EventBus>,
    token: CancellationToken,
) {
    let client = match build_sse_client() {
        Ok(c) => c,
        Err(err) => {
            tracing::warn!(reason = %err.message(), "cannot initialize dubarr SSE HTTP client");
            return;
        }
    };
    let mut settings_rx = bus.receiver();
    let mut backoff = INITIAL_BACKOFF;
    let mut last_event_id: Option<String> = None;
    loop {
        if token.is_cancelled() {
            return;
        }
        let target = load_active_target(&settings, secrets.as_ref()).await;
        let Some((base_url, api_key)) = target else {
            backoff = INITIAL_BACKOFF;
            last_event_id = None;
            if wait_for_dubbing_settings_change(&mut settings_rx, &token).await {
                return;
            }
            continue;
        };
        let connected = stream_once(
            &client,
            &base_url,
            &api_key,
            &mut last_event_id,
            &bus,
            &mut settings_rx,
            &token,
        )
        .await;
        if token.is_cancelled() {
            return;
        }
        if connected == StreamExit::SettingsChanged {
            backoff = INITIAL_BACKOFF;
            last_event_id = None;
            continue;
        }
        if connected == StreamExit::ReachedEnd {
            backoff = INITIAL_BACKOFF;
        }
        publish_connection_state(
            &bus,
            "reconnecting",
            "Reconnecting to Dubarr event stream",
            None,
        );
        tokio::select! {
            () = token.cancelled() => return,
            ev = settings_rx.recv() => match ev {
                Ok(env) if is_dubbing_settings_changed(&env.event) => {
                    backoff = INITIAL_BACKOFF;
                    last_event_id = None;
                    continue;
                }
                Err(RecvError::Lagged(skipped)) => {
                    tracing::warn!(skipped, "dubarr SSE relay settings receiver lagged during backoff");
                    backoff = INITIAL_BACKOFF;
                    continue;
                }
                Err(RecvError::Closed) => return,
                _ => {}
            },
            () = tokio::time::sleep(backoff) => {
                backoff = (backoff * 2).min(MAX_BACKOFF);
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StreamExit {
    SettingsChanged,
    ReachedEnd,
    Error,
}

fn publish_connection_state(bus: &EventBus, state: &str, message: &str, error: Option<String>) {
    let payload = serde_json::json!({
        "type": "dubbing.connection_state",
        "data": {
            "state": state,
            "message": message,
            "error": error,
        }
    });
    bus.publish(
        Topic::Dubbing,
        DomainEvent::DubbingEvent {
            event_type: "dubbing.connection_state".to_owned(),
            batch_id: None,
            job_id: None,
            status: Some(state.to_owned()),
            progress_bps: None,
            label: None,
            message: Some(message.to_owned()),
            error,
            payload_json: payload.to_string(),
        },
    );
}

async fn load_active_target(
    settings: &SettingsService,
    secrets: &dyn SecretStore,
) -> Option<(String, Secret)> {
    let cfg = settings.get::<DubbingSettings>().await.ok()?;
    if !cfg.enabled {
        return None;
    }
    let url = cfg.url.trim().trim_end_matches('/').to_owned();
    if url.is_empty() {
        return None;
    }
    let key = secrets
        .get(DUBBING_SECRET_SCOPE, DUBBING_API_KEY_NAME)
        .await
        .ok()??;
    Some((url, key))
}

async fn wait_for_dubbing_settings_change(
    rx: &mut tokio::sync::broadcast::Receiver<Arc<flasharr_core::app::events::Envelope>>,
    token: &CancellationToken,
) -> bool {
    loop {
        tokio::select! {
            () = token.cancelled() => return true,
            msg = rx.recv() => match msg {
                Ok(env) => {
                    if is_dubbing_settings_changed(&env.event) {
                        return false;
                    }
                }
                Err(RecvError::Lagged(skipped)) => {
                    tracing::warn!(skipped, "dubarr SSE relay settings receiver lagged while idle");
                    return false;
                }
                Err(RecvError::Closed) => return true,
            }
        }
    }
}

fn is_dubbing_settings_changed(event: &DomainEvent) -> bool {
    matches!(event, DomainEvent::SettingsChanged { section } if section == DubbingSettings::NAME)
}

async fn stream_once(
    client: &SseClient,
    base_url: &str,
    api_key: &Secret,
    last_event_id: &mut Option<String>,
    bus: &EventBus,
    settings_rx: &mut tokio::sync::broadcast::Receiver<Arc<flasharr_core::app::events::Envelope>>,
    token: &CancellationToken,
) -> StreamExit {
    let resp = tokio::select! {
        () = token.cancelled() => return StreamExit::ReachedEnd,
        res = connect_sse_with_client(client, base_url, api_key, last_event_id.as_deref()) => match res {
            Ok(r) => r,
            Err(err) => {
                tracing::warn!(reason = %err.message(), "dubarr SSE relay connect failed");
                publish_connection_state(
                    bus,
                    "disconnected",
                    "Dubarr event stream connection failed",
                    Some(err.message().to_owned()),
                );
                return StreamExit::Error;
            }
        }
    };
    publish_connection_state(bus, "connected", "Dubarr event stream connected", None);
    bus.publish(
        Topic::Dubbing,
        DomainEvent::DubbingEvent {
            event_type: "dubbing.resync".to_owned(),
            batch_id: None,
            job_id: None,
            status: None,
            progress_bps: None,
            label: None,
            message: Some("Dubarr event stream connected".to_owned()),
            error: None,
            payload_json: r#"{"type":"dubbing.resync","data":{}}"#.to_owned(),
        },
    );
    let mut stream = resp.bytes_stream();
    let mut parser = SseParser::new();
    loop {
        tokio::select! {
            () = token.cancelled() => return StreamExit::ReachedEnd,
            ev = settings_rx.recv() => match ev {
                Ok(env) if is_dubbing_settings_changed(&env.event) => {
                    return StreamExit::SettingsChanged;
                }
                Err(RecvError::Lagged(skipped)) => {
                    tracing::warn!(skipped, "dubarr SSE relay settings receiver lagged during stream");
                }
                Err(RecvError::Closed) => return StreamExit::ReachedEnd,
                _ => {}
            },
            chunk = tokio::time::timeout(SSE_IDLE_TIMEOUT, stream.next()) => match chunk {
                Ok(Some(Ok(bytes))) => {
                    let text = String::from_utf8_lossy(&bytes);
                    for frame in parser.push_chunk(&text) {
                        if let Some(id) = frame.id.as_deref() {
                            let trimmed = id.trim();
                            *last_event_id = (!trimmed.is_empty()).then(|| trimmed.to_owned());
                        }
                        if let Some(event) = parse_dubbing_event(&frame) {
                            bus.publish(Topic::Dubbing, event);
                        }
                    }
                }
                Ok(Some(Err(err))) => {
                    tracing::warn!(error = %err, "dubarr SSE stream read error");
                    publish_connection_state(
                        bus,
                        "disconnected",
                        "Dubarr event stream disconnected",
                        Some(err.to_string()),
                    );
                    return StreamExit::Error;
                }
                Ok(None) => {
                    tracing::warn!("dubarr SSE stream ended unexpectedly");
                    publish_connection_state(
                        bus,
                        "disconnected",
                        "Dubarr event stream closed",
                        None,
                    );
                    return StreamExit::ReachedEnd;
                }
                Err(_elapsed) => {
                    tracing::warn!(
                        timeout_secs = SSE_IDLE_TIMEOUT.as_secs(),
                        "dubarr SSE stream idle timeout"
                    );
                    publish_connection_state(
                        bus,
                        "disconnected",
                        "Dubarr event stream timed out",
                        None,
                    );
                    return StreamExit::Error;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use axum::{
        http::StatusCode,
        response::{IntoResponse, Response},
        routing::get,
        Router,
    };
    use flasharr_core::testing::{InMemorySecretStore, InMemorySettingsRepo};
    use tokio::net::TcpListener;

    use super::*;

    #[tokio::test]
    async fn relay_publishes_sse_events_and_reconnects_after_stream_drop() {
        let hits = Arc::new(AtomicUsize::new(0));
        let hits_clone = Arc::clone(&hits);
        let seen_last_event_ids = Arc::new(std::sync::Mutex::new(Vec::<Option<String>>::new()));
        let seen_ids_clone = Arc::clone(&seen_last_event_ids);
        let app = Router::new().route(
            "/api/v1/events",
            get(move |headers: axum::http::HeaderMap| {
                let n = hits_clone.fetch_add(1, Ordering::SeqCst);
                let last_id = headers
                    .get("last-event-id")
                    .and_then(|v| v.to_str().ok())
                    .map(str::to_owned);
                seen_ids_clone.lock().unwrap().push(last_id);
                async move {
                    let payload = if n == 0 {
                        "id: evt-1\nevent: job.mixing\ndata: {\"type\":\"job.mixing\",\"data\":{\"batch_id\":\"b1\",\"job_id\":\"j1\",\"status\":\"mixing\",\"progress\":0.5}}\n\n"
                    } else {
                        "id: evt-2\nevent: batch.updated\ndata: {\"type\":\"batch.updated\",\"data\":{\"batch_id\":\"b1\",\"status\":\"completed\"}}\n\n"
                    };
                    Response::builder()
                        .status(StatusCode::OK)
                        .header("content-type", "text/event-stream")
                        .body(axum::body::Body::from(payload))
                        .unwrap()
                        .into_response()
                }
            }),
        );
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, app).await });

        let bus = Arc::new(EventBus::new(32, 32));
        let settings = Arc::new(
            SettingsService::new(Arc::new(InMemorySettingsRepo::new()), Arc::clone(&bus))
                .with_section::<DubbingSettings>(),
        );
        let secrets = Arc::new(InMemorySecretStore::new());
        settings
            .set(DubbingSettings {
                enabled: true,
                url: format!("http://{addr}"),
                ..DubbingSettings::default()
            })
            .await
            .unwrap();
        secrets
            .put(
                DUBBING_SECRET_SCOPE,
                DUBBING_API_KEY_NAME,
                &Secret::new("k-test"),
            )
            .await
            .unwrap();

        let mut rx = bus.receiver();
        let token = CancellationToken::new();
        let relay_token = token.clone();
        let relay = tokio::spawn(run_dubbing_relay(
            settings,
            secrets,
            Arc::clone(&bus),
            relay_token,
        ));

        let mut events = Vec::new();
        while events.len() < 4 {
            let env = tokio::time::timeout(Duration::from_secs(4), rx.recv())
                .await
                .unwrap()
                .unwrap();
            assert_eq!(env.topic_key, "dubbing");
            if let DomainEvent::DubbingEvent { event_type, .. } = &env.event {
                if event_type != "dubbing.connection_state" {
                    events.push(event_type.clone());
                }
            }
        }
        assert_eq!(
            events,
            vec!["dubbing.resync", "job.mixing", "dubbing.resync", "batch.updated"]
        );
        assert!(hits.load(Ordering::SeqCst) >= 2);
        let ids = seen_last_event_ids.lock().unwrap().clone();
        assert_eq!(ids[0], None);
        assert_eq!(ids[1].as_deref(), Some("evt-1"));

        token.cancel();
        let _ = relay.await;
    }

    #[tokio::test]
    async fn relay_forwards_all_management_lifecycle_events_to_dubbing_topic() {
        let app = Router::new().route(
            "/api/v1/events",
            get(|| async {
                let payload = concat!(
                    "event: job.queued\ndata: {\"type\":\"job.queued\",\"data\":{\"batch_id\":\"b1\",\"job_id\":\"j1\",\"status\":\"queued\"}}\n\n",
                    "event: job.updated\ndata: {\"type\":\"job.updated\",\"data\":{\"batch_id\":\"b1\",\"job_id\":\"j1\",\"status\":\"demucs\"}}\n\n",
                    "event: job.deleted\ndata: {\"type\":\"job.deleted\",\"data\":{\"batch_id\":\"b1\",\"job_id\":\"j1\"}}\n\n",
                    "event: batch.updated\ndata: {\"type\":\"batch.updated\",\"data\":{\"batch_id\":\"b1\",\"status\":\"completed\"}}\n\n",
                    "event: batch.deleted\ndata: {\"type\":\"batch.deleted\",\"data\":{\"batch_id\":\"b1\"}}\n\n",
                    "event: settings.updated\ndata: {\"type\":\"settings.updated\",\"data\":{}}\n\n",
                );
                Response::builder()
                    .status(StatusCode::OK)
                    .header("content-type", "text/event-stream")
                    .body(axum::body::Body::from(payload))
                    .unwrap()
                    .into_response()
            }),
        );
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, app).await });

        let bus = Arc::new(EventBus::new(32, 32));
        let settings = Arc::new(
            SettingsService::new(Arc::new(InMemorySettingsRepo::new()), Arc::clone(&bus))
                .with_section::<DubbingSettings>(),
        );
        let secrets = Arc::new(InMemorySecretStore::new());
        settings
            .set(DubbingSettings {
                enabled: true,
                url: format!("http://{addr}"),
                ..DubbingSettings::default()
            })
            .await
            .unwrap();
        secrets
            .put(
                DUBBING_SECRET_SCOPE,
                DUBBING_API_KEY_NAME,
                &Secret::new("k-test"),
            )
            .await
            .unwrap();

        let mut rx = bus.receiver();
        let token = CancellationToken::new();
        let relay = tokio::spawn(run_dubbing_relay(
            settings,
            secrets,
            Arc::clone(&bus),
            token.clone(),
        ));

        let mut seen = Vec::new();
        let mut saw_connected = false;
        while seen.len() < 7 {
            let env = tokio::time::timeout(Duration::from_secs(3), rx.recv())
                .await
                .unwrap()
                .unwrap();
            assert_eq!(env.topic_key, "dubbing");
            if let DomainEvent::DubbingEvent {
                event_type, status, ..
            } = &env.event
            {
                if event_type == "dubbing.connection_state" {
                    if status.as_deref() == Some("connected") {
                        saw_connected = true;
                    }
                    continue;
                }
                seen.push(event_type.clone());
            }
        }
        assert!(saw_connected);
        assert_eq!(
            seen,
            vec![
                "dubbing.resync",
                "job.queued",
                "job.updated",
                "job.deleted",
                "batch.updated",
                "batch.deleted",
                "settings.updated",
            ]
        );

        token.cancel();
        let _ = relay.await;
    }
}
