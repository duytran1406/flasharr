//! Folder name, external ID tag, multi-episode, and release quality parsing.

use std::{
    path::{Component, Path, PathBuf},
    sync::OnceLock,
};

use regex::Regex;

use crate::domain::{
    media::ExternalIds,
    release::{
        quality::QualityAttributes, smart_parse, title_match::quality_pattern, ParsedMedia,
        TokenType,
    },
};

static TMDB_TAG_RE: OnceLock<Option<Regex>> = OnceLock::new();
static TVDB_TAG_RE: OnceLock<Option<Regex>> = OnceLock::new();
static IMDB_TAG_RE: OnceLock<Option<Regex>> = OnceLock::new();
static EDITION_TAG_RE: OnceLock<Option<Regex>> = OnceLock::new();
static TRAILING_YEAR_RE: OnceLock<Option<Regex>> = OnceLock::new();
static SEASON_DIR_RE: OnceLock<Option<Regex>> = OnceLock::new();
static SE_MULTI_RE: OnceLock<Option<Regex>> = OnceLock::new();
static SE_CONT_RE: OnceLock<Option<Regex>> = OnceLock::new();
static X_EP_RE: OnceLock<Option<Regex>> = OnceLock::new();
static EP_ONLY_RE: OnceLock<Option<Regex>> = OnceLock::new();

fn compiled<'a>(cell: &'a OnceLock<Option<Regex>>, pattern: &str) -> Option<&'a Regex> {
    cell.get_or_init(|| Regex::new(pattern).ok()).as_ref()
}

/// Parsed identity and release hints from a folder or filename.
#[derive(Debug, Clone)]
pub(super) struct ParsedIdentity {
    pub title: Option<String>,
    pub year: Option<u16>,
    pub ids: ExternalIds,
    pub quality: QualityAttributes,
    pub parsed: ParsedMedia,
}

/// Parsed movie candidate from its path under `movies_root`.
#[derive(Debug, Clone)]
pub(super) struct ParsedMovieDiskEntry {
    pub folder_path: PathBuf,
    pub is_dedicated_folder: bool,
    pub title: Option<String>,
    pub year: Option<u16>,
    pub ids: ExternalIds,
    pub quality: QualityAttributes,
}

/// Parsed series episode candidate from its path under `series_root`.
#[derive(Debug, Clone)]
pub(super) struct ParsedSeriesDiskEntry {
    pub series_folder_path: PathBuf,
    pub is_dedicated_folder: bool,
    pub title: Option<String>,
    pub year: Option<u16>,
    pub ids: ExternalIds,
    pub episode_span: Option<(u32, Vec<u32>)>,
    pub quality: QualityAttributes,
}

/// Parses a movie file path relative to `movies_root`.
pub(super) fn parse_movie_entry(movies_root: &Path, video_path: &Path) -> ParsedMovieDiskEntry {
    let folder_path = video_path.parent().unwrap_or(movies_root).to_path_buf();
    let is_dedicated_folder = folder_path != movies_root;
    let file_name = file_name_str(video_path);
    let file_id = parse_file_identity(&file_name, true);

    if !is_dedicated_folder {
        return ParsedMovieDiskEntry {
            folder_path,
            is_dedicated_folder: false,
            title: file_id.title,
            year: file_id.year,
            ids: file_id.ids,
            quality: finalize_quality(file_id.quality, true),
        };
    }

    let folder_name = file_name_str(&folder_path);
    let folder_id = parse_folder_identity(&folder_name, true);
    let ids = merge_external_ids(&folder_id.ids, &file_id.ids);
    let title = folder_id.title.or(file_id.title);
    let year = folder_id.year.or(file_id.year);
    let quality = finalize_quality(merge_qualities(&file_id.quality, &folder_id.quality), true);

    ParsedMovieDiskEntry {
        folder_path,
        is_dedicated_folder: true,
        title,
        year,
        ids,
        quality,
    }
}

/// Parses a TV episode file path relative to `series_root`.
pub(super) fn parse_series_entry(series_root: &Path, video_path: &Path) -> ParsedSeriesDiskEntry {
    let rel = video_path.strip_prefix(series_root).unwrap_or(video_path);
    let components: Vec<String> = rel
        .components()
        .filter_map(|c| match c {
            Component::Normal(s) => Some(s.to_string_lossy().into_owned()),
            _ => None,
        })
        .collect();

    let file_name = file_name_str(video_path);
    let file_id = parse_file_identity(&file_name, false);

    if components.len() <= 1 {
        let episode_span = parse_episode_numbers(&file_name, None, &file_id.parsed);
        return ParsedSeriesDiskEntry {
            series_folder_path: series_root.to_path_buf(),
            is_dedicated_folder: false,
            title: file_id.title,
            year: file_id.year,
            ids: file_id.ids,
            episode_span,
            quality: finalize_quality(file_id.quality, false),
        };
    }

    let series_dir = &components[0];
    let series_folder_path = series_root.join(series_dir);
    let season_hint = components[1..components.len() - 1]
        .iter()
        .find_map(|dir| parse_season_folder_number(dir));

    let folder_id = parse_folder_identity(series_dir, false);
    let ids = merge_external_ids(&folder_id.ids, &file_id.ids);
    let title = folder_id.title.or(file_id.title);
    let year = folder_id.year.or(file_id.year);
    let episode_span = parse_episode_numbers(&file_name, season_hint, &file_id.parsed);
    let quality = finalize_quality(merge_qualities(&file_id.quality, &folder_id.quality), false);

    ParsedSeriesDiskEntry {
        series_folder_path,
        is_dedicated_folder: true,
        title,
        year,
        ids,
        episode_span,
        quality,
    }
}

fn file_name_str(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Extracts `{tmdb-123}`, `[tmdbid-123]`, `{tvdb-456}`, `{imdb-tt789}` tags and strips them.
pub(super) fn extract_external_ids_and_strip(input: &str) -> (ExternalIds, String) {
    let mut ids = ExternalIds::default();
    let mut text = input.to_owned();

    if let Some(re) = compiled(
        &TMDB_TAG_RE,
        r"(?i)[\{\[]\s*tmdb(?:[-_ ]?id)?\s*[-=:]\s*(\d+)\s*[\}\]]",
    ) {
        if let Some(caps) = re.captures(&text) {
            ids.tmdb = caps.get(1).and_then(|m| m.as_str().parse::<u32>().ok());
        }
        text = re.replace_all(&text, " ").into_owned();
    }

    if let Some(re) = compiled(
        &TVDB_TAG_RE,
        r"(?i)[\{\[]\s*tvdb(?:[-_ ]?id)?\s*[-=:]\s*(\d+)\s*[\}\]]",
    ) {
        if let Some(caps) = re.captures(&text) {
            ids.tvdb = caps.get(1).and_then(|m| m.as_str().parse::<u32>().ok());
        }
        text = re.replace_all(&text, " ").into_owned();
    }

    if let Some(re) = compiled(
        &IMDB_TAG_RE,
        r"(?i)[\{\[]\s*imdb(?:[-_ ]?id)?\s*[-=:]\s*(tt\d+)\s*[\}\]]",
    ) {
        if let Some(caps) = re.captures(&text) {
            ids.imdb = caps.get(1).map(|m| m.as_str().to_lowercase());
        }
        text = re.replace_all(&text, " ").into_owned();
    }

    if let Some(re) = compiled(&EDITION_TAG_RE, r"(?i)\{\s*edition-[^\}]+\}") {
        text = re.replace_all(&text, " ").into_owned();
    }

    let cleaned = text.split_whitespace().collect::<Vec<_>>().join(" ");
    (ids, cleaned)
}

/// Parses a folder name (`Title (2024) {tmdb-12345}`, `[VietSub] Title (2024)`, or scene dir).
pub(super) fn parse_folder_identity(folder_name: &str, is_movie: bool) -> ParsedIdentity {
    let (ids, stripped) = extract_external_ids_and_strip(folder_name);
    let parsed = smart_parse(&stripped);
    let quality = enriched_quality(&stripped, &parsed, is_movie);

    if let Some((head, year)) = split_trailing_paren_year(&stripped) {
        let title = clean_folder_head_title(head);
        return ParsedIdentity {
            title,
            year: Some(year),
            ids,
            quality,
            parsed,
        };
    }

    let year = parsed.year.and_then(|y| u16::try_from(y).ok());
    let title = non_empty_title(&parsed.title).or_else(|| {
        let fallback = normalize_plain_title(&stripped);
        (!fallback.is_empty() && fallback.chars().any(char::is_alphanumeric)).then_some(fallback)
    });

    ParsedIdentity {
        title,
        year,
        ids,
        quality,
        parsed,
    }
}

/// Parses a video filename via `smart_parse`, stripping explicit ID tags and multi-ep spans first.
pub(super) fn parse_file_identity(file_name: &str, is_movie: bool) -> ParsedIdentity {
    let (ids, stripped) = extract_external_ids_and_strip(file_name);
    // Normalize multi-episode markers like `S01E01E02` -> `S01E01` for `smart_parse` title boundary.
    let normalized_for_parse = normalize_multi_ep_for_smart_parse(&stripped);
    let parsed = smart_parse(&normalized_for_parse);
    let quality = enriched_quality(&stripped, &parsed, is_movie);
    let year = parsed.year.and_then(|y| u16::try_from(y).ok());
    let title = non_empty_title(&parsed.title);

    ParsedIdentity {
        title,
        year,
        ids,
        quality,
        parsed,
    }
}

fn split_trailing_paren_year(text: &str) -> Option<(&str, u16)> {
    let re = compiled(
        &TRAILING_YEAR_RE,
        r"^(?P<head>.+?)\s*\((?P<year>19\d{2}|20\d{2})\)\s*$",
    )?;
    let caps = re.captures(text)?;
    let head = caps.name("head")?.as_str().trim();
    let year = caps.name("year")?.as_str().parse::<u16>().ok()?;
    (!head.is_empty()).then_some((head, year))
}

fn clean_folder_head_title(head: &str) -> Option<String> {
    let has_brackets = head.contains('[') || head.contains(']') || head.contains('【');
    if !has_brackets && !quality_pattern().is_match(head) {
        return non_empty_title(&normalize_plain_title(head));
    }
    let sub = smart_parse(head);
    if let Some(title) = non_empty_title(&sub.title) {
        return Some(title);
    }
    // Fallback for numeric titles with leading tags such as `[VietSub] 1917`.
    let stripped: String = head
        .split(']')
        .next_back()
        .unwrap_or(head)
        .replace(['[', '【', '】'], " ");
    non_empty_title(&normalize_plain_title(&stripped))
}

fn normalize_plain_title(raw: &str) -> String {
    let trimmed = raw.trim().trim_matches(|c| c == '-' || c == '_').trim();
    if !trimmed.contains(' ') && (trimmed.contains('.') || trimmed.contains('_')) {
        trimmed
            .replace(['.', '_'], " ")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    } else {
        trimmed.split_whitespace().collect::<Vec<_>>().join(" ")
    }
}

fn non_empty_title(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    (!trimmed.is_empty() && trimmed.chars().any(char::is_alphanumeric)).then(|| trimmed.to_owned())
}

fn normalize_multi_ep_for_smart_parse(text: &str) -> String {
    let Some(re) = compiled(
        &SE_MULTI_RE,
        r"(?i)\bS(\d{1,2})[ ._-]*E(\d{1,4})(?:(?:[ ._+&-]*E\d{1,4})|(?:-(\d{1,3})\b))+",
    ) else {
        return text.to_owned();
    };
    re.replace_all(text, "S${1}E${2}").into_owned()
}

/// Enriches `ParsedMedia::quality_attributes()` with multi-word bracket groups, `DoVi`, and `Atmos`.
fn enriched_quality(raw_text: &str, parsed: &ParsedMedia, is_movie: bool) -> QualityAttributes {
    let mut qa = parsed.quality_attributes();

    // Preserving Atmos when preceded by TrueHD/EAC3/DD+ in the same release name.
    let has_atmos = parsed.tokens.iter().any(|t| {
        t.token_type == TokenType::AudioCodec
            && t.value
                .as_deref()
                .is_some_and(|v| v.eq_ignore_ascii_case("atmos"))
    });
    if has_atmos {
        qa.audio_codec = match qa.audio_codec.take() {
            Some(existing) if existing.to_lowercase().contains("atmos") => Some(existing),
            Some(existing) => Some(format!("{existing} atmos")),
            None => Some("atmos".to_owned()),
        };
    }

    // Re-parse multi-word `[1080p WEB-DL DV VietDub]` bracket groups that `tokenize` kept intact.
    for token in &parsed.tokens {
        if token.token_type == TokenType::BracketGroup {
            if let Some(inner) = &token.value {
                let inner_parsed = smart_parse(inner);
                qa = merge_qualities(&qa, &inner_parsed.quality_attributes());
            }
        }
    }

    if raw_text
        .split(|c: char| !c.is_alphanumeric())
        .any(|w| w.eq_ignore_ascii_case("dovi"))
    {
        qa.dolby_vision = true;
        qa.hdr = true;
    }

    finalize_quality(qa, is_movie)
}

fn merge_qualities(
    primary: &QualityAttributes,
    secondary: &QualityAttributes,
) -> QualityAttributes {
    let hdr = primary.hdr || secondary.hdr || primary.dolby_vision || secondary.dolby_vision;
    let dolby_vision = primary.dolby_vision || secondary.dolby_vision;
    QualityAttributes {
        resolution: primary
            .resolution
            .clone()
            .or_else(|| secondary.resolution.clone()),
        source: primary.source.clone().or_else(|| secondary.source.clone()),
        video_codec: primary
            .video_codec
            .clone()
            .or_else(|| secondary.video_codec.clone()),
        audio_codec: primary
            .audio_codec
            .clone()
            .or_else(|| secondary.audio_codec.clone()),
        hdr,
        dolby_vision,
        bit_depth: if hdr {
            10
        } else {
            primary.bit_depth.max(secondary.bit_depth).max(8)
        },
        viet_sub: primary.viet_sub || secondary.viet_sub,
        viet_dub: primary.viet_dub || secondary.viet_dub,
        is_tv: primary.is_tv || secondary.is_tv,
        is_movie: primary.is_movie || secondary.is_movie,
        is_hd: primary.is_hd || secondary.is_hd,
    }
}

fn finalize_quality(mut qa: QualityAttributes, is_movie: bool) -> QualityAttributes {
    qa.is_movie = is_movie;
    qa.is_tv = !is_movie;
    qa.hdr = qa.hdr || qa.dolby_vision;
    qa.bit_depth = if qa.hdr { 10 } else { qa.bit_depth.max(8) };
    qa.is_hd = qa
        .resolution
        .as_deref()
        .is_some_and(|r| ["2160p", "1080p", "720p", "4K", "4k", "uhd"].contains(&r));
    qa
}

fn merge_external_ids(primary: &ExternalIds, fallback: &ExternalIds) -> ExternalIds {
    ExternalIds {
        tmdb: primary.tmdb.or(fallback.tmdb),
        tvdb: primary.tvdb.or(fallback.tvdb),
        imdb: primary.imdb.clone().or_else(|| fallback.imdb.clone()),
    }
}

/// Parses a season folder name such as `Season 01`, `Season 2`, `S01`, or `Specials` (`0`).
pub(super) fn parse_season_folder_number(dir_name: &str) -> Option<u32> {
    let trimmed = dir_name.trim();
    if trimmed.eq_ignore_ascii_case("specials") {
        return Some(0);
    }
    let re = compiled(
        &SEASON_DIR_RE,
        r"(?i)^(?:season[ ._-]*(\d{1,2})|s(\d{1,2}))$",
    )?;
    let caps = re.captures(trimmed)?;
    caps.get(1)
        .or_else(|| caps.get(2))
        .and_then(|m| m.as_str().parse::<u32>().ok())
}

/// Extracts `(season_number, sorted_episode_numbers)` including multi-episode `S01E01E02` & `S01E02-E03`.
pub(super) fn parse_episode_numbers(
    file_name: &str,
    season_folder_hint: Option<u32>,
    smart: &ParsedMedia,
) -> Option<(u32, Vec<u32>)> {
    if let Some(found) = parse_sxx_exx_multi(file_name) {
        return Some(found);
    }
    if let Some(found) = parse_nx_multi(file_name) {
        return Some(found);
    }
    if let Some(season) = season_folder_hint {
        if let Some(eps) = parse_episode_only_multi(file_name) {
            return Some((season, eps));
        }
    }
    if let Some(ep) = smart.episode {
        let season = season_folder_hint.or(smart.season).unwrap_or(1);
        return Some((season, vec![ep]));
    }
    None
}

fn parse_sxx_exx_multi(text: &str) -> Option<(u32, Vec<u32>)> {
    let head_re = compiled(
        &SE_CONT_RE,
        r"(?i)(?:^|[^A-Za-z0-9])S(\d{1,2})[ ._-]*E(\d{1,4})",
    )?;
    let caps = head_re.captures(text)?;
    let full = caps.get(0)?;
    let season = caps.get(1)?.as_str().parse::<u32>().ok()?;
    let first_ep = caps.get(2)?.as_str().parse::<u32>().ok()?;

    let mut episodes = vec![first_ep];
    collect_trailing_episodes(&text[full.end()..], first_ep, &mut episodes);
    episodes.sort_unstable();
    episodes.dedup();
    Some((season, episodes))
}

/// Parses chained continuations after an initial `E01`: `E02`, `.E02`, `-E03`, `-03`.
fn collect_trailing_episodes(mut rest: &str, mut last_ep: u32, out: &mut Vec<u32>) {
    while !rest.is_empty() {
        let bytes = rest.as_bytes();
        // Range continuation: `-E03`, ` - E03`, or compact `-03` (1..=3 digits, not `1080p`).
        if let Some((is_compact, after_dash)) = strip_range_dash(rest) {
            if let Some((ep, consumed)) = read_episode_token(after_dash, !is_compact) {
                if ep >= last_ep && ep - last_ep <= 64 {
                    out.extend((last_ep + 1)..=ep);
                    last_ep = ep;
                    rest = &after_dash[consumed..];
                    continue;
                }
            }
            break;
        }
        // List continuation: contiguous `E02` or `[ ._+&]+E02`.
        let trimmed = rest.trim_start_matches([' ', '.', '_', '+', '&']);
        if bytes[0].eq_ignore_ascii_case(&b'e')
            || (trimmed.len() < rest.len()
                && trimmed
                    .as_bytes()
                    .first()
                    .is_some_and(|b| b.eq_ignore_ascii_case(&b'e')))
        {
            if let Some((ep, consumed)) = read_episode_token(trimmed, true) {
                out.push(ep);
                last_ep = ep;
                rest = &trimmed[consumed..];
                continue;
            }
        }
        break;
    }
}

fn strip_range_dash(s: &str) -> Option<(bool, &str)> {
    if let Some(after) = s.strip_prefix('-') {
        if !after.starts_with(' ') && after.as_bytes().first().is_some_and(u8::is_ascii_digit) {
            return Some((true, after));
        }
    }
    let trimmed = s.trim_start_matches([' ', '.', '_']);
    let after_dash = trimmed
        .strip_prefix('-')?
        .trim_start_matches([' ', '.', '_']);
    Some((false, after_dash))
}

fn read_episode_token(s: &str, require_e: bool) -> Option<(u32, usize)> {
    let bytes = s.as_bytes();
    let (start, max_digits) = if bytes.first().is_some_and(|b| b.eq_ignore_ascii_case(&b'e')) {
        (1usize, 4usize)
    } else if !require_e {
        (0usize, 3usize)
    } else {
        return None;
    };
    let digit_count = bytes[start..]
        .iter()
        .take(max_digits + 1)
        .take_while(|b| b.is_ascii_digit())
        .count();
    if digit_count == 0 || digit_count > max_digits {
        return None;
    }
    let end = start + digit_count;
    // Reject tokens followed immediately by an ASCII letter (e.g. `-1080p`, `-10bit`).
    if bytes.get(end).is_some_and(u8::is_ascii_alphabetic) {
        return None;
    }
    let ep = s[start..end].parse::<u32>().ok()?;
    Some((ep, end))
}

fn parse_nx_multi(text: &str) -> Option<(u32, Vec<u32>)> {
    let re = compiled(&X_EP_RE, r"(?i)\b(\d{1,2})x(\d{1,3})(?:-x?(\d{1,3}))?\b")?;
    let caps = re.captures(text)?;
    let season = caps.get(1)?.as_str().parse::<u32>().ok()?;
    if season == 0 || season > 99 {
        return None;
    }
    let start_ep = caps.get(2)?.as_str().parse::<u32>().ok()?;
    let mut episodes = vec![start_ep];
    if let Some(end_ep) = caps.get(3).and_then(|m| m.as_str().parse::<u32>().ok()) {
        if end_ep >= start_ep && end_ep - start_ep <= 64 {
            episodes.extend((start_ep + 1)..=end_ep);
        }
    }
    Some((season, episodes))
}

fn parse_episode_only_multi(text: &str) -> Option<Vec<u32>> {
    let re = compiled(
        &EP_ONLY_RE,
        r"(?i)(?:^|[ ._\-\[])(?:E|EP|Episode|Tap)\s*(\d{1,4})",
    )?;
    let caps = re.captures(text)?;
    let full = caps.get(0)?;
    let first_ep = caps.get(1)?.as_str().parse::<u32>().ok()?;
    let mut episodes = vec![first_ep];
    collect_trailing_episodes(&text[full.end()..], first_ep, &mut episodes);
    episodes.sort_unstable();
    episodes.dedup();
    Some(episodes)
}
