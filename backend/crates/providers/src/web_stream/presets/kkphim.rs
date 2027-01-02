//! Structural JSON adapter only; fixture coverage does not verify a live provider API.
use serde_json::Value;

pub(super) fn map(
    body: &Value,
    season: Option<u32>,
    episode: Option<u32>,
) -> Vec<(String, String)> {
    let body = body
        .get("data")
        .and_then(|data| data.get("item"))
        .unwrap_or(body);
    super::servers(body, "server_data", "link_m3u8", season, episode)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn synthetic_wrapped_movie_response() {
        let body = json!({"data":{"item":{"episodes":[{"server_data":[
            {"name":"Full","link_m3u8":"https://example.test/movie.m3u8"}
        ]}]}}});
        assert_eq!(map(&body, None, None).len(), 1);
        assert!(map(&body, None, Some(1)).is_empty());
    }
}
