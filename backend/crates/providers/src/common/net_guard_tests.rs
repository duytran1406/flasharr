//! Tests of the net guard's pure rules and its fetch wrapper.

use std::net::IpAddr;

use reqwest::Url;

use super::net_guard::*;

fn ip(text: &str) -> IpAddr {
    text.parse().unwrap()
}

#[test]
fn private_and_special_addresses_are_disallowed() {
    for text in [
        "10.1.2.3",
        "172.16.0.1",
        "192.168.1.1",
        "127.0.0.1",
        "169.254.1.1",
        "0.1.2.3",
        "100.64.0.1",
        "224.0.0.1",
        "255.255.255.255",
        "::1",
        "fc00::1",
        "fe80::1",
        "::ffff:192.168.1.1",
    ] {
        assert!(is_disallowed_ip(ip(text)), "{text}");
    }
    for text in [
        "1.1.1.1",
        "100.63.255.255",
        "100.128.0.1",
        "2606:4700::1111",
    ] {
        assert!(!is_disallowed_ip(ip(text)), "{text}");
    }
}

#[test]
fn resolved_addresses_must_exist_and_be_public() {
    assert!(check_resolved([ip("1.1.1.1")]).is_ok());
    assert!(check_resolved([ip("1.1.1.1"), ip("10.0.0.1")]).is_err());
    assert!(check_resolved(Vec::new()).is_err());
}

#[test]
fn same_origin_redirects_keep_credentials() {
    let origin = Url::parse("http://indexer.test:9696/api").unwrap();
    let plan = plan_redirect(&origin, "http://indexer.test:9696/dl?apikey=K", false).unwrap();
    assert!(plan.forward_credentials);
    assert_eq!(plan.url.query(), Some("apikey=K"));
}

#[test]
fn cross_origin_redirects_drop_the_key_or_are_refused() {
    let origin = Url::parse("http://indexer.test:9696/api").unwrap();
    assert!(plan_redirect(&origin, "https://cdn.test/f?apikey=K&id=1", false).is_err());
    assert!(plan_redirect(&origin, "http://cdn.test/f", true).is_err());
    let plan = plan_redirect(&origin, "https://cdn.test/f?apikey=K&id=1", true).unwrap();
    assert!(!plan.forward_credentials);
    assert_eq!(plan.url.as_str(), "https://cdn.test/f?id=1");
    let bare = plan_redirect(&origin, "https://cdn.test/f?ApiKey=K", true).unwrap();
    assert_eq!(bare.url.query(), None);
}

#[test]
fn bad_targets_are_refused() {
    let origin = Url::parse("https://indexer.test/").unwrap();
    for target in [
        "magnet:?xt=urn:btih:x",
        "ftp://a.test/f",
        "https://u:p@a.test/",
        "nope",
    ] {
        assert!(plan_redirect(&origin, target, true).is_err(), "{target}");
    }
}

#[test]
fn benchmark_reserved_and_ipv4_embedding_ranges_are_disallowed() {
    // B-SEC-12: 198.18.0.0/15, 240.0.0.0/4, 64:ff9b::/96, 2002::/16.
    for text in [
        "198.18.0.1",
        "198.19.255.255",
        "240.0.0.1",
        "255.0.0.1",
        "64:ff9b::a00:1",
        "2002:a00:1::",
        "2002:0a00:1::",
    ] {
        assert!(is_disallowed_ip(ip(text)), "{text}");
    }
    // Public addresses inside the neighbouring ranges stay allowed.
    for text in [
        "198.17.255.255",
        "198.20.0.1",
        "223.255.255.255",
        "64:ff9b::101:101",
    ] {
        assert!(!is_disallowed_ip(ip(text)), "{text}");
    }
}

mod fetch {
    use super::*;
    use std::time::Duration;

    use axum::{http::header, http::StatusCode, routing::get, Router};

    const TORRENT: &[u8] = b"d8:announce15:https://tracker4:infod6:lengthi123e4:name4:testee";

    fn policy<'a>(key: Option<&'a str>, cross: bool, private: Option<&'a Url>) -> FetchPolicy<'a> {
        FetchPolicy {
            allow_private_origin: private,
            allow_cross_origin: cross,
            api_key: key,
            max_bytes: 10 * 1024 * 1024,
            content_types: &["application/x-bittorrent", "application/octet-stream"],
        }
    }

    /// Serves one redirect (`/start` → `target`) and one torrent at
    /// `/final`. The test passes the server's own origin as the allowed
    /// private origin, as a configured LAN Prowlarr would be.
    async fn start(target: &'static str, body: &'static [u8]) -> Url {
        let app =
            Router::new()
                .route(
                    "/start",
                    get(move || async move {
                        (StatusCode::FOUND, [(header::LOCATION, target.to_owned())])
                    }),
                )
                .route(
                    "/final",
                    get(move || async move {
                        ([(header::CONTENT_TYPE, "application/x-bittorrent")], body)
                    }),
                )
                .route(
                    "/big",
                    get(|| async {
                        (
                            [(header::CONTENT_TYPE, "application/octet-stream")],
                            "x".repeat(64 * 1024),
                        )
                    }),
                )
                .route(
                    "/html",
                    get(|| async { ([(header::CONTENT_TYPE, "text/html")], "<html/>") }),
                )
                .route(
                    "/slow",
                    get(|| async {
                        tokio::time::sleep(Duration::from_secs(30)).await;
                        "x"
                    }),
                )
                .route(
                    "/cross",
                    get(|| async {
                        (
                            StatusCode::FOUND,
                            [(header::LOCATION, "https://other.test/f.torrent")],
                        )
                    }),
                );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        format!("http://{address}").parse().unwrap()
    }

    #[tokio::test]
    async fn a_bad_scheme_or_magnet_is_refused_without_a_request() {
        for url in ["magnet:?xt=urn:btih:x", "ftp://host/file", "not a url"] {
            let error = fetch_checked(url, &policy(None, true, None))
                .await
                .unwrap_err();
            assert!(error.message().contains("rejected"), "{url}");
        }
    }

    #[tokio::test]
    async fn a_private_host_is_refused_unless_it_is_the_allowed_origin() {
        let error = fetch_checked("http://127.0.0.1/x.torrent", &policy(None, true, None))
            .await
            .unwrap_err();
        assert_eq!(
            error.message(),
            "redirect rejected: target is a private address"
        );
        // With 127.0.0.1 as the configured origin, the fetch goes through.
        let base = start("/final", TORRENT).await;
        let fetched = fetch_checked(
            &format!("{base}final"),
            &policy(Some("KEYTEST"), false, Some(&base)),
        )
        .await
        .unwrap();
        assert_eq!(fetched.bytes, TORRENT);
    }

    #[tokio::test]
    async fn same_origin_hops_keep_the_key_and_the_pin() {
        let base = start("/final", TORRENT).await;
        let fetched = fetch_checked(
            &format!("{base}start"),
            &policy(Some("KEYTEST"), false, Some(&base)),
        )
        .await
        .unwrap();
        assert_eq!(fetched.bytes, TORRENT);
        assert_eq!(fetched.url.as_str(), format!("{base}final"));
    }

    #[tokio::test]
    async fn a_cross_origin_hop_is_refused_when_not_allowed() {
        let base = start("/final", TORRENT).await;
        let error = fetch_checked(&format!("{base}cross"), &policy(None, false, Some(&base)))
            .await
            .unwrap_err();
        assert!(error.message().contains("another origin"));
    }

    #[tokio::test]
    async fn an_oversized_body_is_refused_while_streaming() {
        let base = start("/final", TORRENT).await;
        let mut small = policy(None, true, Some(&base));
        small.max_bytes = 1024;
        let error = fetch_checked(&format!("{base}big"), &small)
            .await
            .unwrap_err();
        assert!(error.message().contains("too large"));
    }

    #[tokio::test]
    async fn an_unexpected_content_type_is_refused() {
        let base = start("/final", TORRENT).await;
        let error = fetch_checked(&format!("{base}html"), &policy(None, true, Some(&base)))
            .await
            .unwrap_err();
        assert!(error.message().contains("content type"));
    }

    #[tokio::test]
    async fn the_whole_fetch_is_bounded_by_a_timeout() {
        let base = start("/final", TORRENT).await;
        let error = fetch_checked(&format!("{base}slow"), &policy(None, true, Some(&base)))
            .await
            .unwrap_err();
        assert!(error.message().contains("timed out"));
    }
}

#[cfg(test)]
mod anti_rebind_tests {
    use super::*;
    use std::net::IpAddr;

    #[test]
    fn blocked_hostnames_reject_internal_and_metadata_names() {
        for host in [
            "localhost",
            "foo.localhost",
            "nas.local",
            "svc.internal",
            "metadata",
            "metadata.google.internal",
        ] {
            assert!(is_blocked_hostname(host), "expected blocked: {host}");
        }
        assert!(!is_blocked_hostname("api.torbox.app"));
    }

    #[test]
    fn allow_origins_permits_configured_lan_but_blocks_other_private_ips() {
        let resolver = AntiRebindResolver::new(DnsGuardPolicy::allow_hosts([
            "192.168.1.200",
            "192.168.1.110",
        ]));
        let dubarr: IpAddr = "192.168.1.200".parse().unwrap();
        let jellyfin: IpAddr = "192.168.1.110".parse().unwrap();
        let other_lan: IpAddr = "192.168.1.50".parse().unwrap();
        let cgnat: IpAddr = "100.64.0.10".parse().unwrap();
        let mapped: IpAddr = "::ffff:127.0.0.1".parse().unwrap();

        assert!(resolver.check_host_ip("192.168.1.200", dubarr).is_ok());
        assert!(resolver.check_host_ip("192.168.1.110", jellyfin).is_ok());
        assert!(resolver.check_host_ip("192.168.1.50", other_lan).is_err());
        assert!(resolver.check_host_ip("100.64.0.10", cgnat).is_err());
        assert!(resolver.check_host_ip("::ffff:127.0.0.1", mapped).is_err());
    }
}
