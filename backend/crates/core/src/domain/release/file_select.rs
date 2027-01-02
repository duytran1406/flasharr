//! Shared flexible torrent file parsing and selection.
//!
//! Used uniformly by the native BitTorrent engine (`librqbit`), Debrid
//! resolvers (TorBox), placement planning, acquisition dedupe, and grab API
//! pre-population so single-episode grabs and explicit file picks from
//! multi-file season packs work regardless of whether inner filenames carry
//! an `SxxEyy` prefix.

use std::collections::BTreeSet;

use crate::domain::media::Target;

const VIDEO_EXTS: &[&str] = &[
    ".mkv", ".mp4", ".avi", ".mov", ".m4v", ".ts", ".m2ts", ".wmv", ".webm",
];

/// Executable, shortcut, script, and spoofed archive extensions commonly used
/// by malware torrents masquerading as media releases.
pub const DANGEROUS_EXTS: &[&str] = &[
    ".lnk", ".exe", ".scr", ".bat", ".cmd", ".ps1", ".vbs", ".vbe", ".js", ".jse", ".wsf", ".wsh",
    ".hta", ".msi", ".dll", ".com", ".pif", ".arj", ".cpl", ".reg", ".jar",
];

const EXTRA_TOKENS: &[&str] = &[
    "sample",
    "trailer",
    "featurette",
    "extras",
    "ncop",
    "nced",
    "proof",
    "bonus",
];

/// True when `path` ends with a supported video file extension.
pub fn is_video_file(path: &str) -> bool {
    let lower = path.trim().to_ascii_lowercase();
    VIDEO_EXTS.iter().any(|ext| lower.ends_with(ext))
}

/// True when `path` ends with a known dangerous executable/script extension.
pub fn is_dangerous_file(path: &str) -> bool {
    let lower = path.trim().to_ascii_lowercase();
    DANGEROUS_EXTS.iter().any(|ext| lower.ends_with(ext))
}

/// Returns all paths in a torrent file list that match [`DANGEROUS_EXTS`].
pub fn find_dangerous_files(paths: &[String]) -> Vec<String> {
    paths
        .iter()
        .filter(|path| is_dangerous_file(path))
        .cloned()
        .collect()
}

/// True when the torrent file list contains at least one supported video file.
pub fn has_playable_video(paths: &[String]) -> bool {
    paths.iter().any(|path| is_video_file(path))
}

/// True when `path` looks like a sample, trailer, extra, OP/ED, or bonus clip.
pub fn is_sample_or_extra(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    let separator = |c: char| !c.is_ascii_alphanumeric();
    if lower.split(separator).any(|tok| EXTRA_TOKENS.contains(&tok)) {
        return true;
    }
    // A season folder also matches its ad clips. Check only the basename so
    // release-group branding and numbered episodes titled “Promo” survive.
    let name = basename(&lower);
    (name.contains("www.")
        || name.contains("请访问")
        || name
            .split(separator)
            .any(|t| matches!(t, "promo" | "advertisement")))
        && parse_episode_coordinates(name).is_none()
}

/// Normalizes a torrent-relative file path for comparison/persistence.
/// Rejects empty paths, control characters, and `..` traversal segments.
pub fn normalize_selected_path(raw: &str) -> Option<String> {
    let replaced = raw.trim().replace('\\', "/");
    let stripped = replaced.trim_start_matches("./").trim_start_matches('/');
    if stripped.is_empty() || stripped.chars().any(char::is_control) {
        return None;
    }
    let mut parts = Vec::new();
    for seg in stripped.split('/') {
        let trimmed = seg.trim();
        if trimmed.is_empty() || trimmed == "." {
            continue;
        }
        if trimmed == ".." {
            return None;
        }
        parts.push(trimmed);
    }
    (!parts.is_empty()).then(|| parts.join("/"))
}

/// Scans directory segments and filename for an explicit season marker:
/// `S01`/`S1`, `Season 01`/`Season.1`, `1x02` (excluding video resolutions),
/// or `Mùa 1`/`Mua 1`.
pub fn explicit_season_in_path(path: &str) -> Option<u32> {
    let normalized = path.replace('\\', "/");
    if let Some((season, _)) = parse_sxx_eyy(&normalized) {
        return Some(season);
    }
    if let Some((season, _)) = parse_nxm(&normalized) {
        return Some(season);
    }
    if let Some(season) = parse_word_season(&normalized) {
        return Some(season);
    }
    parse_standalone_s_number(&normalized)
}

/// Parses `(season_opt, episodes)` from a torrent-relative file path.
///
/// Priority order:
/// 1. Explicit `SxxEyy` (including ranges like `S01E01-E03`, `S01E01-03`, `S01E01E02`)
/// 2. Explicit `NxEE` (`1x02`, `01x02-03`, excluding resolutions)
/// 3. `Season X Episode Y` / `Mùa X Tập Y`
/// 4. Season-less episode in basename (`E03`, `EP03`, `EP.03`, `Episode 03`,
///    `Tập 03`, `Tap 03`, `Show - 03`, `03.mkv`), borrowing season from parent
///    directory when `explicit_season_in_path(parent_dir)` matches.
pub fn parse_episode_coordinates(path: &str) -> Option<(Option<u32>, Vec<u32>)> {
    let normalized = path.replace('\\', "/");
    let (parent, base) = match normalized.rsplit_once('/') {
        Some((p, b)) => (Some(p), b),
        None => (None, normalized.as_str()),
    };

    if let Some((season, eps)) = parse_sxx_eyy(base) {
        return Some((Some(season), eps));
    }
    if let Some((season, eps)) = parse_nxm(base) {
        return Some((Some(season), eps));
    }
    if let Some((season, ep)) = parse_season_and_episode_words(base) {
        return Some((Some(season), vec![ep]));
    }

    let parent_season = parent.and_then(explicit_season_in_path);
    let stem = strip_extension_and_group_tags(base);
    if stem.is_empty() {
        return None;
    }

    if let Some(eps) = parse_seasonless_ep_token(stem) {
        return Some((parent_season, eps));
    }
    if let Some(ep) = parse_dash_episode_number(stem) {
        return Some((parent_season, vec![ep]));
    }
    if let Some(ep) = parse_leading_episode_number(stem) {
        return Some((parent_season, vec![ep]));
    }

    None
}

/// Returns the first episode number matching `expected_season`, either via an
/// explicit matching season or a season-less filename inside a compatible path.
pub fn episode_in_season_context(path: &str, expected_season: u32) -> Option<u32> {
    let (season_opt, episodes) = parse_episode_coordinates(path)?;
    match season_opt {
        Some(s) if s == expected_season => episodes.first().copied(),
        Some(_) => None,
        None => explicit_season_in_path(path)
            .is_none_or(|s| s == expected_season)
            .then(|| episodes.first().copied())
            .flatten(),
    }
}

/// Selects matching file indices (manifest-ordered, deduplicated) from a
/// torrent's file list.
///
/// - `Ok(None)`: no filter applies (select all files).
/// - `Ok(Some(indices))`: non-empty list of selected indices.
/// - `Err(message)`: a filter was requested but matched zero files.
pub fn select_torrent_file_indices(
    paths: &[String],
    target: Option<&Target>,
    selected_files: &[String],
) -> Result<Option<Vec<usize>>, String> {
    if !selected_files.is_empty() {
        return select_explicit_paths(paths, selected_files).map(Some);
    }
    let Some(target) = target else {
        return Ok(None);
    };
    match *target {
        Target::Movie => Ok(None),
        Target::Episode { season, episode } => select_episode(paths, season, episode).map(Some),
        Target::Season { season } => select_season(paths, season).map(Some),
    }
}

fn select_explicit_paths(paths: &[String], selected_files: &[String]) -> Result<Vec<usize>, String> {
    let normalized_manifest: Vec<String> = paths
        .iter()
        .map(|p| normalize_selected_path(p).unwrap_or_else(|| p.trim().to_owned()))
        .collect();
    let mut chosen = BTreeSet::new();

    for req in selected_files {
        let Some(norm_req) = normalize_selected_path(req) else {
            continue;
        };
        let req_lower = norm_req.to_ascii_lowercase();
        let exact: Vec<usize> = normalized_manifest
            .iter()
            .enumerate()
            .filter(|(_, p)| p.to_ascii_lowercase() == req_lower)
            .map(|(idx, _)| idx)
            .collect();
        if !exact.is_empty() {
            chosen.extend(exact);
            continue;
        }
        let req_base = basename(&req_lower);
        let by_base: Vec<usize> = normalized_manifest
            .iter()
            .enumerate()
            .filter(|(_, p)| basename(p).to_ascii_lowercase() == req_base)
            .map(|(idx, _)| idx)
            .collect();
        // A basename like E01.mkv can occur in multiple seasons. Never pick them all.
        if by_base.len() > 1 {
            return Err("The selected filename is ambiguous. Select its full path.".to_owned());
        }
        chosen.extend(by_base);
    }

    if chosen.is_empty() {
        return Err("None of the requested files were found in the torrent.".to_owned());
    }
    Ok(chosen.into_iter().collect())
}

fn select_episode(paths: &[String], season: u32, episode: u32) -> Result<Vec<usize>, String> {
    let all_videos: Vec<usize> = paths
        .iter()
        .enumerate()
        .filter(|(_, p)| is_video_file(p))
        .map(|(i, _)| i)
        .collect();
    let non_sample: Vec<usize> = all_videos
        .iter()
        .copied()
        .filter(|&i| paths.get(i).is_some_and(|p| !is_sample_or_extra(p)))
        .collect();
    let pool = if non_sample.is_empty() {
        &all_videos
    } else {
        &non_sample
    };

    // Tier 1: explicit season + episode match.
    let tier1: Vec<usize> = pool
        .iter()
        .copied()
        .filter(|&i| {
            paths.get(i).and_then(|p| parse_episode_coordinates(p)).is_some_and(
                |(s_opt, eps)| s_opt == Some(season) && eps.contains(&episode),
            )
        })
        .collect();
    if !tier1.is_empty() {
        return Ok(tier1);
    }

    // Tier 2: season-less episode inside a compatible season path.
    let tier2: Vec<usize> = pool
        .iter()
        .copied()
        .filter(|&i| {
            paths.get(i).is_some_and(|p| {
                parse_episode_coordinates(p).is_some_and(|(s_opt, eps)| {
                    s_opt.is_none()
                        && eps.contains(&episode)
                        && explicit_season_in_path(p).is_none_or(|s| s == season)
                })
            })
        })
        .collect();
    if !tier2.is_empty() {
        return Ok(tier2);
    }

    // Tier 3: single-video torrent fallback (unconventional filename).
    if let [only] = all_videos.as_slice() {
        let path = &paths[*only];
        if explicit_season_in_path(path).is_none_or(|s| s == season)
            && parse_episode_coordinates(path).is_none()
        {
            return Ok(all_videos);
        }
    }

    Err(format!(
        "Torrent does not contain a file matching S{season:02}E{episode:02}."
    ))
}

fn select_season(paths: &[String], season: u32) -> Result<Vec<usize>, String> {
    let pool: Vec<usize> = paths
        .iter()
        .enumerate()
        .filter(|(_, p)| is_video_file(p) && !is_sample_or_extra(p))
        .map(|(i, _)| i)
        .collect();
    if pool.is_empty() {
        return Err(format!("Torrent does not contain files for Season {season}."));
    }

    let tier1: Vec<usize> = pool
        .iter()
        .copied()
        .filter(|&i| {
            paths.get(i).is_some_and(|p| {
                parse_episode_coordinates(p).is_some_and(|(s_opt, _)| s_opt == Some(season))
                    || explicit_season_in_path(p) == Some(season)
            })
        })
        .collect();
    if !tier1.is_empty() {
        return Ok(tier1);
    }

    let tier2: Vec<usize> = pool
        .iter()
        .copied()
        .filter(|&i| {
            paths
                .get(i)
                .is_some_and(|p| explicit_season_in_path(p).is_none_or(|s| s == season))
        })
        .collect();
    if !tier2.is_empty() {
        return Ok(tier2);
    }

    Err(format!("Torrent does not contain files for Season {season}."))
}

fn basename(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

fn is_year_or_resolution(n: u32) -> bool {
    (1900..=2099).contains(&n) || matches!(n, 480 | 576 | 720 | 1080 | 2160)
}

fn strip_extension_and_group_tags(base: &str) -> &str {
    let mut s = base.trim();
    if let Some(idx) = s.rfind('.') {
        let ext = &s[idx..];
        if ext.len() <= 5 && is_video_file(s) {
            s = &s[..idx];
        }
    }
    while s.starts_with('[') {
        if let Some(end) = s.find(']') {
            s = s[end + 1..].trim_start();
        } else {
            break;
        }
    }
    s.trim()
}

fn parse_digits(bytes: &[u8], start: usize, max_len: usize) -> Option<(u32, usize)> {
    let mut end = start;
    while end < bytes.len() && end - start < max_len && bytes[end].is_ascii_digit() {
        end += 1;
    }
    if end == start {
        return None;
    }
    let s = std::str::from_utf8(bytes.get(start..end)?).ok()?;
    let val = s.parse::<u32>().ok()?;
    Some((val, end))
}

fn is_boundary_before(bytes: &[u8], idx: usize) -> bool {
    idx == 0 || !bytes.get(idx - 1).is_some_and(u8::is_ascii_alphanumeric)
}

fn is_boundary_after(bytes: &[u8], idx: usize) -> bool {
    idx >= bytes.len() || !bytes.get(idx).is_some_and(u8::is_ascii_alphanumeric)
}

fn parse_episode_tail(bytes: &[u8], start_ep: u32, mut pos: usize) -> Vec<u32> {
    let mut eps = vec![start_ep];
    loop {
        let saved = pos;
        while matches!(bytes.get(pos), Some(b' ' | b'.' | b'_' | b'-' | b'+')) {
            pos += 1;
        }
        let had_sep = pos > saved;
        let has_dash = bytes[saved..pos].contains(&b'-');
        let has_e = bytes.get(pos).is_some_and(|b| matches!(b, b'e' | b'E'));
        if has_e {
            if let Some((next_ep, after)) = parse_digits(bytes, pos + 1, 3) {
                if next_ep > 0 && is_boundary_after(bytes, after) {
                    if has_dash && next_ep > start_ep && next_ep - start_ep <= 30 {
                        let last = eps.last().copied().unwrap_or(start_ep);
                        eps.extend((last + 1)..=next_ep);
                    } else if !eps.contains(&next_ep) {
                        eps.push(next_ep);
                    }
                    pos = after;
                    continue;
                }
            }
        } else if had_sep && has_dash {
            if let Some((next_ep, after)) = parse_digits(bytes, pos, 3) {
                if next_ep > start_ep
                    && next_ep - start_ep <= 30
                    && !is_year_or_resolution(next_ep)
                    && is_boundary_after(bytes, after)
                {
                    let last = eps.last().copied().unwrap_or(start_ep);
                    eps.extend((last + 1)..=next_ep);
                    pos = after;
                    continue;
                }
            }
        }
        break;
    }
    eps
}

fn parse_sxx_eyy(input: &str) -> Option<(u32, Vec<u32>)> {
    let bytes = input.as_bytes();
    for i in 0..bytes.len() {
        if !is_boundary_before(bytes, i) || !matches!(bytes[i], b's' | b'S') {
            continue;
        }
        let Some((season, mut pos)) = parse_digits(bytes, i + 1, 2) else {
            continue;
        };
        while matches!(bytes.get(pos), Some(b' ' | b'.' | b'_' | b'-')) {
            pos += 1;
        }
        if !bytes.get(pos).is_some_and(|b| matches!(b, b'e' | b'E')) {
            continue;
        }
        let Some((ep, after)) = parse_digits(bytes, pos + 1, 3) else {
            continue;
        };
        if ep == 0 || !is_boundary_after(bytes, after) {
            continue;
        }
        return Some((season, parse_episode_tail(bytes, ep, after)));
    }
    None
}

fn parse_nxm(input: &str) -> Option<(u32, Vec<u32>)> {
    let bytes = input.as_bytes();
    for i in 0..bytes.len() {
        if !is_boundary_before(bytes, i) || !bytes[i].is_ascii_digit() {
            continue;
        }
        let Some((season, pos)) = parse_digits(bytes, i, 2) else {
            continue;
        };
        if !bytes.get(pos).is_some_and(|b| matches!(b, b'x' | b'X')) {
            continue;
        }
        let Some((ep, after)) = parse_digits(bytes, pos + 1, 3) else {
            continue;
        };
        let is_res = matches!((season, ep), (19, 80) | (12, 720) | (38, 160) | (72, 480));
        if is_res || season == 0 || season > 40 || ep == 0 || !is_boundary_after(bytes, after) {
            continue;
        }
        return Some((season, parse_episode_tail(bytes, ep, after)));
    }
    None
}

fn parse_word_season(input: &str) -> Option<u32> {
    let lower = input.to_ascii_lowercase();
    for kw in ["season", "mùa", "mua"] {
        let mut offset = 0;
        while let Some(rel) = lower.get(offset..).and_then(|s| s.find(kw)) {
            let idx = offset + rel;
            let bytes = lower.as_bytes();
            let before_ok = is_boundary_before(bytes, idx);
            let mut pos = idx + kw.len();
            while matches!(bytes.get(pos), Some(b' ' | b'.' | b'_' | b'-')) {
                pos += 1;
            }
            if before_ok {
                if let Some((season, after)) = parse_digits(bytes, pos, 2) {
                    if is_boundary_after(bytes, after) {
                        return Some(season);
                    }
                }
            }
            offset = idx + kw.len();
        }
    }
    None
}

fn parse_standalone_s_number(input: &str) -> Option<u32> {
    let bytes = input.as_bytes();
    for i in 0..bytes.len() {
        if !is_boundary_before(bytes, i) || !matches!(bytes[i], b's' | b'S') {
            continue;
        }
        let Some((season, after)) = parse_digits(bytes, i + 1, 2) else {
            continue;
        };
        if matches!(
            bytes.get(after),
            Some(b'e' | b'E' | b' ' | b'.' | b'_' | b'-' | b'/' | b')' | b']') | None
        ) {
            return Some(season);
        }
    }
    None
}

fn parse_season_and_episode_words(input: &str) -> Option<(u32, u32)> {
    let season = parse_word_season(input)?;
    let eps = parse_seasonless_ep_token(input)?;
    Some((season, *eps.first()?))
}

fn parse_seasonless_ep_token(input: &str) -> Option<Vec<u32>> {
    let lower = input.to_ascii_lowercase();
    let bytes = lower.as_bytes();
    for kw in ["episode", "tập", "tap", "ep", "e"] {
        let mut offset = 0;
        while let Some(rel) = lower.get(offset..).and_then(|s| s.find(kw)) {
            let idx = offset + rel;
            if is_boundary_before(bytes, idx) {
                let mut pos = idx + kw.len();
                while matches!(bytes.get(pos), Some(b' ' | b'.' | b'_' | b'-')) {
                    pos += 1;
                }
                if let Some((ep, after)) = parse_digits(bytes, pos, 3) {
                    if ep > 0 && !is_year_or_resolution(ep) && is_boundary_after(bytes, after) {
                        return Some(parse_episode_tail(bytes, ep, after));
                    }
                }
            }
            offset = idx + kw.len();
        }
    }
    None
}

fn parse_dash_episode_number(stem: &str) -> Option<u32> {
    let bytes = stem.as_bytes();
    for i in 0..bytes.len() {
        if bytes[i] != b'-' {
            continue;
        }
        let prev_is_space = i > 0 && matches!(bytes[i - 1], b' ' | b'.' | b'_');
        if !prev_is_space {
            continue;
        }
        let mut pos = i + 1;
        while matches!(bytes.get(pos), Some(b' ' | b'.' | b'_')) {
            pos += 1;
        }
        let Some((ep, mut after)) = parse_digits(bytes, pos, 3) else {
            continue;
        };
        // Allow fansub version suffix like `03v2`.
        if bytes.get(after).is_some_and(|b| matches!(b, b'v' | b'V'))
            && bytes.get(after + 1).is_some_and(u8::is_ascii_digit)
        {
            after += 2;
        }
        if ep > 0
            && !is_year_or_resolution(ep)
            && matches!(
                bytes.get(after),
                Some(b' ' | b'.' | b'_' | b'-' | b'(' | b'[' | b')' | b']') | None
            )
        {
            return Some(ep);
        }
    }
    None
}

fn parse_leading_episode_number(stem: &str) -> Option<u32> {
    let bytes = stem.as_bytes();
    let (ep, after) = parse_digits(bytes, 0, 3)?;
    if ep == 0 || is_year_or_resolution(ep) {
        return None;
    }
    let next_ok = matches!(bytes.get(after), Some(b' ' | b'.' | b'_' | b'-') | None);
    next_ok.then_some(ep)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paths(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn explicit_selected_files_matches_exact_and_basename() {
        let manifest = paths(&[
            "Pursuit of Jade S01/E01.mkv",
            "Pursuit of Jade S01/E02.mkv",
            "Pursuit of Jade S01/E03.mkv",
            "sample.mkv",
        ]);
        assert_eq!(
            select_torrent_file_indices(
                &manifest,
                Some(&Target::Season { season: 1 }),
                &["Pursuit of Jade S01/E02.mkv".to_owned()],
            ),
            Ok(Some(vec![1]))
        );
        assert_eq!(
            select_torrent_file_indices(
                &manifest,
                Some(&Target::Episode {
                    season: 1,
                    episode: 1,
                }),
                &["./e03.mkv".to_owned()],
            ),
            Ok(Some(vec![2]))
        );
        assert!(select_torrent_file_indices(
            &manifest,
            None,
            &["missing.mkv".to_owned()],
        )
        .is_err());
    }

    #[test]
    fn episode_selection_handles_seasonless_and_multi_episode_names() {
        let manifest = paths(&[
            "E01.mkv",
            "EP.02.mkv",
            "Tap 03.mp4",
            "Tập 04.mkv",
            "[Group] Show - 05v2 (1080p).mkv",
            "06.mkv",
            "Show.S01E07-E08.mkv",
            "Season 2/E03.mkv",
            "sample.mkv",
            "readme.nfo",
        ]);
        for (ep, expected) in [
            (1, vec![0]),
            (2, vec![1]),
            (3, vec![2]),
            (4, vec![3]),
            (5, vec![4]),
            (6, vec![5]),
            (7, vec![6]),
            (8, vec![6]),
        ] {
            assert_eq!(
                select_torrent_file_indices(
                    &manifest,
                    Some(&Target::Episode {
                        season: 1,
                        episode: ep,
                    }),
                    &[],
                ),
                Ok(Some(expected)),
                "episode {ep}"
            );
        }
        assert_eq!(
            select_torrent_file_indices(
                &manifest,
                Some(&Target::Episode {
                    season: 2,
                    episode: 3,
                }),
                &[],
            ),
            Ok(Some(vec![7]))
        );
    }

    #[test]
    fn single_video_fallback_and_season_selection_exclude_samples_and_other_seasons() {
        let episode = Target::Episode {
            season: 3,
            episode: 7,
        };
        let same_name = paths(&["Season 1/07.mkv", "Season 3/07.mkv"]);
        assert!(select_torrent_file_indices(&same_name[..1], Some(&episode), &[]).is_err());
        assert!(
            select_torrent_file_indices(&same_name, Some(&episode), &["07.mkv".into()]).is_err()
        );
        assert_eq!(
            select_torrent_file_indices(&same_name, Some(&episode), &[same_name[1].clone()]),
            Ok(Some(vec![1]))
        );
        let single = paths(&["Movie.With.Unusual.Name.1080p.mkv", "info.nfo"]);
        assert_eq!(
            select_torrent_file_indices(
                &single,
                Some(&Target::Episode {
                    season: 1,
                    episode: 4,
                }),
                &[],
            ),
            Ok(Some(vec![0]))
        );

        let mixed = paths(&[
            "E01.mkv",
            "EP02.mkv",
            "Tap 03.mkv",
            "04.mkv",
            "S02E01.mkv",
            "sample.mkv",
            "readme.nfo",
        ]);
        assert_eq!(
            select_torrent_file_indices(&mixed, Some(&Target::Season { season: 1 }), &[]),
            Ok(Some(vec![0, 1, 2, 3]))
        );
        assert_eq!(
            select_torrent_file_indices(&mixed, Some(&Target::Season { season: 2 }), &[]),
            Ok(Some(vec![4]))
        );
    }

    #[test]
    fn season_pack_skips_disguised_ads_even_in_a_matching_season_folder() {
        let mut manifest = paths(&[
            "Show S09/【更多无水印高品质资源请访问 www.example.com】.MKV",
            "Show S09/【更多无水印高品质资源请访问 www.example.com】.MP4",
            "Show S09/Promo.mp4",
            "Show S08/Show.S08E01.mkv",
        ]);
        let target = Some(&Target::Season { season: 9 });
        assert!(select_torrent_file_indices(&manifest, target, &[]).is_err());
        manifest.extend((1..=63).map(|ep| format!("Show S09/Show.S09E{ep:02}.2004.1080p.mp4")));
        assert_eq!(
            select_torrent_file_indices(&manifest, target, &[]),
            Ok(Some((4..67).collect()))
        );
        let mixed = paths(&[
            "[www.group.example] Show S09/Show.S09E01.Promo.mp4",
            "Show S09/The Lost Episode.mkv",
            "Show S09/Sample.mp4",
        ]);
        assert_eq!(
            select_torrent_file_indices(&mixed, target, &[]),
            Ok(Some(vec![0, 1]))
        );
    }

    #[test]
    fn rejects_years_and_resolutions_as_episode_numbers() {
        assert_eq!(parse_episode_coordinates("Show.2026.1080p.mkv"), None);
        assert_eq!(parse_episode_coordinates("2026.mkv"), None);
        assert_eq!(parse_episode_coordinates("1080.mp4"), None);
        assert_eq!(episode_in_season_context("Show.2026.1080p.mkv", 1), None);
        assert_eq!(episode_in_season_context("Season 1/E03.mkv", 1), Some(3));
        assert_eq!(episode_in_season_context("Season 2/E03.mkv", 1), None);
    }

    #[test]
    fn detects_dangerous_extensions_and_missing_video() {
        assert!(is_dangerous_file("Movie.2026.1080p.mkv.lnk"));
        assert!(is_dangerous_file("setup.EXE"));
        assert!(is_dangerous_file("codec/patch.ps1"));
        assert!(is_dangerous_file("archive.arj"));
        assert!(!is_dangerous_file("Movie.2026.1080p.mkv"));
        assert!(!is_dangerous_file("subs/english.srt"));

        let fake = paths(&["Movie.2026.mkv.lnk", "README.txt"]);
        assert_eq!(find_dangerous_files(&fake), vec!["Movie.2026.mkv.lnk"]);
        assert!(!has_playable_video(&fake));

        let valid = paths(&["Movie.2026.1080p.mkv", "Movie.2026.vi.srt"]);
        assert!(find_dangerous_files(&valid).is_empty());
        assert!(has_playable_video(&valid));
    }
}
