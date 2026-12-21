//! The `library` settings section: where finished files go (task M2-6).

use serde::{Deserialize, Serialize};

use super::SettingsSection;
use crate::{domain::FieldError, ports::LinkKind};

/// Where placement puts finished files, and how.
///
/// A root that is empty is not configured: files of that kind stay in the
/// download folder (`specs/placement-import.md` rule 2, last case).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct LibrarySettings {
    /// Absolute folder that holds one folder per movie. Empty: movies are not placed.
    pub movies_root: String,
    /// Absolute folder that holds one folder per series. Empty: episodes are not placed.
    pub series_root: String,
    /// How a downloaded file is put into the library. Files that an external
    /// client's downloads are never moved, whatever this says,
    /// so the client can keep seeding (`specs/placement-import.md` rule 33).
    pub link_kind: LinkKind,
    /// Where the download folder is visible to the program that reads the
    /// library (Sonarr, Radarr, a media server), when that differs from where
    /// Flasharr sees it. Symlinks point there (legacy `FLASHARR_SYMLINK_REAL_BASE`).
    /// The same path must also exist inside Flasharr's own container.
    pub symlink_real_base: Option<String>,
    /// Global switch for background automatic grabbing (wanted search, RSS sync,
    /// Fshare catalog delta sweep, expired delay-hold grabs, and failover retries).
    /// Defaults to `false` so fresh installs and migrations never download
    /// unexpectedly before the user reviews profiles, folders, and sources.
    pub auto_grab_enabled: bool,
}

impl Default for LibrarySettings {
    fn default() -> Self {
        Self {
            movies_root: String::new(),
            series_root: String::new(),
            link_kind: LinkKind::Move,
            symlink_real_base: None,
            auto_grab_enabled: false,
        }
    }
}

impl SettingsSection for LibrarySettings {
    const NAME: &'static str = "library";

    fn validate(&self) -> Vec<FieldError> {
        let mut problems = Vec::new();
        for (name, value) in [
            ("movies_root", self.movies_root.as_str()),
            ("series_root", self.series_root.as_str()),
        ] {
            if !value.trim().is_empty() {
                check_path(name, value, &mut problems);
            }
        }
        if let Some(base) = &self.symlink_real_base {
            check_path("symlink_real_base", base, &mut problems);
        }
        problems
    }
}

fn check_path(name: &str, value: &str, problems: &mut Vec<FieldError>) {
    let message = if !value.starts_with('/') {
        "Must be an absolute folder path."
    } else if value.split('/').any(|part| part == "..") {
        "Must not contain \"..\"."
    } else {
        return;
    };
    problems.push(FieldError {
        field: name.to_owned(),
        message: message.to_owned(),
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_valid_and_place_nothing() {
        let settings = LibrarySettings::default();
        assert!(settings.validate().is_empty());
        assert!(settings.movies_root.is_empty() && settings.series_root.is_empty());
        assert_eq!(settings.link_kind, LinkKind::Move);
        assert!(!settings.auto_grab_enabled);
    }

    #[test]
    fn paths_must_be_absolute_and_free_of_parent_components() {
        let bad = LibrarySettings {
            movies_root: "movies".into(),
            series_root: "/media/../etc".into(),
            symlink_real_base: Some("data".into()),
            ..LibrarySettings::default()
        };
        let fields: Vec<_> = bad.validate().into_iter().map(|p| p.field).collect();
        assert_eq!(fields, ["movies_root", "series_root", "symlink_real_base"]);
        let good = LibrarySettings {
            movies_root: "/media/Movies".into(),
            series_root: "/media/TV Shows/".into(),
            symlink_real_base: Some("/data/flasharr-download".into()),
            link_kind: LinkKind::Hardlink,
            auto_grab_enabled: true,
        };
        assert!(good.validate().is_empty());
    }

    #[test]
    fn the_link_kind_is_written_in_snake_case() {
        let json = serde_json::to_value(LibrarySettings::default()).unwrap();
        assert_eq!(json["link_kind"], "move");
        assert!(json["symlink_real_base"].is_null());
        assert_eq!(json["auto_grab_enabled"], false);
        let parsed: LibrarySettings = serde_json::from_value(serde_json::json!({
            "movies_root": "/m", "series_root": "", "link_kind": "hardlink",
            "symlink_real_base": null
        }))
        .unwrap();
        assert_eq!(parsed.link_kind, LinkKind::Hardlink);
        assert!(!parsed.auto_grab_enabled);
    }
}
