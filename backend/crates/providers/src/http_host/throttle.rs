//! Per-host concurrency gate, probe pacing, and shared HTTP 429 cooldown for
//! [`super::HttpHostResolver`].

use std::{
    collections::HashMap,
    sync::{Arc, Mutex, PoisonError},
    time::{Duration, Instant},
};

use tokio::sync::{OwnedSemaphorePermit, Semaphore};

/// Maximum simultaneous probe/unrestrict requests sent to one host.
pub(super) const MAX_CONCURRENT_PER_HOST: usize = 2;
/// Minimum spacing between successive probe starts to the same host.
pub(super) const DEFAULT_HOST_SPACING: Duration = Duration::from_millis(350);

const MAX_TRACKED_HOSTS: usize = 256;
const MIN_COOLDOWN: Duration = Duration::from_secs(1);
const MAX_COOLDOWN: Duration = Duration::from_secs(300);

#[derive(Debug)]
struct HostTiming {
    cooldown_until: Option<Instant>,
    next_allowed: Instant,
}

#[derive(Debug)]
struct HostEntry {
    semaphore: Arc<Semaphore>,
    timing: Mutex<HostTiming>,
}

impl HostEntry {
    fn new() -> Self {
        Self {
            semaphore: Arc::new(Semaphore::new(MAX_CONCURRENT_PER_HOST)),
            timing: Mutex::new(HostTiming {
                cooldown_until: None,
                next_allowed: Instant::now(),
            }),
        }
    }

    fn cooldown_remaining(&self, now: Instant) -> Option<Duration> {
        let timing = self.timing.lock().unwrap_or_else(PoisonError::into_inner);
        let until = timing.cooldown_until?;
        until.checked_duration_since(now).filter(|d| !d.is_zero())
    }

    fn record_rate_limit(&self, retry_after: Duration) {
        let clamped = retry_after.clamp(MIN_COOLDOWN, MAX_COOLDOWN);
        let candidate = Instant::now() + clamped;
        let mut timing = self.timing.lock().unwrap_or_else(PoisonError::into_inner);
        timing.cooldown_until = Some(match timing.cooldown_until {
            Some(existing) if existing > candidate => existing,
            _ => candidate,
        });
    }

    fn reserve_slot(&self, spacing: Duration) -> Instant {
        let mut timing = self.timing.lock().unwrap_or_else(PoisonError::into_inner);
        let now = Instant::now();
        let start = timing.next_allowed.max(now);
        timing.next_allowed = start + spacing;
        start
    }

    fn is_idle(&self, now: Instant) -> bool {
        let has_permits = self.semaphore.available_permits() == MAX_CONCURRENT_PER_HOST;
        if !has_permits {
            return false;
        }
        let timing = self.timing.lock().unwrap_or_else(PoisonError::into_inner);
        timing.cooldown_until.is_none_or(|until| until <= now) && timing.next_allowed <= now
    }
}

/// Shared per-host limiter for [`super::HttpHostResolver`].
#[derive(Debug, Default)]
pub(super) struct HostThrottle {
    hosts: Mutex<HashMap<String, Arc<HostEntry>>>,
}

impl HostThrottle {
    /// Returns the remaining 429 cooldown for `host`, if active.
    #[cfg(test)]
    pub(super) fn cooldown_remaining(&self, host: &str) -> Option<Duration> {
        let key = normalize_host(host);
        let entry = {
            let guard = self.hosts.lock().unwrap_or_else(PoisonError::into_inner);
            guard.get(&key).cloned()?
        };
        entry.cooldown_remaining(Instant::now())
    }

    /// Records a rate-limit response for `host`, monotonically extending its
    /// cooldown window.
    pub(super) fn record_rate_limit(&self, host: &str, retry_after: Duration) {
        self.entry(host).record_rate_limit(retry_after);
    }

    /// Acquires a per-host concurrency permit and enforces `spacing`. Returns
    /// `Err(remaining)` immediately if the host is cooling down after HTTP 429.
    pub(super) async fn acquire(
        &self,
        host: &str,
        spacing: Duration,
    ) -> Result<OwnedSemaphorePermit, Duration> {
        let entry = self.entry(host);
        if let Some(remaining) = entry.cooldown_remaining(Instant::now()) {
            return Err(remaining);
        }
        let permit = Arc::clone(&entry.semaphore)
            .acquire_owned()
            .await
            .map_err(|_| MIN_COOLDOWN)?;
        if let Some(remaining) = entry.cooldown_remaining(Instant::now()) {
            drop(permit);
            return Err(remaining);
        }
        if !spacing.is_zero() {
            let wait_until = entry.reserve_slot(spacing);
            if wait_until > Instant::now() {
                tokio::time::sleep_until(wait_until.into()).await;
            }
            if let Some(remaining) = entry.cooldown_remaining(Instant::now()) {
                drop(permit);
                return Err(remaining);
            }
        }
        Ok(permit)
    }

    fn entry(&self, host: &str) -> Arc<HostEntry> {
        let key = normalize_host(host);
        let mut guard = self.hosts.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(existing) = guard.get(&key) {
            return Arc::clone(existing);
        }
        if guard.len() >= MAX_TRACKED_HOSTS {
            let now = Instant::now();
            guard.retain(|_, entry| !entry.is_idle(now));
        }
        let created = Arc::new(HostEntry::new());
        guard.insert(key, Arc::clone(&created));
        created
    }
}

fn normalize_host(host: &str) -> String {
    host.trim().trim_end_matches('.').to_ascii_lowercase()
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    #[tokio::test]
    async fn concurrency_never_exceeds_two_per_host() {
        let throttle = Arc::new(HostThrottle::default());
        let active = Arc::new(AtomicUsize::new(0));
        let max_active = Arc::new(AtomicUsize::new(0));

        let mut tasks = Vec::new();
        for _ in 0..8 {
            let throttle = Arc::clone(&throttle);
            let active = Arc::clone(&active);
            let max_active = Arc::clone(&max_active);
            tasks.push(tokio::spawn(async move {
                let _permit = throttle
                    .acquire("torrentio.strem.fun", Duration::ZERO)
                    .await
                    .unwrap();
                let current = active.fetch_add(1, Ordering::SeqCst) + 1;
                max_active.fetch_max(current, Ordering::SeqCst);
                tokio::time::sleep(Duration::from_millis(25)).await;
                active.fetch_sub(1, Ordering::SeqCst);
            }));
        }
        for task in tasks {
            task.await.unwrap();
        }
        assert!(max_active.load(Ordering::SeqCst) <= MAX_CONCURRENT_PER_HOST);
        assert_eq!(max_active.load(Ordering::SeqCst), MAX_CONCURRENT_PER_HOST);
    }

    #[tokio::test]
    async fn cooldown_blocks_same_host_only() {
        let throttle = HostThrottle::default();
        throttle.record_rate_limit("Torrentio.Strem.Fun.", Duration::from_secs(30));

        let err = throttle
            .acquire("torrentio.strem.fun", Duration::ZERO)
            .await
            .unwrap_err();
        assert!(err > Duration::from_secs(20) && err <= Duration::from_secs(30));
        assert!(throttle.cooldown_remaining("torrentio.strem.fun").is_some());

        // A different host is unaffected.
        let permit = throttle.acquire("other.example", Duration::ZERO).await;
        assert!(permit.is_ok());
    }
}
