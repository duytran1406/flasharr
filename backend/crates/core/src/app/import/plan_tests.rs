use std::path::{Path, PathBuf};

use super::*;
use crate::{
    app::import::test_support::{acquisition, config, media, DOWNLOADS, MOVIES, SERIES},
    domain::{
        ids::ClientId,
        media::{MediaKind, Target},
        plan::{Executor, Plan as StepPlan},
        ErrorClass,
    },
};

fn planned(outcome: PlanOutcome) -> Plan {
    match outcome {
        PlanOutcome::Plan(plan) => plan,
        PlanOutcome::NotApplicable(reason) => panic!("expected a plan, got {reason:?}"),
    }
}

fn targets(plan: &Plan) -> Vec<(&str, &Path)> {
    plan.moves
        .iter()
        .map(|m| (m.name.as_str(), m.target.as_path()))
        .collect()
}

fn reasons(plan: &Plan) -> Vec<(&str, &SkipReason)> {
    plan.skipped
        .iter()
        .map(|s| (s.name.as_str(), &s.reason))
        .collect()
}

#[test]
fn playback_slates_are_rejected_but_short_videos_and_direct_files_are_not() {
    let mut acq = acquisition(
        "a1",
        Some(media(MediaKind::Series, "Show", None)),
        Some(Target::Episode {
            season: 1,
            episode: 1,
        }),
        &[("slate.mp4", 6_103_098)],
    );
    let run = |a: &Acquisition| {
        planned(plan(
            a,
            Path::new("/downloads/a1"),
            &config(LinkKind::Hardlink),
        ))
    };
    assert_eq!(run(&acq).moves.len(), 1);
    acq.locator = Locator::HostedFile {
        url: crate::domain::SensitiveUrl::new("https://addon.example/config/playback/opaque"),
    };
    let result = run(&acq);
    assert!(result.moves.is_empty());
    assert!(result.rejected[0].error.message().contains("placeholder"));
    acq.files[0].name = "Show.S01E01.mp4".into();
    assert_eq!(run(&acq).moves.len(), 1);
}

#[test]
fn an_acquisition_that_says_nothing_about_its_media_is_left_alone() {
    let pasted = acquisition("a1", None, None, &[("clip.mkv", 10)]);
    let source = Path::new("/downloads/a1");
    assert_eq!(
        plan(&pasted, source, &config(LinkKind::Move)),
        PlanOutcome::NotApplicable(NotApplicable::NoMediaInfo)
    );
    let movie = Some(media(MediaKind::Movie, "Film", Some(2000)));
    let empty = acquisition("a1", movie.clone(), None, &[]);
    assert_eq!(
        plan(&empty, source, &config(LinkKind::Move)),
        PlanOutcome::NotApplicable(NotApplicable::NoFiles)
    );
    let series = Some(media(MediaKind::Series, "Show", None));
    let no_target = acquisition("a1", series, None, &[("a.mkv", 1)]);
    assert_eq!(
        plan(&no_target, source, &config(LinkKind::Move)),
        PlanOutcome::NotApplicable(NotApplicable::NoTarget)
    );
}

#[test]
fn a_root_that_is_not_set_means_the_files_stay_in_the_download_folder() {
    let mut cfg = config(LinkKind::Move);
    cfg.library.movies_root = "  ".into();
    let movie = acquisition(
        "a1",
        Some(media(MediaKind::Movie, "Film", None)),
        Some(Target::Movie),
        &[("a.mkv", 1)],
    );
    assert_eq!(
        plan(&movie, Path::new("/downloads/a1"), &cfg),
        PlanOutcome::NotApplicable(NotApplicable::RootNotSet(MediaKind::Movie))
    );
}

#[test]
fn a_movie_goes_to_its_folder_under_the_configured_root() {
    let files = [
        ("Inception.2010.1080p.mkv", 8_000),
        ("Inception.2010.480p.mkv", 2_000),
        ("Inception.2010.srt", 5),
        ("sample.mkv", 50),
    ];
    let acq = acquisition(
        "a1",
        Some(media(MediaKind::Movie, "Inception", Some(2010))),
        Some(Target::Movie),
        &files,
    );
    let plan = planned(plan(
        &acq,
        Path::new("/downloads/a1"),
        &config(LinkKind::Move),
    ));
    assert_eq!(
        targets(&plan),
        [(
            "Inception.2010.1080p.mkv",
            Path::new("/media/Movies/Inception (2010)/Inception (2010).mkv")
        )]
    );
    assert_eq!(
        plan.moves[0].source,
        PathBuf::from("/downloads/a1/Inception.2010.1080p.mkv")
    );
    assert_eq!(plan.moves[0].kind, LinkKind::Move);
    assert_eq!(plan.moves[0].root, PathBuf::from(MOVIES));
    assert_eq!(
        reasons(&plan),
        [
            ("Inception.2010.480p.mkv", &SkipReason::NotTheMainVideo),
            ("Inception.2010.srt", &SkipReason::NotVideo),
            ("sample.mkv", &SkipReason::Extra),
        ]
    );
}

/// B-IMP-04: the layout comes from the configuration; nothing is built in.
#[test]
fn a_non_default_layout_is_used_everywhere() {
    let mut cfg = config(LinkKind::Hardlink);
    cfg.download_root = "/mnt/fast/incoming".into();
    cfg.library.movies_root = "/srv/films".into();
    cfg.library.series_root = "/srv/shows/".into();
    let movie = acquisition(
        "m1",
        Some(media(MediaKind::Movie, "Film", Some(1999))),
        None,
        &[("f.mp4", 1)],
    );
    let plan_m = planned(plan(&movie, Path::new("/mnt/fast/incoming/m1"), &cfg));
    assert_eq!(
        plan_m.moves[0].target,
        Path::new("/srv/films/Film (1999)/Film (1999).mp4")
    );
    assert_eq!(
        plan_m.moves[0].source,
        Path::new("/mnt/fast/incoming/m1/f.mp4")
    );
    let episode = acquisition(
        "e1",
        Some(media(MediaKind::Series, "Show", Some(2020))),
        Some(Target::Episode {
            season: 2,
            episode: 5,
        }),
        &[("x.mkv", 1)],
    );
    let plan_e = planned(plan(&episode, Path::new("/mnt/fast/incoming/e1"), &cfg));
    assert_eq!(
        plan_e.moves[0].target,
        Path::new("/srv/shows/Show (2020)/Season 2/Show (2020) - S02E05.mkv")
    );
    for root in [DOWNLOADS, MOVIES, SERIES] {
        for m in plan_m.moves.iter().chain(&plan_e.moves) {
            let text = format!("{m:?}");
            assert!(!text.contains(root), "{root} leaked into {text}");
        }
    }
}

/// B-IMP-05: a title with a slash is one folder level and one file name.
#[test]
fn a_title_with_a_slash_stays_one_folder_level() {
    let acq = acquisition(
        "a1",
        Some(media(MediaKind::Movie, "Face/Off", Some(1997))),
        None,
        &[("f.mkv", 1)],
    );
    let slash = planned(plan(
        &acq,
        Path::new("/downloads/a1"),
        &config(LinkKind::Move),
    ));
    assert_eq!(
        slash.moves[0].target,
        Path::new("/media/Movies/Face_Off (1997)/Face_Off (1997).mkv")
    );
    let dots = acquisition(
        "a2",
        Some(media(MediaKind::Movie, "..", Some(2000))),
        None,
        &[("f.mkv", 1)],
    );
    let dots = planned(plan(
        &dots,
        Path::new("/downloads/a2"),
        &config(LinkKind::Move),
    ));
    assert_eq!(
        dots.moves[0].target,
        Path::new("/media/Movies/_ (2000)/_ (2000).mkv")
    );
}

#[test]
fn seasonless_anime_pack_and_episode_use_the_requested_season() {
    let names: Vec<_> = (1..=12)
        .map(|ep| format!("[Erai-raws] Koneko no Chii - Ponponraa Natsuyasumi - {ep:02} [1080p][Multiple Subtitle].mkv"))
        .collect();
    let files: Vec<_> = names.iter().map(|name| (name.as_str(), 100)).collect();
    let mut acq = acquisition(
        "pack",
        Some(media(
            MediaKind::Series,
            "Chi's Sweet Adventure",
            Some(2016),
        )),
        Some(Target::Season { season: 3 }),
        &files,
    );
    acq.plan = StepPlan::new(vec![Executor::External {
        client: ClientId::new("qbit").unwrap(),
    }])
    .unwrap();
    let run = |a: &Acquisition| {
        planned(plan(
            a,
            Path::new("/downloads/pack"),
            &config(LinkKind::Hardlink),
        ))
    };
    let pack = run(&acq);
    assert_eq!(pack.moves.len(), 12);
    for (i, file) in pack.moves.iter().enumerate() {
        assert!(file.target.ends_with(format!(
            "Season 3/Chi's Sweet Adventure (2016) - S03E{:02}.mkv",
            i + 1
        )));
    }
    acq.target = Some(Target::Episode {
        season: 3,
        episode: 7,
    });
    assert_eq!(run(&acq).moves, [pack.moves[6].clone()]);
}

#[test]
fn an_episode_goes_to_its_season_folder() {
    let acq = acquisition(
        "a1",
        Some(media(MediaKind::Series, "Breaking Bad", Some(2008))),
        Some(Target::Episode {
            season: 1,
            episode: 2,
        }),
        &[("bb.s01e02.1080p.MKV", 9), ("bb.nfo", 1)],
    );
    let plan = planned(plan(
        &acq,
        Path::new("/downloads/a1"),
        &config(LinkKind::Move),
    ));
    assert_eq!(
        targets(&plan),
        [(
            "bb.s01e02.1080p.MKV",
            Path::new("/media/TV/Breaking Bad (2008)/Season 1/Breaking Bad (2008) - S01E02.mkv")
        )]
    );
}

/// B-IMP-12: every episode is placed; the unlabelled extra is skipped, not fatal.
#[test]
fn a_season_pack_places_every_episode_and_skips_what_does_not_fit() {
    let files = [
        ("Show.S01E01.mkv", 100),
        ("Show.S01E02.1080p.mkv", 300),
        ("Show.S01E02.480p.mkv", 100),
        ("Show.S01E03.mkv", 100),
        ("Making of the show.mkv", 400),
        ("Show.S01E01.srt", 1),
        ("sample.mkv", 5),
        ("Show.S02E01.mkv", 100),
    ];
    let acq = acquisition(
        "a1",
        Some(media(MediaKind::Series, "Show", Some(2020))),
        Some(Target::Season { season: 1 }),
        &files,
    );
    let plan = planned(plan(
        &acq,
        Path::new("/downloads/a1"),
        &config(LinkKind::Move),
    ));
    let season = Path::new("/media/TV/Show (2020)/Season 1");
    assert_eq!(
        targets(&plan),
        [
            (
                "Show.S01E01.mkv",
                season.join("Show (2020) - S01E01.mkv").as_path()
            ),
            (
                "Show.S01E02.1080p.mkv",
                season.join("Show (2020) - S01E02.mkv").as_path()
            ),
            (
                "Show.S01E03.mkv",
                season.join("Show (2020) - S01E03.mkv").as_path()
            ),
        ]
    );
    let mut skipped = reasons(&plan);
    skipped.sort_by_key(|(name, _)| *name);
    assert_eq!(
        skipped,
        [
            ("Making of the show.mkv", &SkipReason::NoEpisodeNumber),
            ("Show.S01E01.srt", &SkipReason::NotVideo),
            (
                "Show.S01E02.480p.mkv",
                &SkipReason::DuplicateEpisode {
                    season: 1,
                    episode: 2
                }
            ),
            ("Show.S02E01.mkv", &SkipReason::OtherSeason { found: 2 }),
            ("sample.mkv", &SkipReason::Extra),
        ]
    );
    assert!(plan.rejected.is_empty());
}

#[test]
fn every_file_is_in_exactly_one_list() {
    let acq = acquisition(
        "a1",
        Some(media(MediaKind::Series, "Show", None)),
        Some(Target::Season { season: 1 }),
        &[
            ("Show.S01E01.mkv", 1),
            ("../escape.mkv", 1),
            ("notes.txt", 1),
            ("extra.mkv", 1),
            ("Show.S01E01.dup.mkv", 1),
        ],
    );
    let plan = planned(plan(
        &acq,
        Path::new("/downloads/a1"),
        &config(LinkKind::Move),
    ));
    let mut indexes: Vec<usize> = plan
        .moves
        .iter()
        .map(|m| m.index)
        .chain(plan.skipped.iter().map(|s| s.index))
        .chain(plan.rejected.iter().map(|r| r.index))
        .collect();
    indexes.sort_unstable();
    assert_eq!(indexes, [0, 1, 2, 3, 4]);
}

#[test]
fn a_file_name_that_climbs_out_of_the_folder_is_rejected_alone() {
    let acq = acquisition(
        "a1",
        Some(media(MediaKind::Series, "Show", None)),
        Some(Target::Season { season: 1 }),
        &[("Show.S01E01.mkv", 1), ("../../etc/Show.S01E02.mkv", 1)],
    );
    let plan = planned(plan(
        &acq,
        Path::new("/downloads/a1"),
        &config(LinkKind::Move),
    ));
    assert_eq!(plan.moves.len(), 1);
    assert_eq!(plan.rejected.len(), 1);
    assert_eq!(plan.rejected[0].name, "../../etc/Show.S01E02.mkv");
    assert_eq!(plan.rejected[0].error.class(), &ErrorClass::Invalid);
}

/// B-IMP-06: the folder is a function of the acquisition's media, so a better
/// file name arriving later cannot change it, and the year is never lost.
#[test]
fn the_folder_does_not_depend_on_the_file_name() {
    let with_year = Some(media(MediaKind::Movie, "Inception", Some(2010)));
    let first = acquisition("a1", with_year.clone(), None, &[("inception.mkv", 1)]);
    let renamed = acquisition(
        "a1",
        with_year,
        None,
        &[("Inception.2011.REPACK.1080p.BluRay.mkv", 1)],
    );
    let source = Path::new("/downloads/a1");
    let a = planned(plan(&first, source, &config(LinkKind::Move)));
    let b = planned(plan(&renamed, source, &config(LinkKind::Move)));
    assert_eq!(a.moves[0].target, b.moves[0].target);
    assert!(a.moves[0]
        .target
        .starts_with("/media/Movies/Inception (2010)"));
    let no_year = acquisition(
        "a2",
        Some(media(MediaKind::Movie, "Inception", None)),
        None,
        &[("x.mkv", 1)],
    );
    let c = planned(plan(
        &no_year,
        Path::new("/downloads/a2"),
        &config(LinkKind::Move),
    ));
    assert_eq!(
        c.moves[0].target,
        Path::new("/media/Movies/Inception/Inception.mkv")
    );
}

#[test]
fn files_an_external_client_downloads_are_never_moved() {
    let mut acq = acquisition(
        "a1",
        Some(media(MediaKind::Movie, "Film", None)),
        None,
        &[("f.mkv", 1)],
    );
    let source = Path::new("/downloads/a1");
    let moved = planned(plan(&acq, source, &config(LinkKind::Move)));
    assert_eq!(moved.moves[0].kind, LinkKind::Move);
    acq.plan = StepPlan::new(vec![Executor::External {
        client: ClientId::new("external-client").unwrap(),
    }])
    .unwrap();
    let linked = planned(plan(&acq, source, &config(LinkKind::Move)));
    assert_eq!(linked.moves[0].kind, LinkKind::Symlink);
    let copied = planned(plan(&acq, source, &config(LinkKind::Copy)));
    assert_eq!(copied.moves[0].kind, LinkKind::Copy);
}

#[test]
fn symlinks_point_at_the_real_base_when_one_is_configured() {
    let mut cfg = config(LinkKind::Symlink);
    cfg.library.symlink_real_base = Some("/data/flasharr-download".into());
    let acq = acquisition(
        "a1",
        Some(media(MediaKind::Movie, "Film", None)),
        None,
        &[("sub/f.mkv", 1)],
    );
    let inside = planned(plan(&acq, Path::new("/downloads/a1"), &cfg));
    assert_eq!(inside.moves[0].source, Path::new("/downloads/a1/sub/f.mkv"));
    assert_eq!(
        inside.moves[0].link_source,
        Path::new("/data/flasharr-download/a1/sub/f.mkv")
    );
    // A folder outside the download root (a torrent client's own) is not re-rooted.
    let outside = planned(plan(
        &acq,
        Path::new("/external-client/complete/Film"),
        &cfg,
    ));
    assert_eq!(outside.moves[0].link_source, outside.moves[0].source);
    // Other link kinds use the real path.
    cfg.library.link_kind = LinkKind::Hardlink;
    let hard = planned(plan(&acq, Path::new("/downloads/a1"), &cfg));
    assert_eq!(hard.moves[0].link_source, hard.moves[0].source);
}

#[test]
fn the_download_folder_is_the_acquisition_id() {
    let acq = acquisition("0123abcd", None, None, &[]);
    assert_eq!(download_folder(&acq), "0123abcd");
    let odd = acquisition("a/../b", None, None, &[]);
    assert_eq!(download_folder(&odd), "a_.._b");
}

#[test]
fn ready_smaller_movie_never_replaces_incomplete_larger_selected_movie() {
    use crate::domain::acquisition::{AcquisitionFileState, AcquisitionFileTracking};
    let mut acq = acquisition(
        "file-selection",
        Some(media(MediaKind::Movie, "Film", None)),
        Some(Target::Movie),
        &[("Film.small.mkv", 100), ("Film.large.mkv", 200)],
    );
    for (index, file) in acq.files.iter_mut().enumerate() {
        file.tracking = Some(AcquisitionFileTracking {
            index: Some(index),
            done_bytes: 100,
            selected: true,
            ready: index == 0,
            state: AcquisitionFileState::Downloading,
            error: None,
            ticket: None,
            import_started_at: None,
        });
    }
    let result = plan(
        &acq,
        Path::new("/downloads/file-selection"),
        &config(LinkKind::Hardlink),
    );
    let PlanOutcome::Plan(result) = result else {
        panic!("expected plan")
    };
    assert_eq!(result.moves.len(), 1);
    assert_eq!(result.moves[0].index, 1);
}

#[test]
fn plan_with_target_folder_reuses_sonarr_and_radarr_folders_and_respects_season_folder() {
    use crate::app::import::ExistingTitleTarget;

    let series_acq = acquisition(
        "s2",
        Some(media(MediaKind::Series, "Chi's Sweet Adventure", Some(2016))),
        Some(Target::Episode {
            season: 2,
            episode: 1,
        }),
        &[("Chis.S02E01.mkv", 100)],
    );
    let existing_series = ExistingTitleTarget {
        folder: PathBuf::from("/media/TV/Chi's Sweet Adventure"),
        root: Some(PathBuf::from(SERIES)),
        season_folder: Some(true),
    };
    let series_plan = planned(plan_with_target_folder(
        &series_acq,
        Path::new("/downloads/s2"),
        &config(LinkKind::Hardlink),
        Some(&existing_series),
    ));
    assert_eq!(
        series_plan.moves[0].target,
        Path::new(
            "/media/TV/Chi's Sweet Adventure/Season 2/Chi's Sweet Adventure (2016) - S02E01.mkv"
        )
    );

    let flat_target = ExistingTitleTarget {
        folder: PathBuf::from("/media/TV/Chi's Sweet Adventure/"),
        root: None,
        season_folder: Some(false),
    };
    let flat_plan = planned(plan_with_target_folder(
        &series_acq,
        Path::new("/downloads/s2"),
        &config(LinkKind::Hardlink),
        Some(&flat_target),
    ));
    assert_eq!(
        flat_plan.moves[0].target,
        Path::new("/media/TV/Chi's Sweet Adventure/Chi's Sweet Adventure (2016) - S02E01.mkv")
    );

    let movie_acq = acquisition(
        "m1",
        Some(media(
            MediaKind::Movie,
            "Doraemon: Nobita's Dinosaur",
            Some(2006),
        )),
        Some(Target::Movie),
        &[("doraemon.mkv", 100)],
    );
    let existing_movie = ExistingTitleTarget {
        folder: PathBuf::from("/media/Movies/Doraemon - Nobita's Dinosaur (2006)"),
        root: Some(PathBuf::from(MOVIES)),
        season_folder: None,
    };
    let movie_plan = planned(plan_with_target_folder(
        &movie_acq,
        Path::new("/downloads/m1"),
        &config(LinkKind::Hardlink),
        Some(&existing_movie),
    ));
    assert_eq!(
        movie_plan.moves[0].target,
        Path::new(
            "/media/Movies/Doraemon - Nobita's Dinosaur (2006)/Doraemon - Nobita's Dinosaur (2006).mkv"
        )
    );
}

#[test]
fn plan_with_target_folder_supports_multi_root_and_rejects_escaped_folders() {
    use crate::app::import::ExistingTitleTarget;

    let acq = acquisition(
        "a1",
        Some(media(MediaKind::Series, "Solo Leveling", Some(2024))),
        Some(Target::Episode {
            season: 1,
            episode: 3,
        }),
        &[("Solo.S01E03.mkv", 100)],
    );
    let multi_root = ExistingTitleTarget {
        folder: PathBuf::from("/media/Anime/Solo Leveling"),
        root: Some(PathBuf::from("/media/Anime")),
        season_folder: Some(true),
    };
    let multi_plan = planned(plan_with_target_folder(
        &acq,
        Path::new("/downloads/a1"),
        &config(LinkKind::Hardlink),
        Some(&multi_root),
    ));
    assert_eq!(multi_plan.moves[0].root, PathBuf::from("/media/Anime"));
    assert_eq!(
        multi_plan.moves[0].target,
        Path::new("/media/Anime/Solo Leveling/Season 1/Solo Leveling (2024) - S01E03.mkv")
    );

    for bad in [
        ExistingTitleTarget {
            folder: PathBuf::from("/elsewhere/Solo Leveling"),
            root: None,
            season_folder: Some(true),
        },
        ExistingTitleTarget {
            folder: PathBuf::from("/media/TV/../Other/Solo Leveling"),
            root: Some(PathBuf::from(SERIES)),
            season_folder: Some(true),
        },
        ExistingTitleTarget {
            folder: PathBuf::from("Solo Leveling"),
            root: Some(PathBuf::from(SERIES)),
            season_folder: Some(true),
        },
        ExistingTitleTarget {
            folder: PathBuf::from("/media/TV"),
            root: Some(PathBuf::from(SERIES)),
            season_folder: Some(true),
        },
        ExistingTitleTarget {
            folder: PathBuf::new(),
            root: None,
            season_folder: Some(true),
        },
    ] {
        let fallback = planned(plan_with_target_folder(
            &acq,
            Path::new("/downloads/a1"),
            &config(LinkKind::Hardlink),
            Some(&bad),
        ));
        assert_eq!(fallback.moves[0].root, PathBuf::from(SERIES));
        assert_eq!(
            fallback.moves[0].target,
            Path::new("/media/TV/Solo Leveling (2024)/Season 1/Solo Leveling (2024) - S01E03.mkv")
        );
    }
}

#[test]
fn external_episode_pack_places_selected_files_by_season_and_episode_not_size() {
    use crate::domain::acquisition::{AcquisitionFileState, AcquisitionFileTracking};
    let mut acq = acquisition(
        "pack",
        Some(media(MediaKind::Series, "Show", None)),
        Some(Target::Episode {
            season: 1,
            episode: 1,
        }),
        &[
            ("S01E01.avi", 90),
            ("S02E01.avi", 80),
            ("S02E08.avi", 120),
            ("S02E13.avi", 99),
            ("S02E13.small.avi", 50),
            ("S03E01.avi", 300),
            ("unlabelled.avi", 400),
        ],
    );
    acq.plan = StepPlan::new(vec![Executor::External {
        client: ClientId::new("qbit").unwrap(),
    }])
    .unwrap();
    for (index, file) in acq.files.iter_mut().enumerate() {
        file.tracking = Some(AcquisitionFileTracking {
            index: Some(index),
            done_bytes: file.size_bytes.unwrap(),
            selected: index != 5,
            ready: index != 5,
            state: AcquisitionFileState::Downloaded,
            error: None,
            ticket: None,
            import_started_at: None,
        });
    }
    let run = |a: &Acquisition| {
        planned(plan(
            a,
            Path::new("/downloads/pack"),
            &config(LinkKind::Hardlink),
        ))
    };
    let single_episode = run(&acq);
    assert_eq!(single_episode.moves.len(), 1);
    assert_eq!(single_episode.moves[0].index, 0);
    acq.plan.set_selected_files(acq.files.iter().map(|f| f.name.clone()).collect());
    let result = run(&acq);
    assert_eq!(result.moves.len(), 4);
    for (i, file) in result.moves.iter().enumerate() {
        assert_eq!(file.index, i);
        let season = if i == 0 { 1 } else { 2 };
        assert_eq!(
            file.target,
            PathBuf::from(format!(
                "/media/TV/Show/Season {season}/Show - {}",
                file.name
            ))
        );
    }
    acq.plan.set_selected_files(vec!["Pack/S02E13.avi".into()]);
    let subset = run(&acq);
    assert_eq!(subset.moves, [result.moves[3].clone()]);
    acq.plan.set_selected_files(vec!["missing.avi".into()]);
    assert!(run(&acq).moves.is_empty());
    acq.plan.set_selected_files(vec![]);
    acq.files.truncate(1);
    let single = planned(plan(
        &acq,
        Path::new("/downloads/S01E01.avi"),
        &config(LinkKind::Hardlink),
    ));
    assert_eq!(single.moves[0].source, Path::new("/downloads/S01E01.avi"));
}
