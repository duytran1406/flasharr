//! The one error shape of the API (`adr/0005`).
//!
//! Every failure answers `{"error": {"code": "...", "message": "...", "details": {...}}}`
//! with an HTTP status that says what kind of failure it is.

use std::time::Duration;

use axum::{
    http::{header, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use flasharr_core::domain::{CoreError, ErrorClass};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use ts_rs::TS;

/// Stable error codes the frontend can switch on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ErrorCode {
    /// The request was understood but its content is not acceptable (422).
    Invalid,
    /// The request could not be parsed: bad JSON, query string or path (400).
    BadRequest,
    NotFound,
    MethodNotAllowed,
    /// No valid session. The frontend sends the user to the login page on this code only.
    SessionRequired,
    /// Credentials sent to the server, or held for a provider, were refused.
    AuthFailed,
    /// The caller is known but may not do this, for example a WebSocket upgrade
    /// from a foreign origin (403).
    Forbidden,
    /// The request is fine but the current state of the thing does not allow it:
    /// pausing a finished download, adding a link that is already being fetched (409).
    Conflict,
    /// A pasted link that no enabled account or plugin can fetch (422).
    UnsupportedLink,
    RateLimited,
    TemporarilyUnavailable,
    Unavailable,
    Failed,
}

impl ErrorCode {
    /// The HTTP status sent with this code.
    pub fn status(self) -> StatusCode {
        match self {
            Self::Invalid | Self::UnsupportedLink => StatusCode::UNPROCESSABLE_ENTITY,
            Self::BadRequest => StatusCode::BAD_REQUEST,
            Self::NotFound => StatusCode::NOT_FOUND,
            Self::MethodNotAllowed => StatusCode::METHOD_NOT_ALLOWED,
            Self::SessionRequired | Self::AuthFailed => StatusCode::UNAUTHORIZED,
            Self::Forbidden => StatusCode::FORBIDDEN,
            Self::Conflict => StatusCode::CONFLICT,
            Self::RateLimited => StatusCode::TOO_MANY_REQUESTS,
            Self::TemporarilyUnavailable | Self::Unavailable => StatusCode::SERVICE_UNAVAILABLE,
            Self::Failed => StatusCode::INTERNAL_SERVER_ERROR,
        }
    }
}

/// An error on its way to the client.
#[derive(Debug, Clone, PartialEq)]
pub struct ApiError {
    code: ErrorCode,
    message: String,
    details: Option<Value>,
    retry_after: Option<Duration>,
}

#[derive(Serialize)]
struct Body<'a> {
    error: Inner<'a>,
}

#[derive(Serialize)]
struct Inner<'a> {
    code: ErrorCode,
    message: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    details: Option<&'a Value>,
}

impl ApiError {
    /// An error with the given code and message.
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            details: None,
            retry_after: None,
        }
    }

    /// No session, or an expired one.
    pub fn session_required() -> Self {
        Self::new(ErrorCode::SessionRequired, "Log in to continue.")
    }

    /// Authenticated caller lacks permission for this action (403).
    pub fn forbidden(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::Forbidden, message)
    }

    /// The request could not be parsed.
    pub fn bad_request(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::BadRequest, message)
    }

    /// Nothing at this path.
    pub fn not_found(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::NotFound, message)
    }

    /// The same error with `details` attached to the body.
    #[must_use]
    pub fn with_details(mut self, details: Value) -> Self {
        self.details = Some(details);
        self
    }

    /// The request conflicts with the current state of the thing it names.
    pub fn conflict(message: impl Into<String>, details: Value) -> Self {
        Self::new(ErrorCode::Conflict, message).with_details(details)
    }

    /// The message, for people.
    pub fn message(&self) -> &str {
        &self.message
    }

    /// The code, for tests and logging.
    pub fn code(&self) -> ErrorCode {
        self.code
    }

    /// The HTTP status this error is sent with.
    pub fn status(&self) -> StatusCode {
        self.code.status()
    }
}

impl From<CoreError> for ApiError {
    fn from(error: CoreError) -> Self {
        let message = error.message().to_owned();
        match error.class() {
            ErrorClass::Invalid => {
                let details =
                    (!error.fields().is_empty()).then(|| json!({ "fields": error.fields() }));
                Self {
                    details,
                    ..Self::new(ErrorCode::Invalid, message)
                }
            }
            ErrorClass::NotFound => Self::new(ErrorCode::NotFound, message),
            ErrorClass::Auth => Self::new(ErrorCode::AuthFailed, message),
            ErrorClass::RateLimited { retry_after } => Self {
                retry_after: Some(*retry_after),
                ..Self::new(ErrorCode::RateLimited, message)
            },
            ErrorClass::Transient => Self::new(ErrorCode::TemporarilyUnavailable, message),
            ErrorClass::Unavailable => Self::new(ErrorCode::Unavailable, message),
            ErrorClass::Permanent => Self::new(ErrorCode::Failed, message),
        }
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let status = self.status();
        if status.is_server_error() {
            tracing::warn!(code = ?self.code, message = %self.message, "request failed");
        }
        let body = Body {
            error: Inner {
                code: self.code,
                message: &self.message,
                details: self.details.as_ref(),
            },
        };
        let mut response = (status, Json(body)).into_response();
        if let Some(wait) = self.retry_after {
            let seconds = wait.as_millis().div_ceil(1000);
            if let Ok(value) = HeaderValue::from_str(&seconds.to_string()) {
                response.headers_mut().insert(header::RETRY_AFTER, value);
            }
        }
        response
    }
}

#[cfg(test)]
mod tests {
    use axum::body::to_bytes;
    use flasharr_core::domain::FieldError;

    use super::*;

    async fn render(error: ApiError) -> (StatusCode, Option<String>, Value) {
        let response = error.into_response();
        let status = response.status();
        let retry = response
            .headers()
            .get(header::RETRY_AFTER)
            .and_then(|value| value.to_str().ok())
            .map(str::to_owned);
        let bytes = to_bytes(response.into_body(), 64 * 1024).await.unwrap();
        (status, retry, serde_json::from_slice(&bytes).unwrap())
    }

    #[tokio::test]
    async fn every_core_class_maps_to_its_status_and_code() {
        let cases = [
            (CoreError::invalid("i"), 422, "invalid"),
            (CoreError::not_found("n"), 404, "not_found"),
            (CoreError::auth("a"), 401, "auth_failed"),
            (
                CoreError::rate_limited(Duration::from_millis(1500), "r"),
                429,
                "rate_limited",
            ),
            (CoreError::transient("t"), 503, "temporarily_unavailable"),
            (CoreError::unavailable("u"), 503, "unavailable"),
            (CoreError::permanent("p"), 500, "failed"),
        ];
        for (error, status, code) in cases {
            let message = error.message().to_owned();
            let (actual, _, body) = render(error.into()).await;
            assert_eq!(actual.as_u16(), status, "{code}");
            assert_eq!(body["error"]["code"], code);
            assert_eq!(body["error"]["message"], message);
            assert_eq!(body.as_object().unwrap().len(), 1);
        }
    }

    #[tokio::test]
    async fn rate_limited_sets_retry_after_in_whole_seconds_rounded_up() {
        let error = CoreError::rate_limited(Duration::from_millis(1500), "slow down");
        let (_, retry, _) = render(error.into()).await;
        assert_eq!(retry.as_deref(), Some("2"));
    }

    #[tokio::test]
    async fn invalid_carries_field_errors_in_details() {
        let fields = vec![FieldError {
            field: "port".into(),
            message: "too big".into(),
        }];
        let (status, _, body) = render(CoreError::invalid_fields("bad", fields).into()).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(body["error"]["details"]["fields"][0]["field"], "port");
    }

    #[tokio::test]
    async fn details_are_omitted_when_empty_and_session_required_is_401() {
        let (status, _, body) = render(ApiError::session_required()).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        assert_eq!(body["error"]["code"], "session_required");
        assert!(body["error"].get("details").is_none());
    }
}
