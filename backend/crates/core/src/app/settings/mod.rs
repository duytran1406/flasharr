//! Typed settings sections (`adr/0006`).
//!
//! A section is a serde struct with defaults and its own validation. It is stored
//! as JSON text under its name. Secrets never live in a section: they go to the
//! [`crate::ports::SecretStore`].

mod dubbing;
mod library;
mod outside_lists;
mod sections;
mod service;

pub use dubbing::{
    DubbingSettings, DEFAULT_DUBBING_AUTO_APPROVE, DEFAULT_DUBBING_AUTO_APPROVE_MAX_UNKNOWN_BPS,
    DEFAULT_DUBBING_AUTO_DUB_ENABLED, DEFAULT_DUBBING_LANGUAGE, DEFAULT_DUBBING_MIX_MODE,
    DEFAULT_DUBBING_MODEL, DEFAULT_DUBBING_OUTPUT_MODE, DEFAULT_DUBBING_URL,
};
pub use library::LibrarySettings;
pub use outside_lists::{OutsideListEntry, OutsideListKind, OutsideListsSettings};
pub use sections::{check_http_url, GeneralSettings, SettingsSection};
pub use service::SettingsService;
