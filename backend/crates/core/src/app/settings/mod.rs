//! Typed settings sections (`adr/0006`).
//!
//! A section is a serde struct with defaults and its own validation. It is stored
//! as JSON text under its name. Secrets never live in a section: they go to the
//! [`crate::ports::SecretStore`].

mod library;
mod outside_lists;
mod sections;
mod service;

pub use library::LibrarySettings;
pub use outside_lists::{OutsideListEntry, OutsideListKind, OutsideListsSettings};
pub use sections::{check_http_url, GeneralSettings, SettingsSection};
pub use service::SettingsService;
