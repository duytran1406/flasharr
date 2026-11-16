//! API key checking for the Newznab router (E3-E7, Q4).
//!
//! One check, in the middleware, accepts `X-Api-Key` header or the `apikey`
//! query parameter. The comparison is constant-time (E5 fix).

use std::time::Duration;

use axum::http::HeaderMap;

/// Header name the client may use.
pub const API_KEY_HEADER: &str = "x-api-key";
/// Query parameter the client may use.
pub const API_KEY_PARAM: &str = "apikey";

/// Compares two byte strings in constant time with respect to their contents.
///
/// Length is not constant time — that is fine, the key length is not secret.
pub fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

/// What the caller presented.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PresentedKey {
    /// `X-Api-Key: <key>`
    Header(String),
    /// `apikey=<key>` query parameter.
    Query(String),
}

impl PresentedKey {
    pub fn as_str(&self) -> &str {
        match self {
            Self::Header(k) | Self::Query(k) => k,
        }
    }
}

/// Extracts the key from the request. Header wins over query when both are
/// present, matching the spec's "header, or else the query parameter".
pub fn presented_key(headers: &HeaderMap, query: Option<&str>) -> Option<PresentedKey> {
    if let Some(value) = headers.get(API_KEY_HEADER).and_then(|v| v.to_str().ok()) {
        let key = value.trim();
        if !key.is_empty() {
            return Some(PresentedKey::Header(key.to_owned()));
        }
    }
    let query = query.unwrap_or("");
    for pair in query.split('&') {
        if let Some((name, value)) = pair.split_once('=') {
            if name == API_KEY_PARAM {
                let value = value.trim();
                if !value.is_empty() {
                    return Some(PresentedKey::Query(value.to_owned()));
                }
            }
        }
    }
    None
}

/// Why a request was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuthFailure {
    /// The request carried no key at all.
    Missing,
    /// The key does not match the configured one.
    Mismatch,
}

/// Checks a presented key against the configured one.
///
/// An empty configured key never matches: the feature is off.
pub fn check_key(presented: Option<&PresentedKey>, configured: &str) -> Result<(), AuthFailure> {
    let presented = presented.ok_or(AuthFailure::Missing)?;
    if configured.is_empty()
        || !constant_time_eq(presented.as_str().as_bytes(), configured.as_bytes())
    {
        return Err(AuthFailure::Mismatch);
    }
    Ok(())
}

/// Waits this long on a mismatch before answering, to blunt guessing.
pub const MISMATCH_DELAY: Duration = Duration::from_millis(50);

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::HeaderValue;

    #[test]
    fn constant_time_eq_matches_equal_and_rejects_others() {
        assert!(constant_time_eq(b"secret", b"secret"));
        assert!(!constant_time_eq(b"secret", b"Secret"));
        assert!(!constant_time_eq(b"secret", b"secre"));
        assert!(constant_time_eq(b"", b""));
    }

    #[test]
    fn header_key_accepted() {
        let mut headers = HeaderMap::new();
        headers.insert(API_KEY_HEADER, HeaderValue::from_static("top-secret"));
        let key = presented_key(&headers, None);
        assert_eq!(key, Some(PresentedKey::Header("top-secret".to_owned())));
        assert_eq!(check_key(key.as_ref(), "top-secret"), Ok(()));
    }

    #[test]
    fn query_key_accepted() {
        let headers = HeaderMap::new();
        let key = presented_key(&headers, Some("t=search&apikey=from-query"));
        assert_eq!(key, Some(PresentedKey::Query("from-query".to_owned())));
        assert_eq!(check_key(key.as_ref(), "from-query"), Ok(()));
    }

    #[test]
    fn header_wins_over_query() {
        let mut headers = HeaderMap::new();
        headers.insert(API_KEY_HEADER, HeaderValue::from_static("from-header"));
        let key = presented_key(&headers, Some("apikey=from-query"));
        assert_eq!(key, Some(PresentedKey::Header("from-header".to_owned())));
    }

    #[test]
    fn missing_key_is_rejected() {
        let headers = HeaderMap::new();
        let key = presented_key(&headers, Some("t=caps"));
        assert!(key.is_none());
        assert_eq!(check_key(None, "top-secret"), Err(AuthFailure::Missing));
    }

    #[test]
    fn wrong_key_is_rejected() {
        let key = PresentedKey::Header("wrong".to_owned());
        assert_eq!(
            check_key(Some(&key), "top-secret"),
            Err(AuthFailure::Mismatch)
        );
    }

    #[test]
    fn empty_configured_key_never_matches() {
        let key = PresentedKey::Query(String::new());
        assert_eq!(check_key(Some(&key), ""), Err(AuthFailure::Mismatch));
    }
}
