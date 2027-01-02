//! Reject stream-only sources before acquisition creation and resolution.

use crate::domain::{error::CoreError, locator::Locator};

/// Labels cannot turn an official player or YouTube CDN URL into a download.
/// Call for every acquisition entry point, including hosted-file locators.
pub fn ensure_downloadable(locator: &Locator) -> Result<(), CoreError> {
    let url = match locator {
        Locator::Stream {
            url,
            source_id,
            stream_label,
            ..
        } => {
            if source_id.iter().chain(stream_label.iter()).any(|value| {
                let value = value.to_ascii_lowercase();
                value.contains("youtube")
                    || value.contains("streamonlysource")
                    || value.contains("stream_only")
            }) {
                return Err(stream_only());
            }
            url
        }
        Locator::HostedFile { url } | Locator::HostedFolder { url } => url,
        _ => return Ok(()),
    };
    if youtube_host(url.expose())? {
        return Err(stream_only());
    }
    Ok(())
}

fn stream_only() -> CoreError {
    CoreError::permanent("StreamOnlySource: YouTube supports official embedded playback only")
}

fn youtube_host(url: &str) -> Result<bool, CoreError> {
    // ponytail: core has no URL dependency; reject ambiguous authorities rather
    // than duplicating browser URL normalization. Adapters validate full URLs.
    let authority = url
        .split_once("://")
        .map(|(_, rest)| rest)
        .or_else(|| url.strip_prefix("//"));
    let Some(authority) = authority else {
        return Err(CoreError::invalid("Download URL requires an authority"));
    };
    let authority = authority.split(['/', '?', '#']).next().unwrap_or_default();
    if !authority.is_ascii()
        || authority
            .chars()
            .any(|c| c.is_ascii_control() || c.is_ascii_whitespace() || matches!(c, '%' | '\\'))
    {
        return Err(CoreError::invalid("Ambiguous download URL authority"));
    }
    let host = authority.rsplit('@').next().unwrap_or_default();
    if host.starts_with('[') {
        return Ok(false);
    }
    let host = host
        .split(':')
        .next()
        .unwrap_or_default()
        .trim_end_matches('.')
        .to_ascii_lowercase();
    Ok([
        "youtube.com",
        "youtu.be",
        "youtube-nocookie.com",
        "googlevideo.com",
        "youtube.googleapis.com",
    ]
    .iter()
    .any(|domain| host == *domain || host.ends_with(&format!(".{domain}"))))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::locator::{SensitiveUrl, StreamFormat};

    fn stream(url: &str, source: &str, label: &str) -> Locator {
        Locator::Stream {
            url: SensitiveUrl::new(url),
            format: StreamFormat::Mp4,
            is_hls: false,
            is_dash: false,
            required_headers: vec![],
            ip_bound: false,
            source_id: Some(source.into()),
            stream_label: Some(label.into()),
        }
    }

    #[test]
    fn spoofed_labels_cannot_enable_youtube_downloads() {
        for url in [
            "https://www.youtube.com/watch?v=fixture",
            "https://youtu.be/fixture",
            "https://www.youtube-nocookie.com/embed/fixture",
            "https://r1.googlevideo.com/videoplayback",
            "https://YOUTUBE.COM.:443/embed/fixture",
            "https://user@youtube.com/embed/fixture",
            "//youtube.com/embed/fixture",
        ] {
            let result = ensure_downloadable(&stream(url, "web_stream", "downloadable MP4"));
            assert!(result.is_err(), "YouTube URL accepted");
            if let Err(error) = result {
                assert!(!error.is_retryable());
            }
        }
    }

    #[test]
    fn stream_only_markers_block_relabelled_urls() {
        for marker in [
            "YouTube",
            "youtube:instance",
            "StreamOnlySource",
            "stream_only",
        ] {
            assert!(
                ensure_downloadable(&stream("https://cdn.example/video.mp4", marker, "MP4"))
                    .is_err()
            );
            assert!(
                ensure_downloadable(&stream("https://cdn.example/video.mp4", "source", marker))
                    .is_err()
            );
        }
    }

    #[test]
    fn alternate_locator_and_ambiguous_authorities_are_blocked() {
        let hosted = Locator::HostedFile {
            url: SensitiveUrl::new("https://youtube.com/embed/fixture"),
        };
        assert!(ensure_downloadable(&hosted).is_err());
        for url in [
            "https:youtube.com/video",
            "https://%79outube.com/video",
            "https://ｙoutube.com/video",
            "https://example.com\\@youtube.com/video",
        ] {
            assert!(ensure_downloadable(&stream(url, "source", "MP4")).is_err());
        }
    }

    #[test]
    fn ordinary_downloads_and_host_boundaries_are_preserved() {
        for url in [
            "https://cdn.example/video.mp4",
            "https://notyoutube.com/file",
            "https://youtube.com.example/file",
            "https://[::1]/file",
        ] {
            assert!(ensure_downloadable(&stream(url, "source", "MP4")).is_ok());
        }
    }
}
