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
    /// Requests import only when files were placed and the acquisition has media
    /// and target metadata. The supervisor checks for a configured manager.
    /// Running again after a crash is safe: files already placed are recognised.
    async fn place(
        &self,
        acquisition: &Acquisition,
        downloaded: &Downloaded,
    ) -> Result<PlacementOutcome, CoreError> {
        let mut placed = acquisition.clone();
        let content = Path::new(&downloaded.folder);
        let external = matches!(
            acquisition.plan.current().map(|step| &step.executor),
            Some(crate::domain::plan::Executor::External { .. })
        );
        let root = if external {
            let (root, mut files) = self.discover_external(content).await?;
            for file in &mut files {
                file.placed_path = placed
                    .files
                    .iter()
                    .find(|old| old.name == file.name)
                    .and_then(|old| old.placed_path.clone());
            }
            placed.files = files;
            root
        } else {
            content.to_path_buf()
        };
        let report = self.run_in(&placed, &root).await?;
        match report.outcome() {
            FileResult::Failed => Err(report
                .first_error()
                .cloned()
                .unwrap_or_else(|| CoreError::permanent("The files could not be placed."))),
            outcome @ (FileResult::Placed | FileResult::NothingToPlace) => {
                report.apply_to(&mut placed);
                Ok(PlacementOutcome {
                    import_needed: outcome == FileResult::Placed && needs_import(acquisition),
                    files: placed.files,
                })
            }
        }
    }
}

/// True when a library manager could import this acquisition: it names a title
/// and the part of it wanted (spec `placement-import.md` rule 13 leaves the
/// decision to the pipeline, which knows whether a manager is configured).
///
/// A download with no media reference or no target — a folder drop, a link the
/// user pasted — is complete once its files are placed.
fn needs_import(acquisition: &Acquisition) -> bool {
    acquisition.media.is_some() && acquisition.target.is_some()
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

    fn external(mut acq: Acquisition) -> Acquisition {
        use crate::domain::{
            ids::ClientId,
            plan::{Executor, Plan},
        };
        acq.files.clear();
        acq.plan = Plan::new(vec![Executor::External {
            client: ClientId::new("external-client").unwrap(),
        }])
        .unwrap();
        acq
    }

    #[tokio::test]
    async fn external_single_file_content_path_is_placed() {
        let (fs, placement) = placement();
        fs.add_file("/downloads/release.mkv", 100);
        let done = Downloaded {
            folder: "/downloads/release.mkv".into(),
        };
        let outcome = step(&placement)
            .place(&external(film()), &done)
            .await
            .unwrap();
        assert_eq!(outcome.files[0].placed_path.as_deref(), Some(FILM));
        assert_eq!(fs.file_size(Path::new("/downloads/release.mkv")), Some(100));
    }

    #[tokio::test]
    async fn external_fallback_replaces_old_engine_file_metadata() {
        let (fs, placement) = placement();
        fs.add_file("/downloads/release.mkv", 100);
        let mut acq = external(film());
        acq.files = film().files;
        let done = Downloaded {
            folder: "/downloads/release.mkv".into(),
        };
        let outcome = step(&placement).place(&acq, &done).await.unwrap();
        assert_eq!(outcome.files[0].name, "release.mkv");
        assert_eq!(outcome.files[0].placed_path.as_deref(), Some(FILM));
    }

    #[tokio::test]
    async fn external_missing_or_unsafe_content_path_fails() {
        let (_fs, placement) = placement();
        for path in [
            "/downloads/missing",
            "/downloads/../outside",
            "relative/path",
        ] {
            let done = Downloaded {
                folder: path.into(),
            };
            assert!(step(&placement)
                .place(&external(film()), &done)
                .await
                .is_err());
        }
    }

    #[tokio::test]
    async fn external_directory_content_path_places_nested_episodes() {
        let (fs, placement) = placement();
        fs.add_file("/downloads/pack/sub/Show.S01E01.mkv", 100);
        fs.add_file("/downloads/pack/Show.S01E02.mkv", 200);
        let acq = external(acquisition(
            "a1",
            Some(media(MediaKind::Series, "Show", None)),
            Some(Target::Season { season: 1 }),
            &[],
        ));
        let done = Downloaded {
            folder: "/downloads/pack".into(),
        };
        let outcome = step(&placement).place(&acq, &done).await.unwrap();
        assert_eq!(outcome.files.len(), 2);
        assert!(outcome.files.iter().all(|file| file.placed_path.is_some()));
        assert_eq!(
            fs.file_size(Path::new("/downloads/pack/Show.S01E02.mkv")),
            Some(200)
        );
    }

    #[tokio::test]
    async fn files_are_found_in_the_folder_the_client_reported() {
        let (fs, placement) = placement();
        fs.add_file("/elsewhere/a1/f.mkv", 100);
        let done = Downloaded {
            folder: "/elsewhere/a1".to_owned(),
        };
        let outcome = step(&placement).place(&film(), &done).await.unwrap();
        assert_eq!(outcome.files[0].placed_path.as_deref(), Some(FILM));
        assert_eq!(fs.file_size(Path::new(FILM)), Some(100));
    }

    #[tokio::test]
    async fn missing_library_root_does_not_request_import() {
        let fs = Arc::new(FakeFileOps::new());
        fs.add_file("/downloads/a1/f.mkv", 100);
        let mut settings = config(LinkKind::Move);
        settings.library.movies_root.clear();
        let placement = Placement::new(fs, Arc::new(FixedConfig(settings)));
        let outcome = step(&placement)
            .place(
                &film(),
                &Downloaded {
                    folder: "/downloads/a1".into(),
                },
            )
            .await
            .unwrap();
        assert!(!outcome.import_needed);
    }

    #[tokio::test]
    async fn a_placed_title_asks_for_an_import_but_a_bare_link_does_not() {
        let (fs, placement) = placement();
        fs.add_file("/downloads/a1/f.mkv", 100);
        let done = Downloaded {
            folder: "/downloads/a1".to_owned(),
        };
        // A movie with media and target: a library manager must import it.
        assert!(
            step(&placement)
                .place(&film(), &done)
                .await
                .unwrap()
                .import_needed
        );

        // A download with no media reference is complete once placed (rule 13).
        let mut bare = film();
        bare.media = None;
        bare.target = None;
        assert!(
            !step(&placement)
                .place(&bare, &done)
                .await
                .unwrap()
                .import_needed
        );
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
