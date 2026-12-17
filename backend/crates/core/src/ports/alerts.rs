//! Outbound user push-alert port (`Discord`, `Telegram`, `ntfy`, `Webhook` — ADR 0020).

use async_trait::async_trait;
use serde::{Deserialize, Serialize};

use crate::domain::CoreError;

/// Key in `PluginInstance::extensions` holding `Arc<dyn AlertNotifier>`.
pub const ALERT_NOTIFIER_EXTENSION: &str = "alert_notifier";

/// Lifecycle category of an outbound push notification.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AlertKind {
    Grabbed,
    Imported,
    Upgraded,
    Failed,
    ProviderDegraded,
    Test,
}

impl AlertKind {
    /// Short human-readable badge label.
    pub fn label(self) -> &'static str {
        match self {
            Self::Grabbed => "Release Grabbed",
            Self::Imported => "Media Imported",
            Self::Upgraded => "Quality Upgraded",
            Self::Failed => "Acquisition Failed",
            Self::ProviderDegraded => "Provider Degraded",
            Self::Test => "Test Alert",
        }
    }
}

/// Per-instance event subscription flags configured on a push notifier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AlertTriggers {
    pub on_grab: bool,
    pub on_import: bool,
    pub on_upgrade: bool,
    pub on_failure: bool,
    pub on_provider_degraded: bool,
}

impl Default for AlertTriggers {
    fn default() -> Self {
        Self {
            on_grab: false,
            on_import: true,
            on_upgrade: true,
            on_failure: true,
            on_provider_degraded: true,
        }
    }
}

impl AlertTriggers {
    /// True when this notifier should receive `kind` (`AlertKind::Test` always passes).
    pub fn accepts(self, kind: AlertKind) -> bool {
        match kind {
            AlertKind::Grabbed => self.on_grab,
            AlertKind::Imported => self.on_import,
            AlertKind::Upgraded => self.on_upgrade,
            AlertKind::Failed => self.on_failure,
            AlertKind::ProviderDegraded => self.on_provider_degraded,
            AlertKind::Test => true,
        }
    }
}

/// Structured push-notification payload delivered to external alert services.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AlertEvent {
    pub kind: AlertKind,
    pub title: String,
    pub summary: String,
    pub fields: Vec<(String, String)>,
    pub poster_url: Option<String>,
    pub timestamp_ms: i64,
}

/// One configured outbound push notification channel.
#[async_trait]
pub trait AlertNotifier: Send + Sync {
    /// Stable provider identifier (`discord`, `telegram`, `ntfy`, `webhook`).
    fn provider_kind(&self) -> &'static str;

    /// Which lifecycle events this notifier subscribes to.
    fn triggers(&self) -> AlertTriggers;

    /// Delivers `event` to the remote push service.
    async fn notify(&self, event: &AlertEvent) -> Result<(), CoreError>;
}
