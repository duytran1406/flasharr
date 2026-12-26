//! A fake filesystem for placement tests.

use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
    sync::Mutex,
};

use async_trait::async_trait;

use crate::{
    domain::CoreError,
    ports::{FileOps, LinkKind},
};

use super::script::{lock, Recorder, Script};

/// One mutating operation the fake received.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileOp {
    CreateDirAll(PathBuf),
    Place {
        source: PathBuf,
        target: PathBuf,
        kind: LinkKind,
    },
    Replace {
        source: PathBuf,
        target: PathBuf,
        kind: LinkKind,
    },
    RemoveFile(PathBuf),
}

/// An in-memory filesystem of files with sizes and directories.
///
/// A queued error in `failures` makes the next mutating operation fail with it.
/// `same_filesystem` answers `true` unless scripted.
#[derive(Default)]
pub struct FakeFileOps {
    files: Mutex<BTreeMap<PathBuf, u64>>,
    dirs: Mutex<BTreeSet<PathBuf>>,
    /// What `place` did, by target: the source and kind it was placed with.
    placed: Mutex<BTreeMap<PathBuf, (PathBuf, LinkKind)>>,
    pub failures: Script<CoreError>,
    pub same_fs: Script<Result<bool, CoreError>>,
    /// Answers for `confined`; `true` unless scripted.
    pub confined: Script<Result<bool, CoreError>>,
    pub ops: Recorder<FileOp>,
}

impl FakeFileOps {
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates a file of the given size, without recording an operation.
    pub fn add_file(&self, path: impl Into<PathBuf>, size: u64) {
        lock(&self.files).insert(path.into(), size);
    }

    /// Creates a folder and its ancestors, without recording an operation.
    pub fn add_dir(&self, path: impl AsRef<Path>) {
        let mut dirs = lock(&self.dirs);
        for ancestor in path
            .as_ref()
            .ancestors()
            .filter(|a| !a.as_os_str().is_empty())
        {
            dirs.insert(ancestor.to_path_buf());
        }
    }

    /// The size of a file, if it exists.
    pub fn file_size(&self, path: &Path) -> Option<u64> {
        lock(&self.files).get(path).copied()
    }

    fn scripted_failure(&self) -> Result<(), CoreError> {
        self.failures.next().map_or(Ok(()), Err)
    }
}

#[async_trait]
impl FileOps for FakeFileOps {
    async fn exists(&self, path: &Path) -> Result<bool, CoreError> {
        let is_file = lock(&self.files).contains_key(path);
        Ok(is_file || lock(&self.dirs).contains(path))
    }

    async fn create_dir_all(&self, path: &Path) -> Result<(), CoreError> {
        self.ops.record(FileOp::CreateDirAll(path.to_path_buf()));
        self.scripted_failure()?;
        let mut dirs = lock(&self.dirs);
        for ancestor in path.ancestors().filter(|a| !a.as_os_str().is_empty()) {
            dirs.insert(ancestor.to_path_buf());
        }
        Ok(())
    }

    async fn place(&self, source: &Path, target: &Path, kind: LinkKind) -> Result<(), CoreError> {
        self.ops.record(FileOp::Place {
            source: source.to_path_buf(),
            target: target.to_path_buf(),
            kind,
        });
        self.scripted_failure()?;
        let mut files = lock(&self.files);
        if files.contains_key(target) {
            return Err(CoreError::invalid(format!(
                "{} already exists",
                target.display()
            )));
        }
        let size = files
            .get(source)
            .copied()
            .ok_or_else(|| CoreError::not_found(format!("{} does not exist", source.display())))?;
        if kind == LinkKind::Move {
            files.remove(source);
        }
        files.insert(target.to_path_buf(), size);
        lock(&self.placed).insert(target.to_path_buf(), (source.to_path_buf(), kind));
        Ok(())
    }

    async fn replace(&self, source: &Path, target: &Path, kind: LinkKind) -> Result<(), CoreError> {
        self.ops.record(FileOp::Replace {
            source: source.to_path_buf(),
            target: target.to_path_buf(),
            kind,
        });
        self.scripted_failure()?;
        if lock(&self.dirs).contains(target) && !lock(&self.files).contains_key(target) {
            return Err(CoreError::invalid(format!(
                "{} is a directory and cannot be overwritten.",
                target.display()
            )));
        }
        let mut files = lock(&self.files);
        let size = files
            .get(source)
            .copied()
            .ok_or_else(|| CoreError::not_found(format!("{} does not exist", source.display())))?;
        if kind == LinkKind::Move {
            files.remove(source);
        }
        files.insert(target.to_path_buf(), size);
        lock(&self.placed).insert(target.to_path_buf(), (source.to_path_buf(), kind));
        Ok(())
    }

    async fn remove_file(&self, path: &Path) -> Result<(), CoreError> {
        self.ops.record(FileOp::RemoveFile(path.to_path_buf()));
        self.scripted_failure()?;
        lock(&self.files).remove(path);
        Ok(())
    }

    async fn is_placed(
        &self,
        source: &Path,
        target: &Path,
        kind: LinkKind,
    ) -> Result<bool, CoreError> {
        let exists = lock(&self.files).contains_key(target);
        let same = lock(&self.placed).get(target) == Some(&(source.to_path_buf(), kind));
        Ok(exists && same)
    }

    async fn confined(&self, _root: &Path, _path: &Path) -> Result<bool, CoreError> {
        self.confined.next().unwrap_or(Ok(true))
    }

    async fn same_filesystem(&self, _a: &Path, _b: &Path) -> Result<bool, CoreError> {
        self.same_fs.next().unwrap_or(Ok(true))
    }

    async fn list_files(&self, folder: &Path) -> Result<Vec<(PathBuf, u64)>, CoreError> {
        let files = lock(&self.files);
        Ok(files
            .iter()
            .filter(|(path, _)| path.starts_with(folder))
            .map(|(path, size)| (path.clone(), *size))
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::ErrorClass;

    #[tokio::test]
    async fn place_links_or_moves_and_never_overwrites() {
        let fs = FakeFileOps::new();
        fs.add_file("/dl/a.mkv", 100);
        fs.place(
            Path::new("/dl/a.mkv"),
            Path::new("/lib/a.mkv"),
            LinkKind::Hardlink,
        )
        .await
        .unwrap();
        assert_eq!(
            fs.file_size(Path::new("/dl/a.mkv")),
            Some(100),
            "a link keeps the source"
        );
        assert_eq!(fs.file_size(Path::new("/lib/a.mkv")), Some(100));

        let again = fs
            .place(
                Path::new("/dl/a.mkv"),
                Path::new("/lib/a.mkv"),
                LinkKind::Copy,
            )
            .await;
        assert_eq!(again.unwrap_err().class(), &ErrorClass::Invalid);

        fs.place(
            Path::new("/dl/a.mkv"),
            Path::new("/lib/b.mkv"),
            LinkKind::Move,
        )
        .await
        .unwrap();
        assert!(
            !fs.exists(Path::new("/dl/a.mkv")).await.unwrap(),
            "a move removes the source"
        );
        let missing = fs
            .place(
                Path::new("/dl/none"),
                Path::new("/lib/c"),
                LinkKind::Symlink,
            )
            .await;
        assert_eq!(missing.unwrap_err().class(), &ErrorClass::NotFound);
        assert_eq!(fs.ops.count(), 4);
    }

    #[tokio::test]
    async fn scripted_failures_hit_the_next_mutation_only() {
        let fs = FakeFileOps::new();
        fs.failures.push(CoreError::permanent("disk full"));
        let first = fs.create_dir_all(Path::new("/lib/Show/Season 01")).await;
        assert_eq!(first.unwrap_err().class(), &ErrorClass::Permanent);
        fs.create_dir_all(Path::new("/lib/Show/Season 01"))
            .await
            .unwrap();
        assert!(fs.exists(Path::new("/lib/Show")).await.unwrap());
        let expected = FileOp::CreateDirAll(PathBuf::from("/lib/Show/Season 01"));
        assert_eq!(fs.ops.calls(), vec![expected.clone(), expected]);
    }

    #[tokio::test]
    async fn is_placed_knows_its_own_placements_and_confined_is_scriptable() {
        let fs = FakeFileOps::new();
        fs.add_file("/dl/a.mkv", 100);
        let (source, target) = (Path::new("/dl/a.mkv"), Path::new("/lib/a.mkv"));
        assert!(!fs.is_placed(source, target, LinkKind::Move).await.unwrap());
        fs.place(source, target, LinkKind::Move).await.unwrap();
        assert!(fs.is_placed(source, target, LinkKind::Move).await.unwrap());
        assert!(!fs.is_placed(source, target, LinkKind::Copy).await.unwrap());
        assert!(!fs
            .is_placed(Path::new("/dl/other.mkv"), target, LinkKind::Move)
            .await
            .unwrap());
        fs.remove_file(target).await.unwrap();
        assert!(!fs.is_placed(source, target, LinkKind::Move).await.unwrap());

        assert!(fs.confined(Path::new("/lib"), target).await.unwrap());
        fs.confined.push(Ok(false));
        assert!(!fs.confined(Path::new("/lib"), target).await.unwrap());
        assert!(fs.confined(Path::new("/lib"), target).await.unwrap());
    }

    #[tokio::test]
    async fn remove_list_and_same_filesystem() {
        let fs = FakeFileOps::new();
        fs.add_file("/dl/show/e1.mkv", 1);
        fs.add_file("/dl/show/e2.mkv", 2);
        fs.add_file("/dl/other.mkv", 3);
        let listed = fs.list_files(Path::new("/dl/show")).await.unwrap();
        assert_eq!(listed.iter().map(|(_, size)| *size).sum::<u64>(), 3);
        fs.remove_file(Path::new("/dl/show/e1.mkv")).await.unwrap();
        fs.remove_file(Path::new("/dl/show/e1.mkv")).await.unwrap();
        assert_eq!(fs.list_files(Path::new("/dl/show")).await.unwrap().len(), 1);

        assert!(fs
            .same_filesystem(Path::new("/a"), Path::new("/b"))
            .await
            .unwrap());
        fs.same_fs.push(Ok(false));
        assert!(!fs
            .same_filesystem(Path::new("/a"), Path::new("/b"))
            .await
            .unwrap());
    }
}
