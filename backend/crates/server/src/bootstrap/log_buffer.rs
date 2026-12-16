//! Thread-safe in-memory server log ring buffer and `tracing` layer.
//!
//! Captures up to [`DEFAULT_LOG_CAPACITY`] recent `ERROR`, `WARN`, `INFO`, and
//! `DEBUG` events with UTC millisecond timestamps, module targets, and redacted
//! messages so `GET /api/system/logs` can serve diagnostics without disk tailing.

use std::{
    collections::VecDeque,
    fmt::Write as _,
    sync::{Arc, OnceLock, RwLock},
    time::{SystemTime, UNIX_EPOCH},
};

use tracing::{
    field::{Field, Visit},
    Event, Level, Subscriber,
};
use tracing_subscriber::{layer::Context, Layer};

/// Default ring-buffer capacity (entries).
pub const DEFAULT_LOG_CAPACITY: usize = 1_000;

/// Default page limit when `limit` is omitted on `GET /api/system/logs`.
pub const DEFAULT_LOG_QUERY_LIMIT: usize = 200;

/// Severity levels stored in [`LogBuffer`], ordered from lowest to highest.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum LogSeverity {
    Debug = 1,
    Info = 2,
    Warn = 3,
    Error = 4,
}

impl LogSeverity {
    /// Canonical uppercase wire representation.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Error => "ERROR",
            Self::Warn => "WARN",
            Self::Info => "INFO",
            Self::Debug => "DEBUG",
        }
    }

    /// Parses a query level filter case-insensitively (`ERROR`, `WARN`, `INFO`, `DEBUG`).
    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_uppercase().as_str() {
            "ERROR" => Some(Self::Error),
            "WARN" | "WARNING" => Some(Self::Warn),
            "INFO" => Some(Self::Info),
            "DEBUG" => Some(Self::Debug),
            _ => None,
        }
    }

    const fn from_tracing(level: Level) -> Option<Self> {
        match level {
            Level::ERROR => Some(Self::Error),
            Level::WARN => Some(Self::Warn),
            Level::INFO => Some(Self::Info),
            Level::DEBUG => Some(Self::Debug),
            Level::TRACE => None,
        }
    }
}

/// One captured tracing event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogEntry {
    pub timestamp_ms: i64,
    pub level: LogSeverity,
    pub target: String,
    pub message: String,
}

/// Thread-safe bounded ring buffer of recent [`LogEntry`] items.
#[derive(Debug)]
pub struct LogBuffer {
    capacity: usize,
    entries: RwLock<VecDeque<LogEntry>>,
}

impl Default for LogBuffer {
    fn default() -> Self {
        Self::new()
    }
}

impl LogBuffer {
    /// Creates a ring buffer with [`DEFAULT_LOG_CAPACITY`] (`1,000`).
    #[must_use]
    pub fn new() -> Self {
        Self::with_capacity(DEFAULT_LOG_CAPACITY)
    }

    /// Creates a ring buffer with an explicit maximum capacity.
    #[must_use]
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            capacity,
            entries: RwLock::new(VecDeque::with_capacity(capacity.min(DEFAULT_LOG_CAPACITY))),
        }
    }

    /// Process-wide log buffer shared between `main.rs` tracing initialization
    /// and [`crate::http::state::AppState`].
    #[must_use]
    pub fn global() -> &'static Arc<Self> {
        static GLOBAL: OnceLock<Arc<LogBuffer>> = OnceLock::new();
        GLOBAL.get_or_init(|| Arc::new(Self::new()))
    }

    /// Builds a `tracing_subscriber::Layer` writing into this buffer.
    #[must_use]
    pub fn layer(self: &Arc<Self>) -> LogBufferLayer {
        LogBufferLayer {
            buffer: Arc::clone(self),
        }
    }

    /// Appends an entry, evicting the oldest entry when at capacity and redacting
    /// obvious credentials from its message.
    pub fn push(&self, mut entry: LogEntry) {
        if self.capacity == 0 {
            return;
        }
        entry.message = redact_sensitive(&entry.message);
        let mut guard = self
            .entries
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        while guard.len() >= self.capacity {
            guard.pop_front();
        }
        guard.push_back(entry);
    }

    /// Returns up to `limit` most recent matching entries in chronological order.
    #[must_use]
    pub fn query(
        &self,
        min_level: Option<LogSeverity>,
        limit: usize,
        search: Option<&str>,
    ) -> Vec<LogEntry> {
        let clamped_limit = limit.clamp(1, DEFAULT_LOG_CAPACITY);
        let needle = search
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_lowercase);

        let guard = self
            .entries
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner);

        let mut matched: Vec<LogEntry> = guard
            .iter()
            .rev()
            .filter(|entry| {
                if let Some(min) = min_level {
                    if entry.level < min {
                        return false;
                    }
                }
                if let Some(ref query) = needle {
                    let in_msg = entry.message.to_lowercase().contains(query);
                    let in_target = entry.target.to_lowercase().contains(query);
                    if !in_msg && !in_target {
                        return false;
                    }
                }
                true
            })
            .take(clamped_limit)
            .cloned()
            .collect();

        matched.reverse();
        matched
    }

    /// Current number of stored entries.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .len()
    }

    /// True when no entries are stored.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// `tracing_subscriber::Layer` capturing events into a [`LogBuffer`].
#[derive(Clone, Debug)]
pub struct LogBufferLayer {
    buffer: Arc<LogBuffer>,
}

impl<S: Subscriber> Layer<S> for LogBufferLayer {
    fn on_event(&self, event: &Event<'_>, _ctx: Context<'_, S>) {
        let metadata = event.metadata();
        let Some(level) = LogSeverity::from_tracing(*metadata.level()) else {
            return;
        };

        let mut visitor = EventVisitor::default();
        event.record(&mut visitor);

        self.buffer.push(LogEntry {
            timestamp_ms: now_utc_ms(),
            level,
            target: metadata.target().to_owned(),
            message: visitor.finish(),
        });
    }
}

fn now_utc_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| {
            i64::try_from(elapsed.as_millis()).unwrap_or(i64::MAX)
        })
}

#[derive(Default)]
struct EventVisitor {
    message: Option<String>,
    fields: Vec<String>,
}

impl EventVisitor {
    fn finish(self) -> String {
        match (self.message, self.fields.is_empty()) {
            (Some(msg), true) => msg,
            (Some(msg), false) => format!("{msg} {}", self.fields.join(" ")),
            (None, false) => self.fields.join(" "),
            (None, true) => String::new(),
        }
    }

    fn push_field(&mut self, name: &str, raw_value: String) {
        if name == "message" {
            self.message = Some(raw_value);
        } else if is_sensitive_field_name(name) {
            self.fields.push(format!("{name}=[REDACTED]"));
        } else {
            self.fields.push(format!("{name}={raw_value}"));
        }
    }
}

impl Visit for EventVisitor {
    fn record_str(&mut self, field: &Field, value: &str) {
        self.push_field(field.name(), value.to_owned());
    }

    fn record_debug(&mut self, field: &Field, value: &dyn std::fmt::Debug) {
        let mut buf = String::new();
        let _ = write!(&mut buf, "{value:?}");
        if field.name() == "message" && buf.len() >= 2 && buf.starts_with('"') && buf.ends_with('"')
        {
            if let Some(stripped) = buf.get(1..buf.len() - 1) {
                buf = stripped.to_owned();
            }
        }
        self.push_field(field.name(), buf);
    }
}

fn is_sensitive_field_name(name: &str) -> bool {
    matches!(
        name.to_ascii_lowercase().as_str(),
        "password"
            | "passwd"
            | "secret"
            | "token"
            | "access_token"
            | "refresh_token"
            | "api_key"
            | "apikey"
            | "api-key"
            | "app_key"
            | "authorization"
            | "cookie"
            | "set_cookie"
            | "session_id"
            | "flasharr_session"
            | "csrf"
            | "csrf_token"
    )
}

const SENSITIVE_KEYS: &[&str] = &[
    "flasharr_session",
    "refresh_token",
    "access_token",
    "session_id",
    "x-api-key",
    "app_key",
    "api_key",
    "api-key",
    "apikey",
    "password",
    "secret",
    "token",
];

fn is_token_delimiter(ch: char) -> bool {
    ch.is_whitespace() || matches!(ch, '"' | '\'' | '&' | ',' | ';' | ')' | '}' | ']')
}

/// Redacts `Bearer <token>` headers and sensitive key/value pairs (`api_key=...`,
/// `apikey=...`, `"token": "..."`, etc.) from formatted log strings.
#[must_use]
pub fn redact_sensitive(input: &str) -> String {
    let after_bearer = redact_bearer_tokens(input);
    redact_key_values(&after_bearer)
}

fn redact_bearer_tokens(input: &str) -> String {
    let lower = input.to_ascii_lowercase();
    if !lower.contains("bearer ") {
        return input.to_owned();
    }

    let mut out = String::with_capacity(input.len());
    let mut cursor = 0usize;

    while let Some(rel) = lower.get(cursor..).and_then(|s| s.find("bearer ")) {
        let match_start = cursor + rel;
        let boundary_ok = match_start == 0
            || input
                .get(..match_start)
                .and_then(|prefix| prefix.chars().next_back())
                .is_some_and(|prev| !prev.is_ascii_alphanumeric() && prev != '_');

        let prefix_end = match_start + "bearer ".len();
        if !boundary_ok {
            if let Some(chunk) = input.get(cursor..prefix_end) {
                out.push_str(chunk);
            }
            cursor = prefix_end;
            continue;
        }

        if let Some(chunk) = input.get(cursor..prefix_end) {
            out.push_str(chunk);
        }

        let rest = input.get(prefix_end..).unwrap_or_default();
        let ws_bytes: usize = rest
            .chars()
            .take_while(|c| *c == ' ' || *c == '\t')
            .map(char::len_utf8)
            .sum();
        if let Some(spaces) = rest.get(..ws_bytes) {
            out.push_str(spaces);
        }

        let token_rest = rest.get(ws_bytes..).unwrap_or_default();
        let tok_bytes: usize = token_rest
            .chars()
            .take_while(|c| !is_token_delimiter(*c))
            .map(char::len_utf8)
            .sum();

        if tok_bytes > 0 {
            out.push_str("[REDACTED]");
        }
        cursor = prefix_end + ws_bytes + tok_bytes;
    }

    if let Some(tail) = input.get(cursor..) {
        out.push_str(tail);
    }
    out
}

fn redact_key_values(input: &str) -> String {
    let lower = input.to_ascii_lowercase();
    if !SENSITIVE_KEYS.iter().any(|key| lower.contains(key)) {
        return input.to_owned();
    }

    let mut out = String::with_capacity(input.len());
    let mut idx = 0usize;

    while idx < input.len() {
        if let Some((sep_end, val_end)) = match_sensitive_kv_at(input, &lower, idx) {
            if let Some(head) = input.get(idx..sep_end) {
                out.push_str(head);
            }
            let existing = input.get(sep_end..val_end).unwrap_or_default();
            if existing == "[REDACTED]" {
                out.push_str(existing);
            } else {
                out.push_str("[REDACTED]");
            }
            idx = val_end;
        } else if let Some(ch) = input.get(idx..).and_then(|s| s.chars().next()) {
            out.push(ch);
            idx += ch.len_utf8();
        } else {
            break;
        }
    }

    out
}

fn match_sensitive_kv_at(input: &str, lower: &str, start: usize) -> Option<(usize, usize)> {
    let boundary_ok = start == 0
        || input
            .get(..start)
            .and_then(|prefix| prefix.chars().next_back())
            .is_some_and(|prev| !prev.is_ascii_alphanumeric() && prev != '_');
    if !boundary_ok {
        return None;
    }

    let tail_lower = lower.get(start..)?;
    let key = SENSITIVE_KEYS
        .iter()
        .copied()
        .find(|candidate| tail_lower.starts_with(candidate))?;

    let mut cursor = start + key.len();
    // Optional closing quote around JSON/object key: `"api_key": "..."`
    if let Some(ch) = input.get(cursor..).and_then(|s| s.chars().next()) {
        if ch == '"' || ch == '\'' {
            cursor += ch.len_utf8();
        }
    }
    // Optional spaces before `=` or `:`
    cursor += input
        .get(cursor..)?
        .chars()
        .take_while(|c| *c == ' ' || *c == '\t')
        .map(char::len_utf8)
        .sum::<usize>();

    let sep = input.get(cursor..)?.chars().next()?;
    if sep != '=' && sep != ':' {
        return None;
    }
    cursor += sep.len_utf8();

    // Optional spaces and opening quote before secret value
    cursor += input
        .get(cursor..)?
        .chars()
        .take_while(|c| *c == ' ' || *c == '\t')
        .map(char::len_utf8)
        .sum::<usize>();
    if let Some(ch) = input.get(cursor..).and_then(|s| s.chars().next()) {
        if ch == '"' || ch == '\'' {
            cursor += ch.len_utf8();
        }
    }

    let val_start = cursor;
    let val_len: usize = input
        .get(val_start..)?
        .chars()
        .take_while(|c| !is_token_delimiter(*c))
        .map(char::len_utf8)
        .sum();
    if val_len == 0 {
        return None;
    }

    Some((val_start, val_start + val_len))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use tracing_subscriber::layer::SubscriberExt;

    use super::*;

    #[test]
    fn ring_buffer_evicts_oldest_entries_past_capacity() {
        let buffer = LogBuffer::with_capacity(3);
        for index in 1..=5 {
            buffer.push(LogEntry {
                timestamp_ms: index * 1_000,
                level: LogSeverity::Info,
                target: "test::ring".to_owned(),
                message: format!("entry-{index}"),
            });
        }

        assert_eq!(buffer.len(), 3);
        let items = buffer.query(None, 10, None);
        let messages: Vec<&str> = items.iter().map(|e| e.message.as_str()).collect();
        assert_eq!(messages, vec!["entry-3", "entry-4", "entry-5"]);
    }

    #[test]
    fn query_filters_by_severity_search_and_limit() {
        let buffer = LogBuffer::with_capacity(10);
        buffer.push(LogEntry {
            timestamp_ms: 100,
            level: LogSeverity::Debug,
            target: "flasharr::engine".to_owned(),
            message: "segment 1 opened".to_owned(),
        });
        buffer.push(LogEntry {
            timestamp_ms: 200,
            level: LogSeverity::Info,
            target: "flasharr::catalog".to_owned(),
            message: "synced 6178 folders".to_owned(),
        });
        buffer.push(LogEntry {
            timestamp_ms: 300,
            level: LogSeverity::Warn,
            target: "flasharr::fshare".to_owned(),
            message: "session refreshed after 403".to_owned(),
        });
        buffer.push(LogEntry {
            timestamp_ms: 400,
            level: LogSeverity::Error,
            target: "flasharr::torbox".to_owned(),
            message: "upstream timeout".to_owned(),
        });

        let warn_and_up = buffer.query(Some(LogSeverity::Warn), 200, None);
        assert_eq!(warn_and_up.len(), 2);
        assert_eq!(warn_and_up[0].level, LogSeverity::Warn);
        assert_eq!(warn_and_up[1].level, LogSeverity::Error);

        let searched = buffer.query(None, 200, Some("FSHARE"));
        assert_eq!(searched.len(), 1);
        assert_eq!(searched[0].message, "session refreshed after 403");

        let limited = buffer.query(None, 2, None);
        assert_eq!(limited.len(), 2);
        assert_eq!(limited[0].timestamp_ms, 300);
        assert_eq!(limited[1].timestamp_ms, 400);
    }

    #[test]
    fn tracing_layer_captures_events_and_redacts_tokens() {
        let buffer = Arc::new(LogBuffer::with_capacity(10));
        let subscriber = tracing_subscriber::registry().with(buffer.layer());

        tracing::subscriber::with_default(subscriber, || {
            tracing::trace!("trace events are ignored");
            tracing::warn!(
                api_key = "super-secret-field",
                host = "api.torbox.app",
                "auth failed with Authorization: Bearer eyJhbGciOiJIUzI1NiJ9.secret and ?apikey=raw_key_99&q=Phim Việt"
            );
        });

        let entries = buffer.query(None, 10, None);
        assert_eq!(entries.len(), 1);
        let entry = &entries[0];
        assert_eq!(entry.level, LogSeverity::Warn);
        assert!(entry.timestamp_ms > 1_700_000_000_000);
        assert!(!entry.message.contains("super-secret-field"));
        assert!(!entry.message.contains("eyJhbGciOiJIUzI1NiJ9.secret"));
        assert!(!entry.message.contains("raw_key_99"));
        assert!(entry.message.contains("Bearer [REDACTED]"));
        assert!(entry.message.contains("apikey=[REDACTED]&q=Phim Việt"));
        assert!(entry.message.contains("api_key=[REDACTED]"));
        assert!(
            entry.message.contains("host=\"api.torbox.app\"")
                || entry.message.contains("host=api.torbox.app")
        );
    }
}
