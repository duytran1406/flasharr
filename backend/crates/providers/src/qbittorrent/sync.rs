//! Polling one qBittorrent instance (`specs/torrent-debrid.md` Q14, R31,
//! B-TOR-15, B-TOR-16).
//!
//! One task per instance, so an instance that never answers cannot delay
//! another (B-TOR-15). Each poll is a single `sync/maindata` call with the
//! incremental `rid` (B-TOR-16); the version endpoints are read once by the
//! health check, not here.
//!
//! The interval is short while the instance holds active torrents or has a
//! subscribed viewer, and long otherwise. [`poke`](QBitSync::poke) asks for a
//! poll now without changing state by itself (ARCHITECTURE section 7).

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use futures_util::stream;
use tokio::{
    sync::{broadcast, Mutex, Notify},
    time::sleep,
};
use tokio_util::sync::CancellationToken;

use flasharr_core::{
    domain::CoreError,
    ports::{ClientEvent, ClientEventStream},
};

use super::{
    client::QBitClient,
    mirror::{Delta, Mirror},
};

/// The floor for both intervals (R31: minimum 2 seconds per instance).
pub const MIN_INTERVAL: Duration = Duration::from_secs(2);

/// How often to poll.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Intervals {
    /// While the instance has active torrents or a subscribed viewer.
    pub active: Duration,
    /// Otherwise.
    pub idle: Duration,
}

impl Intervals {
    /// Clamps both values up to [`MIN_INTERVAL`].
    pub fn new(active: Duration, idle: Duration) -> Self {
        Self {
            active: active.max(MIN_INTERVAL),
            idle: idle.max(MIN_INTERVAL),
        }
    }

    /// The interval to use, given the instance's state.
    pub fn choose(&self, active_torrents: usize, subscribers: usize) -> Duration {
        if active_torrents > 0 || subscribers > 0 {
            self.active
        } else {
            self.idle
        }
    }
}

impl Default for Intervals {
    fn default() -> Self {
        Self {
            active: Duration::from_secs(5),
            idle: Duration::from_secs(30),
        }
    }
}

/// What one poll produced.
#[derive(Debug)]
pub struct Polled {
    pub delta: Delta,
    /// True when the `rid` was reset because the last poll failed.
    pub full_sync: bool,
}

/// The poller for one instance.
pub struct QBitSync {
    client: Arc<QBitClient>,
    mirror: Arc<Mutex<Mirror>>,
    events: broadcast::Sender<ClientEvent>,
    poke: Notify,
    intervals: Intervals,
    /// True when the next poll must send `rid=0`.
    needs_full_sync: Mutex<bool>,
}

impl QBitSync {
    pub fn new(client: Arc<QBitClient>, mirror: Arc<Mutex<Mirror>>, intervals: Intervals) -> Self {
        let (events, _) = broadcast::channel(256);
        Self {
            client,
            mirror,
            events,
            poke: Notify::new(),
            intervals,
            needs_full_sync: Mutex::new(true),
        }
    }

    /// The event stream for `DownloadClient::events`.
    pub fn subscribe(&self) -> ClientEventStream {
        let receiver = self.events.subscribe();
        Box::pin(stream::unfold(receiver, |mut receiver| async move {
            loop {
                match receiver.recv().await {
                    Ok(event) => return Some((event, receiver)),
                    // A slow subscriber skipping events must re-read the
                    // snapshot; dropping the stream would hide the loss.
                    Err(broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(broadcast::error::RecvError::Closed) => return None,
                }
            }
        }))
    }

    /// Asks for a poll now. A hint never changes state by itself.
    pub fn poke(&self) {
        self.poke.notify_one();
    }

    /// The last transfer info, if a poll has read one.
    pub async fn transfer_info(&self) -> Option<super::models::TransferInfo> {
        self.mirror.lock().await.transfer_info().cloned()
    }

    /// Every item the mirror holds.
    pub async fn snapshot(&self) -> Vec<flasharr_core::ports::ClientItem> {
        self.mirror.lock().await.snapshot()
    }

    /// The instance these rows belong to.
    pub async fn client_id(&self) -> flasharr_core::domain::ids::ClientId {
        self.mirror.lock().await.client_id().clone()
    }

    /// The HTTP client, for the M6 action and inspector endpoints.
    pub fn client(&self) -> super::client::QBitClient {
        (*self.client).clone()
    }

    /// Every torrent as a rich row for the M6 query engine.
    ///
    /// The conversion lives in the provider, where the raw qBittorrent model
    /// is known; the server only composes rows from all instances into one
    /// iterator and lets core do the pure filter/sort/facet work.
    pub async fn torrent_rows(&self) -> Vec<flasharr_core::app::torrents::TorrentRow> {
        let mirror = self.mirror.lock().await;
        let client_id = mirror.client_id().clone();
        mirror
            .torrents()
            .map(|(hash, torrent)| {
                use flasharr_core::app::torrents::TorrentRow;
                TorrentRow {
                    instance_id: client_id.clone(),
                    hash: hash.to_owned(),
                    name: torrent.name.clone(),
                    size: torrent.size,
                    progress: torrent.progress,
                    dlspeed: torrent.dlspeed,
                    upspeed: torrent.upspeed,
                    eta: torrent.eta,
                    state: torrent.state.clone(),
                    category: torrent.category.clone(),
                    tags: torrent
                        .tags
                        .split(',')
                        .map(str::trim)
                        .filter(|tag| !tag.is_empty())
                        .map(str::to_owned)
                        .collect(),
                    tracker_host: mirror.tracker_host(hash).map(str::to_owned),
                    save_path: torrent.save_path.clone(),
                    content_path: torrent.content_path.clone(),
                    downloaded: torrent.downloaded,
                    amount_left: torrent.amount_left,
                    num_seeds: torrent.num_seeds,
                    num_leechs: torrent.num_leechs,
                    added_on: torrent.added_on,
                    completion_on: torrent.completion_on,
                }
            })
            .collect()
    }

    /// One poll: `sync/maindata` with the current `rid`, then transfer info.
    ///
    /// On an error the mirror is reset so the next call is a full sync, and the
    /// error is reported through the health event.
    pub async fn poll_once(&self) -> Result<Polled, CoreError> {
        let mut needs_full = self.needs_full_sync.lock().await;
        let rid = if *needs_full {
            0
        } else {
            self.mirror.lock().await.last_rid
        };
        let full_sync = *needs_full;

        let sync = match self.client.sync_maindata(rid).await {
            Ok(sync) => sync,
            Err(error) => {
                *needs_full = true;
                self.mirror.lock().await.reset();
                let delta = self
                    .mirror
                    .lock()
                    .await
                    .set_health(false, error.message().to_owned());
                self.publish(&delta);
                drop(needs_full);
                return Err(error);
            }
        };
        let delta = self.mirror.lock().await.apply(sync);
        *needs_full = false;
        self.publish(&delta);
        drop(needs_full);

        // Transfer info is best effort: it does not fail a poll that succeeded.
        if let Ok(info) = self.client.transfer_info().await {
            self.mirror.lock().await.set_transfer(info);
        }
        Ok(Polled { delta, full_sync })
    }

    /// Runs until `shutdown` fires.
    pub async fn run(self: Arc<Self>, shutdown: CancellationToken) -> Result<(), CoreError> {
        // A full sync on start, and a health event whether it worked or not.
        match self.poll_once().await {
            Ok(_) => {
                let delta = self
                    .mirror
                    .lock()
                    .await
                    .set_health(true, String::from("Connected."));
                self.publish(&delta);
            }
            Err(error) => {
                tracing::warn!(%error, "qBittorrent sync failed on start");
            }
        }

        loop {
            let wait = self.next_wait().await;
            tokio::select! {
                () = shutdown.cancelled() => return Ok(()),
                () = sleep(wait) => {}
                () = self.poke.notified() => {}
            }
            if shutdown.is_cancelled() {
                return Ok(());
            }
            match self.poll_once().await {
                Ok(_) => {
                    let delta = self
                        .mirror
                        .lock()
                        .await
                        .set_health(true, String::from("Connected."));
                    self.publish(&delta);
                }
                Err(error) => {
                    tracing::warn!(%error, "qBittorrent sync failed");
                }
            }
        }
    }

    /// How long to wait before the next poll.
    pub async fn next_wait(&self) -> Duration {
        let (active, subscribers) = {
            let mirror = self.mirror.lock().await;
            (mirror.active_count(), self.events.receiver_count())
        };
        self.intervals.choose(active, subscribers)
    }

    /// Sends one delta's events. A closed channel means no listener, which is
    /// fine: the mirror still holds the truth.
    fn publish(&self, delta: &Delta) {
        for item in &delta.changed {
            let _ = self.events.send(ClientEvent::Changed(item.clone()));
        }
        for reference in &delta.removed {
            let _ = self.events.send(ClientEvent::Removed(reference.clone()));
        }
        if let Some(health) = &delta.health {
            let _ = self.events.send(ClientEvent::Health {
                healthy: health.healthy,
                message: health.message.clone(),
            });
        }
    }
}

/// The time to wait from `started` given a poll interval, never negative.
pub fn remaining(started: Instant, interval: Duration) -> Duration {
    interval.saturating_sub(started.elapsed())
}

#[cfg(test)]
mod tests;
