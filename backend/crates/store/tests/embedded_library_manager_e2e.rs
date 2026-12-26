//! End-to-end integration tests wiring `flasharr-core`'s [`EmbeddedLibraryManager`]
//! directly over `flasharr-store`'s [`SqliteEmbeddedLibraryRepo`] (`0006_embedded_arr.sql`),
//! real on-disk filesystem operations, and pure-Rust [`media_probe`] container inspection.

use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};

use async_trait::async_trait;
use flasharr_core::{
    app::embedded_arr::{EmbeddedCatalogStore, EmbeddedLibraryManager},
    domain::{
        ids::AcquisitionId,
        media::{ExternalIds, MediaKind, MediaRef, Target},
        media_probe::{ContainerFormat, MediaProbeReport},
        time::Timestamp,
        CoreError, ErrorClass,
    },
    ports::{
        metadata::Genre, AddOptions, EpisodeInfo, FileOps, ImportStatus, LibraryAdmin, LibraryKind,
        LibraryManager, LinkKind, MediaDetails, MetadataProvider, MonitorScope, PlacedFiles,
        QualityProfile, RemoveOptions, RenameScope, SeasonDetails, SeasonInfo,
    },
    testing::FakeMetadataProvider,
};
use flasharr_store::{embedded_library::SubtitleFormat, SqliteEmbeddedLibraryRepo, Store};

/// Real temporary-directory [`FileOps`] adapter used by store+core integration tests.
struct TempFsFileOps;

#[async_trait]
impl FileOps for TempFsFileOps {
    async fn exists(&self, path: &Path) -> Result<bool, CoreError> {
        Ok(path.exists())
    }

    async fn create_dir_all(&self, path: &Path) -> Result<(), CoreError> {
        fs::create_dir_all(path).map_err(|e| CoreError::transient(e.to_string()))
    }

    async fn place(&self, source: &Path, target: &Path, kind: LinkKind) -> Result<(), CoreError> {
        if target.exists() {
            return Err(CoreError::invalid("target already exists"));
        }
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(|e| CoreError::transient(e.to_string()))?;
        }
        match kind {
            LinkKind::Hardlink => fs::hard_link(source, target)
                .or_else(|_| fs::copy(source, target).map(|_| ()))
                .map_err(|e| CoreError::transient(e.to_string())),
            LinkKind::Copy => fs::copy(source, target)
                .map(|_| ())
                .map_err(|e| CoreError::transient(e.to_string())),
            LinkKind::Move => fs::rename(source, target)
                .or_else(|_| {
                    fs::copy(source, target)?;
                    fs::remove_file(source)
                })
                .map_err(|e| CoreError::transient(e.to_string())),
            LinkKind::Symlink => {
                #[cfg(unix)]
                {
                    std::os::unix::fs::symlink(source, target)
                        .map_err(|e| CoreError::transient(e.to_string()))
                }
                #[cfg(not(unix))]
                {
                    fs::copy(source, target)
                        .map(|_| ())
                        .map_err(|e| CoreError::transient(e.to_string()))
                }
            }
        }
    }

    async fn replace(&self, source: &Path, target: &Path, kind: LinkKind) -> Result<(), CoreError> {
        if target.is_dir() {
            return Err(CoreError::invalid("target is a directory"));
        }
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(|e| CoreError::transient(e.to_string()))?;
        }
        let _ = fs::remove_file(target);
        self.place(source, target, kind).await
    }

    async fn remove_file(&self, path: &Path) -> Result<(), CoreError> {
        match fs::remove_file(path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(CoreError::transient(e.to_string())),
        }
    }

    async fn is_placed(
        &self,
        _source: &Path,
        target: &Path,
        _kind: LinkKind,
    ) -> Result<bool, CoreError> {
        Ok(target.exists())
    }

    async fn confined(&self, root: &Path, path: &Path) -> Result<bool, CoreError> {
        let canon_root = fs::canonicalize(root).map_err(|e| CoreError::invalid(e.to_string()))?;
        let check = if path.exists() {
            fs::canonicalize(path).map_err(|e| CoreError::invalid(e.to_string()))?
        } else {
            let parent = path.parent().unwrap_or(root);
            fs::canonicalize(parent).map_err(|e| CoreError::invalid(e.to_string()))?
        };
        Ok(check.starts_with(&canon_root))
    }

    async fn same_filesystem(&self, _a: &Path, _b: &Path) -> Result<bool, CoreError> {
        Ok(true)
    }

    async fn list_files(&self, folder: &Path) -> Result<Vec<(PathBuf, u64)>, CoreError> {
        let mut out = Vec::new();
        collect_files_rec(folder, &mut out)?;
        Ok(out)
    }
}

fn collect_files_rec(dir: &Path, out: &mut Vec<(PathBuf, u64)>) -> Result<(), CoreError> {
    if !dir.exists() {
        return Ok(());
    }
    let entries = fs::read_dir(dir).map_err(|e| CoreError::transient(e.to_string()))?;
    for entry in entries {
        let entry = entry.map_err(|e| CoreError::transient(e.to_string()))?;
        let path = entry.path();
        let meta = entry
            .metadata()
            .map_err(|e| CoreError::transient(e.to_string()))?;
        if meta.is_dir() {
            collect_files_rec(&path, out)?;
        } else if meta.is_file() {
            out.push((path, meta.len()));
        }
    }
    Ok(())
}

// --- Synthetic Matroska (EBML) builders ---

#[allow(clippy::cast_possible_truncation)]
fn ebml_vint_size(len: usize) -> Vec<u8> {
    if len < 0x7F {
        vec![0x80 | (len as u8)]
    } else {
        let val = 0x4000 | (len as u16);
        val.to_be_bytes().to_vec()
    }
}

fn ebml_el(id: &[u8], payload: &[u8]) -> Vec<u8> {
    let mut out = id.to_vec();
    out.extend_from_slice(&ebml_vint_size(payload.len()));
    out.extend_from_slice(payload);
    out
}

#[allow(clippy::cast_possible_truncation)]
fn ebml_uint(id: &[u8], val: u64) -> Vec<u8> {
    let bytes = if val <= 0xFF {
        vec![val as u8]
    } else if val <= 0xFFFF {
        (val as u16).to_be_bytes().to_vec()
    } else {
        (val as u32).to_be_bytes().to_vec()
    };
    ebml_el(id, &bytes)
}

fn synthetic_mkv(
    video_codec_id: &str,
    width: u64,
    height: u64,
    hdr10: bool,
    audio_lang: &str,
    sub_langs: &[&str],
) -> Vec<u8> {
    let mut header_body = ebml_uint(&[0x42, 0x86], 1);
    header_body.extend_from_slice(&ebml_el(&[0x42, 0x82], b"matroska"));
    let mut mkv = ebml_el(&[0x1A, 0x45, 0xDF, 0xA3], &header_body);

    let mut video = ebml_uint(&[0xB0], width);
    video.extend_from_slice(&ebml_uint(&[0xBA], height));
    if hdr10 {
        let colour = ebml_uint(&[0x55, 0xBA], 16);
        video.extend_from_slice(&ebml_el(&[0x55, 0xB0], &colour));
    }
    let mut v_entry = ebml_uint(&[0x83], 1);
    v_entry.extend_from_slice(&ebml_el(&[0x86], video_codec_id.as_bytes()));
    v_entry.extend_from_slice(&ebml_el(&[0xE0], &video));
    let mut tracks = ebml_el(&[0xAE], &v_entry);

    let audio = ebml_uint(&[0x9F], 6);
    let mut a_entry = ebml_uint(&[0x83], 2);
    a_entry.extend_from_slice(&ebml_el(&[0x86], b"A_EAC3"));
    a_entry.extend_from_slice(&ebml_el(&[0x22, 0xB5, 0x9C], audio_lang.as_bytes()));
    a_entry.extend_from_slice(&ebml_el(&[0xE1], &audio));
    tracks.extend_from_slice(&ebml_el(&[0xAE], &a_entry));

    for &lang in sub_langs {
        let mut s_entry = ebml_uint(&[0x83], 17);
        s_entry.extend_from_slice(&ebml_el(&[0x86], b"S_TEXT/UTF8"));
        s_entry.extend_from_slice(&ebml_el(&[0x22, 0xB5, 0x9C], lang.as_bytes()));
        tracks.extend_from_slice(&ebml_el(&[0xAE], &s_entry));
    }

    let mut seg = ebml_el(&[0x16, 0x54, 0xAE, 0x6B], &tracks);
    seg.extend_from_slice(&ebml_el(&[0x1F, 0x43, 0xB6, 0x75], &[0x77; 128]));
    mkv.extend_from_slice(&ebml_el(&[0x18, 0x53, 0x80, 0x67], &seg));
    mkv
}

#[tokio::test]
async fn movie_lifecycle_profile_crud_media_probe_import_upgrade_and_malware_rejection() {
    let temp = tempfile::tempdir().unwrap();
    let db_dir = temp.path().join("db");
    fs::create_dir_all(&db_dir).unwrap();
    let movies_root = temp.path().join("movies");
    let store = Store::open(&db_dir).await.unwrap();
    let repo = Arc::new(SqliteEmbeddedLibraryRepo::new(store));
    let files: Arc<dyn FileOps> = Arc::new(TempFsFileOps);

    let mgr = EmbeddedLibraryManager::new(
        LibraryKind::Radarr,
        Arc::clone(&repo) as Arc<dyn EmbeddedCatalogStore>,
        Arc::clone(&files),
    );

    // 1. Seeded profiles from 0006_embedded_arr.sql + profile CRUD.
    let seeded = mgr.quality_profiles().await.unwrap();
    assert_eq!(seeded.len(), 3);
    let uhd_profile = seeded.iter().find(|p| p.name == "Ultra-HD 4K").unwrap();
    let custom = mgr
        .save_quality_profile(&QualityProfile {
            id: 0,
            name: "Custom Anime 1080p".to_owned(),
            items: vec!["WEB-DL-1080p".to_owned(), "BluRay-1080p".to_owned()],
        })
        .await
        .unwrap();
    assert!(custom.id > 0);
    mgr.delete_quality_profile(custom.id).await.unwrap();

    // 2. Root folder, tag CRUD, and adding a movie.
    let rf = mgr
        .add_root_folder(movies_root.to_str().unwrap())
        .await
        .unwrap();
    let tag = mgr.add_tag("viet-vip").await.unwrap();
    assert_eq!(tag.label, "viet-vip");

    let matrix_ref = MediaRef {
        kind: MediaKind::Movie,
        title: "The Matrix".to_owned(),
        year: Some(1999),
        ids: ExternalIds {
            tmdb: Some(603),
            tvdb: None,
            imdb: Some("tt0133093".to_owned()),
        },
    };
    let added = mgr
        .add(
            &matrix_ref,
            &AddOptions {
                root_folder_id: Some(rf.id),
                quality_profile_id: Some(uhd_profile.id),
                monitored: Some(true),
                tags: vec!["viet-vip".to_owned()],
                search_on_add: Some(false),
                season_folder: None,
            },
        )
        .await
        .unwrap();
    assert!(!added.has_file);
    assert_eq!(mgr.missing().await.unwrap().len(), 1);

    // In-use quality profile cannot be deleted while referenced by The Matrix.
    let err = mgr
        .delete_quality_profile(uhd_profile.id)
        .await
        .unwrap_err();
    assert_eq!(err.class(), &ErrorClass::Invalid);

    let movie_row = repo.movie_by_tmdb_id(603).await.unwrap().unwrap();
    let movie_folder = PathBuf::from(&movie_row.folder_path);
    fs::create_dir_all(&movie_folder).unwrap();

    // 3. Disguised Windows PE executable (`MZ`) must be rejected by media_probe safety guard!
    let fake_pe = movie_folder.join("The.Matrix.1999.1080p.WEB-DL.mkv");
    let mut mz_payload = b"MZ\x90\x00\x03\x00\x00\x00".to_vec();
    mz_payload.resize(256, 0);
    fs::write(&fake_pe, &mz_payload).unwrap();
    let bad_import = mgr
        .request_import(&PlacedFiles {
            acquisition: AcquisitionId::new("acq-malware").unwrap(),
            media: matrix_ref.clone(),
            target: Target::Movie,
            paths: vec![fake_pe.to_string_lossy().into_owned()],
        })
        .await;
    assert!(
        bad_import.is_err(),
        "disguised PE executable must be rejected"
    );
    fs::remove_file(&fake_pe).unwrap();

    // 4. First valid import: 1080p H.264 MKV (below Ultra-HD 4K cutoff -> cutoff_unmet).
    let path_1080 = movie_folder.join("The.Matrix.1999.1080p.WEB-DL.mkv");
    let mkv_1080 = synthetic_mkv("V_MPEG4/ISO/AVC", 1920, 1080, false, "eng", &["eng"]);
    fs::write(&path_1080, &mkv_1080).unwrap();

    let ticket_1080 = mgr
        .request_import(&PlacedFiles {
            acquisition: AcquisitionId::new("acq-1080").unwrap(),
            media: matrix_ref.clone(),
            target: Target::Movie,
            paths: vec![path_1080.to_string_lossy().into_owned()],
        })
        .await
        .unwrap();
    assert_eq!(
        mgr.import_status(&ticket_1080).await.unwrap(),
        ImportStatus::Imported
    );
    assert_eq!(mgr.missing().await.unwrap().len(), 0);
    assert_eq!(mgr.cutoff().await.unwrap().len(), 1);

    // 5. Upgrade import: 2160p HEVC HDR10 + Vietnamese EAC3 + embedded `vie` & `eng` SRT.
    let path_2160 = movie_folder.join("The.Matrix.1999.2160p.BluRay.HEVC.VietDub.mkv");
    let mkv_2160 = synthetic_mkv("V_MPEGH/ISO/HEVC", 3840, 2160, true, "vie", &["vie", "eng"]);
    fs::write(&path_2160, &mkv_2160).unwrap();

    let ticket_2160 = mgr
        .request_import(&PlacedFiles {
            acquisition: AcquisitionId::new("acq-2160").unwrap(),
            media: matrix_ref.clone(),
            target: Target::Movie,
            paths: vec![path_2160.to_string_lossy().into_owned()],
        })
        .await
        .unwrap();
    assert_eq!(
        mgr.import_status(&ticket_2160).await.unwrap(),
        ImportStatus::Imported
    );

    // Old 1080p file unlinked on disk; cutoff now met!
    assert!(
        !path_1080.exists(),
        "superseded 1080p file must be unlinked"
    );
    assert!(path_2160.exists());
    assert_eq!(mgr.cutoff().await.unwrap().len(), 0);

    // Verify SQLite `library_files.probed_json` & auto-synced `library_subtitles`.
    let db_files = repo.files_for_movie(movie_row.id).await.unwrap();
    assert_eq!(db_files.len(), 1);
    let report: MediaProbeReport = serde_json::from_str(&db_files[0].probed_json).unwrap();
    assert_eq!(report.container, ContainerFormat::Matroska);
    assert_eq!(report.primary_resolution_label(), Some("2160p"));
    assert_eq!(report.video_tracks[0].codec, "HEVC");
    assert!(report.has_audio_lang("vi"));
    assert!(report.has_embedded_subtitle_lang("vi"));
    assert!(report.has_embedded_subtitle_lang("en"));

    let subs = repo.subtitles_for_movie(movie_row.id).await.unwrap();
    assert_eq!(subs.len(), 2);
    assert!(subs.iter().all(|s| s.format == SubtitleFormat::Embedded));
    assert!(subs.iter().any(|s| s.language == "vie"));
    assert!(subs.iter().any(|s| s.language == "eng"));

    let hist = mgr.history().await.unwrap();
    assert_eq!(hist.len(), 2);
    assert_eq!(hist[0].event_type, "upgraded");

    // Rename movie file on disk via naming engine + FileOps and verify DB path updated.
    mgr.rename(&RenameScope::Movie {
        library_id: added.library_id,
    })
    .await
    .unwrap();
    let renamed = movie_folder.join("The Matrix (1999).mkv");
    assert!(renamed.exists());

    // 6. Remove movie with delete_files = true unlinks the 4K file and cascades DB rows.
    mgr.remove(
        added.library_id,
        &RemoveOptions {
            delete_files: true,
            add_import_list_exclusion: false,
        },
    )
    .await
    .unwrap();
    assert!(!renamed.exists());
    assert!(repo.movie_by_id(movie_row.id).await.unwrap().is_none());
}

#[tokio::test]
async fn series_lifecycle_season_pack_import_monitor_scopes_and_present_episodes() {
    let temp = tempfile::tempdir().unwrap();
    let db_dir = temp.path().join("db");
    fs::create_dir_all(&db_dir).unwrap();
    let tv_root = temp.path().join("tv");
    let store = Store::open(&db_dir).await.unwrap();
    let repo = Arc::new(SqliteEmbeddedLibraryRepo::new(store));
    let files: Arc<dyn FileOps> = Arc::new(TempFsFileOps);

    let meta = Arc::new(FakeMetadataProvider::new());
    let sev_ref = MediaRef {
        kind: MediaKind::Series,
        title: "Severance".to_owned(),
        year: Some(2022),
        ids: ExternalIds {
            tmdb: Some(95396),
            tvdb: Some(371_980),
            imdb: Some("tt11280740".to_owned()),
        },
    };
    meta.details.push(Ok(MediaDetails {
        media: sev_ref.clone(),
        release_date: Some("2022-02-18".to_owned()),
        vote_average: Some(8.7),
        status: Some("Continuing".to_owned()),
        genres: vec![Genre {
            id: 18,
            name: Some("Drama".to_owned()),
        }],
        seasons: vec![SeasonInfo {
            number: 1,
            episode_count: 3,
            name: Some("Season 1".to_owned()),
            ..SeasonInfo::default()
        }],
        ..MediaDetails::default()
    }));
    meta.seasons.push(Ok(SeasonDetails {
        season: SeasonInfo {
            number: 1,
            episode_count: 3,
            ..SeasonInfo::default()
        },
        episodes: (1..=3)
            .map(|n| EpisodeInfo {
                id: Some(100 + n),
                name: format!("Chapter {n}"),
                air_date: Some(format!("2022-02-{:02}", 17 + n)),
                episode_number: n,
                season_number: 1,
                ..EpisodeInfo::default()
            })
            .collect(),
    }));

    let mgr = EmbeddedLibraryManager::new(
        LibraryKind::Sonarr,
        Arc::clone(&repo) as Arc<dyn EmbeddedCatalogStore>,
        Arc::clone(&files),
    )
    .with_metadata(Arc::clone(&meta) as Arc<dyn MetadataProvider>);

    let profiles = mgr.quality_profiles().await.unwrap();
    let std_profile = profiles
        .iter()
        .find(|p| p.name == "Standard 1080p")
        .unwrap();
    let rf = mgr
        .add_root_folder(tv_root.to_str().unwrap())
        .await
        .unwrap();

    let added = mgr
        .add(
            &sev_ref,
            &AddOptions {
                root_folder_id: Some(rf.id),
                quality_profile_id: Some(std_profile.id),
                monitored: Some(true),
                tags: Vec::new(),
                search_on_add: Some(false),
                season_folder: Some(true),
            },
        )
        .await
        .unwrap();

    let episodes = mgr.episodes(added.library_id).await.unwrap();
    assert_eq!(episodes.len(), 3);
    assert_eq!(mgr.missing().await.unwrap().len(), 3);

    // Calendar query across Feb 2022 returns the airing Severance series item.
    let cal = mgr
        .calendar(
            Timestamp(1_643_673_600_000), // 2022-02-01
            Timestamp(1_646_092_800_000), // 2022-03-01
        )
        .await
        .unwrap();
    assert_eq!(cal.len(), 1);
    assert_eq!(cal[0].title, "Severance");

    // Write season-pack files (S01E01 + multi-episode S01E02-E03) with real EBML headers.
    let series_row = repo.series_by_tvdb_id(371_980).await.unwrap().unwrap();
    let s1_dir = PathBuf::from(&series_row.folder_path).join("Season 01");
    fs::create_dir_all(&s1_dir).unwrap();
    let ep1 = s1_dir.join("Severance - S01E01 - 1080p BluRay.mkv");
    let ep23 = s1_dir.join("Severance - S01E02-E03 - 1080p BluRay.mkv");
    let mkv_bytes = synthetic_mkv(
        "V_MPEGH/ISO/HEVC",
        1920,
        1080,
        false,
        "vie",
        &["vie", "eng"],
    );
    fs::write(&ep1, &mkv_bytes).unwrap();
    fs::write(&ep23, &mkv_bytes).unwrap();

    let ticket = mgr
        .request_import(&PlacedFiles {
            acquisition: AcquisitionId::new("acq-sev-s01").unwrap(),
            media: sev_ref.clone(),
            target: Target::Season { season: 1 },
            paths: vec![
                ep1.to_string_lossy().into_owned(),
                ep23.to_string_lossy().into_owned(),
            ],
        })
        .await
        .unwrap();
    assert_eq!(
        mgr.import_status(&ticket).await.unwrap(),
        ImportStatus::Imported
    );

    // All 3 episodes are now owned and Stremio present_episodes reports {1, 2, 3}.
    assert_eq!(mgr.missing().await.unwrap().len(), 0);
    let expected: HashSet<u32> = [1, 2, 3].into_iter().collect();
    assert_eq!(mgr.present_episodes(371_980, 1).await.unwrap(), expected);
    assert_eq!(mgr.present_episodes(95_396, 1).await.unwrap(), expected);

    // Verify embedded subtitles were recorded in SQLite for the series files.
    let series_subs = repo.subtitles_for_series(series_row.id).await.unwrap();
    assert_eq!(series_subs.len(), 4);

    // Toggle season monitoring & verify failed-history auto-blocklist failover.
    mgr.set_monitored(&MonitorScope::Season {
        library_id: added.library_id,
        season: 1,
        monitored: false,
    })
    .await
    .unwrap();
    let raw_eps = repo.episodes_for_series(series_row.id).await.unwrap();
    assert!(raw_eps.iter().all(|e| !e.monitored));

    let hist = mgr.history().await.unwrap();
    assert!(!hist.is_empty());
    mgr.resolve_failed_import(hist[0].id).await.unwrap();
    let blocklist = mgr.blocklist().await.unwrap();
    assert_eq!(blocklist.len(), 1);
    mgr.clear_blocklist().await.unwrap();
    assert!(mgr.blocklist().await.unwrap().is_empty());
}
