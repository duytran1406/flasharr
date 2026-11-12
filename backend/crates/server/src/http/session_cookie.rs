//! The session cookie (`specs/settings-auth.md` R39, R41).

use std::time::Duration;

use axum::{
    http::{header, HeaderValue},
    response::{IntoResponse, Response},
};
use flasharr_core::app::auth::NewSession;

use super::{
    auth_layer::SESSION_COOKIE,
    error::{ApiError, ErrorCode},
};

fn cookie(value: &str, max_age: Duration, secure: bool) -> Result<HeaderValue, ApiError> {
    let secure = if secure { "; Secure" } else { "" };
    let text = format!(
        "{SESSION_COOKIE}={value}; Path=/; HttpOnly; SameSite=Lax; Max-Age={}{secure}",
        max_age.as_secs()
    );
    HeaderValue::from_str(&text)
        .map_err(|_| ApiError::new(ErrorCode::Failed, "Could not build the session cookie."))
}

/// `Set-Cookie` for a new session.
pub fn set(session: &NewSession, secure: bool) -> Result<HeaderValue, ApiError> {
    cookie(session.token.expose(), session.max_age, secure)
}

/// `Set-Cookie` that removes the session cookie.
pub fn clear(secure: bool) -> Result<HeaderValue, ApiError> {
    cookie("", Duration::ZERO, secure)
}

/// Adds a `Set-Cookie` header to any response.
pub fn with_cookie(response: impl IntoResponse, cookie: HeaderValue) -> Response {
    let mut response = response.into_response();
    response.headers_mut().append(header::SET_COOKIE, cookie);
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_clearing_cookie_expires_at_once_and_keeps_the_attributes() {
        let value = clear(true).unwrap();
        let text = value.to_str().unwrap();
        assert_eq!(
            text,
            "flasharr_session=; Path=/; HttpOnly; SameSite=Lax; Max-Age=0; Secure"
        );
        assert!(!clear(false).unwrap().to_str().unwrap().contains("Secure"));
    }
}
