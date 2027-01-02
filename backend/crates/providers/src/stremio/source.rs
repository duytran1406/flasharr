//! `SearchSource` for one Stremio add-on.
//!
//! Stremio has no season endpoint: it answers one movie or one episode at a
//! time (spec rule 34). A season target is therefore expanded into episode
//! queries, and the episodes the library already holds are skipped
//! (B-SRCH-25). The expansion lives in [`StremioSource::search_season`].

use std::{collections::BTreeSet, sync::Arc, time::Duration};

use async_trait::async_trait;
use flasharr_core::{
    domain::{
        ids::{ProviderId, SourceId},
        info_hash::InfoHash,
        locator::{Locator, SensitiveUrl, TorrentSource},
        media::{MediaRef, Target},
        release::CacheState,
        CoreError,
    },
    ports::{RawCandidate, SearchCaps, SearchQuery, SearchSource, Secret},
};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};
use tracing::{debug, warn};

use super::{
    client::StremioClient,
    coverage::compute_coverage,
    library::{EpisodeLibrary, NoEpisodeLibrary},
    manifest::Manifest,
    season::{next_wave, representative_seeds, search_episodes},
    streams::StreamCandidate,
};

/// One add-on request gets this long, measured from the moment it holds a slot
/// (spec rule 49; B-SRCH-16: slot waiting is not part of it).
const ADDON_DEADLINE: Duration = Duration::from_secs(30);

/// At most this many requests run at once per add-on, process-wide (spec rule 48).
pub const PER_ADDON_CONCURRENCY: usize = 2;

/// Episodes asked for in one season wave (spec rule 63).
const SEASON_WAVE_SIZE: usize = 6;

/// One installed Stremio add-on, as a search source.
pub struct StremioSource {
    source_id: SourceId,
    /// The manifest id, which keys the per-add-on request limiter.
    addon_id: String,
    addon_name: String,
    /// The install URL, which can carry a token. Only used for requests.
    install_url: Secret,
    manifest: Manifest,
    /// The semaphore of this add-on, shared by every source in the process.
    semaphore: Arc<Semaphore>,
    /// Which of a season's episodes already have a file (B-SRCH-25).
    library: Arc<dyn EpisodeLibrary>,
    /// Builds the client for one search call (spec rule 32, KEEP).
    ///
    /// The contract tests replace this with a client that may talk to the
    /// local fake add-on over plain HTTP.
    client_factory: Arc<dyn Fn() -> Result<StremioClient, CoreError> + Send + Sync>,
}

impl StremioSource {
    pub fn new(
        source_id: SourceId,
        addon_id: String,
        addon_name: String,
        install_url: Secret,
        manifest: Manifest,
        semaphore: Arc<Semaphore>,
        library: Arc<dyn EpisodeLibrary>,
    ) -> Self {
        Self {
            source_id,
            addon_id,
            addon_name,
            install_url,
            manifest,
            semaphore,
            library,
            client_factory: Arc::new(StremioClient::new),
        }
    }

    /// Replaces the client factory, for the contract tests.
    #[doc(hidden)]
    pub fn with_client_factory(
        mut self,
        factory: Arc<dyn Fn() -> Result<StremioClient, CoreError> + Send + Sync>,
    ) -> Self {
        self.client_factory = factory;
        self
    }

    /// The client for one search call.
    fn client(&self) -> Result<StremioClient, CoreError> {
        (self.client_factory)()
    }

    /// A source that skips no episode, for tests and for builds without a
    /// library adapter.
    pub fn without_library(
        source_id: SourceId,
        addon_id: String,
        addon_name: String,
        install_url: Secret,
        manifest: Manifest,
        semaphore: Arc<Semaphore>,
    ) -> Self {
        Self::new(
            source_id,
            addon_id,
            addon_name,
            install_url,
            manifest,
            semaphore,
            Arc::new(NoEpisodeLibrary),
        )
    }

    /// True when the add-on declares only TMDB id prefixes (B-SRCH-27).
    pub fn accepts_only_tmdb(&self) -> bool {
        let prefixes = self.manifest.merged_id_prefixes();
        !prefixes.is_empty()
            && prefixes
                .iter()
                .all(|prefix| prefix.to_ascii_lowercase().starts_with("tmdb"))
    }

    /// The id to send to this add-on, or `None` when it cannot answer
    /// (B-SRCH-27: never send an IMDb id to a TMDB-only add-on).
    pub fn pick_id(&self, query: &SearchQuery) -> Option<String> {
        self.pick_id_for(&query.media)
    }

    /// Maps streams from the add-on to raw candidates.
    ///
    /// Base32 hashes are normalised to hexadecimal (spec rule 40, FIX), so the
    /// same torrent from two add-ons is one candidate. Instant-cached Debrid
    /// streams carrying a direct HTTPS playback URL become `HostedFile`
    /// candidates marked immediately as `CacheState::Cached`, while uncached or
    /// plain P2P streams resolve as `Locator::Torrent` for Debrid cache check or
    /// native BitTorrent.
    pub fn streams_to_candidates(&self, streams: Vec<StreamCandidate>) -> Vec<RawCandidate> {
        streams
            .into_iter()
            .filter_map(|stream| self.stream_to_candidate(stream))
            .collect()
    }

    fn stream_to_candidate(&self, stream: StreamCandidate) -> Option<RawCandidate> {
        let file_name = stream
            .behavior_hints
            .filename
            .or(stream.behavior_hints.stream_title);
        let name = file_name
            .clone()
            .unwrap_or_else(|| format!("{} stream", self.addon_name));
        let size_bytes = stream
            .behavior_hints
            .video_size
            .or(stream.behavior_hints.parsed_size);
        let seeders = stream.behavior_hints.seeders;
        let origin_label = Some(self.addon_name.clone());
        let parsed_hash = InfoHash::parse(&stream.info_hash).ok();

        if let Some(ref debrid) = stream.debrid {
            if debrid.instant_cached {
                let cache_hint = ProviderId::new(&debrid.provider)
                    .ok()
                    .map(|provider| CacheState::Cached { provider });
                let parsed = flasharr_core::domain::release::smart_parse(&name);
                let looks_like_pack = parsed.season.is_some() && parsed.episode.is_none();
                if looks_like_pack {
                    if let Some(info_hash) = parsed_hash {
                        let magnet = format!("magnet:?xt=urn:btih:{info_hash}");
                        return Some(RawCandidate {
                            name,
                            file_name,
                            size_bytes,
                            locator: Locator::Torrent {
                                info_hash: Some(info_hash.clone()),
                                source: TorrentSource::Magnet {
                                    uri: SensitiveUrl::new(magnet),
                                },
                            },
                            info_hash: Some(info_hash),
                            seeders,
                            origin_label,
                            cache_hint,
                            files: Vec::new(),
                        });
                    }
                }
                if let Some(url) = stream.playback_url {
                    let locator = if stream.is_hls || stream.is_dash {
                        let ip_bound =
                            !stream.proxy_headers.is_empty() || stream.is_hls || stream.is_dash;
                        Locator::Stream {
                            url,
                            format: stream.stream_format,
                            is_hls: stream.is_hls,
                            is_dash: stream.is_dash,
                            required_headers: stream.proxy_headers,
                            ip_bound,
                            source_id: Some(self.id().as_str().to_owned()),
                            stream_label: Some(name.clone()),
                        }
                    } else {
                        Locator::HostedFile { url }
                    };
                    return Some(RawCandidate {
                        name,
                        file_name,
                        size_bytes,
                        locator,
                        info_hash: None,
                        seeders,
                        origin_label,
                        cache_hint,
                        files: Vec::new(),
                    });
                }
                if let Some(info_hash) = parsed_hash {
                    let magnet = format!("magnet:?xt=urn:btih:{info_hash}");
                    return Some(RawCandidate {
                        name,
                        file_name,
                        size_bytes,
                        locator: Locator::Torrent {
                            info_hash: Some(info_hash.clone()),
                            source: TorrentSource::Magnet {
                                uri: SensitiveUrl::new(magnet),
                            },
                        },
                        info_hash: Some(info_hash),
                        seeders,
                        origin_label,
                        cache_hint,
                        files: Vec::new(),
                    });
                }
            } else {
                // Never emit an uncached Debrid playback URL (addons serve placeholder clips);
                // fall back to torrent hash when known so Flasharr checks cache or downloads safely.
                let info_hash = parsed_hash?;
                let magnet = format!("magnet:?xt=urn:btih:{info_hash}");
                return Some(RawCandidate {
                    name,
                    file_name,
                    size_bytes,
                    locator: Locator::Torrent {
                        info_hash: Some(info_hash.clone()),
                        source: TorrentSource::Magnet {
                            uri: SensitiveUrl::new(magnet),
                        },
                    },
                    info_hash: Some(info_hash),
                    seeders,
                    origin_label,
                    cache_hint: None,
                    files: Vec::new(),
                });
            }
        }

        if let Some(info_hash) = parsed_hash {
            let magnet = format!("magnet:?xt=urn:btih:{info_hash}");
            return Some(RawCandidate {
                name,
                file_name,
                size_bytes,
                locator: Locator::Torrent {
                    info_hash: Some(info_hash.clone()),
                    source: TorrentSource::Magnet {
                        uri: SensitiveUrl::new(magnet),
                    },
                },
                info_hash: Some(info_hash),
                seeders,
                origin_label,
                cache_hint: None,
                files: Vec::new(),
            });
        }

        stream.playback_url.map(|url| {
            let ip_bound = !stream.proxy_headers.is_empty() || stream.is_hls || stream.is_dash;
            let stream_label = Some(name.clone());
            RawCandidate {
                name,
                file_name,
                size_bytes,
                locator: Locator::Stream {
                    url,
                    format: stream.stream_format,
                    is_hls: stream.is_hls,
                    is_dash: stream.is_dash,
                    required_headers: stream.proxy_headers,
                    ip_bound,
                    source_id: Some(self.id().as_str().to_owned()),
                    stream_label,
                },
                info_hash: None,
                seeders,
                origin_label,
                cache_hint: None,
                files: Vec::new(),
            }
        })
    }

    /// Waits for one of the add-on's slots.
    ///
    /// The wait is deliberately outside the deadline below (B-SRCH-16): a
    /// request that queued for a slot still gets its full ten seconds.
    async fn acquire_slot(&self) -> OwnedSemaphorePermit {
        // A Semaphore::acquire_owned can only return Err when the semaphore is
        // closed. We never close ours. If somehow it is closed, wait forever
        // rather than panic; the outer deadline will time the search out.
        match Arc::clone(&self.semaphore).acquire_owned().await {
            Ok(permit) => permit,
            Err(_) => {
                tracing::error!(
                    addon = %self.addon_id,
                    "stremio semaphore unexpectedly closed"
                );
                futures_util::future::pending::<OwnedSemaphorePermit>().await
            }
        }
    }

    /// Asks for one movie.
    async fn movie_streams(
        &self,
        client: &StremioClient,
        url: &reqwest::Url,
        id: &str,
    ) -> Vec<StreamCandidate> {
        let reg = crate::common::circuit_breaker::ProviderTelemetryRegistry::global();
        let key = format!("stremio:{}", self.addon_id);
        if reg.is_provider_cooling(&key) {
            debug!(addon = %self.addon_id, "stremio addon cooling down; skipping movie search");
            return Vec::new();
        }
        let _permit = self.acquire_slot().await;
        let started = std::time::Instant::now();
        match tokio::time::timeout(ADDON_DEADLINE, client.movie(url, id)).await {
            Ok(Ok(streams)) => {
                let ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
                reg.record_provider_outcome(&key, ms, streams.len(), None, false, false);
                streams
            }
            Ok(Err(error)) => {
                let ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
                let status = parse_stremio_status(error.message());
                reg.record_provider_outcome(&key, ms, 0, status, false, status.is_none());
                debug!(addon = %self.addon_id, %error, "stremio movie search failed");
                Vec::new()
            }
            Err(_) => {
                let ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
                reg.record_provider_outcome(&key, ms, 0, None, true, false);
                warn!(addon = %self.addon_id, "stremio movie search timed out");
                Vec::new()
            }
        }
    }

    /// Asks for one episode.
    async fn episode_streams(
        &self,
        client: &StremioClient,
        url: &reqwest::Url,
        id: &str,
        season: u32,
        episode: u32,
    ) -> Vec<StreamCandidate> {
        let reg = crate::common::circuit_breaker::ProviderTelemetryRegistry::global();
        let key = format!("stremio:{}", self.addon_id);
        if reg.is_provider_cooling(&key) {
            debug!(addon = %self.addon_id, "stremio addon cooling down; skipping episode search");
            return Vec::new();
        }
        let _permit = self.acquire_slot().await;
        let started = std::time::Instant::now();
        match tokio::time::timeout(ADDON_DEADLINE, client.series(url, id, season, episode)).await {
            Ok(Ok(streams)) => {
                let ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
                reg.record_provider_outcome(&key, ms, streams.len(), None, false, false);
                streams
            }
            Ok(Err(error)) => {
                let ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
                let status = parse_stremio_status(error.message());
                reg.record_provider_outcome(&key, ms, 0, status, false, status.is_none());
                debug!(addon = %self.addon_id, season, episode, %error, "stremio episode search failed");
                Vec::new()
            }
            Err(_) => {
                let ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
                reg.record_provider_outcome(&key, ms, 0, None, true, false);
                warn!(addon = %self.addon_id, season, episode, "stremio episode search timed out");
                Vec::new()
            }
        }
    }

    /// Searches a whole season.
    ///
    /// `episodes` are the season's episodes the caller wants covered, as the
    /// season plan gives them. The library's episodes are removed first
    /// (B-SRCH-25). The first wave asks the first, middle and last remaining
    /// episode; later waves ask up to six uncovered episodes each, and the
    /// search stops when every one is covered or none is left (spec rules 62-65).
    pub async fn search_season(
        &self,
        media: &MediaRef,
        season: u32,
        episodes: &[u32],
    ) -> Result<Vec<RawCandidate>, CoreError> {
        let Some(id) = self.pick_id_for(media) else {
            return Ok(Vec::new());
        };
        let present = self.library.present_episodes(media, season).await?;
        let targets: BTreeSet<u32> = episodes
            .iter()
            .copied()
            .filter(|episode| !present.contains(episode))
            .collect();
        if targets.is_empty() {
            return Ok(Vec::new());
        }

        let url = self.install_url()?;
        let client = self.client()?;
        let mut queried: BTreeSet<u32> = BTreeSet::new();
        let mut results: Vec<(u32, Vec<StreamCandidate>)> = Vec::new();
        let mut pending = representative_seeds(&targets);

        while !pending.is_empty() {
            let merged = self
                .run_episode_wave(&client, &url, &id, season, pending)
                .await;
            for (episode, streams) in merged {
                queried.insert(episode);
                results.push((episode, streams));
            }
            let covered = compute_coverage(season, &targets, &results);
            if covered.len() == targets.len() {
                break;
            }
            pending = next_wave(&targets, &covered, &queried, SEASON_WAVE_SIZE);
        }

        Ok(results
            .into_iter()
            .flat_map(|(_, streams)| self.streams_to_candidates(streams))
            .collect())
    }

    /// Asks several episodes at once, up to the episode concurrency cap,
    /// preserving the order in which they were given.
    async fn run_episode_wave(
        &self,
        client: &StremioClient,
        url: &reqwest::Url,
        id: &str,
        season: u32,
        episodes: Vec<u32>,
    ) -> Vec<(u32, Vec<StreamCandidate>)> {
        let results = search_episodes(episodes, |episode| {
            self.episode_streams(client, url, id, season, episode)
        })
        .await;
        results
            .into_iter()
            .map(|result| (result.episode, result.streams))
            .collect()
    }

    /// The id to send, from a media reference rather than a query.
    fn pick_id_for(&self, media: &MediaRef) -> Option<String> {
        if self.accepts_only_tmdb() {
            return media.ids.tmdb.map(|id| format!("tmdb:{id}"));
        }
        if let Some(imdb) = media
            .ids
            .imdb
            .as_deref()
            .map(str::trim)
            .filter(|id| !id.is_empty())
        {
            return Some(imdb.to_owned());
        }
        let prefixes = self.manifest.merged_id_prefixes();
        let has_prefix = |needle: &str| {
            prefixes.iter().any(|prefix| {
                let lower = prefix.to_ascii_lowercase();
                lower == needle || lower == format!("{needle}:")
            })
        };
        if has_prefix("tmdb") {
            if let Some(tmdb) = media.ids.tmdb {
                return Some(format!("tmdb:{tmdb}"));
            }
        }
        if has_prefix("tvdb") {
            if let Some(tvdb) = media.ids.tvdb {
                return Some(format!("tvdb:{tvdb}"));
            }
        }
        None
    }

    fn install_url(&self) -> Result<reqwest::Url, CoreError> {
        reqwest::Url::parse(self.install_url.expose())
            .map_err(|_| CoreError::permanent("Stremio: the install URL is not a URL"))
    }
}

#[async_trait]
impl SearchSource for StremioSource {
    fn id(&self) -> SourceId {
        self.source_id.clone()
    }

    fn label(&self) -> String {
        self.addon_name.clone()
    }

    fn capabilities(&self) -> SearchCaps {
        let types = self.manifest.merged_types();
        SearchCaps {
            movies: types.iter().any(|kind| kind == "movie"),
            episodes: types.iter().any(|kind| kind == "series" || kind == "anime"),
            // Stremio has no season endpoint; the caller expands a season.
            season_packs: false,
            needs_external_ids: true,
        }
    }

    async fn search(&self, query: &SearchQuery) -> Result<Vec<RawCandidate>, CoreError> {
        let Some(id) = self.pick_id(query) else {
            return Ok(Vec::new());
        };
        let url = self.install_url()?;
        let client = self.client()?;

        let streams = match query.target {
            Target::Movie => self.movie_streams(&client, &url, &id).await,
            Target::Episode { season, episode } => {
                self.episode_streams(&client, &url, &id, season, episode)
                    .await
            }
            // A season needs its episode list and the library state, which only
            // `search_season` takes; `capabilities().season_packs` is false, so
            // callers expand a season into episodes first.
            Target::Season { .. } => Vec::new(),
        };
        Ok(self.streams_to_candidates(streams))
    }
}

#[cfg(test)]
#[path = "source_tests.rs"]
mod tests;

fn parse_stremio_status(msg: &str) -> Option<u16> {
    let idx = msg.find("HTTP ")?;
    let digits: String = msg[idx + 5..]
        .chars()
        .take_while(|c| c.is_ascii_digit())
        .collect();
    digits.parse::<u16>().ok()
}
