//! Grab-time hash resolution for Prowlarr download references (B-EMU-NEW-1).
//!
//! A Prowlarr search result often arrives without an info hash (Newznab-style
//! indexers give only a download url). The search path keeps it as a
//! `prowlarr-ref://<id>` locator and the acquisition layer resolves that
//! opaque reference here before deduplication, planning, persistence, or
//! submitting to the download engine. One fetch per grab, no probe stampede.

use std::sync::Arc;

use flasharr_core::domain::{CoreError, InfoHash};

use super::{client::ProwlarrClient, download_ref::DownloadRefs};

/// What a grab gets back from resolving a Prowlarr reference.
pub struct ResolvedTorrent {
    pub info_hash: InfoHash,
    /// The raw `.torrent` bytes, so the caller can keep them for the client
    /// upload without a second fetch.
    pub bytes: Vec<u8>,
}

/// Resolution outcome for a `prowlarr-ref://<id>` download reference.
pub enum ResolvedProwlarrRef {
    /// Fetched `.torrent` metainfo bytes with extracted info hash.
    Torrent(ResolvedTorrent),
    /// The download URL redirected to (or already was) a `magnet:` URI.
    Magnet { info_hash: InfoHash, uri: String },
}

/// A grab-time handle to one Prowlarr instance: its download reference
/// store plus its client (which carries the base URL and API key).
///
/// Cloning is cheap (both fields are `Arc`-wrapped inside). Handed to the
/// server's acquisition layer through the plugin registry's `extensions` map.
#[derive(Clone)]
pub struct ProwlarrResolver {
    /// Identifier of the instance, for logs when more than one is configured.
    pub id: String,
    refs: DownloadRefs,
    client: Arc<ProwlarrClient>,
}

impl ProwlarrResolver {
    pub fn new(id: String, refs: DownloadRefs, client: ProwlarrClient) -> Self {
        Self {
            id,
            refs,
            client: Arc::new(client),
        }
    }

    /// Resolves `reference` into either a `magnet:` redirect URI (checked first
    /// because `fetch_checked` rejects `Location: magnet:` redirects) or raw
    /// `.torrent` bytes. Returns `Ok(None)` when expired or unknown.
    pub async fn resolve_ref(
        &self,
        reference: &str,
    ) -> Result<Option<ResolvedProwlarrRef>, CoreError> {
        if self.refs.resolve(reference).is_none() {
            return Ok(None);
        }
        if let Ok(Some(magnet)) = super::download_ref::peek_magnet(
            &self.refs,
            self.client.base(),
            self.client.api_key(),
            reference,
        )
        .await
        {
            return Ok(Some(ResolvedProwlarrRef::Magnet {
                info_hash: magnet.info_hash,
                uri: magnet.uri,
            }));
        }
        let fetched = super::download_ref::fetch_torrent(
            &self.refs,
            self.client.base(),
            self.client.api_key(),
            reference,
        )
        .await?;
        let Some(info_hash) = fetched.info_hash else {
            return Err(CoreError::invalid(
                "Prowlarr: the .torrent has no readable info dict",
            ));
        };
        Ok(Some(ResolvedProwlarrRef::Torrent(ResolvedTorrent {
            info_hash,
            bytes: fetched.bytes,
        })))
    }

    /// Fetches the `.torrent` behind `reference` and returns its info hash
    /// plus bytes. `None` when the reference expired or never existed.
    pub async fn resolve(&self, reference: &str) -> Result<Option<ResolvedTorrent>, CoreError> {
        if self.refs.resolve(reference).is_none() {
            return Ok(None);
        }
        let fetched = super::download_ref::fetch_torrent(
            &self.refs,
            self.client.base(),
            self.client.api_key(),
            reference,
        )
        .await?;
        let Some(info_hash) = fetched.info_hash else {
            return Err(CoreError::invalid(
                "Prowlarr: the .torrent has no readable info dict",
            ));
        };
        Ok(Some(ResolvedTorrent {
            info_hash,
            bytes: fetched.bytes,
        }))
    }
}

/// Key in `PluginInstance::extensions` that holds the `Arc<ProwlarrResolver>`.
pub const EXTENSION_KEY: &str = "prowlarr-resolver";

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use flasharr_core::ports::Secret;
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::TcpListener,
    };

    use super::*;

    async fn spawn_server(response: String) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            loop {
                let Ok((mut socket, _)) = listener.accept().await else {
                    break;
                };
                let resp = response.clone();
                tokio::spawn(async move {
                    let mut buf = [0u8; 1024];
                    let _ = socket.read(&mut buf).await;
                    let _ = socket.write_all(resp.as_bytes()).await;
                    let _ = socket.shutdown().await;
                });
            }
        });
        format!("http://{addr}")
    }

    #[tokio::test]
    async fn resolve_ref_returns_magnet_on_301_redirect() {
        let magnet = "magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567&dn=Spidey";
        let resp = format!(
            "HTTP/1.1 301 Moved Permanently\r\nLocation: {magnet}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
        );
        let base = spawn_server(resp).await;
        let client = ProwlarrClient::new(&base, Secret::new("KEYTEST")).unwrap();
        let refs = DownloadRefs::new();
        let token = refs.insert("/1/download?file=spidey".to_owned());
        let resolver = ProwlarrResolver::new("pw-1".to_owned(), refs, client);

        match resolver.resolve_ref(&token).await.unwrap() {
            Some(ResolvedProwlarrRef::Magnet { info_hash, uri }) => {
                assert_eq!(
                    info_hash.as_str(),
                    "0123456789abcdef0123456789abcdef01234567"
                );
                assert_eq!(uri, magnet);
            }
            Some(ResolvedProwlarrRef::Torrent(_)) => panic!("expected magnet redirect"),
            None => panic!("expected resolved ref"),
        }
    }

    #[tokio::test]
    async fn resolve_ref_fetches_torrent_bytes_when_no_magnet_redirect() {
        let body = b"d8:announce20:http://tracker/a.php4:infod6:lengthi12e4:name4:testee";
        let mut resp = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/x-bittorrent\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        )
        .into_bytes();
        resp.extend_from_slice(body);

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            loop {
                let Ok((mut socket, _)) = listener.accept().await else {
                    break;
                };
                let payload = resp.clone();
                tokio::spawn(async move {
                    let mut buf = [0u8; 1024];
                    let _ = socket.read(&mut buf).await;
                    let _ = socket.write_all(&payload).await;
                    let _ = socket.shutdown().await;
                });
            }
        });
        let base = format!("http://{addr}");
        let client = ProwlarrClient::new(&base, Secret::new("KEYTEST")).unwrap();
        let refs = DownloadRefs::new();
        let token = refs.insert("/1/download?file=spidey.torrent".to_owned());
        let resolver = ProwlarrResolver::new("pw-1".to_owned(), refs, client);

        match resolver.resolve_ref(&token).await.unwrap() {
            Some(ResolvedProwlarrRef::Torrent(torrent)) => {
                assert_eq!(torrent.bytes, body);
                assert_eq!(
                    torrent.info_hash,
                    InfoHash::from_torrent_bytes(body).unwrap()
                );
            }
            Some(ResolvedProwlarrRef::Magnet { .. }) => panic!("expected torrent bytes"),
            None => panic!("expected resolved ref"),
        }
    }
}
