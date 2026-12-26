use std::{path::Path, sync::Arc};

use async_trait::async_trait;

use super::*;
use crate::{
    app::{
        import::{
            config::{FixedConfig, PlacementConfig, PlacementConfigSource},
            test_support::{acquisition, config, media, DOWNLOADS, MOVIES, SERIES},
        },
        settings::LibrarySettings,
    },
    domain::{
        ids::ClientId,
        media::{MediaKind, Target},
        plan::{Executor, Plan as StepPlan},
        ErrorClass,
    },
    testing::{FakeFileOps, FileOp},
};

fn setup(kind: LinkKind) -> (Arc<FakeFileOps>, Placement) {
    let fs = Arc::new(FakeFileOps::new());
    fs.add_dir(MOVIES);
    fs.add_dir(SERIES);
    let placement = Placement::new(fs.clone(), Arc::new(FixedConfig(config(kind))));
    (fs, placement)
}

fn film(files: &[(&str, u64)]) -> Acquisition {
    acquisition(
        "a1",
        Some(media(MediaKind::Movie, "Film", Some(2000))),
        Some(Target::Movie),
        files,
    )
}

fn pack(names: &[&str]) -> Acquisition {
    let files: Vec<(&str, u64)> = names.iter().map(|name| (*name, 100)).collect();
    acquisition(
        "p1",
        Some(media(MediaKind::Series, "Show", Some(2020))),
        Some(Target::Season { season: 1 }),
        &files,
    )
}

fn places(fs: &FakeFileOps) -> usize {
    fs.ops
        .calls()
        .iter()
        .filter(|op| matches!(op, FileOp::Place { .. }))
        .count()
}

const FILM: &str = "/media/Movies/Film (2000)/Film (2000).mkv";

#[tokio::test]
async fn a_movie_is_moved_into_its_folder_and_the_path_is_recorded() {
    let (fs, placement) = setup(LinkKind::Move);
    fs.add_file("/downloads/a1/f.mkv", 100);
    let mut acq = film(&[("f.mkv", 100)]);
    let report = placement.run(&acq).await.unwrap();
    assert_eq!(report.outcome(), PlacementOutcome::Placed);
    assert_eq!(report.placed_paths(), [Path::new(FILM)]);
    assert_eq!(fs.file_size(Path::new(FILM)), Some(100));
    assert_eq!(fs.file_size(Path::new("/downloads/a1/f.mkv")), None);
    assert_eq!(
        fs.ops.calls(),
        [
            FileOp::CreateDirAll("/media/Movies/Film (2000)".into()),
            FileOp::Place {
                source: "/downloads/a1/f.mkv".into(),
                target: FILM.into(),
                kind: LinkKind::Move
            }
        ]
    );
    report.apply_to(&mut acq);
    assert_eq!(acq.files[0].placed_path.as_deref(), Some(FILM));

    // Run again with the path recorded: nothing is touched.
    let again = placement.run(&acq).await.unwrap();
    assert_eq!(again.outcome(), PlacementOutcome::Placed);
    assert!(matches!(
        again.files[0].outcome,
        FileOutcome::AlreadyPlaced { .. }
    ));
    assert_eq!(fs.ops.count(), 2);
}

#[tokio::test]
async fn a_rerun_that_lost_the_record_still_places_nothing_twice() {
    let (fs, placement) = setup(LinkKind::Symlink);
    fs.add_file("/downloads/a1/f.mkv", 100);
    let acq = film(&[("f.mkv", 100)]);
    placement.run(&acq).await.unwrap();
    // The caller crashed before it saved the report: the acquisition has no path.
    let again = placement.run(&acq).await.unwrap();
    assert_eq!(
        again.files[0].outcome,
        FileOutcome::AlreadyPlaced { path: FILM.into() }
    );
    assert_eq!(places(&fs), 1);
}

#[tokio::test]
async fn a_partial_placement_is_completed_by_a_rerun() {
    let (fs, placement) = setup(LinkKind::Move);
    let names = ["Show.S01E01.mkv", "Show.S01E02.mkv", "Show.S01E03.mkv"];
    let mut acq = pack(&names);
    fs.add_file("/downloads/p1/Show.S01E01.mkv", 100);
    fs.add_file("/downloads/p1/Show.S01E03.mkv", 100);

    let first = placement.run(&acq).await.unwrap();
    assert_eq!(first.outcome(), PlacementOutcome::Failed);
    assert_eq!(first.first_error().unwrap().class(), &ErrorClass::NotFound);
    assert!(first
        .first_error()
        .unwrap()
        .message()
        .contains("Show.S01E02.mkv"));
    assert_eq!(first.placed_paths().len(), 2);
    first.apply_to(&mut acq);
    assert!(acq.files[0].placed_path.is_some() && acq.files[1].placed_path.is_none());

    fs.add_file("/downloads/p1/Show.S01E02.mkv", 100);
    let second = placement.run(&acq).await.unwrap();
    assert_eq!(second.outcome(), PlacementOutcome::Placed);
    let kinds: Vec<_> = second
        .files
        .iter()
        .map(|f| matches!(f.outcome, FileOutcome::Placed { .. }))
        .collect();
    assert_eq!(
        kinds,
        [false, true, false],
        "only the missing episode is placed"
    );
    assert_eq!(places(&fs), 3);
    let season = "/media/TV/Show (2020)/Season 1/Show (2020) - S01E0";
    for episode in 1..=3 {
        let path = format!("{season}{episode}.mkv");
        assert_eq!(fs.file_size(Path::new(&path)), Some(100), "{path}");
    }
}

#[tokio::test]
async fn a_folder_that_leads_outside_the_library_is_refused() {
    let (fs, placement) = setup(LinkKind::Move);
    fs.add_file("/downloads/a1/f.mkv", 100);
    fs.confined.push(Ok(false));
    let report = placement.run(&film(&[("f.mkv", 100)])).await.unwrap();
    assert_eq!(report.outcome(), PlacementOutcome::Failed);
    let error = report.first_error().unwrap();
    assert_eq!(error.class(), &ErrorClass::Invalid);
    assert!(error.message().contains("outside the library"));
    assert_eq!(places(&fs), 0);
    assert_eq!(fs.file_size(Path::new("/downloads/a1/f.mkv")), Some(100));
}

#[tokio::test]
async fn hard_links_become_copies_across_filesystems() {
    let (fs, placement) = setup(LinkKind::Hardlink);
    fs.add_file("/downloads/a1/f.mkv", 100);
    fs.same_fs.push(Ok(false));
    let acq = film(&[("f.mkv", 100)]);
    let report = placement.run(&acq).await.unwrap();
    assert_eq!(
        report.files[0].outcome,
        FileOutcome::Placed {
            path: FILM.into(),
            kind: LinkKind::Copy,
            fell_back: true
        }
    );
    assert_eq!(
        fs.ops.calls().last(),
        Some(&FileOp::Place {
            source: "/downloads/a1/f.mkv".into(),
            target: FILM.into(),
            kind: LinkKind::Copy
        })
    );
    // The copy is recognised as this file's placement on a rerun.
    let again = placement.run(&acq).await.unwrap();
    assert!(matches!(
        again.files[0].outcome,
        FileOutcome::AlreadyPlaced { .. }
    ));
    assert_eq!(places(&fs), 1);
}

#[tokio::test]
async fn a_hard_link_is_used_when_the_folders_share_a_filesystem() {
    let (fs, placement) = setup(LinkKind::Hardlink);
    fs.add_file("/downloads/a1/f.mkv", 100);
    let report = placement.run(&film(&[("f.mkv", 100)])).await.unwrap();
    assert!(matches!(
        report.files[0].outcome,
        FileOutcome::Placed {
            kind: LinkKind::Hardlink,
            fell_back: false,
            ..
        }
    ));
    assert_eq!(fs.file_size(Path::new("/downloads/a1/f.mkv")), Some(100));
}

#[tokio::test]
async fn a_file_somebody_else_put_at_the_target_is_never_overwritten() {
    let (fs, placement) = setup(LinkKind::Move);
    fs.add_file("/downloads/a1/f.mkv", 100);
    fs.add_file(FILM, 7);
    let report = placement.run(&film(&[("f.mkv", 100)])).await.unwrap();
    assert_eq!(report.outcome(), PlacementOutcome::Failed);
    assert_eq!(report.first_error().unwrap().class(), &ErrorClass::Invalid);
    assert_eq!(fs.file_size(Path::new(FILM)), Some(7));
    assert_eq!(fs.file_size(Path::new("/downloads/a1/f.mkv")), Some(100));
}

#[tokio::test]
async fn a_missing_library_folder_is_a_clear_error_and_nothing_is_created() {
    let fs = Arc::new(FakeFileOps::new());
    fs.add_file("/downloads/a1/f.mkv", 100);
    let placement = Placement::new(fs.clone(), Arc::new(FixedConfig(config(LinkKind::Move))));
    let report = placement.run(&film(&[("f.mkv", 100)])).await.unwrap();
    let error = report.first_error().unwrap();
    assert_eq!(error.class(), &ErrorClass::Invalid);
    assert!(error.message().contains(MOVIES), "{}", error.message());
    assert_eq!(fs.ops.count(), 0);
}

#[tokio::test]
async fn nothing_is_touched_when_there_is_nothing_to_place() {
    let (fs, placement) = setup(LinkKind::Move);
    fs.add_file("/downloads/a1/clip.mkv", 100);
    let pasted = acquisition("a1", None, None, &[("clip.mkv", 100)]);
    let report = placement.run(&pasted).await.unwrap();
    assert_eq!(report.not_applicable, Some(NotApplicable::NoMediaInfo));
    assert_eq!(report.outcome(), PlacementOutcome::NothingToPlace);
    assert!(report.files.is_empty());

    let subtitles_only = film(&[("film.srt", 10), ("cover.jpg", 10)]);
    let report = placement.run(&subtitles_only).await.unwrap();
    assert_eq!(report.outcome(), PlacementOutcome::NothingToPlace);
    assert!(report
        .files
        .iter()
        .all(|f| f.outcome == FileOutcome::Skipped(SkipReason::NotVideo)));
    assert_eq!(fs.ops.count(), 0);
}

#[tokio::test]
async fn files_an_external_client_downloads_are_symlinked_not_moved() {
    let (fs, placement) = setup(LinkKind::Move);
    fs.add_file("/downloads/a1/f.mkv", 100);
    let mut acq = film(&[("f.mkv", 100)]);
    acq.plan = StepPlan::new(vec![Executor::External {
        client: ClientId::new("external-client").unwrap(),
    }])
    .unwrap();
    let report = placement.run(&acq).await.unwrap();
    assert!(matches!(
        report.files[0].outcome,
        FileOutcome::Placed {
            kind: LinkKind::Symlink,
            ..
        }
    ));
    assert_eq!(fs.file_size(Path::new("/downloads/a1/f.mkv")), Some(100));
}

#[tokio::test]
async fn symlinks_point_at_the_real_base_and_that_path_must_exist_here() {
    let mut cfg = config(LinkKind::Symlink);
    cfg.library.symlink_real_base = Some("/data/shared".into());
    let fs = Arc::new(FakeFileOps::new());
    fs.add_dir(MOVIES);
    let placement = Placement::new(fs.clone(), Arc::new(FixedConfig(cfg)));
    fs.add_file("/downloads/a1/f.mkv", 100);
    let acq = film(&[("f.mkv", 100)]);

    // The real base is not mounted in this container: a clear failure, not a dangling link.
    let report = placement.run(&acq).await.unwrap();
    assert_eq!(report.first_error().unwrap().class(), &ErrorClass::NotFound);

    fs.add_file("/data/shared/a1/f.mkv", 100);
    let report = placement.run(&acq).await.unwrap();
    assert_eq!(report.outcome(), PlacementOutcome::Placed);
    assert_eq!(
        fs.ops.calls().last(),
        Some(&FileOp::Place {
            source: "/data/shared/a1/f.mkv".into(),
            target: FILM.into(),
            kind: LinkKind::Symlink
        })
    );
}

/// B-IMP-06: a file that was placed keeps its place, whatever it is called now.
#[tokio::test]
async fn a_file_renamed_after_it_was_placed_is_not_placed_again() {
    let (fs, placement) = setup(LinkKind::Move);
    let mut acq = film(&[("Film.2001.better.name.mkv", 100)]);
    acq.files[0].placed_path = Some(FILM.to_owned());
    let report = placement.run(&acq).await.unwrap();
    assert_eq!(
        report.files[0].outcome,
        FileOutcome::AlreadyPlaced { path: FILM.into() }
    );
    assert_eq!(fs.ops.count(), 0);
}

#[tokio::test]
async fn run_in_places_files_from_another_folder() {
    let (fs, placement) = setup(LinkKind::Symlink);
    fs.add_file("/external-client/complete/Film/f.mkv", 100);
    let acq = film(&[("f.mkv", 100)]);
    let report = placement
        .run_in(&acq, Path::new("/external-client/complete/Film"))
        .await
        .unwrap();
    assert_eq!(report.outcome(), PlacementOutcome::Placed);
    assert_eq!(
        fs.ops.calls().last(),
        Some(&FileOp::Place {
            source: "/external-client/complete/Film/f.mkv".into(),
            target: FILM.into(),
            kind: LinkKind::Symlink
        })
    );
}

#[tokio::test]
async fn the_report_has_one_entry_per_file_in_file_order() {
    let (fs, placement) = setup(LinkKind::Move);
    fs.add_file("/downloads/p1/Show.S01E01.mkv", 100);
    let acq = pack(&["notes.txt", "Show.S01E01.mkv", "../x.mkv", "sample.mkv"]);
    let report = placement.run(&acq).await.unwrap();
    let order: Vec<usize> = report.files.iter().map(|f| f.index).collect();
    assert_eq!(order, [0, 1, 2, 3]);
    assert!(matches!(report.files[2].outcome, FileOutcome::Failed(_)));
    assert!(matches!(
        report.files[1].outcome,
        FileOutcome::Placed { .. }
    ));
}

struct Unreadable;

#[async_trait]
impl PlacementConfigSource for Unreadable {
    async fn current(&self) -> Result<PlacementConfig, CoreError> {
        Err(CoreError::transient("settings are unavailable"))
    }
}

#[tokio::test]
async fn settings_that_cannot_be_read_are_the_only_error_of_a_run() {
    let fs = Arc::new(FakeFileOps::new());
    let placement = Placement::new(fs, Arc::new(Unreadable));
    let error = placement.run(&film(&[("f.mkv", 1)])).await.unwrap_err();
    assert_eq!(error.class(), &ErrorClass::Transient);
}

#[test]
fn placement_does_not_depend_on_a_library_default_that_places_something() {
    let defaults = LibrarySettings::default();
    assert!(defaults.movies_root.is_empty() && defaults.series_root.is_empty());
    let cfg = PlacementConfig {
        download_root: DOWNLOADS.into(),
        library: defaults,
    };
    let movie = film(&[("f.mkv", 1)]);
    let outcome = plan(&movie, Path::new("/downloads/a1"), &cfg);
    assert_eq!(
        outcome,
        PlanOutcome::NotApplicable(NotApplicable::RootNotSet(MediaKind::Movie))
    );
}

#[tokio::test]
async fn ready_file_does_not_bypass_full_pack_duplicate_arbitration() {
    use crate::domain::acquisition::{AcquisitionFileState, AcquisitionFileTracking};
    let (fs, placement) = setup(LinkKind::Hardlink);
    let mut acq = pack(&["Show.S01E01.small.mkv", "Show.S01E01.large.mkv"]);
    acq.files[0].size_bytes = Some(100);
    acq.files[1].size_bytes = Some(200);
    for (index, file) in acq.files.iter_mut().enumerate() {
        file.tracking = Some(AcquisitionFileTracking {
            index: Some(index),
            done_bytes: if index == 0 { 100 } else { 50 },
            selected: true,
            ready: index == 0,
            state: AcquisitionFileState::Downloading,
            error: None,
            ticket: None,
            import_started_at: None,
        });
    }
    fs.add_file("/downloads/p1/Show.S01E01.small.mkv", 100);
    let first = placement.run(&acq).await.unwrap();
    assert_eq!(places(&fs), 0);
    assert!(first
        .files
        .iter()
        .any(|file| file.index == 0 && matches!(file.outcome, FileOutcome::Skipped(_))));
    acq.files[1].tracking.as_mut().unwrap().ready = true;
    fs.add_file("/downloads/p1/Show.S01E01.large.mkv", 200);
    let second = placement.run(&acq).await.unwrap();
    assert_eq!(places(&fs), 1);
    assert_eq!(second.placed_paths().len(), 1);
    assert!(fs
        .file_size(Path::new("/downloads/p1/Show.S01E01.large.mkv"))
        .is_some());
}

struct WithExistingFolder {
    cfg: PlacementConfig,
    existing: Option<super::super::config::ExistingTitleTarget>,
}

#[async_trait]
impl PlacementConfigSource for WithExistingFolder {
    async fn current(&self) -> Result<PlacementConfig, CoreError> {
        Ok(self.cfg.clone())
    }

    async fn existing_title_folder(
        &self,
        _media: &crate::domain::media::MediaRef,
    ) -> Result<Option<super::super::config::ExistingTitleTarget>, CoreError> {
        Ok(self.existing.clone())
    }
}

#[tokio::test]
async fn placement_reuses_existing_catalog_folder_and_falls_back_when_outside_root() {
    use super::super::config::ExistingTitleTarget;

    let fs = Arc::new(FakeFileOps::new());
    fs.add_dir(SERIES);
    fs.add_file("/downloads/s2/Show.S02E01.mkv", 100);
    let acq = acquisition(
        "s2",
        Some(media(MediaKind::Series, "Chi's Sweet Adventure", Some(2016))),
        Some(Target::Episode {
            season: 2,
            episode: 1,
        }),
        &[("Show.S02E01.mkv", 100)],
    );
    let placement = Placement::new(
        fs.clone(),
        Arc::new(WithExistingFolder {
            cfg: config(LinkKind::Hardlink),
            existing: Some(ExistingTitleTarget {
                folder: "/media/TV/Chi's Sweet Adventure".into(),
                root: Some(SERIES.into()),
                season_folder: Some(true),
            }),
        }),
    );
    let report = placement.run(&acq).await.unwrap();
    assert_eq!(report.outcome(), PlacementOutcome::Placed);
    assert_eq!(
        report.placed_paths(),
        [Path::new(
            "/media/TV/Chi's Sweet Adventure/Season 2/Chi's Sweet Adventure (2016) - S02E01.mkv"
        )]
    );

    // Out-of-root catalog folder safely falls back to the default configured root.
    let fs2 = Arc::new(FakeFileOps::new());
    fs2.add_dir(SERIES);
    fs2.add_file("/downloads/s2/Show.S02E01.mkv", 100);
    let placement2 = Placement::new(
        fs2,
        Arc::new(WithExistingFolder {
            cfg: config(LinkKind::Hardlink),
            existing: Some(ExistingTitleTarget {
                folder: "/outside/Chi's Sweet Adventure".into(),
                root: None,
                season_folder: Some(true),
            }),
        }),
    );
    let fallback_report = placement2.run(&acq).await.unwrap();
    assert_eq!(fallback_report.outcome(), PlacementOutcome::Placed);
    assert_eq!(
        fallback_report.placed_paths(),
        [Path::new(
            "/media/TV/Chi's Sweet Adventure (2016)/Season 2/Chi's Sweet Adventure (2016) - S02E01.mkv"
        )]
    );
}

#[tokio::test]
async fn conflict_resolution_overwrite_and_skip_and_inspect_work() {
    use crate::domain::plan::ConflictResolution;

    // 1. Inspect detects conflict with sizes.
    let fs = Arc::new(FakeFileOps::new());
    fs.add_dir(MOVIES);
    fs.add_file("/downloads/m1/Film.2000.1080p.mkv", 2_000);
    fs.add_file("/media/Movies/Film (2000)/Film (2000).mkv", 1_000);
    let mut acq = acquisition(
        "m1",
        Some(media(MediaKind::Movie, "Film", Some(2000))),
        Some(Target::Movie),
        &[("Film.2000.1080p.mkv", 2_000)],
    );
    let placement = Placement::new(fs.clone(), Arc::new(FixedConfig(config(LinkKind::Move))));

    let inspection = placement.inspect_for_evaluation(&acq, None).await.unwrap();
    assert_eq!(inspection.moves.len(), 1);
    assert_eq!(
        inspection.moves[0].status,
        InspectedMoveStatus::Conflict {
            source_exists: true,
            source_size: Some(2_000),
            target_size: Some(1_000),
        }
    );

    // 2. Without resolution, placement fails without overwriting.
    let failed = placement.run(&acq).await.unwrap();
    assert_eq!(failed.outcome(), PlacementOutcome::Failed);
    assert_eq!(
        fs.file_size(Path::new("/media/Movies/Film (2000)/Film (2000).mkv")),
        Some(1_000)
    );

    // 3. Overwrite replaces the existing target atomically.
    acq.plan
        .post_mut()
        .conflict_resolutions
        .insert("Film.2000.1080p.mkv".into(), ConflictResolution::Overwrite);
    let replaced = placement.run(&acq).await.unwrap();
    assert_eq!(replaced.outcome(), PlacementOutcome::Placed);
    assert_eq!(
        fs.file_size(Path::new("/media/Movies/Film (2000)/Film (2000).mkv")),
        Some(2_000)
    );
    assert_eq!(fs.file_size(Path::new("/downloads/m1/Film.2000.1080p.mkv")), None);

    // 4. Skip for Move cleans up staging source and leaves existing target intact.
    let fs_skip_move = Arc::new(FakeFileOps::new());
    fs_skip_move.add_dir(MOVIES);
    fs_skip_move.add_file("/downloads/m2/Film.2000.720p.mkv", 800);
    fs_skip_move.add_file("/media/Movies/Film (2000)/Film (2000).mkv", 1_500);
    let mut skip_acq = acquisition(
        "m2",
        Some(media(MediaKind::Movie, "Film", Some(2000))),
        Some(Target::Movie),
        &[("Film.2000.720p.mkv", 800)],
    );
    skip_acq
        .plan
        .post_mut()
        .conflict_resolutions
        .insert("Film.2000.720p.mkv".into(), ConflictResolution::Skip);
    let p_move = Placement::new(
        fs_skip_move.clone(),
        Arc::new(FixedConfig(config(LinkKind::Move))),
    );
    let skip_report = p_move.run(&skip_acq).await.unwrap();
    assert_eq!(skip_report.outcome(), PlacementOutcome::NothingToPlace);
    assert!(matches!(
        skip_report.files[0].outcome,
        FileOutcome::Skipped(SkipReason::UserSkippedConflict)
    ));
    assert_eq!(
        fs_skip_move.file_size(Path::new("/media/Movies/Film (2000)/Film (2000).mkv")),
        Some(1_500)
    );
    assert_eq!(
        fs_skip_move.file_size(Path::new("/downloads/m2/Film.2000.720p.mkv")),
        None,
        "Move skip should remove staging file"
    );

    // 5. Skip for Hardlink keeps torrent source intact for seeding.
    let fs_skip_hl = Arc::new(FakeFileOps::new());
    fs_skip_hl.add_dir(MOVIES);
    fs_skip_hl.add_file("/downloads/m2/Film.2000.720p.mkv", 800);
    fs_skip_hl.add_file("/media/Movies/Film (2000)/Film (2000).mkv", 1_500);
    let p_hl = Placement::new(
        fs_skip_hl.clone(),
        Arc::new(FixedConfig(config(LinkKind::Hardlink))),
    );
    let skip_hl_report = p_hl.run(&skip_acq).await.unwrap();
    assert_eq!(skip_hl_report.outcome(), PlacementOutcome::NothingToPlace);
    assert_eq!(
        fs_skip_hl.file_size(Path::new("/downloads/m2/Film.2000.720p.mkv")),
        Some(800),
        "Hardlink skip must keep seeding source"
    );
}

#[test]
fn season_pack_without_sxx_prefix_plans_all_episodes() {
    let acq = pack(&["E01.mkv", "EP02.mkv", "Tap 03.mkv", "04.mkv"]);
    let cfg = config(LinkKind::Hardlink);
    let PlanOutcome::Plan(built) = plan(&acq, Path::new("/downloads/p1"), &cfg) else {
        panic!("expected plan");
    };
    assert!(built.skipped.is_empty(), "{:?}", built.skipped);
    assert!(built.rejected.is_empty(), "{:?}", built.rejected);
    let targets: Vec<String> = built
        .moves
        .iter()
        .map(|m| m.target.display().to_string())
        .collect();
    assert_eq!(
        targets,
        vec![
            "/media/TV/Show (2020)/Season 1/Show (2020) - S01E01.mkv",
            "/media/TV/Show (2020)/Season 1/Show (2020) - S01E02.mkv",
            "/media/TV/Show (2020)/Season 1/Show (2020) - S01E03.mkv",
            "/media/TV/Show (2020)/Season 1/Show (2020) - S01E04.mkv",
        ]
    );
}
