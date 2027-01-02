//! Pure mapping of explicit stream URLs. No extraction, decryption or IO.
use super::manifest::public_https;
use flasharr_core::domain::{
    CoreError,
    ids::SourceId,
    locator::{Locator, SensitiveUrl, StreamFormat, StreamHeader},
};
use flasharr_core::ports::search::RawCandidate;
use serde_json::Value;

pub struct Subtitle {
    pub url: SensitiveUrl,
    pub language: String,
}

pub struct MappedStream {
    pub candidate: RawCandidate,
    // ponytail: RawCandidate has no subtitle field; retained for future consumer API.
    pub subtitles: Vec<Subtitle>,
}

pub fn map(
    body: &Value,
    source: &SourceId,
    origin: &str,
    title: &str,
) -> Result<Vec<RawCandidate>, CoreError> {
    Ok(map_streams(body, source, origin, title)?
        .into_iter()
        .map(|item| item.candidate)
        .collect())
}

pub fn map_streams(
    body: &Value,
    source: &SourceId,
    origin: &str,
    title: &str,
) -> Result<Vec<MappedStream>, CoreError> {
    let streams = body
        .as_array()
        .or_else(|| body.get("streams").and_then(Value::as_array))
        .ok_or_else(|| CoreError::invalid("Nuvio: expected stream array"))?;
    if streams.len() > 200 {
        return Err(CoreError::invalid("Nuvio: too many streams"));
    }
    streams
        .iter()
        .map(|item| map_one(item, source, origin, title))
        .collect()
}

fn text(value: &Value, key: &str) -> String {
    value
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .chars()
        .filter(|c| !c.is_control())
        .take(200)
        .collect()
}

fn map_one(
    item: &Value,
    source: &SourceId,
    origin: &str,
    title: &str,
) -> Result<MappedStream, CoreError> {
    let raw = item
        .get("url")
        .and_then(Value::as_str)
        .ok_or_else(|| CoreError::invalid("Nuvio: stream URL required"))?;
    let url = public_https(raw)?;
    let path = url.path().to_ascii_lowercase();
    let declared = text(item, "format").to_ascii_lowercase();
    let extension = path.rsplit('.').next().unwrap_or_default();
    let format = match if declared.is_empty() {
        extension
    } else {
        declared.as_str()
    } {
        "m3u8" | "hls" => StreamFormat::Hls,
        "mpd" | "dash" => StreamFormat::Dash,
        "mp4" => StreamFormat::Mp4,
        "mkv" => StreamFormat::Mkv,
        _ => StreamFormat::Unknown,
    };
    let quality = item
        .get("quality")
        .map(|v| {
            v.as_str()
                .map(str::to_owned)
                .unwrap_or_else(|| v.to_string())
        })
        .unwrap_or_default();
    let label = [text(item, "name"), text(item, "title"), quality].join(" ");
    let label: String = label
        .chars()
        .filter(|c| !c.is_control())
        .take(400)
        .collect();
    let candidate = RawCandidate {
        name: format!(
            "{} {}",
            title.chars().take(200).collect::<String>(),
            label.trim()
        ),
        file_name: None,
        size_bytes: item.get("size").and_then(Value::as_u64),
        locator: Locator::Stream {
            url: SensitiveUrl::new(url.as_str()),
            is_hls: format == StreamFormat::Hls,
            is_dash: format == StreamFormat::Dash,
            format,
            required_headers: headers(item)?,
            ip_bound: item
                .get("ipBound")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            source_id: Some(source.to_string()),
            stream_label: Some(label.trim().to_owned()),
        },
        info_hash: None,
        seeders: None,
        origin_label: Some(origin.to_owned()),
        cache_hint: None,
        files: Vec::new(),
    };
    Ok(MappedStream {
        candidate,
        subtitles: subtitles(item)?,
    })
}

fn headers(item: &Value) -> Result<Vec<StreamHeader>, CoreError> {
    let Some(value) = item.get("headers") else {
        return Ok(Vec::new());
    };
    let values = value
        .as_object()
        .ok_or_else(|| CoreError::invalid("Nuvio: invalid headers"))?;
    if values.len() > 32 {
        return Err(CoreError::invalid("Nuvio: too many headers"));
    }
    values
        .iter()
        .map(|(name, value)| {
            let name = reqwest::header::HeaderName::from_bytes(name.as_bytes())
                .map_err(|_| CoreError::invalid("Nuvio: invalid header name"))?;
            let value = value
                .as_str()
                .filter(|v| v.len() <= 8192)
                .ok_or_else(|| CoreError::invalid("Nuvio: invalid header value"))?;
            reqwest::header::HeaderValue::from_str(value)
                .map_err(|_| CoreError::invalid("Nuvio: invalid header value"))?;
            if matches!(
                name.as_str(),
                "host"
                    | "connection"
                    | "content-length"
                    | "transfer-encoding"
                    | "upgrade"
                    | "te"
                    | "trailer"
                    | "proxy-authorization"
                    | "proxy-connection"
            ) {
                return Err(CoreError::invalid("Nuvio: forbidden transport header"));
            }
            Ok(StreamHeader {
                name: name.to_string(),
                value: value.to_owned(),
            })
        })
        .collect()
}

fn subtitles(item: &Value) -> Result<Vec<Subtitle>, CoreError> {
    let Some(value) = item.get("subtitles") else {
        return Ok(Vec::new());
    };
    let values = value
        .as_array()
        .ok_or_else(|| CoreError::invalid("Nuvio: invalid subtitles"))?;
    if values.len() > 100 {
        return Err(CoreError::invalid("Nuvio: too many subtitles"));
    }
    values
        .iter()
        .map(|value| {
            let raw = value
                .get("url")
                .and_then(Value::as_str)
                .ok_or_else(|| CoreError::invalid("Nuvio: subtitle URL required"))?;
            let url = public_https(raw)?;
            Ok(Subtitle {
                url: SensitiveUrl::new(url.as_str()),
                language: text(value, "language"),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn maps_metadata_without_fetching() -> Result<(), CoreError> {
        let id = SourceId::new("fixture")?;
        let result = map_streams(
            &json!([{"url":"https://example.com/movie.m3u8", "quality":"1080p", "headers":{"Referer":"https://example.com/"}, "subtitles":[{"url":"https://example.com/en.vtt", "language":"en"}]}]),
            &id,
            "Fixture",
            "Test",
        )?;
        assert_eq!(result.len(), 1);
        assert!(result[0].candidate.name.contains("1080p"));
        assert_eq!(result[0].subtitles[0].language, "en");
        assert!(
            matches!(&result[0].candidate.locator, Locator::Stream { is_hls: true, required_headers, .. } if required_headers.len() == 1)
        );
        Ok(())
    }
    #[test]
    fn rejects_private_streams_and_header_injection() -> Result<(), CoreError> {
        let id = SourceId::new("fixture")?;
        for item in [
            json!({"url":"https://127.0.0.1/a.m3u8"}),
            json!({"url":"https://example.com/a.m3u8", "headers":{"X-Test":"x\r\ny"}}),
            json!({"url":"https://example.com/a.m3u8", "headers":{"Host":"elsewhere.example"}}),
        ] {
            assert!(map(&json!([item]), &id, "Fixture", "Test").is_err());
        }
        Ok(())
    }
}
