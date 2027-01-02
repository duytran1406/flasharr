//! In-memory state of one qBittorrent instance, updated from each
//! `sync/maindata` delta (R31, `specs/torrent-debrid.md` Q14).
//!
//! The mirror is the source of truth for the supervisor: `snapshot` and
//! `events` both read from it. All writes go through `apply`, which is called
//! by the sync task.

use std::collections::HashMap;

use flasharr_core::ports::{ClientFileSnapshot, ClientItem, ClientItemState, ClientRef};

use super::{
    download_client::acquisition_from_tags,
    models::{SyncData, Torrent, TorrentFile, TransferInfo},
    settings::PathMap,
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
    path_map: Option<PathMap>,
    /// Lower-case info hash → row.
    rows: HashMap<String, Row>,
    /// Lower-case info hash → primary tracker host, from `sync/maindata`.
    tracker_hosts: HashMap<String, String>,
    /// Lower-case info hash → latest per-file progress snapshots from `torrents/files`.
    file_snapshots: HashMap<String, Vec<ClientFileSnapshot>>,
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
        Self::with_path_map(client_id, None)
    }

    pub fn with_path_map(
        client_id: flasharr_core::domain::ids::ClientId,
        path_map: Option<PathMap>,
    ) -> Self {
        Self {
            client_id,
            path_map,
            rows: HashMap::new(),
            tracker_hosts: HashMap::new(),
            file_snapshots: HashMap::new(),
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
        self.file_snapshots.clear();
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
            self.file_snapshots.retain(|h, _| sync.torrents.contains_key(h));
        }
        let mut changed = Vec::new();
        let mut removed = Vec::new();

        // qBittorrent's `trackers` field maps tracker URL → list of torrent
        // hashes (the inverse of what the inspector needs). It is kept opaque
        // in `SyncData`; the per-torrent tracker host comes from
        // `torrents/trackers` on demand (see the route's inspector tab).
        // Leaving `tracker_hosts` empty here means the tracker facet stays
        // unpopulated until a follow-up pass resolves them per hash.
        let _ = &sync.trackers;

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
            let files = self.file_snapshots.get(&hash).cloned().unwrap_or_default();
            let item = make_item(
                &self.client_id,
                self.path_map.as_ref(),
                &hash,
                &torrent,
                files,
            );
            match self.rows.get(&hash) {
                Some(existing) if existing.item == item => {}
                _ => changed.push(item.clone()),
            }
            self.rows.insert(hash, Row { torrent, item });
        }

        // Apply removals.
        for hash in sync.torrents_removed {
            self.tracker_hosts.remove(&hash);
            self.file_snapshots.remove(&hash);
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

    /// Updates cached per-file progress snapshots for `hash` and rebuilds the
    /// tracked `ClientItem`. Returns `Some(item)` only when the item changed so
    /// redundant events are suppressed.
    pub fn set_files(&mut self, hash: &str, files: Vec<ClientFileSnapshot>) -> Option<ClientItem> {
        let key = hash.trim().to_ascii_lowercase();
        let row = self.rows.get_mut(&key)?;
        self.file_snapshots.insert(key.clone(), files.clone());
        let item = make_item(
            &self.client_id,
            self.path_map.as_ref(),
            &key,
            &row.torrent,
            files,
        );
        if row.item == item {
            None
        } else {
            row.item = item.clone();
            Some(item)
        }
    }

    /// Converts qBittorrent `/api/v2/torrents/files` entries into normalized
    /// [`ClientFileSnapshot`] values relative to the torrent's content directory.
    pub fn files_to_snapshots(root: &str, files: &[TorrentFile]) -> Vec<ClientFileSnapshot> {
        let wrapper = root.trim().replace('\\', "/");
        let wrapper_prefix = (!wrapper.is_empty()).then(|| format!("{}/", wrapper.trim_end_matches('/')));
        files
            .iter()
            .filter_map(|file| {
                let raw = file.name.trim().replace('\\', "/");
                let cleaned = raw.trim_start_matches("./").trim_start_matches('/');
                if cleaned.is_empty() || cleaned.contains('\0') {
                    return None;
                }
                let relative = wrapper_prefix
                    .as_deref()
                    .and_then(|prefix| cleaned.strip_prefix(prefix))
                    .filter(|rest| !rest.is_empty())
                    .unwrap_or(cleaned);
                if relative
                    .split('/')
                    .any(|seg| seg.is_empty() || seg == "." || seg == "..")
                {
                    return None;
                }
                let total = u64::try_from(file.size.max(0)).unwrap_or(0);
                let ratio = if file.progress.is_finite() {
                    file.progress.clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let done_bytes = ((total as f64) * ratio).round().clamp(0.0, total as f64) as u64;
                let selected = file.priority != 0;
                let ready = selected && total > 0 && ratio >= 1.0;
                let index = usize::try_from(file.index).ok();
                Some(ClientFileSnapshot {
                    name: relative.to_owned(),
                    index,
                    total_bytes: Some(total),
                    done_bytes,
                    selected,
                    ready,
                })
            })
            .collect()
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
    path_map: Option<&PathMap>,
    hash: &str,
    torrent: &super::models::Torrent,
    files: Vec<ClientFileSnapshot>,
) -> ClientItem {
    let reference = ClientRef {
        client: client_id.clone(),
        remote_id: hash.to_owned(),
    };
    let content_path = if torrent.content_path.is_empty() {
        None
    } else {
        Some(match path_map {
            Some(map) => map.translate(&torrent.content_path),
            None => torrent.content_path.clone(),
        })
    };
    let title = (!torrent.name.trim().is_empty()).then(|| torrent.name.trim().to_owned());
    let acquisition = acquisition_from_tags(&torrent.tags);
    let mut state = state::map(torrent);
    // maindata can finish before torrents/files. Neither events nor recovery
    // snapshots may start placement with an empty or stale file list.
    if acquisition.is_some()
        && state == ClientItemState::Finished
        && (files.is_empty()
            || files
                .iter()
                .any(|f| f.selected && !f.ready && f.total_bytes != Some(0)))
    {
        state = ClientItemState::Downloading;
    }
    ClientItem {
        reference,
        acquisition,
        state,
        progress: state::progress_of(torrent),
        content_path,
        files,
        title,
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

    /// A `sync/maindata` payload in the shape qBittorrent really sends, where
    /// `trackers` maps tracker URL → list of torrent hashes. The mirror keeps
    /// that field opaque, so the only thing under test is that it parses.
    #[test]
    fn a_real_trackers_payload_parses_and_leaves_the_host_unset() {
        let mut m = Mirror::new(id());
        let mut sync = SyncData {
            rid: 1,
            full_update: true,
            ..SyncData::default()
        };
        sync.torrents
            .insert("aaa".to_string(), torrent("aaa", "downloading", 0.4).into());
        sync.trackers = serde_json::json!({
            "https://first.example/announce": ["aaa", "bbb"],
            "** [DHT] **": ["aaa"]
        });
        m.apply(sync);

        // The host is resolved per hash through `torrents/trackers` by the
        // inspector route, never derived from this field.
        assert_eq!(m.tracker_host("aaa"), None);
        // The torrent itself still arrived, which is what the field used to
        // break: a strict type rejected the payload and left the mirror empty.
        assert!(m.get("aaa").is_some());
    }

    #[test]
    fn removal_clears_the_tracker_host() {
        let mut m = Mirror::new(id());
        m.apply(sync(true, &[("aaa", "downloading", 0.4)], vec![]));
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

    #[test]
    fn files_to_snapshots_strips_wrapper_prefix_and_computes_bytes_and_selection() {
        let raw = vec![
            TorrentFile {
                index: 0,
                name: "Pursuit.of.Jade.S01/01.mp4".into(),
                size: 1000,
                progress: 0.917,
                priority: 1,
                ..TorrentFile::default()
            },
            TorrentFile {
                index: 1,
                name: "Pursuit.of.Jade.S01/02.mp4".into(),
                size: 500,
                progress: 1.0,
                priority: 1,
                ..TorrentFile::default()
            },
            TorrentFile {
                index: 2,
                name: "Pursuit.of.Jade.S01/sample.mp4".into(),
                size: 200,
                progress: 0.0,
                priority: 0,
                ..TorrentFile::default()
            },
        ];
        let snaps = Mirror::files_to_snapshots("Pursuit.of.Jade.S01", &raw);
        assert_eq!(snaps.len(), 3);
        assert_eq!(snaps[0].name, "01.mp4");
        assert_eq!(snaps[0].index, Some(0));
        assert_eq!(snaps[0].done_bytes, 917);
        assert!(snaps[0].selected && !snaps[0].ready);
        assert_eq!(snaps[1].name, "02.mp4");
        assert_eq!(snaps[1].done_bytes, 500);
        assert!(snaps[1].selected && snaps[1].ready);
        assert_eq!(snaps[2].name, "sample.mp4");
        assert!(!snaps[2].selected && !snaps[2].ready);
    }

    #[test]
    fn set_files_emits_only_on_change_and_survives_partial_sync() {
        let mut m = Mirror::new(id());
        m.apply(sync(true, &[("aaa", "downloading", 0.5)], vec![]));
        let snap = Mirror::files_to_snapshots(
            "Show",
            &[TorrentFile {
                index: 0,
                name: "Show/01.mp4".into(),
                size: 1000,
                progress: 0.5,
                priority: 1,
                ..TorrentFile::default()
            }],
        );
        let first = m.set_files("aaa", snap.clone()).expect("first set emits");
        assert_eq!(first.files.len(), 1);
        assert_eq!(first.files[0].done_bytes, 500);
        assert!(m.set_files("aaa", snap).is_none(), "identical files suppressed");

        // Partial maindata update without files retains cached file snapshots
        let d = m.apply(sync(false, &[("aaa", "downloading", 0.6)], vec![]));
        assert_eq!(d.changed.len(), 1);
        assert_eq!(d.changed[0].files.len(), 1);
        assert_eq!(d.changed[0].files[0].done_bytes, 500);
    }
}
