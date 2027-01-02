//! Structural JSON adapter only; fixture coverage does not verify a live provider API.
use serde_json::Value;

pub(super) fn map(
    body: &Value,
    season: Option<u32>,
    episode: Option<u32>,
) -> Vec<(String, String)> {
    let Some(streams) = body.get("streams").and_then(Value::as_array) else {
        return Vec::new();
    };
    streams
        .iter()
        .filter(|item| super::selected(item, body, season, episode))
        .filter_map(|item| {
            let url = item.get("url").and_then(super::hls)?;
            Some((url, super::label(item, "HLS")))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn synthetic_clear_hls_only() {
        let body = json!({"season":2,"streams":[
            {"url":"https://example.test/e3.m3u8","episode":3,"quality":"1080p"},
            {"url":"https://example.test/embed/3","episode":3},
            {"encrypted":"opaque","episode":3}
        ]});
        assert_eq!(
            map(&body, Some(2), Some(3)),
            vec![("https://example.test/e3.m3u8".into(), "1080p".into())]
        );
        assert!(map(&body, Some(2), Some(4)).is_empty());
    }
}
