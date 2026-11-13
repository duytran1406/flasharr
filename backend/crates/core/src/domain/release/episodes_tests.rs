//! Tests of the absolute-episode mapping.

use super::*;

// A series: S1 24 episodes, S2 12, S3 8. Season 0 (specials) never appears in
// the index, so absolute 1 is S1E1 and the seasons run continuously.
const SEASONS: &[(u32, u32)] = &[(1, 24), (2, 12), (3, 8)];

#[test]
fn absolute_one_is_the_first_episode_of_season_one() {
    assert_eq!(from_absolute(1, SEASONS), Some((1, 1)));
    assert_eq!(from_absolute(24, SEASONS), Some((1, 24)));
}

#[test]
fn seasons_run_continuously() {
    assert_eq!(from_absolute(25, SEASONS), Some((2, 1)));
    assert_eq!(from_absolute(36, SEASONS), Some((2, 12)));
    assert_eq!(from_absolute(37, SEASONS), Some((3, 1)));
    assert_eq!(from_absolute(44, SEASONS), Some((3, 8)));
}

#[test]
fn zero_and_past_the_end_have_no_episode() {
    assert_eq!(from_absolute(0, SEASONS), None);
    assert_eq!(from_absolute(45, SEASONS), None);
    // An empty index maps nothing.
    assert_eq!(from_absolute(1, &[]), None);
}

#[test]
fn the_round_trip_survives_a_zero_length_season() {
    // A zero-length season is skipped, as season 0 is.
    let seasons: &[(u32, u32)] = &[(1, 10), (2, 0), (3, 5)];
    assert_eq!(from_absolute(11, seasons), Some((3, 1)));
    assert_eq!(to_absolute(3, 5, seasons), Some(15));
    assert_eq!(
        to_absolute(2, 1, seasons),
        None,
        "an empty season has no episode"
    );
}

#[test]
fn to_absolute_and_back_round_trip() {
    for absolute in 1..=44 {
        let (season, episode) = from_absolute(absolute, SEASONS).unwrap();
        assert_eq!(to_absolute(season, episode, SEASONS), Some(absolute));
    }
}

#[test]
fn to_absolute_rejects_zero_and_unknown_seasons() {
    assert_eq!(to_absolute(1, 0, SEASONS), None);
    assert_eq!(to_absolute(1, 25, SEASONS), None, "past the season's end");
    assert_eq!(to_absolute(4, 1, SEASONS), None, "unknown season");
}
