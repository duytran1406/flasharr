//! What the supervisor does when a step fails (ARCHITECTURE section 3, "Error
//! classes").
//!
//! The engine already retries each kind of network failure many times on its own
//! (`specs/acquisition.md` rule 27). What reaches the supervisor is an error that
//! survived that, so this layer is deliberately coarse: a few long waits, then
//! another way if the plan has one, then failure.

use std::time::Duration;

use crate::domain::ErrorClass;

/// How long and how often to wait before trying a failed step again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RetryPolicy {
    /// The wait before each retry after a transient failure; its length is the
    /// number of retries.
    pub transient_delays: Vec<Duration>,
    /// How many times to wait out a "slow down" before giving up.
    pub rate_limited_max: u32,
    /// The longest wait a "slow down" can ask for.
    pub rate_limited_cap: Duration,
}

impl Default for RetryPolicy {
    fn default() -> Self {
        Self {
            transient_delays: vec![
                Duration::from_secs(30),
                Duration::from_secs(120),
                Duration::from_secs(600),
            ],
            rate_limited_max: 10,
            rate_limited_cap: Duration::from_secs(3_600),
        }
    }
}

/// What to do about one failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reaction {
    /// Wait this long, then try the same step again.
    RetryAfter(Duration),
    /// Give up on this step and start the next one.
    NextStep,
    /// The acquisition fails.
    Fail,
}

/// Decides the reaction to an error of `class`, given how many times in a row
/// this step has already failed and whether the plan has another step.
pub fn react(class: &ErrorClass, attempts: u32, has_next: bool, policy: &RetryPolicy) -> Reaction {
    let exhausted = if has_next {
        Reaction::NextStep
    } else {
        Reaction::Fail
    };
    match class {
        ErrorClass::Transient => usize::try_from(attempts)
            .ok()
            .and_then(|index| policy.transient_delays.get(index))
            .map_or(exhausted, |delay| Reaction::RetryAfter(*delay)),
        ErrorClass::RateLimited { retry_after } if attempts < policy.rate_limited_max => {
            Reaction::RetryAfter(
                (*retry_after).clamp(Duration::from_secs(1), policy.rate_limited_cap),
            )
        }
        ErrorClass::RateLimited { .. } => exhausted,
        ErrorClass::Unavailable => exhausted,
        ErrorClass::Auth | ErrorClass::Invalid | ErrorClass::NotFound | ErrorClass::Permanent => {
            Reaction::Fail
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn policy() -> RetryPolicy {
        RetryPolicy {
            transient_delays: vec![Duration::from_secs(1), Duration::from_secs(2)],
            rate_limited_max: 2,
            rate_limited_cap: Duration::from_secs(60),
        }
    }

    #[test]
    fn transient_failures_wait_longer_each_time_then_give_up() {
        let class = ErrorClass::Transient;
        assert_eq!(
            react(&class, 0, false, &policy()),
            Reaction::RetryAfter(Duration::from_secs(1))
        );
        assert_eq!(
            react(&class, 1, false, &policy()),
            Reaction::RetryAfter(Duration::from_secs(2))
        );
        assert_eq!(react(&class, 2, false, &policy()), Reaction::Fail);
        assert_eq!(react(&class, 2, true, &policy()), Reaction::NextStep);
    }

    #[test]
    fn a_rate_limit_waits_as_asked_within_bounds() {
        let ask = |secs| ErrorClass::RateLimited {
            retry_after: Duration::from_secs(secs),
        };
        assert_eq!(
            react(&ask(15), 0, false, &policy()),
            Reaction::RetryAfter(Duration::from_secs(15))
        );
        assert_eq!(
            react(&ask(0), 0, false, &policy()),
            Reaction::RetryAfter(Duration::from_secs(1))
        );
        assert_eq!(
            react(&ask(86_400), 0, false, &policy()),
            Reaction::RetryAfter(Duration::from_secs(60))
        );
        assert_eq!(react(&ask(15), 2, false, &policy()), Reaction::Fail);
        assert_eq!(react(&ask(15), 2, true, &policy()), Reaction::NextStep);
    }

    #[test]
    fn unavailable_moves_on_when_it_can_and_fails_otherwise() {
        assert_eq!(
            react(&ErrorClass::Unavailable, 0, true, &policy()),
            Reaction::NextStep
        );
        assert_eq!(
            react(&ErrorClass::Unavailable, 0, false, &policy()),
            Reaction::Fail
        );
    }

    #[test]
    fn credentials_and_bad_requests_fail_even_when_another_step_exists() {
        for class in [
            ErrorClass::Auth,
            ErrorClass::Invalid,
            ErrorClass::NotFound,
            ErrorClass::Permanent,
        ] {
            assert_eq!(
                react(&class, 0, true, &policy()),
                Reaction::Fail,
                "{class:?}"
            );
        }
    }
}
