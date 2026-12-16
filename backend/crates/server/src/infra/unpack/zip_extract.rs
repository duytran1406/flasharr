//! Pure-Rust `.zip` extractor using `zip` (`deflate` + `stored`) with zip-slip,
//! executable-malware, symlink, and zip-bomb quota/ratio guards.

use std::{fs::File, path::Path};

use zip::{result::ZipError, ZipArchive};

use super::{
    safety::{
        classify_entry_path, ActiveEntryWriter, EntryDisposition, StreamCopyOutcome, StreamQuota,
    },
    UnpackConfig, UnpackError, UnpackReport,
};

pub(super) fn extract_zip_archive(
    archive_path: &Path,
    unpacked_dir: &Path,
    config: &UnpackConfig,
    report: &mut UnpackReport,
) -> Result<(), UnpackError> {
    let file = File::open(archive_path).map_err(|err| UnpackError::Io {
        path: archive_path.to_path_buf(),
        message: err.to_string(),
    })?;
    let mut archive = ZipArchive::new(file).map_err(|err| map_zip_error(archive_path, err))?;
    if archive.len() > config.max_entries {
        return Err(UnpackError::QuotaExceeded(format!(
            "zip '{}' has {} entries, exceeding max_entries ({})",
            archive_path.display(),
            archive.len(),
            config.max_entries
        )));
    }
    for idx in 0..archive.len() {
        extract_zip_entry(
            archive_path,
            &mut archive,
            idx,
            unpacked_dir,
            config,
            report,
        )?;
    }
    report.archives_processed.push(archive_path.to_path_buf());
    Ok(())
}

fn extract_zip_entry(
    archive_path: &Path,
    archive: &mut ZipArchive<File>,
    idx: usize,
    unpacked_dir: &Path,
    config: &UnpackConfig,
    report: &mut UnpackReport,
) -> Result<(), UnpackError> {
    let mut entry = archive
        .by_index(idx)
        .map_err(|err| map_zip_error(archive_path, err))?;
    let is_symlink = entry.is_symlink()
        || entry
            .unix_mode()
            .is_some_and(|mode| (mode & 0o170_000) == 0o120_000);
    let raw_name = entry.name().to_owned();
    let rel_path = match classify_entry_path(&raw_name, is_symlink) {
        EntryDisposition::Directory => return Ok(()),
        EntryDisposition::UnsafePath(raw) => {
            report.rejected_unsafe_paths.push(raw);
            return Ok(());
        }
        EntryDisposition::Dangerous(raw) => {
            report.rejected_dangerous_entries.push(raw);
            return Ok(());
        }
        EntryDisposition::Ignored(raw) => {
            if !entry.is_dir() {
                report.ignored_entries.push(raw);
            }
            return Ok(());
        }
        EntryDisposition::Extract(rel_path) => {
            if entry.is_dir() {
                return Ok(());
            }
            rel_path
        }
    };
    let mut quota = StreamQuota {
        config,
        total_extracted: &mut report.bytes_extracted,
        compressed_hint: Some(entry.compressed_size()),
    };
    quota.precheck_declared_sizes(&raw_name, entry.size())?;
    let mut writer = ActiveEntryWriter::create(unpacked_dir, &rel_path, raw_name.clone())?;
    match writer.write_stream(archive_path, &mut entry, &mut quota)? {
        StreamCopyOutcome::Copied(_) => {
            let dest = writer.finish(None)?;
            report.extracted_files.push(dest);
        }
        StreamCopyOutcome::DisguisedExecutable(_) => {
            drop(writer);
            report.rejected_dangerous_entries.push(raw_name);
        }
    }
    Ok(())
}

fn map_zip_error(archive_path: &Path, err: ZipError) -> UnpackError {
    match err {
        ZipError::UnsupportedArchive(msg) => {
            let lower = msg.to_ascii_lowercase();
            if lower.contains("password") || lower.contains("encrypt") {
                UnpackError::EncryptedArchive(format!("{}: {msg}", archive_path.display()))
            } else {
                UnpackError::CorruptArchive {
                    archive: archive_path.to_path_buf(),
                    reason: format!("unsupported zip feature: {msg}"),
                }
            }
        }
        ZipError::Io(io_err) => UnpackError::Io {
            path: archive_path.to_path_buf(),
            message: io_err.to_string(),
        },
        ZipError::InvalidArchive(msg) => UnpackError::CorruptArchive {
            archive: archive_path.to_path_buf(),
            reason: msg.to_string(),
        },
        ZipError::FileNotFound => UnpackError::CorruptArchive {
            archive: archive_path.to_path_buf(),
            reason: "zip central directory entry missing".to_owned(),
        },
        _ => UnpackError::CorruptArchive {
            archive: archive_path.to_path_buf(),
            reason: err.to_string(),
        },
    }
}
