//! EWMA latency-scored mirror pool with exponential backoff and hedged requests.
//!
//! Never panics on empty pools or poisoned locks.

use std::{
    future::Future,
    sync::{Mutex, PoisonError},
    time::{Duration, Instant},
};

use flasharr_core::domain::CoreError;

/// Health and EWMA latency snapshot for a single mirror host.
#[derive(Debug, Clone)]
pub struct HostMetrics {
    pub base_url: String,
    pub ewma_ms: f64,
    pub consecutive_failures: u32,
    pub cooldown_until: Option<Instant>,
    pub successes: u64,
    pub failures: u64,
}

/// Manages mirror selection using EWMA latency scoring and hedged backup racing.
pub struct HostPool {
    hosts: Mutex<Vec<HostMetrics>>,
    hedge_delay: Duration,
}

impl HostPool {
    /// Creates a new mirror pool with the given base URLs and hedge delay.
    pub fn new(base_urls: Vec<String>, hedge_delay_ms: u64) -> Self {
        let hosts = base_urls
            .into_iter()
            .enumerate()
            .filter_map(|(idx, raw)| {
                let cleaned = raw.trim().trim_end_matches('/').to_owned();
                if cleaned.is_empty() {
                    return None;
                }
                Some(HostMetrics {
                    base_url: cleaned,
                    ewma_ms: 220.0 + (idx as f64) * 20.0,
                    consecutive_failures: 0,
                    cooldown_until: None,
                    successes: 0,
                    failures: 0,
                })
            })
            .collect();
        Self {
            hosts: Mutex::new(hosts),
            hedge_delay: Duration::from_millis(hedge_delay_ms.max(1)),
        }
    }

    /// Returns `(index, base_url)` pairs sorted with healthy lowest-EWMA hosts first.
    pub fn ranked_hosts(&self) -> Vec<(usize, String)> {
        let now = Instant::now();
        let guard = self.hosts.lock().unwrap_or_else(PoisonError::into_inner);
        let mut healthy = Vec::new();
        let mut cooling = Vec::new();

        for (idx, host) in guard.iter().enumerate() {
            match host.cooldown_until {
                Some(until) if until > now => {
                    cooling.push((idx, host.base_url.clone(), until, host.ewma_ms));
                }
                _ => healthy.push((idx, host.base_url.clone(), host.ewma_ms)),
            }
        }
        healthy.sort_by(|a, b| a.2.total_cmp(&b.2));
        cooling.sort_by(|a, b| a.2.cmp(&b.2).then_with(|| a.3.total_cmp(&b.3)));

        let mut out: Vec<(usize, String)> = healthy.into_iter().map(|(i, u, _)| (i, u)).collect();
        out.extend(cooling.into_iter().map(|(i, u, _, _)| (i, u)));
        out
    }

    /// Records a successful call and updates the EWMA latency (`0.7 * old + 0.3 * new`).
    pub fn record_success(&self, idx: usize, elapsed: Duration) {
        let ms = (elapsed.as_secs_f64() * 1000.0).max(1.0);
        let mut guard = self.hosts.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(host) = guard.get_mut(idx) {
            host.ewma_ms = host.ewma_ms * 0.7 + ms * 0.3;
            host.consecutive_failures = 0;
            host.cooldown_until = None;
            host.successes = host.successes.saturating_add(1);
        }
    }

    /// Records a failed call; retryable errors apply exponential cooldown backoff (`5/15/45/120s`).
    pub fn record_failure(&self, idx: usize, retryable: bool) {
        let mut guard = self.hosts.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(host) = guard.get_mut(idx) {
            host.failures = host.failures.saturating_add(1);
            if retryable {
                host.consecutive_failures = host.consecutive_failures.saturating_add(1);
                let backoff_secs = match host.consecutive_failures {
                    1 => 5,
                    2 => 15,
                    3 => 45,
                    _ => 120,
                };
                host.cooldown_until = Some(Instant::now() + Duration::from_secs(backoff_secs));
                host.ewma_ms = (host.ewma_ms + 400.0).min(10_000.0);
            }
        }
    }

    /// Returns a cloned snapshot of all host metrics.
    pub fn snapshot(&self) -> Vec<HostMetrics> {
        self.hosts
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Replaces the host list while preserving metrics for hosts that stay in the pool.
    pub fn replace_hosts(&self, new_base_urls: Vec<String>) -> bool {
        let mut cleaned = Vec::new();
        for raw in new_base_urls {
            let trimmed = raw.trim().trim_end_matches('/').to_owned();
            if !trimmed.is_empty() && !cleaned.contains(&trimmed) {
                cleaned.push(trimmed);
            }
        }
        if cleaned.is_empty() {
            return false;
        }
        let mut guard = self.hosts.lock().unwrap_or_else(PoisonError::into_inner);
        let next = cleaned
            .into_iter()
            .enumerate()
            .map(|(idx, url)| {
                guard
                    .iter()
                    .find(|existing| existing.base_url == url)
                    .cloned()
                    .unwrap_or(HostMetrics {
                        base_url: url,
                        ewma_ms: 220.0 + (idx as f64) * 20.0,
                        consecutive_failures: 0,
                        cooldown_until: None,
                        successes: 0,
                        failures: 0,
                    })
            })
            .collect();
        *guard = next;
        true
    }

    /// Executes `make_req` with hedged failover across the top-2 healthy hosts, then
    /// sequential failover across any remaining mirrors.
    pub async fn execute_hedged<T, E, F, Fut>(&self, make_req: F) -> Result<T, E>
    where
        F: Fn(String) -> Fut,
        Fut: Future<Output = Result<T, (E, bool)>>,
        E: From<CoreError>,
    {
        let candidates = self.ranked_hosts();
        if candidates.is_empty() {
            return Err(E::from(CoreError::unavailable("Host pool is empty.")));
        }

        let (tried_count, mut last_err) = if candidates.len() >= 2 {
            match self
                .race_top_two(candidates[0].clone(), candidates[1].clone(), &make_req)
                .await
            {
                HedgeOutcome::Ok(val) => return Ok(val),
                HedgeOutcome::Abort(err) => return Err(err),
                HedgeOutcome::Continue { tried, last_err } => (tried, last_err),
            }
        } else {
            (0, None)
        };

        for (idx, url) in candidates.into_iter().skip(tried_count) {
            let started = Instant::now();
            match make_req(url).await {
                Ok(val) => {
                    self.record_success(idx, started.elapsed());
                    return Ok(val);
                }
                Err((err, retryable)) => {
                    self.record_failure(idx, retryable);
                    last_err = Some(err);
                    if !retryable {
                        break;
                    }
                }
            }
        }

        match last_err {
            Some(err) => Err(err),
            None => Err(E::from(CoreError::unavailable(
                "All hosts in pool failed without an error response.",
            ))),
        }
    }

    async fn race_top_two<T, E, F, Fut>(
        &self,
        primary: (usize, String),
        secondary: (usize, String),
        make_req: &F,
    ) -> HedgeOutcome<T, E>
    where
        F: Fn(String) -> Fut,
        Fut: Future<Output = Result<T, (E, bool)>>,
    {
        let (idx0, url0) = primary;
        let t0 = Instant::now();
        let fut0 = Box::pin(make_req(url0));
        tokio::pin!(fut0);

        tokio::select! {
            res0 = &mut fut0 => {
                return match res0 {
                    Ok(val) => {
                        self.record_success(idx0, t0.elapsed());
                        HedgeOutcome::Ok(val)
                    }
                    Err((err, retryable)) => {
                        self.record_failure(idx0, retryable);
                        if retryable {
                            HedgeOutcome::Continue { tried: 1, last_err: Some(err) }
                        } else {
                            HedgeOutcome::Abort(err)
                        }
                    }
                };
            }
            () = tokio::time::sleep(self.hedge_delay) => {}
        }

        self.await_both_hedged(idx0, t0, fut0, secondary, make_req)
            .await
    }

    async fn await_both_hedged<T, E, F, Fut>(
        &self,
        idx0: usize,
        t0: Instant,
        mut fut0: std::pin::Pin<&mut std::pin::Pin<Box<Fut>>>,
        secondary: (usize, String),
        make_req: &F,
    ) -> HedgeOutcome<T, E>
    where
        F: Fn(String) -> Fut,
        Fut: Future<Output = Result<T, (E, bool)>>,
    {
        let (idx1, url1) = secondary;
        let t1 = Instant::now();
        let fut1 = Box::pin(make_req(url1));
        tokio::pin!(fut1);

        let mut res0_done = false;
        let mut res1_done = false;
        let mut last_err = None;

        while !res0_done || !res1_done {
            tokio::select! {
                res0 = &mut fut0, if !res0_done => {
                    res0_done = true;
                    match res0 {
                        Ok(val) => {
                            self.record_success(idx0, t0.elapsed());
                            return HedgeOutcome::Ok(val);
                        }
                        Err((err, retryable)) => {
                            self.record_failure(idx0, retryable);
                            if !retryable { return HedgeOutcome::Abort(err); }
                            last_err = Some(err);
                        }
                    }
                }
                res1 = &mut fut1, if !res1_done => {
                    res1_done = true;
                    match res1 {
                        Ok(val) => {
                            self.record_success(idx1, t1.elapsed());
                            return HedgeOutcome::Ok(val);
                        }
                        Err((err, retryable)) => {
                            self.record_failure(idx1, retryable);
                            if !retryable { return HedgeOutcome::Abort(err); }
                            last_err = Some(err);
                        }
                    }
                }
            }
        }
        HedgeOutcome::Continue { tried: 2, last_err }
    }
}

enum HedgeOutcome<T, E> {
    Ok(T),
    Abort(E),
    Continue { tried: usize, last_err: Option<E> },
}

/// Returns `true` for HTTP statuses that warrant trying a mirror or cooling down a host.
pub fn is_retryable_status(status: u16) -> bool {
    matches!(status, 403 | 406 | 407 | 429 | 451 | 500 | 502 | 503 | 504)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn empty_pool_returns_unavailable_error() {
        let pool = HostPool::new(Vec::new(), 50);
        let res: Result<(), CoreError> = pool
            .execute_hedged(|_| async { Ok::<(), (CoreError, bool)>(()) })
            .await;
        assert!(res.is_err());
    }

    #[tokio::test]
    async fn ewma_ranking_and_exponential_backoff() {
        let pool = HostPool::new(
            vec!["https://a.test".to_owned(), "https://b.test".to_owned()],
            50,
        );
        pool.record_success(1, Duration::from_millis(20));
        pool.record_success(0, Duration::from_millis(400));
        let ranked = pool.ranked_hosts();
        assert_eq!(ranked[0].1, "https://b.test");

        pool.record_failure(1, true);
        let ranked_after = pool.ranked_hosts();
        assert_eq!(ranked_after[0].1, "https://a.test");
    }

    #[tokio::test]
    async fn hedged_race_uses_secondary_when_primary_stalls() {
        let pool = HostPool::new(
            vec![
                "https://slow.test".to_owned(),
                "https://fast.test".to_owned(),
            ],
            25,
        );
        let winner = pool
            .execute_hedged(|url| async move {
                if url.contains("slow") {
                    tokio::time::sleep(Duration::from_millis(250)).await;
                }
                Ok::<String, (CoreError, bool)>(url)
            })
            .await;
        assert_eq!(winner.ok().as_deref(), Some("https://fast.test"));
    }

    #[tokio::test]
    async fn non_retryable_error_aborts_immediately() {
        let pool = HostPool::new(
            vec!["https://one.test".to_owned(), "https://two.test".to_owned()],
            25,
        );
        let calls = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let calls_ref = std::sync::Arc::clone(&calls);
        let res: Result<(), CoreError> = pool
            .execute_hedged(|_| {
                let c = std::sync::Arc::clone(&calls_ref);
                async move {
                    c.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    Err((CoreError::invalid("bad request"), false))
                }
            })
            .await;
        assert!(res.is_err());
        assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 1);
    }
}
