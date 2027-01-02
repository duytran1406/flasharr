//! Pure adapters for explicitly supplied public JSON responses. No discovery or IO.
mod kkphim;
mod nguonc;
mod ophim;
mod vidrock;

use serde_json::Value;

/// No TMDB route is assumed without an independently documented API contract.
pub fn endpoint(_preset: &str, _tmdb: u64, _series: bool) -> Option<String> {
    None
}

/// Unsupported schemas, embed links and ambiguous episode selections fail closed.
pub fn map(
    preset: &str,
    body: &Value,
    season: Option<u32>,
    episode: Option<u32>,
) -> Vec<(String, String)> {
    let mut streams = match preset {
        "generic" => generic(body, season, episode),
        "vidrock" => vidrock::map(body, season, episode),
        "ophim" => ophim::map(body, season, episode),
        "kkphim" => kkphim::map(body, season, episode),
        "nguonc" => nguonc::map(body, season, episode),
        _ => Vec::new(),
    };
    let mut seen = std::collections::HashSet::new();
    streams.retain(|(url, _)| seen.insert(url.clone()));
    streams
}

fn number(value: &Value) -> Option<u32> {
    value
        .as_u64()
        .and_then(|n| u32::try_from(n).ok())
        .or_else(|| {
            value.as_str().and_then(|s| {
                s.trim()
                    .strip_prefix("tap-")
                    .unwrap_or(s.trim())
                    .parse()
                    .ok()
            })
        })
}

fn selected(item: &Value, parent: &Value, season: Option<u32>, episode: Option<u32>) -> bool {
    let actual_season = item
        .get("season")
        .or_else(|| parent.get("season"))
        .and_then(number);
    let actual_episode = ["episode", "slug", "name"]
        .into_iter()
        .filter_map(|key| item.get(key).and_then(number))
        .next();
    season.is_none_or(|n| actual_season == Some(n))
        && episode.is_none_or(|n| actual_episode == Some(n))
}

fn generic(body: &Value, season: Option<u32>, episode: Option<u32>) -> Vec<(String, String)> {
    let Some(streams) = body.get("streams").and_then(Value::as_array) else {
        return Vec::new();
    };
    streams
        .iter()
        .filter(|item| selected(item, body, season, episode))
        .filter_map(|item| {
            let url = item.get("url").and_then(|value| stream_url(value, true))?;
            Some((url, label(item, "Stream")))
        })
        .collect()
}

fn hls(value: &Value) -> Option<String> {
    stream_url(value, false)
}

fn stream_url(value: &Value, allow_mp4: bool) -> Option<String> {
    let raw = value.as_str()?;
    let url = reqwest::Url::parse(raw).ok()?;
    // Guard every URL again at the network boundary; parsing is not SSRF protection.
    if !matches!(url.scheme(), "http" | "https")
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.fragment().is_some()
        || !(url.path().to_ascii_lowercase().ends_with(".m3u8")
            || (allow_mp4
                && url.scheme() == "https"
                && url.path().to_ascii_lowercase().ends_with(".mp4")))
    {
        return None;
    }
    Some(url.to_string())
}

fn label(item: &Value, fallback: &str) -> String {
    ["quality", "label", "name"]
        .into_iter()
        .filter_map(|key| item.get(key).and_then(Value::as_str))
        .find(|s| !s.trim().is_empty())
        .unwrap_or(fallback)
        .chars()
        .take(160)
        .collect()
}

fn servers(
    body: &Value,
    rows_key: &str,
    url_key: &str,
    season: Option<u32>,
    episode: Option<u32>,
) -> Vec<(String, String)> {
    let mut result = Vec::new();
    let Some(servers) = body.get("episodes").and_then(Value::as_array) else {
        return result;
    };
    for server in servers {
        let Some(rows) = server.get(rows_key).and_then(Value::as_array) else {
            continue;
        };
        let inherited = server.get("season").map_or(body, |_| server);
        let server_label = server
            .get("server_name")
            .and_then(Value::as_str)
            .unwrap_or("HLS");
        for row in rows {
            if selected(row, inherited, season, episode) {
                if let Some(url) = row.get(url_key).and_then(hls) {
                    result.push((url, label(row, server_label)));
                }
            }
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn generic_configured_json_uses_explicit_streams() {
        let body = json!({"streams":[{"url":"https://example.test/public.m3u8","label":"Public"}]});
        assert_eq!(
            map("generic", &body, None, None),
            vec![("https://example.test/public.m3u8".into(), "Public".into())]
        );
    }

    #[test]
    fn generic_accepts_https_mp4_only() {
        let body = json!({"streams":[
            {"url":"https://example.test/public.mp4","label":"Public"},
            {"url":"http://example.test/insecure.mp4"},
            {"url":"https://example.test/embed"}
        ]});
        assert_eq!(map("generic", &body, None, None).len(), 1);
        assert!(map("vidrock", &body, None, None).is_empty());
    }

    #[test]
    fn unsupported_routes_and_schemas_are_empty() {
        for preset in ["vidrock", "ophim", "kkphim", "nguonc", "unknown"] {
            assert!(endpoint(preset, 1, false).is_none());
            assert!(map(preset, &Value::Null, None, None).is_empty());
        }
    }

    #[test]
    fn accepts_only_explicit_http_hls_without_credentials() {
        for url in [
            "//example.test/a.m3u8",
            "file:///a.m3u8",
            "https://u:p@example.test/a.m3u8",
            "https://example.test/embed/1",
            "https://example.test/a.m3u8#fragment",
        ] {
            assert!(hls(&json!(url)).is_none());
        }
        assert!(hls(&json!("https://example.test/A.M3U8?token=synthetic")).is_some());
    }

    #[test]
    fn rejects_ambiguous_seasons_and_deduplicates_urls() {
        let body = json!({"streams":[
            {"url":"https://example.test/a.m3u8","episode":2},
            {"url":"https://example.test/a.m3u8","episode":2}
        ]});
        assert_eq!(map("vidrock", &body, None, Some(2)).len(), 1);
        assert!(map("vidrock", &body, Some(1), Some(2)).is_empty());
    }
}
