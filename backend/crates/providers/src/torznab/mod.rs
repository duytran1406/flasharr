//! Built-in Prowlarr-lite direct Torznab, Newznab, and Plain-RSS/Atom provider.
//!
//! | Module | Responsibility |
//! |---|---|
//! | [`descriptor`] | `torznab` [`PluginDescriptor`], [`TorznabFactory`], and [`TorznabHealth`] |
//! | [`client`] | [`TorznabClient`] over [`crate::common::net_guard::fetch_checked`] |
//! | [`xml`] | Pure-Rust RSS 2.0, Torznab/Newznab `<torznab:attr>`, and Atom `<entry>` parser |
//! | [`source`] | [`TorznabSource`] (`SearchSource`) and [`TorznabRssReader`] (`"torznab_rss"`) |
//! | [`pacing`] | [`TrackerPacer`] polite `min_gap_ms` spacing & exponential circuit breaker |

pub mod client;
pub mod descriptor;
pub mod pacing;
pub mod source;
pub mod xml;

pub use client::{TorznabClient, TorznabClientConfig, MAX_FEED_BYTES};
pub use descriptor::{descriptor, TorznabFactory, TorznabHealth, PLUGIN};
pub use pacing::{PacingConfig, TrackerPacer, DEFAULT_MIN_GAP_MS, MAX_MIN_GAP_MS};
pub use source::{items_to_candidates, TorznabRssReader, TorznabSource, EXTENSION_KEY};
pub use xml::{FeedFormat, RssFeedItem, TorznabCaps, TorznabXmlError};

#[cfg(test)]
mod tests {
    use std::{
        collections::HashMap,
        sync::{
            atomic::{AtomicUsize, Ordering},
            Arc,
        },
        time::Duration,
    };

    use axum::{
        extract::{Query, State},
        http::{HeaderMap, StatusCode},
        response::{IntoResponse, Response},
        routing::get,
        Router,
    };
    use flasharr_core::{
        app::plugins::InstanceConfig,
        domain::{
            locator::{Locator, TorrentSource},
            media::{ExternalIds, MediaKind, MediaRef, Target},
            ErrorClass, InfoHash,
        },
        ports::{SearchQuery, Secret},
    };
    use serde_json::json;
    use tokio::net::TcpListener;

    use super::*;

    const API_KEY: &str = "SUPER_SECRET_TRACKER_KEY_999";
    const HASH_A: &str = "0123456789abcdef0123456789abcdef01234567";
    const HASH_B: &str = "fedcba9876543210fedcba9876543210fedcba98";

    async fn spawn_server(router: Router) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let _ = axum::serve(listener, router).await;
        });
        format!("http://{addr}")
    }

    fn check_auth(headers: &HeaderMap, params: &HashMap<String, String>) -> bool {
        let header_ok = headers
            .get("X-Api-Key")
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| v == API_KEY);
        let query_ok = params.get("apikey").is_some_and(|v| v == API_KEY);
        header_ok && query_ok
    }

    fn caps_fixture() -> &'static str {
        r#"<?xml version="1.0" encoding="UTF-8"?>
        <caps>
          <server version="1.1" title="FlashTracker Torznab"/>
          <searching>
            <search available="yes" supportedParams="q"/>
            <tv-search available="yes" supportedParams="q,season,ep,imdbid,tvdbid"/>
            <movie-search available="yes" supportedParams="q,imdbid,tmdbid"/>
          </searching>
        </caps>"#
    }

    fn movie_fixture() -> String {
        format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
            <rss version="2.0" xmlns:torznab="http://torznab.com/schemas/2015/feed">
              <channel>
                <item>
                  <guid>https://tracker.example/item/1</guid>
                  <title>The.Matrix.1999.2160p.REMUX &amp; Extras &lt;DV&gt; &quot;Proper&quot; &#39;v2&#39;</title>
                  <pubDate>Wed, 16 Dec 2026 10:15:00 +0000</pubDate>
                  <enclosure url="https://tracker.example/dl/1.torrent?apikey={API_KEY}" length="100" type="application/x-bittorrent"/>
                  <torznab:attr name="size" value="42949672960"/>
                  <torznab:attr name="seeders" value="128"/>
                  <torznab:attr name="peers" value="140"/>
                  <torznab:attr name="infohash" value="{HASH_A}"/>
                  <torznab:attr name="magneturl" value="magnet:?xt=urn:btih:{HASH_A}&amp;dn=The+Matrix+1999"/>
                  <torznab:attr name="imdb" value="tt0133093"/>
                  <torznab:attr name="tmdbid" value="603"/>
                </item>
              </channel>
            </rss>"#
        )
    }

    fn tv_fixture(base: &str) -> String {
        format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
            <rss version="2.0" xmlns:torznab="http://torznab.com/schemas/2015/feed">
              <channel>
                <item>
                  <guid>tv-guid-s02e04</guid>
                  <title><![CDATA[Severance.S02E04.2160p.ATVP.WEB-DL.DDP5.1.Atmos.H.265]]></title>
                  <pubDate>Wed, 16 Dec 2026 11:00:00 +0000</pubDate>
                  <enclosure url="{base}/download/s02e04.torrent" length="6442450944" type="application/x-bittorrent"/>
                  <torznab:attr name="seeders" value="55"/>
                  <torznab:attr name="infohash" value="{HASH_B}"/>
                  <torznab:attr name="tvdbid" value="371980"/>
                </item>
              </channel>
            </rss>"#
        )
    }

    async fn torznab_api_handler(
        State(base): State<String>,
        headers: HeaderMap,
        Query(params): Query<HashMap<String, String>>,
    ) -> Response {
        if !check_auth(&headers, &params) {
            return (StatusCode::UNAUTHORIZED, "unauthorized").into_response();
        }
        match params.get("t").map(String::as_str) {
            Some("caps") => ([("content-type", "application/xml")], caps_fixture()).into_response(),
            Some("movie")
                if params.get("imdbid").map(String::as_str) == Some("tt0133093")
                    && params.get("cat").map(String::as_str) == Some("2000,5000") =>
            {
                ([("content-type", "application/rss+xml")], movie_fixture()).into_response()
            }
            Some("tvsearch")
                if params.get("season").map(String::as_str) == Some("2")
                    && params.get("ep").map(String::as_str) == Some("4") =>
            {
                ([("content-type", "text/xml")], tv_fixture(&base)).into_response()
            }
            Some("search") => {
                ([("content-type", "application/xml")], movie_fixture()).into_response()
            }
            _ => (StatusCode::BAD_REQUEST, "unexpected query").into_response(),
        }
    }

    fn build_instance(url: &str, key: Option<&str>, format: &str, gap_ms: u64) -> InstanceConfig {
        let mut settings = serde_json::Map::new();
        settings.insert("url".to_owned(), json!(url));
        settings.insert("format".to_owned(), json!(format));
        settings.insert("categories".to_owned(), json!("2000,5000"));
        settings.insert("min_gap_ms".to_owned(), json!(gap_ms));
        let mut secrets = HashMap::new();
        if let Some(k) = key {
            secrets.insert("api_key".to_owned(), Secret::new(k));
        }
        InstanceConfig {
            id: "torznab-contract".to_owned(),
            name: "Contract Indexer".to_owned(),
            settings,
            secrets,
        }
    }

    #[tokio::test]
    async fn torznab_plugin_caps_movie_tv_and_rss_extension_contract() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let app = Router::new()
            .route("/api", get(torznab_api_handler))
            .with_state(base.clone());
        tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });

        let cfg = build_instance(&format!("{base}/api"), Some(API_KEY), "torznab", 0);
        let instance = descriptor().factory.build(&cfg).unwrap();

        let status = instance.health.check().await;
        assert!(status.healthy, "{}", status.message);
        assert!(status.message.contains("FlashTracker Torznab"));

        let source = instance.search.as_ref().unwrap();
        let movie_q = SearchQuery {
            media: MediaRef {
                kind: MediaKind::Movie,
                ids: ExternalIds {
                    tmdb: Some(603),
                    tvdb: None,
                    imdb: Some("tt0133093".to_owned()),
                },
                title: "The Matrix".to_owned(),
                year: Some(1999),
            },
            target: Target::Movie,
            aliases: Vec::new(),
        };
        let movie_hits = source.search(&movie_q).await.unwrap();
        assert_eq!(movie_hits.len(), 1);
        assert_eq!(
            movie_hits[0].name,
            "The.Matrix.1999.2160p.REMUX & Extras <DV> \"Proper\" 'v2'"
        );
        assert_eq!(movie_hits[0].size_bytes, Some(42_949_672_960));
        assert_eq!(movie_hits[0].seeders, Some(128));
        assert_eq!(
            movie_hits[0].info_hash.as_ref().map(InfoHash::as_str),
            Some(HASH_A)
        );
        assert!(matches!(
            &movie_hits[0].locator,
            Locator::Torrent {
                source: TorrentSource::Magnet { .. },
                ..
            }
        ));
    }

    #[tokio::test]
    async fn torznab_tvsearch_and_rss_reader_extension_contract() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let app = Router::new()
            .route("/api", get(torznab_api_handler))
            .with_state(base.clone());
        tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });

        let cfg = build_instance(&format!("{base}/api"), Some(API_KEY), "torznab", 0);
        let instance = descriptor().factory.build(&cfg).unwrap();
        let source = instance.search.as_ref().unwrap();

        let tv_q = SearchQuery {
            media: MediaRef {
                kind: MediaKind::Series,
                ids: ExternalIds {
                    tmdb: None,
                    tvdb: Some(371_980),
                    imdb: Some("tt11280740".to_owned()),
                },
                title: "Severance".to_owned(),
                year: Some(2022),
            },
            target: Target::Episode {
                season: 2,
                episode: 4,
            },
            aliases: Vec::new(),
        };
        let tv_hits = source.search(&tv_q).await.unwrap();
        assert_eq!(tv_hits.len(), 1);
        assert_eq!(tv_hits[0].size_bytes, Some(6_442_450_944));
        assert_eq!(tv_hits[0].seeders, Some(55));
        assert_eq!(
            tv_hits[0].info_hash.as_ref().map(InfoHash::as_str),
            Some(HASH_B)
        );

        let reader = TorznabRssReader::from_instance(&instance).expect("torznab_rss extension");
        let rss_items = reader.fetch_rss_feed().await.unwrap();
        assert_eq!(rss_items.len(), 1);
        assert_eq!(rss_items[0].guid, "https://tracker.example/item/1");
        assert!(rss_items[0].published_at.is_some());
    }

    #[tokio::test]
    async fn plain_rss_and_newznab_feeds_work_without_api_key() {
        let plain_rss = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
            <rss version="2.0">
              <channel>
                <title>Anime Plain RSS</title>
                <item>
                  <guid>nyaa-101</guid>
                  <title>[SubsPlease] Frieren - 28 (1080p) [1234ABCD].mkv</title>
                  <link>magnet:?xt=urn:btih:{HASH_A}&amp;dn=Frieren+28</link>
                  <pubDate>Wed, 16 Dec 2026 12:00:00 GMT</pubDate>
                </item>
                <item>
                  <guid>nyaa-102</guid>
                  <title>[SubsPlease] Dandadan - 12 (1080p).mkv</title>
                  <enclosure url="https://nyaa.example/download/102.torrent" length="1400000000" type="application/x-bittorrent"/>
                </item>
              </channel>
            </rss>"#
        );
        let newznab_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
            <rss version="2.0">
              <channel>
                <item>
                  <guid>ddl-1</guid>
                  <title>Dune.Part.Two.2024.1080p.WEB-DL.mkv</title>
                  <enclosure url="https://cdn.example/files/Dune.Part.Two.2024.1080p.mkv" length="8500000000" type="video/x-matroska"/>
                </item>
              </channel>
            </rss>"#;

        let app = Router::new()
            .route("/rss", get(move || async move { plain_rss }))
            .route("/newznab", get(move || async move { newznab_xml }));
        let base = spawn_server(app).await;

        let mut rss_cfg = build_instance(&format!("{base}/rss"), None, "rss", 0);
        rss_cfg.settings.remove("categories");
        let rss_instance = descriptor().factory.build(&rss_cfg).unwrap();
        assert!(rss_instance.health.check().await.healthy);

        let reader = TorznabRssReader::from_instance(&rss_instance).unwrap();
        let all = reader.fetch_rss_feed().await.unwrap();
        assert_eq!(all.len(), 2);
        assert_eq!(
            all[0].info_hash.as_ref().map(InfoHash::as_str),
            Some(HASH_A)
        );

        let query = SearchQuery {
            media: MediaRef {
                kind: MediaKind::Series,
                ids: ExternalIds::default(),
                title: "Frieren".to_owned(),
                year: None,
            },
            target: Target::Episode {
                season: 1,
                episode: 28,
            },
            aliases: Vec::new(),
        };
        let filtered = rss_instance.search.unwrap().search(&query).await.unwrap();
        assert_eq!(filtered.len(), 1);
        assert!(filtered[0].name.contains("Frieren"));

        let newz_client = TorznabClient::new(
            &format!("{base}/newznab"),
            None,
            FeedFormat::Newznab,
            None,
            0,
        )
        .unwrap();
        let ddl_items = newz_client.fetch_rss_feed().await.unwrap();
        assert_eq!(ddl_items.len(), 1);
        assert!(matches!(ddl_items[0].locator, Locator::HostedFile { .. }));
    }

    #[tokio::test]
    async fn circuit_breaker_pauses_on_429_and_recovers_after_backoff() {
        let hits = Arc::new(AtomicUsize::new(0));
        let hits_handler = Arc::clone(&hits);
        let ok_xml = movie_fixture();
        let app = Router::new().route(
            "/api",
            get(move || {
                let hits = Arc::clone(&hits_handler);
                let ok_xml = ok_xml.clone();
                async move {
                    let n = hits.fetch_add(1, Ordering::SeqCst) + 1;
                    match n {
                        1 => (StatusCode::TOO_MANY_REQUESTS, "slow down").into_response(),
                        2 => (StatusCode::SERVICE_UNAVAILABLE, "overloaded").into_response(),
                        _ => ([("content-type", "application/xml")], ok_xml).into_response(),
                    }
                }
            }),
        );
        let base = spawn_server(app).await;

        let client = TorznabClient::with_config(TorznabClientConfig {
            url: format!("{base}/api"),
            api_key: Some(Secret::new(API_KEY)),
            format: FeedFormat::Torznab,
            categories: None,
            pacing: PacingConfig::custom(
                Duration::ZERO,
                Duration::from_millis(40),
                Duration::from_millis(400),
            ),
            allow_private_origin: true,
        })
        .unwrap();

        // Hit 1 -> 429 trips circuit breaker for 40ms.
        let err1 = client.fetch_rss_feed().await.unwrap_err();
        assert!(matches!(err1.class(), ErrorClass::RateLimited { .. }));
        assert_eq!(hits.load(Ordering::SeqCst), 1);

        // Immediate call while paused fails fast WITHOUT hitting the axum server!
        let paused_err = client.fetch_rss_feed().await.unwrap_err();
        assert!(matches!(paused_err.class(), ErrorClass::RateLimited { .. }));
        assert_eq!(hits.load(Ordering::SeqCst), 1);

        // Wait past 40ms pause -> Hit 2 answers 503 -> doubles pause to 80ms.
        tokio::time::sleep(Duration::from_millis(55)).await;
        let err2 = client.fetch_rss_feed().await.unwrap_err();
        assert_eq!(err2.class(), &ErrorClass::Transient);
        assert_eq!(hits.load(Ordering::SeqCst), 2);
        assert_eq!(client.pacer().consecutive_failures(), 2);

        // Wait past 80ms pause -> Hit 3 answers 200 OK -> breaker recovers!
        tokio::time::sleep(Duration::from_millis(95)).await;
        let items = client.fetch_rss_feed().await.unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(hits.load(Ordering::SeqCst), 3);
        assert_eq!(client.pacer().consecutive_failures(), 0);
        assert!(client.pacer().paused_remaining().is_none());
    }

    #[tokio::test]
    async fn errors_never_leak_api_keys_urls_or_reflected_secrets() {
        let reflected_auth_xml = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
            <error code="100" description="Invalid key {API_KEY} for /xml-auth?apikey={API_KEY}"/>"#
        );
        let reflected_limit_xml = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
            <error code="429" description="Too many requests for {API_KEY}"/>"#
        );
        let app = Router::new()
            .route(
                "/http-401",
                get(|| async { (StatusCode::UNAUTHORIZED, API_KEY) }),
            )
            .route("/xml-auth", get(move || async move { reflected_auth_xml }))
            .route("/xml-429", get(move || async move { reflected_limit_xml }));
        let base = spawn_server(app).await;

        for (path, expected_class) in [
            ("/http-401", "auth"),
            ("/xml-auth", "auth"),
            ("/xml-429", "rate_limited"),
        ] {
            let client = TorznabClient::new(
                &format!("{base}{path}"),
                Some(Secret::new(API_KEY)),
                FeedFormat::Torznab,
                None,
                0,
            )
            .unwrap();
            let err = client.fetch_rss_feed().await.unwrap_err();
            let rendered = format!("{} {:?} {}", err, err, err.message());
            assert!(
                !rendered.contains(API_KEY) && !rendered.contains("apikey="),
                "leaked secret in error for {path}: {rendered}"
            );
            match expected_class {
                "auth" => assert_eq!(err.class(), &ErrorClass::Auth),
                "rate_limited" => assert!(matches!(err.class(), ErrorClass::RateLimited { .. })),
                _ => unreachable!(),
            }
        }

        // Strict public-only SSRF check rejects 127.0.0.1 without leaking API_KEY.
        let strict = TorznabClient::new(
            &format!("{base}/http-401"),
            Some(Secret::new(API_KEY)),
            FeedFormat::Torznab,
            None,
            0,
        )
        .unwrap()
        .with_private_origin(false);
        let ssrf_err = strict.fetch_rss_feed().await.unwrap_err();
        assert_eq!(ssrf_err.class(), &ErrorClass::Invalid);
        assert!(!ssrf_err.message().contains(API_KEY));
    }
}
