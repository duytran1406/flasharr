//! Per-provider and per-host circuit breakers and rolling latency telemetry.
//!
//! - Trips immediately on HTTP `401`, `403`, or `429`.
//! - Trips after 2 consecutive timeout, `5xx`, or other transport failures.
//! - Clean `404` and empty catalog misses never trip the breaker.
//! - Uses `RwLock` with poisoned-lock recovery (no `unwrap`/`expect`/`panic`).

use std::{
    collections::{HashMap, VecDeque},
    sync::{Arc, OnceLock, PoisonError, RwLock},
    time::{Duration, Instant},
};

use serde::{Deserialize, Serialize};

/// Rolling latency window size per provider.
const LATENCY_WINDOW: usize = 256;
/// Consecutive retryable/server failures required to open a breaker.
const CONSECUTIVE_FAILURE_THRESHOLD: u32 = 2;
/// Default cooldown window once a breaker opens.
pub const DEFAULT_COOLDOWN_SECS: u64 = 60;

#[derive(Debug, Default)]
struct ProviderBreakerState {
    requests: u64,
    hits: u64,
    misses: u64,
    http403: u64,
    http502: u64,
    timeouts: u64,
    other_errors: u64,
    consecutive_failures: u32,
    cooldown_until: Option<Instant>,
    latencies_ms: VecDeque<u64>,
}

#[derive(Debug, Default)]
struct HostBreakerState {
    requests: u64,
    http403: u64,
    http502: u64,
    other_errors: u64,
    consecutive_failures: u32,
    cooldown_until: Option<Instant>,
}

/// Snapshot of one provider's circuit breaker and latency metrics.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProviderTelemetrySnapshot {
    pub provider: String,
    pub requests: u64,
    pub hits: u64,
    pub misses: u64,
    pub hit_rate: f64,
    pub p50_ms: u64,
    pub p95_ms: u64,
    pub http403: u64,
    pub http502: u64,
    pub timeouts: u64,
    pub other_errors: u64,
    pub cooling: bool,
    pub cooldown_remaining_secs: u64,
}

/// Snapshot of one upstream host's circuit breaker metrics.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostTelemetrySnapshot {
    pub host: String,
    pub requests: u64,
    pub http403: u64,
    pub http502: u64,
    pub other_errors: u64,
    pub cooling: bool,
    pub cooldown_remaining_secs: u64,
}

/// Thread-safe registry tracking provider and upstream host health.
pub struct ProviderTelemetryRegistry {
    providers: RwLock<HashMap<String, ProviderBreakerState>>,
    hosts: RwLock<HashMap<String, HostBreakerState>>,
    cooldown: Duration,
}

impl ProviderTelemetryRegistry {
    /// Creates a new registry with the specified cooldown duration in seconds.
    pub fn new(cooldown_secs: u64) -> Self {
        Self {
            providers: RwLock::new(HashMap::new()),
            hosts: RwLock::new(HashMap::new()),
            cooldown: Duration::from_secs(cooldown_secs.max(1)),
        }
    }

    /// Returns the process-wide shared telemetry registry.
    pub fn global() -> Arc<Self> {
        static GLOBAL: OnceLock<Arc<ProviderTelemetryRegistry>> = OnceLock::new();
        Arc::clone(GLOBAL.get_or_init(|| Arc::new(Self::new(DEFAULT_COOLDOWN_SECS))))
    }

    /// Returns the configured cooldown duration.
    pub fn cooldown_duration(&self) -> Duration {
        self.cooldown
    }

    /// Returns `true` when `provider` is currently in circuit-breaker cooldown.
    pub fn is_provider_cooling(&self, provider: &str) -> bool {
        let now = Instant::now();
        let guard = self
            .providers
            .read()
            .unwrap_or_else(PoisonError::into_inner);
        guard
            .get(provider)
            .is_some_and(|st| st.cooldown_until.is_some_and(|until| until > now))
    }

    /// Returns `true` when `host` is currently in circuit-breaker cooldown.
    pub fn is_host_cooling(&self, host: &str) -> bool {
        let key = host.to_ascii_lowercase();
        let now = Instant::now();
        let guard = self.hosts.read().unwrap_or_else(PoisonError::into_inner);
        guard
            .get(&key)
            .is_some_and(|st| st.cooldown_until.is_some_and(|until| until > now))
    }

    /// Records the outcome of a single provider call.
    pub fn record_provider_outcome(
        &self,
        provider: &str,
        latency_ms: u64,
        hits: usize,
        http_status_err: Option<u16>,
        is_timeout: bool,
        is_other_err: bool,
    ) {
        let mut guard = self
            .providers
            .write()
            .unwrap_or_else(PoisonError::into_inner);
        let st = guard.entry(provider.to_owned()).or_default();
        st.requests = st.requests.saturating_add(1);
        record_latency(&mut st.latencies_ms, latency_ms);

        if hits > 0 {
            st.hits = st.hits.saturating_add(1);
            st.consecutive_failures = 0;
            st.cooldown_until = None;
            return;
        }

        st.misses = st.misses.saturating_add(1);
        apply_failure(st, http_status_err, is_timeout, is_other_err, self.cooldown);
    }

    /// Records an HTTP status returned by an upstream host.
    pub fn record_host_status(&self, host: &str, status: u16) {
        let key = host.to_ascii_lowercase();
        let mut guard = self.hosts.write().unwrap_or_else(PoisonError::into_inner);
        let st = guard.entry(key).or_default();
        st.requests = st.requests.saturating_add(1);
        if (200..400).contains(&status) || status == 404 {
            st.consecutive_failures = 0;
            st.cooldown_until = None;
            return;
        }
        match status {
            403 => st.http403 = st.http403.saturating_add(1),
            502 => st.http502 = st.http502.saturating_add(1),
            _ => st.other_errors = st.other_errors.saturating_add(1),
        }
        if (400..600).contains(&status) {
            st.consecutive_failures = st.consecutive_failures.saturating_add(1);
            if matches!(status, 401 | 403 | 429)
                || st.consecutive_failures >= CONSECUTIVE_FAILURE_THRESHOLD
            {
                st.cooldown_until = Some(Instant::now() + self.cooldown);
            }
        }
    }

    /// Returns a sorted snapshot of all tracked providers.
    pub fn snapshot_providers(&self) -> Vec<ProviderTelemetrySnapshot> {
        let now = Instant::now();
        let guard = self
            .providers
            .read()
            .unwrap_or_else(PoisonError::into_inner);
        let mut out: Vec<ProviderTelemetrySnapshot> = guard
            .iter()
            .map(|(name, st)| build_provider_snapshot(name, st, now))
            .collect();
        out.sort_by(|a, b| a.provider.cmp(&b.provider));
        out
    }

    /// Returns a sorted snapshot of all tracked upstream hosts.
    pub fn snapshot_hosts(&self) -> Vec<HostTelemetrySnapshot> {
        let now = Instant::now();
        let guard = self.hosts.read().unwrap_or_else(PoisonError::into_inner);
        let mut out: Vec<HostTelemetrySnapshot> = guard
            .iter()
            .map(|(host, st)| build_host_snapshot(host, st, now))
            .collect();
        out.sort_by(|a, b| a.host.cmp(&b.host));
        out
    }
}

fn record_latency(window: &mut VecDeque<u64>, latency_ms: u64) {
    if window.len() >= LATENCY_WINDOW {
        window.pop_front();
    }
    window.push_back(latency_ms);
}

fn apply_failure(
    st: &mut ProviderBreakerState,
    http_status_err: Option<u16>,
    is_timeout: bool,
    is_other_err: bool,
    cooldown: Duration,
) {
    if is_timeout {
        st.timeouts = st.timeouts.saturating_add(1);
        st.consecutive_failures = st.consecutive_failures.saturating_add(1);
        if st.consecutive_failures >= CONSECUTIVE_FAILURE_THRESHOLD {
            st.cooldown_until = Some(Instant::now() + cooldown);
        }
        return;
    }
    if let Some(code) = http_status_err {
        match code {
            403 => st.http403 = st.http403.saturating_add(1),
            502 => st.http502 = st.http502.saturating_add(1),
            404 => {
                // Clean catalog miss does not trip the circuit breaker.
                st.consecutive_failures = 0;
                return;
            }
            _ => st.other_errors = st.other_errors.saturating_add(1),
        }
        if (400..600).contains(&code) {
            st.consecutive_failures = st.consecutive_failures.saturating_add(1);
            if matches!(code, 401 | 403 | 429)
                || st.consecutive_failures >= CONSECUTIVE_FAILURE_THRESHOLD
            {
                st.cooldown_until = Some(Instant::now() + cooldown);
            }
        }
        return;
    }
    if is_other_err {
        st.other_errors = st.other_errors.saturating_add(1);
        st.consecutive_failures = st.consecutive_failures.saturating_add(1);
        if st.consecutive_failures >= CONSECUTIVE_FAILURE_THRESHOLD {
            st.cooldown_until = Some(Instant::now() + cooldown);
        }
        return;
    }
    st.consecutive_failures = 0;
}

fn build_provider_snapshot(
    name: &str,
    st: &ProviderBreakerState,
    now: Instant,
) -> ProviderTelemetrySnapshot {
    let hit_rate = if st.requests > 0 {
        ((st.hits as f64 / st.requests as f64) * 10_000.0).round() / 10_000.0
    } else {
        0.0
    };
    let (p50_ms, p95_ms) = compute_percentiles(&st.latencies_ms);
    let (cooling, cooldown_remaining_secs) = cooldown_state(st.cooldown_until, now);
    ProviderTelemetrySnapshot {
        provider: name.to_owned(),
        requests: st.requests,
        hits: st.hits,
        misses: st.misses,
        hit_rate,
        p50_ms,
        p95_ms,
        http403: st.http403,
        http502: st.http502,
        timeouts: st.timeouts,
        other_errors: st.other_errors,
        cooling,
        cooldown_remaining_secs,
    }
}

fn build_host_snapshot(host: &str, st: &HostBreakerState, now: Instant) -> HostTelemetrySnapshot {
    let (cooling, cooldown_remaining_secs) = cooldown_state(st.cooldown_until, now);
    HostTelemetrySnapshot {
        host: host.to_owned(),
        requests: st.requests,
        http403: st.http403,
        http502: st.http502,
        other_errors: st.other_errors,
        cooling,
        cooldown_remaining_secs,
    }
}

fn cooldown_state(until: Option<Instant>, now: Instant) -> (bool, u64) {
    match until {
        Some(ts) if ts > now => (true, ts.duration_since(now).as_secs()),
        _ => (false, 0),
    }
}

fn compute_percentiles(samples: &VecDeque<u64>) -> (u64, u64) {
    if samples.is_empty() {
        return (0, 0);
    }
    let mut sorted: Vec<u64> = samples.iter().copied().collect();
    sorted.sort_unstable();
    let len = sorted.len();
    let p50 = sorted[(len - 1) / 2];
    let p95_idx = ((len.saturating_mul(95)).div_ceil(100)).saturating_sub(1);
    let p95 = sorted[p95_idx.min(len - 1)];
    (p50, p95)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trips_immediately_on_auth_or_rate_limit() {
        for status in [401u16, 403, 429] {
            let reg = ProviderTelemetryRegistry::new(60);
            reg.record_provider_outcome("torbox", 120, 0, Some(status), false, false);
            assert!(reg.is_provider_cooling("torbox"), "status {status}");
        }
    }

    #[test]
    fn clean_404_and_empty_miss_do_not_trip() {
        let reg = ProviderTelemetryRegistry::new(60);
        for _ in 0..5 {
            reg.record_provider_outcome("stremio", 50, 0, Some(404), false, false);
            reg.record_provider_outcome("stremio", 40, 0, None, false, false);
        }
        assert!(!reg.is_provider_cooling("stremio"));
        let snap = reg.snapshot_providers();
        assert_eq!(snap.len(), 1);
        assert_eq!(snap[0].misses, 10);
        assert_eq!(snap[0].http403, 0);
    }

    #[test]
    fn two_consecutive_timeouts_or_5xx_trip_and_hit_resets() {
        let reg = ProviderTelemetryRegistry::new(60);
        reg.record_provider_outcome("nyaa", 500, 0, Some(502), false, false);
        assert!(!reg.is_provider_cooling("nyaa"));
        reg.record_provider_outcome("nyaa", 50, 3, None, false, false);
        assert!(!reg.is_provider_cooling("nyaa"));

        reg.record_provider_outcome("nyaa", 1500, 0, None, true, false);
        assert!(!reg.is_provider_cooling("nyaa"));
        reg.record_provider_outcome("nyaa", 1600, 0, Some(503), false, false);
        assert!(reg.is_provider_cooling("nyaa"));
    }

    #[test]
    fn percentiles_and_host_breaker_work() {
        let reg = ProviderTelemetryRegistry::new(30);
        for ms in [10u64, 20, 30, 40, 100] {
            reg.record_provider_outcome("yts", ms, 1, None, false, false);
        }
        let snaps = reg.snapshot_providers();
        assert_eq!(snaps[0].p50_ms, 30);
        assert_eq!(snaps[0].p95_ms, 100);
        assert!((snaps[0].hit_rate - 1.0).abs() < f64::EPSILON);

        reg.record_host_status("Tracker.Example", 429);
        assert!(reg.is_host_cooling("tracker.example"));
    }
}
