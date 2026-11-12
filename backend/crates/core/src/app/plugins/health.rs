//! Health checks of plugin instances, run on the server on their own schedule
//! (`ACCEPTANCE.md` B-RT-10, B-OTH-01). The browser never triggers them by polling;
//! it receives `provider` events when a status changes.

use std::{
    collections::HashMap,
    future::Future,
    sync::{Arc, Mutex, PoisonError},
    time::Duration,
};

use futures_util::future::join_all;

use crate::{
    app::{events::EventBus, registry::Registry},
    domain::{
        event::{DomainEvent, Topic},
        time::Timestamp,
    },
    ports::{Clock, ProviderHealth, ProviderStatus},
};

/// How long one check may take before it counts as failed (ports/health.rs).
pub const HEALTH_CHECK_TIMEOUT: Duration = Duration::from_secs(10);

/// The last result of one instance.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckResult {
    pub status: ProviderStatus,
    pub checked_at: Timestamp,
}

/// Runs health checks and remembers the last result of each instance.
pub struct HealthMonitor {
    registry: Arc<Registry>,
    bus: Arc<EventBus>,
    clock: Arc<dyn Clock>,
    last: Mutex<HashMap<String, CheckResult>>,
}

impl HealthMonitor {
    pub fn new(registry: Arc<Registry>, bus: Arc<EventBus>, clock: Arc<dyn Clock>) -> Self {
        Self {
            registry,
            bus,
            clock,
            last: Mutex::new(HashMap::new()),
        }
    }

    /// Checks every live instance at the same time.
    pub async fn check_all(&self) {
        let checks = self
            .registry
            .instances()
            .into_iter()
            .map(|live| async move {
                let status = run_check(live.instance.health.as_ref()).await;
                self.record(&live.id, status);
            });
        join_all(checks).await;
    }

    /// Runs one check now, records it and returns it. `None` when the instance is
    /// not live (missing or disabled).
    pub async fn check_one(&self, id: &str) -> Option<ProviderStatus> {
        let live = self.registry.instance(id)?;
        let status = run_check(live.instance.health.as_ref()).await;
        self.record(id, status.clone());
        Some(status)
    }

    /// Stores a result and publishes a `provider` event when the healthy flag or
    /// the message differs from the previous result. Messages must therefore not
    /// carry changing numbers; latency has its own field.
    pub fn record(&self, id: &str, status: ProviderStatus) {
        let result = CheckResult {
            status: status.clone(),
            checked_at: self.clock.now(),
        };
        let previous = self.lock().insert(id.to_owned(), result);
        let changed = previous.is_none_or(|previous| {
            previous.status.healthy != status.healthy || previous.status.message != status.message
        });
        if changed {
            self.bus.publish(
                Topic::Provider,
                DomainEvent::ProviderStatusChanged {
                    instance: id.to_owned(),
                    healthy: status.healthy,
                    message: status.message,
                },
            );
        }
    }

    /// The last result of an instance.
    pub fn last(&self, id: &str) -> Option<CheckResult> {
        self.lock().get(id).cloned()
    }

    /// Forgets an instance that was deleted or disabled.
    pub fn forget(&self, id: &str) {
        self.lock().remove(id);
    }

    /// Checks every instance now and then every `interval`, until `shutdown`
    /// resolves.
    pub async fn run(&self, interval: Duration, shutdown: impl Future<Output = ()>) {
        tokio::pin!(shutdown);
        loop {
            tokio::select! {
                () = &mut shutdown => return,
                () = self.check_all() => {}
            }
            tokio::select! {
                () = &mut shutdown => return,
                () = tokio::time::sleep(interval) => {}
            }
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, CheckResult>> {
        self.last.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// One check with the timeout applied.
pub(crate) async fn run_check(health: &dyn ProviderHealth) -> ProviderStatus {
    match tokio::time::timeout(HEALTH_CHECK_TIMEOUT, health.check()).await {
        Ok(status) => status,
        Err(_) => ProviderStatus {
            healthy: false,
            message: "No answer within 10 seconds.".into(),
            latency_ms: None,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        app::plugins::test_plugin,
        domain::time::Timestamp,
        ports::{PluginInstanceRecord, PluginInstanceRepo, Secret, SecretStore},
        testing::{FakeClock, InMemoryPluginInstanceRepo, InMemorySecretStore},
    };

    async fn monitor_with(instances: &[(&str, bool)]) -> (HealthMonitor, Arc<EventBus>) {
        let repo = Arc::new(InMemoryPluginInstanceRepo::new());
        let secrets = Arc::new(InMemorySecretStore::new());
        for (id, healthy) in instances {
            let record = PluginInstanceRecord {
                id: (*id).into(),
                plugin: "test".into(),
                name: (*id).into(),
                enabled: true,
                settings_json: format!("{{\"healthy\":{healthy}}}"),
                created_at: Timestamp(0),
                updated_at: Timestamp(0),
            };
            repo.upsert(&record).await.unwrap();
            secrets.put(id, "token", &Secret::new("t")).await.unwrap();
        }
        let registry = Arc::new(Registry::new(
            vec![test_plugin::descriptor()],
            repo,
            secrets,
        ));
        registry.load_all().await.unwrap();
        let bus = Arc::new(EventBus::new(16, 16));
        let clock = Arc::new(FakeClock::new(Timestamp(5)));
        (HealthMonitor::new(registry, Arc::clone(&bus), clock), bus)
    }

    type Receiver = tokio::sync::broadcast::Receiver<Arc<crate::app::events::Envelope>>;

    fn provider_events(receiver: &mut Receiver) -> usize {
        let mut count = 0;
        while let Ok(envelope) = receiver.try_recv() {
            assert_eq!(envelope.topic_key, "provider");
            count += 1;
        }
        count
    }

    #[tokio::test]
    async fn every_instance_is_checked_and_recorded() {
        let (monitor, _) = monitor_with(&[("a", true), ("b", false)]).await;
        monitor.check_all().await;
        assert!(monitor.last("a").unwrap().status.healthy);
        assert!(!monitor.last("b").unwrap().status.healthy);
        assert_eq!(monitor.last("a").unwrap().checked_at, Timestamp(5));
    }

    #[tokio::test]
    async fn events_are_published_only_when_a_status_changes() {
        let (monitor, bus) = monitor_with(&[("a", true)]).await;
        let mut receiver = bus.receiver();
        monitor.check_all().await;
        monitor.check_all().await;
        assert_eq!(provider_events(&mut receiver), 1);
        let down = ProviderStatus {
            healthy: false,
            message: "down".into(),
            latency_ms: None,
        };
        monitor.record("a", down.clone());
        monitor.record("a", down);
        assert_eq!(provider_events(&mut receiver), 1);
    }

    #[tokio::test]
    async fn check_one_skips_unknown_instances_and_forget_clears() {
        let (monitor, _) = monitor_with(&[("a", true)]).await;
        assert!(monitor.check_one("missing").await.is_none());
        assert!(monitor.check_one("a").await.unwrap().healthy);
        monitor.forget("a");
        assert!(monitor.last("a").is_none());
    }

    #[tokio::test(start_paused = true)]
    async fn a_check_that_hangs_counts_as_unhealthy() {
        struct Hangs;
        #[async_trait::async_trait]
        impl ProviderHealth for Hangs {
            async fn check(&self) -> ProviderStatus {
                std::future::pending().await
            }
        }
        let status = run_check(&Hangs).await;
        assert!(!status.healthy);
        assert!(status.message.contains("10 seconds"));
    }

    #[tokio::test(start_paused = true)]
    async fn run_stops_when_shutdown_resolves() {
        let (monitor, _) = monitor_with(&[("a", true)]).await;
        let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
        let runner = monitor.run(Duration::from_secs(60), async {
            let _ = stopped.await;
        });
        let _ = stop.send(());
        runner.await;
    }
}
