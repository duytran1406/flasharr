//! Deterministic release-match scoring and episode hard-veto filtering for
//! external [`SubtitleCandidate`]s (`KR3.3`, `ADR-0020`).

use std::{collections::BTreeSet, sync::OnceLock};

use regex::Regex;
use serde::{Deserialize, Serialize};

use crate::{
    domain::{media::MediaKind, release::smart_parse},
    ports::subtitles::{
        normalize_subtitle_format, normalize_subtitle_lang, normalize_subtitle_languages,
        SubtitleCandidate, SubtitleQuery,
    },
};

const HASH_MATCH_BONUS: i32 = 120;
const EPISODE_MATCH_BONUS: i32 = 80;
const BARE_EPISODE_MATCH_BONUS: i32 = 40;
const MAX_RELEASE_OVERLAP_BONUS: i32 = 60;
const FORCED_PENALTY: i32 = -40;
const MAX_EPISODE_SPAN: u32 = 100;

/// Component-by-component breakdown of a [`ScoredSubtitleCandidate`]'s total score.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubtitleScoreBreakdown {
    pub hash_bonus: i32,
    pub episode_bonus: i32,
    pub release_overlap_bonus: i32,
    pub format_bonus: i32,
    pub hearing_impaired_adjustment: i32,
    pub forced_penalty: i32,
    pub popularity_bonus: i32,
}

impl SubtitleScoreBreakdown {
    /// Sum of all scoring components.
    pub fn total(&self) -> i32 {
        self.hash_bonus
            + self.episode_bonus
            + self.release_overlap_bonus
            + self.format_bonus
            + self.hearing_impaired_adjustment
            + self.forced_penalty
            + self.popularity_bonus
    }
}

/// One validated, normalized, and deterministically scored subtitle candidate.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScoredSubtitleCandidate {
    pub candidate: SubtitleCandidate,
    pub normalized_language: String,
    pub normalized_format: String,
    pub score: i32,
    pub breakdown: SubtitleScoreBreakdown,
}

/// Reason a [`SubtitleCandidate`] was hard-vetoed before ranking.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "reason", rename_all = "snake_case")]
pub enum SubtitleVetoReason {
    UnsupportedLanguage,
    LanguageMismatch,
    UnsupportedFormat,
    EpisodeMismatch {
        expected_season: u32,
        expected_episode: u32,
        found_season: Option<u32>,
        found_episodes: Vec<u32>,
    },
    UnexpectedEpisodeOnMovie,
    YearMismatch {
        expected_year: u16,
        found_year: u16,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum EpisodeClaimInfo {
    None,
    SeasonAndEpisodes { season: u32, episodes: Vec<u32> },
    SeasonOnly(u32),
    EpisodeOnly(Vec<u32>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SourceClass {
    Remux,
    BluRay,
    WebDl,
    WebRip,
    Hdtv,
    Dvd,
}

#[derive(Debug, Default)]
struct ReleaseSignature {
    group: Option<String>,
    source: Option<SourceClass>,
    resolution: Option<&'static str>,
    video_codec: Option<&'static str>,
    tags: BTreeSet<&'static str>,
}

/// Scores a single [`SubtitleCandidate`] against `query`, returning `Err(SubtitleVetoReason)`
/// when the candidate violates language, format, episode, or movie-year constraints.
pub fn score_candidate(
    query: &SubtitleQuery,
    candidate: &SubtitleCandidate,
) -> Result<ScoredSubtitleCandidate, SubtitleVetoReason> {
    let normalized_language = normalize_subtitle_lang(&candidate.language)
        .ok_or(SubtitleVetoReason::UnsupportedLanguage)?;

    let allowed_langs = normalize_subtitle_languages(&query.languages);
    if !allowed_langs.is_empty() && !allowed_langs.contains(&normalized_language) {
        return Err(SubtitleVetoReason::LanguageMismatch);
    }

    let normalized_format = normalize_subtitle_format(&candidate.format)
        .ok_or(SubtitleVetoReason::UnsupportedFormat)?
        .to_owned();

    let episode_bonus = evaluate_episode_and_year(query, candidate)?;
    let hash_bonus = if candidate.hash_matched {
        HASH_MATCH_BONUS
    } else {
        0
    };
    let release_overlap_bonus = query
        .release_name
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .map(|q_rel| compute_release_overlap(q_rel, &candidate.release_name))
        .unwrap_or(0);

    let format_bonus = compute_format_bonus(&normalized_format);
    let effective_hi = candidate.hearing_impaired || has_hi_tag(&candidate.release_name);
    let hearing_impaired_adjustment =
        compute_hi_adjustment(query.include_hearing_impaired, effective_hi);
    let effective_forced = candidate.forced || has_forced_tag(&candidate.release_name);
    let forced_penalty = if effective_forced { FORCED_PENALTY } else { 0 };
    let popularity_bonus = compute_popularity_bonus(candidate.download_count);

    let breakdown = SubtitleScoreBreakdown {
        hash_bonus,
        episode_bonus,
        release_overlap_bonus,
        format_bonus,
        hearing_impaired_adjustment,
        forced_penalty,
        popularity_bonus,
    };
    let score = breakdown.total();

    Ok(ScoredSubtitleCandidate {
        candidate: candidate.clone(),
        normalized_language,
        normalized_format,
        score,
        breakdown,
    })
}

/// Filters out vetoed candidates and ranks all valid [`SubtitleCandidate`]s deterministically.
pub fn rank_candidates(
    query: &SubtitleQuery,
    candidates: &[SubtitleCandidate],
) -> Vec<ScoredSubtitleCandidate> {
    let mut scored: Vec<ScoredSubtitleCandidate> = candidates
        .iter()
        .filter_map(|cand| score_candidate(query, cand).ok())
        .collect();

    scored.sort_by(|a, b| {
        b.score
            .cmp(&a.score)
            .then_with(|| b.candidate.hash_matched.cmp(&a.candidate.hash_matched))
            .then_with(|| b.candidate.download_count.cmp(&a.candidate.download_count))
            .then_with(|| a.normalized_language.cmp(&b.normalized_language))
            .then_with(|| a.candidate.provider.cmp(&b.candidate.provider))
            .then_with(|| a.candidate.download_id.cmp(&b.candidate.download_id))
    });
    scored
}

fn evaluate_episode_and_year(
    query: &SubtitleQuery,
    candidate: &SubtitleCandidate,
) -> Result<i32, SubtitleVetoReason> {
    let claim = extract_episode_claim(&candidate.release_name);
    if let (Some(exp_s), Some(exp_e)) = (query.season, query.episode) {
        return match claim {
            EpisodeClaimInfo::SeasonAndEpisodes { season, episodes } => {
                if season == exp_s && episodes.contains(&exp_e) {
                    Ok(EPISODE_MATCH_BONUS)
                } else {
                    Err(SubtitleVetoReason::EpisodeMismatch {
                        expected_season: exp_s,
                        expected_episode: exp_e,
                        found_season: Some(season),
                        found_episodes: episodes,
                    })
                }
            }
            EpisodeClaimInfo::SeasonOnly(season) => {
                if season == exp_s {
                    Ok(0)
                } else {
                    Err(SubtitleVetoReason::EpisodeMismatch {
                        expected_season: exp_s,
                        expected_episode: exp_e,
                        found_season: Some(season),
                        found_episodes: Vec::new(),
                    })
                }
            }
            EpisodeClaimInfo::EpisodeOnly(episodes) => {
                if episodes.contains(&exp_e) {
                    Ok(BARE_EPISODE_MATCH_BONUS)
                } else {
                    Err(SubtitleVetoReason::EpisodeMismatch {
                        expected_season: exp_s,
                        expected_episode: exp_e,
                        found_season: None,
                        found_episodes: episodes,
                    })
                }
            }
            EpisodeClaimInfo::None => Ok(0),
        };
    }

    if query.media.kind == MediaKind::Movie && query.season.is_none() && query.episode.is_none() {
        if matches!(claim, EpisodeClaimInfo::SeasonAndEpisodes { .. }) {
            return Err(SubtitleVetoReason::UnexpectedEpisodeOnMovie);
        }
        if !candidate.hash_matched {
            if let (Some(exp_y), Some(found_y)) =
                (query.year, extract_release_year(&candidate.release_name))
            {
                if exp_y.abs_diff(found_y) > 1 {
                    return Err(SubtitleVetoReason::YearMismatch {
                        expected_year: exp_y,
                        found_year: found_y,
                    });
                }
            }
        }
    }
    Ok(0)
}

fn extract_episode_claim(name: &str) -> EpisodeClaimInfo {
    if let Some((season, episodes)) = match_sxxexx(name) {
        return EpisodeClaimInfo::SeasonAndEpisodes { season, episodes };
    }
    if let Some((season, episodes)) = match_nxnn(name) {
        return EpisodeClaimInfo::SeasonAndEpisodes { season, episodes };
    }
    if let Some((season, episode)) = match_season_episode_words(name) {
        return EpisodeClaimInfo::SeasonAndEpisodes {
            season,
            episodes: vec![episode],
        };
    }
    let parsed = smart_parse(name);
    if let (Some(s), Some(e)) = (parsed.season, parsed.episode) {
        if e > 0 {
            return EpisodeClaimInfo::SeasonAndEpisodes {
                season: s,
                episodes: vec![e],
            };
        }
    }
    if let Some(season) = match_season_only(name).or(parsed.season) {
        return EpisodeClaimInfo::SeasonOnly(season);
    }
    if let Some(ep) = match_bare_episode(name) {
        return EpisodeClaimInfo::EpisodeOnly(vec![ep]);
    }
    EpisodeClaimInfo::None
}

fn match_sxxexx(name: &str) -> Option<(u32, Vec<u32>)> {
    static RE: OnceLock<Option<Regex>> = OnceLock::new();
    let re = RE
        .get_or_init(|| {
            Regex::new(
                r"(?i)(?:^|[^A-Za-z0-9])S(\d{1,2})[ ._-]*E(\d{1,3})((?:[ ._+-]*E?\d{1,3})*)(?:$|[^A-Za-z0-9])",
            )
            .ok()
        })
        .as_ref()?;
    let caps = re.captures(name)?;
    let season: u32 = caps.get(1)?.as_str().parse().ok()?;
    let first_ep: u32 = caps.get(2)?.as_str().parse().ok()?;
    if first_ep == 0 {
        return None;
    }
    let tail = caps.get(3).map_or("", |m| m.as_str());
    let episodes = expand_episode_tail(first_ep, tail);
    Some((season, episodes))
}

fn match_nxnn(name: &str) -> Option<(u32, Vec<u32>)> {
    static RE: OnceLock<Option<Regex>> = OnceLock::new();
    let re = RE
        .get_or_init(|| {
            Regex::new(
                r"(?i)(?:^|[^A-Za-z0-9])(\d{1,2})x(\d{2,3})(?:-(\d{2,3}))?(?:$|[^A-Za-z0-9])",
            )
            .ok()
        })
        .as_ref()?;
    let caps = re.captures(name)?;
    let season: u32 = caps.get(1)?.as_str().parse().ok()?;
    let first_ep: u32 = caps.get(2)?.as_str().parse().ok()?;
    if season == 0 || first_ep == 0 {
        return None;
    }
    let mut episodes = vec![first_ep];
    if let Some(end_match) = caps.get(3) {
        if let Ok(end_ep) = end_match.as_str().parse::<u32>() {
            if end_ep > first_ep && (end_ep - first_ep) <= MAX_EPISODE_SPAN {
                for ep in (first_ep + 1)..=end_ep {
                    episodes.push(ep);
                }
            }
        }
    }
    Some((season, episodes))
}

fn match_season_episode_words(name: &str) -> Option<(u32, u32)> {
    static RE: OnceLock<Option<Regex>> = OnceLock::new();
    let re = RE
        .get_or_init(|| {
            Regex::new(
                r"(?i)(?:^|[^A-Za-z0-9])Season[ ._-]*(\d{1,2})[ ._-]*(?:Episode|Ep)[ ._-]*(\d{1,3})(?:$|[^A-Za-z0-9])",
            )
            .ok()
        })
        .as_ref()?;
    let caps = re.captures(name)?;
    let s: u32 = caps.get(1)?.as_str().parse().ok()?;
    let e: u32 = caps.get(2)?.as_str().parse().ok()?;
    (e > 0).then_some((s, e))
}

fn match_season_only(name: &str) -> Option<u32> {
    static RE: OnceLock<Option<Regex>> = OnceLock::new();
    let re = RE
        .get_or_init(|| {
            Regex::new(
                r"(?i)(?:^|[^A-Za-z0-9])(?:Season[ ._-]*(\d{1,2})|S(\d{2}))(?:$|[^A-Za-z0-9])",
            )
            .ok()
        })
        .as_ref()?;
    let caps = re.captures(name)?;
    let raw = caps.get(1).or_else(|| caps.get(2))?.as_str();
    raw.parse().ok()
}

fn match_bare_episode(name: &str) -> Option<u32> {
    static RE: OnceLock<Option<Regex>> = OnceLock::new();
    let re = RE
        .get_or_init(|| {
            Regex::new(r"(?i)(?:^|[^A-Za-z0-9])(?:Episode|Ep|E)[ ._-]?(\d{1,3})(?:$|[^A-Za-z0-9])")
                .ok()
        })
        .as_ref()?;
    let caps = re.captures(name)?;
    let ep: u32 = caps.get(1)?.as_str().parse().ok()?;
    (ep > 0).then_some(ep)
}

fn expand_episode_tail(first_ep: u32, tail: &str) -> Vec<u32> {
    static STEP_RE: OnceLock<Option<Regex>> = OnceLock::new();
    let mut out = vec![first_ep];
    if tail.trim().is_empty() {
        return out;
    }
    let Some(re) = STEP_RE
        .get_or_init(|| Regex::new(r"(?i)([ ._+-]*)(E?)(\d{1,3})").ok())
        .as_ref()
    else {
        return out;
    };
    let mut prev = first_ep;
    for caps in re.captures_iter(tail) {
        let sep = caps.get(1).map_or("", |m| m.as_str());
        let has_e = caps.get(2).is_some_and(|m| !m.as_str().is_empty());
        let Some(next_ep) = caps.get(3).and_then(|m| m.as_str().parse::<u32>().ok()) else {
            continue;
        };
        if next_ep == 0 {
            continue;
        }
        let is_range = sep.contains('-') && (has_e || next_ep > prev);
        if is_range && next_ep > prev && (next_ep - prev) <= MAX_EPISODE_SPAN {
            for ep in (prev + 1)..=next_ep {
                if !out.contains(&ep) {
                    out.push(ep);
                }
            }
            prev = next_ep;
        } else if has_e || sep.contains('+') {
            if !out.contains(&next_ep) {
                out.push(next_ep);
            }
            prev = next_ep;
        }
    }
    out
}

fn extract_release_year(name: &str) -> Option<u16> {
    if let Some(y) = smart_parse(name).year {
        if let Ok(y16) = u16::try_from(y) {
            if (1900..=2099).contains(&y16) {
                return Some(y16);
            }
        }
    }
    static YEAR_RE: OnceLock<Option<Regex>> = OnceLock::new();
    let re = YEAR_RE
        .get_or_init(|| Regex::new(r"(?:^|[^0-9])((?:19|20)\d{2})(?:$|[^0-9pP])").ok())
        .as_ref()?;
    let caps = re.captures(name)?;
    caps.get(1)?.as_str().parse().ok()
}

fn compute_release_overlap(target_release: &str, candidate_release: &str) -> i32 {
    let target_sig = build_release_signature(target_release);
    let cand_sig = build_release_signature(candidate_release);
    let mut pts = 0i32;

    if let (Some(tg), Some(cg)) = (&target_sig.group, &cand_sig.group) {
        if tg.eq_ignore_ascii_case(cg) {
            pts += 25;
        }
    }
    if let (Some(ts), Some(cs)) = (target_sig.source, cand_sig.source) {
        if ts == cs {
            pts += 20;
        } else if same_source_family(ts, cs) {
            pts += 12;
        }
    }
    if let (Some(tr), Some(cr)) = (target_sig.resolution, cand_sig.resolution) {
        if tr == cr {
            pts += 10;
        }
    }
    if let (Some(tc), Some(cc)) = (target_sig.video_codec, cand_sig.video_codec) {
        if tc == cc {
            pts += 3;
        }
    }
    let shared_tags = target_sig.tags.intersection(&cand_sig.tags).count();
    pts += i32::try_from(shared_tags).unwrap_or(0).saturating_mul(2);

    pts.clamp(0, MAX_RELEASE_OVERLAP_BONUS)
}

fn same_source_family(a: SourceClass, b: SourceClass) -> bool {
    matches!(
        (a, b),
        (SourceClass::Remux, SourceClass::BluRay)
            | (SourceClass::BluRay, SourceClass::Remux)
            | (SourceClass::WebDl, SourceClass::WebRip)
            | (SourceClass::WebRip, SourceClass::WebDl)
    )
}

fn build_release_signature(release_name: &str) -> ReleaseSignature {
    let parsed = smart_parse(release_name);
    let lower = release_name.to_ascii_lowercase();
    let tokens: Vec<&str> = lower
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|s| !s.is_empty())
        .collect();

    let source = detect_source_class(&lower, &tokens, parsed.source.as_deref());
    let resolution = detect_resolution(&tokens, parsed.resolution.as_deref());
    let video_codec = detect_video_codec(&tokens, parsed.video_codec.as_deref());
    let group = extract_group_token(release_name).or_else(|| {
        parsed
            .release_group
            .map(|g| g.trim().to_ascii_lowercase())
            .filter(|g| !is_noise_group(g))
    });
    let tags = collect_edition_and_service_tags(&tokens);

    ReleaseSignature {
        group,
        source,
        resolution,
        video_codec,
        tags,
    }
}

fn detect_source_class(
    lower_full: &str,
    tokens: &[&str],
    parsed_source: Option<&str>,
) -> Option<SourceClass> {
    if tokens.contains(&"remux") {
        return Some(SourceClass::Remux);
    }
    if lower_full.contains("blu-ray")
        || tokens
            .iter()
            .any(|t| matches!(*t, "bluray" | "bdrip" | "brrip" | "bdremux" | "mhd"))
    {
        return Some(SourceClass::BluRay);
    }
    if lower_full.contains("web-dl") || tokens.contains(&"webdl") {
        return Some(SourceClass::WebDl);
    }
    if tokens.iter().any(|t| matches!(*t, "webrip" | "web")) {
        return Some(SourceClass::WebRip);
    }
    if tokens.iter().any(|t| matches!(*t, "hdtv" | "pdtv")) {
        return Some(SourceClass::Hdtv);
    }
    if tokens.iter().any(|t| matches!(*t, "dvdrip" | "dvd")) {
        return Some(SourceClass::Dvd);
    }
    let ps = parsed_source?.to_ascii_lowercase();
    if ps.contains("remux") {
        Some(SourceClass::Remux)
    } else if ps.contains("bluray") {
        Some(SourceClass::BluRay)
    } else if ps.contains("web-dl") || ps.contains("webdl") {
        Some(SourceClass::WebDl)
    } else if ps.contains("web") {
        Some(SourceClass::WebRip)
    } else {
        None
    }
}

fn detect_resolution(tokens: &[&str], parsed_res: Option<&str>) -> Option<&'static str> {
    for &tok in tokens {
        match tok {
            "2160p" | "4k" | "uhd" => return Some("2160p"),
            "1080p" | "1080i" => return Some("1080p"),
            "720p" => return Some("720p"),
            "480p" | "576p" => return Some("480p"),
            _ => {}
        }
    }
    match parsed_res?.to_ascii_lowercase().as_str() {
        "2160p" | "4k" | "uhd" => Some("2160p"),
        "1080p" => Some("1080p"),
        "720p" => Some("720p"),
        "480p" | "576p" => Some("480p"),
        _ => None,
    }
}

fn detect_video_codec(tokens: &[&str], parsed_codec: Option<&str>) -> Option<&'static str> {
    for &tok in tokens {
        match tok {
            "hevc" | "x265" | "h265" => return Some("hevc"),
            "avc" | "x264" | "h264" => return Some("h264"),
            "av1" => return Some("av1"),
            _ => {}
        }
    }
    let pc = parsed_codec?.to_ascii_lowercase();
    if pc.contains("hevc") || pc.contains("265") {
        Some("hevc")
    } else if pc.contains("264") || pc.contains("avc") {
        Some("h264")
    } else if pc.contains("av1") {
        Some("av1")
    } else {
        None
    }
}

fn extract_group_token(release_name: &str) -> Option<String> {
    let trimmed = strip_trailing_subtitle_tags(strip_known_media_ext(release_name.trim()));
    if let Some((_, raw_tail)) = trimmed.rsplit_once('-') {
        let before_bracket = raw_tail.split(['[', '(']).next().unwrap_or("").trim();
        if !before_bracket.contains('.') && !before_bracket.contains(' ') {
            let candidate = before_bracket.to_ascii_lowercase();
            if is_valid_group_candidate(&candidate) {
                return Some(candidate);
            }
        }
    }
    if let Some(rest) = trimmed.strip_prefix('[') {
        if let Some((lead_group, _)) = rest.split_once(']') {
            let candidate = lead_group.trim().to_ascii_lowercase();
            if is_valid_group_candidate(&candidate) {
                return Some(candidate);
            }
        }
    }
    None
}

fn is_valid_group_candidate(candidate: &str) -> bool {
    (2..=20).contains(&candidate.len())
        && !is_noise_group(candidate)
        && candidate.chars().all(|c| c.is_ascii_alphanumeric())
        && candidate.chars().any(|c| c.is_ascii_alphabetic())
}

fn strip_trailing_subtitle_tags(name: &str) -> &str {
    let mut cur = name.trim();
    loop {
        let mut stripped_any = false;
        for tag in [
            ".sdh", ".hi", ".cc", ".forced", ".vi", ".vie", ".en", ".eng",
        ] {
            if let Some(idx) = cur.len().checked_sub(tag.len()) {
                if cur.get(idx..).is_some_and(|s| s.eq_ignore_ascii_case(tag)) {
                    cur = cur.get(..idx).unwrap_or(cur).trim();
                    stripped_any = true;
                }
            }
        }
        if !stripped_any {
            return cur;
        }
    }
}

fn strip_known_media_ext(name: &str) -> &str {
    for ext in [".mkv", ".mp4", ".avi", ".srt", ".ass", ".ssa", ".vtt"] {
        if let Some(idx) = name.len().checked_sub(ext.len()) {
            if name.get(idx..).is_some_and(|s| s.eq_ignore_ascii_case(ext)) {
                return name.get(..idx).unwrap_or(name);
            }
        }
    }
    name
}

fn is_noise_group(token: &str) -> bool {
    matches!(
        token,
        "dl" | "ray"
            | "web"
            | "webdl"
            | "webrip"
            | "bluray"
            | "remux"
            | "1080p"
            | "2160p"
            | "720p"
            | "480p"
            | "x264"
            | "x265"
            | "h264"
            | "h265"
            | "hevc"
            | "av1"
            | "hdr"
            | "hdr10"
            | "dv"
            | "dts"
            | "ddp5"
            | "ac3"
            | "aac"
            | "srt"
            | "ass"
            | "vtt"
            | "vi"
            | "vie"
            | "en"
            | "eng"
            | "sdh"
            | "hi"
            | "forced"
    )
}

fn collect_edition_and_service_tags(tokens: &[&str]) -> BTreeSet<&'static str> {
    let mut tags = BTreeSet::new();
    for &tok in tokens {
        let mapped = match tok {
            "amzn" | "amazon" => Some("amzn"),
            "nf" | "netflix" => Some("nf"),
            "atvp" | "appletv" => Some("atvp"),
            "dsnp" | "disney" => Some("dsnp"),
            "hmax" | "max" => Some("max"),
            "imax" => Some("imax"),
            "extended" => Some("extended"),
            "remastered" => Some("remastered"),
            "proper" => Some("proper"),
            "repack" => Some("repack"),
            _ => None,
        };
        if let Some(canonical) = mapped {
            tags.insert(canonical);
        }
    }
    tags
}

fn compute_format_bonus(format: &str) -> i32 {
    match format {
        "srt" => 15,
        "ass" | "ssa" => 12,
        "vtt" => 5,
        _ => 0,
    }
}

fn compute_hi_adjustment(include_hearing_impaired: bool, candidate_is_hi: bool) -> i32 {
    if include_hearing_impaired {
        if candidate_is_hi {
            10
        } else {
            0
        }
    } else if candidate_is_hi {
        -25
    } else {
        10
    }
}

fn compute_popularity_bonus(download_count: u64) -> i32 {
    match download_count {
        10_000.. => 8,
        1_000..=9_999 => 6,
        100..=999 => 4,
        10..=99 => 2,
        1..=9 => 1,
        0 => 0,
    }
}

fn has_hi_tag(release_name: &str) -> bool {
    let lower = release_name.to_ascii_lowercase();
    if lower.contains("hearing impaired") {
        return true;
    }
    lower
        .split(|c: char| !c.is_ascii_alphanumeric())
        .any(|tok| matches!(tok, "sdh" | "hi" | "cc"))
}

fn has_forced_tag(release_name: &str) -> bool {
    release_name
        .split(|c: char| !c.is_ascii_alphanumeric())
        .any(|tok| tok.eq_ignore_ascii_case("forced"))
}
