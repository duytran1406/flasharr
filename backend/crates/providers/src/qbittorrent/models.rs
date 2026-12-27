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
    pub infohash_v1: String,
    #[serde(default)]
    pub infohash_v2: String,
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
    #[serde(default)]
    pub ratio: f64,
    #[serde(default)]
    pub seeding_time: i64,
}

impl Torrent {
    /// True when qBittorrent carries this torrent's tags, comma-separated.
    pub fn has_tag(&self, tag: &str) -> bool {
        self.tags
            .split(',')
            .any(|candidate| candidate.trim() == tag)
    }
}

/// A torrent as `sync/maindata` sends it: only the fields that changed are
/// present, so absence (`None`) means "unchanged", not "zero".
#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq)]
pub struct TorrentPatch {
    pub hash: Option<String>,
    pub infohash_v1: Option<String>,
    pub infohash_v2: Option<String>,
    pub name: Option<String>,
    pub size: Option<i64>,
    pub progress: Option<f64>,
    pub dlspeed: Option<i64>,
    pub upspeed: Option<i64>,
    pub eta: Option<i64>,
    pub state: Option<String>,
    pub category: Option<String>,
    pub tags: Option<String>,
    pub save_path: Option<String>,
    pub content_path: Option<String>,
    pub downloaded: Option<i64>,
    pub amount_left: Option<i64>,
    pub num_seeds: Option<i64>,
    pub num_leechs: Option<i64>,
    pub added_on: Option<i64>,
    pub completion_on: Option<i64>,
    pub ratio: Option<f64>,
    pub seeding_time: Option<i64>,
}

impl TorrentPatch {
    /// Writes the present fields over `torrent`.
    pub fn apply_to(self, torrent: &mut Torrent) {
        macro_rules! set {
            ($($f:ident),*) => { $(if let Some(v) = self.$f { torrent.$f = v; })* };
        }
        set!(
            hash,
            infohash_v1,
            infohash_v2,
            name,
            size,
            progress,
            dlspeed,
            upspeed,
            eta,
            state,
            category,
            tags,
            save_path,
            content_path,
            downloaded,
            amount_left,
            num_seeds,
            num_leechs,
            added_on,
            completion_on,
            ratio,
            seeding_time
        );
    }
}

impl From<Torrent> for TorrentPatch {
    fn from(t: Torrent) -> Self {
        Self {
            hash: Some(t.hash),
            infohash_v1: Some(t.infohash_v1),
            infohash_v2: Some(t.infohash_v2),
            name: Some(t.name),
            size: Some(t.size),
            progress: Some(t.progress),
            dlspeed: Some(t.dlspeed),
            upspeed: Some(t.upspeed),
            eta: Some(t.eta),
            state: Some(t.state),
            category: Some(t.category),
            tags: Some(t.tags),
            save_path: Some(t.save_path),
            content_path: Some(t.content_path),
            downloaded: Some(t.downloaded),
            amount_left: Some(t.amount_left),
            num_seeds: Some(t.num_seeds),
            num_leechs: Some(t.num_leechs),
            added_on: Some(t.added_on),
            completion_on: Some(t.completion_on),
            ratio: Some(t.ratio),
            seeding_time: Some(t.seeding_time),
        }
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
    pub torrents: HashMap<String, TorrentPatch>,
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
    /// The `trackers` field of `sync/maindata` maps a tracker URL to the list
    /// of torrent hashes using it (the inverse of what the inspector needs).
    /// It is kept opaque: the mirror derives the per-torrent tracker host from
    /// `torrents/trackers` on demand. Typing it strictly would reject real
    /// payloads and break the whole sync.
    #[serde(default)]
    pub trackers: serde_json::Value,
}

impl SyncData {
    /// Lower-cases every torrent key and fills in a missing `hash` from it, so
    /// the map and the row agree on the hash's case.
    pub fn normalize(&mut self) {
        let entries: Vec<(String, TorrentPatch)> = std::mem::take(&mut self.torrents)
            .into_iter()
            .map(|(key, mut torrent)| {
                let hash = torrent
                    .hash
                    .take()
                    .filter(|hash| !hash.is_empty())
                    .unwrap_or(key)
                    .to_ascii_lowercase();
                torrent.hash = Some(hash.clone());
                (hash, torrent)
            })
            .collect();
        self.torrents = entries.into_iter().collect();
        for hash in &mut self.torrents_removed {
            hash.make_ascii_lowercase();
        }
    }
}

/// One file in a torrent, as `/api/v2/torrents/files` reports it.
#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq)]
pub struct TorrentFile {
    #[serde(default)]
    pub index: i64,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub size: i64,
    #[serde(default)]
    pub progress: f64,
    /// 0 = skip, 1 = normal, 6 = high, 7 = maximum.
    #[serde(default)]
    pub priority: i8,
    #[serde(default)]
    pub is_seed: bool,
    /// `[first, last]` piece indices; kept for the inspector's detail line.
    #[serde(default)]
    pub piece_range: Vec<i64>,
    #[serde(default)]
    pub availability: f64,
}

/// One tracker, as `/api/v2/torrents/trackers` reports it.
#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq)]
pub struct TorrentTracker {
    #[serde(default)]
    pub url: String,
    /// 0 = disabled, 1 = not contacted, 2 = working, 3 = updating, 4 = not working.
    #[serde(default)]
    pub status: i64,
    /// Tracker tier, or -1 for the DHT/PeX/LSD pseudo-entries.
    #[serde(default)]
    pub tier: i64,
    #[serde(default)]
    pub num_peers: i64,
    #[serde(default)]
    pub num_seeds: i64,
    #[serde(default)]
    pub num_leeches: i64,
    #[serde(default)]
    pub num_downloaded: i64,
    #[serde(default)]
    pub msg: String,
}

impl TorrentTracker {
    /// True for the DHT, PeX and LSD pseudo-entries qBittorrent interleaves
    /// with real trackers (`** [DHT] **`, `** [PeX] **`, `** [LSD] **`).
    pub fn is_pseudo(&self) -> bool {
        self.url.starts_with("**")
    }

    /// The host of a real tracker URL, or `None` for a pseudo-entry.
    pub fn host(&self) -> Option<String> {
        tracker_host(&self.url)
    }
}

/// One peer, as `/api/v2/sync/torrentPeers` reports it.
#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq)]
pub struct TorrentPeer {
    #[serde(default)]
    pub ip: String,
    #[serde(default)]
    pub port: i64,
    #[serde(default)]
    pub client: String,
    #[serde(default)]
    pub progress: f64,
    #[serde(default, rename = "dl_speed")]
    pub dl_speed: i64,
    #[serde(default, rename = "up_speed")]
    pub up_speed: i64,
    #[serde(default)]
    pub downloaded: i64,
    #[serde(default)]
    pub uploaded: i64,
    #[serde(default)]
    pub connection: String,
    #[serde(default)]
    pub flags: String,
    #[serde(default, rename = "flags_desc")]
    pub flags_desc: String,
    #[serde(default)]
    pub relevance: f64,
    #[serde(default)]
    pub country: String,
    #[serde(default, rename = "country_code")]
    pub country_code: String,
}

/// The body of `/api/v2/sync/torrentPeers`.
#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
pub struct PeersData {
    #[serde(default)]
    pub peers: HashMap<String, TorrentPeer>,
    /// `show_flags`/`rid` differ between versions; kept for the caller's cache.
    #[serde(default)]
    pub rid: i64,
    #[serde(default)]
    pub full_update: bool,
    #[serde(default)]
    pub peers_removed: Vec<String>,
}

/// Extracts the host from a tracker URL. `None` for the DHT/PeX/LSD
/// pseudo-entries and for anything that is not a URL with an authority.
///
/// Lives here rather than in the client so the mirror can call it while
/// folding a sync delta, and so it is unit-tested next to the model.
pub fn tracker_host(url: &str) -> Option<String> {
    let url = url.trim();
    if url.is_empty() || url.starts_with("**") {
        return None;
    }
    // Scheme and host are case-insensitive; lower-case before matching schemes.
    let url = url.to_ascii_lowercase();
    let after_scheme = url
        .strip_prefix("http://")
        .or_else(|| url.strip_prefix("https://"))
        .or_else(|| url.strip_prefix("udp://"))
        .or_else(|| url.strip_prefix("ws://"))
        .or_else(|| url.strip_prefix("wss://"))?;
    let authority = after_scheme.split('/').next()?;
    // Drop userinfo (`user:pass@host`) and the port.
    let authority = authority.rsplit('@').next()?;
    let host = authority.split(':').next()?;
    if host.is_empty() {
        None
    } else {
        Some(host.to_ascii_lowercase())
    }
}

/// `/api/v2/app/version` and `/api/v2/app/webapiVersion`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AppInfo {
    pub version: String,
    pub webapi_version: String,
}

/// `/api/v2/torrents/properties?hash=<hash>`.
#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq)]
pub struct TorrentProperties {
    #[serde(default)]
    pub save_path: String,
    #[serde(default)]
    pub piece_size: i64,
    #[serde(default)]
    pub pieces_have: i64,
    #[serde(default)]
    pub pieces_num: i64,
    #[serde(default)]
    pub total_downloaded: i64,
    #[serde(default)]
    pub total_uploaded: i64,
    #[serde(default)]
    pub total_size: i64,
    #[serde(default)]
    pub share_ratio: f64,
    #[serde(default)]
    pub dl_speed: i64,
    #[serde(default)]
    pub up_speed: i64,
    #[serde(default)]
    pub is_private: bool,
    #[serde(default)]
    pub nb_connections: i64,
    #[serde(default)]
    pub seeds: i64,
    #[serde(default)]
    pub peers: i64,
}

/// Strips query strings and userinfo from a tracker URL so passkeys and
/// credentials are never exposed in API responses or logs.
pub fn redact_tracker_url(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.starts_with("**") {
        return trimmed.to_owned();
    }
    let Ok(mut parsed) = reqwest::Url::parse(trimmed) else {
        return trimmed.split('?').next().unwrap_or(trimmed).to_owned();
    };
    if !parsed.username().is_empty() {
        let _ = parsed.set_username("");
    }
    if parsed.password().is_some() {
        let _ = parsed.set_password(None);
    }
    parsed.set_query(None);
    parsed.set_fragment(None);
    parsed.to_string()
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
        assert_eq!(torrent.hash, Some("abcdef".to_owned()));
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

    #[test]
    fn tracker_host_is_extracted_from_common_schemes() {
        assert_eq!(
            tracker_host("https://tracker.example/announce"),
            Some("tracker.example".to_owned())
        );
        assert_eq!(
            tracker_host("udp://tracker.example:6969/announce"),
            Some("tracker.example".to_owned())
        );
        assert_eq!(
            tracker_host("http://user:pass@tracker.example/announce"),
            Some("tracker.example".to_owned())
        );
        assert_eq!(
            tracker_host("HTTPS://Tracker.Example/announce"),
            Some("tracker.example".to_owned())
        );
    }

    #[test]
    fn tracker_host_ignores_pseudo_entries_and_junk() {
        assert_eq!(tracker_host("** [DHT] **"), None);
        assert_eq!(tracker_host("** [PeX] **"), None);
        assert_eq!(tracker_host(""), None);
        assert_eq!(tracker_host("not a url"), None);
        assert_eq!(tracker_host("magnet:?xt=urn:btih:abc"), None);
    }

    #[test]
    fn a_tracker_flags_its_pseudo_entries() {
        let pseudo: TorrentTracker =
            serde_json::from_str(r#"{"url":"** [LSD] **","tier":-1}"#).unwrap();
        assert!(pseudo.is_pseudo());
        assert_eq!(pseudo.host(), None);
        let real: TorrentTracker =
            serde_json::from_str(r#"{"url":"https://t.example/announce","tier":0}"#).unwrap();
        assert!(!real.is_pseudo());
        assert_eq!(real.host(), Some("t.example".to_owned()));
    }

    #[test]
    fn inspector_models_parse_their_wire_shapes() {
        let file: TorrentFile = serde_json::from_str(
            r#"{"index":0,"name":"movie.mkv","size":1000,"progress":0.5,"priority":7,"is_seed":false,"piece_range":[0,9],"availability":1.5}"#,
        )
        .unwrap();
        assert_eq!(file.priority, 7);
        assert_eq!(file.piece_range, vec![0, 9]);

        let peer: TorrentPeer = serde_json::from_str(
            r#"{"ip":"10.0.0.1","port":6881,"client":"qBittorrent/5.0.0","progress":0.9,"dl_speed":1024,"up_speed":512,"connection":"BT","flags":"uH","flags_desc":"desc","country":"Vietnam","country_code":"vn"}"#,
        )
        .unwrap();
        assert_eq!(peer.dl_speed, 1024);
        assert_eq!(peer.flags_desc, "desc");

        let peers: PeersData = serde_json::from_str(
            r#"{"rid":3,"full_update":true,"peers":{"10.0.0.1:6881":{"ip":"10.0.0.1","port":6881}},"peers_removed":["10.0.0.2:6882"]}"#,
        )
        .unwrap();
        assert_eq!(peers.peers.len(), 1);
        assert_eq!(peers.peers_removed, vec!["10.0.0.2:6882".to_owned()]);
    }
}
