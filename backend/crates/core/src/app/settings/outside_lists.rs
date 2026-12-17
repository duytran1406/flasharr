//! External watchlist auto-sync settings section (`outside_lists`: `TMDB`, `Trakt`, `MDBList` — ADR 0020 P0.5).
//!
//! Stored in the `STRICT` `settings` table (`0001_init.sql`) under section `"outside_lists"`
//! so upgrades remain rollback-safe with existing v3.0.0 databases and changes automatically
//! broadcast `SettingsChanged { section: "outside_lists" }` over `/api/ws`.

use serde::{Deserialize, Serialize};

use super::SettingsSection;
use crate::domain::FieldError;

/// Supported external watchlist providers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OutsideListKind {
    TmdbList,
    TraktList,
    Mdblist,
}

impl OutsideListKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::TmdbList => "tmdb_list",
            Self::TraktList => "trakt_list",
            Self::Mdblist => "mdblist",
        }
    }
}

/// One configured external watchlist subscription.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OutsideListEntry {
    pub id: i64,
    pub name: String,
    pub kind: OutsideListKind,
    /// List ID, slug (`user/list`), or full URL (`TMDB`, `Trakt`, `MDBList`).
    pub list_ref: String,
    /// `"movie"` or `"series"`.
    pub media_kind: String,
    pub root_folder_id: i64,
    pub quality_profile_id: i64,
    pub monitor_scope: String,
    pub search_on_add: bool,
    /// Polling interval in hours (`1..=168`, default `6`).
    pub sync_interval_hours: u32,
    pub enabled: bool,
    pub last_synced_at: Option<i64>,
    pub last_sync_count: u32,
    pub last_error: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
}

/// Typed `outside_lists` settings section persisted in `settings`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct OutsideListsSettings {
    pub next_id: i64,
    pub items: Vec<OutsideListEntry>,
}

impl OutsideListsSettings {
    /// Returns enabled watchlists whose `last_synced_at` is absent or older than `sync_interval_hours`.
    pub fn due_for_sync(&self, now_ms: i64) -> Vec<OutsideListEntry> {
        self.items
            .iter()
            .filter(|entry| {
                if !entry.enabled {
                    return false;
                }
                match entry.last_synced_at {
                    None => true,
                    Some(last) => {
                        let interval_ms = i64::from(entry.sync_interval_hours.max(1)) * 3_600_000;
                        now_ms.saturating_sub(last) >= interval_ms
                    }
                }
            })
            .cloned()
            .collect()
    }
}

impl SettingsSection for OutsideListsSettings {
    const NAME: &'static str = "outside_lists";

    fn validate(&self) -> Vec<FieldError> {
        let mut errors = Vec::new();
        for (idx, item) in self.items.iter().enumerate() {
            if item.name.trim().is_empty() {
                errors.push(FieldError {
                    field: format!("items[{idx}].name"),
                    message: "Watchlist name must not be empty.".to_owned(),
                });
            }
            if item.list_ref.trim().is_empty() {
                errors.push(FieldError {
                    field: format!("items[{idx}].list_ref"),
                    message: "Watchlist URL or ID must not be empty.".to_owned(),
                });
            }
            if !matches!(item.media_kind.as_str(), "movie" | "series") {
                errors.push(FieldError {
                    field: format!("items[{idx}].media_kind"),
                    message: "media_kind must be 'movie' or 'series'.".to_owned(),
                });
            }
            if !(1..=168).contains(&item.sync_interval_hours) {
                errors.push(FieldError {
                    field: format!("items[{idx}].sync_interval_hours"),
                    message: "Sync interval must be between 1 and 168 hours.".to_owned(),
                });
            }
        }
        errors
    }
}
