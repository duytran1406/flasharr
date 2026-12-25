//! Jellyfin / Plex / Emby / Sonarr / Radarr compatible library folder and
//! media filename formatting engine.
//!
//! Supports brace tokens `{title}`, `{year}`, `{season}`, `{season:02}`,
//! `{episode}`, `{episode:02}` (including multi-episode `S01E01-E02`),
//! `{episode_title}`, `{quality}`, `{tmdb}`, `{tvdb}`, `{viet_tags}`,
//! automatic `[VietDub]` / `[VietSub]` badges when present, Season 0
//! `Specials` handling, and cross-platform (Linux / macOS / Windows SMB)
//! filename sanitization.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::profiles::QualityRung;
use crate::domain::release::smart_parse;

/// Known video container extensions preserved in lowercase.
const KNOWN_VIDEO_EXTENSIONS: [&str; 17] = [
    "mkv", "mp4", "avi", "ts", "m2ts", "mov", "wmv", "m4v", "flv", "webm", "rmvb", "rm", "divx",
    "xvid", "mpg", "mpeg", "vob",
];

/// Windows / SMB reserved device names (case-insensitive).
const WINDOWS_RESERVED_NAMES: [&str; 22] = [
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

/// Configurable folder and filename templates for Movies and TV Series.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NamingConfig {
    #[serde(default = "default_movie_folder_template")]
    pub movie_folder_template: String,
    #[serde(default = "default_movie_file_template")]
    pub movie_file_template: String,
    #[serde(default = "default_series_folder_template")]
    pub series_folder_template: String,
    #[serde(default = "default_season_folder_template")]
    pub season_folder_template: String,
    #[serde(default = "default_specials_folder_name")]
    pub specials_folder_name: String,
    #[serde(default = "default_episode_file_template")]
    pub episode_file_template: String,
    #[serde(default = "default_true")]
    pub include_viet_tags: bool,
}

fn default_true() -> bool {
    true
}

fn default_movie_folder_template() -> String {
    "{title} ({year}) {tmdb-{tmdb}}".to_owned()
}

fn default_movie_file_template() -> String {
    "{title} ({year}) [{quality}]".to_owned()
}

fn default_series_folder_template() -> String {
    "{title} ({year}) {tvdb-{tvdb}}".to_owned()
}

fn default_season_folder_template() -> String {
    "Season {season:02}".to_owned()
}

fn default_specials_folder_name() -> String {
    "Specials".to_owned()
}

fn default_episode_file_template() -> String {
    "{title} ({year}) - S{season:02}E{episode:02} - {episode_title} [{quality}]".to_owned()
}

impl Default for NamingConfig {
    fn default() -> Self {
        Self {
            movie_folder_template: default_movie_folder_template(),
            movie_file_template: default_movie_file_template(),
            series_folder_template: default_series_folder_template(),
            season_folder_template: default_season_folder_template(),
            specials_folder_name: default_specials_folder_name(),
            episode_file_template: default_episode_file_template(),
            include_viet_tags: true,
        }
    }
}

/// Metadata inputs used to format a movie folder and filename.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MovieNaming<'a> {
    pub title: &'a str,
    pub year: Option<u16>,
    pub tmdb_id: Option<u32>,
    pub collection: Option<&'a str>,
    pub quality: Option<&'a str>,
    pub viet_dub: bool,
    pub viet_sub: bool,
    pub extension: &'a str,
}

impl<'a> MovieNaming<'a> {
    /// Creates a movie naming request with title and file extension.
    pub fn new(title: &'a str, extension: &'a str) -> Self {
        Self {
            title,
            year: None,
            tmdb_id: None,
            collection: None,
            quality: None,
            viet_dub: false,
            viet_sub: false,
            extension,
        }
    }

    pub fn with_year(mut self, year: u16) -> Self {
        self.year = Some(year);
        self
    }

    pub fn with_tmdb_id(mut self, tmdb_id: u32) -> Self {
        self.tmdb_id = Some(tmdb_id);
        self
    }

    pub fn with_collection(mut self, collection: &'a str) -> Self {
        self.collection = Some(collection);
        self
    }

    pub fn with_quality(mut self, quality: &'a str) -> Self {
        self.quality = Some(quality);
        self
    }

    pub fn with_viet_dub(mut self, viet_dub: bool) -> Self {
        self.viet_dub = viet_dub;
        self
    }

    pub fn with_viet_sub(mut self, viet_sub: bool) -> Self {
        self.viet_sub = viet_sub;
        self
    }
}

/// Metadata inputs used to format a TV series episode path and filename.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EpisodeNaming<'a> {
    pub series_title: &'a str,
    pub year: Option<u16>,
    pub tvdb_id: Option<u32>,
    pub tmdb_id: Option<u32>,
    pub season: u32,
    pub episodes: Vec<u32>,
    pub episode_title: Option<&'a str>,
    pub quality: Option<&'a str>,
    pub viet_dub: bool,
    pub viet_sub: bool,
    pub season_folder: bool,
    pub extension: &'a str,
}

impl<'a> EpisodeNaming<'a> {
    /// Single-episode naming builder (`S01E02`, or `S00E01` when `season == 0`).
    pub fn single(series_title: &'a str, season: u32, episode: u32, extension: &'a str) -> Self {
        Self {
            series_title,
            year: None,
            tvdb_id: None,
            tmdb_id: None,
            season,
            episodes: vec![episode],
            episode_title: None,
            quality: None,
            viet_dub: false,
            viet_sub: false,
            season_folder: true,
            extension,
        }
    }

    /// Multi-episode naming builder (`S01E01-E02`).
    pub fn multi(
        series_title: &'a str,
        season: u32,
        episodes: Vec<u32>,
        extension: &'a str,
    ) -> Self {
        Self {
            episodes,
            ..Self::single(series_title, season, 1, extension)
        }
    }

    pub fn with_year(mut self, year: u16) -> Self {
        self.year = Some(year);
        self
    }

    pub fn with_tvdb_id(mut self, tvdb_id: u32) -> Self {
        self.tvdb_id = Some(tvdb_id);
        self
    }

    pub fn with_tmdb_id(mut self, tmdb_id: u32) -> Self {
        self.tmdb_id = Some(tmdb_id);
        self
    }

    pub fn with_episode_title(mut self, episode_title: &'a str) -> Self {
        self.episode_title = Some(episode_title);
        self
    }

    pub fn with_quality(mut self, quality: &'a str) -> Self {
        self.quality = Some(quality);
        self
    }

    pub fn with_viet_dub(mut self, viet_dub: bool) -> Self {
        self.viet_dub = viet_dub;
        self
    }

    pub fn with_viet_sub(mut self, viet_sub: bool) -> Self {
        self.viet_sub = viet_sub;
        self
    }

    pub fn with_season_folder(mut self, season_folder: bool) -> Self {
        self.season_folder = season_folder;
        self
    }
}

/// Extracted release badges `(quality_label, viet_dub, viet_sub, extension)` from a raw filename.
pub fn parse_release_naming_hints(release_filename: &str) -> (Option<String>, bool, bool, String) {
    let parsed = smart_parse(release_filename);
    let quality = QualityRung::from_parsed(&parsed, None).map(|q| q.as_str().to_owned());
    let ext = extract_normalized_extension(release_filename);
    (quality, parsed.viet_dub, parsed.viet_sub, ext)
}

/// Sanitizes a single path component for Linux, macOS, and Windows/SMB filesystems.
pub fn sanitize_filename(raw: &str) -> String {
    // Convert ": " title separators into clean " - " dashes before character scrubbing.
    let colon_spaced = raw.replace(": ", " - ");
    let mut scrubbed = String::with_capacity(colon_spaced.len());
    for ch in colon_spaced.chars() {
        match ch {
            '/' | '\\' | ':' => scrubbed.push('-'),
            '*' | '?' | '"' | '<' | '>' | '|' => {}
            c if c.is_control() => scrubbed.push(' '),
            c => scrubbed.push(c),
        }
    }

    let collapsed = collapse_spaces(&scrubbed);
    let trimmed = collapsed
        .trim_matches(|c: char| c.is_whitespace() || c == '.')
        .trim();

    if trimmed.is_empty() {
        return "_".to_owned();
    }

    let stem_upper = trimmed
        .split('.')
        .next()
        .unwrap_or(trimmed)
        .trim()
        .to_ascii_uppercase();
    if WINDOWS_RESERVED_NAMES.contains(&stem_upper.as_str()) {
        return format!("_{trimmed}");
    }
    trimmed.to_owned()
}

/// Formats a Jellyfin/Plex/Radarr-compatible movie folder name using default rules:
/// e.g. `"Dune - Part Two (2024) {tmdb-693134}"` or `"Inception (2010)"`.
pub fn movie_folder_name(title: &str, year: Option<u16>, tmdb_id: Option<u32>) -> String {
    let naming = MovieNaming {
        title,
        year,
        tmdb_id,
        collection: None,
        quality: None,
        viet_dub: false,
        viet_sub: false,
        extension: "mkv",
    };
    movie_folder_name_with_config(&naming, &NamingConfig::default())
}

/// Formats a movie folder name using a custom [`NamingConfig`].
pub fn movie_folder_name_with_config(movie: &MovieNaming<'_>, config: &NamingConfig) -> String {
    let clean_title = clean_or_fallback(movie.title, "Unknown Movie");
    let tokens = TokenValues {
        title: &clean_title,
        year: movie.year,
        season: None,
        episodes: &[],
        episode_title: None,
        quality: movie.quality,
        tmdb_id: movie.tmdb_id,
        tvdb_id: None,
        viet_dub: false,
        viet_sub: false,
    };
    let rendered = render_template(&config.movie_folder_template, &tokens);
    let sanitized = sanitize_filename(&rendered);
    if sanitized == "_" {
        "Unknown Movie".to_owned()
    } else {
        sanitized
    }
}

/// Formats a Jellyfin/Plex/Sonarr-compatible series folder name using default rules:
/// e.g. `"Breaking Bad (2008) {tvdb-81189}"` (falling back to `{tmdb-...}` when `tvdb_id` is `None`).
pub fn series_folder_name(
    title: &str,
    year: Option<u16>,
    tvdb_id: Option<u32>,
    tmdb_id: Option<u32>,
) -> String {
    series_folder_name_with_config(title, year, tvdb_id, tmdb_id, &NamingConfig::default())
}

/// Formats a series folder name using a custom [`NamingConfig`].
pub fn series_folder_name_with_config(
    title: &str,
    year: Option<u16>,
    tvdb_id: Option<u32>,
    tmdb_id: Option<u32>,
    config: &NamingConfig,
) -> String {
    let clean_title = clean_or_fallback(title, "Unknown Series");
    // When using `{tvdb-{tvdb}}` and only a TMDB id is known, emit `{tmdb-<id>}` automatically.
    let template = if tvdb_id.is_none()
        && tmdb_id.is_some()
        && config.series_folder_template.contains("{tvdb}")
        && !config.series_folder_template.contains("{tmdb}")
    {
        config
            .series_folder_template
            .replace("{tvdb-{tvdb}}", "{tmdb-{tmdb}}")
            .replace("[tvdb-{tvdb}]", "[tmdb-{tmdb}]")
            .replace("[tvdbid-{tvdb}]", "[tmdbid-{tmdb}]")
    } else {
        config.series_folder_template.clone()
    };

    let tokens = TokenValues {
        title: &clean_title,
        year,
        season: None,
        episodes: &[],
        episode_title: None,
        quality: None,
        tmdb_id,
        tvdb_id,
        viet_dub: false,
        viet_sub: false,
    };
    let rendered = render_template(&template, &tokens);
    let sanitized = sanitize_filename(&rendered);
    if sanitized == "_" {
        "Unknown Series".to_owned()
    } else {
        sanitized
    }
}

/// Formats a season subfolder name (`"Specials"` for Season 0, `"Season 01"` for Season 1).
pub fn season_folder_name(season: u32, config: &NamingConfig) -> String {
    if season == 0 {
        let specials = sanitize_filename(&config.specials_folder_name);
        return if specials == "_" {
            "Specials".to_owned()
        } else {
            specials
        };
    }
    let tokens = TokenValues {
        title: "",
        year: None,
        season: Some(season),
        episodes: &[],
        episode_title: None,
        quality: None,
        tmdb_id: None,
        tvdb_id: None,
        viet_dub: false,
        viet_sub: false,
    };
    let rendered = render_template(&config.season_folder_template, &tokens);
    let sanitized = sanitize_filename(&rendered);
    if sanitized == "_" {
        format!("Season {season:02}")
    } else {
        sanitized
    }
}

/// Formats the movie filename (including `[VietDub]`/`[VietSub]` tags and normalized extension).
pub fn format_movie_filename(movie: &MovieNaming<'_>, config: &NamingConfig) -> String {
    let clean_title = clean_or_fallback(movie.title, "Unknown Movie");
    let template_has_viet = config.movie_file_template.contains("{viet_tags}");
    let tokens = TokenValues {
        title: &clean_title,
        year: movie.year,
        season: None,
        episodes: &[],
        episode_title: None,
        quality: movie.quality,
        tmdb_id: movie.tmdb_id,
        tvdb_id: None,
        viet_dub: config.include_viet_tags && movie.viet_dub,
        viet_sub: config.include_viet_tags && movie.viet_sub,
    };
    let mut stem = render_template(&config.movie_file_template, &tokens);
    if config.include_viet_tags && !template_has_viet {
        append_viet_tags(&mut stem, movie.viet_dub, movie.viet_sub);
    }
    let safe_stem = sanitize_filename(&stem);
    let final_stem = if safe_stem == "_" {
        "Unknown Movie"
    } else {
        safe_stem.as_str()
    };
    let ext = normalize_extension(movie.extension);
    format!("{final_stem}.{ext}")
}

/// Formats the full target movie path under `root`:
/// `<root>/[<collection>/]<movie_folder>/<movie_filename>`.
pub fn format_movie_path(root: &Path, movie: &MovieNaming<'_>, config: &NamingConfig) -> PathBuf {
    let mut path = root.to_path_buf();
    if let Some(collection) = movie.collection.map(str::trim).filter(|c| !c.is_empty()) {
        let safe_col = sanitize_filename(collection);
        if safe_col != "_" {
            path.push(safe_col);
        }
    }
    path.push(movie_folder_name_with_config(movie, config));
    path.push(format_movie_filename(movie, config));
    path
}

/// Formats the TV episode filename (single-episode `S01E02`, multi-episode `S01E01-E02`, or special `S00E01`).
pub fn format_episode_filename(episode: &EpisodeNaming<'_>, config: &NamingConfig) -> String {
    let clean_title = clean_or_fallback(episode.series_title, "Unknown Series");
    let clean_ep_title = episode
        .episode_title
        .map(sanitize_filename)
        .filter(|s| s != "_");
    let normalized_eps = normalize_episode_numbers(&episode.episodes);
    let template_has_viet = config.episode_file_template.contains("{viet_tags}");

    let tokens = TokenValues {
        title: &clean_title,
        year: episode.year,
        season: Some(episode.season),
        episodes: &normalized_eps,
        episode_title: clean_ep_title.as_deref(),
        quality: episode.quality,
        tmdb_id: episode.tmdb_id,
        tvdb_id: episode.tvdb_id,
        viet_dub: config.include_viet_tags && episode.viet_dub,
        viet_sub: config.include_viet_tags && episode.viet_sub,
    };
    let mut stem = render_template(&config.episode_file_template, &tokens);
    if config.include_viet_tags && !template_has_viet {
        append_viet_tags(&mut stem, episode.viet_dub, episode.viet_sub);
    }
    let safe_stem = sanitize_filename(&stem);
    let final_stem = if safe_stem == "_" {
        "Unknown Series"
    } else {
        safe_stem.as_str()
    };
    let ext = normalize_extension(episode.extension);
    format!("{final_stem}.{ext}")
}

/// Formats the full target episode path under `root`:
/// `<root>/<series_folder>/[Season XX | Specials/]<episode_filename>`.
pub fn format_episode_path(
    root: &Path,
    episode: &EpisodeNaming<'_>,
    config: &NamingConfig,
) -> PathBuf {
    let mut path = root.to_path_buf();
    path.push(series_folder_name_with_config(
        episode.series_title,
        episode.year,
        episode.tvdb_id,
        episode.tmdb_id,
        config,
    ));
    if episode.season_folder {
        path.push(season_folder_name(episode.season, config));
    }
    path.push(format_episode_filename(episode, config));
    path
}

struct TokenValues<'a> {
    title: &'a str,
    year: Option<u16>,
    season: Option<u32>,
    episodes: &'a [u32],
    episode_title: Option<&'a str>,
    quality: Option<&'a str>,
    tmdb_id: Option<u32>,
    tvdb_id: Option<u32>,
    viet_dub: bool,
    viet_sub: bool,
}

fn render_template(template: &str, values: &TokenValues<'_>) -> String {
    let year_str = values
        .year
        .filter(|y| {
            let suffix = format!(" ({y})");
            let token = format!(" ({y}) ");
            !(values.title.ends_with(&suffix) || values.title.contains(&token))
        })
        .map(|y| y.to_string())
        .unwrap_or_default();
    let season_raw = values.season.map(|s| s.to_string()).unwrap_or_default();
    let season_pad = values.season.map(|s| format!("{s:02}")).unwrap_or_default();
    let ep_raw = format_episode_span(values.episodes, false);
    let ep_pad = format_episode_span(values.episodes, true);
    let ep_title = values.episode_title.unwrap_or("").trim();
    let quality = values
        .quality
        .map(str::trim)
        .filter(|q| !q.is_empty())
        .map(sanitize_filename)
        .filter(|q| q != "_")
        .unwrap_or_default();
    let tmdb = values.tmdb_id.map(|id| id.to_string()).unwrap_or_default();
    let tvdb = values.tvdb_id.map(|id| id.to_string()).unwrap_or_default();
    let viet = viet_badge_string(values.viet_dub, values.viet_sub);

    let out = template
        .replace("{title}", values.title)
        .replace("{year}", &year_str)
        .replace("{season:02}", &season_pad)
        .replace("{season}", &season_raw)
        .replace("{episode:02}", &ep_pad)
        .replace("{episode}", &ep_raw)
        .replace("{episode_title}", ep_title)
        .replace("{quality}", &quality)
        .replace("{tmdb}", &tmdb)
        .replace("{tvdb}", &tvdb)
        .replace("{viet_tags}", &viet);

    cleanup_rendered_stem(&out)
}

fn cleanup_rendered_stem(raw: &str) -> String {
    let mut s = raw.to_owned();
    for empty_tag in [
        "{tmdb-}",
        "{tmdbid-}",
        "[tmdb-]",
        "[tmdbid-]",
        "{tvdb-}",
        "{tvdbid-}",
        "[tvdb-]",
        "[tvdbid-]",
        "()",
        "[]",
        "{}",
    ] {
        s = s.replace(empty_tag, "");
    }
    // Remove dangling dash before bracketed tags when an optional middle field (like `{episode_title}`) was absent.
    for (pattern, replacement) in [
        (" -  [", " ["),
        (" - [", ""),
        (" -  (", " ("),
        (" -  {", " {"),
    ] {
        if pattern == " - [" {
            // Only strip `" - ["` when it came from `" -  ["` (handled above); keep explicit `" - [tag]"`.
            continue;
        }
        while s.contains(pattern) {
            s = s.replace(pattern, replacement);
        }
    }
    while s.contains(" -  - ") {
        s = s.replace(" -  - ", " - ");
    }
    while s.contains(" - - ") {
        s = s.replace(" - - ", " - ");
    }
    let collapsed = collapse_spaces(&s);
    collapsed
        .trim()
        .trim_end_matches(" -")
        .trim_start_matches("- ")
        .trim()
        .to_owned()
}

fn normalize_episode_numbers(episodes: &[u32]) -> Vec<u32> {
    if episodes.is_empty() {
        return vec![1];
    }
    let mut sorted = episodes.to_vec();
    sorted.sort_unstable();
    sorted.dedup();
    sorted
}

fn format_episode_span(episodes: &[u32], zero_pad: bool) -> String {
    let fmt_one = |ep: u32| {
        if zero_pad {
            format!("{ep:02}")
        } else {
            ep.to_string()
        }
    };
    let Some(&first) = episodes.first() else {
        return String::new();
    };
    if episodes.len() == 1 {
        return fmt_one(first);
    }
    let last = episodes.last().copied().unwrap_or(first);
    let is_contiguous = episodes
        .windows(2)
        .all(|pair| matches!(pair, [a, b] if *b == a.saturating_add(1)));
    if is_contiguous {
        format!("{}-E{}", fmt_one(first), fmt_one(last))
    } else {
        let mut out = fmt_one(first);
        for &ep in episodes.iter().skip(1) {
            out.push('E');
            out.push_str(&fmt_one(ep));
        }
        out
    }
}

fn viet_badge_string(viet_dub: bool, viet_sub: bool) -> String {
    match (viet_dub, viet_sub) {
        (true, true) => "[VietDub] [VietSub]".to_owned(),
        (true, false) => "[VietDub]".to_owned(),
        (false, true) => "[VietSub]".to_owned(),
        (false, false) => String::new(),
    }
}

fn append_viet_tags(stem: &mut String, viet_dub: bool, viet_sub: bool) {
    let badge = viet_badge_string(viet_dub, viet_sub);
    if !badge.is_empty() {
        if !stem.ends_with(' ') && !stem.is_empty() {
            stem.push(' ');
        }
        stem.push_str(&badge);
    }
}

fn clean_or_fallback(raw: &str, fallback: &str) -> String {
    if raw.trim().is_empty() {
        return fallback.to_owned();
    }
    let sanitized = sanitize_filename(raw);
    if sanitized == "_" {
        fallback.to_owned()
    } else {
        sanitized
    }
}

fn normalize_extension(raw_ext: &str) -> String {
    let trimmed = raw_ext.trim().trim_start_matches('.').to_ascii_lowercase();
    if KNOWN_VIDEO_EXTENSIONS.contains(&trimmed.as_str()) {
        trimmed
    } else {
        "mkv".to_owned()
    }
}

fn extract_normalized_extension(filename: &str) -> String {
    let base = filename.rsplit(['/', '\\']).next().unwrap_or(filename);
    match base.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() => normalize_extension(ext),
        _ => "mkv".to_owned(),
    }
}

fn collapse_spaces(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut prev_space = false;
    for ch in input.chars() {
        if ch.is_whitespace() {
            if !prev_space {
                out.push(' ');
                prev_space = true;
            }
        } else {
            out.push(ch);
            prev_space = false;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn movie_folder_and_path_include_year_tmdb_quality_and_sanitize_colons() {
        let cfg = NamingConfig::default();
        let movie = MovieNaming::new("Dune: Part Two", "MKV")
            .with_year(2024)
            .with_tmdb_id(693134)
            .with_quality("WEB-DL-2160p");

        assert_eq!(
            movie_folder_name("Dune: Part Two", Some(2024), Some(693134)),
            "Dune - Part Two (2024) {tmdb-693134}"
        );
        assert_eq!(
            format_movie_path(Path::new("/movies"), &movie, &cfg),
            PathBuf::from(
                "/movies/Dune - Part Two (2024) {tmdb-693134}/Dune - Part Two (2024) [WEB-DL-2160p].mkv"
            )
        );
    }

    #[test]
    fn movie_path_supports_collection_viet_dub_viet_sub_and_missing_optional_fields() {
        let cfg = NamingConfig::default();
        let viet_movie = MovieNaming::new("Mai", ".mp4")
            .with_year(2024)
            .with_tmdb_id(1189927)
            .with_collection("Trấn Thành Collection")
            .with_quality("WEB-DL-1080p")
            .with_viet_dub(true)
            .with_viet_sub(true);

        assert_eq!(
            format_movie_path(Path::new("/data/movies"), &viet_movie, &cfg),
            PathBuf::from(
                "/data/movies/Trấn Thành Collection/Mai (2024) {tmdb-1189927}/Mai (2024) [WEB-DL-1080p] [VietDub] [VietSub].mp4"
            )
        );

        let minimal = MovieNaming::new("Inception", "");
        assert_eq!(
            format_movie_path(Path::new("/movies"), &minimal, &cfg),
            PathBuf::from("/movies/Inception/Inception.mkv")
        );
    }

    #[test]
    fn single_episode_formats_series_season_and_episode_cleanly() {
        let cfg = NamingConfig::default();
        let ep = EpisodeNaming::single("Breaking Bad", 1, 2, "mkv")
            .with_year(2008)
            .with_tvdb_id(81189)
            .with_episode_title("Cat's in the Bag...")
            .with_quality("Bluray-1080p")
            .with_viet_sub(true);

        assert_eq!(
            series_folder_name("Breaking Bad", Some(2008), Some(81189), None),
            "Breaking Bad (2008) {tvdb-81189}"
        );
        assert_eq!(
            format_episode_path(Path::new("/tv"), &ep, &cfg),
            PathBuf::from(
                "/tv/Breaking Bad (2008) {tvdb-81189}/Season 01/Breaking Bad (2008) - S01E02 - Cat's in the Bag [Bluray-1080p] [VietSub].mkv"
            )
        );
    }

    #[test]
    fn multi_episode_formats_contiguous_range_s01e01_e02_and_sorts_duplicates() {
        let cfg = NamingConfig::default();
        let multi_two = EpisodeNaming::multi("Avatar: The Last Airbender", 3, vec![2, 1, 2], "mkv")
            .with_year(2005)
            .with_tvdb_id(74852)
            .with_episode_title("Sozin's Comet")
            .with_quality("Bluray-1080p");

        assert_eq!(
            format_episode_path(Path::new("/tv"), &multi_two, &cfg),
            PathBuf::from(
                "/tv/Avatar - The Last Airbender (2005) {tvdb-74852}/Season 03/Avatar - The Last Airbender (2005) - S03E01-E02 - Sozin's Comet [Bluray-1080p].mkv"
            )
        );

        // Non-contiguous multi-episode does not invent missing middle episode
        let non_contig = EpisodeNaming::multi("Sketch Show", 1, vec![1, 3], "mkv");
        assert_eq!(
            format_episode_filename(&non_contig, &cfg),
            "Sketch Show - S01E01E03.mkv"
        );
    }

    #[test]
    fn special_season_zero_uses_specials_folder_and_s00e01_code() {
        let cfg = NamingConfig::default();
        let special = EpisodeNaming::single("Frieren: Beyond Journey's End", 0, 1, "mkv")
            .with_year(2023)
            .with_tvdb_id(424536)
            .with_episode_title("Mini Anime Special")
            .with_quality("WEB-DL-1080p")
            .with_viet_dub(true);

        assert_eq!(
            format_episode_path(Path::new("/tv"), &special, &cfg),
            PathBuf::from(
                "/tv/Frieren - Beyond Journey's End (2023) {tvdb-424536}/Specials/Frieren - Beyond Journey's End (2023) - S00E01 - Mini Anime Special [WEB-DL-1080p] [VietDub].mkv"
            )
        );
    }

    #[test]
    fn series_folder_falls_back_to_tmdb_tag_when_tvdb_absent_and_supports_flat_series_layout() {
        let cfg = NamingConfig::default();
        assert_eq!(
            series_folder_name("Squid Game", Some(2021), None, Some(93405)),
            "Squid Game (2021) {tmdb-93405}"
        );

        let flat_ep = EpisodeNaming::single("Squid Game", 2, 7, "mp4")
            .with_year(2021)
            .with_tmdb_id(93405)
            .with_season_folder(false)
            .with_quality("WEB-DL-2160p");
        assert_eq!(
            format_episode_path(Path::new("/tv"), &flat_ep, &cfg),
            PathBuf::from(
                "/tv/Squid Game (2021) {tmdb-93405}/Squid Game (2021) - S02E07 [WEB-DL-2160p].mp4"
            )
        );
    }

    #[test]
    fn cross_platform_sanitization_blocks_traversal_forbidden_chars_and_windows_reserved_names() {
        assert_eq!(sanitize_filename("Face/Off"), "Face-Off");
        assert_eq!(sanitize_filename("What If...?"), "What If");
        assert_eq!(sanitize_filename("a\\b*c?d\"e<f>g|h"), "a-bcdefgh");
        assert_eq!(sanitize_filename("..."), "_");
        assert_eq!(sanitize_filename(".."), "_");
        assert_eq!(sanitize_filename("CON"), "_CON");
        assert_eq!(sanitize_filename("aux.txt"), "_aux.txt");
        assert_eq!(
            sanitize_filename("Lật Mặt 7: Một Điều Ước"),
            "Lật Mặt 7 - Một Điều Ước"
        );

        let cfg = NamingConfig::default();
        let traversal = MovieNaming::new("../../etc/passwd", "exe");
        let path = format_movie_path(Path::new("/movies"), &traversal, &cfg);
        assert!(path.starts_with("/movies"));
        assert_eq!(path.components().count(), 4); // `/`, `movies`, folder, file
        assert!(path.to_string_lossy().ends_with(".mkv"));
    }

    #[test]
    fn custom_templates_and_release_hint_extraction_work_end_to_end() {
        let cfg = NamingConfig {
            movie_folder_template: "{title} ({year}) [tmdbid-{tmdb}]".to_owned(),
            movie_file_template: "{title}.{year}.{quality}.{viet_tags}".to_owned(),
            ..NamingConfig::default()
        };

        let (quality, viet_dub, viet_sub, ext) =
            parse_release_naming_hints("Mai.2024.1080p.WEB-DL.VietDub.VietSub.mp4");
        assert_eq!(quality.as_deref(), Some("WEB-DL-1080p"));
        assert!(viet_dub);
        assert!(viet_sub);
        assert_eq!(ext, "mp4");

        let movie = MovieNaming {
            title: "Mai",
            year: Some(2024),
            tmdb_id: Some(1189927),
            collection: None,
            quality: quality.as_deref(),
            viet_dub,
            viet_sub,
            extension: &ext,
        };
        assert_eq!(
            format_movie_path(Path::new("/movies"), &movie, &cfg),
            PathBuf::from(
                "/movies/Mai (2024) [tmdbid-1189927]/Mai.2024.WEB-DL-1080p.[VietDub] [VietSub].mp4"
            )
        );
    }

    #[test]
    fn multi_episode_three_contiguous_format_s01e01_e03_and_three_digit_anime_episodes() {
        let cfg = NamingConfig::default();
        let span3 = EpisodeNaming::multi("Arcane", 2, vec![1, 2, 3], "mkv").with_year(2021);
        assert_eq!(
            format_episode_filename(&span3, &cfg),
            "Arcane (2021) - S02E01-E03.mkv"
        );

        let anime = EpisodeNaming::single("One Piece", 1, 1089, "mkv")
            .with_episode_title("Entering a New Chapter")
            .with_quality("WEB-DL-1080p");
        assert_eq!(
            format_episode_filename(&anime, &cfg),
            "One Piece - S01E1089 - Entering a New Chapter [WEB-DL-1080p].mkv"
        );
    }

    #[test]
    fn episode_without_episode_title_or_quality_leaves_no_dangling_dashes_or_empty_brackets() {
        let cfg = NamingConfig::default();

        let only_code = EpisodeNaming::single("Severance", 2, 1, "mkv").with_year(2022);
        assert_eq!(
            format_episode_filename(&only_code, &cfg),
            "Severance (2022) - S02E01.mkv"
        );

        let code_and_quality = EpisodeNaming::single("Severance", 2, 1, "mkv")
            .with_year(2022)
            .with_quality("WEB-DL-2160p");
        assert_eq!(
            format_episode_filename(&code_and_quality, &cfg),
            "Severance (2022) - S02E01 [WEB-DL-2160p].mkv"
        );

        let code_and_title = EpisodeNaming::single("Severance", 2, 1, "mkv")
            .with_year(2022)
            .with_episode_title("Hello, Ms. Cobel");
        assert_eq!(
            format_episode_filename(&code_and_title, &cfg),
            "Severance (2022) - S02E01 - Hello, Ms. Cobel.mkv"
        );
    }

    #[test]
    fn blank_or_punctuation_only_titles_fallback_to_unknown_movie_and_unknown_series() {
        let cfg = NamingConfig::default();
        for bad in ["", "   ", "...", "???"] {
            assert_eq!(movie_folder_name(bad, None, None), "Unknown Movie");
            assert_eq!(series_folder_name(bad, None, None, None), "Unknown Series");

            let m = MovieNaming::new(bad, "mkv");
            assert_eq!(
                format_movie_path(Path::new("/movies"), &m, &cfg),
                PathBuf::from("/movies/Unknown Movie/Unknown Movie.mkv")
            );

            let e = EpisodeNaming::single(bad, 1, 1, "mkv");
            assert_eq!(
                format_episode_path(Path::new("/tv"), &e, &cfg),
                PathBuf::from("/tv/Unknown Series/Season 01/Unknown Series - S01E01.mkv")
            );
        }
    }

    #[test]
    fn unpadded_season_and_episode_tokens_and_viet_tag_toggle_respect_config() {
        let cfg = NamingConfig {
            season_folder_template: "Season {season}".to_owned(),
            episode_file_template: "{title} - {season}x{episode} [{tvdb}]".to_owned(),
            include_viet_tags: false,
            ..NamingConfig::default()
        };

        let ep = EpisodeNaming::single("The Bear", 3, 4, "mkv")
            .with_tvdb_id(403294)
            .with_viet_dub(true);

        assert_eq!(
            format_episode_path(Path::new("/tv"), &ep, &cfg),
            PathBuf::from("/tv/The Bear {tvdb-403294}/Season 3/The Bear - 3x4 [403294].mkv")
        );
    }

    #[test]
    fn render_template_does_not_duplicate_year_already_in_title() {
        let cfg = NamingConfig::default();
        assert_eq!(
            series_folder_name("Bluey (2018)", Some(2018), Some(353545), None),
            "Bluey (2018) {tvdb-353545}"
        );
        assert_eq!(
            movie_folder_name("Title (2020)", Some(2020), Some(12345)),
            "Title (2020) {tmdb-12345}"
        );
        let ep = EpisodeNaming::single("Bluey (2018)", 1, 1, "mkv")
            .with_year(2018)
            .with_tvdb_id(353545)
            .with_episode_title("Magic Xylophone")
            .with_quality("WEB-DL-1080p");
        assert_eq!(
            format_episode_path(Path::new("/tv"), &ep, &cfg),
            PathBuf::from(
                "/tv/Bluey (2018) {tvdb-353545}/Season 01/Bluey (2018) - S01E01 - Magic Xylophone [WEB-DL-1080p].mkv"
            )
        );
    }
}
