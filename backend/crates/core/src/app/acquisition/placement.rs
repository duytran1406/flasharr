//! The hook between a finished download and the library.
//!
//! The supervisor runs this step in state `Placing`. Task M2-6 implements it
//! (naming, folders, hardlink or move); the pipeline only needs the contract.

use async_trait::async_trait;

use crate::domain::{
    acquisition::{Acquisition, AcquisitionFile},
    CoreError,
};

/// Where the finished download is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Downloaded {
    /// The folder the download client left the files in, as the client reported it.
    pub folder: String,
}

/// What placement did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlacementOutcome {
    /// True when a library manager must now import the placed files. False when
    /// nobody needs to: the acquisition is complete.
    pub import_needed: bool,
    /// The acquisition's files, with the path each was placed at.
    pub files: Vec<AcquisitionFile>,
}

/// Puts a finished download where it belongs.
#[async_trait]
pub trait PlacementStep: Send + Sync {
    /// Places every file of the acquisition.
    ///
    /// Safe to run twice for the same acquisition: files already placed are
    /// recognised and skipped. A failure is final for this run; the user can
    /// retry the step alone.
    async fn place(
        &self,
        acquisition: &Acquisition,
        downloaded: &Downloaded,
    ) -> Result<PlacementOutcome, CoreError>;

    /// True when any placed Library file of `acquisition` is a symbolic link
    /// pointing into the acquisition's staging folder, meaning deleting the
    /// staging folder would break the Library file.
    async fn has_symlink_dependency(&self, _acquisition: &Acquisition) -> bool {
        false
    }
}

/// Leaves the files where the download client put them. Used until the real
/// placement is wired in.
#[derive(Debug, Clone, Copy, Default)]
pub struct KeepInDownloadFolder;

#[async_trait]
impl PlacementStep for KeepInDownloadFolder {
    async fn place(
        &self,
        acquisition: &Acquisition,
        _downloaded: &Downloaded,
    ) -> Result<PlacementOutcome, CoreError> {
        Ok(PlacementOutcome {
            import_needed: false,
            files: acquisition.files.clone(),
        })
    }
}
