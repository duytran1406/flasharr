//! The real clock.

use std::time::{SystemTime, UNIX_EPOCH};

use flasharr_core::{domain::Timestamp, ports::Clock};

/// The system clock, in milliseconds since the Unix epoch.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> Timestamp {
        let millis = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |elapsed| {
                i64::try_from(elapsed.as_millis()).unwrap_or(i64::MAX)
            });
        Timestamp(millis)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_system_clock_is_after_2026() {
        assert!(SystemClock.now().millis() > 1_767_225_600_000);
    }
}
