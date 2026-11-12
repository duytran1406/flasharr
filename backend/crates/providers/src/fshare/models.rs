//! Response shapes of the Fshare endpoints Flasharr calls, as the legacy code
//! reads them (`specs/fshare.md` section 4). Only the fields used are declared.

use serde::Deserialize;
use serde_json::Value;

/// `POST api.fshare.vn/api/user/login` (X4).
#[derive(Debug, Clone, Deserialize)]
pub struct LoginResponse {
    /// `200` means success; anything else is a refusal.
    #[serde(default)]
    pub code: Value,
    #[serde(default)]
    pub msg: Option<String>,
    pub session_id: Option<String>,
    pub token: Option<String>,
}

/// `GET api.fshare.vn/api/user/get` (X5). Numbers may arrive as strings.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct UserResponse {
    pub account_type: Option<String>,
    #[serde(default)]
    pub level: Value,
    #[serde(default)]
    pub expire_vip: Value,
    #[serde(default)]
    pub traffic_used: Value,
}

/// `POST api.fshare.vn/api/session/download` (X6).
#[derive(Debug, Clone, Deserialize)]
pub struct DownloadResponse {
    pub location: Option<String>,
}

/// `GET www.fshare.vn/api/v3/files/folder?linkcode=<file code>` (X10).
#[derive(Debug, Clone, Deserialize)]
pub struct FileInfoResponse {
    #[serde(default)]
    pub status: Value,
    pub current: Option<FileInfoCurrent>,
}

/// The `current` object of [`FileInfoResponse`].
#[derive(Debug, Clone, Deserialize)]
pub struct FileInfoCurrent {
    pub name: Option<String>,
    #[serde(default)]
    pub size: Value,
}

/// Reads an integer that may be a JSON number or a numeric string.
pub fn as_u64(value: &Value) -> Option<u64> {
    value
        .as_u64()
        .or_else(|| value.as_str().and_then(|text| text.trim().parse().ok()))
}

/// True when a `code` field means success (`200`, as a number or a string).
pub fn is_ok_code(code: &Value) -> bool {
    as_u64(code) == Some(200)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn numbers_may_be_strings() {
        assert_eq!(as_u64(&json!(5)), Some(5));
        assert_eq!(as_u64(&json!("1700000000")), Some(1_700_000_000));
        assert_eq!(as_u64(&json!(null)), None);
        assert!(is_ok_code(&json!(200)) && is_ok_code(&json!("200")));
        assert!(!is_ok_code(&json!(405)));
    }
}
