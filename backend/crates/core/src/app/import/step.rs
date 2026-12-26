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
    domain::{
        acquisition::Acquisition,
        plan::{Executor, Transport},
        CoreError,
    },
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
        let discover = matches!(
            acquisition.plan.current().map(|step| &step.executor),
            Some(
                Executor::External { .. }
                    | Executor::Engine {
                        transport: Transport::NativeTorrent,
                        ..
                    }
            )
        );
        let root = if discover && !acquisition.files.iter().any(|file| file.tracking.is_some()) {
            let (root, mut files) = self.discover_external(content).await?;
            super::placement::filter_selected_external_files(&placed, &mut files);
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

    async fn has_symlink_dependency(&self, acquisition: &Acquisition) -> bool {
        for file in &acquisition.files {
            if let Some(path) = file.placed_path.as_deref() {
                if self.files().is_symlink(Path::new(path)).await.unwrap_or(false) {
                    return true;
                }
            }
        }
        false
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
        testing::{FakeFileOps, FileOp},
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

    fn native_torrent(mut acq: Acquisition) -> Acquisition {
        use crate::domain::{
            ids::{ClientId, ProviderId},
            plan::{Executor, Plan, Transport},
        };
        acq.files.clear();
        acq.plan = Plan::new(vec![Executor::Engine {
            client: ClientId::new("engine").unwrap(),
            resolver: ProviderId::new("engine").unwrap(),
            transport: Transport::NativeTorrent,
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

    #[tokio::test]
    async fn native_torrent_single_file_movie_is_discovered_and_hardlinked() {
        let (fs, placement) = placement();
        fs.add_file("/downloads/a1/Film.2000.1080p.BluRay.mkv", 8_000);
        fs.add_file("/downloads/a1/Film.2000.srt", 5);
        fs.add_file("/downloads/a1/sample.mkv", 50);
        let acq = native_torrent(film());
        assert!(acq.files.is_empty(), "Supervisor::prepare starts BT empty");
        let done = Downloaded {
            folder: "/downloads/a1".into(),
        };

        let outcome = step(&placement).place(&acq, &done).await.unwrap();
        assert!(outcome.import_needed);
        assert_eq!(outcome.files.len(), 3);
        let main = outcome
            .files
            .iter()
            .find(|f| f.name == "Film.2000.1080p.BluRay.mkv")
            .unwrap();
        assert_eq!(main.placed_path.as_deref(), Some(FILM));
        assert!(outcome
            .files
            .iter()
            .filter(|f| f.name != "Film.2000.1080p.BluRay.mkv")
            .all(|f| f.placed_path.is_none()));
        // Source stays in the torrent folder for seeding; placed via Hardlink, not Move.
        assert_eq!(
            fs.file_size(Path::new("/downloads/a1/Film.2000.1080p.BluRay.mkv")),
            Some(8_000)
        );
        assert_eq!(fs.file_size(Path::new(FILM)), Some(8_000));
        assert!(fs.ops.calls().contains(&FileOp::Place {
            source: "/downloads/a1/Film.2000.1080p.BluRay.mkv".into(),
            target: FILM.into(),
            kind: LinkKind::Hardlink,
        }));

        // Idempotent rerun after recording placed files touches nothing.
        let mut recorded = acq;
        recorded.files = outcome.files;
        let ops_before = fs.ops.count();
        let again = step(&placement).place(&recorded, &done).await.unwrap();
        assert_eq!(fs.ops.count(), ops_before);
        assert!(again.import_needed);
    }

    #[tokio::test]
    async fn native_torrent_single_file_direct_path_falls_back_to_copy_across_filesystems() {
        let (fs, placement) = placement();
        fs.add_file("/downloads/a1/release.mkv", 500);
        fs.same_fs.push(Ok(false));
        let done = Downloaded {
            folder: "/downloads/a1/release.mkv".into(),
        };

        let outcome = step(&placement)
            .place(&native_torrent(film()), &done)
            .await
            .unwrap();
        assert!(outcome.import_needed);
        assert_eq!(outcome.files.len(), 1);
        assert_eq!(outcome.files[0].name, "release.mkv");
        assert_eq!(outcome.files[0].placed_path.as_deref(), Some(FILM));
        // Cross-filesystem fallback degrades Hardlink -> Copy, still preserving torrent source.
        assert_eq!(
            fs.file_size(Path::new("/downloads/a1/release.mkv")),
            Some(500)
        );
        assert!(fs.ops.calls().contains(&FileOp::Place {
            source: "/downloads/a1/release.mkv".into(),
            target: FILM.into(),
            kind: LinkKind::Copy,
        }));
    }

    #[tokio::test]
    async fn native_torrent_multi_file_season_pack_discovers_and_hardlinks_episodes() {
        let (fs, placement) = placement();
        fs.add_file("/downloads/a1/Show.S01.1080p/Show.S01E01.mkv", 1_000);
        fs.add_file("/downloads/a1/Show.S01.1080p/Show.S01E02.mkv", 1_200);
        fs.add_file("/downloads/a1/Show.S01.1080p/Sample/sample.mkv", 40);
        fs.add_file("/downloads/a1/Show.S01.1080p/Show.S01E01.srt", 4);
        fs.add_file("/downloads/a1/Show.S01.1080p/release.nfo", 2);
        // Unrelated sibling download under /downloads must never leak into a1's discovery.
        fs.add_file("/downloads/other/Other.S01E03.mkv", 999);

        let acq = native_torrent(acquisition(
            "a1",
            Some(media(MediaKind::Series, "Show", Some(2020))),
            Some(Target::Season { season: 1 }),
            &[],
        ));
        let done = Downloaded {
            folder: "/downloads/a1".into(),
        };

        let outcome = step(&placement).place(&acq, &done).await.unwrap();
        assert!(outcome.import_needed);
        assert_eq!(outcome.files.len(), 5);

        let ep1 = "/media/TV/Show (2020)/Season 1/Show (2020) - S01E01.mkv";
        let ep2 = "/media/TV/Show (2020)/Season 1/Show (2020) - S01E02.mkv";
        let placed_paths: Vec<(&str, Option<&str>)> = outcome
            .files
            .iter()
            .map(|f| (f.name.as_str(), f.placed_path.as_deref()))
            .collect();
        assert_eq!(
            placed_paths,
            vec![
                ("Show.S01.1080p/Sample/sample.mkv", None),
                ("Show.S01.1080p/Show.S01E01.mkv", Some(ep1)),
                ("Show.S01.1080p/Show.S01E01.srt", None),
                ("Show.S01.1080p/Show.S01E02.mkv", Some(ep2)),
                ("Show.S01.1080p/release.nfo", None),
            ]
        );
        assert_eq!(fs.file_size(Path::new(ep1)), Some(1_000));
        assert_eq!(fs.file_size(Path::new(ep2)), Some(1_200));
        assert_eq!(
            fs.file_size(Path::new("/downloads/a1/Show.S01.1080p/Show.S01E01.mkv")),
            Some(1_000)
        );
        assert_eq!(
            fs.file_size(Path::new("/downloads/a1/Show.S01.1080p/Show.S01E02.mkv")),
            Some(1_200)
        );
        assert!(fs.ops.calls().iter().all(|op| match op {
            FileOp::Place { kind, .. } => *kind == LinkKind::Hardlink,
            _ => true,
        }));
    }

    #[tokio::test]
    async fn http_downloads_keep_move_while_native_torrent_fallback_replaces_http_files() {
        let (fs, placement) = placement();
        // 1. Direct HTTP download with LinkKind::Move moves the file (deleting source).
        fs.add_file("/downloads/http1/f.mkv", 100);
        let http_acq = film();
        let http_done = Downloaded {
            folder: "/downloads/http1".into(),
        };
        let http_outcome = step(&placement).place(&http_acq, &http_done).await.unwrap();
        assert_eq!(http_outcome.files[0].placed_path.as_deref(), Some(FILM));
        assert_eq!(fs.file_size(Path::new("/downloads/http1/f.mkv")), None);

        // 2. Plan that fell back from HTTP (step 0, stale files) to NativeTorrent (step 1).
        let (fs_bt, placement_bt) = super::tests::placement();
        fs_bt.add_file("/downloads/bt1/torrent_cut.mkv", 250);
        let mut fallback_acq = film();
        let mut plan = crate::domain::plan::Plan::new(vec![
            crate::domain::plan::Executor::Engine {
                client: crate::domain::ids::ClientId::new("engine").unwrap(),
                resolver: crate::domain::ids::ProviderId::new("fshare-1").unwrap(),
                transport: crate::domain::plan::Transport::Http,
            },
            crate::domain::plan::Executor::Engine {
                client: crate::domain::ids::ClientId::new("engine").unwrap(),
                resolver: crate::domain::ids::ProviderId::new("engine").unwrap(),
                transport: crate::domain::plan::Transport::NativeTorrent,
            },
        ])
        .unwrap();
        assert!(plan.advance("fshare unavailable"));
        fallback_acq.plan = plan;

        let bt_outcome = step(&placement_bt)
            .place(
                &fallback_acq,
                &Downloaded {
                    folder: "/downloads/bt1".into(),
                },
            )
            .await
            .unwrap();
        assert_eq!(bt_outcome.files.len(), 1);
        assert_eq!(bt_outcome.files[0].name, "torrent_cut.mkv");
        assert_eq!(bt_outcome.files[0].placed_path.as_deref(), Some(FILM));
        assert_eq!(
            fs_bt.file_size(Path::new("/downloads/bt1/torrent_cut.mkv")),
            Some(250)
        );
    }
}
