//! The ordered ways to fetch one acquisition (ARCHITECTURE section 7).
//!
//! The planner that builds a plan and the supervisor that advances it live in
//! `app/acquisition`; this module only holds the data and its invariants.

use serde::{Deserialize, Serialize};

use super::{
    error::CoreError,
    ids::{ClientId, ProviderId},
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
    },
    /// An external client that takes the whole job, such as qBittorrent.
    External { client: ClientId },
}

/// Where one step stands.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum StepStatus {
    Pending,
    Running,
    Done,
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
}

/// The steps in the order they are tried, and which one is current.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Plan {
    steps: Vec<PlanStep>,
    current: usize,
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
            })
            .collect();
        Ok(Self { steps, current: 0 })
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

    /// True when a step after the current one exists.
    pub fn has_next(&self) -> bool {
        self.current + 1 < self.steps.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn engine() -> Executor {
        Executor::Engine {
            client: ClientId::new("engine").unwrap(),
            resolver: ProviderId::new("torbox-1").unwrap(),
        }
    }

    #[test]
    fn a_plan_needs_a_step() {
        assert!(Plan::new(Vec::new()).is_err());
    }

    #[test]
    fn a_new_plan_starts_at_its_first_pending_step() {
        let qbit = Executor::External {
            client: ClientId::new("qbit").unwrap(),
        };
        let plan = Plan::new(vec![engine(), qbit]).unwrap();
        assert_eq!(plan.current_index(), 0);
        assert_eq!(plan.current().unwrap().executor, engine());
        assert!(plan
            .steps()
            .iter()
            .all(|step| step.status == StepStatus::Pending));
        assert!(plan.has_next());
    }
}
