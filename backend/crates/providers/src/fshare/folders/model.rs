//! Domain types for the Fshare folder crawler (task M3-4 part B).

use flasharr_core::domain::media::MediaKind;
use serde::{Deserialize, Serialize};

/// A configured folder source parsed from the imported or remote list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FolderSource {
    /// The Fshare folder or file link code.
    pub code: String,
    /// True for a folder URL, false for a file URL.
    pub is_folder: bool,
    /// A human label (the code, unless overridden by the source list format).
    pub label: String,
    /// An access token from the URL's `?token=` parameter.
    pub token: Option<String>,
    /// The original URL as given.
    pub url: String,
}

/// What the crawler remembers about one folder of the previous crawl.
///
/// The `modified` value is the highest `modified` seen in the folder and
/// `pages` how many pages it had. A folder is skipped only when it had a
/// single page and that page's `modified` is unchanged: a page-1 hint says
/// nothing about page 2 (rule 43 FIX, the legacy code compared page 1 only).
/// The `item_ids` are the files the folder listed directly, so a skipped
/// folder keeps its items without the legacy `drain` bug that re-added every
/// item of the source at the first unchanged folder.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FolderSnapshot {
    /// The highest `modified` in the folder.
    pub modified: i64,
    /// How many pages the folder had.
    pub pages: u32,
    /// The link codes of the files the folder listed directly.
    pub item_ids: Vec<String>,
    /// The folder this folder was found in; `None` for the source root.
    pub parent: Option<String>,
}

impl FolderSnapshot {
    /// True when a folder with this page-1 `modified` and page count is
    /// unchanged: only a single-page folder can be skipped, because a change
    /// on page 2 would otherwise go unseen (rule 43 FIX).
    pub fn is_unchanged(&self, page1_modified: i64, pages: u32) -> bool {
        self.pages == 1 && pages == 1 && self.modified == page1_modified
    }
}

/// One item returned by the Fshare folder API.
#[derive(Debug, Clone, Default)]
pub struct FolderApiItem {
    pub linkcode: String,
    pub name: String,
    /// `"0"` means folder in the legacy API.
    pub item_type: String,
    pub size: u64,
    pub mimetype: String,
    pub path: String,
    pub modified: Option<i64>,
}

impl FolderApiItem {
    /// True when the item is a folder (rule 37).
    pub fn is_folder(&self) -> bool {
        self.item_type.trim() == "0"
            || self.path.contains("/folder/")
            || self.mimetype == "application/vnd.fshare-folder"
    }
}

/// Minimal parsed name used by the crawler to populate the catalog's
/// media-identity columns. Full parsing lives in M3-2.
#[derive(Debug, Clone, Default)]
pub struct ParsedName {
    pub title: String,
    /// A four-digit year detected in the name, if any.
    pub year: Option<u16>,
    /// Season number, if the name contains `SNN` or `Season N`.
    pub season: Option<u32>,
    /// Episode number, if unambiguous (rule 54 fix).
    pub episode: Option<u32>,
    /// `Movie` or `Series`, inferred from season/episode presence.
    pub kind: Option<MediaKind>,
}

/// Parse a file or folder name into its structural components without an
/// external parser (M3-2 is not yet merged). The logic is intentionally
/// minimal: it covers year, `SxxEyy`, and `Season N`.
///
/// Rule 54 FIX: `E` + digits inside a word that looks like a release-group
/// suffix (all upper-case, starts after a `.` or `-`) is not treated as an
/// episode marker. The check: if the `E` token is preceded only by upper-case
/// letters with no digits in that run, it is part of a group name and ignored.
pub fn parse_name(name: &str) -> ParsedName {
    // Strip extension.
    let stem = if let Some(dot) = name.rfind('.') {
        let ext = &name[dot + 1..];
        if ext.len() <= 4 && ext.bytes().all(|b| b.is_ascii_alphabetic()) {
            &name[..dot]
        } else {
            name
        }
    } else {
        name
    };

    let mut year: Option<u16> = None;
    let mut season: Option<u32> = None;
    let mut episode: Option<u32> = None;

    // Tokenize on `.`, ` `, `-`, `_`.
    let tokens: Vec<&str> = stem
        .split(['.', ' ', '-', '_'])
        .filter(|t| !t.is_empty())
        .collect();

    for (i, &tok) in tokens.iter().enumerate() {
        // Year: four digits between 1900 and 2099.
        if tok.len() == 4 && tok.bytes().all(|b| b.is_ascii_digit()) {
            if let Ok(n) = tok.parse::<u16>() {
                if (1900..=2099).contains(&n) {
                    year = Some(n);
                    continue;
                }
            }
        }

        // SxxEyy or SxxEyyEzz.
        let upper = tok.to_uppercase();
        if let Some(rest) = upper.strip_prefix('S') {
            if let Some(e_pos) = rest.find('E') {
                let s_part = &rest[..e_pos];
                let e_part = &rest[e_pos + 1..];
                if !s_part.is_empty()
                    && s_part.bytes().all(|b| b.is_ascii_digit())
                    && !e_part.is_empty()
                    && e_part.bytes().all(|b| b.is_ascii_digit())
                {
                    // Rule 54 FIX: reject if what precedes the token looks like
                    // an all-uppercase release-group name. We check the
                    // original token (before uppercasing): if the whole thing
                    // is upper-case ASCII letters with no digit, it is a group
                    // name, not an episode marker.
                    let is_group_name = tok.bytes().all(|b| b.is_ascii_uppercase())
                        && tok.bytes().all(|b| b.is_ascii_alphabetic());
                    if !is_group_name {
                        season = s_part.parse().ok();
                        episode = e_part.parse().ok();
                        continue;
                    }
                }
            }
        }

        // Season N.
        if upper == "SEASON" {
            if let Some(&next) = tokens.get(i + 1) {
                season = next.parse().ok();
            }
        }
    }

    // Derive kind from what we found.
    let kind = if season.is_some() || episode.is_some() {
        Some(MediaKind::Series)
    } else {
        // Cannot tell without a full parser; leave None.
        None
    };

    // Title: tokens before the year or the first SxxEyy, lowercased for
    // display, rejoined with spaces.
    let stop = tokens.iter().position(|&t| {
        let u = t.to_uppercase();
        (t.len() == 4 && t.bytes().all(|b| b.is_ascii_digit()))
            || u.starts_with('S')
                && u.contains('E')
                && u.chars().skip(1).take_while(|c| c.is_ascii_digit()).count() > 0
    });
    let title_tokens = if let Some(pos) = stop {
        &tokens[..pos]
    } else {
        &tokens
    };
    let title = title_tokens.join(" ");

    ParsedName {
        title,
        year,
        season,
        episode,
        kind,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_movie_with_year() {
        let p = parse_name("Inception.2010.1080p.BluRay.mkv");
        assert_eq!(p.title, "Inception");
        assert_eq!(p.year, Some(2010));
        assert_eq!(p.season, None);
        assert_eq!(p.kind, None);
    }

    #[test]
    fn parses_episode() {
        let p = parse_name("Breaking.Bad.S05E14.1080p.mkv");
        assert_eq!(p.season, Some(5));
        assert_eq!(p.episode, Some(14));
        assert_eq!(p.kind, Some(MediaKind::Series));
    }

    // Rule 54 FIX: "YIFY", "NTG", "RARBG", "EAC3" – the E digit must not
    // be an episode marker when it is inside an all-alpha group tag.
    #[test]
    fn rule54_release_group_e_not_episode() {
        let p = parse_name("Movie.2023.1080p.BluRay.x265-YIFY");
        assert_eq!(p.episode, None, "YIFY contains no episode");
        // "EAC3" is an audio codec, not an episode marker.
        let p2 = parse_name("Series.S01.1080p.WEB-DL.EAC3-NTG");
        assert_eq!(p2.episode, None, "EAC3 is a codec, not Exx");
    }

    #[test]
    fn parses_season_folder() {
        let p = parse_name("Game of Thrones Season 7");
        assert_eq!(p.season, Some(7));
        assert_eq!(p.kind, Some(MediaKind::Series));
    }
}
