//! Carrying a plan out: the placement step of an acquisition.
//!
//! [`Placement::run`] is the one entry point. It is safe to run twice: a file
//! that is already placed is recognised (from the path recorded on the
//! acquisition, or by asking the filesystem) and left alone, so a rerun after a
//! failure or a crash completes what is missing and never duplicates or
//! overwrites anything.
//!
//! The caller (the acquisition supervisor) records the result: it calls
//! [`PlacementReport::apply_to`] on the acquisition it loaded and saves that
//! with `AcquisitionRepo::save_if_state`, so the placed paths are stored with
//! the state change.

use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

#[cfg(test)]
use super::plan::plan;
use super::{
    config::PlacementConfigSource,
    plan::{
        download_folder, plan_with_target_folder, validate_existing_target, NotApplicable,
        PlanOutcome, PlannedMove, SkipReason,
    },
};
use crate::{
    domain::{acquisition::Acquisition, media::MediaKind, CoreError},
    ports::{FileOps, LinkKind},
};

/// What happened to one file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileOutcome {
    /// Put in the library now. `fell_back` is true when a hard link was asked
    /// for and a copy was made, because the two folders are on different filesystems.
    Placed {
        path: PathBuf,
        kind: LinkKind,
        fell_back: bool,
    },
    /// Already in the library from an earlier run.
    AlreadyPlaced { path: PathBuf },
    /// Left where it is, on purpose.
    Skipped(SkipReason),
    /// Could not be placed. Placing again may succeed once the cause is fixed.
    Failed(CoreError),
}

/// The outcome for one file of the acquisition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FilePlacement {
    /// Position in `Acquisition::files`.
    pub index: usize,
    pub name: String,
    pub outcome: FileOutcome,
}

/// The overall result of a run, for the supervisor's state machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlacementOutcome {
    /// Every file that should be in the library is. Event: `Placed`.
    Placed,
    /// There was nothing to place: no media information, no library root, or no
    /// video among the files. Event: `PlacedWithoutImport`.
    NothingToPlace,
    /// At least one file failed. Event: `Fail`; the user can retry placement.
    Failed,
}

/// What a run did, file by file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlacementReport {
    /// Set when the acquisition is not to be placed at all.
    pub not_applicable: Option<NotApplicable>,
    /// One entry per file of the acquisition, in file order.
    pub files: Vec<FilePlacement>,
}

impl PlacementReport {
    /// The overall result.
    pub fn outcome(&self) -> PlacementOutcome {
        let failed = self
            .files
            .iter()
            .any(|f| matches!(f.outcome, FileOutcome::Failed(_)));
        if failed {
            PlacementOutcome::Failed
        } else if self.placed_paths().is_empty() {
            PlacementOutcome::NothingToPlace
        } else {
            PlacementOutcome::Placed
        }
    }

    /// Where each placed file is, new and earlier ones together.
    pub fn placed_paths(&self) -> Vec<&Path> {
        self.files
            .iter()
            .filter_map(|f| match &f.outcome {
                FileOutcome::Placed { path, .. } | FileOutcome::AlreadyPlaced { path } => {
                    Some(path.as_path())
                }
                _ => None,
            })
            .collect()
    }

    /// The first failure, to show the user and to keep as the acquisition's error.
    pub fn first_error(&self) -> Option<&CoreError> {
        self.files.iter().find_map(|f| match &f.outcome {
            FileOutcome::Failed(error) => Some(error),
            _ => None,
        })
    }

    /// Records the placed paths on the acquisition's files.
    pub fn apply_to(&self, acquisition: &mut Acquisition) {
        for file in &self.files {
            let path = match &file.outcome {
                FileOutcome::Placed { path, .. } | FileOutcome::AlreadyPlaced { path } => path,
                _ => continue,
            };
            if let Some(target) = acquisition.files.get_mut(file.index) {
                target.placed_path = Some(path.to_string_lossy().into_owned());
            }
        }
    }
}

/// Puts the files of finished acquisitions into the library.
pub struct Placement {
    files: Arc<dyn FileOps>,
    config: Arc<dyn PlacementConfigSource>,
}

impl Placement {
    pub fn new(files: Arc<dyn FileOps>, config: Arc<dyn PlacementConfigSource>) -> Self {
        Self { files, config }
    }

    /// Places the acquisition's files, found in its own download folder
    /// (`download root / download_folder(acquisition)`).
    ///
    /// `Err` only when the settings cannot be read. Everything that goes wrong
    /// with a file is in the report.
    pub async fn run(&self, acquisition: &Acquisition) -> Result<PlacementReport, CoreError> {
        let config = self.config.current().await?;
        let source_dir = config.download_root.join(download_folder(acquisition));
        self.run_with(acquisition, &source_dir, &config).await
    }

    /// Like [`Placement::run`], for files that are somewhere else, such as the
    /// content folder an external client reports.
    pub async fn run_in(
        &self,
        acquisition: &Acquisition,
        source_dir: &Path,
    ) -> Result<PlacementReport, CoreError> {
        let config = self.config.current().await?;
        self.run_with(acquisition, source_dir, &config).await
    }

    pub(super) async fn discover_external(
        &self,
        content: &Path,
    ) -> Result<
        (
            std::path::PathBuf,
            Vec<crate::domain::acquisition::AcquisitionFile>,
        ),
        CoreError,
    > {
        if !content.is_absolute()
            || content.components().any(|part| {
                matches!(
                    part,
                    std::path::Component::ParentDir | std::path::Component::CurDir
                )
            })
        {
            return Err(CoreError::invalid("Invalid torrent content path."));
        }
        let parent = content
            .parent()
            .filter(|p| !p.as_os_str().is_empty() && p.parent().is_some())
            .ok_or_else(|| CoreError::invalid("Invalid torrent content path."))?;
        // ponytail: the frozen FileOps port has no file-type query, so this scans
        // siblings too. Add a bounded type query when the port can be revised.
        // Listing the parent also excludes a symlink at the content path itself.
        let entries = self.files.list_files(parent).await?;
        let single = entries.iter().any(|(path, _)| path == content);
        let root = if single { parent } else { content };
        let mut files = Vec::new();
        for (path, size) in entries {
            if single && path != content {
                continue;
            }
            let Ok(name) = path.strip_prefix(root) else {
                continue;
            };
            let name = name
                .to_str()
                .ok_or_else(|| CoreError::invalid("Torrent file name is not UTF-8."))?;
            if name.is_empty() {
                continue;
            }
            files.push(crate::domain::acquisition::AcquisitionFile {
                name: name.to_owned(),
                size_bytes: Some(size),
                placed_path: None,
                tracking: None,
            });
        }
        files.sort_by(|a, b| a.name.cmp(&b.name));
        if files.is_empty() {
            return Err(CoreError::not_found(
                "No regular files found in torrent content path.",
            ));
        }
        Ok((root.to_path_buf(), files))
    }

    async fn run_with(
        &self,
        acquisition: &Acquisition,
        source_dir: &Path,
        config: &super::PlacementConfig,
    ) -> Result<PlacementReport, CoreError> {
        let existing = match &acquisition.media {
            Some(media) => self.config.existing_title_folder(media).await?,
            None => None,
        };
        if let (Some(media), Some(target)) = (&acquisition.media, existing.as_ref()) {
            let configured = match media.kind {
                MediaKind::Movie => &config.library.movies_root,
                MediaKind::Series => &config.library.series_root,
            };
            let default_root = Path::new(configured.trim());
            if !configured.trim().is_empty()
                && validate_existing_target(default_root, target).is_none()
            {
                tracing::warn!(
                    acquisition = %acquisition.id,
                    title = %media.title,
                    existing_folder = %target.folder.display(),
                    configured_root = %default_root.display(),
                    "existing catalog folder_path is outside configured library roots; falling back to default folder"
                );
            }
        }
        let planned =
            match plan_with_target_folder(acquisition, source_dir, config, existing.as_ref()) {
                PlanOutcome::NotApplicable(reason) => {
                    return Ok(PlacementReport {
                        not_applicable: Some(reason),
                        files: Vec::new(),
                    });
                }
                PlanOutcome::Plan(planned) => planned,
            };
        let mut files = Vec::new();
        for skipped in planned.skipped {
            files.push(FilePlacement {
                index: skipped.index,
                name: skipped.name,
                outcome: FileOutcome::Skipped(skipped.reason),
            });
        }
        for rejected in planned.rejected {
            if acquisition
                .files
                .get(rejected.index)
                .and_then(|file| file.tracking.as_ref())
                .is_some_and(|tracking| !tracking.selected || !tracking.ready)
            {
                continue;
            }
            files.push(FilePlacement {
                index: rejected.index,
                name: rejected.name,
                outcome: FileOutcome::Failed(rejected.error),
            });
        }
        for planned_move in &planned.moves {
            if acquisition
                .files
                .get(planned_move.index)
                .and_then(|file| file.tracking.as_ref())
                .is_some_and(|tracking| !tracking.selected || !tracking.ready)
            {
                continue;
            }
            let outcome = self.place_one(acquisition, planned_move).await;
            files.push(FilePlacement {
                index: planned_move.index,
                name: planned_move.name.clone(),
                outcome,
            });
        }
        files.sort_by_key(|f| f.index);
        Ok(PlacementReport {
            not_applicable: None,
            files,
        })
    }

    async fn place_one(&self, acquisition: &Acquisition, planned: &PlannedMove) -> FileOutcome {
        match self.try_place(acquisition, planned).await {
            Ok(outcome) => outcome,
            Err(error) => FileOutcome::Failed(error),
        }
    }

    async fn try_place(
        &self,
        acquisition: &Acquisition,
        planned: &PlannedMove,
    ) -> Result<FileOutcome, CoreError> {
        // Recorded by an earlier run: done, whatever the file is called now.
        let recorded = acquisition
            .files
            .get(planned.index)
            .and_then(|file| file.placed_path.as_deref());
        if let Some(path) = recorded {
            return Ok(FileOutcome::AlreadyPlaced {
                path: PathBuf::from(path),
            });
        }
        // Placed by an earlier run that stopped before it was recorded.
        for kind in kinds_that_count_as_placed(planned.kind) {
            let source = &planned.link_source;
            if self.files.is_placed(source, &planned.target, kind).await? {
                return Ok(FileOutcome::AlreadyPlaced {
                    path: planned.target.clone(),
                });
            }
        }
        if !self.files.exists(&planned.source).await? {
            return Err(CoreError::not_found(format!(
                "The downloaded file \"{}\" is not on disk.",
                planned.name
            )));
        }
        let parent = self.prepare_folder(planned).await?;
        let (kind, fell_back) = self.choose_kind(planned, &parent).await?;
        self.files
            .place(&planned.link_source, &planned.target, kind)
            .await?;
        Ok(FileOutcome::Placed {
            path: planned.target.clone(),
            kind,
            fell_back,
        })
    }

    /// Checks the library root, creates the target's folder and checks that it
    /// really is inside the root, with symbolic links resolved.
    async fn prepare_folder(&self, planned: &PlannedMove) -> Result<PathBuf, CoreError> {
        if !self.files.exists(&planned.root).await? {
            return Err(CoreError::invalid(format!(
                "The library folder {} does not exist. Create it or change the library settings.",
                planned.root.display()
            )));
        }
        let parent = planned
            .target
            .parent()
            .ok_or_else(|| CoreError::invalid("The library path has no folder."))?
            .to_path_buf();
        self.files.create_dir_all(&parent).await?;
        if !self.files.confined(&planned.root, &parent).await? {
            return Err(CoreError::invalid(format!(
                "The folder {} leads outside the library folder {}.",
                parent.display(),
                planned.root.display()
            )));
        }
        Ok(parent)
    }

    /// A hard link only works within one filesystem; across two, copy instead.
    async fn choose_kind(
        &self,
        planned: &PlannedMove,
        parent: &Path,
    ) -> Result<(LinkKind, bool), CoreError> {
        if planned.kind == LinkKind::Hardlink
            && !self.files.same_filesystem(&planned.source, parent).await?
        {
            return Ok((LinkKind::Copy, true));
        }
        Ok((planned.kind, false))
    }
}

/// A hard link that had to become a copy leaves a copy behind, so both count.
fn kinds_that_count_as_placed(kind: LinkKind) -> Vec<LinkKind> {
    match kind {
        LinkKind::Hardlink => vec![LinkKind::Hardlink, LinkKind::Copy],
        other => vec![other],
    }
}

#[cfg(test)]
#[path = "placement_tests.rs"]
mod tests;
