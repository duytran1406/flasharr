//! Built-in queue hygiene for qBittorrent (replaces external Cleanuparr for
//! Flasharr-managed torrents).
//!
//! Three core guards — **strictly scoped to `flasharr:`-tagged torrents** so
//! manually added torrents are never touched:
//! 1. **Malware / Dangerous File Guard**: inspects torrent file lists once
//!    metadata arrives and deletes torrents containing dangerous executable or
//!    script extensions (`.lnk`, `.exe`, `.scr`, `.ps1`, `.arj`, …) or zero
//!    playable video files, emitting `ClientItemState::Errored(Permanent)` so
//!    Flasharr blocklists and fails over automatically.
//! 2. **Stalled / Slow Queue Cleaner**: tracks consecutive low-speed / stalled
//!    strikes across `sweep()` calls with a cooldown; once both
//!    `stall_max_strikes` and `stall_timeout` are exceeded, removes the torrent
//!    and emits `ClientItemState::Errored(Unavailable)` for automatic failover.
//! 3. **Post-Import Seed / Ratio Cleanup**: once a finished `flasharr:` torrent
//!    meets `max_seed_ratio` or `max_seed_minutes`, removes the torrent entry
//!    (`delete_files: false` by default so imported hardlinks are never risked).

use std::{
    collections::{HashMap, HashSet},
    time::{Duration, Instant},
};

use flasharr_core::{
    domain::{
        ids::ClientId,
        release::file_select::{find_dangerous_files, has_playable_video},
        ErrorClass,
    },
    ports::{ClientEvent, ClientItem, ClientItemState, ClientRef},
};

use super::{client::QBitClient, download_client::acquisition_from_tags, models::Torrent, state};

/// Minimum interval between automated cleanup sweeps inside `QBitSync`.
pub const DEFAULT_SWEEP_INTERVAL: Duration = Duration::from_secs(60);

/// Minimum gap between consecutive stall strikes for the same torrent so rapid
/// 2 s sync polls never burn strikes prematurely.
const DEFAULT_STRIKE_COOLDOWN: Duration = Duration::from_secs(60);

/// Default minimum download speed threshold below which an active download
/// counts as stalled (`1 KiB/s`).
pub const DEFAULT_STALL_MIN_SPEED_BPS: i64 = 1024;

/// Configurable hygiene policy for one qBittorrent instance.
#[derive(Debug, Clone, PartialEq)]
pub struct QBitCleanupPolicy {
    /// Block and delete `flasharr:` torrents containing dangerous extensions or
    /// no playable video files. Enabled by default.
    pub malware_guard_enabled: bool,
    /// Minutes a `flasharr:` download must remain stalled before removal.
    /// `0` disables stalled queue cleanup.
    pub stall_timeout_mins: u64,
    /// Consecutive slow/stalled sweep strikes required before removal.
    /// `0` disables stalled queue cleanup.
    pub stall_max_strikes: u32,
    /// Speed threshold (`bytes/sec`) below which a downloading/queued torrent
    /// accrues a stall strike.
    pub stall_min_speed_bps: i64,
    /// Optional share ratio threshold after completion to remove the torrent
    /// entry (`delete_files: false`). `None` disables ratio-based cleanup.
    pub max_seed_ratio: Option<f64>,
    /// Optional seeding duration threshold (minutes) after completion to remove
    /// the torrent entry (`delete_files: false`). `None` disables time cleanup.
    pub max_seed_minutes: Option<u64>,
    /// Cooldown between stall strikes (exposed for deterministic unit tests).
    pub strike_cooldown: Duration,
}

impl Default for QBitCleanupPolicy {
    fn default() -> Self {
        Self {
            malware_guard_enabled: true,
            stall_timeout_mins: 15,
            stall_max_strikes: 3,
            stall_min_speed_bps: DEFAULT_STALL_MIN_SPEED_BPS,
            max_seed_ratio: None,
            max_seed_minutes: None,
            strike_cooldown: DEFAULT_STRIKE_COOLDOWN,
        }
    }
}

#[derive(Debug, Clone)]
struct StallTracker {
    first_stalled_at: Instant,
    last_strike_at: Instant,
    strikes: u32,
}

/// Action decided for a single torrent during a hygiene sweep.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CleanupAction {
    /// Torrent contains dangerous extensions or no playable video files.
    BlockMalware { reason: String },
    /// Torrent stayed stalled/slow past both strike count and timeout.
    RemoveStalled { reason: String },
    /// Finished torrent reached configured ratio or seeding-time limit.
    RemoveCompletedSeed { reason: String },
}

/// Stateful per-instance cleaner driven by `QBitSync`.
#[derive(Debug)]
pub struct QBitCleaner {
    policy: QBitCleanupPolicy,
    /// Hashes whose file list has already been inspected and cleared.
    verified_clean: HashSet<String>,
    /// Per-hash stall strike state.
    stall_trackers: HashMap<String, StallTracker>,
    last_sweep_at: Option<Instant>,
}

impl QBitCleaner {
    pub fn new(policy: QBitCleanupPolicy) -> Self {
        Self {
            policy,
            verified_clean: HashSet::new(),
            stall_trackers: HashMap::new(),
            last_sweep_at: None,
        }
    }

    /// True when enough time has elapsed since the previous sweep.
    pub fn is_due(&self, now: Instant, interval: Duration) -> bool {
        self.last_sweep_at
            .is_none_or(|prev| now.saturating_duration_since(prev) >= interval)
    }

    /// Inspects a torrent's file list and returns a malware/non-video verdict.
    pub fn evaluate_files(paths: &[String]) -> Option<String> {
        if paths.is_empty() {
            return None;
        }
        let dangerous = find_dangerous_files(paths);
        if !dangerous.is_empty() {
            let preview = dangerous
                .iter()
                .take(3)
                .map(String::as_str)
                .collect::<Vec<_>>()
                .join(", ");
            return Some(format!(
                "Blocked torrent containing dangerous file(s): {preview}"
            ));
        }
        if !has_playable_video(paths) {
            return Some("Blocked torrent containing no playable video files.".to_owned());
        }
        None
    }

    /// Runs one hygiene pass over all mirror torrents, returning `ClientEvent`s
    /// for the sync loop to emit (errors trigger automatic blocklist + failover).
    pub async fn sweep(
        &mut self,
        client_id: &ClientId,
        client: &QBitClient,
        torrents: &[Torrent],
        now: Instant,
    ) -> Vec<ClientEvent> {
        self.last_sweep_at = Some(now);
        let mut live_hashes: HashSet<String> = HashSet::new();
        let mut events = Vec::new();

        for torrent in torrents {
            let hash = torrent.hash.trim().to_ascii_lowercase();
            if hash.is_empty() {
                continue;
            }
            live_hashes.insert(hash.clone());

            // Invariant: NEVER touch manually added torrents outside Flasharr.
            let Some(acquisition) = acquisition_from_tags(&torrent.tags) else {
                continue;
            };

            let mut action = None;

            // 1. Malware / dangerous-file guard (once metadata is available).
            if self.policy.malware_guard_enabled
                && !self.verified_clean.contains(&hash)
                && !matches!(state::map(torrent), ClientItemState::Paused)
            {
                if let Ok(files) = client.torrent_files(&hash).await {
                    if !files.is_empty() {
                        let paths: Vec<String> = files.into_iter().map(|f| f.name).collect();
                        if let Some(reason) = Self::evaluate_files(&paths) {
                            action = Some(CleanupAction::BlockMalware { reason });
                        } else {
                            self.verified_clean.insert(hash.clone());
                        }
                    }
                }
            }

            // 2. Stalled / slow queue cleaner (only active incomplete downloads).
            if action.is_none() {
                action = self.evaluate_stall(&hash, torrent, now);
            }

            // 3. Post-import seed ratio / time cleanup (entry only, keep files).
            if action.is_none() {
                action = self.evaluate_seed(torrent);
            }

            let Some(action) = action else {
                continue;
            };

            let reference = ClientRef {
                client: client_id.clone(),
                remote_id: hash.clone(),
            };
            let title = (!torrent.name.is_empty()).then(|| torrent.name.clone());
            match action {
                CleanupAction::BlockMalware { reason } => {
                    tracing::warn!(%hash, %acquisition, %reason, "qBittorrent cleaner: deleting malicious/non-video torrent");
                    let _ = client.delete_bulk(&[hash.as_str()], true).await;
                    self.forget_hash(&hash);
                    events.push(error_event(
                        reference,
                        acquisition,
                        title,
                        reason,
                        ErrorClass::Permanent,
                    ));
                }
                CleanupAction::RemoveStalled { reason } => {
                    tracing::warn!(%hash, %acquisition, %reason, "qBittorrent cleaner: removing stalled torrent for failover");
                    let _ = client.delete_bulk(&[hash.as_str()], true).await;
                    self.forget_hash(&hash);
                    events.push(error_event(
                        reference,
                        acquisition,
                        title,
                        reason,
                        ErrorClass::Unavailable,
                    ));
                }
                CleanupAction::RemoveCompletedSeed { reason } => {
                    tracing::info!(%hash, %acquisition, %reason, "qBittorrent cleaner: removing finished torrent entry (keeping files)");
                    if let Err(err) = client.delete_bulk(&[hash.as_str()], false).await {
                        tracing::warn!(%hash, %err, "qBittorrent cleaner: failed to remove finished seed");
                    } else {
                        self.forget_hash(&hash);
                        events.push(ClientEvent::Removed(reference));
                    }
                }
            }
        }

        self.verified_clean.retain(|h| live_hashes.contains(h));
        self.stall_trackers.retain(|h, _| live_hashes.contains(h));
        events
    }

    fn evaluate_stall(
        &mut self,
        hash: &str,
        torrent: &Torrent,
        now: Instant,
    ) -> Option<CleanupAction> {
        if self.policy.stall_max_strikes == 0 || self.policy.stall_timeout_mins == 0 {
            self.stall_trackers.remove(hash);
            return None;
        }
        let mapped = state::map(torrent);
        let word = torrent.state.trim().to_ascii_lowercase();
        let is_stalled_candidate = matches!(
            mapped,
            ClientItemState::Queued | ClientItemState::Downloading
        ) && torrent.progress < 1.0
            && (word == "stalleddl" || torrent.dlspeed < self.policy.stall_min_speed_bps)
            && !matches!(
                word.as_str(),
                "checkingdl" | "checkingresumedata" | "allocating" | "moving"
            );

        if !is_stalled_candidate {
            self.stall_trackers.remove(hash);
            return None;
        }

        let entry = self
            .stall_trackers
            .entry(hash.to_owned())
            .or_insert(StallTracker {
                first_stalled_at: now,
                last_strike_at: now,
                strikes: 1,
            });
        if now.saturating_duration_since(entry.last_strike_at) >= self.policy.strike_cooldown {
            entry.strikes = entry.strikes.saturating_add(1);
            entry.last_strike_at = now;
        }

        let elapsed = now.saturating_duration_since(entry.first_stalled_at);
        let timeout = Duration::from_secs(self.policy.stall_timeout_mins.saturating_mul(60));
        if entry.strikes >= self.policy.stall_max_strikes && elapsed >= timeout {
            let mins = elapsed.as_secs() / 60;
            let strikes = entry.strikes;
            return Some(CleanupAction::RemoveStalled {
                reason: format!(
                    "Torrent stalled below {} B/s for {} min ({} strikes); removed for failover.",
                    self.policy.stall_min_speed_bps, mins, strikes
                ),
            });
        }
        None
    }

    fn evaluate_seed(&self, torrent: &Torrent) -> Option<CleanupAction> {
        if !matches!(state::map(torrent), ClientItemState::Finished) {
            return None;
        }
        if let Some(max_ratio) = self.policy.max_seed_ratio {
            if max_ratio > 0.0 && torrent.ratio >= max_ratio {
                return Some(CleanupAction::RemoveCompletedSeed {
                    reason: format!(
                        "Seeding ratio {:.2} reached limit {:.2}.",
                        torrent.ratio, max_ratio
                    ),
                });
            }
        }
        if let Some(max_mins) = self.policy.max_seed_minutes {
            if max_mins > 0 && torrent.seeding_time >= (max_mins as i64).saturating_mul(60) {
                return Some(CleanupAction::RemoveCompletedSeed {
                    reason: format!(
                        "Seeding time {} min reached limit {} min.",
                        torrent.seeding_time / 60,
                        max_mins
                    ),
                });
            }
        }
        None
    }

    fn forget_hash(&mut self, hash: &str) {
        self.verified_clean.remove(hash);
        self.stall_trackers.remove(hash);
    }
}

fn error_event(
    reference: ClientRef,
    acquisition: flasharr_core::domain::ids::AcquisitionId,
    title: Option<String>,
    message: String,
    class: ErrorClass,
) -> ClientEvent {
    ClientEvent::Changed(ClientItem {
        reference,
        acquisition: Some(acquisition),
        title,
        state: ClientItemState::Errored { message, class },
        progress: flasharr_core::domain::event::Progress {
            done_bytes: 0,
            total_bytes: None,
            bytes_per_sec: 0,
        },
        content_path: None,
        files: Vec::new(),
    })
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use axum::{
        routing::{get, post},
        Router,
    };
    use tokio::net::TcpListener;

    use super::*;

    async fn mock_qbit(files_json: &'static str) -> (String, Arc<Mutex<Vec<(String, String)>>>) {
        let deleted = Arc::new(Mutex::new(Vec::new()));
        let del_store = Arc::clone(&deleted);
        let router = Router::new()
            .route(
                "/api/v2/torrents/files",
                get(move || async move { files_json }),
            )
            .route(
                "/api/v2/torrents/delete",
                post(move |body: String| {
                    let store = Arc::clone(&del_store);
                    async move {
                        store.lock().unwrap().push(("delete".into(), body));
                        "Ok."
                    }
                }),
            );
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let _ = axum::serve(listener, router).await;
        });
        (format!("http://{addr}"), deleted)
    }

    fn torrent(hash: &str, tags: &str, state: &str, dlspeed: i64) -> Torrent {
        Torrent {
            hash: hash.into(),
            tags: tags.into(),
            state: state.into(),
            dlspeed,
            size: 1000,
            amount_left: 500,
            progress: 0.5,
            ..Torrent::default()
        }
    }

    #[tokio::test]
    async fn ignores_manual_torrents_without_flasharr_tag() {
        let (base, deleted) =
            mock_qbit(r#"[{"index":0,"name":"Fake.Movie.mkv.lnk","size":100}]"#).await;
        let client = QBitClient::without_auth(&base).unwrap();
        let mut cleaner = QBitCleaner::new(QBitCleanupPolicy::default());
        let cid = ClientId::new("qbittorrent:test").unwrap();

        let manual = torrent("aaaa", "movies", "downloading", 0);
        let events = cleaner
            .sweep(&cid, &client, &[manual], Instant::now())
            .await;
        assert!(events.is_empty());
        assert!(deleted.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn malware_guard_deletes_dangerous_torrent_and_emits_permanent_error() {
        let (base, deleted) = mock_qbit(
            r#"[{"index":0,"name":"Movie.2026.1080p.mkv.lnk","size":100},{"index":1,"name":"readme.txt","size":10}]"#,
        )
        .await;
        let client = QBitClient::without_auth(&base).unwrap();
        let mut cleaner = QBitCleaner::new(QBitCleanupPolicy::default());
        let cid = ClientId::new("qbittorrent:test").unwrap();

        let bad = torrent("bbbb", "flasharr,flasharr:ACQ1", "downloading", 50_000);
        let events = cleaner.sweep(&cid, &client, &[bad], Instant::now()).await;
        assert_eq!(events.len(), 1);
        assert!(matches!(
            &events[0],
            ClientEvent::Changed(item)
                if matches!(&item.state, ClientItemState::Errored { class: ErrorClass::Permanent, .. })
        ));
        let calls = deleted.lock().unwrap();
        assert_eq!(calls.len(), 1);
        assert!(calls[0].1.contains("deleteFiles=true"));
    }

    #[tokio::test]
    async fn stalled_cleaner_requires_both_strikes_and_timeout_and_resets_on_progress() {
        let (base, deleted) =
            mock_qbit(r#"[{"index":0,"name":"Show.S01E01.mkv","size":1000}]"#).await;
        let client = QBitClient::without_auth(&base).unwrap();
        let mut cleaner = QBitCleaner::new(QBitCleanupPolicy {
            malware_guard_enabled: true,
            stall_timeout_mins: 10,
            stall_max_strikes: 3,
            stall_min_speed_bps: 1024,
            max_seed_ratio: None,
            max_seed_minutes: None,
            strike_cooldown: Duration::from_secs(60),
        });
        let cid = ClientId::new("qbittorrent:test").unwrap();
        let t0 = Instant::now();
        let stalled = torrent("cccc", "flasharr,flasharr:ACQ2", "stalledDL", 0);

        // Strike 1 at t0
        assert!(cleaner
            .sweep(&cid, &client, std::slice::from_ref(&stalled), t0)
            .await
            .is_empty());
        // Strike 2 at +5m
        assert!(cleaner
            .sweep(
                &cid,
                &client,
                std::slice::from_ref(&stalled),
                t0 + Duration::from_secs(300)
            )
            .await
            .is_empty());
        // Speed recovers at +6m -> resets tracker
        let fast = torrent("cccc", "flasharr,flasharr:ACQ2", "downloading", 500_000);
        assert!(cleaner
            .sweep(&cid, &client, &[fast], t0 + Duration::from_secs(360))
            .await
            .is_empty());
        // Stalls again -> needs fresh timeout & 3 strikes
        assert!(cleaner
            .sweep(
                &cid,
                &client,
                std::slice::from_ref(&stalled),
                t0 + Duration::from_secs(420)
            )
            .await
            .is_empty());
        assert!(cleaner
            .sweep(
                &cid,
                &client,
                std::slice::from_ref(&stalled),
                t0 + Duration::from_secs(720)
            )
            .await
            .is_empty());
        let events = cleaner
            .sweep(&cid, &client, &[stalled], t0 + Duration::from_secs(1020))
            .await;
        assert_eq!(events.len(), 1);
        assert!(matches!(
            &events[0],
            ClientEvent::Changed(item)
                if matches!(&item.state, ClientItemState::Errored { class: ErrorClass::Unavailable, .. })
        ));
        assert_eq!(deleted.lock().unwrap().len(), 1);
    }

    #[tokio::test]
    async fn seed_cleaner_removes_only_entry_when_ratio_or_time_met() {
        let (base, deleted) =
            mock_qbit(r#"[{"index":0,"name":"Movie.2026.mkv","size":1000}]"#).await;
        let client = QBitClient::without_auth(&base).unwrap();
        let mut cleaner = QBitCleaner::new(QBitCleanupPolicy {
            malware_guard_enabled: false,
            max_seed_ratio: Some(2.0),
            max_seed_minutes: Some(60),
            ..QBitCleanupPolicy::default()
        });
        let cid = ClientId::new("qbittorrent:test").unwrap();

        let mut done = torrent("dddd", "flasharr,flasharr:ACQ3", "stalledUP", 0);
        done.progress = 1.0;
        done.amount_left = 0;
        done.ratio = 2.5;
        let events = cleaner.sweep(&cid, &client, &[done], Instant::now()).await;
        assert_eq!(events.len(), 1);
        assert!(matches!(&events[0], ClientEvent::Removed(_)));
        let calls = deleted.lock().unwrap();
        assert_eq!(calls.len(), 1);
        assert!(calls[0].1.contains("deleteFiles=false"));
    }
}
