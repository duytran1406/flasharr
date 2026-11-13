//! Placement as a step of the acquisition pipeline.
//!
//! The supervisor (`app::acquisition`) knows only [`PlacementStep`]. This adapter
//! lets [`Placement`] fill that role: the folder the download client reported is
//! where the files are looked for, and the paths they ended up at come back on the
//! acquisition's files.

use std::path::Path;

use async_trait::async_trait;

use super::{Placement, PlacementOutcome as FileResult};
use crate::{
    app::acquisition::{Downloaded, PlacementOutcome, PlacementStep},
    domain::{acquisition::Acquisition, CoreError},
};

#[async_trait]
impl PlacementStep for Placement {
    /// Places every file found in `downloaded.folder`.
    ///
    /// No import is requested yet: that needs a library manager (task M5), so for
    /// now a placed acquisition is complete. Until then `import_needed` is false.
    /// Running again after a crash is safe: files already placed are recognised.
    async fn place(
        &self,
        acquisition: &Acquisition,
        downloaded: &Downloaded,
    ) -> Result<PlacementOutcome, CoreError> {
        let report = self
            .run_in(acquisition, Path::new(&downloaded.folder))
            .await?;
        match report.outcome() {
            FileResult::Failed => Err(report
                .first_error()
                .cloned()
                .unwrap_or_else(|| CoreError::permanent("The files could not be placed."))),
            FileResult::Placed | FileResult::NothingToPlace => {
                let mut placed = acquisition.clone();
                report.apply_to(&mut placed);
                Ok(PlacementOutcome {
                    import_needed: false,
                    files: placed.files,
                })
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::{
        app::import::{
            config::FixedConfig,
            test_support::{acquisition, config, media, MOVIES, SERIES},
        },
        domain::media::{MediaKind, Target},
        ports::LinkKind,
        testing::FakeFileOps,
    };

    const FILM: &str = "/media/Movies/Film (2000)/Film (2000).mkv";

    fn placement() -> (Arc<FakeFileOps>, Placement) {
        let fs = Arc::new(FakeFileOps::new());
        fs.add_dir(MOVIES);
        fs.add_dir(SERIES);
        let placement = Placement::new(fs.clone(), Arc::new(FixedConfig(config(LinkKind::Move))));
        (fs, placement)
    }

    fn film() -> Acquisition {
        acquisition(
            "a1",
            Some(media(MediaKind::Movie, "Film", Some(2000))),
            Some(Target::Movie),
            &[("f.mkv", 100)],
        )
    }

    fn step(placement: &Placement) -> &dyn PlacementStep {
        placement
    }

    #[tokio::test]
    async fn files_are_found_in_the_folder_the_client_reported() {
        let (fs, placement) = placement();
        fs.add_file("/elsewhere/a1/f.mkv", 100);
        let done = Downloaded {
            folder: "/elsewhere/a1".to_owned(),
        };
        let outcome = step(&placement).place(&film(), &done).await.unwrap();
        assert!(!outcome.import_needed);
        assert_eq!(outcome.files[0].placed_path.as_deref(), Some(FILM));
        assert_eq!(fs.file_size(Path::new(FILM)), Some(100));
    }

    #[tokio::test]
    async fn running_again_with_the_recorded_path_changes_nothing() {
        let (fs, placement) = placement();
        fs.add_file("/downloads/a1/f.mkv", 100);
        let done = Downloaded {
            folder: "/downloads/a1".to_owned(),
        };
        let first = step(&placement).place(&film(), &done).await.unwrap();
        let mut acq = film();
        acq.files = first.files;
        let calls = fs.ops.count();
        let again = step(&placement).place(&acq, &done).await.unwrap();
        assert_eq!(again.files[0].placed_path.as_deref(), Some(FILM));
        assert_eq!(fs.ops.count(), calls, "a rerun must not touch the files");
    }

    #[tokio::test]
    async fn a_missing_source_file_is_an_error_not_a_success() {
        let (_fs, placement) = placement();
        let done = Downloaded {
            folder: "/downloads/a1".to_owned(),
        };
        assert!(step(&placement).place(&film(), &done).await.is_err());
    }

    #[tokio::test]
    async fn an_acquisition_without_media_info_stays_where_it_is() {
        let (fs, placement) = placement();
        fs.add_file("/downloads/p/file.mkv", 5);
        let acq = acquisition("p", None, None, &[("file.mkv", 5)]);
        let done = Downloaded {
            folder: "/downloads/p".to_owned(),
        };
        let outcome = step(&placement).place(&acq, &done).await.unwrap();
        assert!(!outcome.import_needed);
        assert_eq!(outcome.files[0].placed_path, None);
        assert_eq!(fs.file_size(Path::new("/downloads/p/file.mkv")), Some(5));
    }
}
