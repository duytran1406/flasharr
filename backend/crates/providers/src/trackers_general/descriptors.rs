//! [`PluginDescriptor`]s and [`PluginFactory`] implementations for `YTS`, `EZTV`,
//! and `1337x` (`adr/0007`).
//!
//! All three built-in public trackers work zero-config out-of-the-box using their
//! default mirror URLs, while supporting user-configured mirror `base_url` and
//! polite request pacing (`>= 1500 ms`). Factories perform no network I/O.

use std::{sync::Arc, time::Duration};

use flasharr_core::{
    app::plugins::{
        FieldKind, FieldSpec, InstanceConfig, PluginDescriptor, PluginFactory, PluginInstance,
        PortKind,
    },
    domain::{ids::SourceId, CoreError},
    ports::{ProviderHealth, SearchSource},
};

use super::{
    eztv::{self, EztvSource},
    x1337::{self, X1337Source},
    yts::{self, YtsSource},
    MIN_PACE_MS,
};

const MAX_PACE_MS: f64 = 60_000.0;

/// Returns all three general movie/TV public tracker descriptors:
/// `[yts_descriptor(), eztv_descriptor(), x1337_descriptor()]`.
pub fn descriptors() -> Vec<PluginDescriptor> {
    vec![yts_descriptor(), eztv_descriptor(), x1337_descriptor()]
}

/// Plugin descriptor for the built-in `YTS` public movie tracker (`PLUGIN = "yts"`).
pub fn yts_descriptor() -> PluginDescriptor {
    PluginDescriptor {
        plugin: yts::PLUGIN,
        name: yts::DISPLAY_NAME,
        ports: vec![PortKind::SearchSource],
        fields: vec![
            base_url_field("Optional YTS mirror URL. Defaults to https://yts.mx."),
            pace_field(),
        ],
        factory: Arc::new(YtsFactory),
    }
}

/// Plugin descriptor for the built-in `EZTV` public TV tracker (`PLUGIN = "eztv"`).
pub fn eztv_descriptor() -> PluginDescriptor {
    PluginDescriptor {
        plugin: eztv::PLUGIN,
        name: eztv::DISPLAY_NAME,
        ports: vec![PortKind::SearchSource],
        fields: vec![
            base_url_field("Optional EZTV mirror URL. Defaults to https://eztvx.to."),
            pace_field(),
        ],
        factory: Arc::new(EztvFactory),
    }
}

/// Plugin descriptor for the built-in `1337x` public tracker (`PLUGIN = "x1337"`).
pub fn x1337_descriptor() -> PluginDescriptor {
    PluginDescriptor {
        plugin: x1337::PLUGIN,
        name: x1337::DISPLAY_NAME,
        ports: vec![PortKind::SearchSource],
        fields: vec![
            base_url_field("Optional 1337x mirror URL. Defaults to https://1337x.to."),
            pace_field(),
            FieldSpec {
                name: "max_detail_fetches",
                label: "Max detail pages per search",
                kind: FieldKind::Number,
                required: false,
                secret: false,
                help: Some("Maximum torrent detail pages fetched per search (1-25, default 8)."),
            },
        ],
        factory: Arc::new(X1337Factory),
    }
}

fn base_url_field(help: &'static str) -> FieldSpec {
    FieldSpec {
        name: "base_url",
        label: "Mirror Base URL",
        kind: FieldKind::Url,
        required: false,
        secret: false,
        help: Some(help),
    }
}

fn pace_field() -> FieldSpec {
    FieldSpec {
        name: "min_interval_ms",
        label: "Request pacing (ms)",
        kind: FieldKind::Number,
        required: false,
        secret: false,
        help: Some("Polite minimum delay between requests in milliseconds (minimum 1500 ms)."),
    }
}

/// Factory building [`YtsSource`] plugin instances.
pub struct YtsFactory;

impl PluginFactory for YtsFactory {
    fn build(&self, config: &InstanceConfig) -> Result<PluginInstance, CoreError> {
        let source_id = SourceId::new(config.id.clone())?;
        let base_url = resolve_base_url(config, yts::DEFAULT_BASE_URL);
        let pace = resolve_pace(config);
        let source = Arc::new(YtsSource::new(source_id, base_url, pace)?);
        let mut instance =
            PluginInstance::health_only(Arc::clone(&source) as Arc<dyn ProviderHealth>);
        instance.search = Some(source as Arc<dyn SearchSource>);
        Ok(instance)
    }
}

/// Factory building [`EztvSource`] plugin instances.
pub struct EztvFactory;

impl PluginFactory for EztvFactory {
    fn build(&self, config: &InstanceConfig) -> Result<PluginInstance, CoreError> {
        let source_id = SourceId::new(config.id.clone())?;
        let base_url = resolve_base_url(config, eztv::DEFAULT_BASE_URL);
        let pace = resolve_pace(config);
        let source = Arc::new(EztvSource::new(source_id, base_url, pace)?);
        let mut instance =
            PluginInstance::health_only(Arc::clone(&source) as Arc<dyn ProviderHealth>);
        instance.search = Some(source as Arc<dyn SearchSource>);
        Ok(instance)
    }
}

/// Factory building [`X1337Source`] plugin instances.
pub struct X1337Factory;

impl PluginFactory for X1337Factory {
    fn build(&self, config: &InstanceConfig) -> Result<PluginInstance, CoreError> {
        let source_id = SourceId::new(config.id.clone())?;
        let base_url = resolve_base_url(config, x1337::DEFAULT_BASE_URL);
        let pace = resolve_pace(config);
        let max_details = resolve_max_details(config);
        let source = Arc::new(X1337Source::new(source_id, base_url, pace, max_details)?);
        let mut instance =
            PluginInstance::health_only(Arc::clone(&source) as Arc<dyn ProviderHealth>);
        instance.search = Some(source as Arc<dyn SearchSource>);
        Ok(instance)
    }
}

fn resolve_base_url<'a>(config: &'a InstanceConfig, default_base: &'a str) -> &'a str {
    config
        .text("base_url")
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or(default_base)
}

fn resolve_pace(config: &InstanceConfig) -> Duration {
    let min_ms = MIN_PACE_MS as f64;
    let ms = config
        .number("min_interval_ms")
        .filter(|value| value.is_finite())
        .map_or(MIN_PACE_MS, |value| value.clamp(min_ms, MAX_PACE_MS) as u64);
    Duration::from_millis(ms)
}

fn resolve_max_details(config: &InstanceConfig) -> usize {
    config
        .number("max_detail_fetches")
        .filter(|value| value.is_finite() && *value >= 1.0)
        .map_or(x1337::DEFAULT_MAX_DETAIL_FETCHES, |value| {
            (value as usize).clamp(1, x1337::MAX_DETAIL_FETCHES_CAP)
        })
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use flasharr_core::domain::ErrorClass;
    use serde_json::json;

    use super::*;

    fn empty_config(id: &str) -> InstanceConfig {
        InstanceConfig {
            id: id.to_owned(),
            name: id.to_owned(),
            settings: serde_json::Map::new(),
            secrets: HashMap::new(),
        }
    }

    #[test]
    fn descriptors_return_yts_eztv_and_x1337_in_order() {
        let all = descriptors();
        assert_eq!(all.len(), 3);
        assert_eq!(all[0].plugin, "yts");
        assert_eq!(all[1].plugin, "eztv");
        assert_eq!(all[2].plugin, "x1337");
        for desc in &all {
            assert_eq!(desc.ports, vec![PortKind::SearchSource]);
            let problems = desc.validate(&serde_json::Map::new(), &|_| false);
            assert!(
                problems.is_empty(),
                "{} zero-config failed: {problems:?}",
                desc.plugin
            );
        }
    }

    #[test]
    fn zero_config_builds_search_sources_with_expected_capabilities() {
        let yts_inst = YtsFactory.build(&empty_config("yts-1")).unwrap();
        let yts_caps = yts_inst.search.as_ref().unwrap().capabilities();
        assert!(yts_caps.movies && !yts_caps.episodes && !yts_caps.season_packs);

        let eztv_inst = EztvFactory.build(&empty_config("eztv-1")).unwrap();
        let eztv_caps = eztv_inst.search.as_ref().unwrap().capabilities();
        assert!(!eztv_caps.movies && eztv_caps.episodes && eztv_caps.season_packs);

        let x1337_inst = X1337Factory.build(&empty_config("x1337-1")).unwrap();
        let x1337_caps = x1337_inst.search.as_ref().unwrap().capabilities();
        assert!(x1337_caps.movies && x1337_caps.episodes && x1337_caps.season_packs);
    }

    #[test]
    fn custom_mirror_and_clamped_pacing_validate_and_reject_bad_urls() {
        let mut cfg = empty_config("x1337-mirror");
        cfg.settings = json!({
            "base_url": "https://1337xx.to/",
            "min_interval_ms": 250,
            "max_detail_fetches": 99
        })
        .as_object()
        .unwrap()
        .clone();
        let problems = x1337_descriptor().validate(&cfg.settings, &|_| false);
        assert!(problems.is_empty(), "{problems:?}");
        assert!(X1337Factory.build(&cfg).is_ok());

        let mut bad = empty_config("yts-bad");
        bad.settings
            .insert("base_url".to_owned(), json!("magnet:?xt=urn:btih:x"));
        let err = match YtsFactory.build(&bad) {
            Err(err) => err,
            Ok(_) => panic!("expected invalid base_url error"),
        };
        assert_eq!(err.class(), &ErrorClass::Invalid);
    }
}
