//! Where a release can be fetched from.

use std::fmt;

use serde::{Deserialize, Serialize};
use sha1::{Digest, Sha1};

use super::{ids::ProviderId, info_hash::InfoHash};

/// A URL that may carry a credential (an indexer key, a share token).
///
/// `Debug` and `Display` show only the scheme and host, so it is safe in logs and
/// error messages. Adapters call [`SensitiveUrl::expose`] to use the full value.
#[derive(Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct SensitiveUrl(String);

impl SensitiveUrl {
    /// Wraps a URL.
    pub fn new(url: impl Into<String>) -> Self {
        Self(url.into())
    }

    /// The full URL, credentials included. Do not log it.
    pub fn expose(&self) -> &str {
        &self.0
    }

    /// Scheme and host only, for logs and messages.
    pub fn redacted(&self) -> String {
        let Some((scheme, rest)) = self.0.split_once("://") else {
            return "<url>".to_owned();
        };
        // Only a real scheme counts. A magnet has no "://" of its own, but its
        // tracker parameters can, and must not be mistaken for one.
        let valid_scheme = scheme
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic())
            && scheme
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'));
        if !valid_scheme {
            return "<url>".to_owned();
        }
        let host_part = rest.split(['/', '?', '#']).next().unwrap_or("");
        let host = host_part.rsplit('@').next().unwrap_or("");
        format!("{scheme}://{host}/…")
    }
}

impl fmt::Debug for SensitiveUrl {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "SensitiveUrl({})", self.redacted())
    }
}

impl fmt::Display for SensitiveUrl {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.redacted())
    }
}

/// How a torrent is obtained.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TorrentSource {
    /// A magnet URI.
    Magnet { uri: SensitiveUrl },
    /// A URL that serves a .torrent file or redirects to a magnet (for example an indexer link).
    TorrentUrl { url: SensitiveUrl },
}

/// Where a candidate is fetched from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Locator {
    /// One file on a file host.
    HostedFile { url: SensitiveUrl },
    /// A folder on a file host; the user picks files from it.
    HostedFolder { url: SensitiveUrl },
    /// A torrent. The hash is known up front for magnets and most indexer results.
    Torrent {
        info_hash: Option<InfoHash>,
        source: TorrentSource,
    },
    /// An item that already exists on a debrid service.
    DebridItem {
        provider: ProviderId,
        remote_id: String,
    },
}

impl Locator {
    /// The info hash, when this is a torrent whose hash is known.
    pub fn info_hash(&self) -> Option<&InfoHash> {
        match self {
            Self::Torrent { info_hash, .. } => info_hash.as_ref(),
            _ => None,
        }
    }

    /// The key used to recognise a second request for the same thing.
    ///
    /// A torrent with a known hash is keyed by the hash, whichever source offered
    /// it. Anything else is keyed by a SHA-1 of its location, so a stored key never
    /// contains a provider credential carried in a URL.
    pub fn dedupe_key(&self) -> String {
        let (kind, location) = match self {
            Self::Torrent {
                info_hash: Some(hash),
                ..
            } => return format!("btih:{hash}"),
            Self::HostedFile { url } => ("file", url.expose()),
            Self::HostedFolder { url } => ("folder", url.expose()),
            Self::Torrent {
                info_hash: None,
                source: TorrentSource::Magnet { uri },
            } => ("magnet", uri.expose()),
            Self::Torrent {
                info_hash: None,
                source: TorrentSource::TorrentUrl { url },
            } => ("torrent", url.expose()),
            Self::DebridItem {
                provider,
                remote_id,
            } => {
                return format!("debrid:{provider}:{remote_id}");
            }
        };
        let digest = Sha1::digest(location.trim().as_bytes());
        let hex: String = digest.iter().map(|byte| format!("{byte:02x}")).collect();
        format!("{kind}:{hex}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_and_display_hide_path_query_and_userinfo() {
        let url = SensitiveUrl::new("https://user:pw@indexer.example/api/dl?apikey=SECRET123&id=7");
        let shown = format!("{url:?} {url}");
        assert!(!shown.contains("SECRET123"), "{shown}");
        assert!(!shown.contains("pw"), "{shown}");
        assert!(shown.contains("https://indexer.example/"), "{shown}");
        assert_eq!(
            url.expose(),
            "https://user:pw@indexer.example/api/dl?apikey=SECRET123&id=7"
        );
    }

    #[test]
    fn a_magnet_is_redacted_entirely() {
        let url = SensitiveUrl::new("magnet:?xt=urn:btih:abc&tr=http://tracker/announce?passkey=K");
        assert_eq!(url.redacted(), "<url>");
    }

    #[test]
    fn dedupe_keys_hide_urls_and_prefer_the_hash() {
        let secret_url = "https://indexer.example/dl?apikey=SECRET123&id=7";
        let by_url = Locator::Torrent {
            info_hash: None,
            source: TorrentSource::TorrentUrl {
                url: SensitiveUrl::new(secret_url),
            },
        };
        let key = by_url.dedupe_key();
        assert!(
            key.starts_with("torrent:") && !key.contains("SECRET123"),
            "{key}"
        );
        assert_eq!(key.len(), "torrent:".len() + 40);
        let hash = InfoHash::parse("6162636465666768696a6b6c6d6e6f7071727374").unwrap();
        let magnet = Locator::Torrent {
            info_hash: Some(hash.clone()),
            source: TorrentSource::Magnet {
                uri: SensitiveUrl::new("magnet:?xt=urn:btih:x"),
            },
        };
        let indexer = Locator::Torrent {
            info_hash: Some(hash),
            source: TorrentSource::TorrentUrl {
                url: SensitiveUrl::new(secret_url),
            },
        };
        assert_eq!(magnet.dedupe_key(), indexer.dedupe_key());
        let file = Locator::HostedFile {
            url: SensitiveUrl::new("https://host/file/A"),
        };
        let folder = Locator::HostedFolder {
            url: SensitiveUrl::new("https://host/file/A"),
        };
        assert_ne!(file.dedupe_key(), folder.dedupe_key());
    }

    #[test]
    fn locator_round_trips_and_exposes_the_hash() {
        let hash = InfoHash::parse("6162636465666768696a6b6c6d6e6f7071727374").unwrap();
        let locator = Locator::Torrent {
            info_hash: Some(hash.clone()),
            source: TorrentSource::Magnet {
                uri: SensitiveUrl::new("magnet:?xt=urn:btih:x"),
            },
        };
        let json = serde_json::to_value(&locator).unwrap();
        assert_eq!(json["kind"], "torrent");
        assert_eq!(json["source"]["kind"], "magnet");
        let back: Locator = serde_json::from_value(json).unwrap();
        assert_eq!(back.info_hash(), Some(&hash));
    }
}
