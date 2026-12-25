//! TorBox response types (`specs/torrent-debrid.md` T5, T12, T25).

use serde::{Deserialize, Serialize};

fn deserialize_null_default<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    T: Default + Deserialize<'de>,
    D: serde::Deserializer<'de>,
{
    Ok(Option::<T>::deserialize(deserializer)?.unwrap_or_default())
}

/// One file in a TorBox torrent manifest.
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
pub struct TorBoxFile {
    #[serde(default)]
    pub id: u64,
    pub name: String,
    #[serde(default)]
    pub short_name: Option<String>,
    #[serde(default)]
    pub size: u64,
    #[serde(default)]
    pub mimetype: Option<String>,
}

/// One cache hit.
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
pub struct CacheHit {
    pub hash: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub size: u64,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub files: Vec<TorBoxFile>,
}

/// A torrent's state and its manifest.
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
pub struct TorrentDetails {
    pub id: u64,
    #[serde(default)]
    pub hash: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub size: u64,
    #[serde(rename = "download_state")]
    pub state: String,
    #[serde(default)]
    pub download_finished: bool,
    #[serde(default)]
    pub download_present: bool,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub files: Vec<TorBoxFile>,
}

impl TorrentDetails {
    /// True when the torrent is cached or completed, the download is present,
    /// and every file has a size and a name (T12, FIX T13: no deadline here;
    /// the caller sets the readiness wait as its own setting).
    pub fn is_ready(&self) -> bool {
        let state = self.state.trim().to_ascii_lowercase();
        (state == "cached" || (state == "completed" && self.download_finished))
            && self.download_present
            && !self.files.is_empty()
            && self
                .files
                .iter()
                .all(|file| file.size > 0 && !file.name.trim().is_empty())
    }

    /// A terminal failure state, or `None`.
    pub fn terminal_error(&self) -> Option<String> {
        let state = self.state.trim().to_ascii_lowercase();
        matches!(
            state.as_str(),
            "error" | "reported missing" | "incomplete" | "expired"
        )
        .then(|| format!("TorBox torrent {} entered terminal state {state}", self.id))
    }
}

/// The account profile shown in Settings (T25). Never holds an identifier or a
/// credential.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
pub struct Profile {
    pub email: String,
    pub plan: u8,
    pub is_subscribed: bool,
    #[serde(default)]
    pub premium_expires_at: Option<String>,
}

/// The common envelope every TorBox response uses.
#[derive(Debug, Deserialize)]
pub(crate) struct ResponseEnvelope {
    pub success: bool,
    #[serde(default)]
    pub error: Option<String>,
    #[serde(default)]
    pub detail: Option<String>,
    #[serde(default)]
    pub data: serde_json::Value,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cached_torrent_with_a_complete_manifest_is_ready() {
        let torrent = TorrentDetails {
            id: 42,
            hash: String::new(),
            name: String::new(),
            size: 0,
            state: "cached".into(),
            download_finished: false,
            download_present: true,
            files: vec![TorBoxFile {
                id: 7,
                name: "movie.mkv".into(),
                short_name: None,
                size: 99,
                mimetype: None,
            }],
        };
        assert!(torrent.is_ready());
        assert!(torrent.terminal_error().is_none());
    }

    #[test]
    fn completed_needs_finished_and_a_present_manifest() {
        let mut torrent = TorrentDetails {
            id: 42,
            hash: String::new(),
            name: String::new(),
            size: 0,
            state: "completed".into(),
            download_finished: false,
            download_present: true,
            files: vec![TorBoxFile {
                id: 7,
                name: "movie.mkv".into(),
                short_name: None,
                size: 99,
                mimetype: None,
            }],
        };
        assert!(!torrent.is_ready());
        torrent.download_finished = true;
        assert!(torrent.is_ready());
        torrent.download_present = false;
        assert!(!torrent.is_ready());
        torrent.download_present = true;
        torrent.files.clear();
        assert!(!torrent.is_ready());
    }

    #[test]
    fn a_zero_size_or_unnamed_file_is_not_ready() {
        let mut torrent = TorrentDetails {
            id: 1,
            hash: String::new(),
            name: String::new(),
            size: 0,
            state: "cached".into(),
            download_finished: false,
            download_present: true,
            files: vec![TorBoxFile {
                id: 7,
                name: "movie.mkv".into(),
                short_name: None,
                size: 0,
                mimetype: None,
            }],
        };
        assert!(!torrent.is_ready());
        torrent.files[0].size = 99;
        torrent.files[0].name = "  ".into();
        assert!(!torrent.is_ready());
    }

    #[test]
    fn a_terminal_state_is_named() {
        let torrent = TorrentDetails {
            id: 9,
            hash: String::new(),
            name: String::new(),
            size: 0,
            state: "reported missing".into(),
            download_finished: false,
            download_present: false,
            files: vec![],
        };
        assert!(torrent
            .terminal_error()
            .unwrap()
            .contains("reported missing"));
    }

    #[test]
    fn cache_hit_tolerates_missing_file_id_and_null_files() {
        let json = r#"{"hash":"abc","name":"Pack S01","size":100,"files":[{"name":"Pack S01/S01E01.mkv","size":50}]}"#;
        let hit: CacheHit = serde_json::from_str(json).unwrap();
        assert_eq!(hit.files.len(), 1);
        assert_eq!(hit.files[0].id, 0);
        assert_eq!(hit.files[0].name, "Pack S01/S01E01.mkv");

        let null_json = r#"{"hash":"def","name":"Pack S02","size":0,"files":null}"#;
        let null_hit: CacheHit = serde_json::from_str(null_json).unwrap();
        assert!(null_hit.files.is_empty());
    }

    #[test]
    fn a_profile_never_serializes_extra_fields() {
        let json = r#"{"email":"user@example.com","plan":2,"is_subscribed":true,"id":7,"settings":{"api_key":"secret"}}"#;
        let profile: Profile = serde_json::from_str(json).unwrap();
        assert_eq!(profile.email, "user@example.com");
        let output = serde_json::to_string(&profile).unwrap();
        assert!(!output.contains("secret"));
        assert!(!output.contains("settings"));
        assert!(!output.contains("\"id\""));
    }
}
