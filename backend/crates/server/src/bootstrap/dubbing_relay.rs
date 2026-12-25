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
use flasharr_providers::dubbing::{connect_sse, parse_dubbing_event, SseParser};
use futures_util::StreamExt;
use tokio::sync::broadcast::error::RecvError;
use tokio_util::sync::CancellationToken;

const INITIAL_BACKOFF: Duration = Duration::from_secs(1);
const MAX_BACKOFF: Duration = Duration::from_secs(30);

/// Runs the Dubarr SSE relay until `token` is cancelled.
pub async fn run_dubbing_relay(
    settings: Arc<SettingsService>,
    secrets: Arc<dyn SecretStore>,
    bus: Arc<EventBus>,
    token: CancellationToken,
) {
    let mut settings_rx = bus.receiver();
    let mut backoff = INITIAL_BACKOFF;
    loop {
        if token.is_cancelled() {
            return;
        }
        let target = load_active_target(&settings, secrets.as_ref()).await;
        let Some((base_url, api_key)) = target else {
            backoff = INITIAL_BACKOFF;
            if wait_for_dubbing_settings_change(&mut settings_rx, &token).await {
                return;
            }
            continue;
        };
        let connected =
            stream_once(&base_url, &api_key, &bus, &mut settings_rx, &token).await;
        if token.is_cancelled() {
            return;
        }
        if connected == StreamExit::SettingsChanged {
            backoff = INITIAL_BACKOFF;
            continue;
        }
        if connected == StreamExit::ReachedEnd {
            backoff = INITIAL_BACKOFF;
        }
        tokio::select! {
            () = token.cancelled() => return,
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
                Err(RecvError::Lagged(_)) => return false,
                Err(RecvError::Closed) => return true,
            }
        }
    }
}

fn is_dubbing_settings_changed(event: &DomainEvent) -> bool {
    matches!(event, DomainEvent::SettingsChanged { section } if section == DubbingSettings::NAME)
}

async fn stream_once(
    base_url: &str,
    api_key: &Secret,
    bus: &EventBus,
    settings_rx: &mut tokio::sync::broadcast::Receiver<Arc<flasharr_core::app::events::Envelope>>,
    token: &CancellationToken,
) -> StreamExit {
    let resp = tokio::select! {
        () = token.cancelled() => return StreamExit::ReachedEnd,
        res = connect_sse(base_url, api_key) => match res {
            Ok(r) => r,
            Err(err) => {
                tracing::debug!(reason = %err.message(), "dubarr SSE relay connect failed");
                return StreamExit::Error;
            }
        }
    };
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
                Err(RecvError::Closed) => return StreamExit::ReachedEnd,
                _ => {}
            },
            chunk = stream.next() => match chunk {
                Some(Ok(bytes)) => {
                    let text = String::from_utf8_lossy(&bytes);
                    for frame in parser.push_chunk(&text) {
                        if let Some(event) = parse_dubbing_event(&frame) {
                            bus.publish(Topic::Dubbing, event);
                        }
                    }
                }
                Some(Err(_)) => return StreamExit::Error,
                None => return StreamExit::ReachedEnd,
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
        let app = Router::new().route(
            "/api/v1/events",
            get(move || {
                let n = hits_clone.fetch_add(1, Ordering::SeqCst);
                async move {
                    let payload = if n == 0 {
                        "event: job.mixing\ndata: {\"type\":\"job.mixing\",\"data\":{\"batch_id\":\"b1\",\"job_id\":\"j1\",\"status\":\"mixing\",\"progress\":0.5}}\n\n"
                    } else {
                        "event: batch.updated\ndata: {\"type\":\"batch.updated\",\"data\":{\"batch_id\":\"b1\",\"status\":\"completed\"}}\n\n"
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
                events.push(event_type.clone());
            }
        }
        assert_eq!(
            events,
            vec!["dubbing.resync", "job.mixing", "dubbing.resync", "batch.updated"]
        );
        assert!(hits.load(Ordering::SeqCst) >= 2);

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
        while seen.len() < 7 {
            let env = tokio::time::timeout(Duration::from_secs(3), rx.recv())
                .await
                .unwrap()
                .unwrap();
            assert_eq!(env.topic_key, "dubbing");
            if let DomainEvent::DubbingEvent { event_type, .. } = &env.event {
                seen.push(event_type.clone());
            }
        }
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
