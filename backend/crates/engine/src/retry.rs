//! What to do after a failed transfer attempt.
//!
//! The legacy engine classified errors by searching their text for words such as
//! "resolve" (`specs/acquisition.md` rules 27 and 29). Here failures are typed:
//! an HTTP status, a kind of network error, or a local file error. The numbers
//! (attempts and delays) are the legacy policy of rule 27, capped at 60 s
//! (rule 30). Counters are kept per kind of failure and reset whenever bytes
//! arrive between two failures (rule 31, bug B-ACQ-15).

use std::{collections::HashMap, io, path::PathBuf, time::Duration};

use flasharr_core::domain::{CoreError, ErrorClass};

/// The longest wait between two attempts (rule 30: `retry.max_delay_ms`).
pub const MAX_DELAY: Duration = Duration::from_secs(60);

/// Why one transfer attempt failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    /// The server answered with an unexpected status.
    Status {
        code: u16,
        retry_after: Option<Duration>,
    },
    /// Connecting or the request as a whole took too long.
    Timeout,
    /// The connection stayed open but no data arrived within the idle timeout.
    Idle,
    /// The body stopped early or broke mid-stream.
    BodyInterrupted,
    ConnectionReset,
    ConnectionRefused,
    /// Any other failure to connect, such as a name that does not resolve.
    Connect,
    /// `416` for a partial file whose size is not the expected one.
    RangeNotSatisfiable,
    /// The finished file does not have the size the provider announced.
    SizeMismatch {
        expected: u64,
        actual: u64,
    },
    /// The finished file is not what it should be, for example an HTML page.
    BadContent {
        reason: String,
    },
    /// Reading or writing a local file failed.
    Local {
        kind: io::ErrorKind,
        path: PathBuf,
        action: &'static str,
    },
    /// The resolver could not give a fresh link.
    Refresh(CoreError),
    /// A link must be refreshed but the job names no resolver.
    NoResolver,
    /// The job asks to write outside its folder.
    InvalidPath(String),
    /// The sidecar segment record disagrees with reality (corrupt, or the
    /// server no longer matches); the file restarts from byte 0.
    StaleSegments {
        reason: String,
    },
    /// The job was paused, removed or pre-empted.
    Cancelled,
}

/// Kinds of failure counted separately.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    Refresh,
    Status(u16),
    Timeout,
    Body,
    Reset,
    Refused,
    Connect,
    Range,
    ResolverError,
    SegmentStale,
}

/// What the runner does next.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// Try the same link again after `delay`, at most `max` times for this kind.
    Retry {
        kind: Kind,
        max: u32,
        delay: Duration,
    },
    /// Ask the resolver for a fresh link after `delay`, at most `max` times.
    Refresh { max: u32, delay: Duration },
    /// Give up with this error.
    Fail(CoreError),
}

const fn retry(kind: Kind, max: u32, delay_secs: u64) -> Action {
    Action::Retry {
        kind,
        max,
        delay: Duration::from_secs(delay_secs),
    }
}

/// The policy for one failure (`specs/acquisition.md` rule 27).
pub fn action_for(failure: &Failure) -> Action {
    match failure {
        Failure::Status { code, retry_after } => status_action(*code, *retry_after),
        Failure::Timeout | Failure::Idle => retry(Kind::Timeout, 20, 5),
        Failure::BodyInterrupted => retry(Kind::Body, 10, 3),
        Failure::ConnectionReset => retry(Kind::Reset, 10, 3),
        Failure::ConnectionRefused => retry(Kind::Refused, 5, 10),
        Failure::Connect => retry(Kind::Connect, 5, 10),
        Failure::RangeNotSatisfiable => retry(Kind::Range, 3, 3),
        Failure::SizeMismatch { expected, actual } => Action::Fail(CoreError::permanent(format!(
            "The downloaded file has {actual} bytes; the provider announced {expected}."
        ))),
        Failure::BadContent { reason } => Action::Fail(CoreError::permanent(reason.clone())),
        Failure::Local { kind, path, action } => Action::Fail(local_error(*kind, path, action)),
        Failure::Refresh(error) => refresh_error_action(error),
        Failure::NoResolver => Action::Fail(CoreError::unavailable(
            "The link stopped working and no provider is known to renew it.",
        )),
        Failure::InvalidPath(message) => Action::Fail(CoreError::invalid(message.clone())),
        // The restart itself is the recovery: not a reason to fail the file.
        Failure::StaleSegments { .. } => retry(Kind::SegmentStale, 3, 1),
        Failure::Cancelled => Action::Fail(CoreError::permanent("The download was stopped.")),
    }
}

fn status_action(code: u16, retry_after: Option<Duration>) -> Action {
    match code {
        200..=299 => retry(Kind::Status(code), 1, 1),
        300..=399 => retry(Kind::Status(code), 3, 2),
        400 => Action::Fail(CoreError::invalid(
            "The host rejected the request (HTTP 400).",
        )),
        402 => Action::Fail(CoreError::auth("The host asks for payment (HTTP 402).")),
        // Expired or revoked links: the legacy rule for Fshare (401 with a
        // token, 403, 404 without "file", 410) generalised to "ask the
        // provider", which knows whether the account or the file is the cause.
        401 | 403 | 404 | 410 => Action::Refresh {
            max: 3,
            delay: Duration::from_secs(3),
        },
        408 => retry(Kind::Status(code), 10, 5),
        429 => Action::Retry {
            kind: Kind::Status(429),
            max: 10,
            delay: retry_after
                .unwrap_or(Duration::from_secs(30))
                .min(MAX_DELAY),
        },
        451 => Action::Fail(CoreError::permanent(
            "The host refuses this file for legal reasons (HTTP 451).",
        )),
        500 => retry(Kind::Status(code), 5, 10),
        502 => retry(Kind::Status(code), 10, 5),
        503 => retry(Kind::Status(code), 10, 10),
        504 => retry(Kind::Status(code), 10, 15),
        501 | 505..=599 => retry(Kind::Status(code), 5, 10),
        _ => Action::Fail(CoreError::permanent(format!(
            "The host answered HTTP {code}."
        ))),
    }
}

fn refresh_error_action(error: &CoreError) -> Action {
    match error.class() {
        ErrorClass::Transient => retry(Kind::ResolverError, 3, 5),
        ErrorClass::RateLimited { retry_after } => Action::Retry {
            kind: Kind::ResolverError,
            max: 3,
            delay: (*retry_after).min(MAX_DELAY),
        },
        _ => Action::Fail(error.clone()),
    }
}

fn local_error(kind: io::ErrorKind, path: &std::path::Path, action: &str) -> CoreError {
    let folder = path.parent().unwrap_or(path).display();
    let reason = match kind {
        io::ErrorKind::PermissionDenied => "permission denied",
        io::ErrorKind::StorageFull => "the disk is full",
        io::ErrorKind::ReadOnlyFilesystem => "the file system is read-only",
        io::ErrorKind::NotFound => "the folder does not exist",
        _ => "a file system error",
    };
    CoreError::permanent(format!("Cannot {action} in {folder}: {reason}."))
}

/// Exhaustion error for ephemeral streams (`direct_stream` / HLS): downgrades
/// expired-link outcomes to `Transient` so the Acquisition supervisor backs off
/// and retries with a fresh re-materialization instead of failing permanently.
pub fn exhausted_for_stream(failure: &Failure) -> CoreError {
    match failure {
        Failure::Status {
            code: 401 | 403 | 404 | 410,
            ..
        } => CoreError::transient(
            "The stream link kept expiring; retrying later with a fresh source.",
        ),
        Failure::BadContent { .. } => CoreError::transient(
            "The stream host returned an error page instead of media; retrying later.",
        ),
        other => exhausted(other),
    }
}

/// Progressive backoff delay for ephemeral stream refresh attempts (0-indexed).
pub fn stream_refresh_delay(attempt_index: u32) -> Duration {
    const DELAYS: [u64; 5] = [3, 6, 12, 20, 30];
    let secs = DELAYS
        .get(attempt_index as usize)
        .copied()
        .unwrap_or(30);
    Duration::from_secs(secs)
}

/// The error to report when the attempts for a kind of failure run out.
pub fn exhausted(failure: &Failure) -> CoreError {
    match failure {
        Failure::Status {
            code: 429,
            retry_after,
        } => CoreError::rate_limited(
            retry_after.unwrap_or(Duration::from_secs(30)),
            "The host keeps asking to slow down (HTTP 429).",
        ),
        Failure::Status {
            code: 401 | 403, ..
        } => CoreError::auth("The host keeps refusing fresh links for this file."),
        Failure::Status {
            code: 404 | 410, ..
        } => CoreError::not_found("The file is no longer available on the host."),
        Failure::Status { code, .. } => {
            CoreError::transient(format!("The host keeps answering HTTP {code}."))
        }
        Failure::Refresh(error) => error.clone(),
        other => CoreError::transient(format!("The download keeps failing: {}.", describe(other))),
    }
}

/// A short description for messages and logs. Never contains a URL.
pub fn describe(failure: &Failure) -> String {
    match failure {
        Failure::Status { code, .. } => format!("HTTP {code}"),
        Failure::Timeout => "the connection timed out".to_owned(),
        Failure::Idle => "no data arrived for too long".to_owned(),
        Failure::BodyInterrupted => "the transfer was cut off".to_owned(),
        Failure::ConnectionReset => "the connection was reset".to_owned(),
        Failure::ConnectionRefused => "the connection was refused".to_owned(),
        Failure::Connect => "the host could not be reached".to_owned(),
        Failure::RangeNotSatisfiable => "the host refused to resume the partial file".to_owned(),
        Failure::SizeMismatch { .. } => "the file size is wrong".to_owned(),
        Failure::BadContent { reason } | Failure::InvalidPath(reason) => reason.clone(),
        Failure::Local { action, .. } => format!("cannot {action}"),
        Failure::Refresh(error) => error.message().to_owned(),
        Failure::NoResolver => "no provider can renew the link".to_owned(),
        Failure::StaleSegments { reason } => reason.clone(),
        Failure::Cancelled => "stopped".to_owned(),
    }
}

/// Attempts used per kind of failure, forgotten whenever bytes arrive.
#[derive(Debug, Default)]
pub struct Budget {
    used: HashMap<Kind, u32>,
}

impl Budget {
    /// Records one more attempt of `kind`. False when `max` is already used up.
    pub fn allow(&mut self, kind: Kind, max: u32) -> bool {
        let used = self.used.entry(kind).or_insert(0);
        if *used >= max {
            return false;
        }
        *used += 1;
        true
    }

    /// Forgets every count: the transfer made progress.
    pub fn reset(&mut self) {
        self.used.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fatal_disk_errors_are_permanent_and_connection_ones_are_not() {
        for kind in [
            io::ErrorKind::StorageFull,
            io::ErrorKind::ReadOnlyFilesystem,
        ] {
            let action = action_for(&Failure::Local {
                kind,
                path: "/dl".into(),
                action: "write the file",
            });
            assert!(
                matches!(action, Action::Fail(error) if error.class() == &ErrorClass::Permanent),
                "{kind:?}"
            );
        }
        // An ordinary I/O failure is a retry-worthy transient failure at the
        // action level? No: Local maps to Fail; only its class differs.
        let action = action_for(&Failure::Local {
            kind: io::ErrorKind::PermissionDenied,
            path: "/dl".into(),
            action: "write the file",
        });
        assert!(matches!(action, Action::Fail(_)));
    }

    fn status(code: u16) -> Failure {
        Failure::Status {
            code,
            retry_after: None,
        }
    }

    // Ported from the legacy classifier's six tests, with typed inputs in place
    // of error texts.

    #[test]
    fn classify_timeout() {
        assert_eq!(action_for(&Failure::Timeout), retry(Kind::Timeout, 20, 5));
        assert_eq!(action_for(&Failure::Idle), retry(Kind::Timeout, 20, 5));
    }

    #[test]
    fn classify_404_asks_for_a_fresh_link_then_reports_not_found() {
        assert!(matches!(
            action_for(&status(404)),
            Action::Refresh { max: 3, .. }
        ));
        assert_eq!(exhausted(&status(404)).class(), &ErrorClass::NotFound);
    }

    #[test]
    fn classify_403_expired() {
        assert_eq!(
            action_for(&status(403)),
            Action::Refresh {
                max: 3,
                delay: Duration::from_secs(3)
            }
        );
    }

    #[test]
    fn classify_429_rate_limit() {
        let Action::Retry { delay, max, .. } = action_for(&status(429)) else {
            panic!("expected a retry");
        };
        assert_eq!((delay, max), (Duration::from_secs(30), 10));
        let honoured = action_for(&Failure::Status {
            code: 429,
            retry_after: Some(Duration::from_secs(7)),
        });
        assert!(matches!(honoured, Action::Retry { delay, .. } if delay == Duration::from_secs(7)));
        assert!(matches!(
            exhausted(&status(429)).class(),
            ErrorClass::RateLimited { .. }
        ));
    }

    #[test]
    fn classify_disk_full() {
        let failure = Failure::Local {
            kind: io::ErrorKind::StorageFull,
            path: PathBuf::from("/downloads/movie/file.mkv"),
            action: "write the file",
        };
        let Action::Fail(error) = action_for(&failure) else {
            panic!("expected failure");
        };
        assert_eq!(error.class(), &ErrorClass::Permanent);
        assert!(
            error.message().contains("/downloads/movie"),
            "{}",
            error.message()
        );
    }

    #[test]
    fn status_codes_follow_the_legacy_table() {
        let cases: [(u16, u32, u64); 8] = [
            (408, 10, 5),
            (500, 5, 10),
            (502, 10, 5),
            (503, 10, 10),
            (504, 10, 15),
            (599, 5, 10),
            (301, 3, 2),
            (204, 1, 1),
        ];
        for (code, max, delay) in cases {
            assert_eq!(
                action_for(&status(code)),
                retry(Kind::Status(code), max, delay),
                "{code}"
            );
        }
        for (code, class) in [
            (400, ErrorClass::Invalid),
            (402, ErrorClass::Auth),
            (451, ErrorClass::Permanent),
            (418, ErrorClass::Permanent),
        ] {
            let Action::Fail(error) = action_for(&status(code)) else {
                panic!("{code} should fail");
            };
            assert_eq!(error.class(), &class, "{code}");
        }
    }

    // B-ACQ-15.

    #[test]
    fn a_resolve_word_in_a_message_is_not_a_network_error() {
        let refresh = Failure::Refresh(CoreError::not_found("could not resolve the file"));
        let Action::Fail(error) = action_for(&refresh) else {
            panic!("a not-found refresh must fail");
        };
        assert_eq!(error.class(), &ErrorClass::NotFound);
    }

    #[test]
    fn counters_are_per_kind_and_reset_by_progress() {
        let mut budget = Budget::default();
        for _ in 0..3 {
            assert!(budget.allow(Kind::Refresh, 3));
        }
        assert!(!budget.allow(Kind::Refresh, 3));
        assert!(
            budget.allow(Kind::Timeout, 20),
            "another kind has its own count"
        );
        budget.reset();
        assert!(
            budget.allow(Kind::Refresh, 3),
            "progress resets every count"
        );
    }

    #[test]
    fn delays_are_capped_at_a_minute() {
        let slow = action_for(&Failure::Status {
            code: 429,
            retry_after: Some(Duration::from_secs(3600)),
        });
        assert!(matches!(slow, Action::Retry { delay, .. } if delay == MAX_DELAY));
    }
}
