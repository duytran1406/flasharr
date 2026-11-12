//! Who is calling: the client address used for login throttling, and whether
//! the request came over HTTPS.
//!
//! Forwarded headers are believed only from a configured trusted proxy
//! (`FLASHARR_TRUSTED_PROXIES`). Anyone else could send any `X-Forwarded-For`, so
//! for them the socket address is the client (B-SEC-08).

use std::net::{IpAddr, SocketAddr};

use axum::http::HeaderMap;

/// Settings that decide how a request's client is identified.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ClientOptions {
    /// Proxies whose forwarded headers are believed.
    pub trusted_proxies: Vec<IpAddr>,
    /// Always mark the session cookie `Secure`.
    pub cookie_secure: bool,
}

impl ClientOptions {
    fn trusts(&self, peer: Option<SocketAddr>) -> bool {
        peer.is_some_and(|peer| self.trusted_proxies.contains(&peer.ip()))
    }

    /// The key login throttling counts failures under.
    ///
    /// The socket address of the peer; behind a trusted proxy, the nearest
    /// address in `X-Forwarded-For` that is not itself a trusted proxy.
    pub fn client_key(&self, peer: Option<SocketAddr>, headers: &HeaderMap) -> String {
        let Some(peer) = peer else {
            return "unknown".to_owned();
        };
        if !self.trusts(Some(peer)) {
            return peer.ip().to_string();
        }
        let forwarded: Vec<IpAddr> = headers
            .get_all("x-forwarded-for")
            .iter()
            .filter_map(|value| value.to_str().ok())
            .flat_map(|value| value.split(','))
            .filter_map(|entry| entry.trim().parse::<IpAddr>().ok())
            .collect();
        forwarded
            .iter()
            .rev()
            .find(|address| !self.trusted_proxies.contains(address))
            .map_or_else(|| peer.ip().to_string(), ToString::to_string)
    }

    /// True when the session cookie must be `Secure`: always if configured, and
    /// for requests a trusted proxy marks as HTTPS.
    pub fn secure_cookie(&self, peer: Option<SocketAddr>, headers: &HeaderMap) -> bool {
        self.cookie_secure
            || (self.trusts(peer)
                && headers
                    .get("x-forwarded-proto")
                    .and_then(|value| value.to_str().ok())
                    .is_some_and(|proto| proto.trim().eq_ignore_ascii_case("https")))
    }
}

#[cfg(test)]
mod tests {
    use axum::http::HeaderValue;

    use super::*;

    fn headers(pairs: &[(&'static str, &'static str)]) -> HeaderMap {
        let mut map = HeaderMap::new();
        for (name, value) in pairs {
            map.append(*name, HeaderValue::from_static(value));
        }
        map
    }

    fn peer(ip: &str) -> Option<SocketAddr> {
        Some(SocketAddr::new(ip.parse().unwrap(), 40000))
    }

    #[test]
    fn an_untrusted_peer_is_the_client_whatever_it_forwards() {
        let options = ClientOptions::default();
        let spoofed = headers(&[("x-forwarded-for", "1.2.3.4")]);
        assert_eq!(
            options.client_key(peer("192.168.1.50"), &spoofed),
            "192.168.1.50"
        );
        assert_eq!(options.client_key(None, &spoofed), "unknown");
        let https = headers(&[("x-forwarded-proto", "https")]);
        assert!(!options.secure_cookie(peer("192.168.1.50"), &https));
    }

    #[test]
    fn behind_a_trusted_proxy_the_nearest_untrusted_forwarded_address_is_the_client() {
        let options = ClientOptions {
            trusted_proxies: vec!["10.0.0.2".parse().unwrap(), "10.0.0.3".parse().unwrap()],
            cookie_secure: false,
        };
        let chain = headers(&[("x-forwarded-for", "6.6.6.6, 203.0.113.9, 10.0.0.3")]);
        assert_eq!(options.client_key(peer("10.0.0.2"), &chain), "203.0.113.9");
        let none = HeaderMap::new();
        assert_eq!(options.client_key(peer("10.0.0.2"), &none), "10.0.0.2");
        let https = headers(&[("x-forwarded-proto", "HTTPS")]);
        assert!(options.secure_cookie(peer("10.0.0.2"), &https));
    }

    #[test]
    fn the_secure_flag_can_be_forced() {
        let options = ClientOptions {
            trusted_proxies: Vec::new(),
            cookie_secure: true,
        };
        assert!(options.secure_cookie(None, &HeaderMap::new()));
    }
}
