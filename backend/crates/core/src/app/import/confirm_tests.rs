//! Tests of the pure decision function and the confirmer.

use crate::{
    domain::time::Timestamp,
    ports::{ImportStatus, LibraryKind},
    testing::{FakeClock, FakeLibraryManager},
};

use super::confirm::{decide, Decision, ImportConfirmer, PollInput, DEADLINE_MS, POLL_INTERVAL_MS};

fn at(ms: i64) -> Timestamp {
    Timestamp(ms)
}

fn pending_input(started_at: Timestamp, now: Timestamp) -> PollInput {
    PollInput {
        status: ImportStatus::Pending,
        started_at,
        now,
        attempts: 0,
    }
}

// ---- decide: Imported -------------------------------------------------------

#[test]
fn imported_is_confirmed_regardless_of_elapsed() {
    for ms in [0, DEADLINE_MS, DEADLINE_MS + 1] {
        let d = decide(&PollInput {
            status: ImportStatus::Imported,
            started_at: at(0),
            now: at(ms),
            attempts: 0,
        });
        assert_eq!(d, Decision::Confirmed, "ms={ms}");
    }
}

// ---- decide: Failed ---------------------------------------------------------

#[test]
fn rejected_carries_the_message_regardless_of_elapsed() {
    let d = decide(&PollInput {
        status: ImportStatus::Failed {
            message: "bad release".into(),
        },
        started_at: at(0),
        now: at(DEADLINE_MS + 1),
        attempts: 0,
    });
    assert_eq!(
        d,
        Decision::Rejected {
            message: "bad release".into()
        }
    );
}

// ---- decide: Pending — Continue paths ----------------------------------------

#[test]
fn pending_before_deadline_continues() {
    let d = decide(&pending_input(at(0), at(1_000)));
    if let Decision::Continue { next_poll_at } = d {
        assert_eq!(next_poll_at, at(1_000 + POLL_INTERVAL_MS));
    } else {
        panic!("expected Continue, got {d:?}");
    }
}

#[test]
fn pending_one_ms_before_deadline_continues() {
    assert_eq!(
        decide(&pending_input(at(0), at(DEADLINE_MS - 1))),
        Decision::Continue {
            next_poll_at: at(DEADLINE_MS)
        }
    );
}

#[test]
fn elapsed_measured_from_started_at() {
    let start = at(500_000);
    let now = at(500_000 + DEADLINE_MS - 1);
    assert!(matches!(
        decide(&pending_input(start, now)),
        Decision::Continue { .. }
    ));
}

// ---- decide: Pending — TimedOut paths ----------------------------------------

#[test]
fn pending_at_exact_deadline_times_out() {
    assert_eq!(
        decide(&pending_input(at(0), at(DEADLINE_MS))),
        Decision::TimedOut
    );
}

#[test]
fn pending_past_deadline_times_out() {
    assert_eq!(
        decide(&pending_input(at(0), at(DEADLINE_MS + 1))),
        Decision::TimedOut
    );
}

#[test]
fn restart_past_deadline_times_out_immediately() {
    // started_at is old; now is current — the timer does not reset on restart.
    let d = decide(&pending_input(at(0), at(DEADLINE_MS + 60_000)));
    assert_eq!(d, Decision::TimedOut);
}

#[test]
fn elapsed_at_exact_deadline_from_non_zero_start() {
    let start = at(500_000);
    assert_eq!(
        decide(&pending_input(start, at(500_000 + DEADLINE_MS))),
        Decision::TimedOut
    );
}

// ---- decide: attempts are independent ---------------------------------------

#[test]
fn decision_is_independent_of_attempts() {
    let d1 = PollInput {
        status: ImportStatus::Pending,
        started_at: at(0),
        now: at(1_000),
        attempts: 0,
    };
    let d2 = PollInput {
        attempts: 999,
        ..d1.clone()
    };
    assert_eq!(decide(&d1), decide(&d2));
}

// ---- ImportConfirmer --------------------------------------------------------

#[tokio::test]
async fn closed_hook_waits_for_timer_instead_of_busy_polling() {
    let clock = FakeClock::new(at(1_000));
    let (tx, mut rx) = super::confirm::hook_channel();
    drop(tx);
    let waiting = super::confirm::wait_until(at(1_100), &clock, Some(&mut rx));
    assert!(
        tokio::time::timeout(std::time::Duration::from_millis(20), waiting)
            .await
            .is_err()
    );
}

#[tokio::test]
async fn confirmer_returns_continue_and_increments_attempts() {
    let library = FakeLibraryManager::new(LibraryKind::Radarr);
    library.statuses.push(Ok(ImportStatus::Pending));
    let clock = FakeClock::new(at(1_000));
    let confirmer = ImportConfirmer::new(&library, &clock, at(0));
    let ticket = crate::ports::ImportTicket("t1".into());

    let (decision, attempts) = confirmer.poll_once(&ticket, 0).await;

    assert!(matches!(decision, Decision::Continue { .. }));
    assert_eq!(attempts, 1);
    assert_eq!(library.status_calls.count(), 1);
}

#[tokio::test]
async fn confirmer_treats_errors_as_pending() {
    use crate::domain::CoreError;
    let library = FakeLibraryManager::new(LibraryKind::Radarr);
    library.statuses.push(Err(CoreError::transient("timeout")));
    let clock = FakeClock::new(at(1_000));
    let confirmer = ImportConfirmer::new(&library, &clock, at(0));
    let ticket = crate::ports::ImportTicket("t1".into());

    let (decision, attempts) = confirmer.poll_once(&ticket, 5).await;

    assert!(matches!(decision, Decision::Continue { .. }));
    assert_eq!(attempts, 6);
}

#[tokio::test]
async fn confirmer_returns_confirmed() {
    let library = FakeLibraryManager::new(LibraryKind::Radarr);
    library.statuses.push(Ok(ImportStatus::Imported));
    let clock = FakeClock::new(at(1_000));
    let confirmer = ImportConfirmer::new(&library, &clock, at(0));
    let ticket = crate::ports::ImportTicket("t1".into());

    let (decision, _) = confirmer.poll_once(&ticket, 0).await;

    assert_eq!(decision, Decision::Confirmed);
}

#[tokio::test]
async fn confirmer_returns_rejected_with_message() {
    let library = FakeLibraryManager::new(LibraryKind::Radarr);
    library.statuses.push(Ok(ImportStatus::Failed {
        message: "bad file".into(),
    }));
    let clock = FakeClock::new(at(1_000));
    let confirmer = ImportConfirmer::new(&library, &clock, at(0));
    let ticket = crate::ports::ImportTicket("t1".into());

    let (decision, _) = confirmer.poll_once(&ticket, 0).await;

    assert_eq!(
        decision,
        Decision::Rejected {
            message: "bad file".into()
        }
    );
}

#[tokio::test]
async fn confirmer_times_out_past_deadline() {
    let library = FakeLibraryManager::new(LibraryKind::Radarr);
    library.statuses.push(Ok(ImportStatus::Pending));
    // Clock is already past the deadline.
    let clock = FakeClock::new(at(DEADLINE_MS + 1));
    let confirmer = ImportConfirmer::new(&library, &clock, at(0));
    let ticket = crate::ports::ImportTicket("t1".into());

    let (decision, _) = confirmer.poll_once(&ticket, 0).await;

    assert_eq!(decision, Decision::TimedOut);
}
