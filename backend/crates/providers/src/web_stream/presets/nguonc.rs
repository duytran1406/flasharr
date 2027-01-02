//! Structural JSON adapter only; fixture coverage does not verify a live provider API.
use serde_json::Value;

pub(super) fn map(
    body: &Value,
    season: Option<u32>,
    episode: Option<u32>,
) -> Vec<(String, String)> {
    let body = body.get("movie").unwrap_or(body);
    super::servers(body, "items", "m3u8", season, episode)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn synthetic_movie_items() {
        let body = json!({"movie":{"season":1,"episodes":[{"items":[
            {"name":"01","m3u8":"https://example.test/e1.m3u8"},
            {"name":"02","embed":"https://example.test/embed/2"}
        ]}]}});
        assert_eq!(map(&body, Some(1), Some(1)).len(), 1);
        assert!(map(&body, Some(1), Some(2)).is_empty());
    }
}
