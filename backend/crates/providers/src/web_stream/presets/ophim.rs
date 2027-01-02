//! Structural JSON adapter only; fixture coverage does not verify a live provider API.
use serde_json::Value;

pub(super) fn map(
    body: &Value,
    season: Option<u32>,
    episode: Option<u32>,
) -> Vec<(String, String)> {
    super::servers(body, "server_data", "link_m3u8", season, episode)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn synthetic_server_episode_selection() {
        let body = json!({"season":1,"episodes":[{"server_name":"Public","server_data":[
            {"slug":"tap-2","link_m3u8":"https://example.test/e2.m3u8"},
            {"slug":"tap-3","link_embed":"https://example.test/embed/3"}
        ]}]});
        assert_eq!(map(&body, Some(1), Some(2)).len(), 1);
        assert!(map(&body, Some(1), Some(3)).is_empty());
        assert!(map(&body, Some(2), Some(2)).is_empty());
    }
}
