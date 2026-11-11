//! The one error type of the core. Its class decides what the supervisor does
//! (ARCHITECTURE section 3, "Error classes").

use std::{fmt, time::Duration};

use serde::{Deserialize, Serialize};

/// What kind of failure this is, and therefore how it is handled.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ErrorClass {
    /// A temporary failure; retry with backoff.
    Transient,
    /// The remote side asked to slow down; wait until `retry_after` has passed.
    RateLimited {
        /// How long to wait before the next attempt.
        #[serde(with = "duration_millis")]
        retry_after: Duration,
    },
    /// Credentials are missing, wrong or expired.
    Auth,
    /// This way of doing it cannot work now; try the next way if there is one.
    Unavailable,
    /// The request itself is wrong.
    Invalid,
    /// The thing asked for does not exist.
    NotFound,
    /// A failure that retrying will not fix.
    Permanent,
}

/// A validation problem with one named field.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FieldError {
    /// The field, as named in the request or settings section.
    pub field: String,
    /// What is wrong with it, for people.
    pub message: String,
}

/// An error raised anywhere in the core or by an adapter.
///
/// The message must never contain a secret: no passwords, keys, tokens or URLs
/// that carry them. Adapters redact before constructing it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, thiserror::Error)]
pub struct CoreError {
    class: ErrorClass,
    message: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    fields: Vec<FieldError>,
}

impl fmt::Display for CoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl CoreError {
    /// An error of the given class.
    pub fn new(class: ErrorClass, message: impl Into<String>) -> Self {
        Self {
            class,
            message: message.into(),
            fields: Vec::new(),
        }
    }

    /// See [`ErrorClass::Transient`].
    pub fn transient(message: impl Into<String>) -> Self {
        Self::new(ErrorClass::Transient, message)
    }

    /// See [`ErrorClass::RateLimited`].
    pub fn rate_limited(retry_after: Duration, message: impl Into<String>) -> Self {
        Self::new(ErrorClass::RateLimited { retry_after }, message)
    }

    /// See [`ErrorClass::Auth`].
    pub fn auth(message: impl Into<String>) -> Self {
        Self::new(ErrorClass::Auth, message)
    }

    /// See [`ErrorClass::Unavailable`].
    pub fn unavailable(message: impl Into<String>) -> Self {
        Self::new(ErrorClass::Unavailable, message)
    }

    /// See [`ErrorClass::Invalid`].
    pub fn invalid(message: impl Into<String>) -> Self {
        Self::new(ErrorClass::Invalid, message)
    }

    /// An [`ErrorClass::Invalid`] error that names the fields at fault.
    pub fn invalid_fields(message: impl Into<String>, fields: Vec<FieldError>) -> Self {
        Self {
            class: ErrorClass::Invalid,
            message: message.into(),
            fields,
        }
    }

    /// See [`ErrorClass::NotFound`].
    pub fn not_found(message: impl Into<String>) -> Self {
        Self::new(ErrorClass::NotFound, message)
    }

    /// See [`ErrorClass::Permanent`].
    pub fn permanent(message: impl Into<String>) -> Self {
        Self::new(ErrorClass::Permanent, message)
    }

    /// The class, which decides how the failure is handled.
    pub fn class(&self) -> &ErrorClass {
        &self.class
    }

    /// The message, for people.
    pub fn message(&self) -> &str {
        &self.message
    }

    /// Field-level validation problems, if any.
    pub fn fields(&self) -> &[FieldError] {
        &self.fields
    }

    /// True when retrying the same thing later can succeed.
    pub fn is_retryable(&self) -> bool {
        matches!(
            self.class,
            ErrorClass::Transient | ErrorClass::RateLimited { .. }
        )
    }
}

mod duration_millis {
    use std::time::Duration;

    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(value: &Duration, serializer: S) -> Result<S::Ok, S::Error> {
        let millis = u64::try_from(value.as_millis()).unwrap_or(u64::MAX);
        serializer.serialize_u64(millis)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Duration, D::Error> {
        u64::deserialize(deserializer).map(Duration::from_millis)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_transient_and_rate_limited_are_retryable() {
        let retryable = [
            CoreError::transient("t"),
            CoreError::rate_limited(Duration::from_secs(5), "r"),
        ];
        let final_ones = [
            CoreError::auth("a"),
            CoreError::unavailable("u"),
            CoreError::invalid("i"),
            CoreError::not_found("n"),
            CoreError::permanent("p"),
        ];
        assert!(retryable.iter().all(CoreError::is_retryable));
        assert!(!final_ones.iter().any(CoreError::is_retryable));
    }

    #[test]
    fn serializes_class_and_retry_after_in_millis() {
        let error = CoreError::rate_limited(Duration::from_millis(1500), "slow down");
        let json = serde_json::to_value(&error).unwrap();
        assert_eq!(json["class"]["kind"], "rate_limited");
        assert_eq!(json["class"]["retry_after"], 1500);
        assert_eq!(json["message"], "slow down");
        assert!(json.get("fields").is_none());
        let back: CoreError = serde_json::from_value(json).unwrap();
        assert_eq!(back, error);
    }

    #[test]
    fn field_errors_are_kept() {
        let error = CoreError::invalid_fields(
            "settings rejected",
            vec![FieldError {
                field: "port".into(),
                message: "must be 1-65535".into(),
            }],
        );
        assert_eq!(error.class(), &ErrorClass::Invalid);
        assert_eq!(error.fields()[0].field, "port");
        assert_eq!(error.to_string(), "settings rejected");
    }
}
