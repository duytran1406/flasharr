//! Turns a Newznab request into a search intent, runs it, maps candidates to
//! feed items (E12-E27).
//!
//! The search runs to the fan-out's own deadline: Newznab needs one response,
//! so the handler awaits the whole fan-out (E18, X4).

use std::{sync::Arc, time::Duration};

use flasharr_core::{
    app::search::{intent::SearchRequest, SearchService},
    domain::{
        locator::{Locator, TorrentSource},
        media::{ExternalIds, MediaKind, MediaRef, Target},
        release::ReleaseCandidate,
    },
    ports::MetadataProvider,
};

use super::{
    categories::{self, detect_category},
    ids::{normalize_imdb_id, resolve_ids},
    nzb,
    params::{decode_component, NewznabParams, TValue},
    xml::{
        build_error, build_feed, error_codes, extension_of, rfc2822_now, synthesize_title,
        FeedItem, TitleParts,
    },
};

/// Whether an item matches a category filter string.
///
/// The filter is comma-separated category ids (parent or subcat): "2000,5040".
fn matches_category(item: &FeedItem, filter: &str) -> bool {
    for part in filter.split(',') {
        if let Ok(id) = part.trim().parse::<u32>() {
            if item.category_parent == id || item.category_subcat == id {
                return true;
            }
        }
    }
    false
}

/// A search that ends in an error document instead of a feed.
#[derive(Debug)]
pub struct ErrorDoc {
    pub code: u32,
    pub message: String,
}

impl ErrorDoc {
    fn new(code: u32, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }

    /// The XML body of the error.
    pub fn to_xml(&self) -> String {
        build_error(self.code, &self.message)
    }
}

/// What a Newznab handler needs, already built.
pub struct SearchDeps {
    pub service: Arc<SearchService>,
    pub metadata: Vec<Arc<dyn MetadataProvider>>,
    pub host: String,
    pub api_key: String,
}

/// Context of the request, carried into every item.
#[derive(Debug, Clone)]
pub struct MediaCtx {
    pub tmdb_id: Option<u32>,
    pub tvdb_id: Option<u32>,
    pub season: Option<u32>,
    pub episode: Option<u32>,
    pub media_type: &'static str,
    pub title: String,
    pub year: Option<u16>,
}

/// Runs a `search`, `tvsearch` or `movie` request and returns the feed XML.
pub async fn handle_search(params: &NewznabParams, deps: &SearchDeps) -> Result<String, ErrorDoc> {
    let (request, ctx) = build_request(params, deps).await?;
    let intent = deps.service.resolve(&request).await;

    let (session, fanout) = deps
        .service
        .start(intent)
        .map_err(|err| ErrorDoc::new(error_codes::MISSING_PARAMETER, err.to_string()))?;
    fanout.run().await;
    session.finish();

    let pub_date = rfc2822_now();
    let mut items = Vec::new();
    for group in session.all_groups() {
        // E21 fix: a candidate from every source becomes an item.
        for candidate in &group.candidates {
            if let Some(item) = item_of(candidate, &ctx, &pub_date, deps) {
                // E22: category filter
                if let Some(ref cat_filter) = params.cat {
                    if !matches_category(&item, cat_filter) {
                        continue;
                    }
                }
                items.push(item);
            }
        }
    }
    let offset = usize::try_from(params.offset.unwrap_or(0)).unwrap_or(usize::MAX);
    let limit = usize::try_from(params.limit.unwrap_or(100)).unwrap_or(usize::MAX);
    let (page, total) = page_items(items, offset, limit);
    Ok(build_feed(&page, offset, total))
}

fn page_items<T>(items: Vec<T>, offset: usize, limit: usize) -> (Vec<T>, usize) {
    let total = items.len();
    (
        items
            .into_iter()
            .skip(offset)
            .take(limit.min(100))
            .collect(),
        total,
    )
}

/// The intent and item context of one request, or the error the client gets.
async fn build_request(
    params: &NewznabParams,
    deps: &SearchDeps,
) -> Result<(SearchRequest, MediaCtx), ErrorDoc> {
    match params.t.as_ref() {
        Some(TValue::Search) => search_request(params),
        Some(TValue::TvSearch) => tv_request(params, deps).await,
        Some(TValue::Movie) => movie_request(params, deps).await,
        Some(TValue::Unknown(name)) => Err(ErrorDoc::new(
            error_codes::UNKNOWN_FUNCTION,
            format!("Unknown function (t={name})"),
        )),
        Some(TValue::Caps) | None => Err(ErrorDoc::new(
            error_codes::MISSING_PARAMETER,
            "Missing required parameter: t",
        )),
    }
}

/// The term a probe-shaped request (no query, no ids) searches with.
///
/// Sonarr's indexer test is a bare `t=tvsearch&cat=5000,…` and Radarr's a
/// bare `t=movie&cat=2000,…` (captured on staging). Legacy answered such a
/// request with a fallback term (`phim`); the refactor's empty-feed rules
/// (E12, E17, Q5) made the probe see zero items and refuse the indexer.
/// "test" is a term the configured indexers answer (B-EMU-25).
/// ponytail: a fixed term depends on upstream indexers having "test" releases;
/// upgrade to a recent-items feed once the Fshare folder cache is ported (M7).
const PROBE_QUERY: &str = "test";

/// `t=search`: a free-text search; a missing `q` falls back to the probe
/// term so an indexer test still gets items (B-EMU-25, supersedes E12).
fn search_request(params: &NewznabParams) -> Result<(SearchRequest, MediaCtx), ErrorDoc> {
    let title = params.q.clone().unwrap_or_else(|| PROBE_QUERY.to_owned());
    // A free-text `t=search` can ask for anything. When the caller names a
    // season or episode, honour it as a TV query. When it names only TV
    // categories, honour that too: Sonarr's indexer probe is exactly
    // `t=search` with `cat=5000,5040,5045`, and a movie-pinned answer is
    // filtered away by the category filter, so the probe sees an empty feed
    // and refuses to save the indexer (B-EMU-25). Otherwise treat it as a
    // movie, which is what Prowlarr's own Newznab search sends.
    let is_tv =
        params.season.is_some() || params.ep.is_some() || asks_for_tv(params.cat.as_deref());
    let media_type = if is_tv { "tv" } else { "movie" };
    let media = MediaRef {
        kind: if is_tv {
            MediaKind::Series
        } else {
            MediaKind::Movie
        },
        ids: ExternalIds::default(),
        title: title.clone(),
        year: None,
    };
    let ctx = MediaCtx {
        tmdb_id: None,
        tvdb_id: None,
        season: params.season,
        episode: params.ep,
        media_type,
        title,
        year: None,
    };
    Ok((
        SearchRequest {
            media,
            target: Target::Movie,
        },
        ctx,
    ))
}

/// `t=tvsearch` (E15, E16).
async fn tv_request(
    params: &NewznabParams,
    deps: &SearchDeps,
) -> Result<(SearchRequest, MediaCtx), ErrorDoc> {
    let mut title = params.q.clone().unwrap_or_default();
    // A bare probe (no query, no ids) gets the fallback term, as legacy did
    // with `phim`; the Q5 empty-feed rule broke Sonarr's indexer test
    // (B-EMU-25).
    if title.is_empty() && params.tvdbid.is_none() && params.tmdbid.is_none() {
        title = PROBE_QUERY.to_owned();
    }

    let ids = resolve_ids(
        ExternalIds {
            tmdb: params.tmdbid,
            tvdb: params.tvdbid,
            imdb: None,
        },
        MediaKind::Series,
        &deps.metadata,
    )
    .await;

    // When Sonarr sends a tvsearch with ids but no query text, the title
    // must be resolved from metadata or the intent filter rejects every
    // candidate (an empty title never matches). Legacy resolved via TVDB
    // enrichment; the refactor does the same through the MetadataProvider
    // port (B-EMU-25, A-M5-2). The year is also captured so the feed's
    // synthesized title includes it — Radarr's release parser refuses
    // names without a year (A-M5-3).
    let mut resolved_year: Option<u16> = None;
    if title.is_empty() {
        let probe = MediaRef {
            kind: MediaKind::Series,
            ids: ids.clone(),
            title: String::new(),
            year: None,
        };
        for provider in &deps.metadata {
            if let Ok(Ok(details)) =
                tokio::time::timeout(std::time::Duration::from_secs(10), provider.details(&probe))
                    .await
            {
                if !details.media.title.is_empty() {
                    title = details.media.title;
                    resolved_year = details.media.year;
                    break;
                }
            }
        }
        if title.is_empty() {
            title = PROBE_QUERY.to_owned();
        }
    }

    let media = MediaRef {
        kind: MediaKind::Series,
        ids: ids.clone(),
        title: title.clone(),
        year: None,
    };
    // E16 fix: a request with no season searches the series, not season 1.
    // `Target::Movie` here reads "the whole thing": group validation stays
    // lenient so any season can surface (B-EMU-06). The Prowlarr source maps
    // a series with this target to a season-less `tvsearch` lane, so the
    // indexer is still asked as a TV indexer (B-EMU-25).
    let target = match (params.season, params.ep) {
        (Some(season), Some(episode)) => Target::Episode { season, episode },
        (Some(season), None) => Target::Season { season },
        (None, _) => Target::Movie,
    };
    let ctx = MediaCtx {
        tmdb_id: ids.tmdb,
        tvdb_id: ids.tvdb,
        season: params.season,
        episode: params.ep,
        media_type: "tv",
        title,
        year: resolved_year,
    };
    Ok((SearchRequest { media, target }, ctx))
}

/// `t=movie` (E17).
async fn movie_request(
    params: &NewznabParams,
    deps: &SearchDeps,
) -> Result<(SearchRequest, MediaCtx), ErrorDoc> {
    let mut title = params.q.clone().unwrap_or_default();
    // Radarr's bare probe gets the same fallback term (B-EMU-25, supersedes
    // E17's empty-feed rule for the probe shape).
    if title.is_empty() && params.tmdbid.is_none() && params.imdbid.is_none() {
        title = PROBE_QUERY.to_owned();
    }
    let ids = resolve_ids(
        ExternalIds {
            tmdb: params.tmdbid,
            tvdb: None,
            imdb: params.imdbid.as_deref().map(normalize_imdb_id),
        },
        MediaKind::Movie,
        &deps.metadata,
    )
    .await;
    // Same title-resolution fallback as tv_request, for a Radarr movie
    // search that carries ids but no query text (B-EMU-25, A-M5-2). The
    // year is also captured for the feed's synthesized title (A-M5-3).
    let mut resolved_year: Option<u16> = None;
    if title.is_empty() {
        let probe = MediaRef {
            kind: MediaKind::Movie,
            ids: ids.clone(),
            title: String::new(),
            year: None,
        };
        for provider in &deps.metadata {
            if let Ok(Ok(details)) =
                tokio::time::timeout(std::time::Duration::from_secs(10), provider.details(&probe))
                    .await
            {
                if !details.media.title.is_empty() {
                    title = details.media.title;
                    resolved_year = details.media.year;
                    break;
                }
            }
        }
        if title.is_empty() {
            title = PROBE_QUERY.to_owned();
        }
    }
    let media = MediaRef {
        kind: MediaKind::Movie,
        ids: ids.clone(),
        title: title.clone(),
        year: None,
    };
    let ctx = MediaCtx {
        tmdb_id: ids.tmdb,
        tvdb_id: None,
        season: None,
        episode: None,
        media_type: "movie",
        title,
        year: resolved_year,
    };
    Ok((
        SearchRequest {
            media,
            target: Target::Movie,
        },
        ctx,
    ))
}

/// Whether the category filter string names any TV category (parent 5000 or
/// a 5xxx subcat). Sonarr's indexer test probe is `t=search` with a TV-only
/// category list, so the answer must carry TV categories or the probe sees
/// an empty feed (B-EMU-25).
fn asks_for_tv(cat: Option<&str>) -> bool {
    let Some(cat) = cat else { return false };
    cat.split(',').any(|part| {
        let trimmed = part.trim();
        trimmed == "5000"
            || (trimmed.len() == 4
                && trimmed.starts_with('5')
                && trimmed.bytes().all(|b| b.is_ascii_digit()))
    })
}

/// The file code of an Fshare file locator.
fn fcode_of(locator: &Locator) -> Option<String> {
    let Locator::HostedFile { url } = locator else {
        return None;
    };
    let url = url.expose();
    let rest = url
        .strip_prefix("https://www.fshare.vn/file/")
        .or_else(|| url.strip_prefix("https://fshare.vn/file/"))?;
    let code = rest.split(['/', '?', '#']).next().unwrap_or(rest);
    (!code.is_empty()).then(|| code.to_owned())
}

/// One feed item from one candidate, or `None` when it cannot be downloaded.
fn item_of(
    candidate: &ReleaseCandidate,
    ctx: &MediaCtx,
    pub_date: &str,
    deps: &SearchDeps,
) -> Option<FeedItem> {
    let name = candidate.release.name.as_str();
    // The release name alone may not carry a season/episode marker, so
    // `detect_category` can mis-classify a TV candidate as a movie (and vice
    // versa). The request already knows the media type, so use it to pin the
    // parent category: a `t=tvsearch` answer is TV, a `t=movie` answer is a
    // movie. Sonarr and Radarr both reject an indexer whose probe returns
    // items in the wrong parent (B-EMU-25).
    let category = category_for(ctx.media_type, detect_category(name));
    let size_bytes = candidate.release.size_bytes.unwrap_or(0);
    let title = synthesize_title(&TitleParts {
        release_name: name,
        media_title: (!ctx.title.is_empty()).then_some(ctx.title.as_str()),
        year: ctx.year,
        season: ctx.season,
        episode: ctx.episode,
        resolution: candidate.release.resolution.map(resolution_label),
        source: candidate.release.source.as_deref(),
        video_codec: candidate.release.codec.as_deref(),
        audio_codec: None,
        extension: extension_of(name),
    });

    let (guid, link) = match &candidate.locator {
        Locator::HostedFile { .. } => {
            let fcode = fcode_of(&candidate.locator)?;
            // E14 fix: the link is the fake-NZB endpoint, never a raw Fshare page.
            let link = build_link(deps, "fcode", &fcode, &ctx.title);
            (format!("fshare://{fcode}"), link)
        }
        Locator::Torrent {
            source: torrent_src,
            ..
        } => {
            let file_name = ctx.title.clone();
            // B-EMU-NEW-1 (ADR 0012): a candidate without a known hash that
            // came from Prowlarr carries its download reference instead. The
            // NZB handed to Sonarr at grab time resolves the hash through
            // `ProwlarrResolver`, so the feed item uses `prowlarr_ref=` here.
            match torrent_hash(candidate) {
                Some(hash) => {
                    let mut link = build_link(deps, "info_hash", &hash, &file_name);
                    // B-EMU-20: the grabbed download reaches the client with
                    // the candidate's own trackers, so they travel in the link.
                    for tracker in trackers_of(torrent_src) {
                        link.push_str("&tracker=");
                        link.push_str(&url_encode(&tracker));
                    }
                    (format!("torrent://{hash}"), link)
                }
                None => {
                    let reference = prowlarr_reference_of(torrent_src)?;
                    let link = build_link(deps, "prowlarr_ref", &reference, &file_name);
                    (format!("prowlarr-ref://{reference}"), link)
                }
            }
        }
        _ => return None,
    };

    let mut link = link;
    for (key, value) in [
        ("tmdb_id", ctx.tmdb_id.map(|v| v.to_string())),
        ("tvdb_id", ctx.tvdb_id.map(|v| v.to_string())),
        ("media_type", Some(ctx.media_type.to_owned())),
        ("season", ctx.season.map(|v| v.to_string())),
        ("episode", ctx.episode.map(|v| v.to_string())),
    ] {
        if let Some(value) = value {
            link.push('&');
            link.push_str(key);
            link.push('=');
            link.push_str(&url_encode(&value));
        }
    }
    Some(FeedItem {
        title,
        guid,
        link,
        size_bytes,
        pub_date_rfc2822: pub_date.to_owned(),
        category_subcat: category.subcategory,
        category_parent: category.parent,
    })
}

/// The `tr=` values of a magnet, in order. A `.torrent` URL carries none: the
/// file itself holds them (B-EMU-20).
pub fn trackers_of(source: &TorrentSource) -> Vec<String> {
    let TorrentSource::Magnet { uri } = source else {
        return Vec::new();
    };
    uri.expose()
        .split('&')
        .filter_map(|pair| pair.strip_prefix("tr="))
        .filter(|value| !value.is_empty())
        // A magnet percent-encodes its trackers; decoding here means the link
        // builder's `url_encode` encodes them exactly once. Skipping this
        // double-encoded them (`%253A` for `:`), so the client received
        // announce urls it could not parse (B-EMU-24).
        .map(decode_component)
        .collect()
}

/// The lowercase 40-hex hash of a torrent candidate.
fn torrent_hash(candidate: &ReleaseCandidate) -> Option<String> {
    if let Some(hash) = &candidate.info_hash {
        return Some(hash.to_string());
    }
    candidate.locator.info_hash().map(ToString::to_string)
}

/// The opaque Prowlarr download reference of a torrent source, when it is
/// one. Used by `item_of` to build a grab link that resolves the hash at
/// download time instead of dropping a hash-less candidate (B-EMU-NEW-1,
/// ADR 0012).
fn prowlarr_reference_of(source: &TorrentSource) -> Option<String> {
    let TorrentSource::TorrentUrl { url } = source else {
        return None;
    };
    url.expose()
        .strip_prefix("prowlarr-ref://")
        .filter(|r| nzb::is_prowlarr_reference(r))
        .map(ToString::to_string)
}

fn resolution_label(resolution: flasharr_core::domain::release::Resolution) -> &'static str {
    use flasharr_core::domain::release::Resolution;
    match resolution {
        Resolution::Sd => "480p",
        Resolution::Hd720 => "720p",
        Resolution::Hd1080 => "1080p",
        Resolution::Uhd2160 => "2160p",
    }
}

/// The download link of one item (E35, E36), with the key embedded (E38).
///
/// Uses the configured public URL, or HTTP for the host-only default.
fn build_link(deps: &SearchDeps, source_param: &str, source_value: &str, title: &str) -> String {
    let host = deps.host.trim_end_matches('/');
    let scheme = if host.starts_with("http://") || host.starts_with("https://") {
        ""
    } else {
        "http://"
    };
    let mut link = format!(
        "{scheme}{host}/newznab/api/download?{source_param}={source_value}&apikey={}",
        deps.api_key
    );
    if !title.is_empty() {
        link.push_str("&title=");
        link.push_str(&url_encode(title));
    }
    link
}

/// Percent-encodes a query value, spaces as `+`.
pub fn url_encode(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char);
            }
            b' ' => out.push('+'),
            other => out.push_str(&format!("%{other:02X}")),
        }
    }
    out
}

/// A torrent candidate that has no known source at all is not emitted.
pub fn is_downloadable_source(source: &TorrentSource) -> bool {
    match source {
        TorrentSource::Magnet { uri } => !uri.expose().is_empty(),
        TorrentSource::TorrentUrl { url } => !url.expose().is_empty(),
    }
}

/// Pins the category parent to the media type the request asked for.
///
/// A release name without a season/episode marker (`dead.end.job.1080p...`)
/// parses as a movie even when the client asked for TV, and Sonarr rejects an
/// indexer whose probe returns items outside its configured categories
/// (B-EMU-25). The request's media type wins over the name's shape; the HD/
/// UHD class survives the move.
fn category_for(media_type: &str, detected: categories::Category) -> categories::Category {
    let uhd = matches!(detected.subcategory, 2045 | 5045);
    match media_type {
        "tv" => {
            if uhd {
                categories::Category::TV_UHD
            } else {
                categories::Category::TV_HD
            }
        }
        _ => {
            if uhd {
                categories::Category::MOVIE_UHD
            } else {
                categories::Category::MOVIE_HD
            }
        }
    }
}

/// Logs a request without its key or URLs (X8).
pub fn log_request(params: &NewznabParams) {
    let function = match params.t.as_ref() {
        Some(TValue::Caps) => "caps",
        Some(TValue::Search) => "search",
        Some(TValue::TvSearch) => "tvsearch",
        Some(TValue::Movie) => "movie",
        Some(TValue::Unknown(_)) => "unknown",
        None => "missing",
    };
    tracing::info!(
        function,
        season = params.season,
        episode = params.ep,
        has_query = params.q.is_some(),
        query = params.q.as_deref().unwrap_or(""),
        categories = params.cat.as_deref().unwrap_or(""),
        "newznab request"
    );
}

/// How long a search may take before the handler answers with what it has.
pub const SEARCH_DEADLINE: Duration = Duration::from_secs(30);

/// Fails a search that runs past the deadline.
pub async fn with_deadline<F, T>(future: F) -> Option<T>
where
    F: std::future::Future<Output = T>,
{
    tokio::time::timeout(SEARCH_DEADLINE, future).await.ok()
}

#[cfg(test)]
#[path = "search_tests.rs"]
mod tests;
