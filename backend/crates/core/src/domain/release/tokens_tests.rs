//! Tests of the tokenizer and classifier.

use super::*;

#[test]
fn extension_is_split_off_and_reappended() {
    assert_eq!(
        tokenize("Movie.2025.1080p.mkv"),
        ["Movie", "2025", "1080p", "mkv"]
    );
    // A last dot part that is not a known extension stays in the name.
    assert_eq!(tokenize("Movie.2025"), ["Movie", "2025"]);
}

#[test]
fn dot_inside_floats_and_codecs_is_protected() {
    assert_eq!(
        tokenize("Movie.DDP5.1.H.264.mkv"),
        ["Movie", "DDP5.1", "H.264", "mkv"]
    );
    assert_eq!(
        tokenize("Movie.AAC.2.0.mkv"),
        ["Movie", "AAC", "2.0", "mkv"]
    );
}

#[test]
fn episode_marker_does_not_glue_to_a_quality_token() {
    // E18.4K must split as E18 + 4K.
    assert_eq!(tokenize("Show.E18.4K.mkv"), ["Show", "E18", "4K", "mkv"]);
}

#[test]
fn bracket_groups_stay_one_token_and_known_compounds_do_not_split() {
    assert_eq!(
        tokenize("[Group] Show.Web-DL.DTS-HD.mkv"),
        ["[Group]", "Show", "Web-DL", "DTS-HD", "mkv"]
    );
    // An unknown dash compound splits.
    assert_eq!(
        tokenize("Show.Some-Group.mkv"),
        ["Show", "Some", "Group", "mkv"]
    );
}

#[test]
fn standalone_numbers_become_episodes_and_metadata_suffixes_count() {
    let classified = classify_tokens(&["42".to_string(), "40End".to_string()]);
    assert_eq!(classified[0].token_type, TokenType::Episode);
    assert_eq!(classified[0].value.as_deref(), Some("42"));
    assert_eq!(classified[1].token_type, TokenType::Episode);
    assert_eq!(classified[1].value.as_deref(), Some("40"));
}

#[test]
fn a_dash_group_is_a_release_group_only_near_the_end() {
    // Mid-name, the same token is an unknown word: legacy's position guard.
    let mid = classify_token("-LG", 2, false);
    assert_eq!(mid.token_type, TokenType::Unknown);
    let last = classify_token("-LG", 5, true);
    assert_eq!(last.token_type, TokenType::ReleaseGroup);
    let second_last = classify_token("-LG", 5, false);
    assert_eq!(second_last.token_type, TokenType::Unknown);
}

#[test]
fn a_bracket_word_is_a_release_group_and_bracketed_metadata_is_metadata() {
    let group = classify_token("[GroupName]", 0, false);
    assert_eq!(group.token_type, TokenType::ReleaseGroup);
    assert_eq!(group.value.as_deref(), Some("GroupName"));

    // Bracketed metadata is classified as that metadata.
    let resolution = classify_token("[1080p]", 1, false);
    assert_eq!(resolution.token_type, TokenType::Resolution);

    let title = classify_token("[Some Title]", 0, false);
    assert_eq!(title.token_type, TokenType::BracketGroup);
    assert_eq!(title.value.as_deref(), Some("Some Title"));
}

#[test]
fn classification_extracts_values() {
    // Spaces around the channel and bit-depth tokens keep them separate; a dot
    // between digits is protected and would glue "AC3.5.1.10bit" into one
    // unknown token (legacy behaviour, see `dot_inside_floats_and_codecs_is_protected`).
    let tokens = tokenize("Show.S02E05.1080p.WEB-DL.x265.AC3.DTS-HD.5.1 10bit.HDR.Vietsub.LG.mkv");
    let classified = classify_tokens(&tokens);

    let values = |t: &TokenType| {
        classified
            .iter()
            .filter(|c| &c.token_type == t)
            .filter_map(|c| c.value.clone())
            .collect::<Vec<_>>()
    };

    assert_eq!(
        values(&TokenType::SeasonEpisode),
        vec!["S02E05".to_string()]
    );
    assert_eq!(values(&TokenType::Resolution), vec!["1080p".to_string()]);
    assert_eq!(values(&TokenType::Source), vec!["web-dl".to_string()]);
    assert_eq!(values(&TokenType::VideoCodec), vec!["x265".to_string()]);
    // Both AC3 and DTS-HD are audio codecs.
    assert_eq!(
        values(&TokenType::AudioCodec),
        vec!["ac3".to_string(), "dts-hd".to_string()]
    );
    assert_eq!(values(&TokenType::AudioChannels), vec!["5.1".to_string()]);
    assert_eq!(values(&TokenType::BitDepth), vec!["10bit".to_string()]);
    assert_eq!(values(&TokenType::HDR), vec!["hdr".to_string()]);
    assert_eq!(values(&TokenType::VietSub), vec!["Vietsub".to_string()]);
}
