//! `SearchSource` over Prowlarr (`specs/torrent-debrid.md` rules P1-P10).
//!
//! The search shape (B-SRCH-04): the indexer list first, then one native
//! `GET /api/v1/search` request per lane for every indexer that names it —
//! never the same request twice — and one aggregate `type=search` request.
//! A response is JSON or Torznab XML (P6); both parse to the same items.
//! Download urls hide behind opaque references (P8, B-SEC-06); magnets are
//! kept as they are, because they carry no key.

use std::collections::HashSet;

use super::download_ref;
use async_trait::async_trait;
use flasharr_core::{
    domain::{
        ids::SourceId,
        locator::{Locator, TorrentSource},
        CoreError, InfoHash, SensitiveUrl,
    },
    ports::{RawCandidate, SearchCaps, SearchQuery, SearchSource},
};
use futures_util::StreamExt;

use super::{
    client::{ProwlarrClient, SearchRequest},
    download_ref::DownloadRefs,
    models::{Indexer, Item},
};

/// How many lane requests one search makes at most, as the legacy code did.
const MAX_LANE_REQUESTS: usize = 15;

/// How many hash-less candidates to probe for a magnet redirect.
///
/// Each probe is one request that reads a `Location` header. A search that
/// finds 40 hash-less candidates probes only this many; the first N are the
/// ones the ranking put on top, so the most relevant keep their grab link.
/// Bounded by the per-source timeout: 8 probes at concurrency 4 is two rounds
/// of [`HASH_PROBE_TIMEOUT`], which fits inside the fan-out's 20 s.
const MAX_HASH_PROBES: usize = 8;

/// How long one probe may take, peek included (B-EMU-NEW-1).
const HASH_PROBE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(8);

/// How long at most this many probes run at once. Prowlarr scrapes its
/// upstream indexer per request, so a dozen at once starve each other.
const HASH_PROBE_CONCURRENCY: usize = 4;

/// How long the redirect peek may take.
///
/// Prowlarr answers a download url only after scraping the indexer behind it,
/// which measured ~3 s on staging: a 2 s bound timed out on most candidates
/// and the `.torrent` fallback then failed too (a magnet redirect cannot be
/// fetched). The peek gets most of the probe's budget for that reason.
const HASH_PEEK_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(6);

/// One configured Prowlarr instance as a search source.
pub struct ProwlarrSource {
    id: SourceId,
    client: ProwlarrClient,
    refs: DownloadRefs,
    limit: usize,
    categories: Option<String>,
}

impl ProwlarrSource {
    pub fn new(
        id: SourceId,
        client: ProwlarrClient,
        refs: DownloadRefs,
        limit: usize,
        categories: Option<String>,
    ) -> Self {
        Self {
            id,
            client,
            refs,
            limit: limit.max(1),
            categories,
        }
    }

    /// The reference store, for the fetch side of a grab.
    pub fn refs(&self) -> &DownloadRefs {
        &self.refs
    }

    /// The client, for the health check and the fetch side.
    pub fn client(&self) -> &ProwlarrClient {
        &self.client
    }
}

#[async_trait]
impl SearchSource for ProwlarrSource {
    fn id(&self) -> SourceId {
        self.id.clone()
    }

    fn capabilities(&self) -> SearchCaps {
        SearchCaps {
            movies: true,
            episodes: true,
            season_packs: true,
            needs_external_ids: false,
        }
    }

    async fn search(&self, query: &SearchQuery) -> Result<Vec<RawCandidate>, CoreError> {
        let indexers = self.client.indexers().await?;
        let query_text = query.media.title.clone();
        let mut candidates = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();
        // Each request is keyed by its query shape: a lane projected for one
        // indexer is skipped when an earlier indexer projected the same shape,
        // so no byte-identical request leaves the source (B-SRCH-04).
        let mut issued: HashSet<String> = HashSet::new();
        let mut requests = 0usize;
        for lane in lanes(query) {
            for indexer in &indexers {
                if requests >= MAX_LANE_REQUESTS {
                    break;
                }
                if !indexer_supports_lane(indexer, &lane) {
                    continue;
                }
                let projected = lane.for_indexer(indexer);
                if !issued.insert(request_key(&projected, &query_text, self.limit)) {
                    continue;
                }
                requests += 1;
                let items = self.search_once(projected, &query_text).await?;
                add_items(&self.refs, &mut candidates, &mut seen, items);
            }
        }
        // The aggregate query catches anything the lanes missed.
        let aggregate = SearchRequest {
            query: query_text,
            search_type: "search".to_owned(),
            limit: self.limit,
            categories: self.categories.clone(),
            tmdb_id: None,
            imdb_id: None,
            tvdb_id: None,
            season: None,
            episode: None,
        };
        let items = self.request_items(&aggregate).await?;
        add_items(&self.refs, &mut candidates, &mut seen, items);
        self.fill_missing_hashes(&mut candidates).await;
        Ok(candidates)
    }
}

impl ProwlarrSource {
    /// Gives candidates without a hash the one their download url carries.
    ///
    /// A Newznab-style indexer gives Prowlarr neither an info hash nor a
    /// magnet: its result carries only a download url. That url either
    /// answers `301 Location: magnet:?xt=urn:btih:<hash>&tr=…` (a redirect
    /// the header alone reveals) or serves a `.torrent` body whose info
    /// dict hashes to the answer. Without the hash the Newznab emulation
    /// cannot emit the item at all, so the whole feed came back empty on
    /// staging (B-EMU-NEW-1).
    ///
    /// Each probe first peeks the redirect; if that is not a magnet, it
    /// fetches the `.torrent` and reads the hash from its bytes. At most
    /// [`MAX_HASH_PROBES`] candidates, each bounded by
    /// [`HASH_PROBE_TIMEOUT`]; a probe that fails leaves the candidate as
    /// it was and never fails the search.
    async fn fill_missing_hashes(&self, candidates: &mut [RawCandidate]) {
        let pending: Vec<(usize, String)> = candidates
            .iter()
            .enumerate()
            .filter(|(_, candidate)| candidate.info_hash.is_none())
            .filter_map(|(index, candidate)| match &candidate.locator {
                Locator::Torrent {
                    info_hash: None,
                    source: TorrentSource::TorrentUrl { url },
                } => url
                    .expose()
                    .strip_prefix("prowlarr-ref://")
                    .map(|reference| (index, reference.to_owned())),
                _ => None,
            })
            .take(MAX_HASH_PROBES)
            .collect();
        if pending.is_empty() {
            return;
        }
        tracing::warn!(
            pending = pending.len(),
            total = candidates.len(),
            "DIAG hash probes starting"
        );
        let probes = pending.into_iter().map(|(index, reference)| {
            let client = self.client.clone();
            let refs = self.refs.clone();
            async move {
                let found = tokio::time::timeout(HASH_PROBE_TIMEOUT, async {
                    // First: a redirect to a magnet is the cheapest answer, and
                    // a non-redirect status answers just as fast. A slow peek
                    // must not eat the `.torrent` fetch's budget, so it has its
                    // own shorter bound.
                    let peeked = tokio::time::timeout(
                        HASH_PEEK_TIMEOUT,
                        download_ref::peek_magnet(
                            &refs,
                            client.base(),
                            client.api_key(),
                            &reference,
                        ),
                    )
                    .await;
                    let magnet = match peeked {
                        Ok(Ok(Some(magnet))) => {
                            tracing::warn!(index, hash = %magnet.info_hash, "DIAG peek magnet");
                            Some(magnet)
                        }
                        Ok(Ok(None)) => {
                            tracing::warn!(index, "DIAG peek none");
                            None
                        }
                        Ok(Err(error)) => {
                            tracing::warn!(index, error = %error, "DIAG peek err");
                            None
                        }
                        Err(_) => {
                            tracing::warn!(index, "DIAG peek timeout");
                            None
                        }
                    };
                    if let Some(magnet) = magnet {
                        return Ok::<_, flasharr_core::domain::CoreError>(Some(magnet));
                    }
                    // Otherwise: fetch the .torrent and hash its info dict.
                    // Prowlarr scrapes the indexer on the first request, which
                    // is why this leg needs the larger share of the budget.
                    let fetched = download_ref::fetch_torrent(
                        &refs,
                        client.base(),
                        client.api_key(),
                        &reference,
                    )
                    .await;
                    let fetched = match fetched {
                        Ok(fetched) => fetched,
                        Err(error) => {
                            tracing::warn!(index, error = %error, "DIAG fetch err");
                            return Err(error);
                        }
                    };
                    let Some(hash) = fetched.info_hash else {
                        tracing::warn!(index, bytes = fetched.bytes.len(), "DIAG fetch no hash");
                        return Ok(None);
                    };
                    tracing::warn!(index, hash = %hash, "DIAG fetch ok");
                    Ok(Some(download_ref::MagnetRedirect {
                        info_hash: hash,
                        trackers: Vec::new(),
                        uri: String::new(),
                    }))
                })
                .await;
                match found {
                    Ok(Ok(Some(magnet))) => Some((index, magnet)),
                    Ok(Ok(None)) => {
                        tracing::warn!(index, "DIAG probe none");
                        None
                    }
                    Ok(Err(error)) => {
                        tracing::warn!(index, error = %error, "DIAG probe err");
                        None
                    }
                    Err(_) => {
                        tracing::warn!(index, "DIAG probe timeout");
                        None
                    }
                }
            }
        });
        // Cap probe concurrency: 12 simultaneous probes overwhelm Prowlarr's
        // upstream scrape and starve each other. Three at a time keeps the
        // fan-out fast without the stampede (B-EMU-NEW-1).
        let results: Vec<_> = futures_util::stream::iter(probes)
            .buffer_unordered(HASH_PROBE_CONCURRENCY)
            .collect()
            .await;
        for result in results {
            let Some((index, magnet)) = result else {
                continue;
            };
            let Some(candidate) = candidates.get_mut(index) else {
                continue;
            };
            // A magnet redirect rewrites the source; a .torrent fetch
            // keeps the original url (the grab will reuse the reference)
            // and only fills the hash.
            candidate.info_hash = Some(magnet.info_hash.clone());
            if !magnet.uri.is_empty() {
                candidate.locator = Locator::Torrent {
                    info_hash: Some(magnet.info_hash),
                    source: TorrentSource::Magnet {
                        uri: SensitiveUrl::new(magnet.uri),
                    },
                };
            } else {
                candidate.locator = Locator::Torrent {
                    info_hash: Some(magnet.info_hash),
                    source: match &candidate.locator {
                        Locator::Torrent { source, .. } => source.clone(),
                        _ => continue,
                    },
                };
            }
        }
    }

    async fn search_once(&self, lane: Lane, query_text: &str) -> Result<Vec<Item>, CoreError> {
        let request = SearchRequest {
            query: query_text.to_owned(),
            search_type: lane.search_type.to_owned(),
            limit: self.limit,
            categories: self.categories.clone(),
            tmdb_id: lane.tmdb_id,
            imdb_id: lane.imdb_id,
            tvdb_id: lane.tvdb_id,
            season: lane.season,
            episode: lane.episode,
        };
        self.request_items(&request).await
    }

    async fn request_items(&self, request: &SearchRequest) -> Result<Vec<Item>, CoreError> {
        let body = self.client.search(request).await?;
        let items = match Item::from_json_items(&body, self.limit) {
            Ok((items, _discarded)) => items,
            Err(_not_json) => Item::from_torznab_items(&body, self.limit),
        };
        Ok(items)
    }
}

/// One shaped query for a set of indexers (P2, B-SRCH-04).
#[derive(Debug, Clone)]
struct Lane {
    search_type: &'static str,
    tmdb_id: Option<String>,
    imdb_id: Option<String>,
    tvdb_id: Option<String>,
    season: Option<u32>,
    episode: Option<u32>,
}

/// The lanes a query needs (the legacy `prowlarr_lanes`): movie one lane;
/// a season one season-level lane; an episode two lanes, the episode-specific
/// one and the season-level one, so a season pack can still surface.
fn lanes(query: &SearchQuery) -> Vec<Lane> {
    let ids = &query.media.ids;
    let imdb = ids.imdb.clone();
    match query.target {
        // A series asked with a movie target is a series-level search (the
        // Newznab emulation maps `tvsearch` without a season to it, E16):
        // ask `tvsearch` with no season so any season can surface
        // (B-EMU-06, B-EMU-25).
        flasharr_core::domain::media::Target::Movie
            if query.media.kind == flasharr_core::domain::media::MediaKind::Series =>
        {
            vec![Lane {
                search_type: "tvsearch",
                tmdb_id: None,
                imdb_id: imdb,
                tvdb_id: ids.tvdb.map(|id| id.to_string()),
                season: None,
                episode: None,
            }]
        }
        flasharr_core::domain::media::Target::Movie => vec![Lane {
            search_type: "movie",
            tmdb_id: ids.tmdb.map(|id| id.to_string()),
            imdb_id: imdb,
            tvdb_id: None,
            season: None,
            episode: None,
        }],
        flasharr_core::domain::media::Target::Season { season } => {
            vec![tv_lane(imdb, ids.tvdb, season, None)]
        }
        flasharr_core::domain::media::Target::Episode { season, episode } => {
            vec![
                tv_lane(imdb.clone(), ids.tvdb, season, Some(episode)),
                tv_lane(imdb, ids.tvdb, season, None),
            ]
        }
    }
}

fn tv_lane(
    imdb_id: Option<String>,
    tvdb_id: Option<u32>,
    season: u32,
    episode: Option<u32>,
) -> Lane {
    Lane {
        search_type: "tvsearch",
        tmdb_id: None,
        imdb_id,
        tvdb_id: tvdb_id.map(|id| id.to_string()),
        season: Some(season),
        episode,
    }
}

/// The identity of one search request: two indexers producing the same key
/// produce the same bytes on the wire, so only the first is sent.
fn request_key(lane: &Lane, query_text: &str, limit: usize) -> String {
    format!(
        "{}\u{1f}{query_text}\u{1f}{limit}\u{1f}{}\u{1f}{}\u{1f}{}\u{1f}{:?}\u{1f}{:?}",
        lane.search_type,
        lane.tmdb_id.as_deref().unwrap_or(""),
        lane.imdb_id.as_deref().unwrap_or(""),
        lane.tvdb_id.as_deref().unwrap_or(""),
        lane.season,
        lane.episode,
    )
}

/// Whether an indexer answers a lane at all (legacy `indexer_supports_lane`).
fn indexer_supports_lane(indexer: &Indexer, lane: &Lane) -> bool {
    !indexer.params_for(lane.search_type).is_empty()
        && lane
            .season
            .is_none_or(|_| indexer.supports(lane.search_type, "season"))
        && lane
            .episode
            .is_none_or(|_| indexer.supports(lane.search_type, "ep"))
}

impl Lane {
    /// The lane with the ids an indexer does not support removed
    /// (legacy `lane_for_indexer`).
    fn for_indexer(&self, indexer: &Indexer) -> Lane {
        Lane {
            search_type: self.search_type,
            tmdb_id: self
                .tmdb_id
                .clone()
                .filter(|_| indexer.supports(self.search_type, "tmdbid")),
            imdb_id: self
                .imdb_id
                .clone()
                .filter(|_| indexer.supports(self.search_type, "imdbid")),
            tvdb_id: self
                .tvdb_id
                .clone()
                .filter(|_| indexer.supports(self.search_type, "tvdbid")),
            season: self.season,
            episode: self.episode,
        }
    }
}

/// Adds items as candidates, deduped by info hash or name+size (P7), with
/// download urls hidden behind references (P8).
fn add_items(
    refs: &DownloadRefs,
    candidates: &mut Vec<RawCandidate>,
    seen: &mut HashSet<String>,
    items: Vec<Item>,
) {
    for item in items {
        let key = match &item.info_hash {
            Some(hash) => format!("btih:{hash}"),
            None => format!("{}:{}", item.title.to_lowercase(), item.size.unwrap_or(0)),
        };
        if !seen.insert(key) {
            continue;
        }
        candidates.push(candidate_of(refs, item));
    }
}

fn candidate_of(refs: &DownloadRefs, item: Item) -> RawCandidate {
    let info_hash = item.info_hash.or_else(|| InfoHash::from_magnet(&item.url));
    let source = if item.url.starts_with("magnet:") {
        TorrentSource::Magnet {
            uri: SensitiveUrl::new(item.url),
        }
    } else {
        TorrentSource::TorrentUrl {
            url: SensitiveUrl::new(format!("prowlarr-ref://{}", refs.insert(item.url))),
        }
    };
    RawCandidate {
        name: item.title,
        file_name: None,
        size_bytes: item.size,
        locator: Locator::Torrent {
            info_hash: info_hash.clone(),
            source,
        },
        info_hash,
        seeders: item.seeders,
        origin_label: item.indexer,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use flasharr_core::domain::media::{ExternalIds, MediaKind, MediaRef, Target};

    fn query(target: Target) -> SearchQuery {
        SearchQuery {
            media: MediaRef {
                kind: MediaKind::Series,
                ids: ExternalIds {
                    tmdb: Some(42),
                    tvdb: Some(7),
                    imdb: Some("tt0123456".to_owned()),
                },
                title: "A Show".to_owned(),
                year: None,
            },
            target,
            aliases: Vec::new(),
        }
    }

    #[test]
    fn an_episode_has_two_lanes_and_a_season_one() {
        let found = lanes(&query(Target::Episode {
            season: 2,
            episode: 3,
        }));
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].search_type, "tvsearch");
        assert_eq!(found[0].season, Some(2));
        assert_eq!(found[0].episode, Some(3));
        assert_eq!(found[1].episode, None);
        let found = lanes(&query(Target::Season { season: 2 }));
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].episode, None);
    }

    #[test]
    fn lane_ids_are_dropped_for_indexers_that_do_not_list_them() {
        let mut indexer = Indexer {
            id: 1,
            name: "I".to_owned(),
            enable: true,
            protocol: "torrent".to_owned(),
            capabilities: super::super::models::IndexerCapabilities::default(),
        };
        indexer.capabilities.tv_search_params = vec!["q".to_owned(), "season".to_owned()];
        let lane = tv_lane(Some("tt0123456".to_owned()), Some(7), 2, Some(3));
        let projected = lane.for_indexer(&indexer);
        assert_eq!(projected.tvdb_id, None);
        assert_eq!(projected.imdb_id, None);
        assert_eq!(projected.season, Some(2));
        indexer.capabilities.tv_search_params.push("ep".to_owned());
        assert!(indexer_supports_lane(&indexer, &lane));
        indexer.capabilities.tv_search_params.pop();
        assert!(!indexer_supports_lane(&indexer, &lane));
    }

    #[test]
    fn candidates_carry_references_and_dedupe() {
        let refs = DownloadRefs::new();
        let mut candidates = Vec::new();
        let mut seen = HashSet::new();
        let hash = InfoHash::parse("abcdef0123456789abcdef0123456789abcdef01").unwrap();
        let item = |url: String| Item {
            title: "A Movie 2010 1080p".to_owned(),
            url,
            size: Some(2048),
            seeders: Some(12),
            info_hash: Some(hash.clone()),
            indexer: Some("I".to_owned()),
        };
        let items = vec![
            item("magnet:?xt=urn:btih:abcdef0123456789abcdef0123456789abcdef01".to_owned()),
            item("https://indexer.test/download/1?apikey=KEYTEST".to_owned()),
            item("https://indexer.test/download/2?apikey=KEYTEST".to_owned()),
        ];
        add_items(&refs, &mut candidates, &mut seen, items);
        assert_eq!(candidates.len(), 1, "the same hash is one candidate");
        assert!(candidates[0].locator.info_hash().is_some());
    }
}
