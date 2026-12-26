//! Putting finished files into the library (task M2-6).
//!
//! [`plan`] is pure: it turns an acquisition, its files and the settings into a
//! list of moves. [`Placement`] carries the moves out through
//! [`crate::ports::FileOps`] and reports what happened to every file.
//!
//! Requesting and confirming an import with Sonarr or Radarr is not here; it
//! arrives with M5.

mod config;
mod naming;
mod placement;
mod plan;
mod step;

pub mod confirm;
pub mod evaluate;
pub mod service;

#[cfg(test)]
mod confirm_tests;
#[cfg(test)]
mod service_tests;
#[cfg(test)]
mod test_support;

pub use config::{ExistingTitleTarget, FixedConfig, PlacementConfig, PlacementConfigSource};
pub use naming::{
    classify, episode_number, is_inside, normalize_video_extension, sanitize_name, sanitize_title,
    title_with_year, FileKind, VIDEO_EXTENSIONS,
};
pub use placement::{
    FileOutcome, FilePlacement, InspectedMove, InspectedMoveStatus, Placement,
    PlacementInspection, PlacementOutcome, PlacementReport,
};
pub use plan::{
    download_folder, plan, plan_with_target_folder, NotApplicable, Plan, PlanOutcome, PlannedMove,
    Rejected, SkipReason, Skipped,
};
