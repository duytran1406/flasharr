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
        media::Target,
        release::smart_parse,
        time::Timestamp,
        CoreError, ErrorClass,
    },
    ports::{DirectLink, LinkResolver, ResolveOutcome},
};

use std::time::{SystemTime, UNIX_EPOCH};

use super::{
    client::{TorBoxClient, LINK_LIFETIME, READY_POLL_INTERVAL},
    selection::{self, Episode, SelectionInput},
};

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
    started: tokio::time::Instant,
}

/// Resolves torrent locators through one TorBox account.
pub struct TorBoxResolver {
    id: ProviderId,
    client: Arc<TorBoxClient>,
    /// Each locator's TorBox torrent, by the locator's hash. The same locator
    /// always resolves the same remote item (T11). Mutex: the port is
    /// `Send + Sync` and `resolve` is async.
    state: Mutex<HashMap<String, Resolved>>,
    links: Mutex<HashMap<String, Option<(u64, u64)>>>,
}

impl TorBoxResolver {
    pub fn new(id: ProviderId, client: Arc<TorBoxClient>) -> Self {
        Self {
            id,
            client,
            state: Mutex::new(HashMap::new()),
            links: Mutex::new(HashMap::new()),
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
    /// files matching `target` (when given). Returns `Pending` while the manifest is not yet ready.
    async fn prepare(
        &self,
        hash: &str,
        target: Option<&Target>,
    ) -> Result<ResolveOutcome, CoreError> {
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
                            started: tokio::time::Instant::now(),
                        },
                    );
                id
            }
        };
        let resolved = self
            .state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(hash)
            .cloned()
            .ok_or_else(|| super::errors::not_available("TorBox torrent was released"))?;
        if !resolved.files.is_empty() {
            return Ok(ResolveOutcome::Ready(
                self.links_for_target(hash, torrent_id, &resolved.files, target)
                    .await?,
            ));
        }
        let started = resolved.started;
        let remaining = READY_DEADLINE.saturating_sub(started.elapsed());
        if remaining.is_zero() {
            return Err(super::errors::not_available(
                "TorBox torrent readiness deadline expired",
            ));
        }
        let details = tokio::time::timeout(remaining, self.client.torrent_details(torrent_id))
            .await
            .map_err(|_| {
                super::errors::not_available(
                    "TorBox did not answer the torrent details request in time",
                )
            })??;
        if let Some(error) = details.terminal_error() {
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
                    started,
                },
            );
        // Select only files matching the requested target (e.g. a single episode
        // or single season out of a multi-file pack) instead of downloading the
        // entire torrent unconditionally.
        let links = self
            .links_for_target(hash, torrent_id, &details.files, target)
            .await?;
        if links.is_empty() {
            return Err(super::errors::not_available("no file could be selected"));
        }
        Ok(ResolveOutcome::Ready(links))
    }

    /// Direct links for the files of a ready torrent filtered by `target`.
    async fn links_for_target(
        &self,
        hash: &str,
        torrent_id: u64,
        files: &[super::models::TorBoxFile],
        target: Option<&Target>,
    ) -> Result<Vec<DirectLink>, CoreError> {
        let selected = select_files_for_target(hash, files, target)?;
        let mut links = Vec::with_capacity(selected.len());
        for file in &selected {
            let url = self.client.download_link(torrent_id, file.id).await?;
            self.links
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .entry(url.clone())
                .and_modify(|entry| {
                    if *entry != Some((torrent_id, file.id)) {
                        *entry = None;
                    }
                })
                .or_insert(Some((torrent_id, file.id)));
            links.push(DirectLink {
                url: flasharr_core::domain::SensitiveUrl::new(url),
                file_name: basename(&file.name),
                size_bytes: Some(file.size),
                expires_at: Some(freshness()),
                // Debrid CDN links serve repeated range requests until expiry.
                reusable: true,
                checksum: None,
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
        self.resolve_for_target(locator, None).await
    }

    async fn resolve_for_target(
        &self,
        locator: &Locator,
        target: Option<&Target>,
    ) -> Result<ResolveOutcome, CoreError> {
        let hash = self.hash_of(locator)?;
        // A cache miss, a TorBox outage or a dead remote item is an error the
        // supervisor turns into "advance to the next plan step" (A-M4-2,
        // A-M4-4, T24). Only a manifest that is still being prepared is
        // `Pending`; `prepare` returns that itself.
        self.prepare(&hash, target).await
    }

    async fn refresh(&self, link: &DirectLink) -> Result<DirectLink, CoreError> {
        let (torrent_id, file_id) = self
            .links
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(link.url.expose())
            .copied()
            .flatten()
            .ok_or_else(|| super::errors::not_available("TorBox link cannot be refreshed"))?;
        let url = self.client.download_link(torrent_id, file_id).await?;
        self.links
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .entry(url.clone())
            .and_modify(|entry| {
                if *entry != Some((torrent_id, file_id)) {
                    *entry = None;
                }
            })
            .or_insert(Some((torrent_id, file_id)));
        Ok(DirectLink {
            url: flasharr_core::domain::SensitiveUrl::new(url),
            file_name: link.file_name.clone(),
            size_bytes: link.size_bytes,
            expires_at: Some(freshness()),
            // Debrid CDN links serve repeated range requests until expiry.
            reusable: true,
            checksum: None,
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
        self.links
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .retain(|_, ids| ids.is_none_or(|(torrent_id, _)| torrent_id != resolved.torrent_id));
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

fn is_video_filename(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    [
        ".mkv", ".mp4", ".avi", ".mov", ".m4v", ".ts", ".wmv", ".webm",
    ]
    .iter()
    .any(|ext| lower.ends_with(ext))
}

fn has_bounded_season_token(haystack: &str, needle: &str) -> bool {
    haystack.match_indices(needle).any(|(idx, _)| {
        let before_ok = idx == 0 || !haystack.as_bytes()[idx - 1].is_ascii_alphanumeric();
        let after = idx + needle.len();
        let after_ok = after >= haystack.len() || !haystack.as_bytes()[after].is_ascii_digit();
        before_ok && after_ok
    })
}

fn file_matches_season(name: &str, season: u32) -> bool {
    let parsed = smart_parse(name);
    if let Some(parsed_season) = parsed.season {
        return parsed_season == season;
    }
    let lower = name.to_ascii_lowercase();
    let patterns = [
        format!("s{season:02}"),
        format!("s{season}e"),
        format!("season {season:02}"),
        format!("season {season}"),
        format!("season.{season:02}"),
        format!("season.{season}"),
        format!("season_{season:02}"),
        format!("season_{season}"),
    ];
    patterns
        .iter()
        .any(|pat| has_bounded_season_token(&lower, pat))
}

fn select_files_for_target(
    hash: &str,
    files: &[super::models::TorBoxFile],
    target: Option<&Target>,
) -> Result<Vec<super::models::TorBoxFile>, CoreError> {
    let non_empty: Vec<super::models::TorBoxFile> =
        files.iter().filter(|f| f.size > 0).cloned().collect();
    if non_empty.is_empty() {
        return Ok(Vec::new());
    }
    let videos: Vec<super::models::TorBoxFile> = non_empty
        .iter()
        .filter(|f| is_video_filename(&f.name))
        .cloned()
        .collect();
    let pool = if videos.is_empty() {
        &non_empty
    } else {
        &videos
    };

    match target {
        Some(Target::Episode { season, episode }) => {
            let input =
                SelectionInput::new(hash).with_episodes(vec![Episode::new(*season, *episode)]);
            if let Ok(matched) = selection::select(&input, pool) {
                return Ok(matched);
            }
            let parsed_matches: Vec<_> = pool
                .iter()
                .filter(|f| {
                    let parsed = smart_parse(&f.name);
                    parsed.season == Some(*season) && parsed.episode == Some(*episode)
                })
                .cloned()
                .collect();
            if !parsed_matches.is_empty() {
                return Ok(parsed_matches);
            }
            if pool.len() == 1 {
                return Ok(pool.clone());
            }
            Err(super::errors::not_available(&format!(
                "TorBox torrent does not contain a file matching S{season:02}E{episode:02}"
            )))
        }
        Some(Target::Season { season }) => {
            let matched: Vec<_> = pool
                .iter()
                .filter(|f| file_matches_season(&f.name, *season))
                .cloned()
                .collect();
            if !matched.is_empty() {
                return Ok(matched);
            }
            let mentions_other_season = pool.iter().any(|f| {
                let parsed = smart_parse(&f.name);
                parsed.season.is_some_and(|s| s != *season)
            });
            if !mentions_other_season {
                return Ok(pool.clone());
            }
            Err(super::errors::not_available(&format!(
                "TorBox torrent does not contain files for Season {season}"
            )))
        }
        _ => Ok(non_empty),
    }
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

    #[tokio::test]
    async fn terminal_item_remains_releasable() {
        use axum::{
            routing::{get, post},
            Router,
        };
        use std::sync::atomic::{AtomicUsize, Ordering};
        let deletes = Arc::new(AtomicUsize::new(0));
        let count = deletes.clone();
        let router = Router::new()
            .route("/torrents/mylist", get(|| async { axum::Json(serde_json::json!({"success":true,"data":{"id":42,"download_state":"error"}})) }))
            .route("/torrents/controltorrent", post(move || { let count = count.clone(); async move { count.fetch_add(1, Ordering::SeqCst); axum::Json(serde_json::json!({"success":true,"data":null})) } }));
        let resolver = test_resolver(router).await;
        let locator = test_locator();
        resolver.state.lock().unwrap().insert(
            resolver.hash_of(&locator).unwrap(),
            Resolved {
                torrent_id: 42,
                files: vec![],
                started: tokio::time::Instant::now(),
            },
        );
        assert!(resolver.resolve(&locator).await.is_err());
        resolver.release(&locator).await.unwrap();
        assert_eq!(deletes.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn refresh_requests_new_link_and_rejects_unknown() {
        use axum::{routing::get, Router};
        let count = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let resolver = test_resolver(Router::new().route("/torrents/requestdl", get(move || { let count = count.clone(); async move {
            let n = count.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            axum::Json(serde_json::json!({"success":true,"data":format!("https://example.test/{n}")}))
        }}))).await;
        let file = super::super::models::TorBoxFile {
            id: 7,
            name: "movie.mkv".into(),
            short_name: None,
            size: 10,
            mimetype: None,
        };
        let old = resolver
            .links_for_target(
                "abcdef0123456789abcdef0123456789abcdef01",
                42,
                &[file],
                None,
            )
            .await
            .unwrap()
            .remove(0);
        let refreshed = resolver.refresh(&old).await.unwrap();
        assert_eq!(refreshed.url.expose(), "https://example.test/1");
        let mut unknown = old;
        unknown.url = flasharr_core::domain::SensitiveUrl::new("https://example.test/unknown");
        assert!(resolver.refresh(&unknown).await.is_err());
    }

    #[tokio::test]
    async fn pending_eventually_expires() {
        use axum::{routing::get, Router};
        let resolver = test_resolver(Router::new().route("/torrents/mylist", get(|| async { axum::Json(serde_json::json!({"success":true,"data":{"id":42,"download_state":"processing"}})) }))).await;
        let locator = test_locator();
        resolver.state.lock().unwrap().insert(
            resolver.hash_of(&locator).unwrap(),
            Resolved {
                torrent_id: 42,
                files: vec![],
                started: tokio::time::Instant::now(),
            },
        );
        assert!(matches!(
            resolver.resolve(&locator).await.unwrap(),
            ResolveOutcome::Pending { .. }
        ));
        resolver
            .state
            .lock()
            .unwrap()
            .get_mut(&resolver.hash_of(&locator).unwrap())
            .unwrap()
            .started -= READY_DEADLINE;
        assert!(resolver.resolve(&locator).await.is_err());
    }

    async fn test_resolver(router: axum::Router) -> TorBoxResolver {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
        TorBoxResolver::new(
            ProviderId::new("torbox").unwrap(),
            Arc::new(TorBoxClient::with_base(&format!("http://{addr}"), test_secret("k")).unwrap()),
        )
    }

    fn test_locator() -> Locator {
        Locator::Torrent {
            info_hash: Some(InfoHash::parse("abcdef0123456789abcdef0123456789abcdef01").unwrap()),
            source: TorrentSource::Magnet {
                uri: flasharr_core::domain::SensitiveUrl::new(
                    "magnet:?xt=urn:btih:abcdef0123456789abcdef0123456789abcdef01",
                ),
            },
        }
    }

    use flasharr_core::ports::Secret;
    fn test_secret(value: &str) -> Secret {
        Secret::new(value)
    }

    #[test]
    fn episode_target_selects_only_matching_episode_from_season_pack() {
        let files = vec![
            super::super::models::TorBoxFile {
                id: 1,
                name: "Pack/Penguins.S01E01.Gone.in.a.Flash.1080p.mkv".into(),
                short_name: None,
                size: 446_000_000,
                mimetype: None,
            },
            super::super::models::TorBoxFile {
                id: 2,
                name: "Pack/Penguins.S01E01.Gone.in.a.Flash.1080p.srt".into(),
                short_name: None,
                size: 42_000,
                mimetype: None,
            },
            super::super::models::TorBoxFile {
                id: 3,
                name: "Pack/Penguins.S01E02.Launchtime.1080p.mkv".into(),
                short_name: None,
                size: 455_000_000,
                mimetype: None,
            },
            super::super::models::TorBoxFile {
                id: 4,
                name: "Pack/Penguins.S02E01.Other.1080p.mkv".into(),
                short_name: None,
                size: 420_000_000,
                mimetype: None,
            },
        ];
        let ep1 = select_files_for_target(
            "abcdef0123456789abcdef0123456789abcdef01",
            &files,
            Some(&Target::Episode {
                season: 1,
                episode: 1,
            }),
        )
        .unwrap();
        assert_eq!(ep1.len(), 1);
        assert_eq!(ep1[0].id, 1);

        let s1 = select_files_for_target(
            "abcdef0123456789abcdef0123456789abcdef01",
            &files,
            Some(&Target::Season { season: 1 }),
        )
        .unwrap();
        assert_eq!(s1.iter().map(|f| f.id).collect::<Vec<_>>(), vec![1, 3]);
    }
}
