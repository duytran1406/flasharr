//! The ordered ways to fetch one acquisition (ARCHITECTURE section 7).
//!
//! The planner that builds a plan and the supervisor that advances it live in
//! `app/acquisition`; this module only holds the data and its invariants. The
//! whole plan is stored with the acquisition, so every step survives a restart.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::{
    error::CoreError,
    ids::{ClientId, ProviderId},
    time::Timestamp,
};

/// What moves the bytes for one step.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Executor {
    /// The internal engine, fetching direct links from the given resolver
    /// (a file host or a debrid service).
    Engine {
        client: ClientId,
        resolver: ProviderId,
        /// How the engine fetches this step (ADR-0018). Serde-defaulted so
        /// every stored plan still loads: a plan without the field is HTTP.
        #[serde(default)]
        transport: Transport,
    },
    /// An external client that takes the whole job.
    External { client: ClientId },
}

/// How the engine executes an `Engine` step.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Transport {
    /// Segmented HTTP over direct links.
    #[default]
    Http,
    /// Native BitTorrent through the engine's embedded client.
    NativeTorrent,
}

/// Where one step stands.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum StepStatus {
    Pending,
    Running,
    Done,
    /// Asked again later: a retry after a failure, or a remote side that is
    /// still preparing. `reason` is shown to the user.
    Waiting {
        until: Timestamp,
        reason: String,
    },
    /// Abandoned; `reason` is shown to the user.
    Failed {
        reason: String,
    },
}

/// One entry of a plan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanStep {
    pub executor: Executor,
    pub status: StepStatus,
    /// Failures of this step in a row, reset when bytes move again.
    #[serde(default)]
    pub attempts: u32,
    /// The executor's own id for the job, once it accepted one.
    #[serde(default)]
    pub remote_id: Option<String>,
    /// Where the executor left the finished files, once the step is done.
    #[serde(default)]
    pub content_path: Option<String>,
}

/// User decision for a destination file that already existed on disk.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConflictResolution {
    Overwrite,
    Skip,
}

/// The steps after the download. Each is stored and can be retried alone.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PostSteps {
    pub placement: StepStatus,
    pub import: StepStatus,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub conflict_resolutions: BTreeMap<String, ConflictResolution>,
}

impl Default for PostSteps {
    fn default() -> Self {
        Self {
            placement: StepStatus::Pending,
            import: StepStatus::Pending,
            conflict_resolutions: BTreeMap::new(),
        }
    }
}

/// The steps in the order they are tried, and which one is current.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Plan {
    steps: Vec<PlanStep>,
    current: usize,
    #[serde(default)]
    post: PostSteps,
    /// Optional torrent-relative file paths selected from a multi-file pack.
    /// Empty means select based on `target` (or the whole torrent).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    selected_files: Vec<String>,
}

impl Plan {
    /// A plan whose first step is current. A plan has at least one step.
    pub fn new(executors: Vec<Executor>) -> Result<Self, CoreError> {
        if executors.is_empty() {
            return Err(CoreError::invalid("a plan needs at least one step"));
        }
        let steps = executors
            .into_iter()
            .map(|executor| PlanStep {
                executor,
                status: StepStatus::Pending,
                attempts: 0,
                remote_id: None,
                content_path: None,
            })
            .collect();
        Ok(Self {
            steps,
            current: 0,
            post: PostSteps::default(),
            selected_files: Vec::new(),
        })
    }

    /// Explicit torrent-relative files requested for this acquisition.
    pub fn selected_files(&self) -> &[String] {
        &self.selected_files
    }

    /// Sets the explicit torrent-relative files requested for this acquisition.
    pub fn set_selected_files(&mut self, files: Vec<String>) {
        self.selected_files = files;
    }

    /// Every step, in order.
    pub fn steps(&self) -> &[PlanStep] {
        &self.steps
    }

    /// Index of the current step.
    pub fn current_index(&self) -> usize {
        self.current
    }

    /// The current step.
    pub fn current(&self) -> Option<&PlanStep> {
        self.steps.get(self.current)
    }

    /// The current step, for changing its status and counters.
    pub fn current_mut(&mut self) -> Option<&mut PlanStep> {
        self.steps.get_mut(self.current)
    }

    /// Why the most recent abandoned step failed.
    pub fn fallback_reason(&self) -> Option<&str> {
        self.steps[..self.current].iter().rev().find_map(|step| {
            if let StepStatus::Failed { reason } = &step.status {
                Some(reason.as_str())
            } else {
                None
            }
        })
    }

    /// True when a step after the current one exists.
    pub fn has_next(&self) -> bool {
        self.current + 1 < self.steps.len()
    }

    /// Marks the current step failed and makes the next one current.
    /// Returns `false`, leaving the plan with a failed current step, when there
    /// is no next step.
    pub fn advance(&mut self, reason: &str) -> bool {
        if let Some(step) = self.current_mut() {
            step.status = StepStatus::Failed {
                reason: reason.to_owned(),
            };
        }
        if !self.has_next() {
            return false;
        }
        self.current += 1;
        true
    }

    /// Starts over from the first step, for a retry the user asked for. The
    /// executors' job ids are kept so a job left behind is found and reused.
    pub fn restart(&mut self) {
        for step in &mut self.steps {
            step.status = StepStatus::Pending;
            step.attempts = 0;
            step.content_path = None;
        }
        self.current = 0;
        self.post = PostSteps::default();
    }

    /// The steps after the download.
    pub fn post(&self) -> &PostSteps {
        &self.post
    }

    /// The steps after the download, for changing their status.
    pub fn post_mut(&mut self) -> &mut PostSteps {
        &mut self.post
    }

    /// True when the download of the current step is done, so a failure after
    /// that point belongs to placement or import and the files are on disk.
    pub fn download_done(&self) -> bool {
        self.current()
            .is_some_and(|step| step.status == StepStatus::Done)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn engine() -> Executor {
        Executor::Engine {
            client: ClientId::new("engine").unwrap(),
            resolver: ProviderId::new("torbox-1").unwrap(),
            transport: Transport::Http,
        }
    }

    fn qbit() -> Executor {
        Executor::External {
            client: ClientId::new("external-client").unwrap(),
        }
    }

    #[test]
    fn a_plan_needs_a_step() {
        assert!(Plan::new(Vec::new()).is_err());
    }

    #[test]
    fn a_new_plan_starts_at_its_first_pending_step() {
        let plan = Plan::new(vec![engine(), qbit()]).unwrap();
        assert_eq!(plan.current_index(), 0);
        assert_eq!(plan.current().unwrap().executor, engine());
        assert!(plan
            .steps()
            .iter()
            .all(|step| step.status == StepStatus::Pending));
        assert!(plan.has_next());
        assert_eq!(plan.post(), &PostSteps::default());
        assert!(!plan.download_done());
    }

    #[test]
    fn advance_fails_the_current_step_and_moves_on_until_none_is_left() {
        let mut plan = Plan::new(vec![engine(), qbit()]).unwrap();
        assert!(plan.advance("not cached"));
        assert_eq!(plan.current_index(), 1);
        assert_eq!(plan.current().unwrap().executor, qbit());
        assert_eq!(
            plan.steps()[0].status,
            StepStatus::Failed {
                reason: "not cached".into()
            }
        );
        assert!(!plan.advance("refused"));
        assert_eq!(plan.current_index(), 1);
        assert!(matches!(
            plan.current().unwrap().status,
            StepStatus::Failed { .. }
        ));
    }

    #[test]
    fn restart_goes_back_to_the_first_step_and_keeps_job_ids() {
        let mut plan = Plan::new(vec![engine(), qbit()]).unwrap();
        plan.current_mut().unwrap().remote_id = Some("job-1".into());
        plan.current_mut().unwrap().attempts = 3;
        plan.advance("x");
        plan.post_mut().placement = StepStatus::Done;
        plan.restart();
        assert_eq!(plan.current_index(), 0);
        let first = plan.current().unwrap();
        assert_eq!(first.status, StepStatus::Pending);
        assert_eq!(first.attempts, 0);
        assert_eq!(first.remote_id.as_deref(), Some("job-1"));
        assert_eq!(plan.post(), &PostSteps::default());
    }

    #[test]
    fn plans_stored_before_the_new_fields_still_load() {
        let old = r#"{"steps":[{"executor":{"kind":"external","client":"external-client"},"status":{"kind":"pending"}}],"current":0}"#;
        let plan: Plan = serde_json::from_str(old).unwrap();
        assert_eq!(plan.current().unwrap().attempts, 0);
        assert!(plan.current().unwrap().remote_id.is_none());
        assert_eq!(plan.post(), &PostSteps::default());
    }

    #[test]
    fn engine_steps_without_a_transport_read_as_http() {
        // Every plan_json row stored before ADR-0018 must still load: the
        // transport field is serde-defaulted and defaults to HTTP.
        let old = r#"{"steps":[{"executor":{"kind":"engine","client":"engine","resolver":"fshare"},"status":{"kind":"pending"}}],"current":0}"#;
        let plan: Plan = serde_json::from_str(old).unwrap();
        match &plan.current().unwrap().executor {
            Executor::Engine { transport, .. } => {
                assert_eq!(*transport, Transport::Http);
            }
            other => panic!("expected an engine step, got {other:?}"),
        }
        // And the default serializes back the same shape it read as.
        let json = serde_json::to_string(&plan.current().unwrap().executor).unwrap();
        assert!(json.contains("\"transport\":\"http\""), "{json}");
    }

    #[test]
    fn a_waiting_status_keeps_its_due_time_through_serde() {
        let status = StepStatus::Waiting {
            until: Timestamp(1_500),
            reason: "slow down".into(),
        };
        let json = serde_json::to_string(&status).unwrap();
        assert_eq!(serde_json::from_str::<StepStatus>(&json).unwrap(), status);
    }

    #[test]
    fn post_steps_without_conflict_resolutions_still_load_and_round_trip() {
        let old = r#"{"placement":{"kind":"failed","reason":"already exists"},"import":{"kind":"pending"}}"#;
        let post: PostSteps = serde_json::from_str(old).unwrap();
        assert!(post.conflict_resolutions.is_empty());

        let mut with_resolutions = post;
        with_resolutions
            .conflict_resolutions
            .insert("ep1.mkv".to_owned(), ConflictResolution::Overwrite);
        with_resolutions
            .conflict_resolutions
            .insert("ep2.mkv".to_owned(), ConflictResolution::Skip);
        let json = serde_json::to_string(&with_resolutions).unwrap();
        let decoded: PostSteps = serde_json::from_str(&json).unwrap();
        assert_eq!(decoded, with_resolutions);
    }
}
