//! Durable outbox port for Flasharr -> Dubarr Auto-Dub import webhooks.

use async_trait::async_trait;

use crate::domain::CoreError;

/// One persisted webhook delivery entry waiting for retry or completion.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DubbingWebhookOutboxRow {
    pub id: i64,
    pub idempotency_key: String,
    pub payload_json: String,
    pub attempts: u32,
    pub next_attempt_at: i64,
    pub last_error: Option<String>,
}

/// Persistence contract for retrying Auto-Dub webhooks with stable idempotency keys.
#[async_trait]
pub trait DubbingWebhookOutboxStore: Send + Sync {
    /// Inserts a webhook entry if `idempotency_key` has not been recorded yet.
    async fn enqueue(
        &self,
        idempotency_key: &str,
        payload_json: &str,
        next_attempt_at_ms: i64,
    ) -> Result<(), CoreError>;

    /// Lists pending entries due at or before `now_ms`, oldest due first.
    async fn list_due(
        &self,
        now_ms: i64,
        limit: usize,
    ) -> Result<Vec<DubbingWebhookOutboxRow>, CoreError>;

    /// Marks an entry as delivered (`status = 'sent'`).
    async fn mark_sent(&self, idempotency_key: &str) -> Result<(), CoreError>;

    /// Schedules a retry after a transient failure (`status = 'pending'`).
    async fn mark_retry(
        &self,
        id: i64,
        attempts: u32,
        next_attempt_at_ms: i64,
        last_error: &str,
    ) -> Result<(), CoreError>;

    /// Marks an entry as permanently failed (`status = 'failed'`).
    async fn mark_failed(
        &self,
        id: i64,
        attempts: u32,
        last_error: &str,
    ) -> Result<(), CoreError>;
}
