//! Targeted non-destructive Jellyfin (10.8–10.10+) and Emby (4.x) media-server
//! notification adapter (`KR3.4`).
//!
//! Delivers incremental filesystem change notifications (`POST /Library/Media/Updated`)
//! and targeted item refreshes (`POST /Items/{id}/Refresh?ReplaceAllMetadata=false`)
//! with boundary-safe `path_from -> path_to` container mount translation and
//! service-specific header authentication, falling back to `POST /Library/Refresh`
//! only if `/Library/Media/Updated` returns HTTP `404`.

pub mod client;
pub mod descriptor;
pub mod path_map;

pub use client::{
    JellyfinEmbyClient, MediaServerKind, MediaServerSystemInfo, MediaServerUpdate, MediaUpdateKind,
    NotifyOutcome, WireMediaUpdateEntry, WireMediaUpdatedRequest, EMBY_TOKEN_HEADER,
    MAX_RESPONSE_BYTES,
};
pub use descriptor::{
    descriptors, emby, extract_notifier, jellyfin, registered_notifiers, MediaServerFactory,
    MediaServerHealth, EMBY_PLUGIN, EXTENSION_KEY, JELLYFIN_PLUGIN,
};
pub use path_map::{parent_media_folder, PathMapper};

#[cfg(test)]
mod tests;
