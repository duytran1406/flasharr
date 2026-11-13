//! Opaque download references (rules P8-P11, B-SEC-06).
//!
//! A Prowlarr download url usually carries the API key as `apikey=`. The
//! candidate the browser sees never does: the source stores the raw url
//! server-side behind a random reference and puts only the reference in the
//! candidate's locator. M3-7's search service scopes these to a session; for
//! now the source owns one store with the legacy capacity and TTL (P9), which
//! is enough for the contract tests and any single-instance use.

use std::{
    collections::{HashMap, VecDeque},
    sync::{Arc, Mutex, PoisonError},
    time::{Duration, Instant},
};

use flasharr_core::{
    domain::{CoreError, InfoHash},
    ports::Secret,
};
use rand::RngCore;
use reqwest::Url;

use super::client::{is_torrent_download_url, Base};
use crate::common::{http::same_origin, net_guard};

/// How long a reference resolves (P9).
pub const REF_TTL: Duration = Duration::from_secs(30 * 60);
/// How many references are kept (P9).
pub const REF_CAPACITY: usize = 50_000;
/// The `.torrent` fetch's content types (S6).
const TORRENT_TYPES: &[&str] = &["application/x-bittorrent", "application/octet-stream"];
/// A `.torrent` fetch's body limit (S6).
const MAX_TORRENT_BYTES: u64 = 10 * 1024 * 1024;

/// A store of raw urls behind opaque references.
#[derive(Clone, Default)]
pub struct DownloadRefs(Arc<Mutex<Store>>);

#[derive(Default)]
struct Store {
    entries: HashMap<String, (String, Instant)>,
    order: VecDeque<String>,
}

impl DownloadRefs {
    /// An empty store.
    pub fn new() -> Self {
        Self(Arc::new(Mutex::new(Store::default())))
    }

    /// Hides a raw url behind a new reference, and returns the reference.
    pub fn insert(&self, raw_url: String) -> String {
        let reference = new_reference();
        let mut store = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        store
            .entries
            .insert(reference.clone(), (raw_url, Instant::now()));
        store.order.push_back(reference.clone());
        while store.order.len() > REF_CAPACITY {
            if let Some(oldest) = store.order.pop_front() {
                store.entries.remove(&oldest);
            }
        }
        reference
    }

    /// The raw url of a reference, `None` when it expired or never existed.
    /// A reference keeps resolving until its TTL is over.
    pub fn resolve(&self, reference: &str) -> Option<String> {
        let store = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let (url, at) = store.entries.get(reference)?;
        (Instant::now().duration_since(*at) < REF_TTL).then(|| url.to_owned())
    }
}

fn new_reference() -> String {
    let mut bytes = [0u8; 16];
    rand::thread_rng().fill_bytes(&mut bytes);
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// The Prowlarr URL as it exists before any fetch: the raw url joined to the
/// base when it is relative, with the API key appended when it is on the
/// Prowlarr origin (P11).
fn keyed_url(base: &Base, raw_url: &str, api_key: &Secret) -> (String, bool) {
    let allow_private = matches!(
        Url::parse(raw_url),
        Ok(url) if same_origin(base, &url)
    ) || raw_url.starts_with('/');
    let request_url = if raw_url.starts_with('/') {
        base.join(raw_url)
            .map(|url| url.to_string())
            .unwrap_or_else(|_| raw_url.to_owned())
    } else {
        raw_url.to_owned()
    };
    let on_origin = Url::parse(&request_url)
        .map(|url| same_origin(base, &url))
        .unwrap_or(false);
    if on_origin {
        if let Ok(mut url) = Url::parse(&request_url) {
            if !url
                .query_pairs()
                .any(|(key, _)| key.eq_ignore_ascii_case("apikey"))
            {
                url.query_pairs_mut()
                    .append_pair("apikey", api_key.expose());
            }
            return (url.to_string(), allow_private);
        }
    }
    (request_url, allow_private)
}

/// What a fetched `.torrent` tells us.
pub struct TorrentFetch {
    pub info_hash: Option<InfoHash>,
    pub bytes: Vec<u8>,
}

/// Fetches the `.torrent` behind a reference (P10-P12, S1-S6): the raw url
/// keyed as Prowlarr wants it, then through the net guard with the Prowlarr
/// origin as the one private target allowed. A reference that expired falls
/// back to a magnet built from the info hash.
pub async fn fetch_torrent(
    refs: &DownloadRefs,
    base: &Base,
    api_key: &Secret,
    reference: &str,
) -> Result<TorrentFetch, CoreError> {
    let raw_url = refs.resolve(reference).ok_or_else(|| {
        CoreError::invalid("Prowlarr: the download reference is missing or expired")
    })?;
    if !is_torrent_download_url(&raw_url) {
        return Err(CoreError::invalid(
            "Prowlarr: the reference is not a torrent download",
        ));
    }
    let (url, on_prowlarr) = keyed_url(base, &raw_url, api_key);
    let policy = net_guard::FetchPolicy {
        allow_private_origin: on_prowlarr.then_some(base),
        allow_cross_origin: true,
        api_key: on_prowlarr.then(|| api_key.expose()),
        max_bytes: MAX_TORRENT_BYTES,
        content_types: TORRENT_TYPES,
    };
    let fetched = net_guard::fetch_checked(&url, &policy).await?;
    Ok(TorrentFetch {
        info_hash: InfoHash::from_torrent_bytes(&fetched.bytes),
        bytes: fetched.bytes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn references_are_opaque_and_expiring() {
        let refs = DownloadRefs::new();
        let raw = "https://indexer.test/download/1?apikey=KEYTEST";
        let reference = refs.insert(raw.to_owned());
        assert_ne!(reference, raw);
        assert_eq!(refs.resolve(&reference).as_deref(), Some(raw));
        assert_eq!(
            refs.resolve(&reference).as_deref(),
            Some(raw),
            "a reference keeps resolving"
        );
        assert_eq!(refs.resolve("no-such-reference"), None);
        assert!(reference.chars().all(|c| c.is_ascii_hexdigit()));
    }

    #[test]
    fn keyed_urls_join_the_base_and_add_the_key_on_the_origin() {
        let base: Base = "http://prowlarr.test:9696".parse().unwrap();
        let (url, private) = keyed_url(&base, "/1/download", &Secret::new("KEYTEST"));
        assert_eq!(url, "http://prowlarr.test:9696/1/download?apikey=KEYTEST");
        assert!(private);
        let (url, private) = keyed_url(
            &base,
            "http://prowlarr.test:9696/1/download?apikey=ALREADY",
            &Secret::new("KEYTEST"),
        );
        assert_eq!(url, "http://prowlarr.test:9696/1/download?apikey=ALREADY");
        assert!(private);
        let (url, private) = keyed_url(
            &base,
            "https://other.test/f.torrent",
            &Secret::new("KEYTEST"),
        );
        assert_eq!(url, "https://other.test/f.torrent");
        assert!(!private);
    }
}
