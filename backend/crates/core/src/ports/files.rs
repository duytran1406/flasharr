//! File operations used by placement. Implemented over the real filesystem in
//! the server crate and by a fake in tests.

use std::path::{Path, PathBuf};

use async_trait::async_trait;

use crate::domain::CoreError;

/// How a finished file is put into the library path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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
    async fn create_dir_all(&self, path: &Path) -> Result<(), CoreError>;

    /// Puts `source` at `target` with the given method. Fails with `Invalid` if
    /// `target` exists; never overwrites.
    async fn place(&self, source: &Path, target: &Path, kind: LinkKind) -> Result<(), CoreError>;

    /// Removes a file. Removing a missing file is `Ok`.
    async fn remove_file(&self, path: &Path) -> Result<(), CoreError>;

    /// True when both paths are on the same filesystem, so a hardlink can work.
    async fn same_filesystem(&self, a: &Path, b: &Path) -> Result<bool, CoreError>;

    /// The files under a folder, recursively, with their sizes.
    async fn list_files(&self, folder: &Path) -> Result<Vec<(PathBuf, u64)>, CoreError>;
}
