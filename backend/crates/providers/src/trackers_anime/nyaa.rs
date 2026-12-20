//! Built-in zero-Prowlarr `Nyaa` (`https://nyaa.si`) public anime tracker adapter.

use std::time::{Duration, Instant};

use async_trait::async_trait;
use flasharr_core::{
    domain::{
        ids::SourceId,
        locator::{Locator, TorrentSource},
        media::Target,
        CoreError, FieldError, InfoHash, SensitiveUrl,
    },
    ports::{ProviderHealth, ProviderStatus, RawCandidate, SearchCaps, SearchQuery, SearchSource},
};
use reqwest::Url;

use super::{
    dedupe_candidates, extract_magnet_xl, item_slices, looks_like_rss_feed, magnet_locator,
    parse_human_size, tag_attr, tag_text, AnimeRssFeed, AnimeRssItem, TrackerHttp, MIN_POLITE_GAP,
};

/// Stable plugin identifier for Nyaa.
pub const PLUGIN: &str = "nyaa";
/// Default upstream Nyaa base URL.
pub const DEFAULT_BASE_URL: &str = "https://nyaa.si";
/// Default Nyaa category (`1_2` = Anime - English-translated).
pub const DEFAULT_CATEGORY: &str = "1_2";
/// Extension key in `PluginInstance::extensions` holding `Arc<NyaaSource>`.
pub const NYAA_RSS_EXTENSION_KEY: &str = "nyaa_rss";

const PROVIDER_LABEL: &str = "Nyaa";

/// Nyaa `f=` filter parameter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NyaaFilter {
    /// `f=0`: no filter.
    All,
    /// `f=1`: hide remakes.
    NoRemakes,
    /// `f=2`: trusted uploaders only.
    TrustedOnly,
}

impl NyaaFilter {
    /// Wire value for the `f=` query parameter on Nyaa RSS feeds.
    pub fn query_code(self) -> &'static str {
        match self {
            Self::All => "0",
            Self::NoRemakes => "1",
            Self::TrustedOnly => "2",
        }
    }
}

/// Configuration for one [`NyaaSource`] instance.
#[derive(Debug, Clone)]
pub struct NyaaConfig {
    pub base_url: String,
    pub category: String,
    pub trusted_only: bool,
    pub no_remakes: bool,
    pub min_gap: Duration,
    pub strict_public_ips: bool,
}

impl Default for NyaaConfig {
    fn default() -> Self {
        Self {
            base_url: DEFAULT_BASE_URL.to_owned(),
            category: DEFAULT_CATEGORY.to_owned(),
            trusted_only: false,
            no_remakes: false,
            min_gap: MIN_POLITE_GAP,
            strict_public_ips: false,
        }
    }
}

impl NyaaConfig {
    /// Active [`NyaaFilter`] (`trusted_only` takes priority over `no_remakes`).
    pub fn filter(&self) -> NyaaFilter {
        if self.trusted_only {
            NyaaFilter::TrustedOnly
        } else if self.no_remakes {
            NyaaFilter::NoRemakes
        } else {
            NyaaFilter::All
        }
    }
}

/// Validates a Nyaa category code (`<major>_<minor>`, e.g. `1_2`, `1_0`, `0_0`).
pub fn validate_nyaa_category(raw: &str) -> Result<String, CoreError> {
    let trimmed = raw.trim();
    let valid = match trimmed.split_once('_') {
        Some((major, minor)) => {
            !major.is_empty()
                && !minor.is_empty()
                && major.len() <= 2
                && minor.len() <= 2
                && major.bytes().all(|b| b.is_ascii_digit())
                && minor.bytes().all(|b| b.is_ascii_digit())
        }
        None => false,
    };
    if !valid {
        return Err(CoreError::invalid_fields(
            "Nyaa: invalid category code",
            vec![FieldError {
                field: "category".to_owned(),
                message: "Must look like 1_2 (Anime English-translated) or 1_0 (All Anime)."
                    .to_owned(),
            }],
        ));
    }
    Ok(trimmed.to_owned())
}

/// Live Nyaa search source, health checker, and RSS feed reader.
#[derive(Clone)]
pub struct NyaaSource {
    id: SourceId,
    label: String,
    category: String,
    filter: NyaaFilter,
    http: TrackerHttp,
}

impl NyaaSource {
    /// Builds a [`NyaaSource`] without performing network I/O.
    pub fn new(
        id: SourceId,
        label: impl Into<String>,
        config: NyaaConfig,
    ) -> Result<Self, CoreError> {
        let base = if config.base_url.trim().is_empty() {
            DEFAULT_BASE_URL
        } else {
            config.base_url.trim()
        };
        let category = if config.category.trim().is_empty() {
            DEFAULT_CATEGORY.to_owned()
        } else {
            validate_nyaa_category(&config.category)?
        };
        let filter = config.filter();
        let http = TrackerHttp::new(
            PROVIDER_LABEL,
            PLUGIN,
            base,
            config.min_gap,
            config.strict_public_ips,
        )?;
        let label = label.into();
        let display_label = if label.trim().is_empty() {
            PROVIDER_LABEL.to_owned()
        } else {
            label
        };
        Ok(Self {
            id,
            label: display_label,
            category,
            filter,
            http,
        })
    }

    /// Configured base URL.
    pub fn base_url(&self) -> &Url {
        self.http.base()
    }

    /// Configured Nyaa category code (for example `"1_2"` or `"1_0"`).
    pub fn category(&self) -> &str {
        &self.category
    }

    /// Configured Nyaa filter (`f=0`, `f=1`, `f=2`).
    pub fn filter(&self) -> NyaaFilter {
        self.filter
    }

    /// Minimum inter-request pacing gap enforced by this instance (`>= 1500 ms`).
    pub fn min_gap(&self) -> Duration {
        self.http.pacer().min_gap()
    }

    /// Constructs the RSS URL `/?page=rss[&q=<query>]&c=<category>&f=<filter>`.
    pub fn build_rss_url(&self, query: Option<&str>) -> Result<Url, CoreError> {
        let mut url = self.http.endpoint("/")?;
        {
            let mut pairs = url.query_pairs_mut();
            pairs.append_pair("page", "rss");
            if let Some(q) = query.map(str::trim).filter(|q| !q.is_empty()) {
                pairs.append_pair("q", q);
            }
            pairs.append_pair("c", &self.category);
            pairs.append_pair("f", self.filter.query_code());
        }
        Ok(url)
    }

    /// Executes one RSS query (or recent feed fetch when `query` is `None`).
    pub async fn query_rss(&self, query: Option<&str>) -> Result<Vec<AnimeRssItem>, CoreError> {
        let url = self.build_rss_url(query)?;
        let xml = self.http.fetch_text(&url).await?;
        parse_nyaa_rss(&xml, self.filter == NyaaFilter::TrustedOnly, &self.label)
    }
}

#[async_trait]
impl AnimeRssFeed for NyaaSource {
    async fn fetch_rss(&self) -> Result<Vec<AnimeRssItem>, CoreError> {
        self.query_rss(None).await
    }
}

#[async_trait]
impl SearchSource for NyaaSource {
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
        let plans = build_nyaa_query_terms(query);
        let mut collected = Vec::new();
        for term in plans {
            let items = self.query_rss(Some(&term)).await?;
            if !items.is_empty() {
                collected.extend(items.into_iter().map(AnimeRssItem::into_candidate));
                break;
            }
        }
        Ok(dedupe_candidates(collected))
    }
}

#[async_trait]
impl ProviderHealth for NyaaSource {
    async fn check(&self) -> ProviderStatus {
        let started = Instant::now();
        match self.fetch_rss().await {
            Ok(items) => ProviderStatus {
                healthy: true,
                message: format!(
                    "Nyaa RSS answered ({} item(s), category {}).",
                    items.len(),
                    self.category
                ),
                latency_ms: Some(u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX)),
            },
            Err(error) => ProviderStatus {
                healthy: false,
                message: error.message().to_owned(),
                latency_ms: Some(u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX)),
            },
        }
    }
}

/// Builds ordered Nyaa search terms for `query` (year-qualified movie title
/// first when `year` is known, then bare title, plus distinct alias fallback
/// when TMDB English title differs from Romaji Nyaa releases).
pub fn build_nyaa_query_terms(query: &SearchQuery) -> Vec<String> {
    let mut terms = Vec::new();
    push_terms_for_title(
        &mut terms,
        &query.media.title,
        query.media.year,
        query.target,
    );
    for alias in &query.aliases {
        let trimmed = alias.trim();
        if trimmed.is_empty() || trimmed.eq_ignore_ascii_case(query.media.title.trim()) {
            continue;
        }
        push_terms_for_title(&mut terms, trimmed, query.media.year, query.target);
        break;
    }
    terms
}

fn push_terms_for_title(out: &mut Vec<String>, raw_title: &str, year: Option<u16>, target: Target) {
    let title = raw_title.trim();
    if title.is_empty() {
        return;
    }
    if matches!(target, Target::Movie) {
        if let Some(y) = year {
            let y_str = y.to_string();
            if !title.contains(&y_str) {
                let with_year = format!("{title} {y_str}");
                if !out
                    .iter()
                    .any(|existing| existing.eq_ignore_ascii_case(&with_year))
                {
                    out.push(with_year);
                }
            }
        }
    }
    let primary = match target {
        Target::Movie => title.to_owned(),
        Target::Episode { season: 1, episode } => {
            format!("{title} {}", format_episode_num(episode))
        }
        Target::Episode { season, episode } => {
            format!("{title} S{season:02}E{}", format_episode_num(episode))
        }
        Target::Season { season: 1 } => title.to_owned(),
        Target::Season { season } => format!("{title} S{season:02}"),
    };
    if !out
        .iter()
        .any(|existing| existing.eq_ignore_ascii_case(&primary))
    {
        out.push(primary);
    }
    if let Target::Episode { season, episode } = target {
        if season > 1 {
            let alt = format!("{title} S{season} {}", format_episode_num(episode));
            if !out
                .iter()
                .any(|existing| existing.eq_ignore_ascii_case(&alt))
            {
                out.push(alt);
            }
        }
    }
}

fn format_episode_num(episode: u32) -> String {
    if episode < 100 {
        format!("{episode:02}")
    } else {
        episode.to_string()
    }
}

/// Parses a Nyaa RSS 2.0 XML document into [`AnimeRssItem`]s.
pub fn parse_nyaa_rss(
    xml: &str,
    trusted_only: bool,
    origin_label: &str,
) -> Result<Vec<AnimeRssItem>, CoreError> {
    if !looks_like_rss_feed(xml) {
        return Err(CoreError::unavailable(
            "Nyaa: response was not a valid RSS XML feed",
        ));
    }
    let mut items = Vec::new();
    for slice in item_slices(xml) {
        if let Some(parsed) = parse_nyaa_item(slice, trusted_only, origin_label) {
            items.push(parsed);
        }
    }
    Ok(items)
}

fn parse_nyaa_item(item: &str, trusted_only: bool, origin_label: &str) -> Option<AnimeRssItem> {
    let title = tag_text(item, "title")
        .map(|t| t.trim().to_owned())
        .filter(|t| !t.is_empty())?;
    if trusted_only
        && tag_text(item, "nyaa:trusted").is_some_and(|val| val.trim().eq_ignore_ascii_case("no"))
    {
        return None;
    }
    let seeders = tag_text(item, "nyaa:seeders").and_then(|v| v.trim().parse::<u32>().ok());
    let leechers = tag_text(item, "nyaa:leechers").and_then(|v| v.trim().parse::<u32>().ok());
    let info_hash = tag_text(item, "nyaa:infoHash")
        .or_else(|| tag_text(item, "nyaa:infohash"))
        .and_then(|raw| InfoHash::parse(&raw).ok());
    let raw_link = tag_attr(item, "enclosure", "url").or_else(|| tag_text(item, "link"));
    let (locator, resolved_hash) = resolve_nyaa_locator(&title, info_hash, raw_link.as_deref())?;
    let size_bytes = tag_text(item, "nyaa:size")
        .and_then(|s| parse_human_size(&s))
        .or_else(|| {
            tag_attr(item, "enclosure", "length").and_then(|len| len.trim().parse::<u64>().ok())
        })
        .or_else(|| raw_link.as_deref().and_then(extract_magnet_xl));
    Some(AnimeRssItem {
        guid: tag_text(item, "guid").filter(|g| !g.is_empty()),
        title,
        locator,
        size_bytes,
        seeders,
        leechers,
        info_hash: resolved_hash,
        published_at: tag_text(item, "pubDate").filter(|d| !d.is_empty()),
        origin_label: Some(origin_label.to_owned()),
    })
}

fn resolve_nyaa_locator(
    title: &str,
    nyaa_hash: Option<InfoHash>,
    raw_link: Option<&str>,
) -> Option<(Locator, Option<InfoHash>)> {
    if let Some(hash) = nyaa_hash {
        let locator = magnet_locator(&hash, title);
        return Some((locator, Some(hash)));
    }
    let link = raw_link?.trim();
    if link.starts_with("magnet:") {
        let hash = InfoHash::from_magnet(link);
        let locator = Locator::Torrent {
            info_hash: hash.clone(),
            source: TorrentSource::Magnet {
                uri: SensitiveUrl::new(link.to_owned()),
            },
        };
        return Some((locator, hash));
    }
    if link.starts_with("http://") || link.starts_with("https://") {
        let locator = Locator::Torrent {
            info_hash: None,
            source: TorrentSource::TorrentUrl {
                url: SensitiveUrl::new(link.to_owned()),
            },
        };
        return Some((locator, None));
    }
    None
}

#[cfg(test)]
mod tests {
    use std::{
        collections::HashMap,
        sync::{Arc, Mutex},
    };

    use axum::{
        extract::{Query, State},
        http::{header, StatusCode},
        response::IntoResponse,
        routing::get,
        Router,
    };
    use flasharr_core::domain::{
        media::{ExternalIds, MediaKind, MediaRef},
        ErrorClass,
    };

    use super::*;

    const REALISTIC_NYAA_RSS: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<rss xmlns:nyaa="https://nyaa.si/xmlns/nyaa" version="2.0">
  <channel>
    <title>Nyaa - &#34;Sousou no Frieren&#34; - Torrent File RSS</title>
    <description>RSS Feed for &#34;Sousou no Frieren&#34;</description>
    <link>https://nyaa.si/</link>
    <item>
      <title>[SubsPlease] Sousou no Frieren - 05 (1080p) [A1B2C3D4].mkv</title>
      <link>https://nyaa.si/download/1735001.torrent</link>
      <guid isPermaLink="true">https://nyaa.si/view/1735001</guid>
      <pubDate>Fri, 06 Oct 2023 15:02:11 -0000</pubDate>
      <nyaa:seeders>642</nyaa:seeders>
      <nyaa:leechers>31</nyaa:leechers>
      <nyaa:downloads>21450</nyaa:downloads>
      <nyaa:infoHash>A1B2C3D4E5F60718293A4B5C6D7E8F9012345678</nyaa:infoHash>
      <nyaa:categoryId>1_2</nyaa:categoryId>
      <nyaa:category>Anime - English-translated</nyaa:category>
      <nyaa:size>1.4 GiB</nyaa:size>
      <nyaa:comments>19</nyaa:comments>
      <nyaa:trusted>Yes</nyaa:trusted>
      <nyaa:remake>No</nyaa:remake>
      <description><![CDATA[<a href="https://nyaa.si/view/1735001">#1735001</a> | 1.4 GiB]]></description>
    </item>
    <item>
      <title>[RandomEncode] Sousou no Frieren - 05 (720p) &amp; Extras.mkv</title>
      <link>https://nyaa.si/download/1735002.torrent</link>
      <guid isPermaLink="true">https://nyaa.si/view/1735002</guid>
      <pubDate>Fri, 06 Oct 2023 16:10:00 -0000</pubDate>
      <nyaa:seeders>18</nyaa:seeders>
      <nyaa:leechers>4</nyaa:leechers>
      <nyaa:infoHash>0123456789abcdef0123456789abcdef01234567</nyaa:infoHash>
      <nyaa:categoryId>1_2</nyaa:categoryId>
      <nyaa:category>Anime - English-translated</nyaa:category>
      <nyaa:size>850.2 MiB</nyaa:size>
      <nyaa:trusted>No</nyaa:trusted>
      <nyaa:remake>No</nyaa:remake>
    </item>
  </channel>
</rss>"#;

    #[derive(Clone, Default)]
    struct FakeNyaaState {
        calls: Arc<Mutex<Vec<HashMap<String, String>>>>,
        status: Arc<Mutex<StatusCode>>,
        body: Arc<Mutex<String>>,
        only_match_query: Arc<Mutex<Option<String>>>,
    }

    async fn start_fake_nyaa(state: FakeNyaaState) -> String {
        let app = Router::new()
            .route(
                "/",
                get(
                    |State(st): State<FakeNyaaState>,
                     Query(params): Query<HashMap<String, String>>| async move {
                        st.calls.lock().unwrap().push(params.clone());
                        let code = *st.status.lock().unwrap();
                        if code != StatusCode::OK {
                            return (code, [(header::CONTENT_TYPE, "text/plain")], String::new())
                                .into_response();
                        }
                        if let Some(expected_q) = st.only_match_query.lock().unwrap().clone() {
                            if params.get("q").map(String::as_str) != Some(expected_q.as_str()) {
                                let empty = r#"<rss version="2.0"><channel><title>Empty</title></channel></rss>"#;
                                return (
                                    StatusCode::OK,
                                    [(header::CONTENT_TYPE, "application/rss+xml")],
                                    empty.to_owned(),
                                )
                                    .into_response();
                            }
                        }
                        let body = st.body.lock().unwrap().clone();
                        (
                            StatusCode::OK,
                            [(header::CONTENT_TYPE, "application/rss+xml")],
                            body,
                        )
                            .into_response()
                    },
                ),
            )
            .with_state(state);
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        format!("http://{addr}")
    }

    fn episode_query(title: &str, season: u32, episode: u32, aliases: Vec<String>) -> SearchQuery {
        SearchQuery {
            media: MediaRef {
                kind: MediaKind::Series,
                ids: ExternalIds::default(),
                title: title.to_owned(),
                year: Some(2023),
            },
            target: Target::Episode { season, episode },
            aliases,
        }
    }

    #[test]
    fn parses_realistic_nyaa_rss_sizes_hashes_and_trusted_filter() {
        let all = parse_nyaa_rss(REALISTIC_NYAA_RSS, false, "Nyaa").unwrap();
        assert_eq!(all.len(), 2);
        assert_eq!(
            all[0].title,
            "[SubsPlease] Sousou no Frieren - 05 (1080p) [A1B2C3D4].mkv"
        );
        assert_eq!(all[0].seeders, Some(642));
        assert_eq!(all[0].leechers, Some(31));
        assert_eq!(all[0].size_bytes, Some(1_503_238_554));
        assert_eq!(
            all[0].info_hash.as_ref().map(InfoHash::as_str),
            Some("a1b2c3d4e5f60718293a4b5c6d7e8f9012345678")
        );
        match &all[0].locator {
            Locator::Torrent {
                info_hash,
                source: TorrentSource::Magnet { uri },
            } => {
                assert_eq!(
                    info_hash.as_ref().map(InfoHash::as_str),
                    Some("a1b2c3d4e5f60718293a4b5c6d7e8f9012345678")
                );
                assert!(uri.expose().starts_with(
                    "magnet:?xt=urn:btih:a1b2c3d4e5f60718293a4b5c6d7e8f9012345678&dn="
                ));
            }
            other => panic!("expected magnet locator, got {other:?}"),
        }
        assert_eq!(
            all[1].title,
            "[RandomEncode] Sousou no Frieren - 05 (720p) & Extras.mkv"
        );
        assert_eq!(all[1].size_bytes, Some(891_499_315));

        let trusted = parse_nyaa_rss(REALISTIC_NYAA_RSS, true, "Nyaa").unwrap();
        assert_eq!(trusted.len(), 1);
        assert_eq!(trusted[0].seeders, Some(642));
    }

    #[test]
    fn validates_category_and_builds_expected_query_urls() {
        assert_eq!(validate_nyaa_category("1_2").unwrap(), "1_2");
        assert_eq!(validate_nyaa_category(" 1_0 ").unwrap(), "1_0");
        assert!(validate_nyaa_category("anime").is_err());
        assert!(validate_nyaa_category("1_").is_err());

        let source = NyaaSource::new(
            SourceId::new("nyaa-main").unwrap(),
            "Nyaa",
            NyaaConfig {
                category: "1_0".to_owned(),
                trusted_only: true,
                ..NyaaConfig::default()
            },
        )
        .unwrap();
        let url = source.build_rss_url(Some("Sousou no Frieren 05")).unwrap();
        assert_eq!(
            url.as_str(),
            "https://nyaa.si/?page=rss&q=Sousou+no+Frieren+05&c=1_0&f=2"
        );
        let feed_url = source.build_rss_url(None).unwrap();
        assert_eq!(feed_url.as_str(), "https://nyaa.si/?page=rss&c=1_0&f=2");
    }

    #[tokio::test]
    async fn contract_searches_fake_nyaa_server_and_checks_health() {
        let state = FakeNyaaState {
            status: Arc::new(Mutex::new(StatusCode::OK)),
            body: Arc::new(Mutex::new(REALISTIC_NYAA_RSS.to_owned())),
            ..FakeNyaaState::default()
        };
        let base = start_fake_nyaa(state.clone()).await;
        let source = NyaaSource::new(
            SourceId::new("nyaa-test").unwrap(),
            "Nyaa Mirror",
            NyaaConfig {
                base_url: base,
                category: "1_2".to_owned(),
                trusted_only: true,
                ..NyaaConfig::default()
            },
        )
        .unwrap();

        let results = source
            .search(&episode_query("Sousou no Frieren", 1, 5, Vec::new()))
            .await
            .unwrap();
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].seeders, Some(642));
        assert_eq!(results[0].size_bytes, Some(1_503_238_554));
        assert_eq!(results[0].origin_label.as_deref(), Some("Nyaa Mirror"));

        let recorded = state.calls.lock().unwrap().clone();
        assert_eq!(recorded.len(), 1);
        assert_eq!(recorded[0].get("page").map(String::as_str), Some("rss"));
        assert_eq!(
            recorded[0].get("q").map(String::as_str),
            Some("Sousou no Frieren 05")
        );
        assert_eq!(recorded[0].get("c").map(String::as_str), Some("1_2"));
        assert_eq!(recorded[0].get("f").map(String::as_str), Some("2"));
    }

    #[tokio::test]
    async fn contract_alias_fallback_and_polite_pacing_over_http() {
        let state = FakeNyaaState {
            status: Arc::new(Mutex::new(StatusCode::OK)),
            body: Arc::new(Mutex::new(REALISTIC_NYAA_RSS.to_owned())),
            only_match_query: Arc::new(Mutex::new(Some("Sousou no Frieren 05".to_owned()))),
            ..FakeNyaaState::default()
        };
        let base = start_fake_nyaa(state.clone()).await;
        let source = NyaaSource::new(
            SourceId::new("nyaa-alias").unwrap(),
            "Nyaa",
            NyaaConfig {
                base_url: base,
                ..NyaaConfig::default()
            },
        )
        .unwrap();

        let started = Instant::now();
        let results = source
            .search(&episode_query(
                "Frieren Beyond Journeys End",
                1,
                5,
                vec!["Sousou no Frieren".to_owned()],
            ))
            .await
            .unwrap();
        let elapsed = started.elapsed();
        assert_eq!(results.len(), 2);
        // Two HTTP requests ran on the same instance, so polite pacing (>= 1500 ms) was enforced.
        assert!(
            elapsed >= Duration::from_millis(1450),
            "expected >= 1500ms pacing across 2 requests, got {elapsed:?}"
        );
        assert_eq!(state.calls.lock().unwrap().len(), 2);
    }

    #[tokio::test]
    async fn contract_error_classification_html_rejection_and_ssrf_guard() {
        let state = FakeNyaaState {
            status: Arc::new(Mutex::new(StatusCode::TOO_MANY_REQUESTS)),
            body: Arc::new(Mutex::new(String::new())),
            ..FakeNyaaState::default()
        };
        let base = start_fake_nyaa(state.clone()).await;
        let source = NyaaSource::new(
            SourceId::new("nyaa-429").unwrap(),
            "Nyaa",
            NyaaConfig {
                base_url: base.clone(),
                ..NyaaConfig::default()
            },
        )
        .unwrap();
        let err = source.fetch_rss().await.unwrap_err();
        assert!(matches!(err.class(), ErrorClass::RateLimited { .. }));

        // HTML challenge page on 200 OK is rejected as Unavailable, and health reports false.
        let html_state = FakeNyaaState {
            status: Arc::new(Mutex::new(StatusCode::OK)),
            body: Arc::new(Mutex::new(
                "<!DOCTYPE html><html>Challenge</html>".to_owned(),
            )),
            ..FakeNyaaState::default()
        };
        let html_base = start_fake_nyaa(html_state).await;
        let html_source = NyaaSource::new(
            SourceId::new("nyaa-html").unwrap(),
            "Nyaa",
            NyaaConfig {
                base_url: html_base,
                ..NyaaConfig::default()
            },
        )
        .unwrap();
        let health = html_source.check().await;
        assert!(!health.healthy);
        assert!(health.latency_ms.is_some());

        // Strict SSRF mode rejects loopback addresses before connecting.
        let strict_source = NyaaSource::new(
            SourceId::new("nyaa-ssrf").unwrap(),
            "Nyaa",
            NyaaConfig {
                base_url: base,
                strict_public_ips: true,
                ..NyaaConfig::default()
            },
        )
        .unwrap();
        let ssrf_err = strict_source.fetch_rss().await.unwrap_err();
        assert_eq!(ssrf_err.class(), &ErrorClass::Invalid);
    }
}
