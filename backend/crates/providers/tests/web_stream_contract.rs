//! Offline security contracts: configured URLs must fail closed before fetching.
use flasharr_core::{
    domain::{CoreError, ErrorClass, ids::SourceId},
    ports::SearchSource,
};
use flasharr_providers::{common::net_guard, web_stream::WebStreamSource};
use serde_json::json;

#[test]
fn public_source_retains_identity_and_episode_support() -> Result<(), CoreError> {
    let id = SourceId::new("web-contract")?;
    let source =
        WebStreamSource::new(id.clone(), json!({"base_url": "https://media.example/api"}))?;
    assert_eq!(source.id(), id);
    assert!(source.capabilities().movies);
    assert!(source.capabilities().episodes);
    assert!(!source.capabilities().season_packs);
    Ok(())
}

#[test]
fn unsafe_configured_urls_are_rejected_without_network() -> Result<(), CoreError> {
    let urls = [
        "http://media.example/api",
        "file:///etc/passwd",
        "https://user:pass@media.example/api",
        "https://127.0.0.1/api",
        "https://10.0.0.1/api",
        "https://169.254.169.254/api",
        "https://[::1]/api",
        "https://[::ffff:127.0.0.1]/api",
        "https://100.64.0.1/api",
    ];
    for url in urls {
        for field in ["base_url", "mirror_urls", "remote_manifest_url"] {
            let mut config = json!({"base_url": "https://media.example/api"});
            config[field] = if field == "mirror_urls" {
                json!([url])
            } else {
                json!(url)
            };
            let result = WebStreamSource::new(SourceId::new("web-contract")?, config);
            assert!(
                matches!(result, Err(ref error) if error.class() == &ErrorClass::Invalid),
                "unsafe {field} accepted: {url}"
            );
        }
    }
    Ok(())
}

#[test]
fn mixed_dns_answers_fail_closed() -> Result<(), Box<dyn std::error::Error>> {
    let public = "93.184.216.34".parse()?;
    let private = "127.0.0.1".parse()?;
    assert!(net_guard::check_resolved([public]).is_ok());
    assert!(net_guard::check_resolved([public, private]).is_err());
    assert!(net_guard::check_resolved([private, public]).is_err());
    assert!(net_guard::check_resolved([]).is_err());
    Ok(())
}

#[test]
fn cross_origin_redirect_drops_credentials() -> Result<(), Box<dyn std::error::Error>> {
    let origin = reqwest::Url::parse("https://media.example/api")?;
    let plan =
        net_guard::plan_redirect(&origin, "https://cdn.example/video?apikey=synthetic", true)?;
    assert!(!plan.forward_credentials);
    assert!(!plan.url.query_pairs().any(|(key, _)| key == "apikey"));
    assert!(net_guard::plan_redirect(&origin, "http://cdn.example/video", true).is_err());
    assert!(
        net_guard::plan_redirect(&origin, "https://user:pass@cdn.example/video", true).is_err()
    );
    Ok(())
}
