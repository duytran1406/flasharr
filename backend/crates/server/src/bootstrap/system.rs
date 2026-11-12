//! The real clock and id generator behind the core's `Clock` and `IdGenerator`.

use std::time::{SystemTime, UNIX_EPOCH};

use flasharr_core::{
    domain::Timestamp,
    ports::{Clock, IdGenerator},
};
use rand::RngCore;

/// The system clock.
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

/// Random 128-bit ids as 32 hex characters.
#[derive(Debug, Clone, Copy, Default)]
pub struct RandomIds;

impl IdGenerator for RandomIds {
    fn new_id(&self) -> String {
        let mut bytes = [0u8; 16];
        rand::thread_rng().fill_bytes(&mut bytes);
        bytes.iter().map(|byte| format!("{byte:02x}")).collect()
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn ids_are_32_hex_characters_and_distinct() {
        let ids: HashSet<String> = (0..1000).map(|_| RandomIds.new_id()).collect();
        assert_eq!(ids.len(), 1000);
        assert!(ids
            .iter()
            .all(|id| id.len() == 32 && id.chars().all(|c| c.is_ascii_hexdigit())));
    }

    #[test]
    fn the_clock_is_after_2025() {
        assert!(SystemClock.now().millis() > 1_735_689_600_000);
    }
}
