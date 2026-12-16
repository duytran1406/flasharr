//! Polite per-instance request pacing and exponential-backoff circuit breaking.
//!
//! Direct Torznab, Newznab, and plain-RSS trackers ban clients that burst
//! requests or retry aggressively during outages. [`TrackerPacer`] enforces two
//! invariants per configured feed instance:
//!
//! 1. **Inter-request spacing (`min_gap`)**: consecutive or concurrent calls
//!    reserve monotonically spaced time slots so requests never leave closer
//!    than `min_gap_ms` apart.
//! 2. **Circuit breaker (`paused_until`)**: HTTP `429`, `5xx`, Torznab
//!    rate-limit XML errors, and transport failures trip an exponential backoff
//!    window (`base_backoff * 2^(n-1)`, capped at `max_backoff`). Calls made
//!    while paused fail fast with [`CoreError::rate_limited`] without touching
//!    the network; once the pause elapses, a single recovery probe resets the
//!    breaker on success or doubles the pause on another failure.

use std::{
    sync::{Arc, Mutex, PoisonError},
    time::Duration,
};

use flasharr_core::domain::CoreError;
use tokio::time::Instant;

/// Default minimum spacing between two requests to the same feed (2 seconds).
pub const DEFAULT_MIN_GAP_MS: u64 = 2_000;

/// Upper bound accepted for `min_gap_ms` in settings (10 minutes).
pub const MAX_MIN_GAP_MS: u64 = 600_000;

/// Default initial circuit-breaker pause on the first `429` / `5xx` / connection failure.
pub const DEFAULT_BASE_BACKOFF: Duration = Duration::from_secs(5);

/// Maximum circuit-breaker pause ceiling (15 minutes).
pub const DEFAULT_MAX_BACKOFF: Duration = Duration::from_secs(15 * 60);

/// Maximum power-of-two shift applied to `base_backoff`.
const MAX_BACKOFF_SHIFT: u32 = 10;

/// Timing parameters for [`TrackerPacer`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PacingConfig {
    /// Minimum delay enforced between two outgoing HTTP requests.
    pub min_gap: Duration,
    /// Initial pause duration when the circuit breaker trips for the first time.
    pub base_backoff: Duration,
    /// Upper ceiling on exponential circuit-breaker pauses.
    pub max_backoff: Duration,
}

impl Default for PacingConfig {
    fn default() -> Self {
        Self::with_min_gap_ms(DEFAULT_MIN_GAP_MS)
    }
}

impl PacingConfig {
    /// Builds a configuration with `min_gap_ms` and production backoff defaults.
    pub fn with_min_gap_ms(min_gap_ms: u64) -> Self {
        Self {
            min_gap: Duration::from_millis(min_gap_ms),
            base_backoff: DEFAULT_BASE_BACKOFF,
            max_backoff: DEFAULT_MAX_BACKOFF,
        }
    }

    /// Builds a configuration with custom spacing and backoff windows.
    pub fn custom(min_gap: Duration, base_backoff: Duration, max_backoff: Duration) -> Self {
        let capped_max = max_backoff.max(base_backoff);
        Self {
            min_gap,
            base_backoff,
            max_backoff: capped_max,
        }
    }
}

#[derive(Debug, Default)]
struct PacerState {
    next_allowed_at: Option<Instant>,
    paused_until: Option<Instant>,
    consecutive_failures: u32,
}

#[derive(Debug)]
struct Inner {
    config: PacingConfig,
    state: Mutex<PacerState>,
}

/// Shared per-instance polite pacer and circuit breaker.
#[derive(Debug, Clone)]
pub struct TrackerPacer {
    inner: Arc<Inner>,
}

impl Default for TrackerPacer {
    fn default() -> Self {
        Self::new(PacingConfig::default())
    }
}

impl TrackerPacer {
    /// Creates a pacer with the supplied [`PacingConfig`].
    pub fn new(config: PacingConfig) -> Self {
        Self {
            inner: Arc::new(Inner {
                config,
                state: Mutex::new(PacerState::default()),
            }),
        }
    }

    /// Creates a pacer with `min_gap_ms` and default circuit-breaker backoffs.
    pub fn with_min_gap_ms(min_gap_ms: u64) -> Self {
        Self::new(PacingConfig::with_min_gap_ms(min_gap_ms))
    }

    /// Configured minimum inter-request spacing.
    pub fn min_gap(&self) -> Duration {
        self.inner.config.min_gap
    }

    /// Remaining pause duration if the circuit breaker is currently open.
    pub fn paused_remaining(&self) -> Option<Duration> {
        let now = Instant::now();
        let state = self.lock();
        state
            .paused_until
            .and_then(|until| (until > now).then(|| until.duration_since(now)))
    }

    /// Number of consecutive upstream failures recorded without a recovery.
    pub fn consecutive_failures(&self) -> u32 {
        self.lock().consecutive_failures
    }

    /// Checks the circuit breaker and awaits this call's polite pacing slot.
    ///
    /// Fails immediately with [`CoreError::rate_limited`] when `paused_until`
    /// is still in the future so upstream trackers are never hammered during a
    /// cooldown window.
    pub async fn acquire(&self) -> Result<(), CoreError> {
        let wait_until = {
            let now = Instant::now();
            let mut state = self.lock();
            if let Some(until) = state.paused_until {
                if until > now {
                    let remaining = until.duration_since(now);
                    return Err(CoreError::rate_limited(
                        remaining,
                        "Torznab: tracker paused by circuit breaker after upstream failure",
                    ));
                }
                state.paused_until = None;
            }
            let slot = state
                .next_allowed_at
                .filter(|next| *next > now)
                .unwrap_or(now);
            state.next_allowed_at = Some(slot + self.inner.config.min_gap);
            (slot > now).then_some(slot)
        };
        if let Some(slot) = wait_until {
            tokio::time::sleep_until(slot).await;
        }
        Ok(())
    }

    /// Resets consecutive failure count and clears any circuit-breaker pause.
    pub fn record_success(&self) {
        let mut state = self.lock();
        state.consecutive_failures = 0;
        state.paused_until = None;
    }

    /// Trips the circuit breaker on `429`, `5xx`, or transport failure and
    /// returns the computed pause duration.
    pub fn record_trip(&self, retry_after: Option<Duration>) -> Duration {
        let now = Instant::now();
        let mut state = self.lock();
        state.consecutive_failures = state.consecutive_failures.saturating_add(1);
        let shift = state
            .consecutive_failures
            .saturating_sub(1)
            .min(MAX_BACKOFF_SHIFT);
        let factor = 1u32 << shift;
        let exp = self
            .inner
            .config
            .base_backoff
            .saturating_mul(factor)
            .min(self.inner.config.max_backoff);
        let pause =
            retry_after.map_or(exp, |hint| hint.max(exp).min(self.inner.config.max_backoff));
        let until = now + pause;
        state.paused_until = Some(until);
        if state.next_allowed_at.is_none_or(|next| next < until) {
            state.next_allowed_at = Some(until);
        }
        pause
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, PacerState> {
        self.inner
            .state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use flasharr_core::domain::ErrorClass;

    #[tokio::test(start_paused = true)]
    async fn enforces_min_gap_spacing_across_calls() {
        let pacer = TrackerPacer::with_min_gap_ms(2_000);
        let start = Instant::now();

        pacer.acquire().await.unwrap();
        assert_eq!(start.elapsed(), Duration::ZERO);

        pacer.acquire().await.unwrap();
        assert_eq!(start.elapsed(), Duration::from_millis(2_000));

        pacer.acquire().await.unwrap();
        assert_eq!(start.elapsed(), Duration::from_millis(4_000));
    }

    #[tokio::test(start_paused = true)]
    async fn exponential_backoff_pauses_and_recovers_cleanly() {
        let pacer = TrackerPacer::new(PacingConfig::custom(
            Duration::from_millis(500),
            Duration::from_secs(2),
            Duration::from_secs(10),
        ));

        let first = pacer.record_trip(None);
        assert_eq!(first, Duration::from_secs(2));
        assert_eq!(pacer.consecutive_failures(), 1);
        assert!(pacer.paused_remaining().is_some());

        let blocked = pacer.acquire().await.unwrap_err();
        assert!(matches!(blocked.class(), ErrorClass::RateLimited { .. }));

        tokio::time::advance(Duration::from_secs(2)).await;
        assert!(pacer.paused_remaining().is_none());
        pacer.acquire().await.unwrap();

        // Failing again before record_success doubles the backoff to 4s, then 8s, capped at 10s.
        assert_eq!(pacer.record_trip(None), Duration::from_secs(4));
        assert_eq!(pacer.record_trip(None), Duration::from_secs(8));
        assert_eq!(pacer.record_trip(None), Duration::from_secs(10));

        tokio::time::advance(Duration::from_secs(10)).await;
        pacer.acquire().await.unwrap();
        pacer.record_success();
        assert_eq!(pacer.consecutive_failures(), 0);
        assert_eq!(pacer.record_trip(None), Duration::from_secs(2));
    }
}
