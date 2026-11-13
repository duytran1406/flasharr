//! Tests of the shared quality tables.

use super::*;

fn attrs(source: Option<&str>, resolution: Option<&str>) -> QualityAttributes {
    QualityAttributes {
        source: source.map(str::to_owned),
        resolution: resolution.map(str::to_owned),
        ..QualityAttributes::default()
    }
}

#[test]
fn source_by_resolution_table_matches_rule_48() {
    assert_eq!(attrs(Some("remux"), Some("2160p")).quality_score(), 180);
    assert_eq!(attrs(Some("bluray"), Some("2160p")).quality_score(), 170);
    assert_eq!(attrs(Some("web-dl"), Some("2160p")).quality_score(), 160);
    assert_eq!(attrs(Some("hdtv"), Some("2160p")).quality_score(), 150);
    assert_eq!(attrs(Some("remux"), Some("1080p")).quality_score(), 140);
    assert_eq!(attrs(Some("bdrip"), Some("1080p")).quality_score(), 130);
    assert_eq!(attrs(Some("webrip"), Some("1080p")).quality_score(), 120);
    assert_eq!(attrs(Some("hdtv"), Some("1080p")).quality_score(), 80);
    assert_eq!(attrs(Some("bluray"), Some("720p")).quality_score(), 110);
    assert_eq!(attrs(Some("web-dl"), Some("720p")).quality_score(), 100);
    assert_eq!(attrs(Some("hdtv"), Some("720p")).quality_score(), 70);
    assert_eq!(attrs(Some("bluray"), None).quality_score(), 50);
    assert_eq!(attrs(Some("dvd"), None).quality_score(), 40);
    assert_eq!(attrs(Some("web-dl"), None).quality_score(), 30);
    assert_eq!(attrs(Some("hdtv"), None).quality_score(), 20);
    assert_eq!(attrs(Some("ts"), None).quality_score(), 15);
    assert_eq!(attrs(Some("cam"), None).quality_score(), 10);
    // An unknown source counts as WEBRip (so 30 at SD); the 20 default is the
    // catch-all for unmatched combos, e.g. Remux at SD.
    assert_eq!(attrs(Some("remux"), None).quality_score(), 20);
    assert_eq!(attrs(None, None).quality_score(), 30);
    assert_eq!(
        attrs(Some("unknown-thing"), Some("1080p")).quality_score(),
        120
    );
}

#[test]
fn quality_name_uses_the_smart_parser_fallback() {
    assert_eq!(
        attrs(Some("web-dl"), Some("1080p")).quality_name(),
        "web-dl-1080p"
    );
    assert_eq!(
        attrs(Some("remux"), Some("2160p")).quality_name(),
        "Remux-2160p"
    );
    assert_eq!(attrs(Some("hdtv"), None).quality_name(), "hdtv-Unknown");
    assert_eq!(attrs(None, None).quality_name(), "Unknown");
}

#[test]
fn custom_format_score_adds_the_named_bonuses() {
    assert_eq!(attrs(None, None).custom_format_score(), 0);

    let mut dv = attrs(None, None);
    dv.dolby_vision = true;
    assert_eq!(dv.custom_format_score(), 50);

    let mut hdr = attrs(None, None);
    hdr.hdr = true;
    assert_eq!(hdr.custom_format_score(), 30);

    let mut dub = attrs(None, None);
    dub.viet_dub = true;
    assert_eq!(dub.custom_format_score(), 100);

    let mut sub = attrs(None, None);
    sub.viet_sub = true;
    assert_eq!(sub.custom_format_score(), 80);

    let mut hevc = attrs(None, None);
    hevc.video_codec = Some("hevc".to_owned());
    assert_eq!(hevc.custom_format_score(), 10);

    let mut atmos = attrs(None, None);
    atmos.audio_codec = Some("atmos".to_owned());
    assert_eq!(atmos.custom_format_score(), 15);

    let mut full = attrs(Some("bluray"), Some("2160p"));
    full.dolby_vision = true;
    full.viet_dub = true;
    full.video_codec = Some("x265".to_owned());
    full.audio_codec = Some("truehd".to_owned());
    assert_eq!(full.custom_format_score(), 50 + 100 + 10 + 12);
    assert_eq!(full.total_score(), 170 + full.custom_format_score());
}

#[test]
fn normalized_score_is_capped_at_one() {
    let mut everything = attrs(Some("remux"), Some("2160p"));
    everything.dolby_vision = true;
    everything.viet_dub = true;
    everything.video_codec = Some("hevc".to_owned());
    everything.audio_codec = Some("atmos".to_owned());
    assert!(everything.normalized_score() <= 1.0);
    // WEBRip×SD (30) with no custom score: 30/300.
    assert_eq!(attrs(None, None).normalized_score(), 0.1);
}

#[test]
fn resolution_and_source_enums_fold_the_spellings() {
    assert_eq!(
        attrs(None, Some("4K")).resolution_enum(),
        QualityResolution::Uhd
    );
    assert_eq!(
        attrs(None, Some("uhd")).resolution_enum(),
        QualityResolution::Uhd
    );
    assert_eq!(
        attrs(Some("webdl"), None).source_enum(),
        QualitySource::WebDl
    );
    assert_eq!(
        attrs(Some("WEB-DL"), None).source_enum(),
        QualitySource::WebDl
    );
    assert_eq!(attrs(Some("tc"), None).source_enum(), QualitySource::Ts);
    assert_eq!(
        attrs(Some("webscreener"), None).source_enum(),
        QualitySource::Ts
    );
}
