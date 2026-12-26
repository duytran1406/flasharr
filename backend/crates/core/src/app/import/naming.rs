//! Names and folders in the library, and the checks on file names.
//!
//! Ported from the legacy `downloader/path_builder.rs` and the name handling of
//! `downloader/artifact_placement.rs` (`specs/placement-import.md` rules 2 to 9
//! and 31). Everything here is pure.

use std::path::{Component, Path, PathBuf};

use crate::domain::CoreError;

/// Containers a video can come in. A file with one of these is media.
pub const VIDEO_EXTENSIONS: [&str; 17] = [
    "mkv", "mp4", "avi", "ts", "m2ts", "mov", "wmv", "m4v", "flv", "webm", "rmvb", "rm", "divx",
    "xvid", "mpg", "mpeg", "vob",
];

/// Extensions of files that are plainly not video. Placement leaves them alone.
const NOT_VIDEO_EXTENSIONS: [&str; 26] = [
    "srt", "sub", "idx", "ass", "ssa", "vtt", "smi", "nfo", "txt", "jpg", "jpeg", "png", "gif",
    "webp", "sfv", "md5", "sha1", "url", "exe", "bat", "zip", "rar", "7z", "nzb", "torrent",
    "par2",
];

/// Words that mark a video as something other than the title itself.
const EXTRA_WORDS: [&str; 4] = ["sample", "trailer", "extra", "extras"];

/// What kind of file a name is, judged by its name alone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileKind {
    /// A video; `ext` is the extension the placed file gets.
    Video { ext: String },
    /// Subtitles, images, checksums and the like.
    NotVideo,
    /// A video whose name says it is a sample, a trailer or an extra.
    Extra,
}

/// Replaces the characters that cannot appear in a folder or file name with `_`
/// and trims it. An empty result, `.` and `..` become `_`, so a title can never
/// climb out of the folder it is placed in.
pub fn sanitize_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .collect();
    let trimmed = cleaned.trim();
    match trimmed {
        "" | "." | ".." => "_".to_owned(),
        other => other.to_owned(),
    }
}

/// A known video extension in lower case; anything else becomes `mkv`.
pub fn normalize_video_extension(ext: &str) -> String {
    let lower = ext.to_lowercase();
    if VIDEO_EXTENSIONS.contains(&lower.as_str()) {
        lower
    } else {
        "mkv".to_owned()
    }
}

/// The part of a file name after its last dot, lower case.
fn extension_of(name: &str) -> Option<String> {
    let base = name.rsplit('/').next().unwrap_or(name);
    let (stem, ext) = base.rsplit_once('.')?;
    (!stem.is_empty() && !ext.is_empty()).then(|| ext.to_lowercase())
}

/// True when a word of the name (split on anything that is not a letter or a
/// digit) is one of [`EXTRA_WORDS`]. Whole words only: "Extraordinary" is a title.
fn has_extra_word(name: &str) -> bool {
    let base = name.rsplit('/').next().unwrap_or(name).to_lowercase();
    base.split(|c: char| !c.is_alphanumeric())
        .any(|word| EXTRA_WORDS.contains(&word))
}

/// Judges a file by its name. A name with no extension, or an unknown one, is
/// taken for a video, as the legacy code did for hosted files (rule 4).
pub fn classify(name: &str) -> FileKind {
    let ext = extension_of(name);
    if let Some(ext) = &ext {
        if NOT_VIDEO_EXTENSIONS.contains(&ext.as_str()) {
            return FileKind::NotVideo;
        }
    }
    if has_extra_word(name) {
        return FileKind::Extra;
    }
    FileKind::Video {
        ext: normalize_video_extension(ext.as_deref().unwrap_or("")),
    }
}

/// Season and episode written in a file name as `S01E02`, `s1e2`, `S01.E02`,
/// `S01 - E02`: the first match of `s(\d{1,2})[ ._-]*e(\d{1,3})`, any case.
/// `1x02` is not recognised, and `S01E01E02` yields the first episode only
/// (`specs/placement-import.md` rule 67).
pub fn episode_number(name: &str) -> Option<(u32, u32)> {
    let base = name.rsplit('/').next().unwrap_or(name).as_bytes();
    (0..base.len()).find_map(|start| episode_at(base, start))
}

/// Resolves `(season, episode)` for a file inside a season pack, trying strict
/// `SxxEyy` first and falling back to season-context parsing (`E01`, `EP02`,
/// `Tap 03`, `Show - 04`, `05.mkv`).
pub fn episode_number_for_season(name: &str, expected_season: u32) -> Option<(u32, u32)> {
    if let Some(pair) = episode_number(name) {
        return Some(pair);
    }
    let (season_opt, episodes) =
        crate::domain::release::file_select::parse_episode_coordinates(name)?;
    let ep = episodes.first().copied()?;
    let season = season_opt
        .or_else(|| crate::domain::release::file_select::explicit_season_in_path(name))
        .unwrap_or(expected_season);
    Some((season, ep))
}

fn episode_at(bytes: &[u8], start: usize) -> Option<(u32, u32)> {
    if !bytes.get(start)?.eq_ignore_ascii_case(&b's') {
        return None;
    }
    let digits_from = start + 1;
    let season_digits = run_of_digits(bytes, digits_from, 2);
    // `\d{1,2}` takes two digits if it can and one if two do not lead to a match.
    for len in (1..=season_digits).rev() {
        let mut at = digits_from + len;
        while matches!(bytes.get(at), Some(b' ' | b'.' | b'_' | b'-')) {
            at += 1;
        }
        if !bytes.get(at).is_some_and(|b| b.eq_ignore_ascii_case(&b'e')) {
            continue;
        }
        let episode_digits = run_of_digits(bytes, at + 1, 3);
        if episode_digits == 0 {
            continue;
        }
        let season = number(bytes, digits_from, len)?;
        let episode = number(bytes, at + 1, episode_digits)?;
        return Some((season, episode));
    }
    None
}

fn run_of_digits(bytes: &[u8], from: usize, at_most: usize) -> usize {
    bytes
        .iter()
        .skip(from)
        .take(at_most)
        .take_while(|b| b.is_ascii_digit())
        .count()
}

fn number(bytes: &[u8], from: usize, len: usize) -> Option<u32> {
    std::str::from_utf8(bytes.get(from..from + len)?)
        .ok()?
        .parse()
        .ok()
}

/// Formats a media title for folder/file naming: converts spaced colons
/// (`": "` / `" : "`) to `" - "` (Sonarr/Radarr smart colon replacement),
/// trims trailing colons, turns in-word colons (e.g. `"Re:Zero"`) into `"-"`,
/// and passes the result through [`sanitize_name`].
pub fn sanitize_title(title: &str) -> String {
    let trimmed = title.trim();
    let mut normalized = String::with_capacity(trimmed.len() + 4);
    let mut chars = trimmed.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == ':' {
            let mut had_space_after = false;
            while chars.peek().is_some_and(|c| c.is_whitespace()) {
                had_space_after = true;
                chars.next();
            }
            if chars.peek().is_none() {
                while normalized.ends_with(char::is_whitespace) {
                    normalized.pop();
                }
                continue;
            }
            if normalized.trim().is_empty() {
                normalized.clear();
                continue;
            }
            if had_space_after {
                while normalized.ends_with(char::is_whitespace) {
                    normalized.pop();
                }
                normalized.push_str(" - ");
            } else {
                normalized.push('-');
            }
        } else {
            normalized.push(ch);
        }
    }
    sanitize_name(&normalized)
}

/// `Title (Year)`, or `Title` when the year is unknown or already present in the
/// title. Colons follow smart replacement before remaining illegal path characters
/// are sanitised.
pub fn title_with_year(title: &str, year: Option<u16>) -> String {
    let clean = sanitize_title(title);
    match year {
        Some(year) => {
            let suffix = format!(" ({year})");
            let token = format!(" ({year}) ");
            if clean.ends_with(&suffix) || clean.contains(&token) {
                clean
            } else {
                format!("{clean} ({year})")
            }
        }
        None => clean,
    }
}

/// The folder of a movie: `[Collection/]Title (Year)`. A blank title becomes
/// `Unknown Movie`.
pub fn movie_folder(title: &str, year: Option<u16>, collection: Option<&str>) -> PathBuf {
    let name = if title.trim().is_empty() {
        "Unknown Movie".to_owned()
    } else {
        title_with_year(title, year)
    };
    match collection.filter(|c| !c.trim().is_empty()) {
        Some(collection) => PathBuf::from(sanitize_name(collection)).join(name),
        None => PathBuf::from(name),
    }
}

/// The folder of a series: `Title (Year)`. A blank title becomes `Unknown Series`.
pub fn series_folder(title: &str, year: Option<u16>) -> String {
    if title.trim().is_empty() {
        "Unknown Series".to_owned()
    } else {
        title_with_year(title, year)
    }
}

/// `Season 3`.
pub fn season_folder(season: u32) -> String {
    format!("Season {season}")
}

/// The file name of a movie: `Title (Year).ext`.
pub fn movie_file_name(title: &str, year: Option<u16>, ext: &str) -> String {
    let stem = if title.trim().is_empty() {
        "Unknown Movie".to_owned()
    } else {
        title_with_year(title, year)
    };
    format!("{stem}.{ext}")
}

/// The file name of an episode: `Title (Year) - S01E02.ext`.
pub fn episode_file_name(
    title: &str,
    year: Option<u16>,
    season: u32,
    episode: u32,
    ext: &str,
) -> String {
    let stem = if title.trim().is_empty() {
        "Unknown Series".to_owned()
    } else {
        title_with_year(title, year)
    };
    format!("{stem} - S{season:02}E{episode:02}.{ext}")
}

/// A file name from an acquisition as a relative path that stays inside its
/// folder. A leading `/` is dropped (rule 9); `..` and empty names are refused.
pub fn safe_relative(name: &str) -> Result<PathBuf, CoreError> {
    let trimmed = name.trim_start_matches('/');
    let mut clean = PathBuf::new();
    for component in Path::new(trimmed).components() {
        match component {
            Component::Normal(part) if !part.to_string_lossy().contains('\0') => {
                clean.push(part);
            }
            Component::CurDir => {}
            _ => {
                return Err(CoreError::invalid(format!(
                    "The file name \"{name}\" would leave its folder."
                )))
            }
        }
    }
    if clean.as_os_str().is_empty() {
        return Err(CoreError::invalid("A file name is empty."));
    }
    Ok(clean)
}

/// True when `path` is `root` followed only by plain names: no `..`, no way out.
pub fn is_inside(root: &Path, path: &Path) -> bool {
    path.strip_prefix(root).is_ok_and(|rest| {
        rest.components().next().is_some()
            && rest.components().all(|c| matches!(c, Component::Normal(_)))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitising_replaces_the_nine_characters_and_trims() {
        assert_eq!(
            sanitize_name(" Face/Off: The *Movie*? "),
            "Face_Off_ The _Movie__"
        );
        assert_eq!(sanitize_name("a\\b\"c<d>e|f"), "a_b_c_d_e_f");
        assert_eq!(sanitize_name("tab\there"), "tab_here");
    }

    #[test]
    fn a_title_can_never_be_a_path_step() {
        for title in ["", "   ", ".", ".."] {
            assert_eq!(sanitize_name(title), "_", "{title:?}");
        }
        assert_eq!(sanitize_name("../../etc"), ".._.._etc");
    }

    #[test]
    fn extensions_are_normalised_to_known_video_containers() {
        assert_eq!(normalize_video_extension("MKV"), "mkv");
        assert_eq!(normalize_video_extension("Mp4"), "mp4");
        assert_eq!(normalize_video_extension("flasharr"), "mkv");
        assert_eq!(normalize_video_extension(""), "mkv");
        for ext in VIDEO_EXTENSIONS {
            assert_eq!(normalize_video_extension(ext), ext);
        }
    }

    #[test]
    fn files_are_classified_by_name() {
        let video = |ext: &str| FileKind::Video { ext: ext.into() };
        assert_eq!(classify("Show.S01E01.MKV"), video("mkv"));
        assert_eq!(classify("Movie.2010.1080p"), video("mkv"));
        assert_eq!(classify("noextension"), video("mkv"));
        assert_eq!(classify("Show.S01E01.srt"), FileKind::NotVideo);
        assert_eq!(classify("cover.JPG"), FileKind::NotVideo);
        assert_eq!(classify("sample.mkv"), FileKind::Extra);
        assert_eq!(classify("Movie-Trailer.mp4"), FileKind::Extra);
        assert_eq!(classify("Show/Extras/Making of.mkv"), video("mkv"));
        assert_eq!(classify("Show/Show.extra.mkv"), FileKind::Extra);
    }

    #[test]
    fn extra_words_match_whole_words_only() {
        for title in [
            "Extraordinary.S01E01.mkv",
            "Samplerate.2020.mkv",
            "Trailers.of.Doom.mkv",
        ] {
            assert!(matches!(classify(title), FileKind::Video { .. }), "{title}");
        }
    }

    #[test]
    fn episode_numbers_follow_the_legacy_pattern() {
        for (name, expected) in [
            ("Show.S01E01.mkv", Some((1, 1))),
            ("show.s1e2.mkv", Some((1, 2))),
            ("Show S01.E02.mkv", Some((1, 2))),
            ("Show S01 - E03.mkv", Some((1, 3))),
            ("Show_S12_E123.mkv", Some((12, 123))),
            ("Show.S01E01E02.mkv", Some((1, 1))),
            ("Show.S010E01.mkv", None),
            ("Show.1x02.mkv", None),
            ("Season 1 Episode 2.mkv", None),
            ("Show.mkv", None),
            ("Show.S01.mkv", None),
            ("dir/Show.S03E04.mkv", Some((3, 4))),
        ] {
            assert_eq!(episode_number(name), expected, "{name}");
        }
    }

    #[test]
    fn movie_and_series_names_follow_the_rules() {
        assert_eq!(
            movie_folder("Inception", Some(2010), None),
            PathBuf::from("Inception (2010)")
        );
        assert_eq!(
            movie_folder("Inception", None, None),
            PathBuf::from("Inception")
        );
        assert_eq!(
            movie_folder("Iron Man", Some(2008), Some("Marvel: Phase 1")),
            PathBuf::from("Marvel_ Phase 1/Iron Man (2008)")
        );
        assert_eq!(
            movie_folder("  ", Some(2000), None),
            PathBuf::from("Unknown Movie")
        );
        assert_eq!(
            series_folder("Breaking Bad", Some(2008)),
            "Breaking Bad (2008)"
        );
        assert_eq!(series_folder("", None), "Unknown Series");
        assert_eq!(season_folder(3), "Season 3");
        assert_eq!(
            movie_file_name("Inception", Some(2010), "mkv"),
            "Inception (2010).mkv"
        );
        assert_eq!(
            episode_file_name("Breaking Bad", Some(2008), 1, 2, "mp4"),
            "Breaking Bad (2008) - S01E02.mp4"
        );
        assert_eq!(
            episode_file_name("Show", None, 12, 103, "mkv"),
            "Show - S12E103.mkv"
        );
    }

    #[test]
    fn a_title_with_a_slash_is_one_folder_level_and_one_file_name() {
        let folder = movie_folder("Face/Off", Some(1997), None);
        assert_eq!(folder.components().count(), 1);
        assert_eq!(folder, PathBuf::from("Face_Off (1997)"));
        assert_eq!(
            movie_file_name("Face/Off", Some(1997), "mkv"),
            "Face_Off (1997).mkv"
        );
        assert!(!episode_file_name("AC/DC", None, 1, 1, "mkv").contains('/'));
    }

    #[test]
    fn file_names_stay_inside_their_folder() {
        assert_eq!(
            safe_relative("/Show/ep1.mkv").unwrap(),
            PathBuf::from("Show/ep1.mkv")
        );
        assert_eq!(safe_relative("./a.mkv").unwrap(), PathBuf::from("a.mkv"));
        for bad in ["", "/", "../a.mkv", "a/../../b.mkv", "a/..", "a\0b"] {
            assert!(safe_relative(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn title_with_year_prevents_double_year_and_formats_colons_smartly() {
        assert_eq!(title_with_year("Bluey (2018)", Some(2018)), "Bluey (2018)");
        assert_eq!(title_with_year("Bluey (2018) ", Some(2018)), "Bluey (2018)");
        assert_eq!(
            title_with_year("The Office (2005) (US)", Some(2005)),
            "The Office (2005) (US)"
        );
        assert_eq!(
            title_with_year("The Office (US)", Some(2005)),
            "The Office (US) (2005)"
        );
        assert_eq!(
            title_with_year("Title (2017)", Some(2018)),
            "Title (2017) (2018)"
        );
        assert_eq!(title_with_year("1984", Some(1984)), "1984 (1984)");

        assert_eq!(
            title_with_year("The Walking Dead: Dead City", Some(2023)),
            "The Walking Dead - Dead City (2023)"
        );
        assert_eq!(
            title_with_year("Doraemon: Nobita's Dinosaur", Some(2006)),
            "Doraemon - Nobita's Dinosaur (2006)"
        );
        assert_eq!(
            title_with_year("Title : Subtitle", Some(2020)),
            "Title - Subtitle (2020)"
        );
        assert_eq!(title_with_year("Title:", Some(2020)), "Title (2020)");
        assert_eq!(title_with_year("Re:Zero", Some(2016)), "Re-Zero (2016)");
        assert_eq!(title_with_year("12:01", Some(1993)), "12-01 (1993)");
        assert_eq!(
            title_with_year("Steins;Gate", Some(2011)),
            "Steins;Gate (2011)"
        );
        assert_eq!(
            episode_file_name("Bluey (2018)", Some(2018), 1, 1, "mkv"),
            "Bluey (2018) - S01E01.mkv"
        );
        assert_eq!(
            movie_folder("Doraemon: Nobita's Dinosaur", Some(2006), None),
            PathBuf::from("Doraemon - Nobita's Dinosaur (2006)")
        );
    }

    #[test]
    fn is_inside_accepts_only_plain_descendants() {
        let root = Path::new("/media/Movies");
        assert!(is_inside(
            root,
            Path::new("/media/Movies/A (2000)/A (2000).mkv")
        ));
        assert!(!is_inside(root, Path::new("/media/Movies")));
        assert!(!is_inside(root, Path::new("/media/Other/a.mkv")));
        assert!(!is_inside(root, Path::new("/media/Movies/../Other/a.mkv")));
        assert!(!is_inside(root, Path::new("/media/Movies2/a.mkv")));
    }
}
