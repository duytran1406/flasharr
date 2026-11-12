//! Login throttling per client (`specs/settings-auth.md` R47; fixes R48).
//!
//! A client with [`MAX_FAILURES`] failed logins inside [`WINDOW`] is refused until
//! the window ends, even with the right password. The window starts at the first
//! failure and is not extended. A success clears the client's counter. Clients are
//! told apart by the key the HTTP layer derives from the socket address (or a
//! trusted proxy's `X-Forwarded-For`), so one client cannot lock out another.

use std::{
    collections::HashMap,
    sync::{Mutex, PoisonError},
    time::Duration,
};

use crate::domain::time::Timestamp;

use super::session::millis;

/// Failures inside the window that start throttling.
pub const MAX_FAILURES: u32 = 8;
/// Length of the window, from the first failure.
pub const WINDOW: Duration = Duration::from_secs(60);
/// Clients remembered at most; expired windows, then the oldest, are dropped beyond this.
const MAX_CLIENTS: usize = 10_000;

#[derive(Debug, Clone, Copy)]
struct Window {
    started: Timestamp,
    failures: u32,
}

impl Window {
    fn ends(self) -> Timestamp {
        self.started.plus_millis(millis(WINDOW))
    }
}

/// Failed-login counters in memory. Lost on restart, like the legacy ones.
#[derive(Debug, Default)]
pub struct LoginThrottle {
    clients: Mutex<HashMap<String, Window>>,
}

impl LoginThrottle {
    /// `Err(retry_after)` when the client is throttled now.
    pub fn check(&self, client: &str, now: Timestamp) -> Result<(), Duration> {
        let clients = self.clients.lock().unwrap_or_else(PoisonError::into_inner);
        match clients.get(client) {
            Some(window) if window.failures >= MAX_FAILURES && now < window.ends() => {
                let left = u64::try_from(window.ends().millis() - now.millis()).unwrap_or(0);
                Err(Duration::from_millis(left))
            }
            _ => Ok(()),
        }
    }

    /// Counts one failed login.
    pub fn record_failure(&self, client: &str, now: Timestamp) {
        let mut clients = self.clients.lock().unwrap_or_else(PoisonError::into_inner);
        if clients.len() >= MAX_CLIENTS && !clients.contains_key(client) {
            clients.retain(|_, window| now < window.ends());
            if clients.len() >= MAX_CLIENTS {
                let oldest = clients
                    .iter()
                    .min_by_key(|(_, window)| window.started)
                    .map(|(key, _)| key.clone());
                if let Some(oldest) = oldest {
                    clients.remove(&oldest);
                }
            }
        }
        let fresh = Window {
            started: now,
            failures: 0,
        };
        let window = clients.entry(client.to_owned()).or_insert(fresh);
        if now >= window.ends() {
            *window = fresh;
        }
        window.failures = window.failures.saturating_add(1);
    }

    /// Forgets the client's failures after a successful login.
    pub fn clear(&self, client: &str) {
        let mut clients = self.clients.lock().unwrap_or_else(PoisonError::into_inner);
        clients.remove(client);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eight_failures_throttle_that_client_only_until_the_window_ends() {
        let throttle = LoginThrottle::default();
        for n in 0..7 {
            throttle.record_failure("10.0.0.1", Timestamp(n * 1000));
            assert!(throttle.check("10.0.0.1", Timestamp(n * 1000)).is_ok());
        }
        throttle.record_failure("10.0.0.1", Timestamp(7000));
        assert_eq!(
            throttle.check("10.0.0.1", Timestamp(7000)),
            Err(Duration::from_millis(53_000))
        );
        assert!(throttle.check("10.0.0.2", Timestamp(7000)).is_ok());
        assert!(throttle.check("10.0.0.1", Timestamp(60_000)).is_ok());
    }

    #[test]
    fn the_window_is_not_extended_and_a_success_clears_it() {
        let throttle = LoginThrottle::default();
        for _ in 0..8 {
            throttle.record_failure("c", Timestamp(0));
        }
        throttle.record_failure("c", Timestamp(30_000));
        assert_eq!(
            throttle.check("c", Timestamp(30_000)),
            Err(Duration::from_millis(30_000))
        );
        throttle.clear("c");
        assert!(throttle.check("c", Timestamp(30_000)).is_ok());
    }

    #[test]
    fn failures_after_the_window_start_a_new_count() {
        let throttle = LoginThrottle::default();
        for _ in 0..7 {
            throttle.record_failure("c", Timestamp(0));
        }
        throttle.record_failure("c", Timestamp(61_000));
        assert!(throttle.check("c", Timestamp(61_000)).is_ok());
    }
}
