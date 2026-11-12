//! The partial file: how much of it exists, and turning it into the final file.
//!
//! Bytes go to `<file>.part` and the file gets its real name only when it is
//! complete and checked, so Sonarr and Radarr never see a partial file
//! (`specs/acquisition.md` rule 20).

use std::{io, path::Path};

use tokio::{fs, io::AsyncReadExt};

use crate::{content, job::FileTarget, retry::Failure};

/// Bytes already in the partial file, 0 when there is none.
pub async fn existing_len(part: &Path) -> Result<u64, Failure> {
    match fs::metadata(part).await {
        Ok(meta) => Ok(meta.len()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(0),
        Err(error) => Err(local(&error, part, "read the partial file")),
    }
}

/// Empties the partial file so the next attempt starts from byte 0.
pub async fn discard(part: &Path) -> Result<(), Failure> {
    match fs::remove_file(part).await {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(local(&error, part, "remove the partial file")),
    }
}

/// Checks the complete partial file and renames it to its final name.
///
/// A file that fails the content check is removed, so a later retry fetches it
/// again instead of finding the same bad bytes.
pub async fn finalize(file: &FileTarget, size: u64) -> Result<(), Failure> {
    let part = file.part_path();
    let head = read_head(&part).await?;
    let name = file
        .path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    if let Err(reason) = content::check(&name, &head) {
        discard(&part).await?;
        return Err(Failure::BadContent { reason });
    }
    fs::rename(&part, &file.path)
        .await
        .map_err(|error| local(&error, &file.path, "rename the finished file"))?;
    file.done.store(size, std::sync::atomic::Ordering::Relaxed);
    Ok(())
}

/// When the final file is already there from an earlier run, and its size is
/// right (or unknown), the file needs no transfer.
pub async fn already_complete(file: &FileTarget, expected: Option<u64>) -> Result<bool, Failure> {
    match fs::metadata(&file.path).await {
        Ok(meta) if expected.is_none_or(|size| size == meta.len()) => {
            file.done
                .store(meta.len(), std::sync::atomic::Ordering::Relaxed);
            Ok(true)
        }
        Ok(meta) => Err(Failure::SizeMismatch {
            expected: expected.unwrap_or(0),
            actual: meta.len(),
        }),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(local(&error, &file.path, "read the finished file")),
    }
}

async fn read_head(part: &Path) -> Result<Vec<u8>, Failure> {
    let mut handle = fs::File::open(part)
        .await
        .map_err(|error| local(&error, part, "read the partial file"))?;
    let mut head = vec![0u8; content::SNIFF_LEN];
    let mut filled = 0;
    while filled < head.len() {
        let read = handle
            .read(&mut head[filled..])
            .await
            .map_err(|error| local(&error, part, "read the partial file"))?;
        if read == 0 {
            break;
        }
        filled += read;
    }
    head.truncate(filled);
    Ok(head)
}

/// A local file failure that names the path, for the error message.
pub fn local(error: &io::Error, path: &Path, action: &'static str) -> Failure {
    Failure::Local {
        kind: error.kind(),
        path: path.to_path_buf(),
        action,
    }
}
