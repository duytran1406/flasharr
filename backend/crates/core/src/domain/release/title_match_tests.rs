//! Tests of title similarity and the Vietnamese helpers.

use super::*;

fn aliases(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| s.to_string()).collect()
}

#[test]
fn exact_normalized_titles_score_one() {
    let r =
        calculate_unified_similarity("District 9", "District.9.2009.1080p.Bluray.x264.mkv", &[]);
    // The year is stripped from the core, so the cores differ; the keywords
    // all match, which is still valid and high.
    assert!(r.is_valid);
    assert!(r.score >= 0.9, "got {}", r.score);

    // Same core, punctuation and diacritics folded.
    let r = calculate_unified_similarity("Gia Sư Nữ Quái", "Gia Sư Nữ Quái 2012.mkv", &[]);
    assert!(r.is_valid);
}

#[test]
fn alias_matches_score_one_with_the_alias_type() {
    let r = calculate_unified_similarity(
        "Scarlet Heart",
        "Bộ.Bộ.Kinh.Tâm.2011.S01E01.1080p.mkv",
        &aliases(&["Bộ Bộ Kinh Tâm"]),
    );
    assert!(r.is_valid);
    assert_eq!(r.match_type, "alias");
    assert_eq!(r.score, 1.0);
}

#[test]
fn franchise_conflicts_return_zero() {
    for (search, file) in [
        ("Alien", "Alien.Romulus.2024.1080p.WEB-DL.mkv"),
        ("Predator", "Prey.2022.1080p.mkv"),
        (
            "The Matrix",
            "The.Matrix.Resurrections.2021.2160p.REMUX.mkv",
        ),
        ("John Wick", "John.Wick.Chapter.3.Parabellum.2019.1080p.mkv"),
    ] {
        let r = calculate_unified_similarity(search, file, &[]);
        assert!(!r.is_valid, "{search} vs {file}");
        assert_eq!(r.match_type, "franchise_conflict");
        assert_eq!(r.score, 0.0);
    }
}

#[test]
fn franchise_conflict_is_sticky_even_with_aliases() {
    // A franchise conflict on the search title is returned before aliases run.
    let r = calculate_unified_similarity(
        "Alien",
        "Alien.Romulus.2024.1080p.WEB-DL.mkv",
        &aliases(&["Alien Romulus"]),
    );
    assert!(!r.is_valid);
    assert_eq!(r.match_type, "franchise_conflict");
}

#[test]
fn missing_keywords_are_invalid() {
    let r = calculate_unified_similarity("The Matrix", "Totally.Unrelated.Film.2020.mkv", &[]);
    assert!(!r.is_valid);
    assert_eq!(r.match_type, "missing_keywords");
}

#[test]
fn all_keywords_with_extra_words_stays_valid_with_a_floor() {
    // "Làm Giàu Với Ma" inside a longer dual title.
    let r = calculate_unified_similarity(
        "Làm Giàu Với Ma",
        "Làm.Giàu.Với.Ma.-.Cuộc.Chiến.Hột.Xoàn.2025.1080p.mkv",
        &[],
    );
    assert!(r.is_valid);
    assert!(r.score >= 0.75, "got {}", r.score);
}

#[test]
fn keyword_overlap_needs_seventy_percent_and_two_words() {
    // 1 of 3 words: below the 70% threshold.
    let r = calculate_unified_similarity("Alpha Beta Gamma", "Alpha.Thing.2020.mkv", &[]);
    assert!(!r.is_valid);
    assert!(r.score < 0.5);

    // 2 of 3 words: 67%... still below 0.7.
    let r = calculate_unified_similarity("Alpha Beta Gamma", "Alpha.Beta.Thing.2020.mkv", &[]);
    assert!(!r.is_valid, "2/3 = 0.67 < 0.7");

    // 3 of 4 words on the file side is still all search keywords present.
    let r = calculate_unified_similarity("Alpha Beta", "Alpha.Beta.Gamma.2020.mkv", &[]);
    assert!(r.is_valid);
    assert_eq!(r.match_type, "all_keywords");
}

#[test]
fn possessives_match_in_both_directions() {
    let r = calculate_unified_similarity(
        "Doraemon: Nobita's New Dinosaur",
        "Doraemon.Nobitas.New.Dinosaur.2020.1080p.BluRay.mkv",
        &[],
    );
    assert!(r.is_valid);
    assert!(r.score >= 0.85, "got {}", r.score);
}

#[test]
fn a_search_title_without_keywords_is_invalid() {
    let r = calculate_unified_similarity("The", "Anything.2020.mkv", &[]);
    assert!(!r.is_valid);
    assert_eq!(r.match_type, "no_keywords");
}

#[test]
fn extract_core_title_strips_noise_and_normalizes_separators() {
    // The year and quality tokens go; the digits of a numeric title stay.
    assert_eq!(
        extract_core_title("District.9.2009.1080p.Bluray.x264.mkv"),
        "district 9"
    );
    assert_eq!(
        extract_core_title("Five.Nights.at.Freddy's.2025.1080p.mkv"),
        // Stop words stay in the core title; only `title_keywords` drops them.
        "five nights at freddys"
    );
    // A colon becomes a space; the words around it stay.
    assert_eq!(
        extract_core_title("Movie Name: Subtitle"),
        "movie name subtitle"
    );
    // A leading episode number is removed.
    assert_eq!(extract_core_title("12.Monkeys.1995.mkv"), "monkeys");
}

#[test]
fn stop_words_and_single_letters_are_not_keywords() {
    let keywords = title_keywords("The Matrix Reloaded");
    assert!(!keywords.contains("the"));
    assert!(keywords.contains("matrix"));
    assert!(keywords.contains("reloaded"));

    // Roman numerals are stop words (legacy kept them out).
    let keywords = title_keywords("Rocky II");
    assert!(!keywords.contains("ii"));
    assert!(keywords.contains("rocky"));
}

#[test]
fn vietnamese_diacritics_are_folded() {
    assert_eq!(normalize_vietnamese("Bộ Bộ Kinh Tâm"), "bo bo kinh tam");
    assert_eq!(normalize_vietnamese("Gia Sư Nữ Quái"), "gia su nu quai");
    // The diacritic fold is what makes the exact match above work.
    assert_eq!(
        normalize_vietnamese("ÀÁÂÃÈÉÊÌÍÒÓÔÕÙÚÝĐ"),
        "aaaaeeeiioooouuyd"
    );
}

#[test]
fn is_vietnamese_title_detects_specific_characters_only() {
    assert!(is_vietnamese_title("Bộ Bộ Kinh Tâm"));
    assert!(is_vietnamese_title("Gia Sư Nữ Quái"));
    assert!(!is_vietnamese_title("Plain English Title"));
    // The escaped ASCII of Vietnamese words without diacritics is not detected.
    assert!(!is_vietnamese_title("Bo Bo Kinh Tam"));
}

// Spec rule 2.7/42, FIX (B-SRCH-19): badges come from the parse, not from
// substring matches.
#[test]
fn badges_come_from_the_parser() {
    let (vietdub, vietsub, hdr, dv) = detect_badges("Movie.DVDRip.2000.mkv");
    assert!(!dv, "DVDRip must not be a Dolby Vision badge");
    assert!(!hdr);
    assert!(!vietdub);
    assert!(!vietsub);

    let (vietdub, vietsub, _hdr, _dv) = detect_badges("Show.S01E01.Vietsub.1080p.WEB-DL.mkv");
    assert!(vietsub);
    assert!(!vietdub);

    let (vietdub, _vietsub, _hdr, _dv) = detect_badges("Movie.2025.VietDub.1080p.mkv");
    assert!(vietdub);

    let (_vietdub, _vietsub, hdr, dv) = detect_badges("Movie.2025.2160p.DV.HDR10.mkv");
    assert!(dv);
    assert!(hdr);
}

#[test]
fn vietdub_and_vietsub_can_coexist() {
    let (vietdub, vietsub, _hdr, _dv) = detect_badges("Doraemon.2025.Lồng tiếng_Vietsub.mkv");
    assert!(vietdub);
    assert!(vietsub);
}
