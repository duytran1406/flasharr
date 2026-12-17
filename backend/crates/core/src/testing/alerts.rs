//! In-memory fake for [`AlertNotifier`].

use std::sync::Mutex;

use async_trait::async_trait;

use crate::{
    domain::CoreError,
    ports::{AlertEvent, AlertNotifier, AlertTriggers},
};

use super::script::Script;

/// Scriptable in-memory [`AlertNotifier`] recording every delivered [`AlertEvent`].
pub struct FakeAlertNotifier {
    kind: &'static str,
    triggers: AlertTriggers,
    delivered: Mutex<Vec<AlertEvent>>,
    script: Script<Result<(), CoreError>>,
}

impl FakeAlertNotifier {
    /// Builds a fake notifier that succeeds by default with default triggers.
    pub fn new(kind: &'static str) -> Self {
        Self {
            kind,
            triggers: AlertTriggers::default(),
            delivered: Mutex::new(Vec::new()),
            script: Script::new(),
        }
    }

    /// Overrides the configured [`AlertTriggers`].
    pub fn with_triggers(mut self, triggers: AlertTriggers) -> Self {
        self.triggers = triggers;
        self
    }

    /// Queues a scripted outcome for the next [`AlertNotifier::notify`] call.
    pub fn push_outcome(&self, result: Result<(), CoreError>) {
        self.script.push(result);
    }

    /// Returns a snapshot of all events delivered so far.
    pub fn delivered(&self) -> Vec<AlertEvent> {
        self.delivered
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }
}

#[async_trait]
impl AlertNotifier for FakeAlertNotifier {
    fn provider_kind(&self) -> &'static str {
        self.kind
    }

    fn triggers(&self) -> AlertTriggers {
        self.triggers
    }

    async fn notify(&self, event: &AlertEvent) -> Result<(), CoreError> {
        self.delivered
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(event.clone());
        self.script.next().unwrap_or(Ok(()))
    }
}
