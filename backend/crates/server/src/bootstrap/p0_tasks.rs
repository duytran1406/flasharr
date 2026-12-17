//! Supervised background loops for HolyArrs P0 features (ADR 0020):
//! - `alert-dispatcher`: subscribes to [`EventBus`] and dispatches outbound push alerts
//!   (`Discord`, `Telegram`, `ntfy`, `Webhook`) whenever an acquisition is grabbed,
//!   imported, or fails, or when a provider degrades.
//! - `outside-lists-sync`: periodically polls due external watchlists (`TMDB`, `Trakt`,
//!   `MDBList`) and auto-adds unseen movies/series into [`EmbeddedLibraryManager`].

use std::{collections::HashMap, sync::Arc, time::Duration};

use flasharr_core::{
    app::settings::OutsideListsSettings,
    domain::{acquisition::AcquisitionState, event::DomainEvent},
    ports::{AcquisitionRepo, AlertEvent, AlertKind, LibraryManager},
};
use flasharr_providers::alerts::registered_alert_notifiers;
use flasharr_store::{SecretKey, Store};
use tokio::sync::broadcast::error::RecvError;
use tokio_util::sync::CancellationToken;

use crate::http::{routes::p0_features::execute_single_list_sync, state::ConfigServices};

const OUTSIDE_LIST_TICK: Duration = Duration::from_secs(15 * 60);

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| i64::try_from(d.as_millis()).unwrap_or(0))
        .unwrap_or(0)
}

/// Runs the outbound push alert dispatcher until `token` cancels.
pub async fn run_alert_dispatcher_loop(
    token: CancellationToken,
    services: Arc<ConfigServices>,
    acquisitions: Arc<dyn AcquisitionRepo>,
) {
    let mut rx = services.bus.receiver();
    let mut seen_states: HashMap<String, AcquisitionState> = HashMap::new();
    loop {
        let received = tokio::select! {
            () = token.cancelled() => return,
            msg = rx.recv() => msg,
        };
        match received {
            Ok(envelope) => {
                dispatch_domain_event(&services, &acquisitions, &mut seen_states, &envelope.event)
                    .await;
            }
            Err(RecvError::Lagged(_)) => continue,
            Err(RecvError::Closed) => return,
        }
    }
}

async fn dispatch_domain_event(
    services: &ConfigServices,
    acquisitions: &Arc<dyn AcquisitionRepo>,
    seen_states: &mut HashMap<String, AcquisitionState>,
    event: &DomainEvent,
) {
    let notifiers = registered_alert_notifiers(&services.registry);
    if notifiers.is_empty() {
        return;
    }

    let alert_opt = match event {
        DomainEvent::AcquisitionChanged {
            id,
            state,
            fallback_reason,
            ..
        } => {
            let prev = seen_states.insert(id.to_string(), *state);
            if prev == Some(*state) {
                return;
            }
            // Prevent unbounded growth over months of uptime.
            if seen_states.len() > 2_048 {
                seen_states.retain(|_, s| !s.is_finished());
            }
            let kind = match state {
                AcquisitionState::Downloading
                    if prev.is_none()
                        || prev == Some(AcquisitionState::Queued)
                        || prev == Some(AcquisitionState::Resolving) =>
                {
                    Some(AlertKind::Grabbed)
                }
                AcquisitionState::Completed => Some(AlertKind::Imported),
                AcquisitionState::Failed => Some(AlertKind::Failed),
                _ => None,
            };
            let Some(alert_kind) = kind else {
                return;
            };
            let acq = acquisitions.get(id).await.ok().flatten();
            let title = acq
                .as_ref()
                .map(|a| a.title.clone())
                .unwrap_or_else(|| id.to_string());
            let mut fields = vec![("Acquisition".to_owned(), id.to_string())];
            if let Some(media) = acq.as_ref().and_then(|a| a.media.as_ref()) {
                fields.push(("Title".to_owned(), media.title.clone()));
            }
            let summary = match alert_kind {
                AlertKind::Grabbed => "Transfer started in Flasharr embedded engine.".to_owned(),
                AlertKind::Imported => {
                    "Download verified and placed into media library.".to_owned()
                }
                AlertKind::Failed => fallback_reason
                    .clone()
                    .or_else(|| acq.and_then(|a| a.error.map(|e| e.message().to_owned())))
                    .unwrap_or_else(|| {
                        "Acquisition failed after exhausting plan steps.".to_owned()
                    }),
                _ => String::new(),
            };
            Some(AlertEvent {
                kind: alert_kind,
                title,
                summary,
                fields,
                poster_url: None,
                timestamp_ms: now_ms(),
            })
        }
        DomainEvent::ProviderStatusChanged {
            instance,
            healthy: false,
            message,
        } => Some(AlertEvent {
            kind: AlertKind::ProviderDegraded,
            title: format!("Integration Degraded: {instance}"),
            summary: message.clone(),
            fields: vec![("Instance".to_owned(), instance.clone())],
            poster_url: None,
            timestamp_ms: now_ms(),
        }),
        _ => None,
    };

    let Some(alert) = alert_opt else {
        return;
    };
    for (id, name, notifier) in notifiers {
        if !notifier.triggers().accepts(alert.kind) {
            continue;
        }
        if let Err(error) = notifier.notify(&alert).await {
            tracing::warn!(
                channel_id = %id,
                channel = %name,
                %error,
                "outbound push alert delivery failed"
            );
        }
    }
}

/// Runs the periodic external watchlist sync loop until `token` cancels.
pub async fn run_outside_lists_loop(
    token: CancellationToken,
    services: Arc<ConfigServices>,
    managers: Vec<Arc<dyn LibraryManager>>,
    store: Store,
    secret_key: SecretKey,
) {
    let mut ticker = tokio::time::interval(OUTSIDE_LIST_TICK);
    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    // Skip immediate boot fire so startup stays sub-200ms.
    ticker.tick().await;
    loop {
        tokio::select! {
            () = token.cancelled() => return,
            _ = ticker.tick() => {
                run_due_outside_lists(&services, &managers, &store, &secret_key).await;
            }
        }
    }
}

async fn run_due_outside_lists(
    services: &ConfigServices,
    managers: &[Arc<dyn LibraryManager>],
    store: &Store,
    secret_key: &SecretKey,
) {
    let Ok(section) = services.settings.get::<OutsideListsSettings>().await else {
        return;
    };
    let due = section.due_for_sync(now_ms());
    if due.is_empty() {
        return;
    }
    for item in due {
        let result =
            execute_single_list_sync(services, managers, Some(store), Some(secret_key), &item)
                .await;
        let ts = now_ms();
        if let Ok(mut current) = services.settings.get::<OutsideListsSettings>().await {
            if let Some(slot) = current.items.iter_mut().find(|x| x.id == item.id) {
                slot.last_synced_at = Some(ts);
                slot.updated_at = ts;
                match result {
                    Ok((_, added, _, partial_err)) => {
                        slot.last_sync_count = added;
                        slot.last_error = partial_err;
                    }
                    Err(err) => {
                        slot.last_error = Some(err.message().to_owned());
                    }
                }
            }
            let _ = services.settings.set(current).await;
        }
    }
}
