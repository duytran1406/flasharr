//! Tests for the Fshare folder API client helpers.

use super::*;

#[test]
fn only_the_retry_statuses_retry() {
    assert!(is_retry_status(StatusCode::TOO_MANY_REQUESTS));
    assert!(is_retry_status(StatusCode::BAD_GATEWAY));
    assert!(!is_retry_status(StatusCode::NOT_FOUND));
    assert!(!is_retry_status(StatusCode::FORBIDDEN));
}
