//! SQLite implementation of [`DubbingWebhookOutboxStore`].

use async_trait::async_trait;
use flasharr_core::{
    app::dubbing::{DubbingWebhookOutboxRow, DubbingWebhookOutboxStore},
    domain::CoreError,
};
use rusqlite::params;

use crate::{pool::now, Store};

/// [`DubbingWebhookOutboxStore`] backed by `dubbing_webhook_outbox`.
#[derive(Clone, Debug)]
pub struct SqliteDubbingWebhookOutboxRepo {
    store: Store,
}

impl SqliteDubbingWebhookOutboxRepo {
    pub fn new(store: Store) -> Self {
        Self { store }
    }
}

#[async_trait]
impl DubbingWebhookOutboxStore for SqliteDubbingWebhookOutboxRepo {
    async fn enqueue(
        &self,
        idempotency_key: &str,
        payload_json: &str,
        next_attempt_at_ms: i64,
    ) -> Result<(), CoreError> {
        let key = idempotency_key.to_owned();
        let payload = payload_json.to_owned();
        self.store
            .run(move |conn| {
                let ts = now().millis();
                conn.execute(
                    "INSERT INTO dubbing_webhook_outbox
                        (idempotency_key, payload_json, status, attempts, next_attempt_at, created_at, updated_at)
                     VALUES (?1, ?2, 'pending', 0, ?3, ?4, ?4)
                     ON CONFLICT (idempotency_key) DO NOTHING",
                    params![key, payload, next_attempt_at_ms, ts],
                )?;
                Ok(())
            })
            .await
    }

    async fn list_due(
        &self,
        now_ms: i64,
        limit: usize,
    ) -> Result<Vec<DubbingWebhookOutboxRow>, CoreError> {
        let limit = limit.clamp(1, 200) as i64;
        self.store
            .run(move |conn| {
                let mut stmt = conn.prepare(
                    "SELECT id, idempotency_key, payload_json, attempts, next_attempt_at, last_error
                     FROM dubbing_webhook_outbox
                     WHERE status = 'pending' AND next_attempt_at <= ?1
                     ORDER BY next_attempt_at ASC, id ASC
                     LIMIT ?2",
                )?;
                let rows = stmt.query_map(params![now_ms, limit], |row| {
                    Ok(DubbingWebhookOutboxRow {
                        id: row.get(0)?,
                        idempotency_key: row.get(1)?,
                        payload_json: row.get(2)?,
                        attempts: row.get::<_, i64>(3)?.max(0) as u32,
                        next_attempt_at: row.get(4)?,
                        last_error: row.get(5)?,
                    })
                })?;
                Ok(rows.collect::<Result<Vec<_>, _>>()?)
            })
            .await
    }

    async fn mark_sent(&self, idempotency_key: &str) -> Result<(), CoreError> {
        let key = idempotency_key.to_owned();
        self.store
            .run(move |conn| {
                conn.execute(
                    "UPDATE dubbing_webhook_outbox
                     SET status = 'sent', last_error = NULL, updated_at = ?2
                     WHERE idempotency_key = ?1",
                    params![key, now().millis()],
                )?;
                Ok(())
            })
            .await
    }

    async fn mark_retry(
        &self,
        id: i64,
        attempts: u32,
        next_attempt_at_ms: i64,
        last_error: &str,
    ) -> Result<(), CoreError> {
        let err = last_error.chars().take(500).collect::<String>();
        self.store
            .run(move |conn| {
                conn.execute(
                    "UPDATE dubbing_webhook_outbox
                     SET status = 'pending',
                         attempts = ?2,
                         next_attempt_at = ?3,
                         last_error = ?4,
                         updated_at = ?5
                     WHERE id = ?1",
                    params![id, attempts as i64, next_attempt_at_ms, err, now().millis()],
                )?;
                Ok(())
            })
            .await
    }

    async fn mark_failed(
        &self,
        id: i64,
        attempts: u32,
        last_error: &str,
    ) -> Result<(), CoreError> {
        let err = last_error.chars().take(500).collect::<String>();
        self.store
            .run(move |conn| {
                conn.execute(
                    "UPDATE dubbing_webhook_outbox
                     SET status = 'failed',
                         attempts = ?2,
                         last_error = ?3,
                         updated_at = ?4
                     WHERE id = ?1",
                    params![id, attempts as i64, err, now().millis()],
                )?;
                Ok(())
            })
            .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::repos::test_store;

    #[tokio::test]
    async fn outbox_enqueue_dedup_retry_and_mark_sent() {
        let (_dir, store) = test_store().await;
        let repo = SqliteDubbingWebhookOutboxRepo::new(store);
        let key = "flasharr-import:42:999";
        let payload = r#"{"idempotency_key":"flasharr-import:42:999","canonical_path":"/a.mkv"}"#;

        repo.enqueue(key, payload, 100).await.unwrap();
        // Duplicate idempotency_key is ignored.
        repo.enqueue(key, r#"{"different":true}"#, 50).await.unwrap();

        let due = repo.list_due(99, 10).await.unwrap();
        assert!(due.is_empty());

        let due = repo.list_due(100, 10).await.unwrap();
        assert_eq!(due.len(), 1);
        assert_eq!(due[0].idempotency_key, key);
        assert_eq!(due[0].payload_json, payload);
        assert_eq!(due[0].attempts, 0);

        repo.mark_retry(due[0].id, 1, 500, "HTTP 503").await.unwrap();
        assert!(repo.list_due(499, 10).await.unwrap().is_empty());

        let retry = repo.list_due(500, 10).await.unwrap();
        assert_eq!(retry.len(), 1);
        assert_eq!(retry[0].attempts, 1);
        assert_eq!(retry[0].last_error.as_deref(), Some("HTTP 503"));

        repo.mark_sent(key).await.unwrap();
        assert!(repo.list_due(10_000, 10).await.unwrap().is_empty());
    }
}
