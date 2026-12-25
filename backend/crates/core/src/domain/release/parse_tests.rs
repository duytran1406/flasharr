//! Tests of [`smart_parse`], ported from `utils/smart_tokenizer.rs:1000-1143`
//! with the same assertions. The `println!` diagnostics are dropped: output
//! is not an assertion, and the domain does not print.

use super::*;

#[test]
fn peppa_season_dot_episode_format() {
    let r = smart_parse("Peppa.Pig.Season.5.E12.1080p.WEB-DL.mkv");
    assert_eq!(r.season, Some(5));
    assert_eq!(r.episode, Some(12));
}

#[test]
fn scarlet_heart_samples() {
    // Standard S01E01 format
    let r = smart_parse("Bộ Bộ Kinh Tâm - S01E17 - CH Bo Bo Kinh Tam 17.mkv");
    assert_eq!(r.season, Some(1));
    assert_eq!(r.episode, Some(17));

    // [Group] prefix with trailing episode
    let r = smart_parse("[Phim Media] Bo Bo Kinh Tam 01.mkv");
    assert_eq!(r.episode, Some(1));
    assert!(r.release_group.is_some());

    // Leading episode number with 4K
    let r = smart_parse("01_Bo Bo kinh Tam_4K_Long tieng.mp4");
    assert_eq!(r.episode, Some(1));
    assert_eq!(r.resolution, Some("4k".to_string()));
    assert!(r.viet_dub);

    // Trailing episode with resolution
    let r = smart_parse("Bo Bo Kinh Tam_33_720P.mkv");
    assert_eq!(r.episode, Some(33));
    assert_eq!(r.resolution, Some("720p".to_string()));
}

#[test]
fn doraemon_samples() {
    // Complex Doraemon movie
    let r = smart_parse(
        "Doraemon.Movie.44.Nobitas.Art.World.Tales.2025.ViE.DUB.1080p.BDRip.HEVC.10bit.AAC.2.0-JadViE.mkv",
    );
    assert_eq!(r.year, Some(2025));
    assert_eq!(r.resolution, Some("1080p".to_string()));
    assert_eq!(r.source, Some("bdrip".to_string()));
    assert_eq!(r.video_codec, Some("hevc".to_string()));

    // [Group] prefix with year
    let r = smart_parse(
        "[J-Zone].Doraemon.Movie.2010.Nobita.Great.Battle.Of.The.Mermaid.King.KITES.VN.mkv",
    );
    assert_eq!(r.year, Some(2010));
    assert!(r.release_group.is_some());

    // Vietnamese with mixed language
    let r = smart_parse(
        "Doraemon Movie 43- Nobita Và Bản Giao Hưởng Địa Cầu 1080p BluRay REMUX Lồng tiếng_Vietsub.mkv",
    );
    assert_eq!(r.resolution, Some("1080p".to_string()));
    assert_eq!(r.source, Some("remux".to_string()));
    assert!(r.viet_dub);
    assert!(r.viet_sub);

    // Parentheses group
    let r = smart_parse(
        "(Vietsub) Doraemon The Movie 2023 - Nobitas Sky Utopia (1920x1080 BDRip)-KM.mkv",
    );
    assert_eq!(r.year, Some(2023));
    assert!(r.viet_sub);
}

#[test]
fn numeric_titles() {
    // Vietnamese movie with number in title
    let r = smart_parse("Phim.Viet.Nam.Cot.Moc.23.2011.1080p.m2ts");
    assert_eq!(r.title, "Phim Viet Nam Cot Moc 23");
    assert_eq!(r.year, Some(2011));

    // English movie with number in title
    let r = smart_parse("District.9.2009.1080p.Bluray.x264.mkv");
    assert_eq!(r.title, "District 9");
    assert_eq!(r.year, Some(2009));

    // Part/Vol keywords
    let r = smart_parse("Harry.Potter.And.The.Deathly.Hallows.Part.2.2011.1080p.mkv");
    assert!(r.title.contains("Part 2"));
}

#[test]
fn user_reported_issues() {
    // Issue 1: Bride of the Covenant (Fshare 2025, TMDB 2024/2025)
    let r = smart_parse("Bride.of.the.Covenant.2025.1080p.WEB-DL.AAC2.0.H.264-HETTIEN.mkv");
    assert_eq!(r.title, "Bride of the Covenant");
    assert_eq!(r.year, Some(2025));

    // Issue 2: Gia Sư Nữ Quái (Space in title, Vietnamese)
    let r = smart_parse("Gia Sư Nữ Quái 2012 1080p WEB-DL H.264 AAC2.0-3cTWeB.mkv");
    assert_eq!(r.title, "Gia Sư Nữ Quái");
    assert_eq!(r.year, Some(2012));

    // Issue 3: Avatar Fire and Ash (WEBSCREENER keyword)
    let r = smart_parse("Avatar.Fire.and.Ash.2025.2160p.WEBSCREENER.H.265.Dual YG (Vietsub).mkv");
    assert_eq!(r.title, "Avatar Fire and Ash");
    assert_eq!(r.year, Some(2025));

    // Issue 4: Làm Giàu Với Ma (Long title/subtitle)
    let r =
        smart_parse("Làm.Giàu.Với.Ma.-.Cuộc.Chiến.Hột.Xoàn.2025.1080p.WEB-DL.DDP5.1.H.264-HBO.mkv");
    assert!(r.title.contains("Làm Giàu Với Ma"));
    assert_eq!(r.year, Some(2025));

    // Issue 5: 28 Years Later (Standalone number followed by time descriptions)
    let r = smart_parse(
        "(Sub Viet AI) 28.Years.Later.The.Bone.Temple.2026.2160p.iT.WEB-DL.DDP5.1.Atmos.DV.HDR10.H.265-WADU.mkv",
    );
    assert_eq!(r.title, "28 Years Later The Bone Temple");
    assert_eq!(r.year, Some(2026));
}

// B-SRCH-19 (spec rule 42, FIX): badges come from the parser's own
// `dolby_vision` / `hdr` flags, not from substring matches over the whole
// filename. `Movie.DVDRip` must not get a Dolby Vision badge.
#[test]
fn dvdrip_has_no_dolby_vision_badge() {
    let r = smart_parse("Movie.DVDRip.2000.mkv");
    assert!(!r.dolby_vision, "DVDRip must not set dolby_vision");
    assert!(!r.hdr);
}

#[test]
fn spidey_season_packs_with_spaced_audio_channels_stay_season_packs() {
    let s1 = smart_parse(
        "Marvels Spidey And His Amazing Friends S01 1080p HULU WEBRip DDP5 1 x264-LAZY",
    );
    assert_eq!(s1.season, Some(1));
    assert_eq!(s1.episode, None);

    let s2 = smart_parse(
        "Marvels Spidey And His Amazing Friends S02 720p HULU WEBRip DDP5 1 x264-LAZY",
    );
    assert_eq!(s2.season, Some(2));
    assert_eq!(s2.episode, None);
}

#[test]
fn multi_episode_tokens_and_spaced_h264_parse_without_corruption() {
    let e41_42 = smart_parse(
        "Marvels Spidey And His Amazing Friends S03E41E42 1080p HULU WEB-DL DDP5 1 H",
    );
    assert_eq!(e41_42.season, Some(3));
    assert_eq!(e41_42.episode, Some(41));

    let e07_08 = smart_parse(
        "Marvels Spidey And His Amazing Friends S05E07E08 720p WEB H 264-JFF",
    );
    assert_eq!(e07_08.season, Some(5));
    assert_eq!(e07_08.episode, Some(7));
    assert_eq!(e07_08.video_codec, Some("h264".to_string()));
}
