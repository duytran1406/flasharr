//! One-click external Sonarr (v3/v4) and Radarr (v3/v5) library migration
//! exporter.
//!
//! Connects one-shot to a user-supplied base URL and `X-Api-Key` via
//! [`crate::common::net_guard::fetch_checked`], supporting both dry-run
//! [`ArrMigrationClient::preview`] summaries and full
//! [`ArrMigrationClient::export_snapshot`] snapshots with container path
//! translation.

pub mod client;
pub mod models;

pub use client::{ArrMigrationClient, MAX_SNAPSHOT_RESPONSE_BYTES};
pub use models::{
    apply_path_mappings, ArrMigrationPreview, ArrMigrationSnapshot, ArrSourceKind,
    MigratedCollection, MigratedEpisode, MigratedEpisodeFile, MigratedMediaFile,
    MigratedMediaStreamInfo, MigratedMovie, MigratedMovieFile, MigratedQualityInfo,
    MigratedQualityProfile, MigratedRootFolder, MigratedSeason, MigratedSeries, MigratedSystemInfo,
    MigratedTag,
};

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use axum::{
        extract::Query,
        http::{HeaderMap, StatusCode},
        response::{IntoResponse, Response},
        routing::get,
        Json, Router,
    };
    use flasharr_core::{
        domain::{CoreError, ErrorClass},
        ports::Secret,
    };
    use serde_json::{json, Value};

    use super::*;

    const RADARR_KEY: &str = "radarr-valid-key";
    const SONARR_KEY: &str = "sonarr-valid-key";

    fn authed_json(headers: &HeaderMap, expected: &str, payload: Value) -> Response {
        let provided = headers
            .get("X-Api-Key")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        if provided == expected {
            Json(payload).into_response()
        } else {
            (
                StatusCode::UNAUTHORIZED,
                Json(json!({ "message": "Unauthorized" })),
            )
                .into_response()
        }
    }

    fn radarr_movies_fixture() -> Value {
        json!([
            {
                "id": 11,
                "title": "Dune: Part Two",
                "originalTitle": "Dune: Part Two",
                "sortTitle": "dune part two",
                "titleSlug": "dune-part-two-693134",
                "year": 2024,
                "tmdbId": 693134,
                "imdbId": "tt15239678",
                "runtime": 166,
                "status": "released",
                "minimumAvailability": "released",
                "monitored": true,
                "hasFile": true,
                "path": "/movies-uhd/Dune Part Two (2024)",
                "rootFolderPath": null,
                "qualityProfileId": 2,
                "tags": [1, 2],
                "genres": ["Science Fiction", "Adventure"],
                "ratings": { "value": 8.4 },
                "remotePoster": "https://image.tmdb.org/t/p/original/dune2.jpg",
                "sizeOnDisk": 26843545600_i64,
                "collection": { "title": "Dune Collection", "tmdbId": 726871 },
                "movieFile": {
                    "id": 901,
                    "path": "/movies-uhd/Dune Part Two (2024)/Dune.Part.Two.2024.2160p.WEB-DL.mkv",
                    "relativePath": "Dune.Part.Two.2024.2160p.WEB-DL.mkv",
                    "size": 26843545600_i64,
                    "releaseGroup": "FLUX",
                    "sceneName": "Dune.Part.Two.2024.2160p.WEB-DL.DDP5.1.Atmos.DV.HDR.H.265-FLUX",
                    "edition": "Theatrical",
                    "dateAdded": "2024-04-15T12:00:00Z",
                    "languages": [{ "id": 1, "name": "English" }, { "id": 29, "name": "Vietnamese" }],
                    "quality": {
                        "quality": { "id": 18, "name": "WEBDL-2160p", "source": "webdl", "resolution": 2160 },
                        "revision": { "version": 2, "isRepack": true }
                    },
                    "mediaInfo": {
                        "videoCodec": "x265",
                        "videoDynamicRangeType": "DV HDR10",
                        "audioCodec": "EAC3 Atmos",
                        "audioLanguages": "eng/vie",
                        "subtitles": "eng/vie"
                    }
                }
            },
            {
                "id": 12,
                "title": "Mickey 17",
                "year": 2025,
                "tmdbId": 696506,
                "imdbId": "tt12299608",
                "status": "inCinemas",
                "minimumAvailability": "inCinemas",
                "monitored": false,
                "hasFile": false,
                "path": "/movies/Mickey 17 (2025)",
                "rootFolderPath": "/movies",
                "qualityProfileId": 1,
                "tags": [],
                "genres": ["Sci-Fi"],
                "sizeOnDisk": 0,
                "movieFile": null
            }
        ])
    }

    fn quality_profiles_fixture() -> Value {
        json!([
            {
                "id": 1,
                "name": "HD-1080p",
                "upgradeAllowed": true,
                "cutoff": 1001,
                "minFormatScore": 0,
                "cutoffFormatScore": 100,
                "items": [
                    {
                        "quality": { "id": 1, "name": "SDTV", "source": "television", "resolution": 480 },
                        "items": [],
                        "allowed": false
                    },
                    {
                        "id": 1001,
                        "name": "WEB 1080p",
                        "allowed": true,
                        "items": [
                            { "quality": { "id": 3, "name": "WEBDL-1080p", "source": "webdl", "resolution": 1080 }, "items": [], "allowed": true },
                            { "quality": { "id": 15, "name": "WEBRip-1080p", "source": "webrip", "resolution": 1080 }, "items": [], "allowed": true }
                        ]
                    }
                ]
            },
            {
                "id": 2,
                "name": "Ultra-HD",
                "upgradeAllowed": true,
                "cutoff": 18,
                "minFormatScore": 50,
                "cutoffFormatScore": 500,
                "items": [
                    { "quality": { "id": 18, "name": "WEBDL-2160p", "source": "webdl", "resolution": 2160 }, "items": [], "allowed": true }
                ]
            }
        ])
    }

    fn build_radarr_router() -> Router {
        Router::new()
            .route(
                "/api/v3/system/status",
                get(|headers: HeaderMap| async move {
                    authed_json(
                        &headers,
                        RADARR_KEY,
                        json!({
                            "appName": "Radarr",
                            "instanceName": "Homelab Radarr",
                            "version": "5.14.0.9383",
                            "branch": "master",
                            "osName": "ubuntu"
                        }),
                    )
                }),
            )
            .route(
                "/api/v3/rootfolder",
                get(|headers: HeaderMap| async move {
                    authed_json(
                        &headers,
                        RADARR_KEY,
                        json!([
                            { "id": 1, "path": "/movies", "accessible": true, "freeSpace": 500_000_000_000_i64 },
                            { "id": 2, "path": "/movies-uhd", "accessible": true, "freeSpace": 900_000_000_000_i64 }
                        ]),
                    )
                }),
            )
            .route(
                "/api/v3/qualityprofile",
                get(|headers: HeaderMap| async move {
                    authed_json(&headers, RADARR_KEY, quality_profiles_fixture())
                }),
            )
            .route(
                "/api/v3/tag",
                get(|headers: HeaderMap| async move {
                    authed_json(
                        &headers,
                        RADARR_KEY,
                        json!([{ "id": 1, "label": "vietdub" }, { "id": 2, "label": "uhd" }]),
                    )
                }),
            )
            .route(
                "/api/v3/movie",
                get(|headers: HeaderMap| async move {
                    authed_json(&headers, RADARR_KEY, radarr_movies_fixture())
                }),
            )
    }

    fn sonarr_series_fixture() -> Value {
        json!([
            {
                "id": 101,
                "title": "Shogun",
                "sortTitle": "shogun",
                "titleSlug": "shogun-2024",
                "year": 2024,
                "tvdbId": 392256,
                "tmdbId": 126308,
                "imdbId": "tt2788316",
                "seriesType": "standard",
                "status": "ended",
                "network": "FX",
                "runtime": 60,
                "monitored": true,
                "seasonFolder": true,
                "path": "/tv/Shogun (2024)",
                "rootFolderPath": null,
                "qualityProfileId": 1,
                "tags": [10],
                "genres": ["Drama", "History"],
                "seasons": [
                    {
                        "seasonNumber": 1,
                        "monitored": true,
                        "statistics": {
                            "episodeCount": 2,
                            "episodeFileCount": 1,
                            "totalEpisodeCount": 2,
                            "sizeOnDisk": 4294967296_i64
                        }
                    }
                ],
                "statistics": {
                    "seasonCount": 1,
                    "episodeCount": 2,
                    "episodeFileCount": 1,
                    "totalEpisodeCount": 2,
                    "sizeOnDisk": 4294967296_i64
                }
            },
            {
                "id": 102,
                "title": "Severance",
                "year": 2022,
                "tvdbId": 371980,
                "tmdbId": 0,
                "imdbId": "tt11280740",
                "seriesType": "standard",
                "status": "continuing",
                "monitored": false,
                "seasonFolder": true,
                "path": "/tv/Severance (2022)",
                "rootFolderPath": "/tv",
                "qualityProfileId": 1,
                "tags": [],
                "seasons": [],
                "statistics": null
            }
        ])
    }

    fn sonarr_episodes_for(series_id: &str) -> Value {
        match series_id {
            "101" => json!([
                {
                    "id": 1001,
                    "seriesId": 101,
                    "tvdbId": 9001,
                    "seasonNumber": 1,
                    "episodeNumber": 1,
                    "title": "Anjin",
                    "airDate": "2024-02-27",
                    "airDateUtc": "2024-02-27T05:00:00Z",
                    "runtime": 70,
                    "monitored": true,
                    "hasFile": true,
                    "episodeFileId": 501
                },
                {
                    "id": 1002,
                    "seriesId": 101,
                    "tvdbId": 9002,
                    "seasonNumber": 1,
                    "episodeNumber": 2,
                    "title": "Servants of Two Masters",
                    "airDate": "2024-02-27",
                    "airDateUtc": "2024-02-27T05:00:00Z",
                    "monitored": true,
                    "hasFile": false,
                    "episodeFileId": 0
                }
            ]),
            "102" => json!([
                {
                    "id": 2001,
                    "seriesId": 102,
                    "seasonNumber": 1,
                    "episodeNumber": 1,
                    "title": "Good News About Hell",
                    "airDate": "2022-02-18",
                    "airDateUtc": "2022-02-18T05:00:00Z",
                    "monitored": false,
                    "hasFile": true,
                    "episodeFileId": 601
                }
            ]),
            _ => json!([]),
        }
    }

    fn sonarr_episode_files_for(series_id: &str) -> Value {
        match series_id {
            "101" => json!([
                {
                    "id": 501,
                    "seriesId": 101,
                    "seasonNumber": 1,
                    "relativePath": "Season 01/Shogun.S01E01.1080p.WEB-DL.mkv",
                    "path": null,
                    "size": 4294967296_i64,
                    "releaseGroup": "NTb",
                    "dateAdded": "2024-02-27T06:00:00Z",
                    "language": { "id": 1, "name": "Japanese" },
                    "quality": {
                        "quality": { "id": 3, "name": "WEBDL-1080p", "source": "webdl", "resolution": 1080 },
                        "revision": { "version": 1, "isRepack": false }
                    },
                    "mediaInfo": {
                        "videoCodec": "H.264",
                        "audioCodec": "EAC3",
                        "audioLanguages": "jpn/eng",
                        "subtitles": "eng/vie"
                    }
                }
            ]),
            "102" => json!([
                {
                    "id": 601,
                    "seriesId": 102,
                    "seasonNumber": 1,
                    "relativePath": "Season 01/Severance.S01E01.1080p.WEB-DL.mkv",
                    "path": "/tv/Severance (2022)/Season 01/Severance.S01E01.1080p.WEB-DL.mkv",
                    "size": 3221225472_i64,
                    "languages": [{ "id": 1, "name": "English" }],
                    "quality": {
                        "quality": { "id": 3, "name": "WEBDL-1080p", "source": "webdl", "resolution": 1080 }
                    }
                }
            ]),
            _ => json!([]),
        }
    }

    fn build_sonarr_router() -> Router {
        Router::new()
            .route(
                "/api/v3/system/status",
                get(|headers: HeaderMap| async move {
                    authed_json(
                        &headers,
                        SONARR_KEY,
                        json!({
                            "appName": "Sonarr",
                            "instanceName": "Homelab Sonarr",
                            "version": "4.0.9.2244",
                            "branch": "main",
                            "osName": "alpine"
                        }),
                    )
                }),
            )
            .route(
                "/api/v3/rootfolder",
                get(|headers: HeaderMap| async move {
                    authed_json(
                        &headers,
                        SONARR_KEY,
                        json!([{ "id": 1, "path": "/tv", "accessible": true, "freeSpace": 800_000_000_000_i64 }]),
                    )
                }),
            )
            .route(
                "/api/v3/qualityprofile",
                get(|headers: HeaderMap| async move {
                    authed_json(&headers, SONARR_KEY, quality_profiles_fixture())
                }),
            )
            .route(
                "/api/v3/tag",
                get(|headers: HeaderMap| async move {
                    authed_json(&headers, SONARR_KEY, json!([{ "id": 10, "label": "vietsub" }]))
                }),
            )
            .route(
                "/api/v3/series",
                get(|headers: HeaderMap| async move {
                    authed_json(&headers, SONARR_KEY, sonarr_series_fixture())
                }),
            )
            .route(
                "/api/v3/episode",
                get(
                    |headers: HeaderMap, Query(params): Query<HashMap<String, String>>| async move {
                        let id = params.get("seriesId").map_or("", String::as_str);
                        authed_json(&headers, SONARR_KEY, sonarr_episodes_for(id))
                    },
                ),
            )
            .route(
                "/api/v3/episodefile",
                get(
                    |headers: HeaderMap, Query(params): Query<HashMap<String, String>>| async move {
                        let id = params.get("seriesId").map_or("", String::as_str);
                        authed_json(&headers, SONARR_KEY, sonarr_episode_files_for(id))
                    },
                ),
            )
    }

    async fn spawn_mock_server(app: Router) -> String {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });
        format!("http://{addr}")
    }

    #[test]
    fn malformed_urls_and_control_char_keys_are_rejected() {
        let invalid_urls = [
            "",
            "   ",
            "not a url",
            "ftp://127.0.0.1:7878",
            "magnet:?xt=urn:btih:abcdef",
            "file:///etc/passwd",
            "http://",
            "http://admin:secret@127.0.0.1:7878",
            "http://127.0.0.1:7878?apikey=leaked",
            "http://127.0.0.1:7878#section",
        ];
        for bad in invalid_urls {
            let err =
                ArrMigrationClient::new(ArrSourceKind::Radarr, bad, Secret::new("k")).unwrap_err();
            assert_eq!(err.class(), &ErrorClass::Invalid, "should reject '{bad}'");
        }

        let bad_key = ArrMigrationClient::new(
            ArrSourceKind::Sonarr,
            "http://127.0.0.1:8989",
            Secret::new("bad\r\nheader"),
        )
        .unwrap_err();
        assert_eq!(bad_key.class(), &ErrorClass::Invalid);

        let subpath = ArrMigrationClient::new(
            ArrSourceKind::Radarr,
            "http://192.168.1.20:7878/radarr",
            Secret::new("ok"),
        )
        .unwrap();
        assert_eq!(
            subpath.base_url().as_str(),
            "http://192.168.1.20:7878/radarr/"
        );
        assert!(subpath.allows_private_lan());
    }

    #[test]
    fn path_mappings_respect_directory_boundaries_and_longest_prefix() {
        let mappings = vec![
            ("/tv".to_owned(), "/data/tv".to_owned()),
            ("/media".to_owned(), "/data/media".to_owned()),
            ("/media/uhd/".to_owned(), "/mnt/nvme/uhd/".to_owned()),
        ];
        assert_eq!(apply_path_mappings("/tv", &mappings), "/data/tv");
        assert_eq!(apply_path_mappings("/tv/", &mappings), "/data/tv");
        assert_eq!(
            apply_path_mappings("/tv/Shogun (2024)/Season 01/S01E01.mkv", &mappings),
            "/data/tv/Shogun (2024)/Season 01/S01E01.mkv"
        );
        assert_eq!(
            apply_path_mappings("/tv-anime/Frieren", &mappings),
            "/tv-anime/Frieren"
        );
        assert_eq!(
            apply_path_mappings("/media/uhd/Dune (2021)/Dune.mkv", &mappings),
            "/mnt/nvme/uhd/Dune (2021)/Dune.mkv"
        );
        assert_eq!(
            apply_path_mappings("/media/movies/Heat (1995)", &mappings),
            "/data/media/movies/Heat (1995)"
        );
    }

    #[tokio::test]
    async fn radarr_preview_reports_counts_and_system_status() {
        let base = spawn_mock_server(build_radarr_router()).await;
        let client =
            ArrMigrationClient::new(ArrSourceKind::Radarr, &base, Secret::new(RADARR_KEY)).unwrap();

        let preview = client.preview().await.unwrap();
        assert_eq!(preview.source_kind, ArrSourceKind::Radarr);
        assert_eq!(preview.system.version, "5.14.0.9383");
        assert_eq!(preview.system.app_name.as_deref(), Some("Radarr"));
        assert_eq!(preview.root_folder_count, 2);
        assert_eq!(preview.root_folders, vec!["/movies", "/movies-uhd"]);
        assert_eq!(preview.quality_profile_count, 2);
        assert_eq!(preview.tag_count, 2);
        assert_eq!(preview.movie_count, 2);
        assert_eq!(preview.series_count, 0);
        assert_eq!(preview.episode_count, 0);
        assert_eq!(preview.monitored_count, 1);
        assert_eq!(preview.existing_file_count, 1);
        assert_eq!(preview.total_size_bytes, 26_843_545_600);
    }

    #[tokio::test]
    async fn radarr_export_snapshot_maps_movies_files_and_paths() {
        let base = spawn_mock_server(build_radarr_router()).await;
        let client =
            ArrMigrationClient::new(ArrSourceKind::Radarr, &base, Secret::new(RADARR_KEY)).unwrap();
        let mappings = vec![
            ("/movies".to_owned(), "/data/movies".to_owned()),
            ("/movies-uhd".to_owned(), "/data/uhd".to_owned()),
        ];
        let snap = client.export_snapshot(&mappings).await.unwrap();
        assert_eq!(snap.root_folders[0].path, "/data/movies");
        assert_eq!(snap.root_folders[0].original_path, "/movies");
        assert_eq!(snap.root_folders[1].path, "/data/uhd");
        assert_eq!(
            snap.quality_profiles[0].allowed_qualities,
            vec!["WEBDL-1080p", "WEBRip-1080p"]
        );
        assert_eq!(
            snap.quality_profiles[0].cutoff_name.as_deref(),
            Some("WEB 1080p")
        );

        let dune = &snap.movies[0];
        assert_eq!(dune.tmdb_id, 693134);
        assert_eq!(dune.imdb_id.as_deref(), Some("tt15239678"));
        assert_eq!(dune.year, 2024);
        assert!(dune.monitored);
        assert_eq!(dune.minimum_availability.as_deref(), Some("released"));
        assert_eq!(dune.path.as_deref(), Some("/data/uhd/Dune Part Two (2024)"));
        assert_eq!(dune.root_folder_path.as_deref(), Some("/data/uhd"));
        assert_eq!(dune.quality_profile_name.as_deref(), Some("Ultra-HD"));
        assert_eq!(dune.tags, vec!["vietdub", "uhd"]);
        assert_eq!(
            dune.collection,
            Some(MigratedCollection {
                tmdb_id: Some(726871),
                title: "Dune Collection".to_owned(),
            })
        );
        let mf = dune.movie_file.as_ref().unwrap();
        assert_eq!(
            mf.path,
            "/data/uhd/Dune Part Two (2024)/Dune.Part.Two.2024.2160p.WEB-DL.mkv"
        );
        assert_eq!(mf.size_bytes, 26_843_545_600);
        assert_eq!(
            mf.quality.as_ref().and_then(|q| q.name.as_deref()),
            Some("WEBDL-2160p")
        );
        assert!(mf.quality.as_ref().unwrap().is_repack);
        assert_eq!(
            mf.media_info
                .as_ref()
                .and_then(|m| m.video_dynamic_range.as_deref()),
            Some("DV HDR10")
        );
        assert_eq!(mf.languages, vec!["English", "Vietnamese"]);

        let mickey = &snap.movies[1];
        assert!(!mickey.has_file);
        assert!(mickey.movie_file.is_none());
        assert_eq!(
            mickey.path.as_deref(),
            Some("/data/movies/Mickey 17 (2025)")
        );
        assert_eq!(mickey.root_folder_path.as_deref(), Some("/data/movies"));
    }

    #[tokio::test]
    async fn sonarr_preview_and_export_snapshot_with_path_mappings() {
        let base = spawn_mock_server(build_sonarr_router()).await;
        let client =
            ArrMigrationClient::new(ArrSourceKind::Sonarr, &base, Secret::new(SONARR_KEY)).unwrap();

        let preview = client.preview().await.unwrap();
        assert_eq!(preview.source_kind, ArrSourceKind::Sonarr);
        assert_eq!(preview.system.version, "4.0.9.2244");
        assert_eq!(preview.root_folder_count, 1);
        assert_eq!(preview.series_count, 2);
        assert_eq!(preview.episode_count, 3);
        assert_eq!(preview.monitored_count, 1);
        assert_eq!(preview.existing_file_count, 2);
        assert_eq!(preview.total_size_bytes, 4_294_967_296);

        let snap = client
            .export_snapshot(&[("/tv".to_owned(), "/data/tv".to_owned())])
            .await
            .unwrap();
        assert_eq!(snap.root_folders[0].path, "/data/tv");
        assert_eq!(snap.series.len(), 2);

        let shogun = &snap.series[0];
        assert_eq!(shogun.tvdb_id, 392256);
        assert_eq!(shogun.tmdb_id, Some(126308));
        assert_eq!(shogun.imdb_id.as_deref(), Some("tt2788316"));
        assert!(shogun.monitored);
        assert_eq!(shogun.path.as_deref(), Some("/data/tv/Shogun (2024)"));
        assert_eq!(shogun.root_folder_path.as_deref(), Some("/data/tv"));
        assert_eq!(shogun.tags, vec!["vietsub"]);
        assert_eq!(shogun.seasons.len(), 1);
        assert_eq!(shogun.episodes.len(), 2);
        assert_eq!(shogun.episodes[0].air_date.as_deref(), Some("2024-02-27"));
        assert_eq!(
            shogun.episodes[0].file.as_ref().map(|f| f.path.as_str()),
            Some("/data/tv/Shogun (2024)/Season 01/Shogun.S01E01.1080p.WEB-DL.mkv")
        );
        assert_eq!(
            shogun.episodes[0]
                .file
                .as_ref()
                .and_then(|f| f.quality.as_ref())
                .and_then(|q| q.name.as_deref()),
            Some("WEBDL-1080p")
        );
        assert_eq!(shogun.episodes[1].episode_file_id, None);
        assert!(shogun.episodes[1].file.is_none());

        let severance = &snap.series[1];
        assert_eq!(severance.tvdb_id, 371980);
        assert_eq!(severance.tmdb_id, None);
        assert_eq!(severance.seasons.len(), 1);
        assert_eq!(
            severance.episodes[0].file.as_ref().map(|f| f.path.as_str()),
            Some("/data/tv/Severance (2022)/Season 01/Severance.S01E01.1080p.WEB-DL.mkv")
        );
    }

    #[tokio::test]
    async fn invalid_api_key_401_maps_to_auth_without_leaking_secret() {
        let radarr_base = spawn_mock_server(build_radarr_router()).await;
        let sonarr_base = spawn_mock_server(build_sonarr_router()).await;
        let wrong_secret = "wrong-secret-api-key-999";

        for (kind, base) in [
            (ArrSourceKind::Radarr, radarr_base),
            (ArrSourceKind::Sonarr, sonarr_base),
        ] {
            let client = ArrMigrationClient::new(kind, &base, Secret::new(wrong_secret)).unwrap();
            let err: CoreError = client.preview().await.unwrap_err();
            assert_eq!(err.class(), &ErrorClass::Auth);
            assert!(err.message().contains("401"), "msg: {}", err.message());
            assert!(!err.message().contains(wrong_secret));

            let snap_err = client.export_snapshot(&[]).await.unwrap_err();
            assert_eq!(snap_err.class(), &ErrorClass::Auth);
            assert!(!snap_err.message().contains(wrong_secret));
        }
    }

    #[tokio::test]
    async fn wrong_app_kind_and_disabled_private_lan_are_rejected() {
        let radarr_base = spawn_mock_server(build_radarr_router()).await;

        let wrong_kind =
            ArrMigrationClient::new(ArrSourceKind::Sonarr, &radarr_base, Secret::new(RADARR_KEY))
                .unwrap();
        let mismatch_err = wrong_kind.preview().await.unwrap_err();
        assert_eq!(mismatch_err.class(), &ErrorClass::Invalid);
        assert!(mismatch_err.message().contains("Radarr"));

        let public_only =
            ArrMigrationClient::new(ArrSourceKind::Radarr, &radarr_base, Secret::new(RADARR_KEY))
                .unwrap()
                .with_private_lan(false);
        let lan_err = public_only.preview().await.unwrap_err();
        assert_eq!(lan_err.class(), &ErrorClass::Invalid);
        assert!(lan_err.message().contains("private address"));

        let subpath_app = Router::new().nest("/radarr", build_radarr_router());
        let subpath_base = format!("{}/radarr", spawn_mock_server(subpath_app).await);
        let subpath_client = ArrMigrationClient::new(
            ArrSourceKind::Radarr,
            &subpath_base,
            Secret::new(RADARR_KEY),
        )
        .unwrap();
        let preview = subpath_client.preview().await.unwrap();
        assert_eq!(preview.movie_count, 2);
    }
}
