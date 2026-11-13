//! Tests of the query variants (rule 50, KEEP).

use super::*;

#[test]
fn a_plain_query_is_itself() {
    assert_eq!(
        expand_query_variants("  Cache Only Movie "),
        vec!["Cache Only Movie"]
    );
}

#[test]
fn an_episode_query_expands_into_all_variants() {
    let variants = expand_query_variants("Show S01E02 1080p");
    assert_eq!(variants[0], "Show S01E02 1080p");
    assert!(variants.contains(&"Show S1E2 1080p".to_owned()));
    assert!(variants.contains(&"Show S01 E02 1080p".to_owned()));
    assert!(variants.contains(&"Show S1 E2 1080p".to_owned()));
    assert!(variants.contains(&"Show Season 1 Episode 2 1080p".to_owned()));
    assert!(variants.contains(&"Show Episode 2 1080p".to_owned()));
    assert!(variants.contains(&"Show E02 1080p".to_owned()));
}

#[test]
fn variants_are_deduplicated() {
    // "S1E2" normalises to itself; the season-number forms collide with none.
    let variants = expand_query_variants("Show S1E2");
    let unique: std::collections::HashSet<&String> = variants.iter().collect();
    assert_eq!(unique.len(), variants.len());
}

#[test]
fn an_empty_query_has_no_variants() {
    assert!(expand_query_variants("").is_empty());
    assert!(expand_query_variants("   ").is_empty());
}

#[test]
fn a_query_without_a_marker_has_no_expansion() {
    assert_eq!(expand_query_variants("Movie 2010"), vec!["Movie 2010"]);
}
