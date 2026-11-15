//! Login and cookie rules (`specs/torrent-debrid.md` Q5, Q6).
//!
//! The login answer is 204, or 200 with the body `Ok.`; either way the `SID`
//! cookie (or a `QBT_SID*` variant) is the session. A body that says "banned"
//! is refused with its own message, never with a wrong password's.

use reqwest::{header::HeaderMap, StatusCode};

/// Why a login failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoginError {
    /// Not a success status.
    Http(StatusCode),
    /// The address is banned by qBittorrent.
    Banned,
    /// Wrong username or password, or the body said something unexpected.
    Rejected,
    /// Success, but no session cookie.
    NoCookie,
}

impl LoginError {
    /// The message shown to the user.
    pub fn message(self) -> String {
        match self {
            Self::Http(status) => format!("qBittorrent login failed: HTTP {}.", status.as_u16()),
            Self::Banned => "qBittorrent refused the login: this address is banned.".to_owned(),
            Self::Rejected => "qBittorrent refused the login: wrong username or password.".into(),
            Self::NoCookie => "qBittorrent answered the login but set no session cookie.".into(),
        }
    }
}

/// Reads the session cookie out of the login response.
pub fn session_cookie(
    status: StatusCode,
    headers: &HeaderMap,
    body: &str,
) -> Result<String, LoginError> {
    if !status.is_success() {
        return Err(LoginError::Http(status));
    }
    let looks_ok = status == StatusCode::NO_CONTENT
        || body.trim().trim_end_matches('.').eq_ignore_ascii_case("ok");
    if !looks_ok {
        if body.to_ascii_lowercase().contains("banned") {
            return Err(LoginError::Banned);
        }
        return Err(LoginError::Rejected);
    }
    extract_sid(headers).ok_or(LoginError::NoCookie)
}

/// The `SID`, `QBT_SID...` cookie from any `Set-Cookie` header.
pub fn extract_sid(headers: &HeaderMap) -> Option<String> {
    for value in headers.get_all(reqwest::header::SET_COOKIE) {
        let Ok(raw) = value.to_str() else {
            continue;
        };
        let Some(first) = raw.split(';').next() else {
            continue;
        };
        let cookie = first.trim();
        let Some((name, _)) = cookie.split_once('=') else {
            continue;
        };
        if name == "SID" || name.starts_with("QBT_SID") {
            return Some(cookie.to_owned());
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use reqwest::header::{HeaderValue, SET_COOKIE};

    fn headers(cookies: &[&str]) -> HeaderMap {
        let mut headers = HeaderMap::new();
        for cookie in cookies {
            headers.append(SET_COOKIE, HeaderValue::from_str(cookie).unwrap());
        }
        headers
    }

    #[test]
    fn accepts_a_v5_no_content_login_with_a_sid() {
        let cookie =
            session_cookie(StatusCode::NO_CONTENT, &headers(&["SID=abc; path=/"]), "").unwrap();
        assert_eq!(cookie, "SID=abc");
    }

    #[test]
    fn rejects_a_v5_no_content_login_without_a_sid() {
        assert_eq!(
            session_cookie(StatusCode::NO_CONTENT, &HeaderMap::new(), ""),
            Err(LoginError::NoCookie)
        );
    }

    #[test]
    fn accepts_a_legacy_ok_login_with_a_sid() {
        let cookie =
            session_cookie(StatusCode::OK, &headers(&["SID=abc; HttpOnly"]), "Ok.").unwrap();
        assert_eq!(cookie, "SID=abc");
    }

    #[test]
    fn extracts_a_v5_qbt_sid_cookie() {
        let cookie = session_cookie(
            StatusCode::OK,
            &headers(&["QBT_SID_8080=xyz; path=/"]),
            "Ok.",
        )
        .unwrap();
        assert_eq!(cookie, "QBT_SID_8080=xyz");
    }

    #[test]
    fn extracts_the_auth_cookie_from_several_set_cookie_headers() {
        let found = session_cookie(
            StatusCode::OK,
            &headers(&["other=1; path=/", "SID=right; path=/"]),
            "Ok.",
        )
        .unwrap();
        assert_eq!(found, "SID=right");
    }

    #[test]
    fn ignores_a_set_cookie_without_an_auth_cookie() {
        assert_eq!(
            session_cookie(StatusCode::OK, &headers(&["SESSION=1; path=/"]), "Ok."),
            Err(LoginError::NoCookie)
        );
    }

    #[test]
    fn rejects_a_success_with_an_unexpected_body() {
        assert_eq!(
            session_cookie(StatusCode::OK, &headers(&["SID=a"]), "nope"),
            Err(LoginError::Rejected)
        );
    }

    #[test]
    fn keeps_a_banned_login_apart_from_a_wrong_password() {
        assert_eq!(
            session_cookie(
                StatusCode::OK,
                &HeaderMap::new(),
                "Your IP has been banned."
            ),
            Err(LoginError::Banned)
        );
        assert_eq!(
            LoginError::Banned.message(),
            "qBittorrent refused the login: this address is banned."
        );
    }

    #[test]
    fn a_non_success_login_is_an_http_error() {
        match session_cookie(StatusCode::FORBIDDEN, &headers(&["SID=a"]), "") {
            Err(LoginError::Http(status)) => assert_eq!(status, StatusCode::FORBIDDEN),
            other => panic!("expected an HTTP error, got {other:?}"),
        }
    }
}
