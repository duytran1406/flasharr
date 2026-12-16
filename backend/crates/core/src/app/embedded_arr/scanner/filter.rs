//! Path filtering, exclusion rules, and sidecar subtitle detection for disk scans.

use std::{
    collections::{HashMap, HashSet},
    path::{Component, Path, PathBuf},
};

use super::SidecarSubtitle;

/// Known video container extensions recognized during on-disk library scans.
const SCAN_VIDEO_EXTENSIONS: [&str; 19] = [
    "mkv", "mp4", "avi", "ts", "m2ts", "mov", "wmv", "m4v", "flv", "webm", "rmvb", "rm", "divx",
    "xvid", "mpg", "mpeg", "vob", "ogm", "ogv",
];

/// Known sidecar subtitle file extensions.
const SUBTITLE_EXTENSIONS: [&str; 6] = ["srt", "ass", "ssa", "vtt", "sub", "smi"];

/// Incomplete download or unpack marker suffixes ignored anywhere in a path.
const IGNORED_SUFFIXES: [&str; 3] = [".part", ".segrecord", ".unpacked"];

/// Subfolder names excluded from video scanning (case-insensitive exact match).
const EXCLUDED_SUBFOLDERS: [&str; 12] = [
    "sample",
    "samples",
    "trailer",
    "trailers",
    "extra",
    "extras",
    "featurette",
    "featurettes",
    "behind the scenes",
    "deleted scenes",
    "subs",
    "subtitles",
];

/// Subfolder names under a video's parent directory that may hold sidecar subtitles.
const SUBTITLE_SUBFOLDERS: [&str; 2] = ["subs", "subtitles"];

/// Whole-word markers in a filename stem that identify samples, trailers, or extras.
const EXTRA_FILE_WORDS: [&str; 6] = [
    "sample",
    "trailer",
    "extra",
    "extras",
    "featurette",
    "featurettes",
];

/// Partitioned files discovered under a library root.
pub(super) struct PartitionedFiles {
    /// Untracked candidate video files `(path, size_bytes)` sorted by path.
    pub videos: Vec<(PathBuf, u64)>,
    /// Lowercase stems of all valid video files (tracked + untracked) per parent folder.
    pub video_stems_by_dir: HashMap<PathBuf, Vec<String>>,
    /// Subtitle files indexed by the directory whose videos they may belong to.
    pub subtitles_by_dir: HashMap<PathBuf, Vec<PathBuf>>,
    /// Number of candidate video files skipped because they were already tracked.
    pub skipped_tracked: usize,
}

/// Normalizes a path into a canonical lexical string key for idempotent comparison.
pub(super) fn normalize_path_key(path: &Path) -> String {
    let mut clean = PathBuf::new();
    for component in path.components() {
        if !matches!(component, Component::CurDir) {
            clean.push(component.as_os_str());
        }
    }
    clean.to_string_lossy().into_owned()
}

/// Builds a lookup set containing both raw and normalized forms of tracked paths.
pub(super) fn build_tracked_lookup(already_tracked: &HashSet<String>) -> HashSet<String> {
    let mut set = HashSet::with_capacity(already_tracked.len().saturating_mul(2));
    for entry in already_tracked {
        set.insert(entry.clone());
        set.insert(normalize_path_key(Path::new(entry)));
    }
    set
}

/// True when `path` appears in `tracked_lookup`.
pub(super) fn is_tracked(path: &Path, tracked_lookup: &HashSet<String>) -> bool {
    tracked_lookup.contains(path.to_string_lossy().as_ref())
        || tracked_lookup.contains(&normalize_path_key(path))
}

/// Partitions raw `(path, size)` entries under `root` into candidate videos and sidecars.
pub(super) fn partition_root_files(
    root: &Path,
    mut raw_files: Vec<(PathBuf, u64)>,
    tracked_lookup: &HashSet<String>,
) -> PartitionedFiles {
    raw_files.sort_by(|a, b| a.0.cmp(&b.0));

    let mut videos = Vec::new();
    let mut video_stems_by_dir: HashMap<PathBuf, Vec<String>> = HashMap::new();
    let mut subtitles_by_dir: HashMap<PathBuf, Vec<PathBuf>> = HashMap::new();
    let mut skipped_tracked = 0usize;

    for (path, size) in raw_files {
        let Ok(rel) = path.strip_prefix(root) else {
            continue;
        };
        if has_hidden_or_temp_component(rel) {
            continue;
        }
        if is_subtitle_file(&path) {
            if let Some(owner_dir) = subtitle_owner_dir(root, &path) {
                subtitles_by_dir.entry(owner_dir).or_default().push(path);
            }
            continue;
        }
        if has_excluded_subfolder(rel) || !is_video_file(&path) || is_extra_filename(&path) {
            continue;
        }
        record_video_stem(&path, &mut video_stems_by_dir);
        if is_tracked(&path, tracked_lookup) {
            skipped_tracked += 1;
            continue;
        }
        videos.push((path, size));
    }

    PartitionedFiles {
        videos,
        video_stems_by_dir,
        subtitles_by_dir,
        skipped_tracked,
    }
}

fn record_video_stem(path: &Path, stems_by_dir: &mut HashMap<PathBuf, Vec<String>>) {
    if let (Some(parent), Some(stem)) = (path.parent(), path.file_stem()) {
        stems_by_dir
            .entry(parent.to_path_buf())
            .or_default()
            .push(stem.to_string_lossy().to_lowercase());
    }
}

/// True when any component relative to root is a hidden dotfile/dotdir or temp marker.
fn has_hidden_or_temp_component(rel: &Path) -> bool {
    for component in rel.components() {
        let Component::Normal(os_name) = component else {
            return true;
        };
        let name = os_name.to_string_lossy();
        if name.starts_with('.') {
            return true;
        }
        let lower = name.to_lowercase();
        if IGNORED_SUFFIXES
            .iter()
            .any(|suffix| lower.ends_with(suffix))
        {
            return true;
        }
    }
    false
}

/// True when any directory component relative to root is an excluded extra/sample folder.
fn has_excluded_subfolder(rel: &Path) -> bool {
    let Some(parent) = rel.parent() else {
        return false;
    };
    parent.components().any(|component| {
        let Component::Normal(name) = component else {
            return false;
        };
        let lower = name.to_string_lossy().to_lowercase();
        EXCLUDED_SUBFOLDERS.contains(&lower.as_str())
    })
}

/// Lowercase final extension of `path`, when non-empty.
fn lower_extension(path: &Path) -> Option<String> {
    let ext = path.extension()?.to_string_lossy().to_lowercase();
    (!ext.is_empty()).then_some(ext)
}

fn is_video_file(path: &Path) -> bool {
    lower_extension(path).is_some_and(|ext| SCAN_VIDEO_EXTENSIONS.contains(&ext.as_str()))
}

fn is_subtitle_file(path: &Path) -> bool {
    lower_extension(path).is_some_and(|ext| SUBTITLE_EXTENSIONS.contains(&ext.as_str()))
}

/// True when the video's filename stem contains a whole-word sample/trailer/extra marker.
fn is_extra_filename(path: &Path) -> bool {
    let Some(stem) = path.file_stem().map(|s| s.to_string_lossy().to_lowercase()) else {
        return false;
    };
    stem.split(|c: char| !c.is_alphanumeric())
        .any(|word| EXTRA_FILE_WORDS.contains(&word))
}

/// Returns the video directory a subtitle belongs to (its own parent, or parent of `Subs/`).
fn subtitle_owner_dir(root: &Path, sub_path: &Path) -> Option<PathBuf> {
    let parent = sub_path.parent()?;
    if parent != root {
        if let Some(dir_name) = parent
            .file_name()
            .map(|n| n.to_string_lossy().to_lowercase())
        {
            if SUBTITLE_SUBFOLDERS.contains(&dir_name.as_str()) {
                return parent.parent().map(Path::to_path_buf);
            }
        }
    }
    let rel = sub_path.strip_prefix(root).ok()?;
    if has_excluded_subfolder(rel) {
        return None;
    }
    Some(parent.to_path_buf())
}

/// Finds all sidecar subtitles matching `video_path`, avoiding prefix collisions with longer stems.
pub(super) fn match_sidecar_subtitles(
    video_path: &Path,
    video_stems_by_dir: &HashMap<PathBuf, Vec<String>>,
    subtitles_by_dir: &HashMap<PathBuf, Vec<PathBuf>>,
) -> Vec<SidecarSubtitle> {
    let Some(parent) = video_path.parent() else {
        return Vec::new();
    };
    let Some(stem) = video_path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
    else {
        return Vec::new();
    };
    let Some(candidates) = subtitles_by_dir.get(parent) else {
        return Vec::new();
    };
    let sibling_stems = video_stems_by_dir
        .get(parent)
        .map(Vec::as_slice)
        .unwrap_or(&[]);

    let stem_lower = stem.to_lowercase();
    let mut matched = Vec::new();

    for sub_path in candidates {
        let Some(sub_name) = sub_path.file_name().map(|n| n.to_string_lossy()) else {
            continue;
        };
        let Some(suffix) = strip_stem_dot_ci(&sub_name, &stem_lower) else {
            continue;
        };
        let claimed_by_longer = sibling_stems.iter().any(|other| {
            other.len() > stem_lower.len() && strip_stem_dot_ci(&sub_name, other).is_some()
        });
        if claimed_by_longer {
            continue;
        }
        if let Some(sidecar) = parse_sidecar_suffix(sub_path, suffix) {
            matched.push(sidecar);
        }
    }

    matched.sort_by(|a, b| a.path.cmp(&b.path));
    matched
}

/// Case-insensitively strips `<stem>.` from `file_name`, returning the remainder after the dot.
fn strip_stem_dot_ci<'a>(file_name: &'a str, stem_lower: &str) -> Option<&'a str> {
    let mut byte_end = 0usize;
    let mut stem_chars = stem_lower.chars();
    for ch in file_name.chars() {
        match stem_chars.next() {
            Some(expected) => {
                if !ch.to_lowercase().eq(expected.to_lowercase()) {
                    return None;
                }
                byte_end += ch.len_utf8();
            }
            None => {
                return (ch == '.').then(|| &file_name[byte_end + 1..]);
            }
        }
    }
    None
}

/// Parses `<tags...>.<ext>` after `<video_stem>.` into a [`SidecarSubtitle`].
fn parse_sidecar_suffix(path: &Path, suffix: &str) -> Option<SidecarSubtitle> {
    let parts: Vec<&str> = suffix.split('.').filter(|s| !s.is_empty()).collect();
    let (&raw_ext, middle) = parts.split_last()?;
    let format = raw_ext.to_lowercase();
    if !SUBTITLE_EXTENSIONS.contains(&format.as_str()) {
        return None;
    }

    let mut language: Option<String> = None;
    let mut forced = false;
    let mut hearing_impaired = false;

    for &token in middle {
        let lower = token.to_lowercase();
        match lower.as_str() {
            "forced" | "foreign" => forced = true,
            "sdh" | "hi" | "cc" => hearing_impaired = true,
            "default" | "full" | "sign" | "signs" => {}
            _ => {
                if language.is_none() {
                    if let Some(norm) = normalize_subtitle_language(&lower) {
                        language = Some(norm);
                    }
                }
            }
        }
    }

    Some(SidecarSubtitle {
        path: path.to_path_buf(),
        language: language.unwrap_or_else(|| "und".to_owned()),
        format,
        forced,
        hearing_impaired,
    })
}

/// Maps ISO 639-1, ISO 639-2/B/T, and common language names in sidecar tags to canonical codes.
fn normalize_subtitle_language(token: &str) -> Option<String> {
    let primary = token.split(['-', '_']).next().unwrap_or(token);
    let mapped = match primary {
        "vi" | "vie" | "viet" | "vn" | "vietnamese" => "vi",
        "en" | "eng" | "english" => "en",
        "ja" | "jpn" | "jp" | "japanese" => "ja",
        "ko" | "kor" | "kr" | "korean" => "ko",
        "zh" | "chi" | "zho" | "chs" | "cht" | "chinese" => "zh",
        "fr" | "fra" | "fre" | "french" => "fr",
        "de" | "deu" | "ger" | "german" => "de",
        "es" | "spa" | "spanish" => "es",
        "pt" | "por" | "pob" | "portuguese" => "pt",
        "it" | "ita" | "italian" => "it",
        "ru" | "rus" | "russian" => "ru",
        "th" | "tha" | "thai" => "th",
        "id" | "ind" | "indonesian" => "id",
        "ms" | "msa" | "may" | "malay" => "ms",
        other
            if (2..=3).contains(&other.len()) && other.chars().all(|c| c.is_ascii_alphabetic()) =>
        {
            return Some(other.to_owned());
        }
        _ => return None,
    };
    Some(mapped.to_owned())
}
