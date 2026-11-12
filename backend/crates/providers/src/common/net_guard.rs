//! Guards for URLs the server fetches on behalf of a user or an indexer.
//!
//! Ported from the legacy `sources/torrent.rs` (its private-address check and
//! redirect planning). Pure functions; the adapter that fetches resolves DNS
//! and calls [`check_resolved`] before connecting (from M3, for Prowlarr links).

use std::net::IpAddr;

use flasharr_core::domain::CoreError;
use reqwest::Url;

use super::http::same_origin;

/// True for addresses the server must never connect to on someone else's
/// behalf: private, loopback, link-local, multicast, unspecified, broadcast,
/// `0.0.0.0/8`, carrier-grade NAT `100.64.0.0/10`, and the IPv6 equivalents.
pub fn is_disallowed_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => {
            let [a, b, ..] = ip.octets();
            ip.is_private()
                || ip.is_loopback()
                || ip.is_link_local()
                || ip.is_multicast()
                || ip.is_unspecified()
                || ip.is_broadcast()
                || a == 0
                || (a == 100 && (64..=127).contains(&b))
        }
        IpAddr::V6(ip) => {
            if let Some(mapped) = ip.to_ipv4_mapped() {
                return is_disallowed_ip(IpAddr::V4(mapped));
            }
            let first = ip.segments()[0];
            ip.is_loopback()
                || ip.is_multicast()
                || ip.is_unspecified()
                || (first & 0xfe00) == 0xfc00
                || (first & 0xffc0) == 0xfe80
        }
    }
}

/// Rejects a host whose resolved addresses include a disallowed one, or that
/// resolved to nothing.
pub fn check_resolved(ips: impl IntoIterator<Item = IpAddr>) -> Result<(), CoreError> {
    let mut found = false;
    for ip in ips {
        found = true;
        if is_disallowed_ip(ip) {
            return Err(CoreError::invalid(
                "redirect rejected: target is a private address",
            ));
        }
    }
    if found {
        Ok(())
    } else {
        Err(CoreError::invalid(
            "redirect rejected: the target host did not resolve",
        ))
    }
}

/// Where a redirect may go and whether credentials go with it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RedirectPlan {
    pub url: Url,
    /// True only for a hop within the origin that holds the credentials.
    pub forward_credentials: bool,
}

/// Decides whether a redirect from a request made with credentials for
/// `credential_origin` may be followed.
///
/// - The target must be http or https, without user info.
/// - A same-origin hop keeps the credentials.
/// - A cross-origin hop is allowed only when `allow_cross_origin` is set, only
///   to https, and without credentials: an `apikey` query parameter is removed.
pub fn plan_redirect(
    credential_origin: &Url,
    target: &str,
    allow_cross_origin: bool,
) -> Result<RedirectPlan, CoreError> {
    let reject = |reason: &str| CoreError::invalid(format!("redirect rejected: {reason}"));
    let mut url = Url::parse(target).map_err(|_| reject("target is not a URL"))?;
    if !url.username().is_empty() || url.password().is_some() {
        return Err(reject("target carries user info"));
    }
    match url.scheme() {
        "http" | "https" => {}
        "magnet" => return Err(reject("target is a magnet link")),
        _ => return Err(reject("target scheme is not http or https")),
    }
    let forward_credentials = same_origin(credential_origin, &url);
    if !forward_credentials {
        if !allow_cross_origin {
            return Err(reject("target is on another origin"));
        }
        if url.scheme() != "https" {
            return Err(reject("cross-origin target is not https"));
        }
        let kept: Vec<(String, String)> = url
            .query_pairs()
            .filter(|(key, _)| !key.eq_ignore_ascii_case("apikey"))
            .map(|(key, value)| (key.into_owned(), value.into_owned()))
            .collect();
        url.query_pairs_mut().clear().extend_pairs(kept);
        if url.query() == Some("") {
            url.set_query(None);
        }
    }
    if url.host_str().is_none() {
        return Err(reject("target has no host"));
    }
    Ok(RedirectPlan {
        url,
        forward_credentials,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
