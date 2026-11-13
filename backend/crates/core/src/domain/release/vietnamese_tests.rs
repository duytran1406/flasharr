//! Tests of the Vietnamese diacritic folding and the badge detection.

use super::*;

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
