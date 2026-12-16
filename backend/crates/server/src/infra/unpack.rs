//! Pure-Rust Unpackerr-lite archive extraction (`.zip`, stored RAR v4, and stored RAR v5).
//!
//! Extracts media and subtitle payloads into an isolated `<dir>/.unpacked/` directory
//! guarded by zip-slip path validation, executable/disguised-binary rejection,
//! streaming byte-quota & compression-ratio zip-bomb caps, IEEE CRC32 verification,
//! and an idempotent `<dir>/.unpacked/.complete` completion marker.

mod rar4;
mod rar5;
mod rar_stream;
mod safety;
mod volumes;
mod zip_extract;

#[cfg(test)]
mod tests;

use std::{
    fs::{self, OpenOptions},
    io,
    path::{Path, PathBuf},
};

use flasharr_core::domain::CoreError;

pub use volumes::{ArchiveHead, ArchiveKind};

/// Isolated subdirectory inside a download folder where archive payloads are extracted.
pub const UNPACKED_DIR_NAME: &str = ".unpacked";
/// Marker written inside [`UNPACKED_DIR_NAME`] once all archives in a folder unpack cleanly.
pub const COMPLETE_MARKER_NAME: &str = ".complete";

const DEFAULT_MAX_EXTRACTED_BYTES: u64 = 100 * 1024 * 1024 * 1024;
const DEFAULT_MAX_COMPRESSION_RATIO: u64 = 100;
const DEFAULT_MAX_ENTRIES: usize = 4_096;

/// Extraction safety limits protecting against zip-bombs and resource exhaustion.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnpackConfig {
    /// Maximum cumulative bytes extracted across all archives in a single folder.
    pub max_total_extracted_bytes: u64,
    /// Maximum uncompressed bytes allowed for any single extracted entry.
    pub max_single_file_bytes: u64,
    /// Maximum allowed uncompressed-to-compressed expansion ratio (for entries >= 64 KiB).
    pub max_compression_ratio: u64,
    /// Maximum number of archive entries inspected per archive.
    pub max_entries: usize,
}

impl Default for UnpackConfig {
    fn default() -> Self {
        Self {
            max_total_extracted_bytes: DEFAULT_MAX_EXTRACTED_BYTES,
            max_single_file_bytes: DEFAULT_MAX_EXTRACTED_BYTES,
            max_compression_ratio: DEFAULT_MAX_COMPRESSION_RATIO,
            max_entries: DEFAULT_MAX_ENTRIES,
        }
    }
}

/// Structured errors returned when an archive cannot be safely unpacked.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum UnpackError {
    #[error("compressed RAR archive is unsupported in pure-Rust mode ({0})")]
    CompressedRarUnsupported(String),

    #[error("encrypted archive requires a password ({0})")]
    EncryptedArchive(String),

    #[error("unsafe archive entry path rejected ({0})")]
    UnsafePath(String),

    #[error("dangerous executable archive entry rejected ({0})")]
    DangerousEntry(String),

    #[error("archive exceeded extraction quota ({0})")]
    QuotaExceeded(String),

    #[error("corrupt or truncated archive '{}': {reason}", archive.display())]
    CorruptArchive { archive: PathBuf, reason: String },

    #[error("CRC32 mismatch for '{entry}': expected {expected:#010x}, actual {actual:#010x}")]
    CrcMismatch {
        entry: String,
        expected: u32,
        actual: u32,
    },

    #[error("missing multi-volume RAR part '{}'", .0.display())]
    MissingVolume(PathBuf),

    #[error("I/O error on '{}': {message}", path.display())]
    Io { path: PathBuf, message: String },
}

impl From<UnpackError> for CoreError {
    fn from(err: UnpackError) -> Self {
        match err {
            UnpackError::UnsafePath(_)
            | UnpackError::DangerousEntry(_)
            | UnpackError::QuotaExceeded(_) => CoreError::invalid(err.to_string()),
            UnpackError::MissingVolume(_) => CoreError::not_found(err.to_string()),
            UnpackError::CompressedRarUnsupported(_)
            | UnpackError::EncryptedArchive(_)
            | UnpackError::CorruptArchive { .. }
            | UnpackError::CrcMismatch { .. }
            | UnpackError::Io { .. } => CoreError::permanent(err.to_string()),
        }
    }
}

/// Summary of an archive extraction pass over one download directory.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UnpackReport {
    pub unpacked_dir: PathBuf,
    pub archives_processed: Vec<PathBuf>,
    pub extracted_files: Vec<PathBuf>,
    pub rejected_unsafe_paths: Vec<String>,
    pub rejected_dangerous_entries: Vec<String>,
    pub ignored_entries: Vec<String>,
    pub bytes_extracted: u64,
    pub already_complete: bool,
}

/// Detects archive heads (`.zip`, `.rar`, `.part01.rar`, `.r00`) directly inside `dir`.
pub fn detect_archive_heads(dir: &Path) -> Result<Vec<ArchiveHead>, UnpackError> {
    volumes::discover_archives_in_dir(dir)
}

/// Unpacks any `.zip` or stored RAR4/RAR5 archives in `dir` into `<dir>/.unpacked/`
/// using [`UnpackConfig::default`]. Idempotent once `<dir>/.unpacked/.complete` exists.
pub fn unpack_archives_in_dir(dir: &Path) -> Result<UnpackReport, UnpackError> {
    unpack_archives_in_dir_with_config(dir, &UnpackConfig::default())
}

/// Unpacks any `.zip` or stored RAR4/RAR5 archives in `dir` into `<dir>/.unpacked/`
/// using custom safety limits.
pub fn unpack_archives_in_dir_with_config(
    dir: &Path,
    config: &UnpackConfig,
) -> Result<UnpackReport, UnpackError> {
    let unpacked_dir = dir.join(UNPACKED_DIR_NAME);
    let marker_path = unpacked_dir.join(COMPLETE_MARKER_NAME);
    if marker_is_valid(&marker_path) {
        return Ok(UnpackReport {
            extracted_files: collect_existing_unpacked_files(&unpacked_dir),
            unpacked_dir,
            already_complete: true,
            ..UnpackReport::default()
        });
    }
    let heads = volumes::discover_archives_in_dir(dir)?;
    let mut report = UnpackReport {
        unpacked_dir: unpacked_dir.clone(),
        ..UnpackReport::default()
    };
    if heads.is_empty() {
        return Ok(report);
    }
    reset_incomplete_unpacked_dir(&unpacked_dir)?;
    if let Err(err) = extract_all_heads(&heads, &unpacked_dir, config, &mut report) {
        let _ = fs::remove_dir_all(&unpacked_dir);
        return Err(err);
    }
    write_complete_marker(&marker_path)?;
    Ok(report)
}

fn extract_all_heads(
    heads: &[ArchiveHead],
    unpacked_dir: &Path,
    config: &UnpackConfig,
    report: &mut UnpackReport,
) -> Result<(), UnpackError> {
    for head in heads {
        match head.kind {
            ArchiveKind::Zip => {
                zip_extract::extract_zip_archive(&head.head, unpacked_dir, config, report)?;
            }
            ArchiveKind::Rar4 => {
                rar4::extract_rar4_volumes(&head.volumes, unpacked_dir, config, report)?;
            }
            ArchiveKind::Rar5 => {
                rar5::extract_rar5_volumes(&head.volumes, unpacked_dir, config, report)?;
            }
        }
    }
    Ok(())
}

fn marker_is_valid(marker_path: &Path) -> bool {
    fs::symlink_metadata(marker_path)
        .is_ok_and(|meta| !meta.file_type().is_symlink() && meta.is_file())
}

fn reset_incomplete_unpacked_dir(unpacked_dir: &Path) -> Result<(), UnpackError> {
    match fs::symlink_metadata(unpacked_dir) {
        Ok(meta) if meta.file_type().is_symlink() => {
            return Err(UnpackError::UnsafePath(format!(
                "refusing symlinked .unpacked path '{}'",
                unpacked_dir.display()
            )));
        }
        Ok(_) => {
            fs::remove_dir_all(unpacked_dir).map_err(|e| UnpackError::Io {
                path: unpacked_dir.to_path_buf(),
                message: e.to_string(),
            })?;
        }
        Err(err) if err.kind() == io::ErrorKind::NotFound => {}
        Err(err) => {
            return Err(UnpackError::Io {
                path: unpacked_dir.to_path_buf(),
                message: err.to_string(),
            });
        }
    }
    safety::ensure_dir_no_symlink(unpacked_dir)
}

fn write_complete_marker(marker_path: &Path) -> Result<(), UnpackError> {
    let file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(marker_path)
        .map_err(|e| UnpackError::Io {
            path: marker_path.to_path_buf(),
            message: e.to_string(),
        })?;
    file.sync_all().map_err(|e| UnpackError::Io {
        path: marker_path.to_path_buf(),
        message: e.to_string(),
    })
}

fn collect_existing_unpacked_files(unpacked_dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    collect_files_rec(unpacked_dir, &mut out);
    out.sort();
    out
}

fn collect_files_rec(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if is_unpack_marker(&path) {
            continue;
        }
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_dir() {
            collect_files_rec(&path, out);
        } else if meta.is_file() {
            out.push(path);
        }
    }
}

/// Best-effort recursive archive extraction hook for [`super::RealFileOps::list_files`].
/// Skips hidden directories, symlinks, and folders with active `.part`/`.segrecord` downloads.
pub(super) fn auto_unpack_tree(root: &Path) {
    let Ok(meta) = fs::symlink_metadata(root) else {
        return;
    };
    if meta.file_type().is_symlink() || !meta.is_dir() {
        return;
    }
    if !marker_is_valid(&root.join(UNPACKED_DIR_NAME).join(COMPLETE_MARKER_NAME))
        && !volumes::dir_has_active_partial_files(root)
    {
        match unpack_archives_in_dir(root) {
            Ok(_) => {}
            Err(UnpackError::MissingVolume(vol)) => {
                tracing::debug!(
                    dir = %root.display(),
                    missing = %vol.display(),
                    "skipping unpack until all multi-volume RAR parts arrive"
                );
            }
            Err(err) => {
                tracing::warn!(
                    dir = %root.display(),
                    error = %err,
                    "automatic archive extraction skipped folder"
                );
            }
        }
    }
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if name_str.starts_with('.') {
            continue;
        }
        auto_unpack_tree(&entry.path());
    }
}

/// True when `path` is `<dir>/.unpacked/.complete`.
pub(super) fn is_unpack_marker(path: &Path) -> bool {
    path.file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n == COMPLETE_MARKER_NAME)
        && path
            .parent()
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str())
            .is_some_and(|n| n == UNPACKED_DIR_NAME)
}

/// True when `path` should be omitted from `FileOps::list_files`:
/// either the `.unpacked/.complete` marker itself, or a classic `.r00`..`.t99` RAR
/// continuation volume whose folder has already unpacked into `.unpacked/`.
pub(super) fn should_hide_from_listing(path: &Path) -> bool {
    if is_unpack_marker(path) {
        return true;
    }
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    if !volumes::is_numbered_rar_extension(ext) {
        return false;
    }
    path.parent()
        .is_some_and(|dir| marker_is_valid(&dir.join(UNPACKED_DIR_NAME).join(COMPLETE_MARKER_NAME)))
}
