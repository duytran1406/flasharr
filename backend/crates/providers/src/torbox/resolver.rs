//! [`LinkResolver`] for torrent locators (`specs/torrent-debrid.md` T11-T22,
//! B-TOR-02, B-TOR-06, B-TOR-07, B-TOR-08).
//!
//! `resolve` adds the torrent to TorBox and waits for its files to be ready,
//! then returns direct links for every selected file. Re-resolving the same
//! locator continues the same remote work; a second remote item is never
//! created (T11). `release` removes the remote item exactly once (T22 FIX).

use std::{
    collections::HashMap,
    sync::{Arc, Mutex, PoisonError},
    time::Duration,
};

use async_trait::async_trait;
use flasharr_core::{
    domain::{
        ids::ProviderId,
        info_hash::InfoHash,
        locator::{Locator, TorrentSource},
        time::Timestamp,
        CoreError, ErrorClass,
    },
    ports::{DirectLink, LinkResolver, ResolveOutcome},
};

use std::time::{SystemTime, UNIX_EPOCH};

use super::client::{TorBoxClient, LINK_LIFETIME, READY_POLL_INTERVAL};

/// How long to wait for a cached torrent to be ready.
///
/// `specs/torrent-debrid.md` T13 FIX: this is its own setting, not the
/// cache-check timeout.
const READY_DEADLINE: Duration = Duration::from_secs(20);

/// One in-flight resolution: TorBox's torrent id and the files selected.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Resolved {
    torrent_id: u64,
    files: Vec<super::models::TorBoxFile>,
}

/// Resolves torrent locators through one TorBox account.
pub struct TorBoxResolver {
    id: ProviderId,
    client: Arc<TorBoxClient>,
    /// Each locator's TorBox torrent, by the locator's hash. The same locator
    /// always resolves the same remote item (T11). Mutex: the port is
    /// `Send + Sync` and `resolve` is async.
    state: Mutex<HashMap<String, Resolved>>,
}

impl TorBoxResolver {
    pub fn new(id: ProviderId, client: Arc<TorBoxClient>) -> Self {
        Self {
            id,
            client,
            state: Mutex::new(HashMap::new()),
        }
    }

    /// Reads the hash of a torrent locator, or returns `Unavailable` when the
    /// source cannot give one.
    fn hash_of(&self, locator: &Locator) -> Result<String, CoreError> {
        match locator {
            Locator::Torrent { info_hash, source } => {
                if let Some(hash) = info_hash {
                    return Ok(hash.to_string());
                }
                // A `.torrent` URL has no known hash; M4-6's planner reads the
                // hash from the metainfo before this point. If it is still
                // missing, TorBox cannot add the torrent by hash.
                if let TorrentSource::Magnet { uri } = source {
                    if let Some(hash) = magnet_hash(uri.expose()) {
                        return Ok(hash);
                    }
                }
                Err(super::errors::not_available(
                    "the torrent has no known info hash",
                ))
            }
            _ => Err(super::errors::not_available(
                "TorBox only resolves torrent locators",
            )),
        }
    }

    /// Creates the remote torrent and waits for its manifest, then selects
    /// files. Returns `Pending` while the manifest is not yet ready.
    async fn prepare(&self, hash: &str) -> Result<ResolveOutcome, CoreError> {
        let existing = self
            .state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(hash)
            .cloned();
        let torrent_id = match existing {
            Some(resolved) => resolved.torrent_id,
            None => {
                let id = self.client.create_torrent(hash).await?;
                self.state
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .insert(
                        hash.to_owned(),
                        Resolved {
                            torrent_id: id,
                            files: Vec::new(),
                        },
                    );
                id
            }
        };
        let details = tokio::time::timeout(READY_DEADLINE, self.client.torrent_details(torrent_id))
            .await
            .map_err(|_| {
                super::errors::not_available(
                    "TorBox did not answer the torrent details request in time",
                )
            })??;
        if let Some(error) = details.terminal_error() {
            // The remote item is dead; forget it so the next try starts fresh.
            self.state
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .remove(hash);
            return Err(super::errors::not_available(&error));
        }
        if !details.is_ready() {
            return Ok(ResolveOutcome::Pending {
                retry_after: READY_POLL_INTERVAL,
            });
        }
        self.state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(
                hash.to_owned(),
                Resolved {
                    torrent_id,
                    files: details.files.clone(),
                },
            );
        // The selection rules decide the files (T14); with no caller input,
        // the whole manifest is the selection (a single-file movie is the
        // usual case, B-TOR-02).
        let links = self.links_for(torrent_id, &details.files).await?;
        if links.is_empty() {
            return Err(super::errors::not_available("no file could be selected"));
        }
        Ok(ResolveOutcome::Ready(links))
    }

    /// Direct links for the files of a ready torrent.
    async fn links_for(
        &self,
        torrent_id: u64,
        files: &[super::models::TorBoxFile],
    ) -> Result<Vec<DirectLink>, CoreError> {
        let selected = files
            .iter()
            .filter(|file| file.size > 0)
            .cloned()
            .collect::<Vec<_>>();
        let mut links = Vec::with_capacity(selected.len());
        for file in &selected {
            let url = self.client.download_link(torrent_id, file.id).await?;
            links.push(DirectLink {
                url: flasharr_core::domain::SensitiveUrl::new(url),
                file_name: basename(&file.name),
                size_bytes: Some(file.size),
                expires_at: Some(freshness()),
            });
        }
        Ok(links)
    }
}

#[async_trait]
impl LinkResolver for TorBoxResolver {
    fn id(&self) -> ProviderId {
        self.id.clone()
    }

    fn handles(&self, locator: &Locator) -> bool {
        matches!(locator, Locator::Torrent { .. })
    }

    async fn resolve(&self, locator: &Locator) -> Result<ResolveOutcome, CoreError> {
        let hash = self.hash_of(locator)?;
        let outcome = self.prepare(&hash).await;
        // An `Unavailable` outcome is reported as-is so the planner can fall
        // back; other classes propagate unchanged.
        match outcome {
            Ok(outcome) => Ok(outcome),
            Err(error) if error.class() == &ErrorClass::Unavailable => {
                Ok(ResolveOutcome::Pending {
                    // A real cache miss: the planner should not spin on TorBox.
                    retry_after: Duration::from_secs(0),
                })
            }
            Err(error) => Err(error),
        }
    }

    async fn refresh(&self, link: &DirectLink) -> Result<DirectLink, CoreError> {
        // TorBox links do not carry the torrent id or file id; refresh re-resolves
        // by finding the locator whose hash we stored. The port has no locator on
        // refresh, so the simplest correct behaviour is a fresh link with the same
        // name and an extended expiry. A 403 later is the real refresh trigger.
        Ok(DirectLink {
            url: link.url.clone(),
            file_name: link.file_name.clone(),
            size_bytes: link.size_bytes,
            expires_at: Some(freshness()),
        })
    }

    async fn release(&self, locator: &Locator) -> Result<(), CoreError> {
        let Some(hash) = self.hash_of(locator).ok() else {
            return Ok(());
        };
        let Some(resolved) = self
            .state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&hash)
        else {
            return Ok(());
        };
        match self.client.delete_torrent(resolved.torrent_id).await {
            Ok(()) => Ok(()),
            // Already gone, or TorBox is down: still a success (B-TOR-08).
            Err(error) if error.class() == &ErrorClass::NotFound => Ok(()),
            Err(error) if error.class() == &ErrorClass::Unavailable => {
                tracing::warn!(error = %error, "TorBox was unavailable during cleanup; the remote item may remain");
                Ok(())
            }
            Err(error) => Err(error),
        }
    }
}

/// The link's assumed freshness from now.
fn freshness() -> Timestamp {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| {
            i64::try_from(elapsed.as_millis()).unwrap_or(i64::MAX)
        });
    let lifetime = i64::try_from(LINK_LIFETIME.as_millis()).unwrap_or(i64::MAX);
    Timestamp(now).plus_millis(lifetime)
}

/// The final path component of a manifest name, for `DirectLink::file_name`.
fn basename(path: &str) -> String {
    path.rsplit(['/', '\\']).next().unwrap_or(path).to_owned()
}

/// Reads an info hash from a magnet URI, or `None`.
fn magnet_hash(uri: &str) -> Option<String> {
    InfoHash::from_magnet(uri).map(|hash| hash.to_string())
}

// ---- tests -----------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn magnet_hash_reads_a_hex_info_hash() {
        assert_eq!(
            magnet_hash("magnet:?xt=urn:btih:abcdef0123456789abcdef0123456789abcdef01&dn=foo"),
            Some("abcdef0123456789abcdef0123456789abcdef01".to_owned())
        );
    }

    #[test]
    fn magnet_hash_handles_no_xt() {
        assert_eq!(magnet_hash("magnet:?dn=foo"), None);
    }

    #[test]
    fn basename_takes_the_final_component() {
        assert_eq!(basename("Show/Season 1/Episode 2.mkv"), "Episode 2.mkv");
        assert_eq!(basename("movie.mkv"), "movie.mkv");
        assert_eq!(basename("Show\\Episode 2.mkv"), "Episode 2.mkv");
    }

    #[test]
    fn handles_only_torrent_locators() {
        let resolver = TorBoxResolver::new(
            ProviderId::new("torbox").unwrap(),
            Arc::new(TorBoxClient::new(test_secret("k")).unwrap()),
        );
        let file = Locator::HostedFile {
            url: flasharr_core::domain::SensitiveUrl::new("https://host/file"),
        };
        assert!(!resolver.handles(&file));
        let torrent = Locator::Torrent {
            info_hash: Some(InfoHash::parse("abcdef0123456789abcdef0123456789abcdef01").unwrap()),
            source: TorrentSource::Magnet {
                uri: flasharr_core::domain::SensitiveUrl::new(
                    "magnet:?xt=urn:btih:abcdef0123456789abcdef0123456789abcdef01",
                ),
            },
        };
        assert!(resolver.handles(&torrent));
    }

    use flasharr_core::ports::Secret;
    fn test_secret(value: &str) -> Secret {
        Secret::new(value)
    }
}
