//! `1337x` public movie & TV tracker adapter (`PLUGIN = "x1337"`, default `https://1337x.to`).
//!
//! Searches `/category-search/<query>/<Movies|TV>/1/` (or `/search/<query>/1/` for
//! uncategorized queries), parses result table rows (detail path, title, seeders,
//! leechers, human size), and fetches the top `N` matching detail pages (default `8`,
//! bounded concurrency `2` with polite `>= 1500 ms` pacing) to extract magnet links.

use std::{
    collections::HashSet,
    time::{Duration, Instant},
};

use async_trait::async_trait;
use flasharr_core::{
    domain::{
        ids::SourceId,
        locator::{Locator, TorrentSource},
        media::{MediaKind, Target},
        CoreError, InfoHash, SensitiveUrl,
    },
    ports::{ProviderHealth, ProviderStatus, RawCandidate, SearchCaps, SearchQuery, SearchSource},
};
use futures_util::{stream, StreamExt};

use super::{
    build_magnet, encode_uri_component, normalize_words, parse_human_size, unescape_entities,
    TrackerClient, MIN_REQUEST_INTERVAL,
};

/// Stable plugin identifier for 1337x.
pub const PLUGIN: &str = "x1337";

/// Human-readable display name for 1337x.
pub const DISPLAY_NAME: &str = "1337x";

/// Default public 1337x mirror URL.
pub const DEFAULT_BASE_URL: &str = "https://1337x.to";

/// Default cap on torrent detail pages fetched per search.
pub const DEFAULT_MAX_DETAIL_FETCHES: usize = 8;

/// Hard upper bound on torrent detail pages fetched per search.
pub const MAX_DETAIL_FETCHES_CAP: usize = 25;

/// Bounded concurrency used while fetching 1337x detail pages.
pub const DETAIL_CONCURRENCY: usize = 2;

/// One parsed row from a 1337x search result HTML table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct X1337SearchRow {
    pub detail_path: String,
    pub title: String,
    pub seeders: Option<u32>,
    pub leechers: Option<u32>,
    pub size_bytes: Option<u64>,
}

/// Built-in zero-Prowlarr `1337x` search source and health checker.
#[derive(Clone)]
pub struct X1337Source {
    id: SourceId,
    client: TrackerClient,
    max_detail_fetches: usize,
}

impl X1337Source {
    /// Creates a 1337x adapter against `base_url` with polite request pacing.
    pub fn new(
        id: SourceId,
        base_url: &str,
        min_interval: Duration,
        max_detail_fetches: usize,
    ) -> Result<Self, CoreError> {
        let client = TrackerClient::new(DISPLAY_NAME, base_url, min_interval)?;
        Ok(Self::with_client(id, client, max_detail_fetches))
    }

    /// Creates a 1337x adapter with [`DEFAULT_BASE_URL`], [`MIN_REQUEST_INTERVAL`],
    /// and [`DEFAULT_MAX_DETAIL_FETCHES`].
    pub fn with_default_base(id: SourceId) -> Result<Self, CoreError> {
        Self::new(
            id,
            DEFAULT_BASE_URL,
            MIN_REQUEST_INTERVAL,
            DEFAULT_MAX_DETAIL_FETCHES,
        )
    }

    /// Wraps an already-constructed [`TrackerClient`].
    pub fn with_client(id: SourceId, client: TrackerClient, max_detail_fetches: usize) -> Self {
        Self {
            id,
            client,
            max_detail_fetches: max_detail_fetches.clamp(1, MAX_DETAIL_FETCHES_CAP),
        }
    }

    /// Enforces public-IP-only DNS resolution even for the configured `base_url`.
    pub fn with_strict_public_only(mut self, strict: bool) -> Self {
        self.client = self.client.with_strict_public_only(strict);
        self
    }

    /// Returns the underlying [`TrackerClient`].
    pub fn client(&self) -> &TrackerClient {
        &self.client
    }

    /// Maximum detail pages fetched per search (`1..=25`).
    pub fn max_detail_fetches(&self) -> usize {
        self.max_detail_fetches
    }
}

#[async_trait]
impl SearchSource for X1337Source {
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
        let Some(search_path) = build_search_path(query) else {
            return Ok(Vec::new());
        };
        let search_url = self.client.endpoint_url(&search_path)?;
        let search_html = self.client.get_text(&search_url).await?;
        let parsed_rows = parse_search_rows(&search_html);
        let selected = select_top_rows(parsed_rows, query, self.max_detail_fetches);
        if selected.is_empty() {
            return Ok(Vec::new());
        }
        self.fetch_detail_candidates(selected).await
    }
}

#[async_trait]
impl ProviderHealth for X1337Source {
    async fn check(&self) -> ProviderStatus {
        let started = Instant::now();
        let outcome = async {
            let url = self.client.endpoint_url("/")?;
            let html = self.client.get_text(&url).await?;
            let lower = html.to_ascii_lowercase();
            if !lower.contains("<html") && !lower.contains("<body") && !lower.contains("1337x") {
                return Err(CoreError::unavailable(
                    "1337x: home page did not return expected HTML",
                ));
            }
            Ok::<(), CoreError>(())
        }
        .await;
        let latency_ms = Some(started.elapsed().as_millis() as u64);
        match outcome {
            Ok(()) => ProviderStatus {
                healthy: true,
                message: "1337x mirror answered the status check.".to_owned(),
                latency_ms,
            },
            Err(error) => ProviderStatus {
                healthy: false,
                message: error.message().to_owned(),
                latency_ms,
            },
        }
    }
}

impl X1337Source {
    async fn fetch_detail_candidates(
        &self,
        rows: Vec<X1337SearchRow>,
    ) -> Result<Vec<RawCandidate>, CoreError> {
        let mut targets = Vec::with_capacity(rows.len());
        for (idx, row) in rows.into_iter().enumerate() {
            if let Ok(url) = self.client.same_origin_url(&row.detail_path) {
                targets.push((idx, row, url));
            }
        }
        if targets.is_empty() {
            return Ok(Vec::new());
        }
        let client = self.client.clone();
        let outcomes: Vec<(usize, Result<Option<RawCandidate>, CoreError>)> = stream::iter(targets)
            .map(move |(idx, row, url)| {
                let client = client.clone();
                async move {
                    let res = client.get_text(&url).await.map(|html| {
                        extract_detail_magnet(&html, &row.title)
                            .map(|(magnet, hash)| candidate_from_row(row, magnet, hash))
                    });
                    (idx, res)
                }
            })
            .buffer_unordered(DETAIL_CONCURRENCY)
            .collect()
            .await;
        collect_detail_outcomes(outcomes)
    }
}

fn collect_detail_outcomes(
    mut outcomes: Vec<(usize, Result<Option<RawCandidate>, CoreError>)>,
) -> Result<Vec<RawCandidate>, CoreError> {
    outcomes.sort_by_key(|(idx, _)| *idx);
    let mut any_ok = false;
    let mut first_err: Option<CoreError> = None;
    let mut seen_hashes = HashSet::new();
    let mut candidates = Vec::new();
    for (_, outcome) in outcomes {
        match outcome {
            Ok(Some(candidate)) => {
                any_ok = true;
                let keep = candidate
                    .info_hash
                    .as_ref()
                    .is_none_or(|h| seen_hashes.insert(h.clone()));
                if keep {
                    candidates.push(candidate);
                }
            }
            Ok(None) => {
                any_ok = true;
            }
            Err(error) => {
                tracing::debug!(%error, "1337x detail fetch failed");
                if first_err.is_none() {
                    first_err = Some(error);
                }
            }
        }
    }
    if !any_ok {
        if let Some(error) = first_err {
            return Err(error);
        }
    }
    Ok(candidates)
}

fn candidate_from_row(row: X1337SearchRow, magnet: String, info_hash: InfoHash) -> RawCandidate {
    let _leechers = row.leechers;
    RawCandidate {
        name: row.title,
        file_name: None,
        size_bytes: row.size_bytes,
        locator: Locator::Torrent {
            info_hash: Some(info_hash.clone()),
            source: TorrentSource::Magnet {
                uri: SensitiveUrl::new(magnet),
            },
        },
        info_hash: Some(info_hash),
        seeders: row.seeders,
        origin_label: Some(DISPLAY_NAME.to_owned()),
        cache_hint: None,
        files: Vec::new(),
    }
}

/// Builds the 1337x search URL path (`/category-search/<q>/<Movies|TV>/1/` or
/// `/search/<q>/1/`).
pub fn build_search_path(query: &SearchQuery) -> Option<String> {
    let primary = query.media.title.trim();
    let title = if !primary.is_empty() {
        primary
    } else {
        query
            .aliases
            .iter()
            .map(|a| a.trim())
            .find(|a| !a.is_empty())?
    };
    let is_tv = query.media.kind == MediaKind::Series
        || matches!(query.target, Target::Episode { .. } | Target::Season { .. });
    if is_tv {
        let text = match query.target {
            Target::Episode { season, episode } => {
                format!("{title} S{season:02}E{episode:02}")
            }
            Target::Season { season } => format!("{title} S{season:02}"),
            Target::Movie => title.to_owned(),
        };
        return Some(format!(
            "/category-search/{}/TV/1/",
            encode_uri_component(&text)
        ));
    }
    let has_movie_meta = query.media.year.is_some()
        || query.media.ids.imdb.is_some()
        || query.media.ids.tmdb.is_some();
    if has_movie_meta {
        let text = match query.media.year {
            Some(year) if !title.contains(&year.to_string()) => format!("{title} {year}"),
            _ => title.to_owned(),
        };
        return Some(format!(
            "/category-search/{}/Movies/1/",
            encode_uri_component(&text)
        ));
    }
    Some(format!("/search/{}/1/", encode_uri_component(title)))
}

/// Parses 1337x search result HTML rows into [`X1337SearchRow`] entries.
pub fn parse_search_rows(html: &str) -> Vec<X1337SearchRow> {
    let lower = html.to_ascii_lowercase();
    let mut rows = Vec::new();
    let mut seen_paths = HashSet::new();
    let mut cursor = 0usize;
    while let Some(rel_start) = lower.get(cursor..).and_then(|s| s.find("<tr")) {
        let tr_start = cursor + rel_start;
        let Some(rel_end) = lower.get(tr_start..).and_then(|s| s.find("</tr>")) else {
            break;
        };
        let tr_end = tr_start + rel_end + "</tr>".len();
        if let Some(tr_slice) = html.get(tr_start..tr_end) {
            if let Some(row) = parse_single_row(tr_slice) {
                if seen_paths.insert(row.detail_path.clone()) {
                    rows.push(row);
                }
            }
        }
        cursor = tr_end;
    }
    rows
}

fn parse_single_row(tr_html: &str) -> Option<X1337SearchRow> {
    let (detail_path, title) = extract_torrent_link(tr_html)?;
    let cells = extract_td_cells(tr_html);
    let seeders = find_cell(&cells, &["seeds", "coll-2"], 1).and_then(parse_cell_u32);
    let leechers = find_cell(&cells, &["leeches", "coll-3"], 2).and_then(parse_cell_u32);
    let size_bytes = find_cell(&cells, &["size", "coll-4"], 4).and_then(parse_size_cell);
    Some(X1337SearchRow {
        detail_path,
        title,
        seeders,
        leechers,
        size_bytes,
    })
}

fn extract_torrent_link(tr_html: &str) -> Option<(String, String)> {
    let lower = tr_html.to_ascii_lowercase();
    let mut cursor = 0usize;
    while let Some(rel) = lower.get(cursor..).and_then(|s| s.find("<a")) {
        let a_start = cursor + rel;
        let Some(tag_close) = lower.get(a_start..).and_then(|s| s.find('>')) else {
            break;
        };
        let head_end = a_start + tag_close;
        let Some(end_rel) = lower.get(head_end + 1..).and_then(|s| s.find("</a>")) else {
            break;
        };
        let body_end = head_end + 1 + end_rel;
        let head = tr_html.get(a_start..head_end)?;
        if let Some(href) = extract_attr(head, "href") {
            if is_valid_detail_href(&href) {
                let inner = tr_html.get(head_end + 1..body_end).unwrap_or("");
                let title = strip_html_tags(inner);
                if !title.is_empty() {
                    return Some((href, title));
                }
            }
        }
        cursor = body_end + "</a>".len();
    }
    None
}

fn is_valid_detail_href(href: &str) -> bool {
    let trimmed = href.trim();
    trimmed.starts_with("/torrent/")
        || ((trimmed.starts_with("http://") || trimmed.starts_with("https://"))
            && trimmed.contains("/torrent/"))
}

fn extract_td_cells(tr_html: &str) -> Vec<(String, String)> {
    let lower = tr_html.to_ascii_lowercase();
    let mut cells = Vec::new();
    let mut cursor = 0usize;
    while let Some(rel) = lower.get(cursor..).and_then(|s| s.find("<td")) {
        let td_start = cursor + rel;
        let Some(tag_close) = lower.get(td_start..).and_then(|s| s.find('>')) else {
            break;
        };
        let head_end = td_start + tag_close;
        let Some(end_rel) = lower.get(head_end + 1..).and_then(|s| s.find("</td>")) else {
            break;
        };
        let body_end = head_end + 1 + end_rel;
        let head = tr_html.get(td_start..head_end).unwrap_or("");
        let class_name = extract_attr(head, "class")
            .unwrap_or_default()
            .to_ascii_lowercase();
        let inner = tr_html.get(head_end + 1..body_end).unwrap_or("").to_owned();
        cells.push((class_name, inner));
        cursor = body_end + "</td>".len();
    }
    cells
}

fn find_cell<'a>(
    cells: &'a [(String, String)],
    classes: &[&str],
    fallback_index: usize,
) -> Option<&'a str> {
    for (class_attr, body) in cells {
        if classes.iter().any(|wanted| class_attr.contains(wanted)) {
            return Some(body.as_str());
        }
    }
    cells.get(fallback_index).map(|(_, body)| body.as_str())
}

fn parse_cell_u32(cell_html: &str) -> Option<u32> {
    let text = strip_html_tags(cell_html).replace(',', "");
    text.split_whitespace().next()?.parse::<u32>().ok()
}

fn parse_size_cell(cell_html: &str) -> Option<u64> {
    // 1337x embeds `<span class="seeds">312</span>` inside `<td class="coll-4 size">`.
    let lower = cell_html.to_ascii_lowercase();
    let before_span = match lower.find("<span") {
        Some(idx) => cell_html.get(..idx).unwrap_or(cell_html),
        None => cell_html,
    };
    parse_human_size(&strip_html_tags(before_span))
}

fn strip_html_tags(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut in_tag = false;
    for ch in input.chars() {
        match ch {
            '<' => {
                in_tag = true;
                out.push(' ');
            }
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    unescape_entities(&out)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn extract_attr(tag_head: &str, attr_name: &str) -> Option<String> {
    let lower = tag_head.to_ascii_lowercase();
    for quote in ['"', '\''] {
        let needle = format!("{attr_name}={quote}");
        if let Some(pos) = lower.find(&needle) {
            let start = pos + needle.len();
            let after = tag_head.get(start..)?;
            let end = after.find(quote)?;
            return Some(unescape_entities(after.get(..end)?.trim()));
        }
    }
    None
}

fn select_top_rows(
    rows: Vec<X1337SearchRow>,
    query: &SearchQuery,
    cap: usize,
) -> Vec<X1337SearchRow> {
    let mut filtered: Vec<X1337SearchRow> = rows
        .into_iter()
        .filter(|row| row_matches_query(&row.title, query))
        .collect();
    filtered.sort_by_key(|row| std::cmp::Reverse(row.seeders.unwrap_or(0)));
    filtered.truncate(cap.max(1));
    filtered
}

fn row_matches_query(row_title: &str, query: &SearchQuery) -> bool {
    let row_words: HashSet<String> = normalize_words(row_title).into_iter().collect();
    let mut titles = Vec::new();
    if !query.media.title.trim().is_empty() {
        titles.push(query.media.title.as_str());
    }
    for alias in &query.aliases {
        if !alias.trim().is_empty() {
            titles.push(alias.as_str());
        }
    }
    if titles.is_empty() {
        return true;
    }
    titles.into_iter().any(|wanted| {
        let words = normalize_words(wanted);
        if words.is_empty() {
            return true;
        }
        let required = words.len().div_ceil(2);
        let matched = words.iter().filter(|w| row_words.contains(*w)).count();
        matched >= required
    })
}

/// Extracts `(magnet_uri, info_hash)` from a 1337x torrent detail HTML page.
pub fn extract_detail_magnet(html: &str, fallback_title: &str) -> Option<(String, InfoHash)> {
    let lower = html.to_ascii_lowercase();
    for quote in ['"', '\''] {
        let needle = format!("href={quote}magnet:?");
        let mut cursor = 0usize;
        while let Some(rel) = lower.get(cursor..).and_then(|s| s.find(&needle)) {
            let uri_start = cursor + rel + format!("href={quote}").len();
            let Some(after) = html.get(uri_start..) else {
                break;
            };
            let Some(end) = after.find(quote) else {
                break;
            };
            let magnet = unescape_entities(after.get(..end)?.trim());
            if let Some(hash) = InfoHash::from_magnet(&magnet) {
                return Some((magnet, hash));
            }
            cursor = uri_start + end;
        }
    }
    if let Some(pos) = lower.find("infohash") {
        let tail = html.get(pos..html.len().min(pos + 512)).unwrap_or("");
        for token in strip_html_tags(tail).split_whitespace() {
            if token.len() == 40 && token.bytes().all(|b| b.is_ascii_hexdigit()) {
                if let Ok(hash) = InfoHash::parse(token) {
                    return Some((build_magnet(&hash, fallback_title), hash));
                }
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    };

    use axum::{routing::get, Router};
    use flasharr_core::domain::media::{ExternalIds, MediaRef};

    const SEARCH_HTML_FIXTURE: &str = r#"
    <!DOCTYPE html>
    <html><body>
    <table class="table-list table table-responsive table-striped">
      <tbody>
        <tr>
          <td class="coll-1 name">
            <a href="/sub/42/0/" class="icon"><i class="flaticon-hd"></i></a>
            <a href="/torrent/1001/Inception-2010-1080p-BluRay-x264-SPARKS/">Inception.2010.1080p.BluRay.x264-SPARKS</a>
          </td>
          <td class="coll-2 seeds">312</td>
          <td class="coll-3 leeches">45</td>
          <td class="coll-date">Oct. 12th '23</td>
          <td class="coll-4 size mob-uploader">7.6 GB<span class="seeds">312</span></td>
          <td class="coll-5 uploader"><a href="/user/SPARKS/">SPARKS</a></td>
        </tr>
        <tr>
          <td class="coll-1 name">
            <a href="/sub/54/0/" class="icon"></a>
            <a href="/torrent/1002/Inception-2010-2160p-UHD-BluRay-x265-IAMABLE/">Inception.2010.2160p.UHD.BluRay.x265-IAMABLE</a>
          </td>
          <td class="coll-2 seeds">540</td>
          <td class="coll-3 leeches">88</td>
          <td class="coll-date">Nov. 1st '24</td>
          <td class="coll-4 size mob-uploader">24.5 GB<span class="seeds">540</span></td>
          <td class="coll-5 uploader">IAMABLE</td>
        </tr>
        <tr>
          <td class="coll-1 name">
            <a href="/torrent/1003/Inception-2010-720p-BRRip-XviD/">Inception.2010.720p.BRRip.XviD</a>
          </td>
          <td class="coll-2 seeds">42</td>
          <td class="coll-3 leeches">5</td>
          <td class="coll-date">Jan. 3rd '21</td>
          <td class="coll-4 size mob-uploader">850.5 MB<span class="seeds">42</span></td>
          <td class="coll-5 uploader">OLD</td>
        </tr>
        <tr>
          <td class="coll-1 name">
            <a href="/torrent/9999/Completely-Unrelated-Spam-2026/">Completely.Unrelated.Spam.2026</a>
          </td>
          <td class="coll-2 seeds">9999</td>
          <td class="coll-3 leeches">1</td>
          <td class="coll-date">Today</td>
          <td class="coll-4 size mob-uploader">15 MB<span class="seeds">9999</span></td>
          <td class="coll-5 uploader">SPAM</td>
        </tr>
      </tbody>
    </table>
    </body></html>"#;

    const DETAIL_1002_HTML: &str = r#"
    <html><body>
      <ul class="download-links-dontblock">
        <li><a href="magnet:?xt=urn:btih:AABBCCDDEEFF00112233445566778899AABBCCDD&amp;dn=Inception.2010.2160p.UHD.BluRay.x265-IAMABLE&amp;tr=udp%3A%2F%2Ftracker.opentrackr.org%3A1337%2Fannounce">Magnet Download</a></li>
      </ul>
    </body></html>"#;

    const DETAIL_1001_HTML: &str = r#"
    <html><body>
      <div class="infohash-box"><p><span>Infohash :</span> <span>11223344556677889900AABBCCDDEEFF00112233</span></p></div>
    </body></html>"#;

    #[test]
    fn parses_1337x_rows_ignoring_embedded_mobile_seed_spans_in_size_cell() {
        let rows = parse_search_rows(SEARCH_HTML_FIXTURE);
        assert_eq!(rows.len(), 4);
        assert_eq!(
            rows[0].detail_path,
            "/torrent/1001/Inception-2010-1080p-BluRay-x264-SPARKS/"
        );
        assert_eq!(rows[0].title, "Inception.2010.1080p.BluRay.x264-SPARKS");
        assert_eq!(rows[0].seeders, Some(312));
        assert_eq!(rows[0].leechers, Some(45));
        assert_eq!(rows[0].size_bytes, Some(8_160_437_862));
        assert_eq!(rows[2].size_bytes, Some(891_813_888));
    }

    #[test]
    fn builds_category_and_generic_search_paths_and_extracts_detail_magnets() {
        let movie_q = SearchQuery {
            media: MediaRef {
                kind: MediaKind::Movie,
                ids: ExternalIds {
                    tmdb: Some(27205),
                    tvdb: None,
                    imdb: Some("tt1375666".to_owned()),
                },
                title: "Inception".to_owned(),
                year: Some(2010),
            },
            target: Target::Movie,
            aliases: Vec::new(),
        };
        assert_eq!(
            build_search_path(&movie_q).as_deref(),
            Some("/category-search/Inception%202010/Movies/1/")
        );

        let tv_q = SearchQuery {
            media: MediaRef {
                kind: MediaKind::Series,
                ids: ExternalIds::default(),
                title: "Severance".to_owned(),
                year: None,
            },
            target: Target::Episode {
                season: 2,
                episode: 3,
            },
            aliases: Vec::new(),
        };
        assert_eq!(
            build_search_path(&tv_q).as_deref(),
            Some("/category-search/Severance%20S02E03/TV/1/")
        );

        let free_q = SearchQuery {
            media: MediaRef {
                kind: MediaKind::Movie,
                ids: ExternalIds::default(),
                title: "Ubuntu ISO".to_owned(),
                year: None,
            },
            target: Target::Movie,
            aliases: Vec::new(),
        };
        assert_eq!(
            build_search_path(&free_q).as_deref(),
            Some("/search/Ubuntu%20ISO/1/")
        );

        let (m1, h1) = extract_detail_magnet(DETAIL_1002_HTML, "Inception").unwrap();
        assert!(m1.contains("&dn=Inception") && !m1.contains("&amp;"));
        assert_eq!(h1.as_str(), "aabbccddeeff00112233445566778899aabbccdd");

        let (m2, h2) = extract_detail_magnet(DETAIL_1001_HTML, "Inception 1080p").unwrap();
        assert!(m2.starts_with("magnet:?xt=urn:btih:11223344556677889900aabbccddeeff00112233"));
        assert_eq!(h2.as_str(), "11223344556677889900aabbccddeeff00112233");
    }

    async fn spawn_x1337_server() -> (String, Arc<AtomicUsize>) {
        let detail_hits = Arc::new(AtomicUsize::new(0));
        let hits_1002 = Arc::clone(&detail_hits);
        let hits_1001 = Arc::clone(&detail_hits);
        let hits_1003 = Arc::clone(&detail_hits);
        let app = Router::new()
            .route(
                "/",
                get(|| async { "<html><body><h1>1337x</h1></body></html>" }),
            )
            .route(
                "/category-search/Inception%202010/Movies/1/",
                get(|| async { ([("content-type", "text/html")], SEARCH_HTML_FIXTURE) }),
            )
            .route(
                "/torrent/1002/Inception-2010-2160p-UHD-BluRay-x265-IAMABLE/",
                get(move || {
                    let counter = Arc::clone(&hits_1002);
                    async move {
                        counter.fetch_add(1, Ordering::SeqCst);
                        ([("content-type", "text/html")], DETAIL_1002_HTML)
                    }
                }),
            )
            .route(
                "/torrent/1001/Inception-2010-1080p-BluRay-x264-SPARKS/",
                get(move || {
                    let counter = Arc::clone(&hits_1001);
                    async move {
                        counter.fetch_add(1, Ordering::SeqCst);
                        ([("content-type", "text/html")], DETAIL_1001_HTML)
                    }
                }),
            )
            .route(
                "/torrent/1003/Inception-2010-720p-BRRip-XviD/",
                get(move || {
                    let counter = Arc::clone(&hits_1003);
                    async move {
                        counter.fetch_add(1, Ordering::SeqCst);
                        ([("content-type", "text/html")], DETAIL_1002_HTML)
                    }
                }),
            );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        (format!("http://{addr}"), detail_hits)
    }

    #[tokio::test]
    async fn axum_contract_fetches_capped_top_matching_details_with_polite_pacing() {
        let (base, detail_hits) = spawn_x1337_server().await;
        // Cap detail fetches to top 2 matching rows (excludes spam row 9999 and 3rd row 1003).
        let source = X1337Source::new(
            SourceId::new("x1337-1").unwrap(),
            &base,
            MIN_REQUEST_INTERVAL,
            2,
        )
        .unwrap();
        let query = SearchQuery {
            media: MediaRef {
                kind: MediaKind::Movie,
                ids: ExternalIds::default(),
                title: "Inception".to_owned(),
                year: Some(2010),
            },
            target: Target::Movie,
            aliases: Vec::new(),
        };

        let started = Instant::now();
        let candidates = source.search(&query).await.unwrap();
        let elapsed = started.elapsed();

        assert!(
            elapsed >= Duration::from_millis(2900),
            "expected >= 2900ms polite pacing for 3 requests, got {elapsed:?}"
        );
        assert_eq!(detail_hits.load(Ordering::SeqCst), 2);
        assert_eq!(candidates.len(), 2);
        assert_eq!(
            candidates[0].name,
            "Inception.2010.2160p.UHD.BluRay.x265-IAMABLE"
        );
        assert_eq!(candidates[0].seeders, Some(540));
        assert_eq!(
            candidates[0].info_hash.as_ref().map(InfoHash::as_str),
            Some("aabbccddeeff00112233445566778899aabbccdd")
        );
        assert_eq!(
            candidates[1].name,
            "Inception.2010.1080p.BluRay.x264-SPARKS"
        );
        assert_eq!(candidates[1].seeders, Some(312));

        let health = X1337Source::new(
            SourceId::new("x1337-health").unwrap(),
            &base,
            MIN_REQUEST_INTERVAL,
            8,
        )
        .unwrap()
        .check()
        .await;
        assert!(health.healthy);
    }

    #[tokio::test]
    async fn axum_contract_keeps_partial_detail_success_and_drops_off_origin_links() {
        let html = r#"<table><tbody>
            <tr>
              <td class="coll-1 name"><a href="https://evil.example/torrent/1/Inception/">Inception Off Origin</a></td>
              <td class="coll-2 seeds">900</td><td class="coll-3 leeches">1</td><td class="coll-date">now</td>
              <td class="coll-4 size">2.0 GB</td>
            </tr>
            <tr>
              <td class="coll-1 name"><a href="/torrent/2/Inception-Broken/">Inception Broken Detail</a></td>
              <td class="coll-2 seeds">500</td><td class="coll-3 leeches">1</td><td class="coll-date">now</td>
              <td class="coll-4 size">1.5 GB</td>
            </tr>
            <tr>
              <td class="coll-1 name"><a href="/torrent/3/Inception-Good/">Inception.2010.1080p.WEBRip</a></td>
              <td class="coll-2 seeds">400</td><td class="coll-3 leeches">1</td><td class="coll-date">now</td>
              <td class="coll-4 size">1.8 GB</td>
            </tr>
        </tbody></table>"#;
        let app = Router::new()
            .route("/search/Inception/1/", get(move || async move { html }))
            .route(
                "/torrent/2/Inception-Broken/",
                get(|| async { (axum::http::StatusCode::NOT_FOUND, "gone") }),
            )
            .route(
                "/torrent/3/Inception-Good/",
                get(|| async { DETAIL_1002_HTML }),
            );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

        let source = X1337Source::new(
            SourceId::new("x1337-partial").unwrap(),
            &format!("http://{addr}"),
            MIN_REQUEST_INTERVAL,
            5,
        )
        .unwrap();
        let query = SearchQuery {
            media: MediaRef {
                kind: MediaKind::Movie,
                ids: ExternalIds::default(),
                title: "Inception".to_owned(),
                year: None,
            },
            target: Target::Movie,
            aliases: Vec::new(),
        };
        let found = source.search(&query).await.unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].name, "Inception.2010.1080p.WEBRip");
    }
}
