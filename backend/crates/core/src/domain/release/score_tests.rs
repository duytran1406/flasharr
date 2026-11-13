//! Real-title regressions, ported from `utils/search_scoring_tests.rs`
//! (14 tests, same assertions) and `utils/unified_scorer.rs` (4 tests, the
//! year-weighting subset). The `println!` diagnostics are dropped: output is
//! not an assertion, and the domain does not print.

use super::*;

#[test]
fn success_scarlet_heart_vietnamese() {
    // SUCCESS: Bộ Bộ Kinh Tâm matched to Scarlet Heart (2011)
    let score = calculate_match_score(
        "Scarlet Heart",
        "Bộ.Bộ.Kinh.Tâm.2011.S01E01.1080p.mkv",
        Some(2011),
        Some(2011),
        &["Bộ Bộ Kinh Tâm".to_string()],
        true,
    );
    assert!(
        score >= 0.80,
        "Vietnamese alias match should score high: got {}",
        score
    );
}

#[test]
fn success_doraemon_collection() {
    // SUCCESS: Doraemon franchise matching
    let score = calculate_match_score(
        "Doraemon: Nobita's New Dinosaur",
        "Doraemon.Nobitas.New.Dinosaur.2020.1080p.BluRay.mkv",
        Some(2020),
        Some(2020),
        &[],
        false,
    );
    assert!(
        score >= 0.85,
        "Exact title+year match should score very high: got {}",
        score
    );
}

#[test]
fn failure_bride_of_covenant_year_mismatch() {
    // FAILURE: Bride.of.the.Covenant.2025 should match TMDB 2024/2025
    let score_2024 = calculate_match_score(
        "Bride of the Covenant",
        "Bride.of.the.Covenant.2025.1080p.WEB-DL.AAC2.0.H.264-HETTIEN.mkv",
        Some(2025),
        Some(2024),
        &[],
        false,
    );
    assert!(
        score_2024 >= 0.75,
        "Off-by-one year should still be valid: got {}",
        score_2024
    );
}

#[test]
fn failure_gia_su_nu_quai_spaces() {
    // FAILURE: "Gia Sư Nữ Quái 2012" - Vietnamese with spaces
    let score = calculate_match_score(
        "Gia Sư Nữ Quái",
        "Gia Sư Nữ Quái 2012 1080p WEB-DL H.264 AAC2.0-3cTWeB.mkv",
        Some(2012),
        Some(2012),
        &[],
        false,
    );
    assert!(
        score >= 0.80,
        "Exact Vietnamese title match should score high: got {}",
        score
    );
}

#[test]
fn failure_avatar_fire_and_ash_webscreener() {
    // FAILURE: Avatar.Fire.and.Ash.2025.WEBSCREENER
    let score = calculate_match_score(
        "Avatar Fire and Ash",
        "Avatar.Fire.and.Ash.2025.2160p.WEBSCREENER.H.265.Dual YG (Vietsub).mkv",
        Some(2025),
        Some(2025),
        &[],
        false,
    );
    assert!(
        score >= 0.80,
        "Exact match with WEBSCREENER should score high: got {}",
        score
    );
}

#[test]
fn failure_lam_giau_voi_ma_long_subtitle() {
    // FAILURE: "Làm Giàu Với Ma - Cuộc Chiến Hột Xoàn" - Long Vietnamese title
    let score = calculate_match_score(
        "Làm Giàu Với Ma",
        "Làm.Giàu.Với.Ma.-.Cuộc.Chiến.Hột.Xoàn.2025.1080p.WEB-DL.DDP5.1.H.264-HBO.mkv",
        Some(2025),
        Some(2025),
        &[],
        false,
    );
    assert!(
        score >= 0.75,
        "Title with subtitle should still match: got {}",
        score
    );
}

#[test]
fn failure_fnaf_sequel_confusion() {
    // FAILURE: Five Nights at Freddy's 2025 was matching a 2019 fan film

    // Correct match: 2025 movie
    let score_2025 = calculate_match_score(
        "Five Nights at Freddy's",
        "Five.Nights.at.Freddys.2025.1080p.WEB-DL.mkv",
        Some(2025),
        Some(2025),
        &[],
        false,
    );

    // Wrong match: 2019 short film "The Interview"
    let score_2019 = calculate_match_score(
        "Five Nights at Freddy's",
        "Five.Nights.at.Freddys.The.Interview.2019.720p.mkv",
        Some(2019),
        Some(2025),
        &[],
        false,
    );

    assert!(
        score_2025 > score_2019,
        "2025 version should score higher than 2019: {:.3} vs {:.3}",
        score_2025,
        score_2019
    );
    assert!(
        score_2019 < 0.70,
        "6-year mismatch should be invalid: got {:.3}",
        score_2019
    );
}

#[test]
fn tv_series_year_tolerance() {
    // TV show premiered years before the searched season
    let score = calculate_match_score(
        "Long Running Series",
        "Long.Running.Series.S05E01.2015.1080p.mkv",
        Some(2015),
        Some(2011),
        &[],
        true,
    );
    assert!(
        score >= 0.65,
        "TV series should tolerate year mismatch: got {}",
        score
    );
}

#[test]
fn district_9_numeric_title() {
    // Numeric title preservation
    let score = calculate_match_score(
        "District 9",
        "District.9.2009.1080p.Bluray.x264.mkv",
        Some(2009),
        Some(2009),
        &[],
        false,
    );
    assert!(
        score >= 0.90,
        "Exact numeric title match should score very high: got {}",
        score
    );
}

#[test]
fn approach_comparison_year_weight() {
    // High year weight (movie) vs low year weight (TV) on the same mismatch
    let filename = "Five.Nights.at.Freddys.2019.720p.mkv";

    let score_high_year = calculate_match_score(
        "Five Nights at Freddy's",
        filename,
        Some(2019),
        Some(2025),
        &[],
        false,
    );

    let score_low_year = calculate_match_score(
        "Five Nights at Freddy's",
        filename,
        Some(2019),
        Some(2025),
        &[],
        true,
    );

    assert!(
        score_high_year < score_low_year,
        "High year weight should penalize year mismatch more"
    );
}

#[test]
fn old_vs_new_similarity_algorithm() {
    let filename = "Làm.Giàu.Với.Ma.-.Cuộc.Chiến.Hột.Xoàn.2025.1080p.mkv";

    let new_score = calculate_match_score(
        "Làm Giàu Với Ma",
        filename,
        Some(2025),
        Some(2025),
        &[],
        false,
    );

    let old_sim = calculate_unified_similarity("Làm Giàu Với Ma", filename, &[]);

    assert!(
        new_score >= 0.75,
        "New approach should handle subtitles: got {}",
        new_score
    );
    assert!(old_sim.score > 0.0);
}

#[test]
fn hopper_movie_beats_tv_style_match_for_movie_queries() {
    let movie_score = calculate_match_score(
        "Hopper",
        "Hopper.2024.1080p.WEB-DL.H264.mkv",
        Some(2024),
        Some(2024),
        &[],
        false,
    );

    let tvish_score = calculate_match_score(
        "Hopper",
        "Hopper.S01E01.2024.1080p.WEB-DL.H264.mkv",
        Some(2024),
        Some(2024),
        &[],
        false,
    );

    assert!(movie_score >= tvish_score);
}

#[test]
fn franchise_sequel_is_not_a_valid_match() {
    let match_result =
        calculate_unified_similarity("Alien", "Alien.Romulus.2024.1080p.WEB-DL.mkv", &[]);

    assert!(!match_result.is_valid);
    assert_eq!(match_result.match_type, "franchise_conflict");
}

#[test]
fn title_mismatch_is_not_salvaged_by_quality() {
    let score = calculate_match_score(
        "The Matrix",
        "The.Matrix.Resurrections.2021.2160p.REMUX.mkv",
        Some(2021),
        Some(1999),
        &[],
        false,
    );

    assert!(score < 0.65);
}

// The four tests of `utils/unified_scorer.rs`.

#[test]
fn movie_year_match() {
    let score = calculate_match_score(
        "Five Nights at Freddy's",
        "Five.Nights.at.Freddys.2025.1080p.mkv",
        Some(2025),
        Some(2025),
        &[],
        false,
    );
    assert!(score > 0.85, "Perfect year match should score high");
}

#[test]
fn movie_year_mismatch() {
    let score = calculate_match_score(
        "Five Nights at Freddy's",
        "Five.Nights.at.Freddys.2019.1080p.mkv",
        Some(2019),
        Some(2025),
        &[],
        false,
    );
    assert!(
        score < 0.90,
        "Large year mismatch should not score as high as perfect match"
    );
    assert!(
        score > 0.40,
        "But title similarity should still contribute significantly"
    );
}

#[test]
fn tv_series_year_tolerance_unified_scorer() {
    // TV show from 2011, but searching for Season 5 from 2015
    let score = calculate_match_score(
        "Scarlet Heart",
        "Scarlet.Heart.S05E01.2015.1080p.mkv",
        Some(2015),
        Some(2011), // Show's first air date
        &[],
        true,
    );
    assert!(
        score > 0.65,
        "TV series should not be penalized for year mismatch"
    );
}

#[test]
fn alias_boost() {
    let score = calculate_match_score(
        "Scarlet Heart",
        "Bộ.Bộ.Kinh.Tâm.2011.1080p.mkv",
        Some(2011),
        Some(2011),
        &["Bộ Bộ Kinh Tâm".to_string()],
        true,
    );
    assert!(score > 0.80, "Alias match should provide significant boost");
}

// Rule 46, FIX (B-SRCH-19): `Show.S04E01` is caught by the movie filter.
#[test]
fn movie_filter_catches_every_season_number() {
    for name in [
        "Some.Movie.S01E01.2025.1080p.mkv",
        "Some.Movie.S02E01.2025.1080p.mkv",
        "Some.Movie.S03E01.2025.1080p.mkv",
        "Some.Movie.S04E01.2025.1080p.mkv",
        "Some.Movie.S12E34.2025.1080p.mkv",
        "Some.Movie.Season.2.2025.1080p.mkv",
    ] {
        assert!(looks_like_episode(name), "{name} must look like an episode");
    }
    // A movie search whose result carries an episode marker is accepted only
    // when its score reaches 0.80 (rule 46 raises the bar for episode-named
    // files; it does not ban them). An exact title match scores 0.851 and
    // passes; a different title does not reach the bar and is rejected.
    assert!(movie_candidate_valid(
        "Some Movie",
        "Some.Movie.S01E01.2025.1080p.mkv",
        Some(2025),
        Some(2025),
        &[]
    ));
    assert!(!movie_candidate_valid(
        "Some Movie",
        "Another.Movie.S01E01.2025.1080p.mkv",
        Some(2025),
        Some(2025),
        &[]
    ));
    // A plain movie name is not treated as an episode.
    assert!(!looks_like_episode("Some.Movie.2025.1080p.mkv"));
    assert!(!looks_like_episode("District.9.2009.1080p.Bluray.x264.mkv"));
    // A title word ("Part 2") is not an episode marker.
    assert!(!looks_like_episode(
        "Harry.Potter.And.The.Deathly.Hallows.Part.2.2011.1080p.mkv"
    ));
}

#[test]
fn movie_filter_validity() {
    // A clean movie match passes the filter.
    assert!(movie_candidate_valid(
        "District 9",
        "District.9.2009.1080p.Bluray.x264.mkv",
        Some(2009),
        Some(2009),
        &[],
    ));
    // A wrong-year match fails the ±1 check.
    assert!(!movie_candidate_valid(
        "Five Nights at Freddy's",
        "Five.Nights.at.Freddys.2019.1080p.mkv",
        Some(2019),
        Some(2025),
        &[],
    ));
    // A franchise sequel fails.
    assert!(!movie_candidate_valid(
        "The Matrix",
        "The.Matrix.Resurrections.2021.2160p.REMUX.mkv",
        Some(2021),
        Some(1999),
        &[],
    ));
}

#[test]
fn tv_filters_match_parsed_numbers() {
    // Episode filter: parsed season and episode must equal the request.
    assert!(episode_candidate_valid(
        "Show",
        "Show.S02E05.1080p.WEB-DL.mkv",
        2,
        5,
        &[]
    ));
    assert!(!episode_candidate_valid(
        "Show",
        "Show.S02E06.1080p.WEB-DL.mkv",
        2,
        5,
        &[]
    ));
    // A season pack without an episode number stays rejected for an episode
    // search (rule 47).
    assert!(!episode_candidate_valid(
        "Show",
        "Show.S02.1080p.WEB-DL.mkv",
        2,
        5,
        &[]
    ));

    // Season filter: parsed season must match, archives rejected.
    assert!(season_candidate_valid(
        "Show",
        "Show.S02.1080p.WEB-DL.mkv",
        2,
        &[]
    ));
    assert!(!season_candidate_valid(
        "Show",
        "Show.S03.1080p.WEB-DL.mkv",
        2,
        &[]
    ));
    assert!(!season_candidate_valid(
        "Show",
        "Show.S02.1080p.WEB-DL.rar",
        2,
        &[]
    ));
}
