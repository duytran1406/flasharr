//! Metadata and official embedded playback; never downloadable stream URLs.

use serde::{Deserialize, Serialize};

/// Public metadata returned by the documented YouTube Data API.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct YouTubeItem {
    pub id: String,
    pub kind: String,
    pub title: String,
    pub channel_id: String,
    pub channel_name: String,
    pub description: String,
    pub duration_secs: Option<u64>,
    pub view_count: Option<u64>,
    pub is_short: Option<bool>,
    pub is_live: Option<bool>,
    pub published_at: Option<String>,
    pub thumbnails: Vec<String>,
}

/// An official player URL, not a download locator.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct YouTubePlayback {
    pub video_id: String,
    pub embed_url: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn metadata_preserves_unknown_fields() -> Result<(), serde_json::Error> {
        let item: YouTubeItem = serde_json::from_value(serde_json::json!({
            "id": "fixture", "kind": "video", "title": "Synthetic",
            "channel_id": "channel", "channel_name": "Fixture", "description": "",
            "duration_secs": null, "view_count": null, "is_short": null,
            "is_live": null, "published_at": null, "thumbnails": []
        }))?;
        assert_eq!(item.duration_secs, None);
        assert_eq!(item.is_short, None);
        assert_eq!(
            serde_json::from_value::<YouTubeItem>(serde_json::to_value(&item)?)?,
            item
        );
        Ok(())
    }
}
