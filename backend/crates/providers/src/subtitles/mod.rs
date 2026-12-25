//! Built-in Bazarr-lite subtitle provider adapters (`vi` & `en` primary):
//! OpenSubtitles REST API v1, Subdl v1 JSON + ZIP, zero-API-key Podnapisi XML + ZIP,
//! and self-hosted Bazarr REST API integration.
//!
//! Each plugin attaches an `Arc<SubtitleAdapter>` into `PluginInstance::extensions`
//! under [`EXTENSION_KEY`] (`"subtitle_provider"`) so the composition root / bridge
//! exposes all configured subtitle providers uniformly.

pub mod archive;
pub mod bazarr;
pub mod descriptors;
pub mod models;
pub mod opensubtitles;
pub mod podnapisi;
pub mod port_bridge;
pub mod subdl;

pub use archive::{extract_subtitle, extract_subtitle_with_limit};
pub use bazarr::BazarrClient;
pub use descriptors::{
    bazarr_descriptor, descriptors, opensubtitles_descriptor, podnapisi_descriptor,
    subdl_descriptor, subtitle_adapter_from_instance, SubtitleAdapter,
};
pub use models::{
    EpisodeTag, SubtitleCandidate, SubtitlePayload, SubtitleQuery, EXTENSION_KEY,
    MAX_SUBTITLE_BYTES, USER_AGENT,
};
pub use opensubtitles::OpenSubtitlesClient;
pub use podnapisi::PodnapisiClient;
pub use port_bridge::subtitle_provider_from_instance;
pub use subdl::SubdlClient;
