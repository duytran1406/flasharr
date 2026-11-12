//! A settable clock and predictable ids.

use std::{
    sync::{
        atomic::{AtomicU64, Ordering},
        Mutex,
    },
    time::Duration,
};

use crate::{
    domain::time::Timestamp,
    ports::{Clock, IdGenerator},
};

use super::script::lock;

/// A clock that moves only when told to.
pub struct FakeClock {
    now: Mutex<Timestamp>,
}

impl FakeClock {
    pub fn new(start: Timestamp) -> Self {
        Self {
            now: Mutex::new(start),
        }
    }

    pub fn set(&self, at: Timestamp) {
        *lock(&self.now) = at;
    }

    /// Moves the clock forward, saturating at the largest timestamp.
    pub fn advance(&self, by: Duration) {
        let millis = i64::try_from(by.as_millis()).unwrap_or(i64::MAX);
        let mut now = lock(&self.now);
        *now = now.plus_millis(millis);
    }
}

impl Clock for FakeClock {
    fn now(&self) -> Timestamp {
        *lock(&self.now)
    }
}

/// Ids `<prefix>1`, `<prefix>2`, and so on.
pub struct SequentialIds {
    prefix: String,
    issued: AtomicU64,
}

impl SequentialIds {
    pub fn new(prefix: impl Into<String>) -> Self {
        Self {
            prefix: prefix.into(),
            issued: AtomicU64::new(0),
        }
    }
}

impl IdGenerator for SequentialIds {
    fn new_id(&self) -> String {
        let number = self.issued.fetch_add(1, Ordering::SeqCst).saturating_add(1);
        format!("{}{number}", self.prefix)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clock_is_set_and_advanced_explicitly() {
        let clock = FakeClock::new(Timestamp(1_000));
        assert_eq!(clock.now(), Timestamp(1_000));
        clock.advance(Duration::from_secs(2));
        assert_eq!(clock.now(), Timestamp(3_000));
        clock.set(Timestamp(50));
        assert_eq!(clock.now(), Timestamp(50));
        clock.set(Timestamp(i64::MAX - 1));
        clock.advance(Duration::from_secs(10));
        assert_eq!(clock.now(), Timestamp(i64::MAX));
    }

    #[test]
    fn ids_count_up_from_one() {
        let ids = SequentialIds::new("acq-");
        assert_eq!(
            [ids.new_id(), ids.new_id()],
            ["acq-1".to_owned(), "acq-2".to_owned()]
        );
    }
}
