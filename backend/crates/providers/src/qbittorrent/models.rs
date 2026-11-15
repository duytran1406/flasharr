//! qBittorrent Web API response types (`specs/torrent-debrid.md` Q1, Q19-Q22).
//!
//! Every field is `#[serde(default)]` because qBittorrent adds fields between
//! versions and a missing one is not an error; unknown fields are ignored.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

/// One torrent as `/api/v2/torrents/info` reports it.
#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq)]
pub struct Torrent {
    #[serde(default)]
    pub hash: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub size: i64,
    #[serde(default)]
    pub progress: f64,
    #[serde(default)]
    pub dlspeed: i64,
    #[serde(default)]
    pub upspeed: i64,
    #[serde(default)]
    pub eta: i64,
    /// qBittorrent's own state word, for example `downloading` or `stalledUP`.
    #[serde(default)]
    pub state: String,
    #[serde(default)]
    pub category: String,
    /// Comma-separated tags.
    #[serde(default)]
    pub tags: String,
    #[serde(default)]
    pub save_path: String,
    /// The file or folder the torrent produced, once known.
    #[serde(default)]
    pub content_path: String,
    #[serde(default)]
    pub downloaded: i64,
    #[serde(default)]
    pub amount_left: i64,
    #[serde(default)]
    pub num_seeds: i64,
    #[serde(default)]
    pub num_leechs: i64,
    #[serde(default)]
    pub added_on: i64,
    #[serde(default)]
    pub completion_on: i64,
}

impl Torrent {
    /// True when qBittorrent carries this torrent's tags, comma-separated.
    pub fn has_tag(&self, tag: &str) -> bool {
        self.tags
            .split(',')
            .any(|candidate| candidate.trim() == tag)
    }
}

/// One `sync/maindata` answer (`Q14`): a delta, or a full update.
#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq)]
pub struct SyncData {
    /// The request id to send next. Only moves forward.
    #[serde(default)]
    pub rid: i64,
    #[serde(default)]
    pub full_update: bool,
    #[serde(default)]
    pub torrents: HashMap<String, Torrent>,
    /// Hashes the server removed since the last `rid`.
    #[serde(default)]
    pub torrents_removed: Vec<String>,
    /// The server's own counters; kept opaque.
    #[serde(default)]
    pub server_state: serde_json::Value,
    #[serde(default)]
    pub categories: serde_json::Value,
    #[serde(default)]
    pub tags: Vec<String>,
}

impl SyncData {
    /// Lower-cases every torrent key and fills in a missing `hash` from it, so
    /// the map and the row agree on the hash's case.
    pub fn normalize(&mut self) {
        let entries: Vec<(String, Torrent)> = std::mem::take(&mut self.torrents)
            .into_iter()
            .map(|(hash, mut torrent)| {
                if torrent.hash.is_empty() {
                    torrent.hash = hash.clone();
                }
                torrent.hash.make_ascii_lowercase();
                (torrent.hash.clone(), torrent)
            })
            .collect();
        self.torrents = entries.into_iter().collect();
        for hash in &mut self.torrents_removed {
            hash.make_ascii_lowercase();
        }
    }
}

/// `/api/v2/app/version` and `/api/v2/app/webapiVersion`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AppInfo {
    pub version: String,
    pub webapi_version: String,
}

/// `/api/v2/transfer/info` (`Q15`).
#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq)]
pub struct TransferInfo {
    #[serde(default)]
    pub dl_info_speed: i64,
    #[serde(default)]
    pub up_info_speed: i64,
    #[serde(default)]
    pub dl_info_data: i64,
    #[serde(default)]
    pub up_info_data: i64,
    #[serde(default)]
    pub connection_status: String,
    #[serde(default)]
    pub free_space_on_disk: i64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_torrent_hash_is_lower_cased_and_filled_in() {
        let mut sync: SyncData =
            serde_json::from_str(r#"{"rid":5,"torrents":{"ABCDEF": {"name":"x","progress":0.5}}}"#)
                .unwrap();
        sync.normalize();
        let torrent = sync.torrents.get("abcdef").unwrap();
        assert_eq!(torrent.hash, "abcdef");
        assert_eq!(sync.rid, 5);
    }

    #[test]
    fn removed_hashes_are_lower_cased() {
        let mut sync: SyncData =
            serde_json::from_str(r#"{"rid":6,"torrents_removed":["ABCDEF"]}"#).unwrap();
        sync.normalize();
        assert_eq!(sync.torrents_removed, vec!["abcdef".to_owned()]);
    }

    #[test]
    fn unknown_fields_do_not_fail_the_parse() {
        let torrent: Torrent = serde_json::from_str(
            r#"{"hash":"a","name":"n","brand_new_field":{"a":1},"state":"downloading"}"#,
        )
        .unwrap();
        assert_eq!(torrent.state, "downloading");
    }

    #[test]
    fn tags_are_matched_as_whole_words() {
        let torrent = Torrent {
            tags: "flasharr, other".into(),
            ..Torrent::default()
        };
        assert!(torrent.has_tag("flasharr"));
        assert!(!torrent.has_tag("flash"));
        assert!(!torrent.has_tag("oth"));
    }
}
