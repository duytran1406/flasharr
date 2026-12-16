//! Shared conversion, JSON, and title-folding helpers for `embedded_library`.

use flasharr_core::domain::{release::normalize_vietnamese, CoreError, Timestamp};

use crate::error::DbError;

/// Folds a title for case- and diacritic-insensitive SQLite matching and sorting.
pub(super) fn fold_title(title: &str) -> String {
    normalize_vietnamese(title).to_lowercase()
}

/// Encodes a `Vec<String>` as compact JSON text.
pub(super) fn encode_string_list(items: &[String]) -> Result<String, DbError> {
    serde_json::to_string(items)
        .map_err(|_| DbError::from(CoreError::permanent("could not encode string list JSON")))
}

/// Decodes a `Vec<String>` from a JSON column.
pub(super) fn decode_string_list(raw: &str, col: &'static str) -> Result<Vec<String>, CoreError> {
    serde_json::from_str(raw)
        .map_err(|_| CoreError::permanent(format!("invalid JSON array in column {col}")))
}

/// Validates that `raw` is a syntactically valid JSON object or value.
pub(super) fn validate_json_text(raw: &str, field: &'static str) -> Result<(), DbError> {
    serde_json::from_str::<serde_json::Value>(raw)
        .map(|_| ())
        .map_err(|_| DbError::from(CoreError::invalid(format!("invalid JSON in {field}"))))
}

pub(super) fn opt_ts(ms: Option<i64>) -> Option<Timestamp> {
    ms.map(Timestamp)
}

pub(super) fn ts_ms(ts: Option<Timestamp>) -> Option<i64> {
    ts.map(Timestamp::millis)
}

pub(super) fn i64_to_u32(val: i64, col: &'static str) -> Result<u32, CoreError> {
    u32::try_from(val)
        .map_err(|_| CoreError::permanent(format!("out-of-range u32 in column {col}")))
}

pub(super) fn i64_to_u16(val: i64, col: &'static str) -> Result<u16, CoreError> {
    u16::try_from(val)
        .map_err(|_| CoreError::permanent(format!("out-of-range u16 in column {col}")))
}

pub(super) fn i64_to_u64(val: i64, col: &'static str) -> Result<u64, CoreError> {
    u64::try_from(val)
        .map_err(|_| CoreError::permanent(format!("out-of-range u64 in column {col}")))
}

pub(super) fn i64_to_i32(val: i64, col: &'static str) -> Result<i32, CoreError> {
    i32::try_from(val)
        .map_err(|_| CoreError::permanent(format!("out-of-range i32 in column {col}")))
}

#[allow(clippy::cast_possible_truncation)]
pub(super) fn opt_f64_to_f32(val: Option<f64>) -> Option<f32> {
    val.map(|v| v as f32)
}
