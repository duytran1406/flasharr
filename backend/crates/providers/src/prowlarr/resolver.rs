//! Grab-time hash resolution for Prowlarr download references (B-EMU-NEW-1).
//!
//! A Prowlarr search result often arrives without an info hash (Newznab-style
//! indexers give only a download url). The search path keeps it as a
//! `prowlarr-ref://<id>` locator and the Newznab emulation emits it as an
//! item carrying that reference instead of a hash.
//!
//! When the SABnzbd side receives the grab (the fake NZB has
//! `prowlarr_ref` as its source), it hands the reference here: this module
//! fetches the `.torrent` through the guarded path and reads the info hash
//! from its bytes, so the acquisition can be created with a real torrent
//! locator. One fetch per grab, no probe stampede.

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

/// A grab-time handle to one Prowlarr instance: its download reference
/// store plus its client (which carries the base URL and API key).
///
/// Cloning is cheap (both fields are `Arc`-wrapped inside). Handed to the
/// server's Newznab layer through the plugin registry's `extensions` map.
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
