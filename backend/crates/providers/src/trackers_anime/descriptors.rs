//! [`PluginDescriptor`] definitions and factories for `Nyaa` and `SubsPlease`.

use std::{sync::Arc, time::Duration};

use flasharr_core::{
    app::plugins::{
        FieldKind, FieldSpec, InstanceConfig, PluginDescriptor, PluginFactory, PluginInstance,
        PortKind,
    },
    domain::{ids::SourceId, CoreError, FieldError},
    ports::{ProviderHealth, SearchSource},
};

use super::{
    nyaa::{self, NyaaConfig, NyaaSource, NYAA_RSS_EXTENSION_KEY},
    subsplease::{
        self, SubsPleaseConfig, SubsPleaseResolution, SubsPleaseSource,
        SUBSPLEASE_RSS_EXTENSION_KEY,
    },
    AnimeRssFeed, AnimeRssReader, ANIME_RSS_EXTENSION_KEY, MIN_POLITE_GAP, MIN_POLITE_GAP_MS,
};

/// Returns both zero-Prowlarr anime public tracker descriptors (`[nyaa, subsplease]`).
pub fn descriptors() -> Vec<PluginDescriptor> {
    vec![nyaa_descriptor(), subsplease_descriptor()]
}

/// [`PluginDescriptor`] for the built-in `Nyaa` (`PLUGIN = "nyaa"`) public anime tracker.
pub fn nyaa_descriptor() -> PluginDescriptor {
    PluginDescriptor {
        plugin: nyaa::PLUGIN,
        name: "Nyaa",
        ports: vec![PortKind::SearchSource],
        fields: vec![
            FieldSpec {
                name: "url",
                label: "Base / Mirror URL",
                kind: FieldKind::Url,
                required: false,
                secret: false,
                help: Some("Defaults to https://nyaa.si when left blank."),
            },
            FieldSpec {
                name: "category",
                label: "Category filter",
                kind: FieldKind::Text,
                required: false,
                secret: false,
                help: Some(
                    "Nyaa category code, e.g. 1_2 (Anime - English-translated) or 1_0 (All Anime).",
                ),
            },
            FieldSpec {
                name: "trusted_only",
                label: "Trusted uploaders only",
                kind: FieldKind::Bool,
                required: false,
                secret: false,
                help: Some("Restrict results to trusted uploaders only (f=2)."),
            },
            FieldSpec {
                name: "no_remakes",
                label: "Filter out remakes",
                kind: FieldKind::Bool,
                required: false,
                secret: false,
                help: Some("Hide remake releases when trusted_only is disabled (f=1)."),
            },
            FieldSpec {
                name: "min_gap_ms",
                label: "Minimum request gap (ms)",
                kind: FieldKind::Number,
                required: false,
                secret: false,
                help: Some("Polite spacing between requests in milliseconds (at least 1500 ms)."),
            },
        ],
        factory: Arc::new(NyaaFactory),
    }
}

/// [`PluginDescriptor`] for the built-in `SubsPlease` (`PLUGIN = "subsplease"`) anime tracker.
pub fn subsplease_descriptor() -> PluginDescriptor {
    PluginDescriptor {
        plugin: subsplease::PLUGIN,
        name: "SubsPlease",
        ports: vec![PortKind::SearchSource],
        fields: vec![
            FieldSpec {
                name: "url",
                label: "Base / Mirror URL",
                kind: FieldKind::Url,
                required: false,
                secret: false,
                help: Some("Defaults to https://subsplease.org when left blank."),
            },
            FieldSpec {
                name: "resolution",
                label: "Default resolution",
                kind: FieldKind::Text,
                required: false,
                secret: false,
                help: Some("Resolution filter: 1080 (default), 720, 480, sd, or all."),
            },
            FieldSpec {
                name: "min_gap_ms",
                label: "Minimum request gap (ms)",
                kind: FieldKind::Number,
                required: false,
                secret: false,
                help: Some("Polite spacing between requests in milliseconds (at least 1500 ms)."),
            },
        ],
        factory: Arc::new(SubsPleaseFactory),
    }
}

/// Factory building [`NyaaSource`] plugin instances without network I/O.
pub struct NyaaFactory;

impl PluginFactory for NyaaFactory {
    fn build(&self, config: &InstanceConfig) -> Result<PluginInstance, CoreError> {
        let base_url = config
            .text("url")
            .map(str::trim)
            .filter(|u| !u.is_empty())
            .unwrap_or(nyaa::DEFAULT_BASE_URL)
            .to_owned();
        let category = config
            .text("category")
            .map(str::trim)
            .filter(|c| !c.is_empty())
            .unwrap_or(nyaa::DEFAULT_CATEGORY)
            .to_owned();
        let trusted_only = config.flag("trusted_only").unwrap_or(false);
        let no_remakes = config.flag("no_remakes").unwrap_or(false);
        let min_gap = parse_min_gap(config, "Nyaa")?;

        let source = Arc::new(NyaaSource::new(
            SourceId::new(config.id.clone())?,
            config.name.clone(),
            NyaaConfig {
                base_url,
                category,
                trusted_only,
                no_remakes,
                min_gap,
                strict_public_ips: false,
            },
        )?);
        let health: Arc<dyn ProviderHealth> = Arc::clone(&source) as Arc<dyn ProviderHealth>;
        let search: Arc<dyn SearchSource> = Arc::clone(&source) as Arc<dyn SearchSource>;
        let rss_feed: Arc<dyn AnimeRssFeed> = Arc::clone(&source) as Arc<dyn AnimeRssFeed>;
        let mut instance = PluginInstance::health_only(health);
        instance.search = Some(search);
        instance.extensions.insert(
            ANIME_RSS_EXTENSION_KEY.to_owned(),
            Arc::new(AnimeRssReader::new(rss_feed)),
        );
        instance
            .extensions
            .insert(NYAA_RSS_EXTENSION_KEY.to_owned(), source);
        Ok(instance)
    }
}

/// Factory building [`SubsPleaseSource`] plugin instances without network I/O.
pub struct SubsPleaseFactory;

impl PluginFactory for SubsPleaseFactory {
    fn build(&self, config: &InstanceConfig) -> Result<PluginInstance, CoreError> {
        let base_url = config
            .text("url")
            .map(str::trim)
            .filter(|u| !u.is_empty())
            .unwrap_or(subsplease::DEFAULT_BASE_URL)
            .to_owned();
        let resolution_raw = config
            .text("resolution")
            .map(str::trim)
            .filter(|r| !r.is_empty())
            .unwrap_or(subsplease::DEFAULT_RESOLUTION);
        let resolution = SubsPleaseResolution::parse(resolution_raw)?;
        let min_gap = parse_min_gap(config, "SubsPlease")?;

        let source = Arc::new(SubsPleaseSource::new(
            SourceId::new(config.id.clone())?,
            config.name.clone(),
            SubsPleaseConfig {
                base_url,
                resolution,
                min_gap,
                strict_public_ips: false,
            },
        )?);
        let health: Arc<dyn ProviderHealth> = Arc::clone(&source) as Arc<dyn ProviderHealth>;
        let search: Arc<dyn SearchSource> = Arc::clone(&source) as Arc<dyn SearchSource>;
        let rss_feed: Arc<dyn AnimeRssFeed> = Arc::clone(&source) as Arc<dyn AnimeRssFeed>;
        let mut instance = PluginInstance::health_only(health);
        instance.search = Some(search);
        instance.extensions.insert(
            ANIME_RSS_EXTENSION_KEY.to_owned(),
            Arc::new(AnimeRssReader::new(rss_feed)),
        );
        instance
            .extensions
            .insert(SUBSPLEASE_RSS_EXTENSION_KEY.to_owned(), source);
        Ok(instance)
    }
}

fn parse_min_gap(config: &InstanceConfig, provider: &str) -> Result<Duration, CoreError> {
    let Some(raw) = config.number("min_gap_ms") else {
        return Ok(MIN_POLITE_GAP);
    };
    if !raw.is_finite() || raw < 0.0 || raw > 3_600_000.0 {
        return Err(CoreError::invalid_fields(
            format!("{provider}: invalid min_gap_ms"),
            vec![FieldError {
                field: "min_gap_ms".to_owned(),
                message: "Must be between 0 and 3600000 milliseconds.".to_owned(),
            }],
        ));
    }
    let ms = (raw.round() as u64).max(MIN_POLITE_GAP_MS);
    Ok(Duration::from_millis(ms))
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use axum::{http::header, routing::get, Router};
    use flasharr_core::domain::ErrorClass;
    use serde_json::{json, Map};

    use super::*;
    use crate::trackers_anime::nyaa::NyaaFilter;

    fn empty_config(id: &str, name: &str) -> InstanceConfig {
        InstanceConfig {
            id: id.to_owned(),
            name: name.to_owned(),
            settings: Map::new(),
            secrets: HashMap::new(),
        }
    }

    #[test]
    fn exports_both_descriptors_and_supports_zero_config_defaults() {
        let all = descriptors();
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].plugin, "nyaa");
        assert_eq!(all[1].plugin, "subsplease");
        assert_eq!(all[0].ports, vec![PortKind::SearchSource]);
        assert_eq!(all[1].ports, vec![PortKind::SearchSource]);

        assert!(all[0].validate(&Map::new(), &|_| false).is_empty());
        assert!(all[1].validate(&Map::new(), &|_| false).is_empty());

        let nyaa_inst = all[0]
            .factory
            .build(&empty_config("nyaa-default", "Nyaa"))
            .unwrap();
        assert!(nyaa_inst.search.is_some());
        let nyaa_typed = nyaa_inst
            .extensions
            .get(NYAA_RSS_EXTENSION_KEY)
            .and_then(|ext| ext.downcast_ref::<NyaaSource>())
            .unwrap();
        assert_eq!(nyaa_typed.base_url().as_str(), "https://nyaa.si/");
        assert_eq!(nyaa_typed.category(), "1_2");
        assert_eq!(nyaa_typed.filter(), NyaaFilter::All);
        assert_eq!(nyaa_typed.min_gap(), MIN_POLITE_GAP);

        let sp_inst = all[1]
            .factory
            .build(&empty_config("sp-default", "SubsPlease"))
            .unwrap();
        assert!(sp_inst.search.is_some());
        let sp_typed = sp_inst
            .extensions
            .get(SUBSPLEASE_RSS_EXTENSION_KEY)
            .and_then(|ext| ext.downcast_ref::<SubsPleaseSource>())
            .unwrap();
        assert_eq!(sp_typed.base_url().as_str(), "https://subsplease.org/");
        assert_eq!(sp_typed.resolution(), SubsPleaseResolution::R1080);
        assert_eq!(sp_typed.min_gap(), MIN_POLITE_GAP);
    }

    #[test]
    fn custom_mirrors_clamp_min_gap_and_reject_invalid_settings() {
        let mut nyaa_cfg = empty_config("nyaa-mirror", "Nyaa Trusted");
        nyaa_cfg.settings = json!({
            "url": "https://nyaa.mirror.example",
            "category": "1_0",
            "trusted_only": true,
            "min_gap_ms": 200
        })
        .as_object()
        .unwrap()
        .clone();
        assert!(nyaa_descriptor()
            .validate(&nyaa_cfg.settings, &|_| false)
            .is_empty());
        let inst = NyaaFactory.build(&nyaa_cfg).unwrap();
        let typed = inst
            .extensions
            .get(NYAA_RSS_EXTENSION_KEY)
            .and_then(|e| e.downcast_ref::<NyaaSource>())
            .unwrap();
        assert_eq!(typed.category(), "1_0");
        assert_eq!(typed.filter(), NyaaFilter::TrustedOnly);
        // Sub-1500ms input is clamped to 1500ms polite minimum.
        assert_eq!(typed.min_gap(), Duration::from_millis(1500));

        let mut bad_cat = empty_config("nyaa-bad", "Bad");
        bad_cat
            .settings
            .insert("category".to_owned(), json!("not-a-category"));
        let err = match NyaaFactory.build(&bad_cat) {
            Err(e) => e,
            Ok(_) => panic!("invalid category must fail"),
        };
        assert_eq!(err.class(), &ErrorClass::Invalid);

        let mut bad_res = empty_config("sp-bad", "Bad");
        bad_res
            .settings
            .insert("resolution".to_owned(), json!("8k"));
        let err = match SubsPleaseFactory.build(&bad_res) {
            Err(e) => e,
            Ok(_) => panic!("invalid resolution must fail"),
        };
        assert_eq!(err.class(), &ErrorClass::Invalid);
    }

    #[tokio::test]
    async fn unified_anime_rss_extension_reader_polls_both_plugins() {
        let app = Router::new()
            .route(
                "/",
                get(|| async {
                    (
                        [(header::CONTENT_TYPE, "application/rss+xml")],
                        r#"<rss xmlns:nyaa="https://nyaa.si/xmlns/nyaa" version="2.0"><channel>
                            <item>
                                <title>[SubsPlease] Dandadan - 01 (1080p).mkv</title>
                                <nyaa:infoHash>abcdef0123456789abcdef0123456789abcdef01</nyaa:infoHash>
                                <nyaa:seeders>120</nyaa:seeders>
                                <nyaa:size>1.2 GiB</nyaa:size>
                            </item>
                        </channel></rss>"#,
                    )
                }),
            )
            .route(
                "/rss/",
                get(|| async {
                    (
                        [(header::CONTENT_TYPE, "application/rss+xml")],
                        r#"<rss version="2.0"><channel>
                            <item>
                                <title>[SubsPlease] Dandadan - 02 (1080p).mkv</title>
                                <link>magnet:?xt=urn:btih:1234567890abcdef1234567890abcdef12345678&amp;dn=Dandadan</link>
                                <guid>1234567890abcdef1234567890abcdef12345678</guid>
                            </item>
                        </channel></rss>"#,
                    )
                }),
            );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        let base = format!("http://{addr}");

        for (desc, id) in [
            (nyaa_descriptor(), "nyaa-ext"),
            (subsplease_descriptor(), "sp-ext"),
        ] {
            let mut cfg = empty_config(id, id);
            cfg.settings.insert("url".to_owned(), json!(base));
            let instance = desc.factory.build(&cfg).unwrap();
            let reader = instance
                .extensions
                .get(ANIME_RSS_EXTENSION_KEY)
                .and_then(|ext| ext.downcast_ref::<AnimeRssReader>())
                .expect("unified AnimeRssReader extension");
            let candidates = reader.fetch_candidates().await.unwrap();
            assert_eq!(candidates.len(), 1);
            assert!(candidates[0].info_hash.is_some());
        }
    }
}
