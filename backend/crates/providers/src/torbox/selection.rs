//! Picking the right file from a torrent's manifest (`specs/torrent-debrid.md`
//! T14, FIX T15 and T16, B-TOR-03).
//!
//! A file index alone never decides: TorBox's manifest order is not the order a
//! Stremio add-on numbered (T16), and a Prowlarr release title is rarely a
//! manifest path (T15). Selection is by path, then by episode pattern, then by
//! the one index the caller named — and that index must agree with the path when
//! both are given.

use std::collections::HashSet;

use super::models::TorBoxFile;

/// One episode a caller wants.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Episode {
    pub season: u32,
    pub episode: u32,
}

impl Episode {
    pub const fn new(season: u32, episode: u32) -> Self {
        Self { season, episode }
    }
}

/// What the caller knows about the release.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SelectionInput {
    /// The torrent's hash; used only for validation.
    pub info_hash: String,
    /// The torrent's file order, as the source numbered it. Never a TorBox id.
    pub file_index: Option<u64>,
    /// The release title or a path the source named.
    pub source_filename: Option<String>,
    /// Episodes a pack must hold, when the caller is an episode search.
    pub episodes: Vec<Episode>,
}

impl SelectionInput {
    pub fn new(info_hash: impl Into<String>) -> Self {
        Self {
            info_hash: info_hash.into(),
            ..Self::default()
        }
    }

    /// The file index the source named, if any.
    pub fn with_file_index(mut self, index: u64) -> Self {
        self.file_index = Some(index);
        self
    }

    /// The release title or path the source named.
    pub fn with_source_filename(mut self, name: impl Into<String>) -> Self {
        self.source_filename = Some(name.into());
        self
    }

    /// The episodes a pack must hold.
    pub fn with_episodes(mut self, episodes: Vec<Episode>) -> Self {
        self.episodes = episodes;
        self
    }
}

/// Why a selection failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelectionError {
    /// The input cannot describe a selection (empty hash, zero season, ...).
    InvalidInput,
    /// Nothing matched.
    Missing,
    /// More than one file matched.
    Ambiguous,
    /// A matched file has no size.
    ZeroSize,
}

impl SelectionError {
    /// The message shown to the user.
    pub fn message(self) -> &'static str {
        match self {
            Self::InvalidInput => "The release cannot be pinned to a file.",
            Self::Missing => "TorBox does not hold the file this release names.",
            Self::Ambiguous => "TorBox holds more than one file this release could be.",
            Self::ZeroSize => "The chosen file on TorBox is empty.",
        }
    }
}

/// Picks the files of `manifest` that this release is.
pub fn select(
    input: &SelectionInput,
    manifest: &[TorBoxFile],
) -> Result<Vec<TorBoxFile>, SelectionError> {
    validate(input)?;

    if let Some(index) = input.file_index {
        let file = manifest
            .get(usize::try_from(index).map_err(|_| SelectionError::Missing)?)
            .ok_or(SelectionError::Missing)?;
        if manifest.iter().filter(|other| other.id == file.id).count() != 1 {
            return Err(SelectionError::Ambiguous);
        }
        // The index must agree with the name, when the caller gave one (T15, T16).
        if let Some(name) = input.source_filename.as_deref() {
            let expected = normalize(name);
            let actual = normalize(&file.name);
            let same_name = std::path::Path::new(&actual).file_name()
                == std::path::Path::new(&expected).file_name();
            if actual != expected && !same_name {
                return Err(SelectionError::Missing);
            }
        }
        return selected([file]);
    }

    if let Some(name) = input.source_filename.as_deref() {
        let expected = normalize(name);
        let matches: Vec<_> = manifest
            .iter()
            .filter(|file| normalize(&file.name) == expected)
            .collect();
        return match matches.as_slice() {
            [file] => selected([*file]),
            [] => Err(SelectionError::Missing),
            _ => Err(SelectionError::Ambiguous),
        };
    }

    if input.episodes.is_empty() {
        return Err(SelectionError::Missing);
    }

    // Every wanted episode must match exactly one file (T14).
    let mut ids = HashSet::new();
    for episode in &input.episodes {
        let matches: Vec<_> = manifest
            .iter()
            .filter(|file| names_episode(&file.name, *episode))
            .collect();
        match matches.as_slice() {
            [file] => {
                ids.insert(file.id);
            }
            [] => return Err(SelectionError::Missing),
            _ => return Err(SelectionError::Ambiguous),
        }
    }
    selected(manifest.iter().filter(|file| ids.contains(&file.id)))
}

fn validate(input: &SelectionInput) -> Result<(), SelectionError> {
    let bad_episode = input
        .episodes
        .iter()
        .any(|episode| episode.season == 0 || episode.episode == 0);
    let unique = input.episodes.iter().copied().collect::<HashSet<_>>().len();
    if input.info_hash.trim().is_empty()
        || input
            .source_filename
            .as_ref()
            .is_some_and(|name| name.is_empty())
        || bad_episode
        || unique != input.episodes.len()
    {
        return Err(SelectionError::InvalidInput);
    }
    Ok(())
}

fn selected<'a>(
    files: impl IntoIterator<Item = &'a TorBoxFile>,
) -> Result<Vec<TorBoxFile>, SelectionError> {
    let files: Vec<_> = files.into_iter().cloned().collect();
    if files.is_empty() {
        return Err(SelectionError::Missing);
    }
    if files.iter().any(|file| file.size == 0) {
        return Err(SelectionError::ZeroSize);
    }
    Ok(files)
}

fn normalize(value: &str) -> String {
    value
        .trim()
        .replace('\\', "/")
        .trim_start_matches("./")
        .to_ascii_lowercase()
}

/// True when the file's name carries `SxxEyy` or `NxEE` for the episode.
fn names_episode(filename: &str, episode: Episode) -> bool {
    let filename = filename.to_ascii_uppercase();
    let tokens = [
        format!("S{:02}E{:02}", episode.season, episode.episode),
        format!("{}X{:02}", episode.season, episode.episode),
    ];
    tokens.iter().any(|token| {
        filename.match_indices(token).any(|(start, matched)| {
            let end = start + matched.len();
            !filename[..start].ends_with(|c: char| c.is_ascii_alphanumeric())
                && !filename[end..].starts_with(|c: char| c.is_ascii_digit())
        })
    })
}

#[cfg(test)]
mod tests;
