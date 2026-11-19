//! Supervised qBittorrent pollers follow live plugin instances.

use std::sync::Arc;

use flasharr_core::app::{events::EventBus, plugins::INSTANCES_SECTION, registry::Registry};
use flasharr_providers::qbittorrent::{sync::QBitSync, sync_tasks};
use tokio_util::sync::CancellationToken;

use super::tasks::TaskSupervisor;

pub(super) fn start(supervisor: &TaskSupervisor, registry: Arc<Registry>, bus: Arc<EventBus>) {
    let tasks = supervisor.clone();
    let mut events = bus.receiver();
    supervisor.spawn("qbit-instances", move |shutdown| async move {
        let mut active = Vec::new();
        reconcile(&tasks, &registry, &mut active);
        loop {
            tokio::select! {
                () = shutdown.cancelled() => break,
                event = events.recv() => match event {
                    Ok(envelope) if matches!(&envelope.event, flasharr_core::domain::event::DomainEvent::SettingsChanged { section } if section == INSTANCES_SECTION) => {
                        reconcile(&tasks, &registry, &mut active);
                    }
                    Ok(_) => {}
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {
                        reconcile(&tasks, &registry, &mut active);
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                }
            }
        }
        for (_, token) in active { token.cancel(); }
        Ok(())
    });
}

fn reconcile(
    tasks: &TaskSupervisor,
    registry: &Registry,
    active: &mut Vec<(Arc<QBitSync>, CancellationToken)>,
) {
    reconcile_tasks(tasks, sync_tasks(registry), active);
}

fn reconcile_tasks(
    tasks: &TaskSupervisor,
    current: Vec<Arc<QBitSync>>,
    active: &mut Vec<(Arc<QBitSync>, CancellationToken)>,
) {
    active.retain(|(sync, token)| {
        let keep = current.iter().any(|candidate| Arc::ptr_eq(candidate, sync));
        if !keep {
            token.cancel();
        }
        keep
    });
    for sync in current {
        if active
            .iter()
            .any(|(running, _)| Arc::ptr_eq(running, &sync))
        {
            continue;
        }
        let stop = CancellationToken::new();
        let worker = Arc::clone(&sync);
        let child = stop.clone();
        tasks.spawn("qbit-sync", move |shutdown| async move {
            tokio::select! {
                result = worker.run(child) => result,
                () = shutdown.cancelled() => Ok(()),
            }
        });
        active.push((sync, stop));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use flasharr_core::{domain::ids::ClientId, ports::Secret};
    use flasharr_providers::qbittorrent::{client::QBitClient, mirror::Mirror, sync::Intervals};

    fn sync() -> Arc<QBitSync> {
        let client =
            Arc::new(QBitClient::new("http://127.0.0.1:1", "admin", Secret::new("test")).unwrap());
        let mirror = Arc::new(tokio::sync::Mutex::new(Mirror::new(
            ClientId::new("qbit").unwrap(),
        )));
        Arc::new(QBitSync::new(client, mirror, Intervals::default()))
    }

    #[tokio::test]
    async fn starts_replaces_and_stops_pollers() {
        let tasks = TaskSupervisor::new();
        let first = sync();
        let second = sync();
        let mut active = Vec::new();
        reconcile_tasks(&tasks, vec![first.clone()], &mut active);
        let old = active[0].1.clone();
        reconcile_tasks(&tasks, vec![first, second.clone()], &mut active);
        assert_eq!(active.len(), 2);
        assert!(!old.is_cancelled());
        reconcile_tasks(&tasks, vec![second], &mut active);
        assert!(old.is_cancelled());
        assert_eq!(active.len(), 1);
        let last = active[0].1.clone();
        reconcile_tasks(&tasks, vec![], &mut active);
        assert!(last.is_cancelled());
        assert!(tasks.shutdown(std::time::Duration::from_secs(2)).await);
    }
}
