//! Pure mapping of documented YouTube Data API v3 resources.
use flasharr_core::domain::{CoreError, youtube::YouTubeItem};
use serde_json::Value;

pub fn items(body: &Value) -> Result<Vec<YouTubeItem>, CoreError> {
    body.get("items")
        .and_then(Value::as_array)
        .ok_or_else(|| CoreError::unavailable("YouTube returned malformed metadata"))?
        .iter()
        .map(item)
        .collect()
}

fn text(value: &Value, key: &str) -> String {
    value
        .get(key)
        .and_then(Value::as_str)
        .map(String::from)
        .unwrap_or_default()
}

fn count(value: &Value) -> Option<u64> {
    value.as_u64().or_else(|| value.as_str()?.parse().ok())
}

pub fn item(value: &Value) -> Result<YouTubeItem, CoreError> {
    let snippet = value
        .get("snippet")
        .filter(|v| v.is_object())
        .ok_or_else(|| CoreError::unavailable("YouTube metadata missing snippet"))?;
    let resource_kind = value["kind"].as_str().unwrap_or_default();
    let id_value = &value["id"];
    let (kind, id) = if let Some(id) = id_value.as_str() {
        (
            resource_kind.strip_prefix("youtube#").unwrap_or_default(),
            id,
        )
    } else {
        ["video", "channel", "playlist"]
            .into_iter()
            .find_map(|kind| {
                id_value
                    .get(format!("{kind}Id"))
                    .and_then(Value::as_str)
                    .map(|id| (kind, id))
            })
            .ok_or_else(|| CoreError::unavailable("YouTube metadata missing resource ID"))?
    };
    if !matches!(kind, "video" | "channel" | "playlist") || id.is_empty() {
        return Err(CoreError::unavailable(
            "YouTube returned unsupported resource metadata",
        ));
    }
    let live = snippet
        .get("liveBroadcastContent")
        .and_then(Value::as_str)
        .map(|state| state == "live" || state == "upcoming");
    let thumbnails = snippet["thumbnails"]
        .as_object()
        .into_iter()
        .flat_map(|m| m.values())
        .filter_map(|v| v["url"].as_str())
        .filter(|url| url.starts_with("https://"))
        .map(String::from)
        .collect();
    Ok(YouTubeItem {
        id: id.to_owned(),
        kind: kind.to_owned(),
        title: text(snippet, "title"),
        channel_id: if kind == "channel" {
            id.to_owned()
        } else {
            text(snippet, "channelId")
        },
        channel_name: if kind == "channel" {
            text(snippet, "title")
        } else {
            text(snippet, "channelTitle")
        },
        description: text(snippet, "description"),
        duration_secs: value["contentDetails"]["duration"]
            .as_str()
            .and_then(duration),
        view_count: count(&value["statistics"]["viewCount"]),
        // ponytail: Shorts cannot be established from documented metadata; do not guess from duration.
        is_short: None,
        is_live: live,
        published_at: snippet
            .get("publishedAt")
            .and_then(Value::as_str)
            .map(String::from),
        thumbnails,
    })
}

/// YouTube's documented day/time ISO-8601 durations; calendar units are not seconds.
fn duration(input: &str) -> Option<u64> {
    let mut chars = input.strip_prefix('P')?.chars().peekable();
    let (mut total, mut number, mut digits, mut time, mut rank, mut seen) =
        (0u64, 0u64, false, false, 0, false);
    while let Some(c) = chars.next() {
        if c == 'T' && !time && !digits && chars.peek().is_some() {
            time = true;
            continue;
        }
        if let Some(digit) = c.to_digit(10).filter(|_| c.is_ascii_digit()) {
            number = number.checked_mul(10)?.checked_add(u64::from(digit))?;
            digits = true;
            continue;
        }
        let (unit_rank, multiplier) = match (time, c) {
            (false, 'D') => (1, 86400),
            (true, 'H') => (2, 3600),
            (true, 'M') => (3, 60),
            (true, 'S') => (4, 1),
            _ => return None,
        };
        if !digits || unit_rank <= rank {
            return None;
        }
        total = total.checked_add(number.checked_mul(multiplier)?)?;
        (number, digits, rank, seen) = (0, false, unit_rank, true);
    }
    (seen && !digits).then_some(total)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn documented_duration_only() {
        assert_eq!(duration("P1DT2H3M4S"), Some(93784));
        assert_eq!(duration("PT0S"), Some(0));
        for bad in [
            "P",
            "PT",
            "PT1S2M",
            "P1M",
            "PT1.5S",
            "PT18446744073709551615H",
            "PT1HT",
        ] {
            assert_eq!(duration(bad), None);
        }
    }

    #[test]
    fn maps_video_details_without_inventing_shorts() -> Result<(), CoreError> {
        let mapped = item(&json!({"kind":"youtube#video","id":"fixture1234",
            "snippet":{"title":"Fixture","channelId":"channel","liveBroadcastContent":"none",
                "thumbnails":{"default":{"url":"https://example.test/a.jpg"}}},
            "contentDetails":{"duration":"PT2M3S"},"statistics":{"viewCount":"42"}}))?;
        assert_eq!(mapped.duration_secs, Some(123));
        assert_eq!(mapped.view_count, Some(42));
        assert_eq!(mapped.is_short, None);
        assert_eq!(mapped.is_live, Some(false));
        Ok(())
    }

    #[test]
    fn maps_search_kinds_and_rejects_bad_envelope() -> Result<(), CoreError> {
        for kind in ["video", "channel", "playlist"] {
            let body = json!({"items":[{"id":{format!("{kind}Id"):"fixture"},"snippet":{"title":"Test"}}]});
            let parsed = items(&body)?;
            assert_eq!(parsed[0].kind, kind);
        }
        assert!(items(&json!({})).is_err());
        assert!(items(&json!({"items":[{"id":"x"}]})).is_err());
        Ok(())
    }
}
