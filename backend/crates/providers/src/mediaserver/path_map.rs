//! Boundary-safe container path translation (`path_from -> path_to`) between
//! Flasharr and downstream Jellyfin / Emby containers.

use flasharr_core::domain::CoreError;

/// Translates local Flasharr filesystem paths into the paths mounted inside a
/// Jellyfin or Emby container (for example `/data/movies` -> `/media/movies`).
///
/// Matching is strictly segment-boundary-safe: `/data/media` matches
/// `/data/media` and `/data/media/movies/Inception.mkv`, never sibling paths
/// such as `/data/media2/movies/Inception.mkv` or `/data/media_backup`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PathMapper {
    mapping: Option<PathPrefix>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct PathPrefix {
    from: String,
    to: String,
    target_sep: char,
}

impl PathMapper {
    /// Identity translator that leaves every path unchanged.
    pub fn identity() -> Self {
        Self { mapping: None }
    }

    /// Builds a path translator from `path_from` to `path_to`.
    ///
    /// If either prefix is empty after trimming whitespace, returns an identity
    /// mapper. Trailing path separators on either side are normalized cleanly.
    pub fn new(path_from: &str, path_to: &str) -> Self {
        let from_raw = path_from.trim();
        let to_raw = path_to.trim();
        if from_raw.is_empty() || to_raw.is_empty() {
            return Self::identity();
        }
        let target_sep = detect_separator(to_raw);
        let from = strip_trailing_separators(from_raw);
        let to = strip_trailing_separators(to_raw);
        Self {
            mapping: Some(PathPrefix {
                from,
                to,
                target_sep,
            }),
        }
    }

    /// Parses optional plugin settings `(path_from, path_to)`.
    ///
    /// Both omitted/empty produces [`Self::identity`]; setting only one of the
    /// pair returns [`CoreError::invalid`] so half-configured container mounts
    /// fail loudly instead of silently sending unmapped paths.
    pub fn from_pair(path_from: Option<&str>, path_to: Option<&str>) -> Result<Self, CoreError> {
        let from = path_from.map(str::trim).filter(|s| !s.is_empty());
        let to = path_to.map(str::trim).filter(|s| !s.is_empty());
        match (from, to) {
            (None, None) => Ok(Self::identity()),
            (Some(f), Some(t)) => Ok(Self::new(f, t)),
            (Some(_), None) => Err(CoreError::invalid(
                "path_to is required when path_from is configured",
            )),
            (None, Some(_)) => Err(CoreError::invalid(
                "path_from is required when path_to is configured",
            )),
        }
    }

    /// True when no prefix rewrite is configured.
    pub fn is_identity(&self) -> bool {
        self.mapping.is_none()
    }

    /// Configured source prefix (normalized), if any.
    pub fn path_from(&self) -> Option<&str> {
        self.mapping.as_ref().map(|m| m.from.as_str())
    }

    /// Configured target prefix (normalized), if any.
    pub fn path_to(&self) -> Option<&str> {
        self.mapping.as_ref().map(|m| m.to.as_str())
    }

    /// Translates `path` if it lies on or inside `path_from`; otherwise returns
    /// the trimmed path unchanged.
    pub fn translate(&self, path: &str) -> String {
        let trimmed = path.trim();
        let Some(prefix) = &self.mapping else {
            return trimmed.to_owned();
        };
        let Some(remainder) = match_boundary(trimmed, &prefix.from) else {
            return trimmed.to_owned();
        };
        join_mapped(&prefix.to, remainder, prefix.target_sep)
    }
}

/// Computes the parent directory of a media file path so movie upgrade
/// notifications target the movie folder rather than a single replaced file.
///
/// If `path` already names a directory (trailing separator or basename without
/// a file extension, such as `/media/movies/Mr. & Mrs. Smith (2005)`), returns
/// the normalized directory path without climbing to the library root.
pub fn parent_media_folder(path: &str) -> String {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if ends_with_separator(trimmed) {
        return strip_trailing_separators(trimmed);
    }
    let Some(sep_idx) = trimmed.rfind(['/', '\\']) else {
        return trimmed.to_owned();
    };
    let basename = &trimmed[sep_idx + 1..];
    if !looks_like_file_basename(basename) {
        return trimmed.to_owned();
    }
    if sep_idx == 0 {
        return trimmed[..1].to_owned();
    }
    let parent = &trimmed[..sep_idx];
    // Preserve Windows drive root such as `D:\` when a file sits at root.
    if parent.len() == 2 && parent.as_bytes().get(1) == Some(&b':') {
        return trimmed[..=sep_idx].to_owned();
    }
    strip_trailing_separators(parent)
}

fn is_sep(ch: char) -> bool {
    ch == '/' || ch == '\\'
}

fn ends_with_separator(path: &str) -> bool {
    path.chars().last().is_some_and(is_sep)
}

fn detect_separator(target: &str) -> char {
    if target.contains('\\') && !target.contains('/') {
        '\\'
    } else {
        '/'
    }
}

/// Removes trailing `/` or `\` separators while preserving POSIX root `"/"`,
/// UNC prefix `"\\\\"`, and Windows drive root `"C:\\"`.
fn strip_trailing_separators(raw: &str) -> String {
    if raw.chars().all(is_sep) {
        return if raw.starts_with("\\\\") {
            "\\\\".to_owned()
        } else {
            raw.chars()
                .next()
                .map_or_else(String::new, |c| c.to_string())
        };
    }
    let stripped = raw.trim_end_matches(['/', '\\']);
    if stripped.len() == 2 && stripped.as_bytes().get(1) == Some(&b':') && raw.len() > 2 {
        return format!("{stripped}{}", detect_separator(raw));
    }
    stripped.to_owned()
}

/// Returns the relative suffix inside `from` when `path` matches `from` on a
/// path segment boundary.
fn match_boundary<'a>(path: &'a str, from: &str) -> Option<&'a str> {
    if from == "/" || from == "\\" {
        let first = path.chars().next()?;
        if !is_sep(first) {
            return None;
        }
        return Some(path.trim_start_matches(['/', '\\']));
    }
    // Also handle Windows drive root `C:\` which retains its trailing slash.
    if ends_with_separator(from) {
        let rest = path.strip_prefix(from)?;
        return Some(rest.trim_start_matches(['/', '\\']));
    }
    let rest = path.strip_prefix(from)?;
    if rest.is_empty() {
        return Some("");
    }
    let boundary = rest.chars().next()?;
    if !is_sep(boundary) {
        return None;
    }
    Some(rest.trim_start_matches(['/', '\\']))
}

fn join_mapped(to: &str, remainder: &str, sep: char) -> String {
    if remainder.is_empty() {
        return to.to_owned();
    }
    let normalized_rest = if sep == '\\' {
        remainder.replace('/', "\\")
    } else {
        remainder.replace('\\', "/")
    };
    if ends_with_separator(to) {
        format!("{to}{normalized_rest}")
    } else {
        format!("{to}{sep}{normalized_rest}")
    }
}

/// Distinguishes a media/sidecar filename (`Inception (2010).mkv`) from a movie
/// directory basename that happens to contain dots (`Mr. & Mrs. Smith (2005)`
/// or `Movie.2024`).
fn looks_like_file_basename(basename: &str) -> bool {
    let Some(dot_idx) = basename.rfind('.') else {
        return false;
    };
    if dot_idx == 0 {
        return false;
    }
    let ext = &basename[dot_idx + 1..];
    (1..=6).contains(&ext.len())
        && ext.chars().all(|c| c.is_ascii_alphanumeric())
        && ext.chars().any(|c| c.is_ascii_alphabetic())
}
