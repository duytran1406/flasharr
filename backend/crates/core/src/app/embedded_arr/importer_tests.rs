use std::{
    path::Path,
    sync::{Arc, Mutex},
};

use super::*;
use crate::{
    app::embedded_arr::store_port::{
        CatalogEpisode, CatalogMovie, CatalogQualityProfile, CatalogSeason, CatalogSeries,
        FakeEmbeddedCatalogStore,
    },
    domain::{
        ids::AcquisitionId,
        media::{ExternalIds, MediaKind, MediaRef, Target},
        time::Timestamp,
    },
    ports::{ImportStatus, LibraryKind, PlacedFiles},
    testing::{FakeClock, FakeFileOps},
};

#[test]
fn seasonless_anime_uses_the_grab_or_folder_season() {
    let name =
        "[Erai-raws] Koneko no Chii - Ponponraa Natsuyasumi - 07 [1080p][Multiple Subtitle].mkv";
    let target = Some(Target::Season { season: 3 });
    assert_eq!(parse_episode_numbers(name, target), Some((3, vec![7])));
    assert_eq!(
        parse_episode_numbers("[Phim Media] Bo Bo Kinh Tam 07.mkv", target),
        Some((3, vec![7]))
    );
    assert_eq!(
        parse_episode_numbers(&format!("Season 3/{name}"), None),
        Some((3, vec![7]))
    );
    assert_eq!(
        parse_episode_numbers("Show.S01E07.mkv", target),
        Some((1, vec![7]))
    );
}

fn importer_ctx(
    kind: LibraryKind,
    store: Arc<FakeEmbeddedCatalogStore>,
    files: Arc<FakeFileOps>,
) -> ImporterContext {
    ImporterContext {
        kind,
        store,
        files,
        clock: Arc::new(FakeClock::new(Timestamp(1_781_481_600_000))),
        acquisitions: None,
        tickets: Mutex::new(HashMap::new()),
    }
}

fn default_profile(kind: LibraryKind) -> CatalogQualityProfile {
    CatalogQualityProfile {
        id: 1,
        kind: Some(kind),
        name: "Standard 1080p".into(),
        cutoff_quality: "WEB-DL-1080p".into(),
        upgrade_allowed: true,
        items: vec!["HDTV-720p".into(), "WEB-DL-1080p".into()],
        rules_json: "{}".into(),
        is_default: true,
        ..CatalogQualityProfile::default()
    }
}

#[tokio::test]
async fn out_of_folder_episode_is_relocated_with_sidecars_and_ticket_confirms_imported() {
    let store = Arc::new(FakeEmbeddedCatalogStore::with_seeded_defaults());
    let fs = Arc::new(FakeFileOps::new());
    let rf = store
        .add_root_folder(LibraryKind::Sonarr, "/tv", 100)
        .await
        .unwrap();
    let series = store
        .insert_series(
            &CatalogSeries {
                tvdb_id: 270_915,
                tmdb_id: Some(60_574),
                title: "Peaky Blinders".into(),
                title_folded: fold_title("Peaky Blinders"),
                year: Some(2013),
                root_folder_id: rf.id,
                folder_path: "/tv/Peaky Blinders".into(),
                season_folder: true,
                quality_profile_id: 1,
                monitored: true,
                ..CatalogSeries::default()
            },
            &[CatalogSeason {
                series_id: 0,
                season_number: 6,
                monitored: true,
                poster: None,
                overview: None,
            }],
            &[CatalogEpisode {
                season_number: 6,
                episode_number: 1,
                title: "Black Day".into(),
                monitored: true,
                ..CatalogEpisode::default()
            }],
            100,
        )
        .await
        .unwrap();

    let misplaced_video = "/tv/Peaky Blinders (2013)/Season 6/Peaky Blinders (2013) - S06E01.mkv";
    let misplaced_srt =
        "/tv/Peaky Blinders (2013)/Season 6/Peaky Blinders (2013) - S06E01.vi.srt";
    let misplaced_mka =
        "/tv/Peaky Blinders (2013)/Season 6/Peaky Blinders (2013) - S06E01.vi.mka";
    let unrelated_srt = "/tv/Peaky Blinders (2013)/Season 6/Other.S06E02.vi.srt";
    fs.add_file(misplaced_video, 1_500_000_000);
    fs.add_file(misplaced_srt, 50_000);
    fs.add_file(misplaced_mka, 200_000_000);
    fs.add_file(unrelated_srt, 40_000);

    let ctx = importer_ctx(LibraryKind::Sonarr, Arc::clone(&store), Arc::clone(&fs));
    let placed = PlacedFiles {
        acquisition: AcquisitionId::new("acq-peaky-s6e1").unwrap(),
        media: MediaRef {
            kind: MediaKind::Series,
            ids: ExternalIds {
                tvdb: Some(270_915),
                tmdb: Some(60_574),
                imdb: None,
            },
            title: "Peaky Blinders".into(),
            year: Some(2013),
        },
        target: Target::Episode {
            season: 6,
            episode: 1,
        },
        paths: vec![misplaced_video.into()],
    };

    let ticket = request_import(&ctx, &placed).await.unwrap();
    let expected_video = "/tv/Peaky Blinders/Season 6/Peaky Blinders (2013) - S06E01.mkv";
    let expected_srt = "/tv/Peaky Blinders/Season 6/Peaky Blinders (2013) - S06E01.vi.srt";
    let expected_mka = "/tv/Peaky Blinders/Season 6/Peaky Blinders (2013) - S06E01.vi.mka";

    assert_eq!(
        import_status(&ctx, &ticket).await.unwrap(),
        ImportStatus::Imported
    );
    assert!(fs.exists(Path::new(expected_video)).await.unwrap());
    assert!(!fs.exists(Path::new(misplaced_video)).await.unwrap());
    assert!(fs.exists(Path::new(expected_srt)).await.unwrap());
    assert!(fs.exists(Path::new(expected_mka)).await.unwrap());
    assert!(fs.exists(Path::new(unrelated_srt)).await.unwrap());

    let files = store.list_files_for_series(series.id).await.unwrap();
    assert_eq!(files.len(), 1);
    assert_eq!(files[0].absolute_path, expected_video);
    assert_eq!(
        files[0].relative_path,
        "Season 6/Peaky Blinders (2013) - S06E01.mkv"
    );

    // Idempotent retry with original placed paths still confirms without failing NotFound.
    let retry_ticket = request_import(&ctx, &placed).await.unwrap();
    assert_eq!(retry_ticket, ticket);
    assert_eq!(
        import_status(&ctx, &retry_ticket).await.unwrap(),
        ImportStatus::Imported
    );
}

#[tokio::test]
async fn same_basename_out_of_folder_upgrade_replaces_superseded_canonical_file() {
    let store = Arc::new(FakeEmbeddedCatalogStore::with_seeded_defaults());
    let fs = Arc::new(FakeFileOps::new());
    let rf = store
        .add_root_folder(LibraryKind::Radarr, "/movies", 100)
        .await
        .unwrap();
    let movie = store
        .save_movie(
            &CatalogMovie {
                tmdb_id: 18_001,
                title: "Doraemon: Nobita's Dinosaur".into(),
                title_folded: fold_title("Doraemon: Nobita's Dinosaur"),
                year: Some(2006),
                root_folder_id: rf.id,
                folder_path: "/movies/Doraemon - Nobita's Dinosaur (2006)".into(),
                quality_profile_id: 1,
                monitored: true,
                ..CatalogMovie::default()
            },
            100,
        )
        .await
        .unwrap();

    let canonical_path =
        "/movies/Doraemon - Nobita's Dinosaur (2006)/Doraemon - Nobita's Dinosaur (2006).mkv";
    let misplaced_upgrade =
        "/movies/Doraemon_ Nobita's Dinosaur (2006)/Doraemon - Nobita's Dinosaur (2006).mkv";
    fs.add_file(canonical_path, 900_000_000);
    fs.add_file(misplaced_upgrade, 4_500_000_000);

    let ctx = importer_ctx(LibraryKind::Radarr, Arc::clone(&store), Arc::clone(&fs));
    let profile = default_profile(LibraryKind::Radarr);
    import_single_movie_file(
        &ctx,
        &movie,
        &profile,
        canonical_path,
        900_000_000,
        Some("Doraemon.2006.720p.HDTV.mkv"),
        Some("acq-old"),
        100,
    )
    .await
    .unwrap();

    let placed = PlacedFiles {
        acquisition: AcquisitionId::new("acq-upgrade").unwrap(),
        media: MediaRef {
            kind: MediaKind::Movie,
            ids: ExternalIds {
                tmdb: Some(18_001),
                tvdb: None,
                imdb: None,
            },
            title: "Doraemon: Nobita's Dinosaur".into(),
            year: Some(2006),
        },
        target: Target::Movie,
        paths: vec![misplaced_upgrade.into()],
    };

    let ticket = request_import(&ctx, &placed).await.unwrap();
    assert_eq!(
        import_status(&ctx, &ticket).await.unwrap(),
        ImportStatus::Imported
    );
    assert_eq!(fs.file_size(Path::new(canonical_path)), Some(4_500_000_000));
    assert!(!fs.exists(Path::new(misplaced_upgrade)).await.unwrap());

    let files = store.list_files_for_movie(movie.id).await.unwrap();
    assert_eq!(files.len(), 1);
    assert_eq!(files[0].absolute_path, canonical_path);
    assert_eq!(
        files[0].relative_path,
        "Doraemon - Nobita's Dinosaur (2006).mkv"
    );
}

#[tokio::test]
async fn unrelated_existing_destination_is_never_overwritten_and_season_relpath_is_preserved() {
    let store = Arc::new(FakeEmbeddedCatalogStore::with_seeded_defaults());
    let fs = Arc::new(FakeFileOps::new());
    let rf = store
        .add_root_folder(LibraryKind::Sonarr, "/tv", 100)
        .await
        .unwrap();
    let series = store
        .insert_series(
            &CatalogSeries {
                tvdb_id: 99_001,
                title: "Solo Leveling".into(),
                title_folded: fold_title("Solo Leveling"),
                year: Some(2024),
                root_folder_id: rf.id,
                folder_path: "/tv/Solo Leveling".into(),
                season_folder: true,
                quality_profile_id: 1,
                monitored: true,
                ..CatalogSeries::default()
            },
            &[CatalogSeason {
                series_id: 0,
                season_number: 1,
                monitored: true,
                poster: None,
                overview: None,
            }],
            &[CatalogEpisode {
                season_number: 1,
                episode_number: 1,
                title: "I'm Used to It".into(),
                monitored: true,
                ..CatalogEpisode::default()
            }],
            100,
        )
        .await
        .unwrap();

    let canonical_occupied = "/tv/Solo Leveling/Season 1/Solo Leveling (2024) - S01E01.mkv";
    let misplaced = "/tv/Solo Leveling (2024)/Season 1/Solo Leveling (2024) - S01E01.mkv";
    // Untracked unrelated file sits at canonical_occupied.
    fs.add_file(canonical_occupied, 777);
    fs.add_file(misplaced, 2_000_000_000);

    let ctx = importer_ctx(LibraryKind::Sonarr, Arc::clone(&store), Arc::clone(&fs));
    let profile = default_profile(LibraryKind::Sonarr);
    let swap = import_single_episode_file(
        &ctx,
        &series,
        &profile,
        &[(1, 1)],
        misplaced,
        2_000_000_000,
        None,
        Some("acq-solo"),
        100,
    )
    .await
    .unwrap();

    assert_eq!(fs.file_size(Path::new(canonical_occupied)), Some(777));
    assert_eq!(fs.file_size(Path::new(misplaced)), Some(2_000_000_000));
    assert_eq!(swap.stored.absolute_path, misplaced);
    assert_eq!(
        swap.stored.relative_path,
        "Season 1/Solo Leveling (2024) - S01E01.mkv"
    );
}

#[test]
fn build_catalog_file_record_preserves_season_folder_on_out_of_folder_fallback() {
    let ep_rec = build_catalog_file_record(
        CatalogMediaKind::Episode,
        "/tv/Peaky Blinders",
        "/tv/Peaky Blinders (2013)/Season 6/Peaky Blinders (2013) - S06E01.mkv",
        100,
        None,
        None,
    );
    assert_eq!(
        ep_rec.relative_path,
        "Season 6/Peaky Blinders (2013) - S06E01.mkv"
    );

    let specials_rec = build_catalog_file_record(
        CatalogMediaKind::Episode,
        "/tv/Show",
        "/tv/Show (2020)/Specials/Show - S00E01.mkv",
        100,
        None,
        None,
    );
    assert_eq!(specials_rec.relative_path, "Specials/Show - S00E01.mkv");
}

#[tokio::test]
async fn catalog_lookup_disambiguates_remakes_by_year_and_blocks_conflicting_ids() {
    let store = FakeEmbeddedCatalogStore::with_seeded_defaults();
    let rf = store
        .add_root_folder(LibraryKind::Radarr, "/movies", 100)
        .await
        .unwrap();
    store
        .save_movie(
            &CatalogMovie {
                tmdb_id: 841,
                imdb_id: Some("tt0087182".into()),
                title: "Dune".into(),
                title_folded: fold_title("Dune"),
                year: Some(1984),
                root_folder_id: rf.id,
                folder_path: "/movies/Dune (1984)".into(),
                quality_profile_id: 1,
                ..CatalogMovie::default()
            },
            100,
        )
        .await
        .unwrap();
    store
        .save_movie(
            &CatalogMovie {
                tmdb_id: 438_631,
                imdb_id: Some("tt1160419".into()),
                title: "Dune".into(),
                title_folded: fold_title("Dune"),
                year: Some(2021),
                root_folder_id: rf.id,
                folder_path: "/movies/Dune (2021)".into(),
                quality_profile_id: 1,
                ..CatalogMovie::default()
            },
            100,
        )
        .await
        .unwrap();

    // Year disambiguates title fallback.
    let dune_2021 = find_catalog_movie(
        &store,
        &MediaRef {
            kind: MediaKind::Movie,
            ids: ExternalIds::default(),
            title: "Dune".into(),
            year: Some(2021),
        },
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(dune_2021.tmdb_id, 438_631);

    // Ambiguous remake without year returns None instead of guessing first row.
    let ambiguous = find_catalog_movie(
        &store,
        &MediaRef {
            kind: MediaKind::Movie,
            ids: ExternalIds::default(),
            title: "Dune".into(),
            year: None,
        },
    )
    .await
    .unwrap();
    assert!(ambiguous.is_none());

    // IMDb fallback works case-insensitively without TMDB.
    let by_imdb = find_catalog_movie(
        &store,
        &MediaRef {
            kind: MediaKind::Movie,
            ids: ExternalIds {
                tmdb: None,
                tvdb: None,
                imdb: Some("TT0087182".into()),
            },
            title: "Wrong Title".into(),
            year: None,
        },
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(by_imdb.tmdb_id, 841);

    // Conflicting real TMDB id never falls back to a same-title different movie.
    let conflict = find_catalog_movie(
        &store,
        &MediaRef {
            kind: MediaKind::Movie,
            ids: ExternalIds {
                tmdb: Some(999_999),
                tvdb: None,
                imdb: None,
            },
            title: "Dune".into(),
            year: Some(2021),
        },
    )
    .await
    .unwrap();
    assert!(conflict.is_none());
}
