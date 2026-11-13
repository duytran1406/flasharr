//! Episode markers in a release name.
//!
//! The domain parser (M3-2) is the single place that parses release names.
//! This module exists only because the season planner needs to know *how many*
//! episode markers a name carries (rule 54's ambiguity check) and the domain
//! parser is being written in parallel. When it lands, `markers_in_name` is
//! replaced by it and this module goes away.
//!
//! Rule 54 (FIX): the legacy code counted any `E` followed by digits anywhere
//! in the name, including inside a release-group name, so an episode could be
//! marked ambiguous wrongly. Here a marker must be `SxxEyy` or a standalone
//! `Exx` that is not part of a longer word.

/// Every episode marker in `name`, as (season, episode).
///
/// The season is `None` for a marker that names only an episode.
pub fn markers_in_name(name: &str) -> Vec<(Option<u32>, u32)> {
    let mut markers = Vec::new();
    let bytes = name.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        if !bytes[index].is_ascii_alphabetic() {
            index += 1;
            continue;
        }
        // A word boundary before the marker.
        if index > 0 && (bytes[index - 1].is_ascii_alphanumeric() || bytes[index - 1] == b'-') {
            index += 1;
            continue;
        }
        let marker = parse_marker_at(name, index);
        match marker {
            Some((marker, next)) => {
                markers.push(marker);
                index = next;
            }
            None => index += 1,
        }
    }
    markers
}

/// Parses a marker that starts at `start`, and returns it with the index after it.
fn parse_marker_at(name: &str, start: usize) -> Option<((Option<u32>, u32), usize)> {
    let bytes = name.as_bytes();
    let letter = bytes[start].to_ascii_lowercase();

    // "SxxEyy" or "Sxx Eyy"
    if letter == b's' {
        let (season_text, after_season) = take_digits(name, start + 1)?;
        if after_season != start + 1 {
            let after_space = skip_spaces(name, after_season);
            let next = bytes.get(after_space).copied();
            if next == Some(b'e') || next == Some(b'E') {
                if let Some((episode_text, after_episode)) = take_digits(name, after_space + 1) {
                    if episode_text.len() != after_episode - (after_space + 1) {
                        return None;
                    }
                    let season = season_text.parse::<u32>().ok()?;
                    let episode = episode_text.parse::<u32>().ok()?;
                    if season == 0 || episode == 0 {
                        return None;
                    }
                    if ends_mid_word(bytes, after_episode) {
                        return None;
                    }
                    return Some(((Some(season), episode), after_episode));
                }
            }
        }
        return None;
    }

    // "Exx" on its own, not part of a longer word.
    if letter == b'e' {
        let (episode_text, after_episode) = take_digits(name, start + 1)?;
        if episode_text.len() != after_episode - (start + 1) {
            return None;
        }
        let episode = episode_text.parse::<u32>().ok()?;
        if episode == 0 {
            return None;
        }
        if ends_mid_word(bytes, after_episode) {
            return None;
        }
        return Some(((None, episode), after_episode));
    }

    None
}

/// The digits at `start`, and the index after them.
fn take_digits(name: &str, start: usize) -> Option<(&str, usize)> {
    let bytes = name.as_bytes();
    let mut end = start;
    while end < bytes.len() && bytes[end].is_ascii_digit() {
        end += 1;
    }
    if end == start {
        return None;
    }
    Some((&name[start..end], end))
}

/// True when the text continues with a letter or digit, so the marker was part
/// of a longer token (`E3D3` is a release group, not an episode).
fn ends_mid_word(bytes: &[u8], index: usize) -> bool {
    bytes
        .get(index)
        .is_some_and(|byte| byte.is_ascii_alphanumeric())
}

fn skip_spaces(name: &str, start: usize) -> usize {
    let bytes = name.as_bytes();
    let mut index = start;
    while index < bytes.len() && bytes[index] == b' ' {
        index += 1;
    }
    index
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_season_and_episode() {
        assert_eq!(markers_in_name("Show.S01E02.1080p"), vec![(Some(1), 2)]);
        assert_eq!(markers_in_name("Show S1 E2"), vec![(Some(1), 2)]);
    }

    #[test]
    fn finds_bare_episode() {
        assert_eq!(markers_in_name("Show.E05"), vec![(None, 5)]);
    }

    #[test]
    fn ignores_release_group_with_letter_and_digits() {
        // "E3D3" is a release group, not an episode marker.
        assert!(markers_in_name("Movie.2024.E3D3.1080p").is_empty());
        assert!(markers_in_name("Show.2024.1080p.WEB-DL.x264-GROUP").is_empty());
    }

    #[test]
    fn ignores_digits_inside_words() {
        assert!(markers_in_name("Season2.1080p").is_empty());
    }
}
