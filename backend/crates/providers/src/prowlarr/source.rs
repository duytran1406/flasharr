//! `SearchSource` over Prowlarr (`specs/torrent-debrid.md` rules P1-P10).
//!
//! The search shape (B-SRCH-04): the indexer list first, then one native
//! `GET /api/v1/search` request per lane for every indexer that names it —
//! never the same request twice — and one aggregate `type=search` request.
//! A response is JSON or Torznab XML (P6); both parse to the same items.
//! Download urls hide behind opaque references (P8, B-SEC-06); magnets are
//! kept as they are, because they carry no key.

use std::collections::HashSet;

use async_trait::async_trait;
use flasharr_core::{
    domain::{
        ids::SourceId,
        locator::{Locator, TorrentSource},
        CoreError, InfoHash, SensitiveUrl,
    },
    ports::{RawCandidate, SearchCaps, SearchQuery, SearchSource},
};
use futures_util::{stream, StreamExt};

use super::{
    client::{ProwlarrClient, SearchRequest},
    download_ref::{fetch_torrent, peek_magnet, DownloadRefs},
    models::{Indexer, Item},
};

/// How many lane requests one search makes at most, as the legacy code did.
const MAX_LANE_REQUESTS: usize = 15;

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
        let query_text = primary_query_text(query);
        let mut all_items: Vec<Item> = Vec::new();
        // Each request is keyed by its query shape: a lane projected for one
        // indexer is skipped when an earlier indexer projected the same shape,
        // so no byte-identical request leaves the source (B-SRCH-04).
        let mut issued: HashSet<String> = HashSet::new();
        let mut requests = 0usize;
        let mut any_ok = false;
        let mut last_error: Option<CoreError> = None;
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
                // Best-effort like the aggregate: one slow indexer timing a
                // lane out must not discard the lanes that already answered.
                match self.search_once(projected, &query_text).await {
                    Ok(items) => {
                        any_ok = true;
                        all_items.extend(items);
                    }
                    Err(error) => {
                        tracing::debug!(%error, "Prowlarr lane search failed; keeping other results");
                        last_error = Some(error);
                    }
                }
            }
        }
        // The aggregate query catches anything the lanes missed. It is
        // best-effort: Prowlarr waits for every enabled indexer before
        // answering, so one slow indexer can hold this call past the client
        // timeout. Losing the lane results (which already succeeded) to a
        // failed aggregate is the wrong trade — keep them.
        let aggregate_lane = Lane {
            search_type: "search",
            tmdb_id: None,
            imdb_id: None,
            tvdb_id: None,
            season: None,
            episode: None,
        };
        if issued.insert(request_key(&aggregate_lane, &query_text, self.limit)) {
            let aggregate = SearchRequest {
                query: query_text.clone(),
                search_type: "search".to_owned(),
                limit: self.limit,
                categories: self.categories.clone(),
                tmdb_id: None,
                imdb_id: None,
                tvdb_id: None,
                season: None,
                episode: None,
            };
            match self.request_items(&aggregate).await {
                Ok(items) => {
                    any_ok = true;
                    all_items.extend(items);
                }
                Err(error) => {
                    tracing::debug!(
                        error = %error,
                        "Prowlarr aggregate search failed; keeping lane results"
                    );
                    last_error = Some(error);
                }
            }
        }
        // Fallback text queries (bare title without year, then distinct aliases)
        // run only when the primary lanes + aggregate returned zero items.
        if all_items.is_empty() {
            for fallback_text in fallback_query_texts(query, &query_text) {
                if !issued.insert(request_key(&aggregate_lane, &fallback_text, self.limit)) {
                    continue;
                }
                let fallback_req = SearchRequest {
                    query: fallback_text,
                    search_type: "search".to_owned(),
                    limit: self.limit,
                    categories: self.categories.clone(),
                    tmdb_id: None,
                    imdb_id: None,
                    tvdb_id: None,
                    season: None,
                    episode: None,
                };
                match self.request_items(&fallback_req).await {
                    Ok(items) => {
                        any_ok = true;
                        let found_any = !items.is_empty();
                        all_items.extend(items);
                        if found_any {
                            break;
                        }
                    }
                    Err(error) => {
                        tracing::debug!(
                            error = %error,
                            "Prowlarr fallback search failed"
                        );
                        last_error = Some(error);
                    }
                }
            }
        }
        // Every request failed: report the source as failed, not as an empty
        // success. Partial success keeps what answered.
        if !any_ok {
            if let Some(error) = last_error {
                return Err(error);
            }
        }
        // Dedupe before enrichment, by the same key `add_items` uses (hash,
        // else title+size). Overlapping lanes return the same torrent under a
        // different encrypted download url each time, so deduping by url left
        // every copy in place and pushed real items past the peek cap.
        let mut seen: HashSet<String> = HashSet::new();
        let unique_items: Vec<Item> = all_items
            .into_iter()
            .filter(|item| seen.insert(dedupe_key(item)))
            .collect();
        // B-EMU-NEW-1: hash-less items are peeked at via their Prowlarr
        // download URL — a 301 redirect to a magnet URI carries the info
        // hash, which unlocks cache checking and the native BT path.
        // Items the peek cannot resolve stay as prowlarr-ref references
        // and the grab-time resolver fetches their `.torrent` as before.
        let enriched = enrich_hashes(&self.refs, &self.client, unique_items).await;
        let mut candidates = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();
        add_items(&self.refs, &mut candidates, &mut seen, enriched);
        Ok(candidates)
    }
}

/// Primary query string sent to Prowlarr: movie queries qualify with `year`
/// when known (and not already present in `title`) so sequels from other years
/// do not crowd out the target movie's releases.
fn primary_query_text(query: &SearchQuery) -> String {
    let trimmed = query.media.title.trim();
    if matches!(query.target, flasharr_core::domain::media::Target::Movie)
        && query.media.kind == flasharr_core::domain::media::MediaKind::Movie
    {
        if let Some(year) = query.media.year {
            let year_str = year.to_string();
            if !trimmed.is_empty() && !trimmed.contains(&year_str) {
                return format!("{trimmed} {year_str}");
            }
        }
    }
    query.media.title.clone()
}

fn push_fallback(out: &mut Vec<String>, seen: &mut HashSet<String>, candidate: &str, max: usize) {
    if out.len() >= max {
        return;
    }
    let clean = candidate.trim();
    if !clean.is_empty() && seen.insert(clean.to_lowercase()) {
        out.push(clean.to_owned());
    }
}

/// Bounded fallback query strings tried only when the primary Prowlarr lanes
/// and aggregate query returned zero items.
fn fallback_query_texts(query: &SearchQuery, primary: &str) -> Vec<String> {
    const MAX_FALLBACKS: usize = 3;
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    seen.insert(primary.trim().to_lowercase());

    push_fallback(&mut out, &mut seen, &query.media.title, MAX_FALLBACKS);
    let is_movie = matches!(query.target, flasharr_core::domain::media::Target::Movie)
        && query.media.kind == flasharr_core::domain::media::MediaKind::Movie;
    for alias in &query.aliases {
        let clean = alias.trim();
        if clean.is_empty() {
            continue;
        }
        if is_movie {
            if let Some(year) = query.media.year {
                let year_str = year.to_string();
                if !clean.contains(&year_str) {
                    push_fallback(
                        &mut out,
                        &mut seen,
                        &format!("{clean} {year_str}"),
                        MAX_FALLBACKS,
                    );
                }
            }
        }
        push_fallback(&mut out, &mut seen, clean, MAX_FALLBACKS);
        if out.len() >= MAX_FALLBACKS {
            break;
        }
    }
    out
}

/// How two results are recognised as the same torrent: the info hash when one
/// is known, else the lower-cased title with its size. The same key
/// `add_items` dedupes by, so pre-peek and post-peek agreement is exact.
fn dedupe_key(item: &Item) -> String {
    match &item.info_hash {
        Some(hash) => format!("btih:{hash}"),
        None => format!("{}:{}", item.title.to_lowercase(), item.size.unwrap_or(0)),
    }
}

impl ProwlarrSource {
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
        cache_hint: None,
        files: Vec::new(),
    }
}

/// Resolves info hashes for hash-less Prowlarr items (B-EMU-NEW-1).
///
/// Two indexer shapes exist:
///
/// 1. A `301 Location: magnet:?xt=urn:btih:HASH` redirect (LimeTorrents and
///    similar) — `peek_magnet` reads only the header, no body downloaded.
/// 2. A `200 application/x-bittorrent` response serving the `.torrent` bytes
///    directly (NetHD and similar) — `fetch_torrent` downloads the bytes and
///    parses the bencoded info dict for the hash.
///
/// Items that already carry a hash, or whose url is itself a magnet, pass
/// through. Hash-less items are resolved with bounded concurrency; a magnet
/// redirect populates the hash and swaps the url to the magnet itself, while
/// a `.torrent` response populates the hash and keeps the Prowlarr url so the
/// grab-time resolver can re-fetch the bytes for the native engine. A resolution
/// that fails, times out, or finds neither shape leaves the item unchanged —
/// the grab-time resolver still has one more chance then. The resolution
/// inserts a reference that an unchanged item's later `candidate_of` call
/// inserts again; the duplicate expires with the store's TTL.
async fn enrich_hashes(
    refs: &DownloadRefs,
    client: &ProwlarrClient,
    items: Vec<Item>,
) -> Vec<Item> {
    /// Concurrent resolution requests. Prowlarr can return hundreds of
    /// results; at 6 at a time the enrichment phase took over two minutes on
    /// staging and was cut off. These are cheap header reads or small
    /// `.torrent` downloads, each bounded below, so 16 in flight is safe and
    /// keeps a large result set finishing in reasonable time.
    const PEEK_CONCURRENCY: usize = 16;
    /// Per-item bound for a redirect peek. Observed redirect latency on
    /// staging is ~170ms, so 300ms is generous.
    const PEEK_BOUND: std::time::Duration = std::time::Duration::from_millis(300);
    /// Per-item bound for a `.torrent` download when the peek found no
    /// magnet. A cold NetHD fetch takes ~9 s from the host and can be slower
    /// from inside the container; 15 s matches the inner net_guard timeout
    /// so a genuinely dead connection still fails there, while a slow-but-
    /// working indexer gets headroom. After dedupe by title+size, the unique
    /// set is typically 20-30 items; at concurrency 16 the worst case (every
    /// item needs a fetch, all hit the bound) is ~30 s, well inside the
    /// widened source backstop.
    const FETCH_BOUND: std::time::Duration = std::time::Duration::from_secs(15);

    let (mut out, no_hash): (Vec<Item>, Vec<Item>) = items
        .into_iter()
        .partition(|item| item.info_hash.is_some() || InfoHash::from_magnet(&item.url).is_some());

    if no_hash.is_empty() {
        return out;
    }

    let to_peek = no_hash;

    let base = client.base().clone();
    let api_key = client.api_key().clone();
    let refs = refs.clone();
    let enriched: Vec<Item> = stream::iter(to_peek)
        .map(move |item| {
            let base = base.clone();
            let api_key = api_key.clone();
            let refs = refs.clone();
            async move {
                let reference = refs.insert(item.url.clone());
                let peeked = tokio::time::timeout(
                    PEEK_BOUND,
                    peek_magnet(&refs, &base, &api_key, &reference),
                )
                .await;
                // A magnet redirect is the cheap path. Everything else — no
                // redirect, a peek error, a peek timeout — falls through to
                // the `.torrent` fetch, because "the peek did not answer" is
                // not the same as "this indexer serves no torrent": a slow
                // answer would otherwise leave the item permanently hash-less.
                if let Ok(Ok(Some(redirect))) = peeked {
                    tracing::debug!(
                        title = %item.title,
                        hash = %redirect.info_hash,
                        "resolved a Prowlarr hash through a redirect peek"
                    );
                    return Item {
                        info_hash: Some(redirect.info_hash),
                        url: redirect.uri,
                        ..item
                    };
                }
                if let Err(error) = &peeked {
                    tracing::debug!(
                        title = %item.title,
                        bound_ms = PEEK_BOUND.as_millis() as u64,
                        "Prowlarr peek timed out, trying the .torrent"
                    );
                    let _ = error;
                }
                // No magnet: the indexer serves `.torrent` bytes directly
                // (e.g. NetHD). Download and parse the info dict. The url
                // stays the raw Prowlarr one, so candidate_of wraps it in a
                // fresh reference and the grab-time resolver can re-fetch.
                let fetched = tokio::time::timeout(
                    FETCH_BOUND,
                    fetch_torrent(&refs, &base, &api_key, &reference),
                )
                .await;
                match fetched {
                    Ok(Ok(torrent)) => match torrent.info_hash {
                        Some(hash) => {
                            tracing::debug!(
                                title = %item.title,
                                hash = %hash,
                                bytes = torrent.bytes.len(),
                                "resolved a Prowlarr hash from .torrent bytes"
                            );
                            Item {
                                info_hash: Some(hash),
                                ..item
                            }
                        }
                        None => {
                            tracing::debug!(
                                title = %item.title,
                                "Prowlarr .torrent has no readable info dict"
                            );
                            item
                        }
                    },
                    Ok(Err(error)) => {
                        tracing::debug!(
                            title = %item.title,
                            error = %error,
                            "Prowlarr .torrent fetch failed"
                        );
                        item
                    }
                    Err(_) => {
                        tracing::debug!(
                            title = %item.title,
                            bound_ms = FETCH_BOUND.as_millis() as u64,
                            "Prowlarr .torrent fetch timed out"
                        );
                        item
                    }
                }
            }
        })
        .buffer_unordered(PEEK_CONCURRENCY)
        .collect()
        .await;

    out.extend(enriched);
    out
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

    #[test]
    fn movie_primary_query_includes_year_and_falls_back_to_bare_title_and_aliases() {
        let movie_q = SearchQuery {
            media: MediaRef {
                kind: MediaKind::Movie,
                ids: ExternalIds {
                    tmdb: Some(265712),
                    tvdb: None,
                    imdb: Some("tt3331846".to_owned()),
                },
                title: "Stand by Me Doraemon".to_owned(),
                year: Some(2014),
            },
            target: Target::Movie,
            aliases: vec!["Doraemon Stand by Me".to_owned()],
        };
        let primary = primary_query_text(&movie_q);
        assert_eq!(primary, "Stand by Me Doraemon 2014");
        let fallbacks = fallback_query_texts(&movie_q, &primary);
        assert_eq!(
            fallbacks,
            vec![
                "Stand by Me Doraemon".to_owned(),
                "Doraemon Stand by Me 2014".to_owned(),
                "Doraemon Stand by Me".to_owned(),
            ]
        );
    }
}
