//! Newznab category detection from file names (E33, E34).
//!
//! Priority: anime > TV > movie.
//! Result subcategories: 5045/5040 for anime/TV, 2045/2040 for movies.
//! Parent: 5000 for 5xxx, 2000 for 2xxx (spec section 4).

/// A detected category.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Category {
    pub subcategory: u32,
    pub parent: u32,
}

impl Category {
    /// TV/HD
    pub const TV_HD: Self = Self {
        subcategory: 5040,
        parent: 5000,
    };
    /// TV/UHD
    pub const TV_UHD: Self = Self {
        subcategory: 5045,
        parent: 5000,
    };
    /// Movies/HD
    pub const MOVIE_HD: Self = Self {
        subcategory: 2040,
        parent: 2000,
    };
    /// Movies/UHD
    pub const MOVIE_UHD: Self = Self {
        subcategory: 2045,
        parent: 2000,
    };
}

/// Detects the category from a file or release name.
///
/// False-positive fixes from E34:
/// - `[Group] Movie [1080p]` — `[` and `]` around a resolution without a
///   season/episode marker is not anime.
/// - A frame size like `1920x1080` does not trigger the `NxNN` TV pattern.
/// - `2k` is not UHD (the spec says fix it; UHD requires `2160p`, `4k`, or
///   `uhd` explicitly).
pub fn detect_category(name: &str) -> Category {
    let lower = name.to_ascii_lowercase();

    if is_anime(&lower) {
        return if is_uhd(&lower) {
            Category::TV_UHD
        } else {
            Category::TV_HD
        };
    }

    if is_tv(&lower) {
        return if is_uhd(&lower) {
            Category::TV_UHD
        } else {
            Category::TV_HD
        };
    }

    if is_uhd(&lower) {
        Category::MOVIE_UHD
    } else {
        Category::MOVIE_HD
    }
}

// ---------------------------------------------------------------------------
// Helpers

fn is_uhd(lower: &str) -> bool {
    lower.contains("2160p")
        || lower.contains("4k")
        || lower.contains(" uhd ")
        || lower.starts_with("uhd.")
        || lower.ends_with(" uhd")
        || lower.contains(".uhd.")
        || lower.contains(" uhd.")
        || lower.contains(".uhd ")
        // "uhd" at word boundary
        || lower.contains(" uhd ")
}

fn is_anime(lower: &str) -> bool {
    // Explicit markers — do not false-positive on `[Group] Movie [1080p]`
    if lower.contains("[n]")
        || lower.contains(" - 0")
        || lower.contains("全集")
        || lower.contains("anime")
        || lower.contains("アニメ")
    {
        return true;
    }

    // `ep N` or `ep.N`
    if has_ep_pattern(lower) {
        return true;
    }

    // "batch" or "complete" (whole series batch releases)
    if lower.contains("batch") || lower.contains("complete") {
        return true;
    }

    // `[something]` around a resolution token only matches anime when there
    // is also a ` - NN ` episode marker (the E34 false-positive fix for
    // `[Group] Movie [1080p]`).
    let has_bracket_res = bracket_resolution(lower);
    let has_episode_dash = has_anime_episode_dash(lower);
    if has_bracket_res && has_episode_dash {
        return true;
    }

    false
}

/// `[ - N ]` where N is a number — the typical anime episode marker.
fn has_anime_episode_dash(lower: &str) -> bool {
    // Pattern: ` - NN ` where both sides are non-alphanumeric word boundaries
    let bytes = lower.as_bytes();
    let mut i = 0;
    while i + 3 < bytes.len() {
        // " - " then digits
        if bytes[i] == b' ' && bytes[i + 1] == b'-' && bytes[i + 2] == b' ' {
            let rest = &lower[i + 3..];
            let digits: usize = rest.bytes().take_while(|b| b.is_ascii_digit()).count();
            if digits > 0 {
                return true;
            }
        }
        i += 1;
    }
    false
}

/// `[` appears and is followed at some point by a resolution token and `]`.
fn bracket_resolution(lower: &str) -> bool {
    let res_tokens = ["1080p", "720p", "2160p", "480p", "576p", "4k"];
    lower.contains('[') && lower.contains(']') && res_tokens.iter().any(|r| lower.contains(r))
}

/// `ep` followed immediately by a number.
fn has_ep_pattern(lower: &str) -> bool {
    let re = lower.as_bytes();
    let mut i = 0;
    while i + 2 < re.len() {
        if &re[i..i + 2] == b"ep" {
            let next = re[i + 2];
            if next.is_ascii_digit() || next == b'.' || next == b' ' {
                // confirm digit follows immediately or after the separator
                let after = if next == b' ' || next == b'.' {
                    re.get(i + 3).copied()
                } else {
                    Some(next)
                };
                if after.is_some_and(|b| b.is_ascii_digit()) {
                    return true;
                }
            }
        }
        i += 1;
    }
    false
}

fn is_tv(lower: &str) -> bool {
    // SxxEyy or SxxEyy-Ezz
    if has_sxxeyy(lower) {
        return true;
    }

    // NxNN — but NOT a frame size like 1920x1080 (E34 fix):
    // a frame size is `NNNNxNNNN` where both sides are 3+ digits
    if has_nxnn_not_frame_size(lower) {
        return true;
    }

    // "season N", "episode N", "tập N", "tap N" (Vietnamese), "season.N"
    if has_word_season_episode(lower) {
        return true;
    }

    false
}

/// SxxEyy or just Sxx (case-insensitive).
fn has_sxxeyy(lower: &str) -> bool {
    let bytes = lower.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b's' {
            let rest = &lower[i + 1..];
            let digits: usize = rest.bytes().take_while(|b| b.is_ascii_digit()).count();
            if (1..=3).contains(&digits) {
                // has sNN; require word-start before `s`
                let prev_ok = i == 0 || !bytes[i - 1].is_ascii_alphanumeric();
                if prev_ok {
                    return true;
                }
            }
        }
        i += 1;
    }
    false
}

/// `NxNN` where N is 1-2 digits (not a 4-digit frame size).
fn has_nxnn_not_frame_size(lower: &str) -> bool {
    let bytes = lower.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        // find 'x' between digit sequences
        if bytes[i] == b'x' {
            // count digits before
            let before = bytes[..i]
                .iter()
                .rev()
                .take_while(|b| b.is_ascii_digit())
                .count();
            // count digits after
            let after = bytes[i + 1..]
                .iter()
                .take_while(|b| b.is_ascii_digit())
                .count();
            if before >= 1 && after >= 1 {
                // frame size: both sides >= 3 digits (e.g. 1920x1080)
                if before >= 3 && after >= 3 {
                    i += 1;
                    continue;
                }
                return true;
            }
        }
        i += 1;
    }
    false
}

fn has_word_season_episode(lower: &str) -> bool {
    let words = ["season", "episode", "tập", "tap"];
    for word in words {
        if let Some(pos) = lower.find(word) {
            let after = lower[pos + word.len()..].trim_start();
            if after.starts_with(|c: char| c.is_ascii_digit() || c == '.') {
                return true;
            }
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn movies_hd() {
        assert_eq!(
            detect_category("The.Matrix.1999.1080p.WEB-DL.mkv"),
            Category::MOVIE_HD
        );
        assert_eq!(
            detect_category("Avengers.Endgame.2019.mkv"),
            Category::MOVIE_HD
        );
    }

    #[test]
    fn movies_uhd() {
        assert_eq!(
            detect_category("Interstellar.2014.2160p.BluRay.mkv"),
            Category::MOVIE_UHD
        );
        assert_eq!(detect_category("Movie.4K.mkv"), Category::MOVIE_UHD);
    }

    #[test]
    fn tv_hd() {
        assert_eq!(
            detect_category("Breaking.Bad.S01E05.1080p.mkv"),
            Category::TV_HD
        );
        assert_eq!(
            detect_category("Show.Season.2.Episode.3.mkv"),
            Category::TV_HD
        );
        assert_eq!(detect_category("Series.1x03.720p.mkv"), Category::TV_HD);
    }

    #[test]
    fn tv_uhd() {
        assert_eq!(
            detect_category("Westworld.S02E01.2160p.mkv"),
            Category::TV_UHD
        );
    }

    #[test]
    fn no_anime_false_positive_group_movie_resolution() {
        // E34: `[Group] Movie [1080p]` must NOT be anime
        let cat = detect_category("[SubGroup] Some Movie [1080p].mkv");
        assert_ne!(cat, Category::TV_HD);
        assert_ne!(cat, Category::TV_UHD);
    }

    #[test]
    fn no_tv_false_positive_frame_size() {
        // E34: `1920x1080` must NOT trigger the NxNN TV rule
        let cat = detect_category("Movie.Title.1920x1080.WEB-DL.mkv");
        assert_ne!(cat, Category::TV_HD);
        assert_ne!(cat, Category::TV_UHD);
    }

    #[test]
    fn no_uhd_false_positive_2k() {
        // E34: `2k` must NOT be UHD
        let cat = detect_category("Movie.2k.mkv");
        // should be movie HD, not UHD
        assert_eq!(cat, Category::MOVIE_HD);
    }

    #[test]
    fn anime_markers_detected() {
        assert_eq!(
            detect_category("[SubGroup] Anime Title - 05 [720p].mkv"),
            Category::TV_HD
        );
        assert_eq!(detect_category("Show.全集.720p.mkv"), Category::TV_HD);
        assert_eq!(detect_category("Anime.Batch.1080p.mkv"), Category::TV_HD);
        assert_eq!(detect_category("Series.EP05.mkv"), Category::TV_HD);
    }

    #[test]
    fn vietnamese_episode_words() {
        assert_eq!(detect_category("Phim.Tap.3.720p.mkv"), Category::TV_HD);
    }

    #[test]
    fn parent_category_tv_range() {
        assert_eq!(Category::TV_HD.parent, 5000);
        assert_eq!(Category::TV_UHD.parent, 5000);
    }

    #[test]
    fn parent_category_movie_range() {
        assert_eq!(Category::MOVIE_HD.parent, 2000);
        assert_eq!(Category::MOVIE_UHD.parent, 2000);
    }
}
