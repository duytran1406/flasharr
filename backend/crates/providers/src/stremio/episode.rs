//! Reading a season and an episode number out of a file name.
//!
//! The domain parser of M3-2 will own this logic. Until then this module
//! keeps the small, self-contained part the Stremio source needs: telling
//! whether a file name describes one episode of a given season.
//!
//! Only `SxxEyy` is recognised, with the season zero-padded or not
//! (`S01E02`, `s1e2`, `Show.S01E02.1080p.mkv`).

/// The season and episode a file name describes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EpisodeTag {
    pub season: u32,
    pub episode: u32,
}

/// The episode of `season` a file name describes, if any.
pub fn episode_of(filename: &str, season: u32) -> Option<u32> {
    episode_tag(filename)
        .filter(|tag| tag.season == season)
        .map(|tag| tag.episode)
}

/// The season and episode a file name describes.
pub fn episode_tag(filename: &str) -> Option<EpisodeTag> {
    let bytes = filename.as_bytes();
    let mut index = 0;
    while index + 3 < bytes.len() {
        if bytes[index] != b's' && bytes[index] != b'S' {
            index += 1;
            continue;
        }
        let season_start = index + 1;
        let season_len = digit_run(bytes, season_start);
        if season_len == 0 || season_len > 4 {
            index += 1;
            continue;
        }
        let season = filename[season_start..season_start + season_len]
            .parse()
            .ok()?;
        let marker = season_start + season_len;
        if bytes.get(marker) != Some(&b'e') && bytes.get(marker) != Some(&b'E') {
            index += 1;
            continue;
        }
        let episode_start = marker + 1;
        let episode_len = digit_run(bytes, episode_start);
        if episode_len == 0 || episode_len > 4 {
            index += 1;
            continue;
        }
        let episode = filename[episode_start..episode_start + episode_len]
            .parse()
            .ok()?;
        return Some(EpisodeTag { season, episode });
    }
    None
}

fn digit_run(bytes: &[u8], start: usize) -> usize {
    bytes
        .get(start..)
        .map(|rest| rest.iter().take_while(|byte| byte.is_ascii_digit()).count())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn season_and_episode_are_found() {
        assert_eq!(episode_of("Show.S01E02.mkv", 1), Some(2));
        assert_eq!(episode_of("Show.s01e02.mkv", 1), Some(2));
        assert_eq!(episode_of("Show.1x02.mkv", 1), None);
        assert_eq!(episode_of("Show.S01E02.1080p.WEB.mkv", 1), Some(2));
    }

    #[test]
    fn another_season_is_not_matched() {
        assert_eq!(episode_of("Show.S02E03.mkv", 1), None);
        assert_eq!(episode_of("Show.S02E03.mkv", 2), Some(3));
    }

    #[test]
    fn names_without_an_episode_are_not_matched() {
        assert_eq!(episode_of("Movie.2024.1080p.mkv", 1), None);
        assert_eq!(episode_of("", 1), None);
        assert_eq!(episode_of("Show.S01.mkv", 1), None);
    }

    #[test]
    fn the_tag_carries_both_numbers() {
        assert_eq!(
            episode_tag("Show.S03E07.mkv"),
            Some(EpisodeTag {
                season: 3,
                episode: 7
            })
        );
    }
}
