//! The real [`FileOps`]: the filesystem of the machine Flasharr runs on.

use std::path::{Path, PathBuf};

use async_trait::async_trait;
use flasharr_core::{
    domain::CoreError,
    ports::{FileOps, LinkKind},
};

use super::{fs_sync as sync, unpack};

/// File operations over `std::fs`, each run on a blocking thread so no call
/// holds up the async runtime.
#[derive(Debug, Clone, Copy, Default)]
pub struct RealFileOps;

/// Alias for [`RealFileOps`].
pub type LocalFileOps = RealFileOps;

impl RealFileOps {
    /// Explicitly unpacks any `.zip` or stored RAR4/RAR5 archives inside `folder`
    /// into `<folder>/.unpacked/`.
    pub async fn unpack_dir(&self, folder: &Path) -> Result<unpack::UnpackReport, CoreError> {
        let folder = folder.to_path_buf();
        blocking(move || unpack::unpack_archives_in_dir(&folder).map_err(CoreError::from)).await
    }
}

fn list_files_with_unpack(folder: &Path) -> Result<Vec<(PathBuf, u64)>, CoreError> {
    unpack::auto_unpack_tree(folder);
    let mut entries = sync::list_files(folder)?;
    entries.retain(|(path, _)| !unpack::should_hide_from_listing(path));
    Ok(entries)
}

async fn blocking<T, F>(work: F) -> Result<T, CoreError>
where
    T: Send + 'static,
    F: FnOnce() -> Result<T, CoreError> + Send + 'static,
{
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|_| CoreError::permanent("A file operation was interrupted."))?
}

#[async_trait]
impl FileOps for RealFileOps {
    async fn exists(&self, path: &Path) -> Result<bool, CoreError> {
        let path = path.to_path_buf();
        blocking(move || sync::exists(&path)).await
    }

    async fn is_symlink(&self, path: &Path) -> Result<bool, CoreError> {
        let path = path.to_path_buf();
        blocking(move || sync::is_symlink(&path)).await
    }

    async fn create_dir_all(&self, path: &Path) -> Result<(), CoreError> {
        let path = path.to_path_buf();
        blocking(move || sync::create_dir_all(&path)).await
    }

    async fn place(&self, source: &Path, target: &Path, kind: LinkKind) -> Result<(), CoreError> {
        let (source, target) = (source.to_path_buf(), target.to_path_buf());
        blocking(move || sync::place(&source, &target, kind)).await
    }

    async fn replace(&self, source: &Path, target: &Path, kind: LinkKind) -> Result<(), CoreError> {
        let (source, target) = (source.to_path_buf(), target.to_path_buf());
        blocking(move || sync::replace(&source, &target, kind)).await
    }

    async fn remove_file(&self, path: &Path) -> Result<(), CoreError> {
        let path = path.to_path_buf();
        blocking(move || sync::remove_file(&path)).await
    }

    async fn is_placed(
        &self,
        source: &Path,
        target: &Path,
        kind: LinkKind,
    ) -> Result<bool, CoreError> {
        let (source, target) = (source.to_path_buf(), target.to_path_buf());
        blocking(move || sync::is_placed(&source, &target, kind)).await
    }

    async fn confined(&self, root: &Path, path: &Path) -> Result<bool, CoreError> {
        let (root, path) = (root.to_path_buf(), path.to_path_buf());
        blocking(move || sync::confined(&root, &path)).await
    }

    async fn same_filesystem(&self, a: &Path, b: &Path) -> Result<bool, CoreError> {
        let (a, b) = (a.to_path_buf(), b.to_path_buf());
        blocking(move || sync::same_filesystem(&a, &b)).await
    }

    async fn list_files(&self, folder: &Path) -> Result<Vec<(PathBuf, u64)>, CoreError> {
        let folder = folder.to_path_buf();
        blocking(move || list_files_with_unpack(&folder)).await
    }
}

#[cfg(test)]
#[path = "fileops_tests.rs"]
mod tests;
