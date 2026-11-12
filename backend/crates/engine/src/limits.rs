//! The total speed limit, shared by every running download.
//!
//! The concurrency limit lives in the scheduler (`client.rs`), which owns the
//! set of running jobs and can therefore enforce a lower limit exactly.

use std::{
    sync::Mutex,
    time::{Duration, Instant},
};

/// A token bucket over all downloads. A rate of 0 means unlimited.
#[derive(Debug)]
pub struct SpeedLimiter {
    state: Mutex<Bucket>,
}

#[derive(Debug, Clone, Copy)]
struct Bucket {
    bytes_per_sec: u64,
    available: f64,
    refilled_at: Instant,
}

impl Default for SpeedLimiter {
    fn default() -> Self {
        Self::new(0)
    }
}

impl SpeedLimiter {
    /// A limiter allowing `bytes_per_sec`, or no limit for 0.
    pub fn new(bytes_per_sec: u64) -> Self {
        Self {
            state: Mutex::new(Bucket {
                bytes_per_sec,
                available: 0.0,
                refilled_at: Instant::now(),
            }),
        }
    }

    /// Changes the rate. Applies to the next chunk of every download.
    pub fn set_rate(&self, bytes_per_sec: u64) {
        let mut bucket = self.lock();
        bucket.bytes_per_sec = bytes_per_sec;
        bucket.available = bucket.available.min(bytes_per_sec as f64);
    }

    /// Waits until `bytes` may be written.
    pub async fn take(&self, bytes: u64) {
        let wait = {
            let mut bucket = self.lock();
            take_from(&mut bucket, bytes, Instant::now())
        };
        if !wait.is_zero() {
            tokio::time::sleep(wait).await;
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Bucket> {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

/// Takes `bytes` from the bucket and returns how long to wait before writing
/// them. The bucket may go negative; the debt is the wait.
fn take_from(bucket: &mut Bucket, bytes: u64, now: Instant) -> Duration {
    if bucket.bytes_per_sec == 0 {
        return Duration::ZERO;
    }
    let rate = bucket.bytes_per_sec as f64;
    let elapsed = now
        .saturating_duration_since(bucket.refilled_at)
        .as_secs_f64();
    // At most one second of burst.
    bucket.available = (bucket.available + elapsed * rate).min(rate);
    bucket.refilled_at = now;
    bucket.available -= bytes as f64;
    if bucket.available >= 0.0 {
        Duration::ZERO
    } else {
        Duration::from_secs_f64(-bucket.available / rate)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bucket(rate: u64, now: Instant) -> Bucket {
        Bucket {
            bytes_per_sec: rate,
            available: 0.0,
            refilled_at: now,
        }
    }

    #[test]
    fn unlimited_never_waits() {
        let now = Instant::now();
        let mut b = bucket(0, now);
        assert_eq!(take_from(&mut b, u64::MAX, now), Duration::ZERO);
    }

    #[test]
    fn writing_faster_than_the_rate_waits_for_the_difference() {
        let start = Instant::now();
        let mut b = bucket(1000, start);
        // One second later 1000 bytes are available; 3000 more need 2 s.
        let wait = take_from(&mut b, 4000, start + Duration::from_secs(1));
        assert_eq!(wait, Duration::from_secs(3));
    }

    #[test]
    fn idle_time_gives_at_most_one_second_of_burst() {
        let start = Instant::now();
        let mut b = bucket(1000, start);
        let wait = take_from(&mut b, 1000, start + Duration::from_secs(60));
        assert_eq!(wait, Duration::ZERO);
        let wait = take_from(&mut b, 500, start + Duration::from_secs(60));
        assert_eq!(wait, Duration::from_millis(500));
    }
}
