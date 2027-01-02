//! End-to-end HTTP integration tests for Title Management endpoints:
//! - `GET /api/library/movies/:id` (`MovieDetailDto`: files, rename preview, history, blocklist, wanted)
//! - `GET /api/library/series/:id` (`SeriesDetailDto`: seasons, persisted episode monitoring, files, rename preview, history, blocklist)
//! - `POST /api/library/movies/:id/search` & `POST /api/library/series/:id/search` (embedded ID resolution bug fix)
//! - `POST /api/library/{movies|series}/import` with title-scoped `library_id`
//! - `PATCH /api/library/movies/:id` (`minimum_availability`, `move_files: false` vs `true`)
//! - `PATCH /api/library/series/:id` (`season_folder` toggle updating rename previews)
//! - Boundary & error paths (`400` non-numeric IDs, `404` unknown title/episode IDs, isolation between titles)

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::net::SocketAddr;

use axum::{
    body::{to_bytes, Body},
    extract::ConnectInfo,
    http::{header, Method, Request, StatusCode},
};
use flasharr_core::{
    app::embedded_arr::{
        CatalogBlocklistEntry, CatalogEpisode, CatalogHistoryEntry, CatalogMovie, CatalogSeason,
        CatalogSeries, EmbeddedCatalogStore, HistoryEventType,
    },
    ports::LibraryKind,
};
use flasharr_server::{bootstrap::wiring::build, config::ServerConfig};
use flasharr_store::{SqliteEmbeddedLibraryRepo, Store};
use serde_json::{json, Value};
use tower::ServiceExt;

struct TestApp {
    dir: tempfile::TempDir,
    router: axum::Router,
    cookie: String,
    repo: SqliteEmbeddedLibraryRepo,
}

impl TestApp {
    async fn boot() -> Self {
        let dir = tempfile::tempdir().unwrap();
        for sub in ["downloads", "movies", "movies-alt", "tv", "staging"] {
            std::fs::create_dir_all(dir.path().join(sub)).unwrap();
        }
        let cfg = ServerConfig {
            port: 0,
            bt_listen_port: None,
            data_dir: dir.path().to_path_buf(),
            static_dir: dir.path().join("static"),
            cors_origins: Vec::new(),
            trusted_proxies: Vec::new(),
            cookie_secure: false,
            proxy_auth: Default::default(),
        };
        let app = build(&cfg).await.unwrap();
        let router = app.router;

        let setup_req = Request::builder()
            .method(Method::POST)
            .uri("/api/setup")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                json!({ "username": "admin", "password": "CorrectHorseBatteryStaple99!" })
                    .to_string(),
            ))
            .unwrap();
        let mut setup_req = setup_req;
        let peer: SocketAddr = "127.0.0.1:41000".parse().unwrap();
        setup_req.extensions_mut().insert(ConnectInfo(peer));
        let setup_resp = router.clone().oneshot(setup_req).await.unwrap();
        assert_eq!(setup_resp.status(), StatusCode::OK);
        let cookie = setup_resp
            .headers()
            .get(header::SET_COOKIE)
            .unwrap()
            .to_str()
            .unwrap()
            .split(';')
            .next()
            .unwrap()
            .to_owned();

        let store = Store::open(dir.path()).await.unwrap();
        let repo = SqliteEmbeddedLibraryRepo::new(store);

        let app = Self {
            dir,
            router,
            cookie,
            repo,
        };

        // Register Movie + TV root folders via HTTP API
        let movies_dir = app.dir.path().join("movies").to_string_lossy().into_owned();
        let tv_dir = app.dir.path().join("tv").to_string_lossy().into_owned();
        let (st_m, _) = app
            .call(
                Method::POST,
                "/api/arr/config/root-folders?library=radarr",
                Some(json!({ "path": movies_dir })),
            )
            .await;
        assert_eq!(st_m, StatusCode::OK);
        let (st_s, _) = app
            .call(
                Method::POST,
                "/api/arr/config/root-folders?library=sonarr",
                Some(json!({ "path": tv_dir })),
            )
            .await;
        assert_eq!(st_s, StatusCode::OK);

        app
    }

    async fn call(&self, method: Method, uri: &str, body: Option<Value>) -> (StatusCode, Value) {
        let payload = body.map_or_else(Body::empty, |v| Body::from(v.to_string()));
        let mut req = Request::builder()
            .method(method)
            .uri(uri)
            .header(header::COOKIE, &self.cookie)
            .header(header::CONTENT_TYPE, "application/json")
            .body(payload)
            .unwrap();
        let peer: SocketAddr = "127.0.0.1:41000".parse().unwrap();
        req.extensions_mut().insert(ConnectInfo(peer));
        let resp = self.router.clone().oneshot(req).await.unwrap();
        let status = resp.status();
        let bytes = to_bytes(resp.into_body(), 1024 * 1024).await.unwrap();
        let parsed = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        (status, parsed)
    }
}

#[tokio::test]
async fn movie_title_detail_manual_import_rename_search_and_patch_controls() {
    let app = TestApp::boot().await;
    let catalog: &dyn EmbeddedCatalogStore = &app.repo;
    let now = 1_750_000_000_000i64;

    let roots = catalog
        .list_root_folders(LibraryKind::Radarr)
        .await
        .unwrap();
    let profiles = catalog
        .list_quality_profiles(LibraryKind::Radarr)
        .await
        .unwrap();
    let root_id = roots[0].id;
    let profile_id = profiles[0].id;

    let movie_folder = app.dir.path().join("movies/Inception (2010)");
    std::fs::create_dir_all(&movie_folder).unwrap();

    // Seed two movies to verify strict per-title isolation on files/history/blocklist
    let m1 = catalog
        .save_movie(
            &CatalogMovie {
                id: 0,
                tmdb_id: 27205,
                imdb_id: Some("tt1375666".into()),
                title: "Inception".into(),
                title_folded: "inception".into(),
                year: Some(2010),
                status: "released".into(),
                minimum_availability: "released".into(),
                overview: Some("Dream heist thriller.".into()),
                root_folder_id: root_id,
                folder_path: movie_folder.to_string_lossy().into_owned(),
                quality_profile_id: profile_id,
                monitored: true,
                ..CatalogMovie::default()
            },
            now,
        )
        .await
        .unwrap();

    let m2 = catalog
        .save_movie(
            &CatalogMovie {
                id: 0,
                tmdb_id: 603,
                title: "The Matrix".into(),
                title_folded: "the matrix".into(),
                year: Some(1999),
                status: "released".into(),
                minimum_availability: "released".into(),
                root_folder_id: root_id,
                folder_path: app
                    .dir
                    .path()
                    .join("movies/The Matrix (1999)")
                    .to_string_lossy()
                    .into_owned(),
                quality_profile_id: profile_id,
                monitored: true,
                ..CatalogMovie::default()
            },
            now,
        )
        .await
        .unwrap();

    // Record history & blocklist on BOTH movies
    catalog
        .append_history(
            &CatalogHistoryEntry {
                id: 0,
                kind: LibraryKind::Radarr,
                movie_id: Some(m1.id),
                series_id: None,
                season_number: None,
                episode_number: None,
                event_type: HistoryEventType::Grabbed,
                release_title: "Inception.2010.2160p.WEB-DL.DV.HEVC.mkv".into(),
                quality_name: Some("WEB-DL-2160p".into()),
                score: Some(245),
                source_id: None,
                dedupe_key: None,
                info_hash: None,
                acquisition_id: None,
                file_path: None,
                message: None,
                created_at: now,
            },
            now,
        )
        .await
        .unwrap();
    catalog
        .append_history(
            &CatalogHistoryEntry {
                id: 0,
                kind: LibraryKind::Radarr,
                movie_id: Some(m2.id),
                series_id: None,
                season_number: None,
                episode_number: None,
                event_type: HistoryEventType::Grabbed,
                release_title: "The.Matrix.1999.1080p.BluRay.mkv".into(),
                quality_name: Some("BluRay-1080p".into()),
                score: Some(150),
                source_id: None,
                dedupe_key: None,
                info_hash: None,
                acquisition_id: None,
                file_path: None,
                message: None,
                created_at: now,
            },
            now,
        )
        .await
        .unwrap();
    catalog
        .add_blocklist(
            &CatalogBlocklistEntry {
                id: 0,
                kind: LibraryKind::Radarr,
                movie_id: Some(m1.id),
                series_id: None,
                release_title: "Inception.2010.CAM.XviD".into(),
                quality_name: Some("CAM".into()),
                dedupe_key: "cam-1".into(),
                info_hash: None,
                reason: "Quality CAM blocked".into(),
                expires_at: None,
                created_at: now,
            },
            now,
        )
        .await
        .unwrap();

    // 1. Empty-file movie detail returns 200 with isolated history & blocklist
    let (status, detail) = app
        .call(Method::GET, &format!("/api/library/movies/{}", m1.id), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(detail["movie"]["title"], "Inception");
    assert_eq!(detail["files"].as_array().unwrap().len(), 0);
    assert_eq!(detail["history"].as_array().unwrap().len(), 1);
    assert_eq!(
        detail["history"][0]["release_title"],
        "Inception.2010.2160p.WEB-DL.DV.HEVC.mkv"
    );
    assert_eq!(detail["blocklist"].as_array().unwrap().len(), 1);

    // 2. Title-scoped Manual Import (`library_id`) links an unrecognizably-named file to Inception
    let raw_staging = app.dir.path().join("staging/unlabeled_vip_rip_2160p.mkv");
    std::fs::write(&raw_staging, b"fake-mkv-payload-bytes").unwrap();

    let (imp_status, imported) = app
        .call(
            Method::POST,
            "/api/library/movies/import",
            Some(json!({
                "folder": null,
                "files": [raw_staging.to_string_lossy()],
                "upgrade": true,
                "library_id": m1.id
            })),
        )
        .await;
    assert_eq!(imp_status, StatusCode::OK, "import response: {imported}");
    assert_eq!(imported.as_array().unwrap().len(), 1);

    // Re-fetch movie detail: file is now registered and organized
    let (st2, detail2) = app
        .call(Method::GET, &format!("/api/library/movies/{}", m1.id), None)
        .await;
    assert_eq!(st2, StatusCode::OK);
    assert_eq!(detail2["files"].as_array().unwrap().len(), 1);
    assert!(detail2["files"][0]["id"].as_i64().unwrap() > 0);
    assert_eq!(detail2["files"][0]["needs_rename"], false);

    // Simulate an unorganized relative filename on disk to verify Rename Preview + POST /:id/rename
    let file_id = detail2["files"][0]["id"].as_i64().unwrap();
    let messy_abs = movie_folder.join("Inception.2010.RAW.mkv");
    std::fs::rename(
        detail2["files"][0]["absolute_path"].as_str().unwrap(),
        &messy_abs,
    )
    .unwrap();
    catalog
        .update_file_path(
            file_id,
            "Inception.2010.RAW.mkv",
            &messy_abs.to_string_lossy(),
        )
        .await
        .unwrap();

    let (_, messy_detail) = app
        .call(Method::GET, &format!("/api/library/movies/{}", m1.id), None)
        .await;
    assert_eq!(messy_detail["files"][0]["needs_rename"], true);
    assert_eq!(
        messy_detail["files"][0]["expected_relative_path"],
        "Inception (2010).mkv"
    );

    let (ren_st, _) = app
        .call(
            Method::POST,
            &format!("/api/library/movies/{}/rename", m1.id),
            None,
        )
        .await;
    assert_eq!(ren_st, StatusCode::OK);

    let (_, clean_detail) = app
        .call(Method::GET, &format!("/api/library/movies/{}", m1.id), None)
        .await;
    assert_eq!(clean_detail["files"][0]["needs_rename"], false);
    assert_eq!(
        clean_detail["files"][0]["relative_path"],
        "Inception (2010).mkv"
    );

    // 3. Bug Fix Verification: POST /api/library/movies/:id/search resolves TMDB ID from catalog
    let (search_st, ticket) = app
        .call(
            Method::POST,
            &format!("/api/library/movies/{}/search", m1.id),
            Some(json!({ "target": "title", "season": null, "episode": null })),
        )
        .await;
    assert_eq!(search_st, StatusCode::OK, "movie search failed: {ticket}");
    assert!(!ticket["id"].as_str().unwrap_or("").is_empty());

    // 4. PATCH minimum_availability & move_files: false vs true
    let alt_movies_dir = app
        .dir
        .path()
        .join("movies-alt")
        .to_string_lossy()
        .into_owned();
    let (_, alt_rf) = app
        .call(
            Method::POST,
            "/api/arr/config/root-folders?library=radarr",
            Some(json!({ "path": alt_movies_dir })),
        )
        .await;
    let alt_rf_id = alt_rf["id"].as_i64().unwrap();
    let old_file_path = clean_detail["files"][0]["absolute_path"]
        .as_str()
        .unwrap()
        .to_owned();

    let (patch_st, _) = app
        .call(
            Method::PATCH,
            &format!("/api/library/movies/{}", m1.id),
            Some(json!({
                "monitored": null,
                "quality_profile_id": null,
                "tags": ["sci-fi", "nolan"],
                "root_folder_id": alt_rf_id,
                "move_files": false,
                "minimum_availability": "in_cinemas"
            })),
        )
        .await;
    assert_eq!(patch_st, StatusCode::OK);
    // File stays at old path when move_files is false
    assert!(std::path::Path::new(&old_file_path).exists());

    let (_, after_patch) = app
        .call(Method::GET, &format!("/api/library/movies/{}", m1.id), None)
        .await;
    assert_eq!(after_patch["minimum_availability"], "in_cinemas");
    assert_eq!(after_patch["root_folder_id"], alt_rf_id);

    // 5. Boundary & error paths (`CoreError::invalid` -> 422 UNPROCESSABLE_ENTITY)
    let (bad_id_st, bad_id_body) = app
        .call(Method::GET, "/api/library/movies/not-a-num", None)
        .await;
    assert_eq!(bad_id_st, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(bad_id_body["error"]["code"], "invalid");
    let (bad_series_id_st, _) = app
        .call(Method::GET, "/api/library/series/not-a-num", None)
        .await;
    assert_eq!(bad_series_id_st, StatusCode::UNPROCESSABLE_ENTITY);
    let (missing_st, _) = app
        .call(Method::GET, "/api/library/movies/999999", None)
        .await;
    assert_eq!(missing_st, StatusCode::NOT_FOUND);
    let (missing_search_st, _) = app
        .call(
            Method::POST,
            "/api/library/movies/999999/search",
            Some(json!({ "target": "title", "season": null, "episode": null })),
        )
        .await;
    assert_eq!(missing_search_st, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn series_list_coverage_excludes_specials_and_only_unowned_future_episodes() {
    let app = TestApp::boot().await;
    let catalog: &dyn EmbeddedCatalogStore = &app.repo;
    let roots = catalog
        .list_root_folders(LibraryKind::Sonarr)
        .await
        .unwrap();
    let profiles = catalog
        .list_quality_profiles(LibraryKind::Sonarr)
        .await
        .unwrap();
    let episode = |season_number, episode_number, air_date_ms, has_file| CatalogEpisode {
        season_number,
        episode_number,
        air_date_ms,
        has_file,
        ..Default::default()
    };
    let past = Some(1);
    let future = Some(i64::MAX);
    catalog
        .insert_series(
            &CatalogSeries {
                tvdb_id: 1,
                title: "Coverage".into(),
                root_folder_id: roots[0].id,
                quality_profile_id: profiles[0].id,
                ..Default::default()
            },
            &[],
            &[
                episode(0, 1, past, true),
                episode(1, 1, past, true),
                episode(1, 2, past, false),
                episode(1, 3, None, false),
                episode(2, 1, future, true),
                episode(2, 2, future, false),
                episode(2, 3, future, false),
            ],
            1,
        )
        .await
        .unwrap();

    let (status, list) = app.call(Method::GET, "/api/library/series", None).await;
    assert_eq!(status, StatusCode::OK);
    let item = &list["items"][0];
    assert_eq!(item["coverage_episode_count"], 4);
    assert_eq!(item["coverage_file_count"], 2);
    assert_eq!(item["total_episode_count"], 7);
    assert_eq!(item["episode_file_count"], 3);
    assert_eq!(item["has_file"], true);
}

#[tokio::test]
async fn series_title_detail_persisted_monitoring_season_folders_import_and_search() {
    let app = TestApp::boot().await;
    let catalog: &dyn EmbeddedCatalogStore = &app.repo;
    let now = 1_750_000_000_000i64;

    let roots = catalog
        .list_root_folders(LibraryKind::Sonarr)
        .await
        .unwrap();
    let profiles = catalog
        .list_quality_profiles(LibraryKind::Sonarr)
        .await
        .unwrap();
    let series_folder = app.dir.path().join("tv/Severance (2022)");
    std::fs::create_dir_all(&series_folder).unwrap();

    let series = catalog
        .insert_series(
            &CatalogSeries {
                id: 0,
                tvdb_id: 371980,
                tmdb_id: Some(95396),
                title: "Severance".into(),
                title_folded: "severance".into(),
                year: Some(2022),
                series_type: "standard".into(),
                status: "continuing".into(),
                network: Some("Apple TV+".into()),
                overview: Some("Macrodata Refinement.".into()),
                root_folder_id: roots[0].id,
                folder_path: series_folder.to_string_lossy().into_owned(),
                season_folder: true,
                quality_profile_id: profiles[0].id,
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
            &[
                CatalogEpisode {
                    id: 0,
                    series_id: 0,
                    season_number: 1,
                    episode_number: 1,
                    title: "Good News About Hell".into(),
                    monitored: true,
                    ..CatalogEpisode::default()
                },
                CatalogEpisode {
                    id: 0,
                    series_id: 0,
                    season_number: 1,
                    episode_number: 2,
                    title: "Half Loop".into(),
                    monitored: false,
                    ..CatalogEpisode::default()
                },
            ],
            now,
        )
        .await
        .unwrap();

    // Import an episode file via title-scoped manual import (`library_id`)
    let staging_ep = app.dir.path().join("staging/mystery_pack_S01E01_2160p.mkv");
    std::fs::write(&staging_ep, b"fake-episode-bytes").unwrap();
    let (imp_st, imp_res) = app
        .call(
            Method::POST,
            "/api/library/series/import",
            Some(json!({
                "folder": null,
                "files": [staging_ep.to_string_lossy()],
                "upgrade": true,
                "library_id": series.id
            })),
        )
        .await;
    assert_eq!(imp_st, StatusCode::OK, "series import: {imp_res}");
    assert_eq!(imp_res.as_array().unwrap().len(), 1);

    // Fetch enriched SeriesDetailDto
    let (det_st, detail) = app
        .call(
            Method::GET,
            &format!("/api/library/series/{}", series.id),
            None,
        )
        .await;
    assert_eq!(det_st, StatusCode::OK);
    assert_eq!(detail["network"], "Apple TV+");
    assert_eq!(detail["season_folder"], true);
    assert_eq!(detail["seasons"][0]["season_number"], 1);
    assert_eq!(detail["seasons"][0]["monitored"], true);
    assert_eq!(detail["seasons"][0]["episode_file_count"], 1);
    assert_eq!(detail["episodes"][0]["monitored"], true);
    assert_eq!(detail["episodes"][1]["monitored"], false);
    assert_eq!(detail["files"].as_array().unwrap().len(), 1);
    assert_eq!(detail["files"][0]["needs_rename"], false);

    // Flip season_folder to false via PATCH -> file now reports needs_rename to flat root!
    let (patch_st, _) = app
        .call(
            Method::PATCH,
            &format!("/api/library/series/{}", series.id),
            Some(json!({
                "monitored": null,
                "quality_profile_id": null,
                "tags": null,
                "root_folder_id": null,
                "move_files": null,
                "season_folder": false
            })),
        )
        .await;
    assert_eq!(patch_st, StatusCode::OK);

    let (_, flat_detail) = app
        .call(
            Method::GET,
            &format!("/api/library/series/{}", series.id),
            None,
        )
        .await;
    assert_eq!(flat_detail["season_folder"], false);
    assert_eq!(flat_detail["files"][0]["needs_rename"], true);
    assert_eq!(
        flat_detail["files"][0]["expected_relative_path"],
        "Severance (2022) - S01E01.mkv"
    );

    // Bug Fix Verification: series, season, and episode search all resolve TVDB ID cleanly
    for payload in [
        json!({ "target": "title", "season": null, "episode": null }),
        json!({ "target": "season", "season": 1, "episode": null }),
        json!({ "target": "episode", "season": 1, "episode": 1 }),
    ] {
        let (s_st, s_body) = app
            .call(
                Method::POST,
                &format!("/api/library/series/{}/search", series.id),
                Some(payload.clone()),
            )
            .await;
        assert_eq!(s_st, StatusCode::OK, "search {payload}: {s_body}");
    }

    // Non-existent episode returns 404
    let (bad_ep_st, _) = app
        .call(
            Method::POST,
            &format!("/api/library/series/{}/search", series.id),
            Some(json!({ "target": "episode", "season": 1, "episode": 99 })),
        )
        .await;
    assert_eq!(bad_ep_st, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn refresh_rescans_disk_rename_never_clobbers_and_series_profile_recomputes_cutoff() {
    let app = TestApp::boot().await;
    let catalog: &dyn EmbeddedCatalogStore = &app.repo;
    let now = 1_750_000_000_000i64;

    let movie_roots = catalog
        .list_root_folders(LibraryKind::Radarr)
        .await
        .unwrap();
    let series_roots = catalog
        .list_root_folders(LibraryKind::Sonarr)
        .await
        .unwrap();
    let profiles = catalog
        .list_quality_profiles(LibraryKind::Sonarr)
        .await
        .unwrap();
    let p_1080 = profiles
        .iter()
        .find(|p| p.cutoff_quality.contains("1080"))
        .unwrap();
    let p_4k = profiles
        .iter()
        .find(|p| p.cutoff_quality.contains("2160"))
        .unwrap();

    // 1. Movie disk rescan via POST /api/library/movies/:id/refresh (adopt + prune + synthetic ID)
    let dune_folder = app.dir.path().join("movies/Dune (2021)");
    std::fs::create_dir_all(&dune_folder).unwrap();
    let dune = catalog
        .save_movie(
            &CatalogMovie {
                id: 0,
                tmdb_id: 1_955_000_111, // synthetic disk-scan ID
                title: "Dune".into(),
                title_folded: "dune".into(),
                year: Some(2021),
                status: "released".into(),
                minimum_availability: "released".into(),
                root_folder_id: movie_roots[0].id,
                folder_path: dune_folder.to_string_lossy().into_owned(),
                quality_profile_id: p_1080.id,
                monitored: true,
                ..CatalogMovie::default()
            },
            now,
        )
        .await
        .unwrap();

    // Drop an untracked file directly into the movie folder on disk, then call POST /:id/refresh
    let dropped_movie = dune_folder.join("Dune.2021.1080p.WEB-DL.mkv");
    std::fs::write(&dropped_movie, b"dropped-dune-video-bytes").unwrap();
    let (ref_st, _) = app
        .call(
            Method::POST,
            &format!("/api/library/movies/{}/refresh", dune.id),
            None,
        )
        .await;
    assert_eq!(ref_st, StatusCode::OK);

    let (_, dune_after_adopt) = app
        .call(
            Method::GET,
            &format!("/api/library/movies/{}", dune.id),
            None,
        )
        .await;
    assert_eq!(dune_after_adopt["movie"]["has_file"], true);
    assert_eq!(dune_after_adopt["files"].as_array().unwrap().len(), 1);

    // Rename collision guard: place a separate file at canonical "Dune (2021).mkv" and ensure
    // POST /:id/rename NEVER deletes it on disk!
    let existing_canonical = dune_folder.join("Dune (2021).mkv");
    std::fs::write(&existing_canonical, b"important-canonical-edition").unwrap();
    let (collision_st, collision_body) = app
        .call(
            Method::POST,
            &format!("/api/library/movies/{}/rename", dune.id),
            None,
        )
        .await;
    assert_eq!(
        collision_st,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{collision_body}"
    );
    assert_eq!(
        std::fs::read(&existing_canonical).unwrap(),
        b"important-canonical-edition"
    );
    assert!(dropped_movie.exists());
    std::fs::remove_file(&existing_canonical).unwrap();

    // Delete the tracked file externally on disk, then call POST /:id/refresh -> pruned cleanly!
    std::fs::remove_file(&dropped_movie).unwrap();
    let (ref_st2, _) = app
        .call(
            Method::POST,
            &format!("/api/library/movies/{}/refresh", dune.id),
            None,
        )
        .await;
    assert_eq!(ref_st2, StatusCode::OK);
    let (_, dune_after_prune) = app
        .call(
            Method::GET,
            &format!("/api/library/movies/{}", dune.id),
            None,
        )
        .await;
    assert_eq!(dune_after_prune["movie"]["has_file"], false);
    assert_eq!(dune_after_prune["files"].as_array().unwrap().len(), 0);

    // Search on synthetic-ID movie succeeds cleanly
    let (dune_search_st, _) = app
        .call(
            Method::POST,
            &format!("/api/library/movies/{}/search", dune.id),
            Some(json!({ "target": "title", "season": null, "episode": null })),
        )
        .await;
    assert_eq!(dune_search_st, StatusCode::OK);

    // 2. Series Quality Profile PATCH recomputes episode cutoff_met + queues CutoffUnmet wanted job,
    //    and POST /api/library/series/:id/refresh adopts/prunes on-disk episode files!
    let andor_folder = app.dir.path().join("tv/Andor (2022)");
    std::fs::create_dir_all(andor_folder.join("Season 1")).unwrap();
    let andor = catalog
        .insert_series(
            &CatalogSeries {
                id: 0,
                tvdb_id: 1_966_000_222, // synthetic disk-scan TVDB ID
                tmdb_id: None,
                title: "Andor".into(),
                title_folded: "andor".into(),
                year: Some(2022),
                series_type: "standard".into(),
                status: "continuing".into(),
                root_folder_id: series_roots[0].id,
                folder_path: andor_folder.to_string_lossy().into_owned(),
                season_folder: true,
                quality_profile_id: p_1080.id,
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
                id: 0,
                series_id: 0,
                season_number: 1,
                episode_number: 1,
                title: "Kassa".into(),
                monitored: true,
                ..CatalogEpisode::default()
            }],
            now,
        )
        .await
        .unwrap();

    // Drop a 1080p BluRay episode (meets Standard 1080p cutoff `BluRay-1080p`) into Season 1 on disk
    // and rescan via POST /:id/refresh
    let dropped_ep = andor_folder.join("Season 1/Andor.S01E01.1080p.BluRay.mkv");
    std::fs::write(&dropped_ep, b"andor-1080p-bytes").unwrap();
    let (s_ref_st, _) = app
        .call(
            Method::POST,
            &format!("/api/library/series/{}/refresh", andor.id),
            None,
        )
        .await;
    assert_eq!(s_ref_st, StatusCode::OK);

    let (_, andor_1080) = app
        .call(
            Method::GET,
            &format!("/api/library/series/{}", andor.id),
            None,
        )
        .await;
    assert_eq!(andor_1080["episodes"][0]["has_file"], true);
    assert_eq!(andor_1080["episodes"][0]["cutoff_met"], true);
    assert_eq!(andor_1080["wanted"].as_array().unwrap().len(), 0);

    // Switch Andor's Quality Profile from 1080p -> 4K UHD: cutoff_met must flip to false
    // and wanted must gain a `cutoff_unmet` upgrade job!
    let (qp_patch_st, _) = app
        .call(
            Method::PATCH,
            &format!("/api/library/series/{}", andor.id),
            Some(json!({
                "monitored": null,
                "quality_profile_id": p_4k.id,
                "tags": null,
                "root_folder_id": null,
                "move_files": null
            })),
        )
        .await;
    assert_eq!(qp_patch_st, StatusCode::OK);

    let (_, andor_4k) = app
        .call(
            Method::GET,
            &format!("/api/library/series/{}", andor.id),
            None,
        )
        .await;
    assert_eq!(andor_4k["episodes"][0]["cutoff_met"], false);
    assert_eq!(andor_4k["wanted"].as_array().unwrap().len(), 1);
    assert_eq!(andor_4k["wanted"][0]["reason"], "cutoff_unmet");
}

/// Regression: `GET /api/library/{movies|series}/:id` must be routed even
/// when the id is unknown (404, never 405 Method Not Allowed), and the
/// `Allow` set of the item path must contain GET next to PATCH/DELETE.
#[tokio::test]
async fn title_detail_get_is_routed_and_never_405() {
    let app = TestApp::boot().await;
    for kind in ["movies", "series"] {
        let uri = format!("/api/library/{kind}/1");
        let (status, _) = app.call(Method::GET, &uri, None).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "GET {uri}");
        let (status, _) = app.call(Method::PUT, &uri, None).await;
        assert_eq!(status, StatusCode::METHOD_NOT_ALLOWED, "PUT {uri}");
    }
}

#[tokio::test]
async fn delete_series_removes_catalog_immediately_and_cleans_files_in_background() {
    let app = TestApp::boot().await;
    let catalog: &dyn EmbeddedCatalogStore = &app.repo;
    let now = 1_000i64;
    let tv_rf = catalog.list_root_folders(LibraryKind::Sonarr).await.unwrap()[0].id;
    let show_dir = app.dir.path().join("tv").join("Async Delete Show (2025)");
    let s1_dir = show_dir.join("Season 1");
    std::fs::create_dir_all(&s1_dir).unwrap();
    let ep1 = s1_dir.join("Async.Delete.Show.S01E01.1080p.BluRay.mkv");
    let ep2 = s1_dir.join("Async.Delete.Show.S01E02.1080p.BluRay.mkv");
    std::fs::write(&ep1, b"ep1").unwrap();
    std::fs::write(&ep2, b"ep2").unwrap();

    let series = catalog
        .insert_series(
            &CatalogSeries {
                id: 0,
                tvdb_id: 991_122,
                tmdb_id: Some(771_122),
                title: "Async Delete Show".to_owned(),
                title_folded: "async delete show".to_owned(),
                year: Some(2025),
                series_type: "standard".to_owned(),
                status: "continuing".to_owned(),
                root_folder_id: tv_rf,
                folder_path: show_dir.to_string_lossy().into_owned(),
                season_folder: true,
                quality_profile_id: 1,
                monitored: false,
                ..CatalogSeries::default()
            },
            &[CatalogSeason {
                series_id: 0,
                season_number: 1,
                monitored: false,
                poster: None,
                overview: None,
            }],
            &[
                CatalogEpisode {
                    id: 0,
                    series_id: 0,
                    season_number: 1,
                    episode_number: 1,
                    title: "Ep 1".to_owned(),
                    monitored: false,
                    ..CatalogEpisode::default()
                },
                CatalogEpisode {
                    id: 0,
                    series_id: 0,
                    season_number: 1,
                    episode_number: 2,
                    title: "Ep 2".to_owned(),
                    monitored: false,
                    ..CatalogEpisode::default()
                },
            ],
            now,
        )
        .await
        .unwrap();

    // Adopt the two episode files into library_files via the refresh route.
    let (ref_st, _) = app
        .call(
            Method::POST,
            &format!("/api/library/series/{}/refresh", series.id),
            None,
        )
        .await;
    assert_eq!(ref_st, StatusCode::OK);

    let (status, body) = app
        .call(
            Method::DELETE,
            &format!(
                "/api/library/series/{}?delete_files=true&add_import_list_exclusion=false",
                series.id
            ),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["files_removed"], 2);

    // Catalog row is removed synchronously before disk unlink finishes.
    let (get_st, _) = app
        .call(
            Method::GET,
            &format!("/api/library/series/{}", series.id),
            None,
        )
        .await;
    assert_eq!(get_st, StatusCode::NOT_FOUND);

    // Background worker removes both episode files from disk.
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(2);
    while (ep1.exists() || ep2.exists()) && tokio::time::Instant::now() < deadline {
        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    }
    assert!(!ep1.exists(), "ep1 should be deleted in background");
    assert!(!ep2.exists(), "ep2 should be deleted in background");
}

#[tokio::test]
async fn bazarr_reads_embedded_catalog_with_a_revocable_read_only_key() {
    use flasharr_core::app::embedded_arr::{CatalogFile, CatalogMediaKind};

    const SONARR: &str = "/api/arr/sonarr/api/v3";
    const RADARR: &str = "/api/arr/radarr/api/v3";
    const KEY_ROUTE: &str = "/api/arr/bazarr/key";
    let app = TestApp::boot().await;
    let (status, key) = app.call(Method::POST, KEY_ROUTE, None).await;
    assert_eq!(status, StatusCode::OK);
    let key = key["api_key"].as_str().unwrap();
    let get = |path: String, auth: &'static str| {
        let router = app.router.clone();
        let mut request = Request::builder().uri(match auth {
            "query" => format!(
                "{path}{}apikey={key}",
                if path.contains('?') { '&' } else { '?' }
            ),
            _ => path,
        });
        if auth == "header" {
            request = request.header("X-Api-Key", key);
        }
        async move {
            let response = router
                .oneshot(request.body(Body::empty()).unwrap())
                .await
                .unwrap();
            let status = response.status();
            let bytes = to_bytes(response.into_body(), 1024 * 1024).await.unwrap();
            (status, serde_json::from_slice::<Value>(&bytes).unwrap())
        }
    };
    let series_path = format!("{SONARR}/series/");
    assert_eq!(
        get(series_path.clone(), "none").await.0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        get(format!("{series_path}?apikey=invalid"), "none").await.0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        get("/api/library/series".into(), "header").await.0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        get("/api/auth/me".into(), "query").await.0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        get("/api/arr/sonarr/api/system/status".into(), "query")
            .await
            .1["version"],
        "4.0.9.2421"
    );
    assert_eq!(
        get(format!("{RADARR}/system/status"), "header").await.1["flasharrVersion"],
        "3.0.0"
    );
    assert_eq!(
        get(format!("{SONARR}/episode"), "query").await.0,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        get(format!("{SONARR}/episode?seriesId=999999"), "query")
            .await
            .0,
        StatusCode::NOT_FOUND
    );

    let repo: &dyn EmbeddedCatalogStore = &app.repo;
    let now = 1_750_000_000_000;
    let root = repo
        .list_root_folders(LibraryKind::Sonarr)
        .await
        .unwrap()
        .remove(0);
    let root_movies = repo
        .list_root_folders(LibraryKind::Radarr)
        .await
        .unwrap()
        .remove(0);
    let profile = repo
        .list_quality_profiles(LibraryKind::Sonarr)
        .await
        .unwrap()
        .remove(0);
    let movie_profile = repo
        .list_quality_profiles(LibraryKind::Radarr)
        .await
        .unwrap()
        .remove(0);
    let tag = repo.ensure_tag("subsource", now).await.unwrap();
    let series = repo
        .insert_series(
            &CatalogSeries {
                tvdb_id: 473971,
                tmdb_id: Some(294484),
                imdb_id: Some("tt37626996".into()),
                title: "Us In Wonderland".into(),
                title_folded: "us in wonderland".into(),
                year: Some(2026),
                root_folder_id: root.id,
                folder_path: format!("{}/Us In Wonderland (2026)", root.path),
                quality_profile_id: profile.id,
                tags: vec![tag.label.clone()],
                ..CatalogSeries::default()
            },
            &[],
            &(1..=3)
                .map(|episode_number| CatalogEpisode {
                    season_number: 1,
                    episode_number,
                    title: format!("Episode {episode_number}"),
                    ..CatalogEpisode::default()
                })
                .collect::<Vec<_>>(),
            now,
        )
        .await
        .unwrap();
    let video = CatalogFile {
        kind: CatalogMediaKind::Episode,
        absolute_path: format!(
            "{}/Season 1/Us In Wonderland (2026) - S01E01-E02.mkv",
            series.folder_path
        ),
        relative_path: "Season 1/Us In Wonderland (2026) - S01E01-E02.mkv".into(),
        size_bytes: 500_000_000,
        quality_name: "WEB-DL-1080p".into(),
        resolution: Some("1080p".into()),
        probed_json: "{}".into(),
        ..CatalogFile::default()
    };
    let stored = repo
        .register_episode_file(series.id, &[(1, 1), (1, 2)], &video, true, now)
        .await
        .unwrap()
        .stored;
    let movie = repo
        .save_movie(
            &CatalogMovie {
                tmdb_id: 27205,
                title: "Inception".into(),
                year: Some(2010),
                root_folder_id: root_movies.id,
                folder_path: format!("{}/Inception (2010)", root_movies.path),
                quality_profile_id: movie_profile.id,
                ..CatalogMovie::default()
            },
            now,
        )
        .await
        .unwrap();
    let movie_video = CatalogFile {
        kind: CatalogMediaKind::Movie,
        absolute_path: format!("{}/Inception (2010).mkv", movie.folder_path),
        relative_path: "Inception (2010).mkv".into(),
        ..video
    };
    let film = repo
        .register_movie_file(movie.id, &movie_video, true, now)
        .await
        .unwrap()
        .stored;

    let (status, series_list) = get(series_path.clone(), "query").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(series_list[0]["id"], series.id);
    assert_eq!(series_list[0]["tvdbId"], 473971);
    assert_eq!(series_list[0]["imdbId"], "tt37626996");
    assert_eq!(series_list[0]["monitored"], false);
    assert_eq!(series_list[0]["tags"], json!([tag.id]));
    assert_eq!(
        get(format!("{SONARR}/tag"), "query").await.1[0]["label"],
        "subsource"
    );
    assert_eq!(
        get(format!("{RADARR}/rootfolder"), "query").await.1[0]["path"],
        root_movies.path
    );

    let episodes_path = format!(
        "{SONARR}/episode?seriesId={}&includeEpisodeFile=true",
        series.id
    );
    let (status, episodes) = get(episodes_path.clone(), "query").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(episodes[0]["seasonNumber"], 1);
    assert_eq!(episodes[1]["episodeNumber"], 2);
    assert_eq!(episodes[0]["episodeFile"]["path"], stored.absolute_path);
    assert_eq!(episodes[1]["episodeFileId"], stored.id);
    assert_eq!(
        episodes[0]["episodeFile"]["quality"]["quality"]["name"],
        "WEBDL-1080p"
    );
    assert_eq!(episodes[2]["hasFile"], false);
    assert!(episodes[2].get("episodeFile").is_none());
    let ep_id = episodes[0]["id"].as_i64().unwrap();
    assert_eq!(
        get(format!("{SONARR}/episode/{ep_id}"), "header").await.1,
        episodes[0]
    );
    assert_eq!(
        get(format!("{SONARR}/episodeFile/{}", stored.id), "query")
            .await
            .1["id"],
        stored.id
    );
    assert_eq!(
        get(format!("{SONARR}/episodeFile/{}", film.id), "query")
            .await
            .0,
        StatusCode::NOT_FOUND
    );
    let (status, movies) = get(format!("{RADARR}/movie"), "query").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(movies[0]["hasFile"], true);
    assert_eq!(movies[0]["movieFile"]["path"], film.absolute_path);
    assert_eq!(
        get(format!("{RADARR}/movie/{}", movie.id), "query").await.1,
        movies[0]
    );

    for history in [
        format!("{SONARR}/history?eventType=1&episodeId={ep_id}"),
        format!("{RADARR}/history?eventType=1&movieIds={}", movie.id),
    ] {
        assert_eq!(
            get(history.clone(), "none").await.0,
            StatusCode::UNAUTHORIZED
        );
        let (status, body) = get(history, "query").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["records"], json!([]));
        assert_eq!(body["totalRecords"], 0);
    }

    let req = Request::builder()
        .method(Method::DELETE)
        .uri(format!("{RADARR}/movie/{}?apikey={key}", movie.id))
        .body(Body::empty())
        .unwrap();
    assert_eq!(
        app.router.clone().oneshot(req).await.unwrap().status(),
        StatusCode::METHOD_NOT_ALLOWED
    );
    app.repo.remove_file(stored.id).await.unwrap();
    let (_, after) = get(episodes_path, "query").await;
    assert_eq!(after[0]["id"], ep_id);
    assert_eq!(after[0]["hasFile"], false);
    assert_eq!(
        app.call(Method::DELETE, KEY_ROUTE, None).await.0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(get(series_path, "query").await.0, StatusCode::UNAUTHORIZED);
}
