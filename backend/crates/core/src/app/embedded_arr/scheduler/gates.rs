//! Loop 1 (`60 s` interval): Air-date release gate promotion (`waiting_air_date -> wanted`)
//! and expired delay-profile `held` candidate promotion/grabbing.

use std::{future::Future, sync::Arc};

use crate::{
    app::embedded_arr::store_port::{WantedJob, WantedState},
    domain::CoreError,
};

use super::{judge_support::HeldCandidatePayload, ports::GatesTickReport, EmbeddedArrScheduler};

impl EmbeddedArrScheduler {
    /// Single deterministic pass of the release-gates runner (`air_date_gates` / `release_gates`).
    ///
    /// 1. Promotes `wanted_jobs` from `waiting_air_date -> wanted` when `eligible_at <= now`.
    /// 2. Promotes expired `held` delay-profile candidates (`hold_until_ms <= now`), submitting
    ///    their held candidate immediately when valid, or returning the job to `wanted`.
    pub async fn tick_gates(&self) -> Result<GatesTickReport, CoreError> {
        let now_ms = self.now_ms();
        self.record_task_execution("air_date_gates", now_ms);

        let promoted_air_date = self.store.promote_due_air_date_gates(now_ms).await?;
        let (promoted_held, grabbed_held) = if self.is_auto_grab_enabled().await {
            self.promote_expired_holds(now_ms).await?
        } else {
            (0, 0)
        };

        Ok(GatesTickReport {
            promoted_air_date,
            promoted_held,
            grabbed_held,
        })
    }

    async fn promote_expired_holds(&self, now_ms: i64) -> Result<(usize, usize), CoreError> {
        let jobs = self.store.list_wanted_jobs(None).await?;
        let mut promoted = 0usize;
        let mut grabbed = 0usize;

        for job in jobs {
            if job.state != WantedState::Held {
                continue;
            }
            if job.hold_until_ms.is_some_and(|until| until > now_ms) {
                continue;
            }
            promoted += 1;
            if self.promote_single_held_job(job, now_ms).await? {
                grabbed += 1;
            }
        }
        Ok((promoted, grabbed))
    }

    async fn promote_single_held_job(
        &self,
        job: WantedJob,
        now_ms: i64,
    ) -> Result<bool, CoreError> {
        let payload_opt = job
            .held_candidate_json
            .as_deref()
            .and_then(|raw| serde_json::from_str::<HeldCandidatePayload>(raw).ok())
            .or_else(|| self.take_cached_held_payload(job.id));

        if let Some(payload) = payload_opt {
            if self
                .submit_held_payload(&payload, &job, true, now_ms)
                .await?
                .is_some()
            {
                let _ = self.take_cached_held_payload(job.id);
                return Ok(true);
            }
        }

        // Fallback: no valid held candidate or newly blocklisted; return to `wanted` immediately.
        let mut reopened = job;
        reopened.state = WantedState::Wanted;
        reopened.held_candidate_json = None;
        reopened.hold_until_ms = None;
        reopened.next_search_at = now_ms;
        self.store.upsert_wanted_job(&reopened, now_ms).await?;
        Ok(false)
    }

    /// Supervised background loop running [`Self::tick_gates`] every `gates_interval` (`60 s`).
    pub async fn run_gates_loop(self: Arc<Self>, cancel: impl Future<Output = ()> + Send) {
        let interval = self.config.gates_interval;
        tokio::pin!(cancel);
        loop {
            tokio::select! {
                biased;
                () = &mut cancel => return,
                res = self.tick_gates() => {
                    if let Err(err) = res {
                        tracing::warn!(%err, "embedded-arr gates tick failed");
                    }
                }
            }
            tokio::select! {
                biased;
                () = &mut cancel => return,
                () = tokio::time::sleep(interval) => {}
            }
        }
    }
}
