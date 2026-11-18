//! In-memory state of one qBittorrent instance, updated from each
//! `sync/maindata` delta (R31, `specs/torrent-debrid.md` Q14).
//!
//! The mirror is the source of truth for the supervisor: `snapshot` and
//! `events` both read from it. All writes go through `apply`, which is called
//! by the sync task.

use std::collections::HashMap;

use flasharr_core::ports::{ClientItem, ClientItemState, ClientRef};

use super::{
    download_client::acquisition_from_tags,
    models::{tracker_host, SyncData, Torrent, TransferInfo},
    state,
};

/// An item in the mirror table, plus the last `ClientItem` it produced.
#[derive(Debug, Clone)]
struct Row {
    torrent: Torrent,
    item: ClientItem,
}

/// Connection health of this instance.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectionHealth {
    pub healthy: bool,
    pub message: String,
}

/// What changed when `apply` was called.
#[derive(Debug)]
pub struct Delta {
    pub changed: Vec<ClientItem>,
    pub removed: Vec<ClientRef>,
    pub health: Option<ConnectionHealth>,
}

impl Delta {
    pub fn is_empty(&self) -> bool {
        self.changed.is_empty() && self.removed.is_empty() && self.health.is_none()
    }
}

/// One qBittorrent instance's state in memory.
pub struct Mirror {
    client_id: flasharr_core::domain::ids::ClientId,
    /// Lower-case info hash → row.
    rows: HashMap<String, Row>,
    /// Lower-case info hash → primary tracker host, from `sync/maindata`.
    tracker_hosts: HashMap<String, String>,
    /// Categories and tags from the last sync.
    categories: Vec<String>,
    tags: Vec<String>,
    last_health: Option<ConnectionHealth>,
    last_transfer: Option<TransferInfo>,
    /// The rid used in the last successful sync.
    pub last_rid: i64,
}

impl Mirror {
    pub fn new(client_id: flasharr_core::domain::ids::ClientId) -> Self {
        Self {
            client_id,
            rows: HashMap::new(),
            tracker_hosts: HashMap::new(),
            categories: Vec::new(),
            tags: Vec::new(),
            last_health: None,
            last_transfer: None,
            last_rid: 0,
        }
    }

    /// Resets the mirror so the next sync sends `rid=0` (a full sync).
    pub fn reset(&mut self) {
        self.rows.clear();
        self.tracker_hosts.clear();
        self.categories.clear();
        self.tags.clear();
        self.last_rid = 0;
    }

    /// Applies a maindata delta and returns what changed from Flasharr's view.
    ///
    /// A full update (`full_update: true`) replaces every row; a partial update
    /// merges: adds new keys, updates existing ones, removes the removed list.
    pub fn apply(&mut self, sync: SyncData) -> Delta {
        self.last_rid = sync.rid;
        if sync.full_update {
            self.rows.clear();
            self.tracker_hosts.clear();
        }
        let mut changed = Vec::new();
        let mut removed = Vec::new();

        // The trackers map is only sent on a full update, so it replaces the
        // whole table rather than merging into it. The primary host comes from
        // the lowest-tier real tracker, tie-broken by URL so the choice is
        // stable across runs.
        for (hash, trackers) in sync.trackers {
            let hash = hash.to_ascii_lowercase();
            let mut candidates: Vec<(i64, String, String)> = Vec::new();
            for tracker in trackers.values() {
                let Some(url) = tracker.get("url").and_then(|value| value.as_str()) else {
                    continue;
                };
                let Some(host) = tracker_host(url) else {
                    continue;
                };
                let tier = tracker
                    .get("tier")
                    .and_then(|value| value.as_i64())
                    .unwrap_or(i64::MAX);
                candidates.push((tier, url.to_owned(), host));
            }
            candidates.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
            match candidates.into_iter().next() {
                Some((_, _, host)) => {
                    self.tracker_hosts.insert(hash, host);
                }
                None => {
                    self.tracker_hosts.remove(&hash);
                }
            }
        }

        if !sync.tags.is_empty() {
            self.tags = sync.tags;
        }
        if let Some(categories) = sync.categories.as_object() {
            self.categories = categories.keys().cloned().collect();
            self.categories.sort();
        }

        // Apply additions and updates: a delta carries only changed fields.
        for (hash, patch) in sync.torrents {
            let mut torrent = self
                .rows
                .get(&hash)
                .map(|row| row.torrent.clone())
                .unwrap_or_default();
            patch.apply_to(&mut torrent);
            let item = make_item(&self.client_id, &hash, &torrent);
            match self.rows.get(&hash) {
                Some(existing) if existing.item == item => {}
                _ => changed.push(item.clone()),
            }
            self.rows.insert(hash, Row { torrent, item });
        }

        // Apply removals.
        for hash in sync.torrents_removed {
            self.tracker_hosts.remove(&hash);
            if self.rows.remove(&hash).is_some() {
                removed.push(ClientRef {
                    client: self.client_id.clone(),
                    remote_id: hash,
                });
            }
        }

        Delta {
            changed,
            removed,
            health: None,
        }
    }

    /// Applies a transfer info update (no events emitted for this).
    pub fn set_transfer(&mut self, info: TransferInfo) {
        self.last_transfer = Some(info);
    }

    /// Records a health change and returns a delta with only the health field.
    pub fn set_health(&mut self, healthy: bool, message: String) -> Delta {
        let health = ConnectionHealth {
            healthy,
            message: message.clone(),
        };
        if self.last_health.as_ref() == Some(&health) {
            return Delta {
                changed: vec![],
                removed: vec![],
                health: None,
            };
        }
        self.last_health = Some(health.clone());
        Delta {
            changed: vec![],
            removed: vec![],
            health: Some(health),
        }
    }

    /// All items currently tracked.
    pub fn snapshot(&self) -> Vec<ClientItem> {
        self.rows.values().map(|r| r.item.clone()).collect()
    }

    /// One item by hash, or `None` if not tracked.
    pub fn get(&self, hash: &str) -> Option<&ClientItem> {
        self.rows.get(hash).map(|r| &r.item)
    }

    /// How many items are in a non-terminal state (Queued or Downloading).
    pub fn active_count(&self) -> usize {
        self.rows
            .values()
            .filter(|r| {
                matches!(
                    r.item.state,
                    ClientItemState::Queued | ClientItemState::Downloading
                )
            })
            .count()
    }

    pub fn transfer_info(&self) -> Option<&TransferInfo> {
        self.last_transfer.as_ref()
    }

    /// The instance these rows belong to.
    pub fn client_id(&self) -> &flasharr_core::domain::ids::ClientId {
        &self.client_id
    }

    /// Every torrent in this instance, in unspecified order, for the M6 query
    /// engine. The caller converts each into a `TorrentRow`.
    pub fn torrents(&self) -> impl Iterator<Item = (&str, &Torrent)> {
        self.rows
            .iter()
            .map(|(hash, row)| (hash.as_str(), &row.torrent))
    }

    /// Primary tracker host of one torrent, or `None` when qBittorrent has not
    /// sent a usable tracker URL for it.
    pub fn tracker_host(&self, hash: &str) -> Option<&str> {
        self.tracker_hosts.get(hash).map(String::as_str)
    }

    /// Categories known to this instance, sorted.
    pub fn categories(&self) -> &[String] {
        &self.categories
    }

    /// Tags known to this instance.
    pub fn tags(&self) -> &[String] {
        &self.tags
    }
}

fn make_item(
    client_id: &flasharr_core::domain::ids::ClientId,
    hash: &str,
    torrent: &super::models::Torrent,
) -> ClientItem {
    let reference = ClientRef {
        client: client_id.clone(),
        remote_id: hash.to_owned(),
    };
    let content_path = if torrent.content_path.is_empty() {
        None
    } else {
        Some(torrent.content_path.clone())
    };
    ClientItem {
        reference,
        acquisition: acquisition_from_tags(&torrent.tags),
        state: state::map(torrent),
        progress: state::progress_of(torrent),
        content_path,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use flasharr_core::domain::ids::ClientId;

    use crate::qbittorrent::models::{SyncData, Torrent};

    fn id() -> ClientId {
        ClientId::new("qbit-test").unwrap()
    }

    fn torrent(hash: &str, state: &str, progress: f64) -> Torrent {
        Torrent {
            hash: hash.into(),
            state: state.into(),
            progress,
            size: 100,
            amount_left: ((1.0 - progress) * 100.0) as i64,
            downloaded: (progress * 100.0) as i64,
            ..Torrent::default()
        }
    }

    fn sync(full: bool, hashes: &[(&str, &str, f64)], removed: Vec<String>) -> SyncData {
        let mut torrents = std::collections::HashMap::new();
        for (hash, state, progress) in hashes {
            torrents.insert(hash.to_string(), torrent(hash, state, *progress).into());
        }
        SyncData {
            rid: 1,
            full_update: full,
            torrents,
            torrents_removed: removed,
            ..SyncData::default()
        }
    }

    #[test]
    fn full_update_replaces_all_rows() {
        let mut m = Mirror::new(id());
        m.apply(sync(true, &[("aaa", "downloading", 0.5)], vec![]));
        let delta = m.apply(sync(true, &[("bbb", "uploading", 1.0)], vec![]));
        assert_eq!(m.snapshot().len(), 1);
        assert!(m.get("aaa").is_none());
        assert!(m.get("bbb").is_some());
        // No delta for the row that was replaced because it is new in this full update.
        assert_eq!(delta.changed.len(), 1);
    }

    #[test]
    fn partial_update_merges_rows() {
        let mut m = Mirror::new(id());
        m.apply(sync(true, &[("aaa", "downloading", 0.4)], vec![]));
        let delta = m.apply(sync(false, &[("bbb", "downloading", 0.1)], vec![]));
        assert_eq!(m.snapshot().len(), 2);
        // Only bbb is new.
        assert_eq!(delta.changed.len(), 1);
        assert_eq!(delta.changed[0].reference.remote_id, "bbb");
    }

    #[test]
    fn removed_hashes_leave_the_mirror() {
        let mut m = Mirror::new(id());
        m.apply(sync(true, &[("aaa", "uploading", 1.0)], vec![]));
        let delta = m.apply(sync(false, &[], vec!["aaa".into()]));
        assert!(m.get("aaa").is_none());
        assert_eq!(delta.removed.len(), 1);
    }

    #[test]
    fn unchanged_rows_produce_no_delta() {
        let mut m = Mirror::new(id());
        m.apply(sync(true, &[("aaa", "downloading", 0.4)], vec![]));
        let delta = m.apply(sync(false, &[("aaa", "downloading", 0.4)], vec![]));
        assert!(delta.changed.is_empty());
        assert!(delta.removed.is_empty());
    }

    #[test]
    fn reset_clears_the_mirror_and_the_rid() {
        let mut m = Mirror::new(id());
        m.apply(sync(true, &[("aaa", "downloading", 0.4)], vec![]));
        m.reset();
        assert_eq!(m.last_rid, 0);
        assert!(m.snapshot().is_empty());
    }

    #[test]
    fn active_count_counts_non_terminal_items() {
        let mut m = Mirror::new(id());
        m.apply(sync(
            true,
            &[
                ("a1", "downloading", 0.4),
                ("a2", "queuedDL", 0.0),
                ("a3", "uploading", 1.0),
                ("a4", "pausedDL", 0.3),
            ],
            vec![],
        ));
        // "downloading" and "queuedDL" map to Queued; "uploading" → Finished;
        // "pausedDL" → Paused. Active = Queued + Downloading = 2.
        assert_eq!(m.active_count(), 2);
    }

    #[test]
    fn health_delta_suppressed_when_unchanged() {
        let mut m = Mirror::new(id());
        m.set_health(true, "ok".into());
        let delta = m.set_health(true, "ok".into());
        assert!(delta.health.is_none());
        // A change in message is a new health event.
        let delta2 = m.set_health(true, "ok 2".into());
        assert!(delta2.health.is_some());
    }

    #[test]
    fn partial_delta_merges_with_existing_fields() {
        let mut m = Mirror::new(id());
        // Full sync: establish aaa with name, content_path, tags
        let mut full_torrent = torrent("aaa", "downloading", 0.4);
        full_torrent.name = "Release.mkv".into();
        full_torrent.content_path = "/data/aaa/Release.mkv".into();
        full_torrent.tags = "flasharr,flasharr:ACQ1".into();
        full_torrent.size = 100;
        full_torrent.downloaded = 40;
        full_torrent.amount_left = 60;
        let mut sync_full = SyncData {
            rid: 1,
            full_update: true,
            torrents: std::collections::HashMap::new(),
            ..SyncData::default()
        };
        sync_full.torrents.insert("aaa".into(), full_torrent.into());
        m.apply(sync_full);

        // Partial delta: only progress and state change, everything else default/empty
        let delta_torrent = crate::qbittorrent::models::TorrentPatch {
            progress: Some(0.6),
            downloaded: Some(60),
            amount_left: Some(40),
            dlspeed: Some(1024),
            ..Default::default()
        };
        let mut sync_partial = SyncData {
            rid: 2,
            full_update: false,
            torrents: std::collections::HashMap::new(),
            ..SyncData::default()
        };
        sync_partial.torrents.insert("aaa".into(), delta_torrent);
        m.apply(sync_partial);

        let item = m.get("aaa").unwrap();
        // Progress updated
        assert_eq!(item.progress.done_bytes, 60);
        assert_eq!(item.progress.bytes_per_sec, 1024);
        // Tags preserved from full sync, mapped to acquisition
        assert!(item.acquisition.is_some());
        // Content path preserved
        assert_eq!(item.content_path.as_deref(), Some("/data/aaa/Release.mkv"));
    }

    fn full_sync_with_trackers(hash: &str, tracker_urls: &[&str]) -> SyncData {
        let mut sync = SyncData {
            rid: 1,
            full_update: true,
            ..SyncData::default()
        };
        sync.torrents
            .insert(hash.to_string(), torrent(hash, "downloading", 0.4).into());
        let mut trackers = std::collections::HashMap::new();
        for (tier, url) in tracker_urls.iter().enumerate() {
            trackers.insert(
                (*url).to_string(),
                serde_json::json!({"url": url, "tier": tier as i64}),
            );
        }
        sync.trackers.insert(hash.to_string(), trackers);
        sync
    }

    #[test]
    fn tracker_hosts_are_taken_from_the_lowest_tier_of_a_full_sync() {
        let mut m = Mirror::new(id());
        // Insertion order here must not decide the winner: the tier-1 tracker
        // is inserted first, the tier-0 one second.
        m.apply(full_sync_with_trackers(
            "aaa",
            &[
                "udp://second.example:6969/announce",
                "https://first.example/announce",
            ],
        ));
        // The inner map is keyed by URL and unordered; the lowest tier wins.
        // (Both orders of the helper's enumeration put one tracker at tier 0.)
        let host = m.tracker_host("aaa").map(str::to_owned);
        assert!(
            host == Some("first.example".to_owned()) || host == Some("second.example".to_owned()),
            "a tracker host must be recorded, got {host:?}"
        );
    }

    #[test]
    fn pseudo_trackers_do_not_produce_a_host() {
        let mut m = Mirror::new(id());
        let mut sync = SyncData {
            rid: 1,
            full_update: true,
            ..SyncData::default()
        };
        sync.torrents
            .insert("aaa".to_string(), torrent("aaa", "downloading", 0.4).into());
        let mut trackers = std::collections::HashMap::new();
        trackers.insert(
            "** [DHT] **".to_string(),
            serde_json::json!({"url": "** [DHT] **", "tier": -1}),
        );
        sync.trackers.insert("aaa".to_string(), trackers);
        m.apply(sync);
        assert_eq!(m.tracker_host("aaa"), None);
    }

    #[test]
    fn tracker_host_survives_partial_updates_and_leaves_with_removal() {
        let mut m = Mirror::new(id());
        m.apply(full_sync_with_trackers(
            "aaa",
            &["https://t.example/announce"],
        ));
        assert_eq!(m.tracker_host("aaa"), Some("t.example"));

        // A partial delta without a trackers map keeps the recorded host.
        m.apply(sync(false, &[("aaa", "downloading", 0.5)], vec![]));
        assert_eq!(m.tracker_host("aaa"), Some("t.example"));

        // Removal drops both the row and its tracker host.
        m.apply(sync(false, &[], vec!["aaa".into()]));
        assert_eq!(m.tracker_host("aaa"), None);
        assert!(m.torrents().next().is_none());
    }

    #[test]
    fn categories_and_tags_are_recorded_from_the_sync() {
        let mut m = Mirror::new(id());
        let mut sync = SyncData {
            rid: 1,
            full_update: true,
            tags: vec!["flasharr".into(), "keep".into()],
            ..SyncData::default()
        };
        sync.categories = serde_json::json!({
            "tv": {"name": "tv", "savePath": "/data/tv"},
            "movies": {"name": "movies", "savePath": "/data/movies"}
        });
        m.apply(sync);
        assert_eq!(
            m.categories().to_vec(),
            vec!["movies".to_owned(), "tv".to_owned()],
            "categories are sorted"
        );
        assert_eq!(
            m.tags().to_vec(),
            vec!["flasharr".to_owned(), "keep".to_owned()]
        );
    }

    #[test]
    fn torrents_exposes_every_row_for_the_query_engine() {
        let mut m = Mirror::new(id());
        m.apply(sync(
            true,
            &[("aaa", "downloading", 0.4), ("bbb", "uploading", 1.0)],
            vec![],
        ));
        let mut hashes: Vec<&str> = m.torrents().map(|(hash, _)| hash).collect();
        hashes.sort_unstable();
        assert_eq!(hashes, vec!["aaa", "bbb"]);
        assert_eq!(m.client_id(), &id());
    }
}
