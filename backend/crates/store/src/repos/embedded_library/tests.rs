//! Integration tests for `0006_embedded_arr.sql` and [`SqliteEmbeddedLibraryRepo`].

use flasharr_core::{
    domain::{ErrorClass, Timestamp},
    ports::MonitorScope,
};
use tempfile::TempDir;

use super::*;
use crate::repos::test_store;

const ALL_15_TABLES: [&str; 15] = [
    "library_root_folders",
    "quality_profiles",
    "delay_profiles",
    "library_tags",
    "library_collections",
    "library_movies",
    "library_series",
    "library_seasons",
    "library_files",
    "library_episodes",
    "wanted_jobs",
    "rss_seen",
    "release_history",
    "blocklist",
    "library_subtitles",
];

async fn open_repo() -> (TempDir, SqliteEmbeddedLibraryRepo) {
    let (dir, store) = test_store().await;
    (dir, SqliteEmbeddedLibraryRepo::new(store))
}

fn sample_new_movie(root_folder_id: i64, quality_profile_id: i64) -> NewMovie {
    NewMovie {
        tmdb_id: 1086197,
        imdb_id: Some("tt30835968".into()),
        title: "Mai".into(),
        original_title: Some("Mai".into()),
        aliases: vec!["Mai Trấn Thành".into()],
        year: Some(2024),
        runtime_minutes: Some(131),
        status: MovieStatus::Released,
        minimum_availability: MovieStatus::Released,
        release_date: Some(Timestamp(1_707_523_200_000)),
        digital_date: Some(Timestamp(1_715_000_000_000)),
        physical_date: None,
        overview: Some("Vietnamese romantic drama".into()),
        poster: Some("/mai.jpg".into()),
        backdrop: None,
        genres: vec!["Drama".into(), "Romance".into()],
        rating: Some(8.1),
        collection_id: None,
        root_folder_id,
        folder_path: "/movies/Mai (2024)".into(),
        quality_profile_id,
        delay_profile_id: Some(1),
        tags: vec!["viet".into()],
        monitored: true,
    }
}

fn sample_new_series(root_folder_id: i64, quality_profile_id: i64) -> NewSeries {
    NewSeries {
        tvdb_id: 371980,
        tmdb_id: Some(95396),
        imdb_id: Some("tt11280740".into()),
        title: "Severance".into(),
        original_title: None,
        aliases: vec!["Cắt Rời Ký Ức".into()],
        year: Some(2022),
        series_type: SeriesType::Standard,
        status: SeriesStatus::Continuing,
        network: Some("Apple TV+".into()),
        runtime_minutes: Some(50),
        overview: Some("Lumon Industries".into()),
        poster: Some("/sev.jpg".into()),
        backdrop: None,
        genres: vec!["Sci-Fi".into(), "Thriller".into()],
        rating: Some(8.7),
        root_folder_id,
        folder_path: "/tv/Severance (2022)".into(),
        season_folder: true,
        quality_profile_id,
        delay_profile_id: Some(1),
        tags: vec!["apple".into()],
        monitored: true,
        next_air_date: Some(Timestamp(1_740_000_000_000)),
    }
}

fn sample_movie_file(
    movie_id: i64,
    rel: &str,
    abs: &str,
    quality: &str,
    size: i64,
) -> NewMovieFile {
    NewMovieFile {
        movie_id,
        relative_path: rel.into(),
        absolute_path: abs.into(),
        size_bytes: size,
        quality_name: quality.into(),
        quality_score: 120,
        custom_format_score: 100,
        resolution: Some("1080p".into()),
        source: Some("WEB-DL".into()),
        video_codec: Some("HEVC".into()),
        audio_codec: Some("EAC3".into()),
        hdr_flags: vec!["DolbyVision".into()],
        languages: vec!["vi".into(), "en".into()],
        probed_json: r#"{"container":"Matroska","video_tracks":[{"codec":"HEVC"}]}"#.into(),
        release_group: Some("FSHARE".into()),
        original_release: Some("Mai.2024.1080p.WEB-DL.VietDub.mkv".into()),
        acquisition_id: Some("acq-1".into()),
        placed_kind: "hardlink".into(),
    }
}

fn sample_episode_file(
    series_id: i64,
    rel: &str,
    abs: &str,
    quality: &str,
    size: i64,
) -> NewEpisodeFile {
    NewEpisodeFile {
        series_id,
        relative_path: rel.into(),
        absolute_path: abs.into(),
        size_bytes: size,
        quality_name: quality.into(),
        quality_score: 130,
        custom_format_score: 80,
        resolution: Some("1080p".into()),
        source: Some("WEB-DL".into()),
        video_codec: Some("HEVC".into()),
        audio_codec: Some("EAC3".into()),
        hdr_flags: Vec::new(),
        languages: vec!["en".into(), "vi".into()],
        probed_json: r#"{"container":"Matroska"}"#.into(),
        release_group: Some("NTb".into()),
        original_release: None,
        acquisition_id: Some("acq-tv-1".into()),
        placed_kind: "hardlink".into(),
    }
}

#[tokio::test]
async fn migration_0006_creates_all_15_strict_tables_and_seeded_profiles() {
    let (_dir, repo) = open_repo().await;
    for table in ALL_15_TABLES {
        let sql: String = repo
            .store()
            .run(move |conn| {
                Ok(conn.query_row(
                    "SELECT sql FROM sqlite_master WHERE type = 'table' AND name = ?1",
                    [table],
                    |row| row.get(0),
                )?)
            })
            .await
            .unwrap();
        assert!(
            sql.trim_end().ends_with("STRICT"),
            "table {table} must be STRICT: {sql}"
        );
    }
    let qps = repo.list_quality_profiles(None).await.unwrap();
    let names: Vec<&str> = qps.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(
        names,
        ["Standard 1080p", "Ultra-HD 4K", "Vietnamese VIP Preferred"]
    );
    assert!(qps[0].is_default);
    let viet_rules: serde_json::Value = serde_json::from_str(&qps[2].rules_json).unwrap();
    assert_eq!(viet_rules["custom_weights"]["viet_dub"], 100);
    assert_eq!(viet_rules["custom_weights"]["viet_sub"], 80);
    assert_eq!(viet_rules["custom_weights"]["dolby_vision"], 50);
    assert_eq!(viet_rules["custom_weights"]["hdr"], 30);

    let dps = repo.list_delay_profiles().await.unwrap();
    assert_eq!(dps.len(), 1);
    assert_eq!(dps[0].name, "Fshare & Debrid Instant");
    assert_eq!(dps[0].delay_seconds, 0);
}

#[tokio::test]
async fn root_folders_profiles_tags_and_collections_crud_and_in_use_guards() {
    let (_dir, repo) = open_repo().await;
    let rf_movies = repo
        .add_root_folder(CatalogMediaKind::Movie, "/movies")
        .await
        .unwrap();
    let rf_idem = repo
        .add_root_folder(CatalogMediaKind::Movie, "/movies")
        .await
        .unwrap();
    assert_eq!(rf_movies.id, rf_idem.id);
    let conflict = repo
        .add_root_folder(CatalogMediaKind::Series, "/movies")
        .await
        .unwrap_err();
    assert_eq!(conflict.class(), &ErrorClass::Invalid);

    let custom_qp = repo
        .save_quality_profile(&SaveQualityProfile {
            id: None,
            kind: ProfileKind::Movie,
            name: "Anime Remux".into(),
            cutoff_quality: "Remux-1080p".into(),
            upgrade_allowed: true,
            items: vec!["BluRay-1080p".into(), "Remux-1080p".into()],
            rules_json: r#"{"min_custom_score":0}"#.into(),
            is_default: false,
        })
        .await
        .unwrap();
    let col = repo
        .upsert_collection(&UpsertCollection {
            tmdb_id: 999,
            title: "Trấn Thành Collection".into(),
            monitored: true,
            root_folder_id: Some(rf_movies.id),
            quality_profile_id: Some(custom_qp.id),
            overview: None,
            poster: None,
        })
        .await
        .unwrap();
    let mut new_movie = sample_new_movie(rf_movies.id, custom_qp.id);
    new_movie.collection_id = Some(col.id);
    let movie = repo.insert_movie(&new_movie).await.unwrap();

    // Quality profile and root folder in use by `movie` must refuse deletion cleanly.
    let qp_err = repo.delete_quality_profile(custom_qp.id).await.unwrap_err();
    assert_eq!(qp_err.class(), &ErrorClass::Invalid);
    let rf_err = repo.remove_root_folder(rf_movies.id).await.unwrap_err();
    assert_eq!(rf_err.class(), &ErrorClass::Invalid);

    // Collection lists the member movie id.
    let cols = repo.list_collections().await.unwrap();
    assert_eq!(cols[0].movie_ids, vec![movie.id]);
    assert_eq!(
        repo.bulk_set_collections_monitored(&[col.id], false)
            .await
            .unwrap(),
        1
    );

    // Tags CRUD.
    let tag = repo.add_tag("VietDub").await.unwrap();
    assert_eq!(repo.add_tag("vietdub").await.unwrap().id, tag.id);
    let renamed = repo.rename_tag(tag.id, "VietVIP").await.unwrap();
    assert_eq!(renamed.label, "VietVIP");
    repo.remove_tag(tag.id).await.unwrap();

    // Deleting the movie releases the profile and root folder references.
    repo.delete_movie(movie.id).await.unwrap();
    repo.delete_quality_profile(custom_qp.id).await.unwrap();
    repo.remove_root_folder(rf_movies.id).await.unwrap();
}

fn sample_seasons_and_episodes() -> (Vec<NewSeason>, Vec<NewEpisode>) {
    let seasons = vec![
        NewSeason {
            season_number: 1,
            monitored: true,
            poster: None,
            overview: None,
        },
        NewSeason {
            season_number: 2,
            monitored: true,
            poster: None,
            overview: None,
        },
    ];
    let episodes = vec![
        NewEpisode {
            season_number: 1,
            episode_number: 1,
            absolute_number: Some(1),
            title: "Good News About Hell".into(),
            overview: None,
            air_date: Some(Timestamp(1_645_142_400_000)),
            air_date_utc: None,
            monitored: true,
        },
        NewEpisode {
            season_number: 1,
            episode_number: 2,
            absolute_number: Some(2),
            title: "Half Loop".into(),
            overview: None,
            air_date: Some(Timestamp(1_645_142_400_000)),
            air_date_utc: None,
            monitored: true,
        },
        NewEpisode {
            season_number: 2,
            episode_number: 1,
            absolute_number: Some(10),
            title: "Hello, Ms. Cobel".into(),
            overview: None,
            air_date: Some(Timestamp(1_737_072_000_000)),
            air_date_utc: None,
            monitored: true,
        },
    ];
    (seasons, episodes)
}

#[tokio::test]
async fn movie_queries_calendar_and_vietnamese_title_folding() {
    let (_dir, repo) = open_repo().await;
    let rf = repo
        .add_root_folder(CatalogMediaKind::Movie, "/movies")
        .await
        .unwrap();
    let qp = repo
        .default_quality_profile(CatalogMediaKind::Movie)
        .await
        .unwrap()
        .unwrap();

    let mut input = sample_new_movie(rf.id, qp.id);
    input.title = "Đất Rừng Phương Nam".into();
    let movie = repo.insert_movie(&input).await.unwrap();
    assert_eq!(movie.title_folded, "dat rung phuong nam");
    assert_eq!(movie.root_folder_path.as_deref(), Some("/movies"));
    assert_eq!(
        movie.quality_profile_name.as_deref(),
        Some("Standard 1080p")
    );
    assert_eq!(
        repo.movie_by_tmdb_id(movie.tmdb_id)
            .await
            .unwrap()
            .unwrap()
            .id,
        movie.id
    );
    assert_eq!(repo.missing_movies().await.unwrap().len(), 1);
    assert!(repo.cutoff_unmet_movies().await.unwrap().is_empty());
    assert_eq!(
        repo.movies_calendar(Timestamp(1_710_000_000_000), Timestamp(1_720_000_000_000))
            .await
            .unwrap()
            .len(),
        1
    );
}

#[tokio::test]
async fn movie_import_upgrade_file_swap_and_remove_file() {
    let (_dir, repo) = open_repo().await;
    let rf = repo
        .add_root_folder(CatalogMediaKind::Movie, "/movies")
        .await
        .unwrap();
    let movie = repo
        .insert_movie(&sample_new_movie(rf.id, 1))
        .await
        .unwrap();

    let old_abs = "/movies/Mai (2024)/Mai (2024) WEBRip-1080p.mkv";
    let first = repo
        .import_movie_file(
            &sample_movie_file(
                movie.id,
                "WEBRip.mkv",
                old_abs,
                "WEBRip-1080p",
                4_000_000_000,
            ),
            false,
        )
        .await
        .unwrap();
    assert!(!first.upgraded);
    assert!(first.superseded_paths.is_empty());
    assert!(repo.missing_movies().await.unwrap().is_empty());
    assert_eq!(repo.cutoff_unmet_movies().await.unwrap().len(), 1);

    let new_abs = "/movies/Mai (2024)/Mai (2024) BluRay-2160p.mkv";
    let second = repo
        .import_movie_file(
            &sample_movie_file(
                movie.id,
                "BluRay.mkv",
                new_abs,
                "BluRay-2160p",
                18_000_000_000,
            ),
            true,
        )
        .await
        .unwrap();
    assert!(second.upgraded);
    assert_eq!(second.superseded_paths, vec![old_abs.to_owned()]);
    assert!(repo.cutoff_unmet_movies().await.unwrap().is_empty());

    let refreshed = repo.movie_by_id(movie.id).await.unwrap().unwrap();
    assert!(refreshed.has_file && refreshed.cutoff_met);
    assert_eq!(refreshed.size_on_disk, 18_000_000_000);

    let removed = repo.remove_file(second.file.id).await.unwrap().unwrap();
    assert_eq!(removed.absolute_path, new_abs);
    let after_rm = repo.movie_by_id(movie.id).await.unwrap().unwrap();
    assert!(!after_rm.has_file && !after_rm.cutoff_met);
    assert_eq!(after_rm.size_on_disk, 0);
}

#[tokio::test]
async fn series_queries_calendar_and_season_monitoring() {
    let (_dir, repo) = open_repo().await;
    let rf = repo
        .add_root_folder(CatalogMediaKind::Series, "/tv")
        .await
        .unwrap();
    let (seasons, episodes) = sample_seasons_and_episodes();
    let series = repo
        .insert_series_with_episodes(&sample_new_series(rf.id, 1), &seasons, &episodes)
        .await
        .unwrap();
    assert_eq!(series.season_count, 2);
    assert_eq!(series.total_episode_count, 3);
    assert_eq!(
        repo.series_by_tvdb_or_tmdb(None, Some(95396))
            .await
            .unwrap()
            .unwrap()
            .id,
        series.id
    );
    assert_eq!(
        repo.series_calendar(Timestamp(1_645_000_000_000), Timestamp(1_646_000_000_000))
            .await
            .unwrap()
            .len(),
        1
    );
    assert_eq!(repo.missing_episodes().await.unwrap().len(), 3);

    repo.set_monitored(&MonitorScope::Season {
        library_id: series.id,
        season: 2,
        monitored: false,
    })
    .await
    .unwrap();
    assert_eq!(repo.missing_episodes().await.unwrap().len(), 2);
}

#[tokio::test]
async fn series_multi_episode_upgrade_swap() {
    let (_dir, repo) = open_repo().await;
    let rf = repo
        .add_root_folder(CatalogMediaKind::Series, "/tv")
        .await
        .unwrap();
    let (seasons, episodes) = sample_seasons_and_episodes();
    let series = repo
        .insert_series_with_episodes(&sample_new_series(rf.id, 1), &seasons, &episodes)
        .await
        .unwrap();

    let pack_path = "/tv/Severance (2022)/Season 01/S01E01-E02 WEBRip-1080p.mkv";
    repo.import_episode_file(
        &sample_episode_file(series.id, "Pack.mkv", pack_path, "WEBRip-1080p", 3_000),
        &[(1, 1), (1, 2)],
        false,
    )
    .await
    .unwrap();
    assert_eq!(
        repo.present_episode_numbers(series.id, 1).await.unwrap(),
        vec![1, 2]
    );
    assert_eq!(repo.cutoff_unmet_episodes().await.unwrap().len(), 2);

    // Partial upgrade of S01E01 keeps `pack_path` alive for S01E02.
    let ep1_new = "/tv/Severance (2022)/Season 01/S01E01 BluRay-2160p.mkv";
    let up1 = repo
        .import_episode_file(
            &sample_episode_file(series.id, "S01E01.mkv", ep1_new, "BluRay-2160p", 5_000),
            &[(1, 1)],
            true,
        )
        .await
        .unwrap();
    assert!(up1.upgraded && up1.superseded_paths.is_empty());

    // Upgrading S01E02 orphans `pack_path` and returns it to unlink.
    let ep2_new = "/tv/Severance (2022)/Season 01/S01E02 BluRay-2160p.mkv";
    let up2 = repo
        .import_episode_file(
            &sample_episode_file(series.id, "S01E02.mkv", ep2_new, "BluRay-2160p", 5_200),
            &[(1, 2)],
            true,
        )
        .await
        .unwrap();
    assert_eq!(up2.superseded_paths, vec![pack_path.to_owned()]);
}

#[tokio::test]
async fn wanted_gates_claims_holds_failover_and_rss_7d_prune() {
    let (_dir, repo) = open_repo().await;
    let rf = repo
        .add_root_folder(CatalogMediaKind::Movie, "/movies")
        .await
        .unwrap();
    let movie = repo
        .insert_movie(&sample_new_movie(rf.id, 1))
        .await
        .unwrap();
    let job = repo
        .upsert_wanted_job(&UpsertWantedJob {
            target_key: WantedTargetKind::movie_key(movie.id),
            kind: WantedTargetKind::Movie,
            movie_id: Some(movie.id),
            series_id: None,
            season_number: None,
            episode_number: None,
            reason: WantedReason::Missing,
            state: WantedState::WaitingAirDate,
            eligible_at: Timestamp(1_000),
            next_search_at: Timestamp(2_000),
        })
        .await
        .unwrap();

    assert_eq!(repo.promote_due_gates(Timestamp(999)).await.unwrap(), 0);
    assert_eq!(repo.promote_due_gates(Timestamp(1_500)).await.unwrap(), 1);

    let claimed = repo.claim_due_searches(Timestamp(1_500), 10).await.unwrap();
    assert_eq!(claimed[0].state, WantedState::Searching);
    assert_eq!(claimed[0].attempts, 1);

    let held = repo
        .hold_wanted_job(job.id, r#"{"guid":"rel-1"}"#, Timestamp(5_000))
        .await
        .unwrap();
    assert_eq!(held.state, WantedState::Held);
    assert!(repo
        .due_held_jobs(Timestamp(4_999))
        .await
        .unwrap()
        .is_empty());
    assert_eq!(repo.due_held_jobs(Timestamp(5_000)).await.unwrap().len(), 1);

    repo.mark_wanted_grabbed(job.id, "acq-fail-1")
        .await
        .unwrap();
    let reset = repo
        .reset_wanted_by_acquisition_on_fail("acq-fail-1", "dead link", Timestamp(5_500))
        .await
        .unwrap();
    assert_eq!(reset[0].reason, WantedReason::RetryAfterFail);
    assert_eq!(reset[0].last_error.as_deref(), Some("dead link"));

    let day_ms = 86_400_000_i64;
    assert!(repo
        .mark_rss_seen("nyaa", "old", Timestamp(10 * day_ms))
        .await
        .unwrap());
    assert!(!repo
        .mark_rss_seen("nyaa", "old", Timestamp(10 * day_ms))
        .await
        .unwrap());
    assert!(repo
        .mark_rss_seen("nyaa", "fresh", Timestamp(18 * day_ms))
        .await
        .unwrap());
    assert_eq!(
        repo.prune_rss_seen_7d(Timestamp(20 * day_ms))
            .await
            .unwrap(),
        1
    );
    assert!(!repo.is_rss_seen("nyaa", "old").await.unwrap());
    assert!(repo.is_rss_seen("nyaa", "fresh").await.unwrap());
}

#[tokio::test]
async fn release_history_and_blocklist_matching_and_expiry() {
    let (_dir, repo) = open_repo().await;
    let rf = repo
        .add_root_folder(CatalogMediaKind::Movie, "/movies")
        .await
        .unwrap();
    let movie = repo
        .insert_movie(&sample_new_movie(rf.id, 1))
        .await
        .unwrap();

    let hist = repo
        .record_release_history(&NewReleaseHistory {
            kind: CatalogMediaKind::Movie,
            movie_id: Some(movie.id),
            series_id: None,
            season_number: None,
            episode_number: None,
            event_type: ReleaseHistoryEventType::Grabbed,
            release_title: "Mai.2024.2160p.WEB-DL.mkv".into(),
            quality_name: Some("WEB-DL-2160p".into()),
            score: Some(260),
            source_id: Some("fshare".into()),
            dedupe_key: Some("fshare:ABC123".into()),
            info_hash: Some("AABBCCDD11223344556677889900AABBCCDD1122".into()),
            acquisition_id: Some("acq-hist-1".into()),
            file_path: None,
            message: None,
        })
        .await
        .unwrap();
    assert_eq!(
        repo.release_history_for_acquisition("acq-hist-1")
            .await
            .unwrap()[0]
            .id,
        hist.id
    );

    repo.add_blocklist(&NewBlocklistEntry {
        kind: CatalogMediaKind::Movie,
        movie_id: Some(movie.id),
        series_id: None,
        release_title: "Fake.Mai.2024.exe".into(),
        quality_name: Some("BluRay-1080p".into()),
        dedupe_key: "torrent:deadbeef".into(),
        info_hash: Some("DEADBEEF00112233445566778899AABBCCDDEEFF".into()),
        reason: "executable payload detected".into(),
        expires_at: Some(Timestamp(10_000)),
    })
    .await
    .unwrap();
    assert!(repo
        .is_blocked(Some("torrent:deadbeef"), None, Timestamp(5_000))
        .await
        .unwrap());
    assert!(repo
        .is_blocked(
            None,
            Some("deadbeef00112233445566778899aabbccddeeff"),
            Timestamp(5_000)
        )
        .await
        .unwrap());
    assert!(!repo
        .is_blocked(Some("torrent:deadbeef"), None, Timestamp(10_000))
        .await
        .unwrap());

    // Release history survives movie deletion (`ON DELETE SET NULL`).
    repo.delete_movie(movie.id).await.unwrap();
    assert_eq!(
        repo.release_history_by_id(hist.id)
            .await
            .unwrap()
            .unwrap()
            .movie_id,
        None
    );
}

#[tokio::test]
async fn subtitles_vi_en_embedded_and_file_delete_cascade() {
    let (_dir, repo) = open_repo().await;
    let rf = repo
        .add_root_folder(CatalogMediaKind::Movie, "/movies")
        .await
        .unwrap();
    let movie = repo
        .insert_movie(&sample_new_movie(rf.id, 1))
        .await
        .unwrap();
    let imported = repo
        .import_movie_file(
            &sample_movie_file(
                movie.id,
                "Mai.mkv",
                "/movies/Mai (2024)/Mai.mkv",
                "WEB-DL-1080p",
                5_000,
            ),
            true,
        )
        .await
        .unwrap();
    repo.add_subtitle(&NewLibrarySubtitle {
        file_id: imported.file.id,
        language: "VI".into(),
        format: SubtitleFormat::Srt,
        path: Some("/movies/Mai (2024)/Mai.vi.srt".into()),
        provider: Some("subdl".into()),
        score: 95,
        hearing_impaired: false,
        forced: false,
    })
    .await
    .unwrap();
    repo.add_subtitle(&NewLibrarySubtitle {
        file_id: imported.file.id,
        language: "en".into(),
        format: SubtitleFormat::Embedded,
        path: None,
        provider: None,
        score: 100,
        hearing_impaired: true,
        forced: false,
    })
    .await
    .unwrap();
    let subs = repo.subtitles_for_movie(movie.id).await.unwrap();
    assert_eq!(subs.len(), 2);
    assert_eq!(subs[0].language, "en");
    assert_eq!(subs[1].language, "vi");

    repo.remove_file(imported.file.id).await.unwrap();
    assert!(repo
        .subtitles_for_file(imported.file.id)
        .await
        .unwrap()
        .is_empty());
}

#[tokio::test]
async fn collection_attach_existing_tmdb_members_is_additive_and_preserves_settings() {
    use flasharr_core::app::embedded_arr::{CatalogCollection, EmbeddedCatalogStore};
    let (_dir, repo) = open_repo().await;
    let root = repo
        .add_root_folder(CatalogMediaKind::Movie, "/movies")
        .await
        .unwrap();
    let profile = EmbeddedCatalogStore::list_quality_profiles(
        &repo,
        flasharr_core::ports::LibraryKind::Radarr,
    )
    .await
    .unwrap()[0]
        .id;
    let mut row = sample_new_movie(root.id, profile);
    row.monitored = false;
    let a = repo.insert_movie(&row).await.unwrap();
    row.tmdb_id = 11;
    row.imdb_id = None;
    row.title = "Same Collection Name".into();
    let outsider = repo.insert_movie(&row).await.unwrap();
    let collection = EmbeddedCatalogStore::upsert_collection_by_tmdb(
        &repo,
        &CatalogCollection {
            tmdb_id: 999,
            title: "Same Collection Name".into(),
            ..Default::default()
        },
        1,
    )
    .await
    .unwrap();
    let mut configured = collection.clone();
    configured.monitored = true;
    configured.root_folder_id = Some(root.id);
    configured.quality_profile_id = Some(profile);
    EmbeddedCatalogStore::update_collection(&repo, &configured, 1)
        .await
        .unwrap();
    let refreshed = EmbeddedCatalogStore::upsert_collection_by_tmdb(
        &repo,
        &CatalogCollection {
            tmdb_id: 999,
            title: "Updated Metadata Name".into(),
            monitored: false,
            root_folder_id: None,
            quality_profile_id: None,
            ..Default::default()
        },
        2,
    )
    .await
    .unwrap();
    assert!(refreshed.monitored);
    assert_eq!(refreshed.root_folder_id, Some(root.id));
    assert_eq!(refreshed.quality_profile_id, Some(profile));
    EmbeddedCatalogStore::attach_collection_movies(&repo, collection.id, &[a.tmdb_id, 22], 2)
        .await
        .unwrap();
    EmbeddedCatalogStore::attach_collection_movies(&repo, collection.id, &[22], 3)
        .await
        .unwrap();
    let after = EmbeddedCatalogStore::get_movie_by_tmdb(&repo, a.tmdb_id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(after.collection_id, Some(collection.id));
    assert!(!after.monitored);
    assert_eq!(after.root_folder_id, a.root_folder_id);
    assert_eq!(after.quality_profile_id, a.quality_profile_id);
    assert_eq!(
        EmbeddedCatalogStore::get_movie_by_tmdb(&repo, outsider.tmdb_id)
            .await
            .unwrap()
            .unwrap()
            .collection_id,
        None
    );
    assert!(EmbeddedCatalogStore::get_movie_by_tmdb(&repo, 22)
        .await
        .unwrap()
        .is_none());
    assert_eq!(
        EmbeddedCatalogStore::list_collections(&repo).await.unwrap()[0].movie_ids,
        vec![a.id]
    );
}

#[tokio::test]
async fn acquisition_collection_lookup_uses_external_ids_and_current_membership() {
    let (_dir, repo) = open_repo().await;
    let root = repo
        .add_root_folder(CatalogMediaKind::Movie, "/movies")
        .await
        .unwrap();
    let profile = repo
        .default_quality_profile(CatalogMediaKind::Movie)
        .await
        .unwrap()
        .unwrap();
    let movie = repo
        .insert_movie(&sample_new_movie(root.id, profile.id))
        .await
        .unwrap();
    assert!(repo
        .movie_collections_by_tmdb_ids(&[movie.tmdb_id])
        .await
        .unwrap()
        .is_empty());
    let collection = repo
        .upsert_collection(&UpsertCollection {
            tmdb_id: 974787,
            title: "Confirmed collection".into(),
            monitored: false,
            root_folder_id: None,
            quality_profile_id: None,
            overview: None,
            poster: None,
        })
        .await
        .unwrap();
    use flasharr_core::app::embedded_arr::EmbeddedCatalogStore;
    repo.attach_collection_movies(collection.id, &[movie.tmdb_id], 55)
        .await
        .unwrap();
    assert_ne!(collection.id, 974787);
    assert_eq!(
        repo.movie_collections_by_tmdb_ids(&[movie.tmdb_id, 123])
            .await
            .unwrap(),
        vec![(movie.tmdb_id, 974787, "Confirmed collection".into())]
    );
    assert!(repo
        .movie_collections_by_tmdb_ids(&[])
        .await
        .unwrap()
        .is_empty());
}
