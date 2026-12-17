//! The `downloads` settings section, and the task that applies it to a running
//! engine whenever it changes.

use std::sync::Arc;

use flasharr_core::{
    app::{events::EventBus, settings::SettingsSection, settings::SettingsService},
    domain::{event::DomainEvent, FieldError},
};
use serde::{Deserialize, Serialize};
use tokio::sync::broadcast::error::RecvError;
use tokio_util::sync::CancellationToken;

use crate::client::Engine;

/// Lowest and highest number of downloads that may run at the same time.
pub const MIN_CONCURRENT: u32 = 1;
pub const MAX_CONCURRENT: u32 = 10;
/// Highest speed limit accepted, in KiB/s (about 10 GB/s).
pub const MAX_SPEED_LIMIT_KIB: u32 = 10_000_000;
/// Highest BitTorrent seed ratio limit accepted (`100.0x`).
pub const MAX_SEED_RATIO: f64 = 100.0;
/// Highest BitTorrent seed duration limit accepted (`43,200` minutes = 30 days).
pub const MAX_SEED_TIME_MINUTES: u32 = 43_200;

/// Where the engine writes, how many files it fetches at once, how fast, and
/// how long native BitTorrent jobs continue seeding after placement (ADR 0020 P0.1).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DownloadSettings {
    /// Absolute folder that holds every acquisition's folder.
    pub download_root: String,
    /// Downloads running at the same time, 1 to 10. The legacy default was 3
    /// (`specs/acquisition.md` rule 10).
    pub max_concurrent: u32,
    /// Total speed limit for all downloads in KiB/s; `None` means unlimited.
    pub speed_limit_kib: Option<u32>,
    /// Connections per segmented file, 1 to 16 (ADR-0018). 1 disables
    /// multi-connection downloads.
    pub segments_per_file: u8,
    /// The smallest remaining range a segmented connection hands over, in
    /// KiB (the steal-half floor).
    pub max_reassign_kib: u32,
    /// Grow the number of segments automatically as a transfer speeds up.
    /// The switch is stored for the UI; activation is deferred (ADR-0018).
    pub auto_speed_up: bool,
    /// Target post-completion BitTorrent upload/download ratio (`0.0` disables ratio goal).
    pub seed_ratio_limit: f64,
    /// Target post-completion BitTorrent seed time in minutes (`0` disables time goal).
    pub seed_time_minutes: u32,
    /// Remove `<download_root>/<acq_id>/` staging files once seeding stops (only when
    /// files were placed into `/movies` or `/tv`, preserving standalone torrents).
    pub cleanup_staging_on_seed_stop: bool,
}

impl Default for DownloadSettings {
    fn default() -> Self {
        Self {
            download_root: "/appData/downloads".to_owned(),
            max_concurrent: 3,
            speed_limit_kib: None,
            segments_per_file: 4,
            max_reassign_kib: 512,
            auto_speed_up: false,
            seed_ratio_limit: 1.0,
            seed_time_minutes: 0,
            cleanup_staging_on_seed_stop: true,
        }
    }
}

impl SettingsSection for DownloadSettings {
    const NAME: &'static str = "downloads";

    fn validate(&self) -> Vec<FieldError> {
        let mut problems = Vec::new();
        let root = self.download_root.trim();
        if root.is_empty() || !root.starts_with('/') {
            problems.push(field("download_root", "Must be an absolute folder path."));
        } else if root.split('/').any(|part| part == "..") {
            problems.push(field("download_root", "Must not contain \"..\"."));
        }
        if !(MIN_CONCURRENT..=MAX_CONCURRENT).contains(&self.max_concurrent) {
            problems.push(field("max_concurrent", "Must be 1 to 10."));
        }
        if !(1..=16).contains(&self.segments_per_file) {
            problems.push(field(
                "segments_per_file",
                "Must be 1 to 16 connections per file.",
            ));
        }
        if self.max_reassign_kib < 64 || self.max_reassign_kib > 65536 {
            problems.push(field("max_reassign_kib", "Must be 64 to 65536 KiB."));
        }
        if let Some(limit) = self.speed_limit_kib {
            if !(1..=MAX_SPEED_LIMIT_KIB).contains(&limit) {
                problems.push(field(
                    "speed_limit_kib",
                    "Must be at least 1 KiB/s, or empty for no limit.",
                ));
            }
        }
        if !self.seed_ratio_limit.is_finite()
            || !(0.0..=MAX_SEED_RATIO).contains(&self.seed_ratio_limit)
        {
            problems.push(field("seed_ratio_limit", "Must be between 0.0 and 100.0."));
        }
        if self.seed_time_minutes > MAX_SEED_TIME_MINUTES {
            problems.push(field(
                "seed_time_minutes",
                "Must be 0 to 43200 minutes (30 days).",
            ));
        }
        problems
    }
}

fn field(name: &str, message: &str) -> FieldError {
    FieldError {
        field: name.to_owned(),
        message: message.to_owned(),
    }
}

/// Applies the stored `downloads` section to the engine at start and after every
/// change, until `cancel` fires. A missed event (a lagging receiver) reloads too.
pub async fn follow_settings(
    engine: Arc<Engine>,
    settings: Arc<SettingsService>,
    bus: Arc<EventBus>,
    cancel: CancellationToken,
) {
    let mut events = bus.receiver();
    apply_stored(&engine, &settings).await;
    loop {
        let event = tokio::select! {
            () = cancel.cancelled() => return,
            event = events.recv() => event,
        };
        match event {
            Ok(envelope) => {
                if matches!(&envelope.event, DomainEvent::SettingsChanged { section } if section == DownloadSettings::NAME)
                {
                    apply_stored(&engine, &settings).await;
                }
            }
            Err(RecvError::Lagged(_)) => apply_stored(&engine, &settings).await,
            Err(RecvError::Closed) => return,
        }
    }
}

async fn apply_stored(engine: &Engine, settings: &SettingsService) {
    match settings.get::<DownloadSettings>().await {
        Ok(values) => engine.apply_settings(&values),
        Err(error) => {
            tracing::warn!(%error, "cannot read the downloads settings; keeping the current ones");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with(change: impl FnOnce(&mut DownloadSettings)) -> DownloadSettings {
        let mut settings = DownloadSettings::default();
        change(&mut settings);
        settings
    }

    #[test]
    fn defaults_are_valid() {
        assert!(DownloadSettings::default().validate().is_empty());
    }

    #[test]
    fn concurrency_zero_and_above_ten_are_rejected() {
        for bad in [0, 11, u32::MAX] {
            let problems = with(|s| s.max_concurrent = bad).validate();
            assert_eq!(problems.len(), 1, "{bad}");
            assert_eq!(problems[0].field, "max_concurrent");
        }
        for good in [1, 3, 10] {
            assert!(with(|s| s.max_concurrent = good).validate().is_empty());
        }
    }

    #[test]
    fn negative_concurrency_is_not_accepted_from_json() {
        let parsed = serde_json::from_str::<DownloadSettings>(r#"{"max_concurrent": -1}"#);
        assert!(parsed.is_err());
    }

    #[test]
    fn the_root_must_be_absolute_and_stay_put() {
        for bad in ["", "downloads", "/data/../etc"] {
            let problems = with(|s| s.download_root = bad.to_owned()).validate();
            assert_eq!(problems[0].field, "download_root", "{bad}");
        }
    }

    #[test]
    fn a_speed_limit_of_zero_is_rejected() {
        assert_eq!(
            with(|s| s.speed_limit_kib = Some(0)).validate()[0].field,
            "speed_limit_kib"
        );
        assert!(with(|s| s.speed_limit_kib = Some(512))
            .validate()
            .is_empty());
    }

    #[test]
    fn seed_ratio_and_time_limits_are_validated() {
        for bad_ratio in [-0.1, 100.1, f64::NAN, f64::INFINITY] {
            let problems = with(|s| s.seed_ratio_limit = bad_ratio).validate();
            assert_eq!(problems.len(), 1);
            assert_eq!(problems[0].field, "seed_ratio_limit");
        }
        assert!(with(|s| {
            s.seed_ratio_limit = 0.0;
            s.seed_time_minutes = 2880;
        })
        .validate()
        .is_empty());
        assert_eq!(
            with(|s| s.seed_time_minutes = MAX_SEED_TIME_MINUTES + 1).validate()[0].field,
            "seed_time_minutes"
        );
    }
}
