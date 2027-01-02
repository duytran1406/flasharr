//! Offline YouTube contracts: embed playback only, never a downloadable stream.
use flasharr_core::{
    app::acquisition::stream_only_guard::ensure_downloadable,
    domain::{
        CoreError, ErrorClass,
        locator::{Locator, SensitiveUrl, StreamFormat},
    },
};
use flasharr_providers::youtube::materialize::playback;

#[test]
fn synthetic_video_id_materializes_only_an_official_embed() -> Result<(), CoreError> {
    let result = playback("AbC012_-xyz")?;
    assert_eq!(result.video_id, "AbC012_-xyz");
    assert_eq!(
        result.embed_url,
        "https://www.youtube.com/embed/AbC012_-xyz"
    );
    assert!(!result.embed_url.contains('?'));
    Ok(())
}

#[test]
fn playback_rejects_urls_parameters_and_invalid_ids() {
    for id in [
        "",
        "short",
        "AbC012_-xyz0",
        " AbC012_-xyz",
        "AbC012_-xyz\n",
        "AbC012_-xyé",
        "AbC012_-xy?",
        "AbC012_-xy/",
        "https://youtu.be/AbC012_-xyz",
        "AbC012_-xyz?x=1",
    ] {
        assert!(
            matches!(playback(id), Err(ref error) if error.class() == &ErrorClass::Invalid),
            "invalid ID accepted"
        );
    }
}

fn stream(url: &str, source_id: Option<&str>) -> Locator {
    Locator::Stream {
        url: SensitiveUrl::new(url),
        format: StreamFormat::Unknown,
        is_hls: false,
        is_dash: false,
        required_headers: Vec::new(),
        ip_bound: false,
        source_id: source_id.map(str::to_owned),
        stream_label: Some("ordinary movie".to_owned()),
    }
}

#[test]
fn youtube_streams_cannot_be_mislabelled_as_downloadable() {
    for url in [
        "https://www.youtube.com/embed/AbC012_-xyz",
        "https://youtube.com/watch?v=AbC012_-xyz",
        "https://youtu.be/AbC012_-xyz",
        "https://www.youtube-nocookie.com/embed/AbC012_-xyz",
    ] {
        for source in [None, Some("ordinary-source")] {
            assert!(matches!(ensure_downloadable(&stream(url, source)),
                Err(ref error) if error.class() == &ErrorClass::Permanent));
        }
    }
    assert!(
        ensure_downloadable(&stream("https://media.example/video.mp4", Some("youtube"))).is_err()
    );
}

#[test]
fn unrelated_public_stream_is_not_rejected() {
    assert!(
        ensure_downloadable(&stream(
            "https://media.example/video.mp4",
            Some("web-stream")
        ))
        .is_ok()
    );
}
