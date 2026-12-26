//! Tests of the real filesystem operations, on temporary folders. The first five
//! cases port the five tests of the legacy `downloader/artifact_placement.rs`.

use std::{
    fs,
    os::unix::fs::{symlink, MetadataExt},
    path::Path,
    sync::Arc,
};

use flasharr_core::{
    app::{
        import::{
            FileOutcome, FixedConfig, Placement, PlacementConfig, PlacementOutcome, PlacementReport,
        },
        settings::LibrarySettings,
    },
    domain::{
        acquisition::{Acquisition, AcquisitionFile, AcquisitionState, Origin},
        ids::{AcquisitionId, ClientId, ProviderId},
        locator::{Locator, SensitiveUrl},
        media::{ExternalIds, MediaKind, MediaRef, Target},
        plan::{Executor, Plan, Transport},
        time::Timestamp,
        ErrorClass,
    },
    ports::{FileOps, LinkKind},
};
use tempfile::{tempdir, tempdir_in, TempDir};

use super::RealFileOps;

fn write(path: &Path, bytes: &[u8]) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, bytes).unwrap();
}

fn names_in(folder: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

/// A second temporary folder on a different filesystem, if this machine has one
/// (`/dev/shm` is normally a tmpfs). `None` means the test cannot run here.
fn other_filesystem(first: &TempDir) -> Option<TempDir> {
    let shm = tempdir_in("/dev/shm").ok()?;
    let a = fs::metadata(first.path()).ok()?.dev();
    let b = fs::metadata(shm.path()).ok()?.dev();
    (a != b).then_some(shm)
}

// Legacy test 1: a torrent file is symlinked and the source stays untouched.
#[tokio::test]
async fn a_symlink_leaves_the_source_untouched() {
    let dir = tempdir().unwrap();
    let source = dir.path().join("Original.mkv");
    write(&source, &[7; 32]);
    let inode = fs::metadata(&source).unwrap().ino();
    let target = dir.path().join("library/Movie.mkv");
    RealFileOps
        .place(&source, &target, LinkKind::Symlink)
        .await
        .unwrap();
    assert_eq!(fs::metadata(&source).unwrap().ino(), inode);
    assert_eq!(fs::read(&source).unwrap(), vec![7; 32]);
    assert!(fs::symlink_metadata(&target)
        .unwrap()
        .file_type()
        .is_symlink());
    assert_eq!(fs::read_link(&target).unwrap(), source);
}

// Legacy test 2: a direct download moves and leaves neither source nor symlink.
#[tokio::test]
async fn a_move_leaves_no_source_and_no_symlink() {
    let dir = tempdir().unwrap();
    let source = dir.path().join("download/Movie.mkv");
    let target = dir.path().join("library/Movie.mkv");
    write(&source, &[7; 32]);
    RealFileOps
        .place(&source, &target, LinkKind::Move)
        .await
        .unwrap();
    assert!(!source.exists());
    assert!(target.is_file());
    assert!(!fs::symlink_metadata(&target)
        .unwrap()
        .file_type()
        .is_symlink());
    assert_eq!(fs::read(&target).unwrap(), vec![7; 32]);
}

// Legacy test 3: listing a season pack changes nothing and skips symlinks.
#[tokio::test]
async fn listing_a_folder_skips_symlinks_and_changes_nothing() {
    let dir = tempdir().unwrap();
    let pack = dir.path().join("pack");
    write(&pack.join("Show.S01E02.mkv"), &[1; 20]);
    write(&pack.join("Show.S01E01.mkv"), &[1; 10]);
    write(&pack.join("nested/Show.S01E03.mkv"), &[1; 30]);
    symlink(pack.join("Show.S01E01.mkv"), pack.join("link.mkv")).unwrap();
    let before = names_in(&pack);
    let listed = RealFileOps.list_files(&pack).await.unwrap();
    let relative: Vec<(String, u64)> = listed
        .iter()
        .map(|(path, size)| {
            (
                path.strip_prefix(&pack)
                    .unwrap()
                    .to_string_lossy()
                    .into_owned(),
                *size,
            )
        })
        .collect();
    assert_eq!(
        relative,
        [
            ("Show.S01E01.mkv".to_owned(), 10),
            ("Show.S01E02.mkv".to_owned(), 20),
            ("nested/Show.S01E03.mkv".to_owned(), 30),
        ]
    );
    assert_eq!(names_in(&pack), before);
    assert!(RealFileOps
        .list_files(&dir.path().join("missing"))
        .await
        .unwrap()
        .is_empty());
}

// Legacy test 4: placing twice is recognised, a different file at the target is a conflict.
#[tokio::test]
async fn an_identical_placement_is_recognised_and_a_different_one_is_a_conflict() {
    let dir = tempdir().unwrap();
    let a = dir.path().join("pack/A.S01E01.mkv");
    let b = dir.path().join("pack/B.S01E02.mkv");
    write(&a, &[1; 4]);
    write(&b, &[2; 4]);
    let target = dir.path().join("lib/x.mkv");
    let ops = RealFileOps;
    assert!(!ops.is_placed(&a, &target, LinkKind::Symlink).await.unwrap());
    ops.place(&a, &target, LinkKind::Symlink).await.unwrap();
    assert!(ops.is_placed(&a, &target, LinkKind::Symlink).await.unwrap());
    assert!(!ops.is_placed(&b, &target, LinkKind::Symlink).await.unwrap());
    let again = ops.place(&a, &target, LinkKind::Symlink).await.unwrap_err();
    assert_eq!(again.class(), &ErrorClass::Invalid);
    let conflict = ops.place(&b, &target, LinkKind::Symlink).await.unwrap_err();
    assert_eq!(conflict.class(), &ErrorClass::Invalid);
    assert_eq!(
        fs::read_link(&target).unwrap(),
        a,
        "the first placement is kept"
    );
}

// Legacy test 5: a symlinked folder inside the library cannot lead a file outside it.
#[tokio::test]
async fn a_symlinked_library_folder_cannot_lead_outside() {
    let dir = tempdir().unwrap();
    let outside = tempdir().unwrap();
    let library = dir.path().join("library");
    fs::create_dir_all(library.join("Real")).unwrap();
    symlink(outside.path(), library.join("Season 1")).unwrap();
    let ops = RealFileOps;
    assert!(ops.confined(&library, &library.join("Real")).await.unwrap());
    assert!(ops
        .confined(&library, &library.join("Real/not/yet/created"))
        .await
        .unwrap());
    assert!(!ops
        .confined(&library, &library.join("Season 1"))
        .await
        .unwrap());
    assert!(!ops
        .confined(&library, &library.join("Season 1/Show"))
        .await
        .unwrap());
    assert!(!ops
        .confined(&library, &library.join("Real/../../escape"))
        .await
        .unwrap());
    let missing = ops
        .confined(&dir.path().join("no-such-root"), &library)
        .await
        .unwrap_err();
    assert_eq!(missing.class(), &ErrorClass::Invalid);
    assert!(fs::read_dir(outside.path()).unwrap().next().is_none());
}

#[tokio::test]
async fn nothing_is_ever_overwritten() {
    let dir = tempdir().unwrap();
    let source = dir.path().join("dl/f.mkv");
    write(&source, b"new");
    let target = dir.path().join("lib/f.mkv");
    write(&target, b"old");
    for kind in [
        LinkKind::Move,
        LinkKind::Copy,
        LinkKind::Hardlink,
        LinkKind::Symlink,
    ] {
        let error = RealFileOps.place(&source, &target, kind).await.unwrap_err();
        assert_eq!(error.class(), &ErrorClass::Invalid, "{kind:?}");
    }
    assert_eq!(fs::read(&target).unwrap(), b"old");
    assert_eq!(fs::read(&source).unwrap(), b"new");
    let dangling = dir.path().join("lib/dangling.mkv");
    symlink(dir.path().join("nowhere"), &dangling).unwrap();
    let error = RealFileOps
        .place(&source, &dangling, LinkKind::Move)
        .await
        .unwrap_err();
    assert_eq!(error.class(), &ErrorClass::Invalid);
}

#[tokio::test]
async fn only_regular_files_are_placed() {
    let dir = tempdir().unwrap();
    let file = dir.path().join("dl/f.mkv");
    write(&file, b"x");
    let folder = dir.path().join("dl/folder");
    fs::create_dir_all(&folder).unwrap();
    let link = dir.path().join("dl/link.mkv");
    symlink(&file, &link).unwrap();
    let target = |name: &str| dir.path().join("lib").join(name);
    let ops = RealFileOps;
    let from_folder = ops.place(&folder, &target("a"), LinkKind::Move).await;
    assert_eq!(from_folder.unwrap_err().class(), &ErrorClass::Invalid);
    let moved_link = ops.place(&link, &target("b"), LinkKind::Move).await;
    assert_eq!(moved_link.unwrap_err().class(), &ErrorClass::Invalid);
    let missing = ops
        .place(
            &dir.path().join("dl/none.mkv"),
            &target("c"),
            LinkKind::Copy,
        )
        .await;
    assert_eq!(missing.unwrap_err().class(), &ErrorClass::NotFound);
    ops.place(&link, &target("d"), LinkKind::Symlink)
        .await
        .unwrap();
    assert!(!target("a").exists() && !target("b").exists() && !target("c").exists());
}

#[tokio::test]
async fn replace_atomically_overwrites_files_for_all_link_kinds_and_refuses_directories() {
    let dir = tempdir().unwrap();
    let ops = RealFileOps;

    for (name, kind) in [
        ("copy", LinkKind::Copy),
        ("hardlink", LinkKind::Hardlink),
        ("symlink", LinkKind::Symlink),
        ("move", LinkKind::Move),
    ] {
        let source = dir.path().join(format!("dl/{name}.mkv"));
        let target = dir.path().join(format!("lib/{name}.mkv"));
        write(&source, format!("new-{name}").as_bytes());
        write(&target, b"old");

        ops.replace(&source, &target, kind).await.unwrap();
        assert_eq!(fs::read(&target).unwrap(), format!("new-{name}").as_bytes());
        if kind == LinkKind::Move {
            assert!(!source.exists(), "move should remove source");
        } else {
            assert!(source.exists(), "{kind:?} should keep source");
        }
        if kind == LinkKind::Symlink {
            assert!(fs::symlink_metadata(&target).unwrap().file_type().is_symlink());
            assert_eq!(fs::read_link(&target).unwrap(), source);
        }
    }

    // Missing source leaves existing target intact.
    let kept = dir.path().join("lib/kept.mkv");
    write(&kept, b"original");
    let err = ops
        .replace(&dir.path().join("dl/missing.mkv"), &kept, LinkKind::Move)
        .await
        .unwrap_err();
    assert_eq!(err.class(), &ErrorClass::NotFound);
    assert_eq!(fs::read(&kept).unwrap(), b"original");

    // Directory target is refused.
    let src = dir.path().join("dl/file.mkv");
    write(&src, b"payload");
    let folder = dir.path().join("lib/folder");
    fs::create_dir_all(&folder).unwrap();
    let err = ops.replace(&src, &folder, LinkKind::Copy).await.unwrap_err();
    assert_eq!(err.class(), &ErrorClass::Invalid);
    assert!(folder.is_dir());
}

#[tokio::test]
async fn hard_links_share_the_file_and_copies_do_not() {
    let dir = tempdir().unwrap();
    let source = dir.path().join("dl/f.mkv");
    write(&source, b"data");
    let hard = dir.path().join("lib/hard.mkv");
    let copy = dir.path().join("lib/copy.mkv");
    let ops = RealFileOps;
    ops.place(&source, &hard, LinkKind::Hardlink).await.unwrap();
    ops.place(&source, &copy, LinkKind::Copy).await.unwrap();
    let inode = |path: &Path| fs::metadata(path).unwrap().ino();
    assert_eq!(inode(&source), inode(&hard));
    assert_ne!(inode(&source), inode(&copy));
    assert!(ops
        .is_placed(&source, &hard, LinkKind::Hardlink)
        .await
        .unwrap());
    assert!(!ops
        .is_placed(&source, &copy, LinkKind::Hardlink)
        .await
        .unwrap());
    assert!(ops.is_placed(&source, &copy, LinkKind::Copy).await.unwrap());
    assert!(!ops.is_placed(&source, &copy, LinkKind::Move).await.unwrap());
    fs::remove_file(&source).unwrap();
    assert!(ops.is_placed(&source, &copy, LinkKind::Move).await.unwrap());
}

#[tokio::test]
async fn exists_remove_and_same_filesystem() {
    let dir = tempdir().unwrap();
    let file = dir.path().join("a/f.txt");
    write(&file, b"x");
    let ops = RealFileOps;
    assert!(ops.exists(&file).await.unwrap());
    assert!(ops.exists(file.parent().unwrap()).await.unwrap());
    assert!(!ops.exists(&dir.path().join("none")).await.unwrap());
    ops.remove_file(&file).await.unwrap();
    ops.remove_file(&file).await.unwrap();
    assert!(!ops.exists(&file).await.unwrap());
    assert!(ops
        .same_filesystem(dir.path(), &dir.path().join("not/yet/there"))
        .await
        .unwrap());
    if let Some(shm) = other_filesystem(&dir) {
        assert!(!ops.same_filesystem(dir.path(), shm.path()).await.unwrap());
    }
}

#[tokio::test]
async fn a_move_across_filesystems_copies_and_removes_the_source() {
    let dir = tempdir().unwrap();
    let Some(shm) = other_filesystem(&dir) else {
        return;
    };
    let source = shm.path().join("dl/f.mkv");
    write(&source, &[9; 100]);
    let target = dir.path().join("lib/f.mkv");
    RealFileOps
        .place(&source, &target, LinkKind::Move)
        .await
        .unwrap();
    assert!(!source.exists());
    assert_eq!(fs::read(&target).unwrap(), vec![9; 100]);
    let hard_dst = shm.path().join("hard.mkv");
    RealFileOps
        .place(&target, &hard_dst, LinkKind::Hardlink)
        .await
        .unwrap();
    assert_eq!(fs::read(&hard_dst).unwrap(), vec![9; 100]);
    assert!(target.exists(), "source must remain after cross-fs copy fallback");
}

fn movie_acquisition(id: &str, kind: MediaKind, target: Target, files: &[&str]) -> Acquisition {
    let engine = Executor::Engine {
        client: ClientId::new("engine").unwrap(),
        resolver: ProviderId::new("fshare-1").unwrap(),
        transport: Transport::Http,
    };
    Acquisition {
        id: AcquisitionId::new(id).unwrap(),
        origin: Origin::Ui,
        title: "Release".into(),
        media: Some(MediaRef {
            kind,
            ids: ExternalIds::default(),
            title: "Show".into(),
            year: Some(2020),
        }),
        target: Some(target),
        locator: Locator::HostedFile {
            url: SensitiveUrl::new("https://host.example/file/ABC"),
        },
        state: AcquisitionState::Placing,
        progress: None,
        files: files
            .iter()
            .map(|name| AcquisitionFile {
                name: (*name).into(),
                size_bytes: None,
                placed_path: None,
                tracking: None,
            })
            .collect(),
        plan: Plan::new(vec![engine]).unwrap(),
        error: None,
        created_at: Timestamp(1),
        updated_at: Timestamp(1),
        batch_id: None,
        batch_name: None,
    }
}

/// `Placement::run`, panicking on a settings error, to keep the tests short.
async fn run(placement: &Placement, acquisition: &Acquisition) -> PlacementReport {
    placement.run(acquisition).await.unwrap()
}

fn placement(downloads: &Path, movies: &Path, series: &Path, kind: LinkKind) -> Placement {
    let config = PlacementConfig {
        download_root: downloads.to_path_buf(),
        library: LibrarySettings {
            movies_root: movies.to_string_lossy().into_owned(),
            series_root: series.to_string_lossy().into_owned(),
            link_kind: kind,
            symlink_real_base: None,
            ..LibrarySettings::default()
        },
    };
    Placement::new(Arc::new(RealFileOps), Arc::new(FixedConfig(config)))
}

#[tokio::test]
async fn a_season_pack_is_placed_on_a_real_filesystem_and_a_rerun_is_a_no_op() {
    let dir = tempdir().unwrap();
    let (downloads, movies, series) = (
        dir.path().join("downloads"),
        dir.path().join("movies"),
        dir.path().join("series"),
    );
    fs::create_dir_all(&series).unwrap();
    let pack = [
        "Show.S01E01.mkv",
        "Show.S01E02.mkv",
        "Making of.mkv",
        "Show.S01E01.srt",
    ];
    for name in pack {
        write(&downloads.join("p1").join(name), name.as_bytes());
    }
    let mut acquisition =
        movie_acquisition("p1", MediaKind::Series, Target::Season { season: 1 }, &pack);
    let placement = placement(&downloads, &movies, &series, LinkKind::Move);

    let report = placement.run(&acquisition).await.unwrap();
    assert_eq!(report.outcome(), PlacementOutcome::Placed);
    let season = series.join("Show (2020)/Season 1");
    assert_eq!(
        names_in(&season),
        ["Show (2020) - S01E01.mkv", "Show (2020) - S01E02.mkv"]
    );
    assert_eq!(
        fs::read(season.join("Show (2020) - S01E02.mkv")).unwrap(),
        b"Show.S01E02.mkv"
    );
    assert_eq!(
        names_in(&downloads.join("p1")),
        ["Making of.mkv", "Show.S01E01.srt"]
    );

    // The caller crashed before it saved: a rerun on the same acquisition touches nothing.
    let again = placement.run(&acquisition).await.unwrap();
    assert!(
        again
            .files
            .iter()
            .filter(|f| matches!(f.outcome, FileOutcome::AlreadyPlaced { .. }))
            .count()
            == 2
    );
    report.apply_to(&mut acquisition);
    assert!(acquisition.files[0].placed_path.is_some());
    assert!(acquisition.files[2].placed_path.is_none());
}

#[tokio::test]
async fn a_symlinked_season_folder_leading_outside_the_library_is_refused() {
    let dir = tempdir().unwrap();
    let outside = tempdir().unwrap();
    let (downloads, series) = (dir.path().join("downloads"), dir.path().join("series"));
    write(&downloads.join("e1/Show.S01E01.mkv"), b"video");
    fs::create_dir_all(series.join("Show (2020)")).unwrap();
    symlink(outside.path(), series.join("Show (2020)/Season 1")).unwrap();
    let acquisition = movie_acquisition(
        "e1",
        MediaKind::Series,
        Target::Episode {
            season: 1,
            episode: 1,
        },
        &["Show.S01E01.mkv"],
    );
    let report = run(
        &placement(&downloads, dir.path(), &series, LinkKind::Move),
        &acquisition,
    )
    .await;
    assert_eq!(report.outcome(), PlacementOutcome::Failed);
    assert!(report
        .first_error()
        .unwrap()
        .message()
        .contains("outside the library"));
    assert!(fs::read_dir(outside.path()).unwrap().next().is_none());
    assert_eq!(
        fs::read(downloads.join("e1/Show.S01E01.mkv")).unwrap(),
        b"video"
    );
}

#[tokio::test]
async fn a_hard_link_falls_back_to_a_copy_across_real_filesystems() {
    let library = tempdir().unwrap();
    let Some(shm) = other_filesystem(&library) else {
        return;
    };
    let downloads = shm.path().join("downloads");
    write(&downloads.join("m1/f.mkv"), b"film");
    let movies = library.path().join("movies");
    fs::create_dir_all(&movies).unwrap();
    let acquisition = movie_acquisition("m1", MediaKind::Movie, Target::Movie, &["f.mkv"]);
    let report = run(
        &placement(&downloads, &movies, library.path(), LinkKind::Hardlink),
        &acquisition,
    )
    .await;
    let placed = movies.join("Show (2020)/Show (2020).mkv");
    assert_eq!(
        report.files[0].outcome,
        FileOutcome::Placed {
            path: placed.clone(),
            kind: LinkKind::Copy,
            fell_back: true
        }
    );
    assert_eq!(fs::read(placed).unwrap(), b"film");
    assert!(
        downloads.join("m1/f.mkv").exists(),
        "a copy keeps the source"
    );
}
