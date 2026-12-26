//! File operations used by placement. Implemented over the real filesystem in
//! the server crate and by a fake in tests.

use std::path::{Path, PathBuf};

use async_trait::async_trait;
use serde::{Deserialize, Serialize};

use crate::domain::CoreError;

/// How a finished file is put into the library path.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LinkKind {
    Hardlink,
    Symlink,
    Copy,
    Move,
}

/// Filesystem operations. Every method runs off the async runtime threads.
#[async_trait]
pub trait FileOps: Send + Sync {
    async fn exists(&self, path: &Path) -> Result<bool, CoreError>;
    async fn is_symlink(&self, _path: &Path) -> Result<bool, CoreError> {
        Ok(false)
    }
    async fn create_dir_all(&self, path: &Path) -> Result<(), CoreError>;

    /// Puts `source` at `target` with the given method. Fails with `Invalid` if
    /// `target` exists; never overwrites.
    async fn place(&self, source: &Path, target: &Path, kind: LinkKind) -> Result<(), CoreError>;

    /// Puts `source` at `target` with the given method, atomically replacing any
    /// existing file or symlink at `target`. Refuses to replace a directory.
    async fn replace(&self, source: &Path, target: &Path, kind: LinkKind) -> Result<(), CoreError>;

    /// Removes a file. Removing a missing file is `Ok`.
    async fn remove_file(&self, path: &Path) -> Result<(), CoreError>;

    /// True when `target` already holds the result of placing `source` with `kind`,
    /// so a second run after a crash is a no-op instead of a conflict: a symlink
    /// that points at `source`, a hard link to the same file, a copy of the same
    /// size, or, for a move, a target that exists while `source` is gone. A target
    /// that does not exist is `false`.
    async fn is_placed(
        &self,
        source: &Path,
        target: &Path,
        kind: LinkKind,
    ) -> Result<bool, CoreError>;

    /// True when `path`, with the symbolic links of its existing ancestors
    /// resolved, lies inside `root` (also resolved). Called after the folder is
    /// created and before a file is placed, so a symlink inside the library cannot
    /// lead a file outside it. `Invalid` when `root` does not exist.
    async fn confined(&self, root: &Path, path: &Path) -> Result<bool, CoreError>;

    /// True when both paths are on the same filesystem, so a hardlink can work.
    async fn same_filesystem(&self, a: &Path, b: &Path) -> Result<bool, CoreError>;

    /// The files under a folder, recursively, with their sizes.
    async fn list_files(&self, folder: &Path) -> Result<Vec<(PathBuf, u64)>, CoreError>;
}
