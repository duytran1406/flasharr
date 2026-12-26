//! The blocking filesystem operations behind [`super::RealFileOps`].
//!
//! Ported from the legacy `downloader/artifact_placement.rs` (`move_exact`,
//! `symlink_exact`, the library-escape check). Every function here may block;
//! the async wrapper runs them on a blocking thread.

use std::{
    fs, io,
    path::{Component, Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

use flasharr_core::{domain::CoreError, ports::LinkKind};

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// A failed filesystem call as a [`CoreError`]. The message names the action,
/// the path and the kind of failure, never an OS error number.
pub(super) fn io_error(action: &str, path: &Path, error: &io::Error) -> CoreError {
    let message = format!("Cannot {action} {}: {}.", path.display(), error.kind());
    match error.kind() {
        io::ErrorKind::NotFound => CoreError::not_found(message),
        io::ErrorKind::AlreadyExists | io::ErrorKind::InvalidInput => CoreError::invalid(message),
        io::ErrorKind::Interrupted | io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock => {
            CoreError::transient(message)
        }
        _ => CoreError::permanent(message),
    }
}

pub(super) fn exists(path: &Path) -> Result<bool, CoreError> {
    match fs::metadata(path) {
        Ok(_) => Ok(true),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(io_error("look at", path, &error)),
    }
}

pub(super) fn is_symlink(path: &Path) -> Result<bool, CoreError> {
    match fs::symlink_metadata(path) {
        Ok(meta) => Ok(meta.file_type().is_symlink()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(io_error("look at", path, &error)),
    }
}

pub(super) fn create_dir_all(path: &Path) -> Result<(), CoreError> {
    fs::create_dir_all(path).map_err(|error| io_error("create the folder", path, &error))
}

pub(super) fn remove_file(path: &Path) -> Result<(), CoreError> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(io_error("remove", path, &error)),
    }
}

/// Puts `source` at `target`. Never overwrites: an existing `target` of any kind,
/// a dangling symlink included, is `Invalid`.
pub(super) fn place(source: &Path, target: &Path, kind: LinkKind) -> Result<(), CoreError> {
    check_source(source, kind)?;
    if fs::symlink_metadata(target).is_ok() {
        return Err(CoreError::invalid(format!(
            "{} already exists.",
            target.display()
        )));
    }
    if let Some(parent) = target.parent() {
        create_dir_all(parent)?;
    }
    match kind {
        LinkKind::Symlink => symlink(source, target),
        LinkKind::Hardlink => {
            match fs::hard_link(source, target) {
                Ok(()) => Ok(()),
                Err(error) if error.kind() == io::ErrorKind::CrossesDevices => {
                    tracing::warn!(
                        source = %source.display(),
                        target = %target.display(),
                        "hardlink crossed mount boundary (EXDEV); falling back to copy"
                    );
                    copy_new(source, target)
                }
                Err(error) => Err(io_error("link", target, &error)),
            }
        }
        LinkKind::Copy => copy_new(source, target),
        LinkKind::Move => move_file(source, target),
    }
}

/// Puts `source` at `target`, atomically replacing any existing file or symlink
/// via a sibling temp path + `rename`. Refuses to replace a directory.
pub(super) fn replace(source: &Path, target: &Path, kind: LinkKind) -> Result<(), CoreError> {
    check_source(source, kind)?;
    match fs::symlink_metadata(target) {
        Ok(meta) => {
            if meta.file_type().is_dir() {
                return Err(CoreError::invalid(format!(
                    "{} is a directory and cannot be overwritten.",
                    target.display()
                )));
            }
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return place(source, target, kind);
        }
        Err(error) => return Err(io_error("look at", target, &error)),
    }
    let Some(parent) = target.parent() else {
        return Err(CoreError::invalid(format!(
            "{} has no parent folder.",
            target.display()
        )));
    };
    create_dir_all(parent)?;
    if kind == LinkKind::Move {
        match fs::rename(source, target) {
            Ok(()) => return Ok(()),
            Err(error) if error.kind() == io::ErrorKind::CrossesDevices => {
                let tmp = sibling_temp_path(parent, target);
                copy_new(source, &tmp)?;
                if let Err(error) = fs::rename(&tmp, target) {
                    let _ = fs::remove_file(&tmp);
                    return Err(io_error("replace", target, &error));
                }
                if let Err(error) = fs::remove_file(source) {
                    return Err(io_error("remove the source", source, &error));
                }
                return Ok(());
            }
            Err(error) => return Err(io_error("replace", target, &error)),
        }
    }
    let tmp = sibling_temp_path(parent, target);
    let stage = match kind {
        LinkKind::Symlink => symlink(source, &tmp),
        LinkKind::Hardlink => {
            match fs::hard_link(source, &tmp) {
                Ok(()) => Ok(()),
                Err(error) if error.kind() == io::ErrorKind::CrossesDevices => {
                    tracing::warn!(
                        source = %source.display(),
                        target = %target.display(),
                        "hardlink crossed mount boundary (EXDEV); falling back to copy"
                    );
                    copy_new(source, &tmp)
                }
                Err(error) => Err(io_error("link", &tmp, &error)),
            }
        }
        LinkKind::Copy => copy_new(source, &tmp),
        LinkKind::Move => unreachable!(),
    };
    if let Err(error) = stage {
        let _ = fs::remove_file(&tmp);
        return Err(error);
    }
    if let Err(error) = fs::rename(&tmp, target) {
        let _ = fs::remove_file(&tmp);
        return Err(io_error("replace", target, &error));
    }
    Ok(())
}

fn sibling_temp_path(parent: &Path, target: &Path) -> PathBuf {
    let name = target
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("file");
    let seq = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    parent.join(format!(".{name}.flasharr-tmp.{}.{seq}", std::process::id()))
}

/// A symlink may point through other symlinks; every other way needs the real file.
fn check_source(source: &Path, kind: LinkKind) -> Result<(), CoreError> {
    let metadata = if kind == LinkKind::Symlink {
        fs::metadata(source)
    } else {
        fs::symlink_metadata(source)
    }
    .map_err(|error| io_error("read", source, &error))?;
    if metadata.is_file() {
        Ok(())
    } else {
        Err(CoreError::invalid(format!(
            "{} is not a regular file.",
            source.display()
        )))
    }
}

#[cfg(unix)]
fn symlink(source: &Path, target: &Path) -> Result<(), CoreError> {
    std::os::unix::fs::symlink(source, target).map_err(|error| io_error("link", target, &error))
}

#[cfg(not(unix))]
fn symlink(_source: &Path, _target: &Path) -> Result<(), CoreError> {
    Err(CoreError::permanent(
        "Symbolic links are not supported on this system.",
    ))
}

/// Copies to a new file, flushes it to disk, and removes the partial file if
/// anything fails (`specs/placement-import.md` rule 63).
fn copy_new(source: &Path, target: &Path) -> Result<(), CoreError> {
    let mut input = fs::File::open(source).map_err(|error| io_error("open", source, &error))?;
    let mut output = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(target)
        .map_err(|error| io_error("create", target, &error))?;
    if let Err(error) = io::copy(&mut input, &mut output).and_then(|_| output.sync_all()) {
        drop(output);
        let _ = fs::remove_file(target);
        return Err(io_error("copy to", target, &error));
    }
    Ok(())
}

/// Renames; across filesystems copies and then deletes the source. If the source
/// cannot be deleted the copy is removed again, so the move either happened or
/// left everything as it was.
fn move_file(source: &Path, target: &Path) -> Result<(), CoreError> {
    match fs::rename(source, target) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::CrossesDevices => {
            copy_new(source, target)?;
            if let Err(error) = fs::remove_file(source) {
                let _ = fs::remove_file(target);
                return Err(io_error("remove the source", source, &error));
            }
            Ok(())
        }
        Err(error) => Err(io_error("move to", target, &error)),
    }
}

/// True when `target` already holds the result of placing `source` with `kind`.
pub(super) fn is_placed(source: &Path, target: &Path, kind: LinkKind) -> Result<bool, CoreError> {
    let Ok(target_meta) = fs::symlink_metadata(target) else {
        return Ok(false);
    };
    Ok(match kind {
        LinkKind::Symlink => {
            target_meta.file_type().is_symlink()
                && fs::read_link(target).is_ok_and(|link| link == source)
        }
        LinkKind::Hardlink => target_meta.is_file() && same_file(source, target),
        LinkKind::Copy => {
            target_meta.is_file()
                && fs::symlink_metadata(source)
                    .is_ok_and(|m| m.is_file() && m.len() == target_meta.len())
        }
        LinkKind::Move => target_meta.is_file() && fs::symlink_metadata(source).is_err(),
    })
}

#[cfg(unix)]
fn same_file(a: &Path, b: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    match (fs::symlink_metadata(a), fs::symlink_metadata(b)) {
        (Ok(a), Ok(b)) => a.dev() == b.dev() && a.ino() == b.ino(),
        _ => false,
    }
}

#[cfg(not(unix))]
fn same_file(_a: &Path, _b: &Path) -> bool {
    false
}

/// True when `path`, with the symlinks of its existing ancestors resolved, is
/// inside `root`. `Invalid` when `root` does not exist.
pub(super) fn confined(root: &Path, path: &Path) -> Result<bool, CoreError> {
    let root = fs::canonicalize(root).map_err(|error| match error.kind() {
        io::ErrorKind::NotFound => CoreError::invalid(format!(
            "The library folder {} does not exist.",
            root.display()
        )),
        _ => io_error("resolve", root, &error),
    })?;
    Ok(resolve_existing(path)?.is_some_and(|resolved| resolved.starts_with(&root)))
}

/// Canonicalises the deepest ancestor of `path` that exists and appends what
/// does not exist yet. `None` when the rest would climb with `..`.
fn resolve_existing(path: &Path) -> Result<Option<PathBuf>, CoreError> {
    let mut rest: Vec<std::ffi::OsString> = Vec::new();
    let mut at = path;
    loop {
        match fs::symlink_metadata(at) {
            Ok(_) => break,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                let Some(name) = at.file_name() else {
                    return Ok(None);
                };
                rest.push(name.to_owned());
                let Some(parent) = at.parent() else {
                    return Ok(None);
                };
                at = parent;
            }
            Err(error) => return Err(io_error("look at", at, &error)),
        }
    }
    let mut resolved = fs::canonicalize(at).map_err(|error| io_error("resolve", at, &error))?;
    if Path::new(path)
        .components()
        .any(|c| c == Component::ParentDir)
    {
        return Ok(None);
    }
    resolved.extend(rest.iter().rev());
    Ok(Some(resolved))
}

/// Hardlinks need one mount, not just one device: two Docker bind mounts
/// of the same filesystem have equal st_dev but link(2) returns EXDEV.
#[cfg(unix)]
pub(crate) fn same_filesystem(a: &Path, b: &Path) -> Result<bool, CoreError> {
    let mount = |path: &Path| {
        let existing = path
            .ancestors()
            .find(|ancestor| fs::symlink_metadata(ancestor).is_ok())
            .ok_or_else(|| CoreError::not_found(format!("{} has no folder.", path.display())))?;
        mount_id(existing).map_err(|error| io_error("identify the mount for", existing, &error))
    };
    Ok(mount(a)? == mount(b)?)
}

#[cfg(target_os = "linux")]
fn mount_id(path: &Path) -> io::Result<u64> {
    use std::os::fd::AsRawFd;
    let file = fs::File::open(path)?;
    let info = fs::read_to_string(format!("/proc/self/fdinfo/{}", file.as_raw_fd()))?;
    info.lines()
        .find_map(|line| line.strip_prefix("mnt_id:"))
        .and_then(|id| id.trim().parse().ok())
        .ok_or(io::ErrorKind::InvalidData.into())
}

#[cfg(all(unix, not(target_os = "linux")))]
fn mount_id(path: &Path) -> io::Result<u64> {
    use std::os::unix::fs::MetadataExt;
    Ok(fs::metadata(path)?.dev())
}

#[cfg(not(unix))]
pub(crate) fn same_filesystem(_a: &Path, _b: &Path) -> Result<bool, CoreError> {
    Ok(false)
}

/// Every regular file under `folder`, symlinks skipped, with sizes, sorted by path.
/// A folder that does not exist has no files.
pub(super) fn list_files(folder: &Path) -> Result<Vec<(PathBuf, u64)>, CoreError> {
    let mut found = Vec::new();
    walk(folder, &mut found)?;
    found.sort();
    Ok(found)
}

fn walk(folder: &Path, found: &mut Vec<(PathBuf, u64)>) -> Result<(), CoreError> {
    let entries = match fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(io_error("read the folder", folder, &error)),
    };
    for entry in entries {
        let path = entry
            .map_err(|error| io_error("read the folder", folder, &error))?
            .path();
        let metadata =
            fs::symlink_metadata(&path).map_err(|error| io_error("look at", &path, &error))?;
        if metadata.file_type().is_symlink() {
            continue;
        }
        if metadata.is_dir() {
            walk(&path, found)?;
        } else if metadata.is_file() {
            found.push((path, metadata.len()));
        }
    }
    Ok(())
}
