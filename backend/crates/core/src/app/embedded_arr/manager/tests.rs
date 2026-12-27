//! Comprehensive unit tests for [`EmbeddedLibraryManager`], [`FakeEmbeddedCatalogStore`],
//! and synchronous post-placement [`super::super::importer`].

use std::{
    collections::HashSet,
    path::Path,
    sync::{Arc, Mutex},
    time::Duration,
};

use async_trait::async_trait;

use crate::{
    domain::{
        acquisition::{Acquisition, AcquisitionState, Origin},
        event::Progress,
        ids::{AcquisitionId, ClientId, ProviderId},
        locator::{Locator, SensitiveUrl},
        media::{ExternalIds, MediaKind, MediaRef, Target},
        plan::{Executor, Plan, Transport},
        time::Timestamp,
        CoreError, ErrorClass,
    },
    ports::{
        metadata::{Genre, ReleaseDate},
        AcquisitionRepo, AddOptions, Clock, Collection, CommandTicket, DelayProfile, EpisodeInfo,
        FileOps, ImportOptions, ImportStatus, LibraryAdmin, LibraryKind, LibraryManager,
        LibraryPatch, MediaDetails, MonitorScope, PlacedFiles, QualityProfile, RemoveOptions,
        RenameScope, SearchTarget, SeasonDetails, SeasonInfo,
    },
    testing::{FakeClock, FakeFileOps, FakeMetadataProvider, InMemoryAcquisitionRepo},
};

use super::{
    super::store_port::{
        CatalogHistoryEntry, EmbeddedCatalogStore, FakeEmbeddedCatalogStore, HistoryEventType,
        WantedJob, WantedReason, WantedState, WantedTargetKind,
    },
    EmbeddedAutomationTrigger, EmbeddedLibraryManager,
};

#[derive(Default)]
struct FakeAutomation {
    searches: Mutex<Vec<(LibraryKind, i64, SearchTarget)>>,
    missing_searches: Mutex<Vec<(LibraryKind, bool)>>,
    tasks: Mutex<Vec<(LibraryKind, String)>>,
    grabs: Mutex<Vec<(LibraryKind, i64)>>,
}

#[async_trait]
impl EmbeddedAutomationTrigger for FakeAutomation {
    async fn trigger_search(
        &self,
        kind: LibraryKind,
        library_id: i64,
        _media: &MediaRef,
        target: &SearchTarget,
    ) -> Result<CommandTicket, CoreError> {
        self.searches
            .lock()
            .unwrap()
            .push((kind, library_id, target.clone()));
        Ok(CommandTicket(format!("auto-search:{library_id}")))
    }

    async fn trigger_search_missing(
        &self,
        kind: LibraryKind,
        cutoff: bool,
    ) -> Result<CommandTicket, CoreError> {
        self.missing_searches.lock().unwrap().push((kind, cutoff));
        Ok(CommandTicket(format!("auto-missing:{cutoff}")))
    }

    async fn trigger_task(
        &self,
        kind: LibraryKind,
        task_name: &str,
    ) -> Result<CommandTicket, CoreError> {
        self.tasks
            .lock()
            .unwrap()
            .push((kind, task_name.to_owned()));
        Ok(CommandTicket(format!("auto-task:{task_name}")))
    }

    async fn trigger_grab_held(
        &self,
        kind: LibraryKind,
        wanted_job_id: i64,
    ) -> Result<(), CoreError> {
        self.grabs.lock().unwrap().push((kind, wanted_job_id));
        Ok(())
    }
}

struct TestHarness {
    store: Arc<FakeEmbeddedCatalogStore>,
    fs: Arc<FakeFileOps>,
    clock: Arc<FakeClock>,
    meta: Arc<FakeMetadataProvider>,
    acqs: Arc<InMemoryAcquisitionRepo>,
    auto: Arc<FakeAutomation>,
    radarr: EmbeddedLibraryManager,
    sonarr: EmbeddedLibraryManager,
}

impl TestHarness {
    async fn new() -> Self {
        let store = Arc::new(FakeEmbeddedCatalogStore::with_seeded_defaults());
        let fs = Arc::new(FakeFileOps::new());
        let clock = Arc::new(FakeClock::new(Timestamp(1_781_481_600_000)));
        let meta = Arc::new(FakeMetadataProvider::new());
        let acqs = Arc::new(InMemoryAcquisitionRepo::new());
        let auto = Arc::new(FakeAutomation::default());

        let radarr = build_manager(
            LibraryKind::Radarr,
            &store,
            &fs,
            &clock,
            &meta,
            &acqs,
            &auto,
        );
        let sonarr = build_manager(
            LibraryKind::Sonarr,
            &store,
            &fs,
            &clock,
            &meta,
            &acqs,
            &auto,
        );

        radarr.add_root_folder("/movies").await.unwrap();
        sonarr.add_root_folder("/tv").await.unwrap();
        Self {
            store,
            fs,
            clock,
            meta,
            acqs,
            auto,
            radarr,
            sonarr,
        }
    }
}

fn build_manager(
    kind: LibraryKind,
    store: &Arc<FakeEmbeddedCatalogStore>,
    fs: &Arc<FakeFileOps>,
    clock: &Arc<FakeClock>,
    meta: &Arc<FakeMetadataProvider>,
    acqs: &Arc<InMemoryAcquisitionRepo>,
    auto: &Arc<FakeAutomation>,
) -> EmbeddedLibraryManager {
    EmbeddedLibraryManager::new(
        kind,
        Arc::clone(store) as Arc<dyn EmbeddedCatalogStore>,
        Arc::clone(fs) as Arc<dyn FileOps>,
    )
    .with_clock(Arc::clone(clock) as Arc<dyn Clock>)
    .with_metadata(Arc::clone(meta) as Arc<dyn crate::ports::MetadataProvider>)
    .with_acquisitions(Arc::clone(acqs) as Arc<dyn AcquisitionRepo>)
    .with_automation(Arc::clone(auto) as Arc<dyn EmbeddedAutomationTrigger>)
}

fn inception_ref() -> MediaRef {
    MediaRef {
        kind: MediaKind::Movie,
        ids: ExternalIds {
            tmdb: Some(27205),
            tvdb: None,
            imdb: Some("tt1375666".into()),
        },
        title: "Inception".into(),
        year: Some(2010),
    }
}

fn inception_details() -> MediaDetails {
    MediaDetails {
        media: inception_ref(),
        original_title: Some("Inception".into()),
        aliases: vec!["Kẻ Đánh Cắp Giấc Mơ".into()],
        overview: Some("Dream heist.".into()),
        poster: Some("/poster.jpg".into()),
        release_date: Some("2010-07-16".into()),
        vote_average: Some(8.8),
        runtime: Some(148),
        status: Some("Released".into()),
        genres: vec![Genre {
            id: 878,
            name: Some("Sci-Fi".into()),
        }],
        belongs_to_collection: Some(crate::ports::metadata::CollectionRef {
            id: 999,
            name: Some("Nolan Collection".into()),
            poster: None,
            backdrop: None,
        }),
        release_dates: vec![ReleaseDate {
            country: "US".into(),
            date: "2010-12-07".into(),
            kind: Some(4),
            certification: None,
        }],
        ..MediaDetails::default()
    }
}

fn severance_ref() -> MediaRef {
    MediaRef {
        kind: MediaKind::Series,
        ids: ExternalIds {
            tmdb: Some(95396),
            tvdb: Some(371980),
            imdb: Some("tt11280740".into()),
        },
        title: "Severance".into(),
        year: Some(2022),
    }
}

fn script_severance_metadata(meta: &FakeMetadataProvider, ep_count: u32) {
    meta.details.push(Ok(MediaDetails {
        media: severance_ref(),
        release_date: Some("2022-02-18".into()),
        vote_average: Some(8.7),
        status: Some("Continuing".into()),
        genres: vec![Genre {
            id: 18,
            name: Some("Drama".into()),
        }],
        seasons: vec![SeasonInfo {
            number: 1,
            episode_count: ep_count,
            name: Some("Season 1".into()),
            ..SeasonInfo::default()
        }],
        ..MediaDetails::default()
    }));
    meta.seasons.push(Ok(SeasonDetails {
        season: SeasonInfo {
            number: 1,
            episode_count: ep_count,
            ..SeasonInfo::default()
        },
        episodes: (1..=ep_count)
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
}

#[tokio::test]
async fn movie_add_lookup_all_and_calendar() {
    let h = TestHarness::new().await;
    assert_eq!(LibraryManager::kind(&h.radarr), LibraryKind::Radarr);
    assert_eq!(h.radarr.cache_ttl(), Duration::ZERO);
    assert!(h.radarr.all(LibraryKind::Sonarr).await.is_err());

    h.meta.details.push(Ok(inception_details()));
    let added = h
        .radarr
        .add(
            &inception_ref(),
            &AddOptions {
                tags: vec!["4k-fav".into()],
                search_on_add: Some(true),
                ..AddOptions::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(added.path.as_deref(), Some("/movies/Inception (2010)"));
    assert_eq!(added.tags, vec!["4k-fav".to_owned()]);
    assert_eq!(added.collection.as_ref().unwrap().name, "Nolan Collection");
    assert_eq!(h.auto.searches.lock().unwrap().len(), 1);

    let looked = h.radarr.lookup(&inception_ref()).await.unwrap().unwrap();
    assert_eq!(looked.library_id, added.library_id);
    assert_eq!(h.radarr.all(LibraryKind::Radarr).await.unwrap().len(), 1);
    assert!(h
        .radarr
        .episodes(added.library_id)
        .await
        .unwrap()
        .is_empty());

    let dec_start = Timestamp(1_291_161_600_000);
    let dec_end = Timestamp(1_293_753_600_000);
    assert_eq!(
        h.radarr.calendar(dec_start, dec_end).await.unwrap().len(),
        1
    );
}

#[tokio::test]
async fn movie_root_migration_bulk_ops_and_delete_with_files() {
    let h = TestHarness::new().await;
    h.meta.details.push(Ok(inception_details()));
    let added = h
        .radarr
        .add(&inception_ref(), &AddOptions::default())
        .await
        .unwrap();

    let fpath = "/movies/Inception (2010)/Inception.2010.1080p.WEB-DL.mkv";
    h.fs.add_file(fpath, 5_000_000);
    h.radarr
        .request_import(&PlacedFiles {
            acquisition: AcquisitionId::new("acq-m1").unwrap(),
            media: inception_ref(),
            target: Target::Movie,
            paths: vec![fpath.into()],
        })
        .await
        .unwrap();

    let rf2 = h.radarr.add_root_folder("/movies-archive").await.unwrap();
    let changed = h
        .radarr
        .bulk_update(
            &[added.library_id],
            &LibraryPatch {
                root_folder_id: Some(rf2.id),
                monitored: Some(false),
                ..LibraryPatch::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(changed, 1);

    let moved_path = "/movies-archive/Inception (2010)/Inception.2010.1080p.WEB-DL.mkv";
    assert!(h.fs.exists(Path::new(moved_path)).await.unwrap());
    assert!(!h.fs.exists(Path::new(fpath)).await.unwrap());

    let outcome = h
        .radarr
        .bulk_remove(
            &[added.library_id],
            &RemoveOptions {
                delete_files: true,
                add_import_list_exclusion: true,
            },
        )
        .await
        .unwrap();
    assert_eq!(outcome.files_removed, 1);
    assert!(!h.fs.exists(Path::new(moved_path)).await.unwrap());
    assert!(h.radarr.lookup(&inception_ref()).await.unwrap().is_none());
}

#[tokio::test]
async fn movie_import_idempotency_cutoff_upgrade_replacement_and_rename() {
    let h = TestHarness::new().await;
    h.meta.details.push(Ok(inception_details()));
    let item = h
        .radarr
        .add(&inception_ref(), &AddOptions::default())
        .await
        .unwrap();
    assert_eq!(h.radarr.missing().await.unwrap().len(), 1);

    let old_720p = "/movies/Inception (2010)/Inception.2010.720p.HDTV.mkv";
    h.fs.add_file(old_720p, 1_500_000_000);
    let placed_720 = PlacedFiles {
        acquisition: AcquisitionId::new("acq-720").unwrap(),
        media: inception_ref(),
        target: Target::Movie,
        paths: vec![old_720p.into()],
    };
    let ticket = h.radarr.request_import(&placed_720).await.unwrap();
    assert!(ticket.0.starts_with("embedded:files:"));
    assert_eq!(
        h.radarr.import_status(&ticket).await.unwrap(),
        ImportStatus::Imported
    );
    assert_eq!(h.radarr.request_import(&placed_720).await.unwrap(), ticket);
    assert_eq!(h.radarr.history().await.unwrap().len(), 1);
    assert!(h.radarr.missing().await.unwrap().is_empty());
    assert_eq!(h.radarr.cutoff().await.unwrap().len(), 1);

    let new_1080p = "/movies/Inception (2010)/Inception.2010.1080p.BluRay.x265.mkv";
    h.fs.add_file(new_1080p, 4_200_000_000);
    h.radarr
        .request_import(&PlacedFiles {
            acquisition: AcquisitionId::new("acq-1080").unwrap(),
            media: inception_ref(),
            target: Target::Movie,
            paths: vec![new_1080p.into()],
        })
        .await
        .unwrap();
    assert!(!h.fs.exists(Path::new(old_720p)).await.unwrap());
    assert!(h.fs.exists(Path::new(new_1080p)).await.unwrap());
    assert!(h.radarr.cutoff().await.unwrap().is_empty());
    assert_eq!(h.radarr.history().await.unwrap()[0].event_type, "upgraded");

    h.radarr
        .rename(&RenameScope::Movie {
            library_id: item.library_id,
        })
        .await
        .unwrap();
    assert!(h
        .fs
        .exists(Path::new("/movies/Inception (2010)/Inception (2010).mkv"))
        .await
        .unwrap());
}

#[tokio::test]
async fn series_add_season_pack_multi_episode_import_and_present_episodes() {
    let h = TestHarness::new().await;
    script_severance_metadata(&h.meta, 4);
    let series = h
        .sonarr
        .add(&severance_ref(), &AddOptions::default())
        .await
        .unwrap();
    assert_eq!(series.tvdb_id, Some(371980));
    assert_eq!(series.tmdb_id, Some(95396));
    assert_eq!(h.sonarr.episodes(series.library_id).await.unwrap().len(), 4);

    let p1 = "/tv/Severance (2022)/Season 1/Severance.S01E01.720p.HDTV.mkv";
    let p2 = "/tv/Severance (2022)/Season 1/Severance.S01E02.1080p.WEB-DL.mkv";
    let p34 = "/tv/Severance (2022)/Season 1/Severance.S01E03-E04.1080p.WEB-DL.mkv";
    h.fs.add_file(p1, 900_000_000);
    h.fs.add_file(p2, 1_800_000_000);
    h.fs.add_file(p34, 3_400_000_000);

    let ticket = h
        .sonarr
        .request_import(&PlacedFiles {
            acquisition: AcquisitionId::new("acq-pack-s1").unwrap(),
            media: severance_ref(),
            target: Target::Season { season: 1 },
            paths: vec![p1.into(), p2.into(), p34.into()],
        })
        .await
        .unwrap();
    assert_eq!(
        h.sonarr.import_status(&ticket).await.unwrap(),
        ImportStatus::Imported
    );

    let expected: HashSet<u32> = [1, 2, 3, 4].into_iter().collect();
    assert_eq!(
        h.sonarr.present_episodes(371980, 1).await.unwrap(),
        expected
    );
    assert_eq!(h.sonarr.present_episodes(95396, 1).await.unwrap(), expected);
    assert_eq!(h.sonarr.cutoff().await.unwrap().len(), 1);

    let p1_up = "/tv/Severance (2022)/Season 1/Severance.S01E01.1080p.WEB-DL.mkv";
    h.fs.add_file(p1_up, 1_900_000_000);
    h.sonarr
        .request_import(&PlacedFiles {
            acquisition: AcquisitionId::new("acq-s1e1-up").unwrap(),
            media: severance_ref(),
            target: Target::Episode {
                season: 1,
                episode: 1,
            },
            paths: vec![p1_up.into()],
        })
        .await
        .unwrap();
    assert!(!h.fs.exists(Path::new(p1)).await.unwrap());
    assert!(h.fs.exists(Path::new(p1_up)).await.unwrap());
    assert!(h.fs.exists(Path::new(p34)).await.unwrap());
    assert!(h.sonarr.cutoff().await.unwrap().is_empty());
}

#[tokio::test]
async fn series_monitoring_scopes_and_episode_search() {
    let h = TestHarness::new().await;
    script_severance_metadata(&h.meta, 4);
    let series = h
        .sonarr
        .add(&severance_ref(), &AddOptions::default())
        .await
        .unwrap();

    h.sonarr
        .set_monitored(&MonitorScope::Episodes {
            library_id: series.library_id,
            episodes: vec![(1, 4)],
            monitored: false,
        })
        .await
        .unwrap();
    assert_eq!(h.sonarr.missing().await.unwrap().len(), 3);

    h.sonarr
        .set_monitored(&MonitorScope::Season {
            library_id: series.library_id,
            season: 1,
            monitored: false,
        })
        .await
        .unwrap();
    assert!(h.sonarr.missing().await.unwrap().is_empty());

    h.sonarr
        .set_monitored(&MonitorScope::Season {
            library_id: series.library_id,
            season: 1,
            monitored: true,
        })
        .await
        .unwrap();
    assert_eq!(h.sonarr.missing().await.unwrap().len(), 4);

    h.sonarr
        .search(
            &severance_ref(),
            &SearchTarget::Episode {
                season: 1,
                episode: 2,
            },
        )
        .await
        .unwrap();
    let bad_ep = h
        .sonarr
        .search(
            &severance_ref(),
            &SearchTarget::Episode {
                season: 1,
                episode: 99,
            },
        )
        .await;
    assert_eq!(bad_ep.unwrap_err().class(), &ErrorClass::NotFound);
}

#[tokio::test]
async fn series_manual_import_refresh_and_remove_file() {
    let h = TestHarness::new().await;
    script_severance_metadata(&h.meta, 4);
    let series = h
        .sonarr
        .add(&severance_ref(), &AddOptions::default())
        .await
        .unwrap();

    h.fs.add_file("/incoming/Severance.S01E01.1080p.WEB-DL.mkv", 1_200_000);
    h.fs.add_file("/incoming/Severance.S01E01.srt", 40_000);
    h.fs.add_file("/incoming/sample.mkv", 5_000);
    let imported = h
        .sonarr
        .import_files(
            0,
            &ImportOptions {
                folder: Some("/incoming".into()),
                files: Vec::new(),
                upgrade: false,
            },
        )
        .await
        .unwrap();
    assert_eq!(imported.len(), 1);

    // Refresh discovers episode 5 while preserving S01E01's imported file.
    script_severance_metadata(&h.meta, 5);
    h.sonarr.refresh(series.library_id).await.unwrap();
    let eps = h.sonarr.episodes(series.library_id).await.unwrap();
    assert_eq!(eps.len(), 5);
    assert!(eps[0].has_file);

    let fid = eps[0].file_id.unwrap();
    h.sonarr.remove_file(0, fid).await.unwrap();
    assert!(!h.sonarr.episodes(series.library_id).await.unwrap()[0].has_file);
}

#[tokio::test]
async fn quality_profile_crud_and_in_use_deletion_guard() {
    let h = TestHarness::new().await;
    let profiles = h.radarr.quality_profiles().await.unwrap();
    assert_eq!(profiles.len(), 3);

    let custom_qp = h
        .radarr
        .save_quality_profile(&QualityProfile {
            id: 0,
            name: "Custom Anime 1080p".into(),
            items: vec!["WEBRip-1080p".into(), "BluRay-1080p".into()],
        })
        .await
        .unwrap();

    h.meta.details.push(Ok(inception_details()));
    let movie = h
        .radarr
        .add(
            &inception_ref(),
            &AddOptions {
                quality_profile_id: Some(custom_qp.id),
                ..AddOptions::default()
            },
        )
        .await
        .unwrap();

    let err = h
        .radarr
        .delete_quality_profile(custom_qp.id)
        .await
        .unwrap_err();
    assert_eq!(err.class(), &ErrorClass::Invalid);
    assert!(err.message().contains("in use"));

    h.radarr
        .update(
            movie.library_id,
            &LibraryPatch {
                quality_profile_id: Some(profiles[0].id),
                ..LibraryPatch::default()
            },
        )
        .await
        .unwrap();
    h.radarr.delete_quality_profile(custom_qp.id).await.unwrap();
}

#[tokio::test]
async fn saving_quality_profile_syncs_allowed_qualities_and_preserves_custom_formats() {
    let h = TestHarness::new().await;
    let profiles = h.radarr.quality_profiles().await.unwrap();
    let target = &profiles[0];
    let mut stored = h
        .store
        .get_quality_profile(target.id)
        .await
        .unwrap()
        .unwrap();
    let mut rules =
        crate::app::embedded_arr::profiles::ProfileRules::from_rules_json(&stored.rules_json)
            .unwrap_or_default();
    rules.custom_weights.viet_sub = 90;
    rules.custom_formats.push(
        crate::app::embedded_arr::profiles::CustomFormatRule {
            id: "cf-test".into(),
            name: "Test CF".into(),
            pattern: "TESTGRP".into(),
            negate: false,
            required: false,
            score: 40,
            clauses: Vec::new(),
        },
    );
    stored.rules_json = serde_json::to_string(&rules).unwrap();
    h.store
        .save_quality_profile(&stored, h.radarr.now_ms())
        .await
        .unwrap();

    let mut updated_items = target.items.clone();
    if !updated_items.iter().any(|i| i.eq_ignore_ascii_case("WEB-DL-2160p")) {
        updated_items.push("WEB-DL-2160p".into());
    }
    h.radarr
        .save_quality_profile(&QualityProfile {
            id: target.id,
            name: target.name.clone(),
            items: updated_items,
        })
        .await
        .unwrap();

    let after = h
        .store
        .get_quality_profile(target.id)
        .await
        .unwrap()
        .unwrap();
    let after_rules =
        crate::app::embedded_arr::profiles::ProfileRules::from_rules_json(&after.rules_json)
            .unwrap();
    assert!(after_rules
        .allowed_qualities
        .contains(&crate::app::embedded_arr::profiles::QualityRung::WebDl2160p));
    assert_eq!(after_rules.custom_weights.viet_sub, 90);
    assert!(after_rules.custom_formats.iter().any(|cf| cf.id == "cf-test"));
}

#[tokio::test]
async fn admin_delay_profiles_tags_collections_and_system_ops() {
    let h = TestHarness::new().await;
    h.meta.details.push(Ok(inception_details()));
    let movie = h
        .radarr
        .add(&inception_ref(), &AddOptions::default())
        .await
        .unwrap();

    let dp = h
        .radarr
        .save_delay_profile(&DelayProfile {
            id: 0,
            name: "Wait 30m".into(),
            delay_seconds: 1800,
            preferred_protocol: "debrid_direct".into(),
        })
        .await
        .unwrap();
    h.radarr.delete_delay_profile(dp.id).await.unwrap();

    let tag = h.radarr.add_tag("vietsub").await.unwrap();
    assert_eq!(
        h.radarr.rename_tag(tag.id, "vietdub").await.unwrap().label,
        "vietdub"
    );
    h.radarr.remove_tag(tag.id).await.unwrap();

    let cols = h.radarr.collections().await.unwrap();
    assert_eq!(cols.len(), 1);
    let updated_col = h
        .radarr
        .update_collection(&Collection {
            id: cols[0].id,
            title: "Christopher Nolan Essentials".into(),
            tmdb_id: cols[0].tmdb_id,
            movie_ids: vec![movie.library_id],
        })
        .await
        .unwrap();
    assert_eq!(updated_col.title, "Christopher Nolan Essentials");
    assert_eq!(
        h.radarr
            .bulk_update_collections(&[cols[0].id])
            .await
            .unwrap(),
        1
    );

    assert!(!h.radarr.disk_space().await.unwrap().is_empty());
    assert!(h.radarr.health().await.unwrap().is_empty());
    assert!(!h.radarr.status().await.unwrap().version.is_empty());
    assert_eq!(h.radarr.tasks().await.unwrap().len(), 5);
    h.radarr.run_task("rss_sync").await.unwrap();
    assert!(h.radarr.run_task("shutdown").await.is_err());
}

#[tokio::test]
async fn admin_queue_projection_held_grab_and_remove_from_queue() {
    let h = TestHarness::new().await;
    h.meta.details.push(Ok(inception_details()));
    let movie = h
        .radarr
        .add(&inception_ref(), &AddOptions::default())
        .await
        .unwrap();

    let acq = Acquisition {
        id: AcquisitionId::new("acq-dl-1").unwrap(),
        origin: Origin::Ui,
        title: "Inception.2010.2160p.WEB-DL.VietDub.mkv".into(),
        media: Some(inception_ref()),
        target: Some(Target::Movie),
        locator: Locator::HostedFile {
            url: SensitiveUrl::new("https://example.test/inception.mkv"),
        },
        state: AcquisitionState::Downloading,
        progress: Some(Progress {
            done_bytes: 500,
            total_bytes: Some(1_000),
            bytes_per_sec: 100,
        }),
        files: Vec::new(),
        plan: Plan::new(vec![Executor::Engine {
            client: ClientId::new("engine").unwrap(),
            resolver: ProviderId::new("fshare").unwrap(),
            transport: Transport::Http,
        }])
        .unwrap(),
        error: None,
        created_at: h.clock.now(),
        updated_at: h.clock.now(),
        batch_id: None,
        batch_name: None,
    };
    h.acqs.insert(&acq).await.unwrap();

    let now_ms = h.clock.now().millis();
    let held = h
        .store
        .upsert_wanted_job(
            &WantedJob {
                target_key: "movie:held-test".into(),
                kind: WantedTargetKind::Movie,
                movie_id: Some(movie.library_id),
                reason: WantedReason::Missing,
                state: WantedState::Held,
                eligible_at: now_ms,
                next_search_at: now_ms,
                held_candidate_json: Some(r#"{"title":"Inception.2010.1080p.Torrent"}"#.into()),
                hold_until_ms: Some(now_ms + 60_000),
                ..WantedJob::default()
            },
            now_ms,
        )
        .await
        .unwrap();

    let q = h.radarr.queue().await.unwrap();
    assert_eq!(q.len(), 2);
    let dl_row = q.iter().find(|i| i.status == "downloading").unwrap();
    assert_eq!(dl_row.eta, 5);
    h.radarr.grab(held.id).await.unwrap();
    assert_eq!(h.auto.grabs.lock().unwrap().len(), 1);
    h.radarr.remove_from_queue(dl_row.id).await.unwrap();
}

#[tokio::test]
async fn admin_failed_import_blocklist_failover_and_search_missing() {
    let h = TestHarness::new().await;
    h.meta.details.push(Ok(inception_details()));
    let movie = h
        .radarr
        .add(&inception_ref(), &AddOptions::default())
        .await
        .unwrap();
    let now_ms = h.clock.now().millis();

    let failed_hist = h
        .store
        .append_history(
            &CatalogHistoryEntry {
                id: 0,
                kind: LibraryKind::Radarr,
                movie_id: Some(movie.library_id),
                series_id: None,
                season_number: None,
                episode_number: None,
                event_type: HistoryEventType::Failed,
                release_title: "Inception.2010.BAD.CAM.mkv".into(),
                quality_name: Some("CAM".into()),
                score: Some(10),
                source_id: None,
                dedupe_key: Some("btih:deadbeef00".into()),
                info_hash: Some("deadbeef00".into()),
                acquisition_id: None,
                file_path: None,
                message: Some("Corrupt container header".into()),
                created_at: now_ms,
            },
            now_ms,
        )
        .await
        .unwrap();

    h.radarr
        .resolve_failed_import(failed_hist.id)
        .await
        .unwrap();
    let bl = h.radarr.blocklist().await.unwrap();
    assert_eq!(bl.len(), 1);
    assert!(h
        .store
        .is_blocklisted(Some("btih:deadbeef00"), None, now_ms)
        .await
        .unwrap());
    h.radarr.remove_blocklist(bl[0].id).await.unwrap();
    assert!(h.radarr.blocklist().await.unwrap().is_empty());

    h.radarr.search_missing(false).await.unwrap();
    assert_eq!(
        *h.auto.missing_searches.lock().unwrap(),
        vec![(LibraryKind::Radarr, false)]
    );
}

#[tokio::test]
async fn same_torrent_imports_later_episode_with_distinct_path_ticket() {
    let h = TestHarness::new().await;
    script_severance_metadata(&h.meta, 2);
    h.sonarr
        .add(&severance_ref(), &AddOptions::default())
        .await
        .unwrap();
    let first = "/tv/Severance (2022)/Season 1/Severance.S01E01.1080p.WEB-DL.mkv";
    let second = "/tv/Severance (2022)/Season 1/Severance.S01E02.1080p.WEB-DL.mkv";
    h.fs.add_file(first, 1_200_000);
    h.fs.add_file(second, 1_200_000);
    let mut placed = PlacedFiles {
        acquisition: AcquisitionId::new("one-shared-torrent").unwrap(),
        media: severance_ref(),
        target: Target::Season { season: 1 },
        paths: vec![first.into()],
    };
    let first_ticket = h.sonarr.request_import(&placed).await.unwrap();
    placed.paths = vec![second.into()];
    let second_ticket = h.sonarr.request_import(&placed).await.unwrap();
    assert_ne!(first_ticket, second_ticket);
    assert_eq!(
        h.sonarr.import_status(&first_ticket).await.unwrap(),
        ImportStatus::Imported
    );
    assert_eq!(
        h.sonarr.import_status(&second_ticket).await.unwrap(),
        ImportStatus::Imported
    );
    assert_eq!(
        h.sonarr.request_import(&placed).await.unwrap(),
        second_ticket
    );
}

#[tokio::test]
async fn adding_collection_member_links_only_existing_verified_movies_without_search() {
    let h = TestHarness::new().await;
    let options = AddOptions {
        monitored: Some(false),
        search_on_add: Some(false),
        ..Default::default()
    };
    let a = inception_ref();
    let added_a = h.radarr.add(&a, &options).await.unwrap();
    let mut nonmember = a.clone();
    nonmember.ids.tmdb = Some(11);
    nonmember.title = "Nolan Collection".into(); // Names are never membership evidence.
    h.radarr.add(&nonmember, &options).await.unwrap();
    let before = h
        .store
        .get_movie_by_tmdb(a.ids.tmdb.unwrap())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(before.collection_id, None);

    let mut b = a.clone();
    b.ids.tmdb = Some(22);
    b.title = "Second Movie".into();
    let mut details = inception_details();
    details.media = b.clone();
    h.meta.details.push(Ok(details.clone()));
    let summary = |media| crate::ports::MediaSummary {
        media,
        original_title: None,
        overview: None,
        poster: None,
        backdrop: None,
        release_date: None,
        rating: None,
        genre_ids: Vec::new(),
    };
    let mut absent = a.clone();
    absent.ids.tmdb = Some(33);
    let page = crate::ports::Page {
        items: vec![summary(a.clone()), summary(b.clone()), summary(absent)],
        page: 1,
        total_pages: 1,
        header: None,
    };
    h.meta.pages.push(Ok(page.clone()));
    let bus = Arc::new(crate::app::events::EventBus::new(8, 8));
    let mut events = bus.receiver();
    let radarr = build_manager(
        LibraryKind::Radarr,
        &h.store,
        &h.fs,
        &h.clock,
        &h.meta,
        &h.acqs,
        &h.auto,
    )
    .with_event_bus(bus);
    let added_b = radarr.add(&b, &options).await.unwrap();
    let event = events.try_recv().unwrap();
    assert_eq!(event.topic, crate::domain::event::Topic::Acquisition);
    assert_eq!(
        event.event,
        crate::domain::event::DomainEvent::SettingsChanged {
            section: "library_collections".into()
        }
    );
    let collection = h.store.list_collections().await.unwrap()[0].id;
    assert_eq!(added_b.collection.as_ref().unwrap().tmdb_id, 999);
    let after = h
        .store
        .get_movie_by_tmdb(a.ids.tmdb.unwrap())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(after.collection_id, Some(collection));
    assert_eq!(after.monitored, before.monitored);
    assert_eq!(after.root_folder_id, before.root_folder_id);
    assert_eq!(after.quality_profile_id, before.quality_profile_id);
    assert_eq!(after.tags, before.tags);
    assert_eq!(
        h.radarr.lookup(&a).await.unwrap().unwrap().library_id,
        added_a.library_id
    );
    assert_eq!(
        h.store
            .get_movie_by_tmdb(11)
            .await
            .unwrap()
            .unwrap()
            .collection_id,
        None
    );
    assert!(h.store.get_movie_by_tmdb(33).await.unwrap().is_none());
    assert_eq!(h.store.list_movies().await.unwrap().len(), 3);
    assert!(h.auto.searches.lock().unwrap().is_empty());

    h.meta.details.push(Ok(details));
    h.meta.pages.push(Ok(page));
    h.radarr.refresh(added_b.library_id).await.unwrap();
    assert_eq!(
        h.store.list_collections().await.unwrap()[0].movie_ids.len(),
        2
    );
    assert_eq!(h.store.list_movies().await.unwrap().len(), 3);
    let calls = h.meta.discover_calls.calls();
    assert!(calls
        .iter()
        .all(|q| q.kind == MediaKind::Movie && q.list == "collection" && q.source_id == Some(999)));
}

#[tokio::test]
async fn collection_discovery_outage_keeps_known_movie_add_successful() {
    let h = TestHarness::new().await;
    h.meta.details.push(Ok(inception_details()));
    h.meta
        .pages
        .push(Err(CoreError::unavailable("provider offline")));
    let movie = h
        .radarr
        .add(
            &inception_ref(),
            &AddOptions {
                monitored: Some(false),
                search_on_add: Some(false),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert!(movie.collection.is_some());
    assert_eq!(h.store.list_movies().await.unwrap().len(), 1);
    assert!(h.auto.searches.lock().unwrap().is_empty());
}

#[tokio::test]
async fn per_title_refresh_reconciles_consolidated_series_and_movie_preserving_metadata() {
    use crate::{
        app::embedded_arr::store_port::{
            CatalogEpisode, CatalogFile, CatalogMediaKind, CatalogMovie, CatalogSeason,
            CatalogSeries, EmbeddedCatalogStore, FakeEmbeddedCatalogStore,
        },
        ports::subtitles::{
            CatalogSubtitleRecord, InMemorySubtitleCatalogStore, SubtitleCatalogStore,
        },
    };

    let store = Arc::new(FakeEmbeddedCatalogStore::with_seeded_defaults());
    let sub_store = Arc::new(InMemorySubtitleCatalogStore::new());
    let files = Arc::new(FakeFileOps::new());
    let clock = Arc::new(FakeClock::new(Timestamp(20_000)));

    let tv_root = store
        .add_root_folder(LibraryKind::Sonarr, "/data/media/tv", 1_000)
        .await
        .unwrap();
    let mv_root = store
        .add_root_folder(LibraryKind::Radarr, "/data/media/movies", 1_000)
        .await
        .unwrap();

    let series = store
        .insert_series(
            &CatalogSeries {
                tvdb_id: 270915,
                tmdb_id: Some(60574),
                title: "Peaky Blinders".to_owned(),
                title_folded: "peaky blinders".to_owned(),
                year: Some(2013),
                root_folder_id: tv_root.id,
                folder_path: "/data/media/tv/Peaky Blinders".to_owned(),
                season_folder: true,
                quality_profile_id: 1,
                monitored: true,
                ..CatalogSeries::default()
            },
            &[CatalogSeason {
                series_id: 0,
                season_number: 6,
                monitored: true,
                ..CatalogSeason::default()
            }],
            &[CatalogEpisode {
                season_number: 6,
                episode_number: 1,
                title: "Black Day".to_owned(),
                monitored: true,
                ..CatalogEpisode::default()
            }],
            1_000,
        )
        .await
        .unwrap();

    let old_ep = "/data/media/tv/Peaky Blinders (2013)/Season 6/Peaky Blinders (2013) - S06E01.mkv";
    let old_sub =
        "/data/media/tv/Peaky Blinders (2013)/Season 6/Peaky Blinders (2013) - S06E01.vi.srt";
    let new_ep = "/data/media/tv/Peaky Blinders/Season 6/Peaky Blinders (2013) - S06E01.mkv";
    let new_sub = "/data/media/tv/Peaky Blinders/Season 6/Peaky Blinders (2013) - S06E01.vi.srt";

    let ep_file = store
        .register_episode_file(
            series.id,
            &[(6, 1)],
            &CatalogFile {
                kind: CatalogMediaKind::Episode,
                relative_path: "Peaky Blinders (2013) - S06E01.mkv".to_owned(),
                absolute_path: old_ep.to_owned(),
                size_bytes: 2_500_000_000,
                quality_name: "bluray-1080p".to_owned(),
                quality_score: 130,
                original_release: Some("Peaky.Blinders.S06.1080p.BluRay.x264-CARVED".to_owned()),
                acquisition_id: Some("acq-peaky-s6".to_owned()),
                ..CatalogFile::default()
            },
            true,
            5_000,
        )
        .await
        .unwrap()
        .stored;
    let sub_rec = sub_store
        .upsert_subtitle(
            &CatalogSubtitleRecord {
                id: 0,
                file_id: ep_file.id,
                language: "vi".to_owned(),
                format: "srt".to_owned(),
                path: Some(old_sub.to_owned()),
                provider: Some("subdl".to_owned()),
                score: 118,
                hearing_impaired: false,
                forced: false,
                created_at: 5_500,
            },
            5_500,
        )
        .await
        .unwrap();

    let movie = store
        .save_movie(
            &CatalogMovie {
                tmdb_id: 70841,
                title: "Doraemon: Nobita's Dinosaur".to_owned(),
                title_folded: "doraemon nobitas dinosaur".to_owned(),
                year: Some(2006),
                root_folder_id: mv_root.id,
                folder_path: "/data/media/movies/Doraemon - Nobita's Dinosaur (2006)".to_owned(),
                quality_profile_id: 1,
                monitored: true,
                ..CatalogMovie::default()
            },
            1_000,
        )
        .await
        .unwrap();
    let old_mv = "/data/media/movies/Doraemon_ Nobita's Dinosaur (2006)/Doraemon_ Nobita's Dinosaur (2006).mkv";
    let new_mv = "/data/media/movies/Doraemon - Nobita's Dinosaur (2006)/Doraemon_ Nobita's Dinosaur (2006).mkv";
    let mv_file = store
        .register_movie_file(
            movie.id,
            &CatalogFile {
                kind: CatalogMediaKind::Movie,
                relative_path: "Doraemon_ Nobita's Dinosaur (2006).mkv".to_owned(),
                absolute_path: old_mv.to_owned(),
                size_bytes: 1_800_000_000,
                quality_name: "bluray-1080p".to_owned(),
                quality_score: 130,
                original_release: Some("Doraemon.2006.1080p.BluRay-TRiM.mkv".to_owned()),
                acquisition_id: Some("acq-doraemon-18".to_owned()),
                ..CatalogFile::default()
            },
            true,
            6_000,
        )
        .await
        .unwrap()
        .stored;

    files.add_file(new_ep, 2_500_000_000);
    files.add_file(new_sub, 35_000);
    files.add_file(new_mv, 1_800_000_000);

    let sonarr = EmbeddedLibraryManager::new(LibraryKind::Sonarr, store.clone(), files.clone())
        .with_clock(clock.clone())
        .with_subtitle_store(sub_store.clone());
    let radarr = EmbeddedLibraryManager::new(LibraryKind::Radarr, store.clone(), files.clone())
        .with_clock(clock)
        .with_subtitle_store(sub_store.clone());

    sonarr.refresh(series.id).await.unwrap();
    radarr.refresh(movie.id).await.unwrap();

    let healed_ep = store.get_file(ep_file.id).await.unwrap().unwrap();
    assert_eq!(healed_ep.id, ep_file.id);
    assert_eq!(healed_ep.absolute_path, new_ep);
    assert_eq!(
        healed_ep.relative_path,
        "Season 6/Peaky Blinders (2013) - S06E01.mkv"
    );
    assert_eq!(healed_ep.quality_name, "bluray-1080p");
    assert_eq!(healed_ep.quality_score, 130);
    assert_eq!(
        healed_ep.original_release.as_deref(),
        Some("Peaky.Blinders.S06.1080p.BluRay.x264-CARVED")
    );
    assert_eq!(healed_ep.acquisition_id.as_deref(), Some("acq-peaky-s6"));
    assert_eq!(healed_ep.imported_at, 5_000);

    let eps = store.list_episodes(series.id).await.unwrap();
    assert!(eps[0].has_file);
    assert!(eps[0].cutoff_met);

    let healed_sub = sub_store
        .list_subtitles_for_file(ep_file.id)
        .await
        .unwrap()
        .into_iter()
        .find(|s| s.id == sub_rec.id)
        .unwrap();
    assert_eq!(healed_sub.path.as_deref(), Some(new_sub));
    assert_eq!(healed_sub.provider.as_deref(), Some("subdl"));
    assert_eq!(healed_sub.score, 118);

    let healed_mv = store.get_file(mv_file.id).await.unwrap().unwrap();
    assert_eq!(healed_mv.id, mv_file.id);
    assert_eq!(healed_mv.absolute_path, new_mv);
    assert_eq!(healed_mv.quality_name, "bluray-1080p");
    assert_eq!(healed_mv.acquisition_id.as_deref(), Some("acq-doraemon-18"));
    assert_eq!(healed_mv.imported_at, 6_000);

    // Zero spurious wanted_jobs and zero bogus imported history rows.
    assert!(store.list_wanted_jobs(None).await.unwrap().is_empty());
    assert!(store.list_history(LibraryKind::Sonarr, 50).await.unwrap().is_empty());
    assert!(store.list_history(LibraryKind::Radarr, 50).await.unwrap().is_empty());
}

#[test]
fn canonical_movie_filename_avoids_double_year_and_formats_colons() {
    use super::expected_movie_relative_path;
    use crate::app::embedded_arr::store_port::CatalogMovie;

    let bluey_movie = CatalogMovie {
        title: "Bluey (2018)".to_owned(),
        year: Some(2018),
        ..CatalogMovie::default()
    };
    assert_eq!(
        expected_movie_relative_path(&bluey_movie, "/movies/raw.mkv"),
        "Bluey (2018).mkv"
    );

    let doraemon = CatalogMovie {
        title: "Doraemon: Nobita's Dinosaur".to_owned(),
        year: Some(2006),
        ..CatalogMovie::default()
    };
    assert_eq!(
        expected_movie_relative_path(&doraemon, "/movies/Doraemon_ Nobita's Dinosaur (2006).mkv"),
        "Doraemon - Nobita's Dinosaur (2006).mkv"
    );

    let no_year = CatalogMovie {
        title: "The Walking Dead: Dead City".to_owned(),
        year: None,
        ..CatalogMovie::default()
    };
    assert_eq!(
        expected_movie_relative_path(&no_year, "/movies/source.MP4"),
        "The Walking Dead - Dead City.mp4"
    );
}

#[test]
fn canonical_episode_relpath_avoids_double_year_and_formats_colons() {
    use super::expected_episode_relative_path;
    use crate::app::embedded_arr::store_port::{CatalogEpisode, CatalogSeries};

    let bluey = CatalogSeries {
        title: "Bluey (2018)".to_owned(),
        year: Some(2018),
        season_folder: true,
        ..CatalogSeries::default()
    };
    let ep1 = CatalogEpisode {
        season_number: 1,
        episode_number: 5,
        ..CatalogEpisode::default()
    };
    assert_eq!(
        expected_episode_relative_path(&bluey, &[&ep1], "/tv/Bluey (2018)/Season 1/raw.mkv"),
        "Season 1/Bluey (2018) - S01E05.mkv"
    );

    let dead_city = CatalogSeries {
        title: "The Walking Dead: Dead City".to_owned(),
        year: Some(2023),
        season_folder: true,
        ..CatalogSeries::default()
    };
    let s2e1 = CatalogEpisode {
        season_number: 2,
        episode_number: 1,
        ..CatalogEpisode::default()
    };
    let s2e2 = CatalogEpisode {
        season_number: 2,
        episode_number: 2,
        ..CatalogEpisode::default()
    };
    assert_eq!(
        expected_episode_relative_path(&dead_city, &[&s2e1, &s2e2], "/tv/raw.mkv"),
        "Season 2/The Walking Dead - Dead City (2023) - S02E01-E02.mkv"
    );

    let flat_dead_city = CatalogSeries {
        season_folder: false,
        ..dead_city
    };
    assert_eq!(
        expected_episode_relative_path(&flat_dead_city, &[&s2e1], "/tv/raw.mp4"),
        "The Walking Dead - Dead City (2023) - S02E01.mp4"
    );
}
