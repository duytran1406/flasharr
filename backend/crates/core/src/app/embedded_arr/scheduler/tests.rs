//! Deterministic unit test suite for [`EmbeddedArrScheduler`] and all 5 automation loops.

use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc, Mutex,
    },
    time::Duration,
};

use async_trait::async_trait;

use crate::{
    app::{
        embedded_arr::{
            manager::EmbeddedLibraryManager,
            profiles::SourceTier,
            store_port::{
                CatalogDelayProfile, CatalogEpisode, CatalogMovie, CatalogSeason, CatalogSeries,
                EmbeddedCatalogStore, FakeEmbeddedCatalogStore, HistoryEventType, WantedJob,
                WantedReason, WantedState, WantedTargetKind,
            },
        },
        events::EventBus,
        settings::{LibrarySettings, SettingsService},
        subtitles::{FakeSidecarWriter, FakeSubtitleProvider, SubtitleService},
    },
    domain::{
        acquisition::AcquisitionState,
        event::{DomainEvent, Topic},
        ids::{AcquisitionId, ProviderId, SourceId},
        info_hash::InfoHash,
        locator::{Locator, SensitiveUrl, TorrentSource},
        media::{ExternalIds, MediaKind, MediaRef, Target},
        release::CacheState,
        time::Timestamp,
        CoreError,
    },
    ports::{
        catalog::{CatalogIndex, CatalogItem},
        subtitles::{
            InMemorySubtitleCatalogStore, SubtitleCandidate, SubtitlePayload, SubtitleProvider,
        },
        AddOptions, CacheStatus, EpisodeInfo, LibraryAdmin, LibraryKind, LibraryManager,
        MediaDetails, PlacedFiles, RawCandidate, SearchCaps, SeasonDetails, SeasonInfo,
    },
    testing::{
        FakeCacheChecker, FakeClock, FakeFileOps, FakeMetadataProvider, FakeSearchSource,
        InMemoryCatalogIndex, InMemorySettingsRepo,
    },
};

use super::{
    AutomatedCandidate, AutomatedGrabRequest, AutomatedGrabSubmitter, AutomatedSearchExecutor,
    AutomatedSearchRequest, EmbeddedArrScheduler, InMemoryRssSeenStore, MediaServerNotification,
    MediaServerNotifier, PortSearchExecutor, RawRssItem, RssFeedPoller, RssSeenStore,
    SchedulerConfig, SubtitleAndMediaServerHook, SEVEN_DAYS_MS,
};

const T0_MS: i64 = 1_781_481_600_000;
const HASH_A: &str = "0123456789abcdef0123456789abcdef01234567";
const HASH_B: &str = "fedcba9876543210fedcba9876543210fedcba98";
const HASH_C: &str = "1111222233334444555566667777888899990000";

#[derive(Default)]
struct FakeGrabSubmitter {
    seq: AtomicUsize,
    grabs: Mutex<Vec<(AcquisitionId, AutomatedGrabRequest)>>,
}

impl FakeGrabSubmitter {
    fn recorded(&self) -> Vec<(AcquisitionId, AutomatedGrabRequest)> {
        self.grabs.lock().unwrap().clone()
    }
}

#[async_trait]
impl AutomatedGrabSubmitter for FakeGrabSubmitter {
    async fn submit_grab(
        &self,
        request: &AutomatedGrabRequest,
    ) -> Result<AcquisitionId, CoreError> {
        let n = self.seq.fetch_add(1, Ordering::SeqCst) + 1;
        let id = AcquisitionId::new(format!("acq-{n}"))?;
        self.grabs
            .lock()
            .unwrap()
            .push((id.clone(), request.clone()));
        Ok(id)
    }
}

struct FakeRssPoller {
    items: Mutex<Vec<RawRssItem>>,
    polls: AtomicUsize,
}

impl FakeRssPoller {
    fn new(items: Vec<RawRssItem>) -> Self {
        Self {
            items: Mutex::new(items),
            polls: AtomicUsize::new(0),
        }
    }

    fn set_items(&self, items: Vec<RawRssItem>) {
        *self.items.lock().unwrap() = items;
    }
}

#[async_trait]
impl RssFeedPoller for FakeRssPoller {
    async fn poll_feeds(&self) -> Result<Vec<RawRssItem>, CoreError> {
        self.polls.fetch_add(1, Ordering::SeqCst);
        Ok(self.items.lock().unwrap().clone())
    }
}

type SearchResponder =
    Box<dyn Fn(&AutomatedSearchRequest) -> Vec<AutomatedCandidate> + Send + Sync>;

struct ScriptedSearchExecutor {
    requests: Mutex<Vec<AutomatedSearchRequest>>,
    responder: SearchResponder,
}

impl ScriptedSearchExecutor {
    fn new(
        f: impl Fn(&AutomatedSearchRequest) -> Vec<AutomatedCandidate> + Send + Sync + 'static,
    ) -> Self {
        Self {
            requests: Mutex::new(Vec::new()),
            responder: Box::new(f),
        }
    }

    fn requests(&self) -> Vec<AutomatedSearchRequest> {
        self.requests.lock().unwrap().clone()
    }
}

#[async_trait]
impl AutomatedSearchExecutor for ScriptedSearchExecutor {
    async fn search(
        &self,
        request: &AutomatedSearchRequest,
    ) -> Result<Vec<AutomatedCandidate>, CoreError> {
        self.requests.lock().unwrap().push(request.clone());
        Ok((self.responder)(request))
    }
}

#[derive(Default)]
struct FakeMediaServer {
    updates: Mutex<Vec<MediaServerNotification>>,
}

impl FakeMediaServer {
    fn updates(&self) -> Vec<MediaServerNotification> {
        self.updates.lock().unwrap().clone()
    }
}

#[async_trait]
impl MediaServerNotifier for FakeMediaServer {
    async fn notify_imported(&self, updates: &[MediaServerNotification]) -> Result<(), CoreError> {
        self.updates.lock().unwrap().extend_from_slice(updates);
        Ok(())
    }
}

fn fshare_locator(code: &str) -> Locator {
    Locator::HostedFile {
        url: SensitiveUrl::new(format!("https://www.fshare.vn/file/{code}")),
    }
}

fn ddl_locator(slug: &str) -> Locator {
    Locator::HostedFile {
        url: SensitiveUrl::new(format!("https://cdn.example.org/dl/{slug}.mkv")),
    }
}

fn torrent_locator(hash_hex: &str) -> Locator {
    let hash = InfoHash::parse(hash_hex).unwrap();
    Locator::Torrent {
        info_hash: Some(hash),
        source: TorrentSource::Magnet {
            uri: SensitiveUrl::new(format!("magnet:?xt=urn:btih:{hash_hex}")),
        },
    }
}

async fn seed_movie(
    store: &FakeEmbeddedCatalogStore,
    tmdb_id: u32,
    title: &str,
    year: u16,
    profile_id: i64,
    delay_profile_id: Option<i64>,
) -> CatalogMovie {
    let rf = store
        .list_root_folders(LibraryKind::Radarr)
        .await
        .unwrap()
        .into_iter()
        .next();
    let rf_id = match rf {
        Some(existing) => existing.id,
        None => {
            store
                .add_root_folder(LibraryKind::Radarr, "/movies", T0_MS)
                .await
                .unwrap()
                .id
        }
    };
    store
        .save_movie(
            &CatalogMovie {
                tmdb_id,
                title: title.to_owned(),
                title_folded: title.to_ascii_lowercase(),
                year: Some(year),
                status: "released".to_owned(),
                minimum_availability: "released".to_owned(),
                root_folder_id: rf_id,
                folder_path: format!("/movies/{title} ({year})"),
                quality_profile_id: profile_id,
                delay_profile_id,
                monitored: true,
                ..CatalogMovie::default()
            },
            T0_MS,
        )
        .await
        .unwrap()
}

async fn ensure_root_folder(
    store: &FakeEmbeddedCatalogStore,
    kind: LibraryKind,
    path: &str,
) -> i64 {
    if let Some(existing) = store
        .list_root_folders(kind)
        .await
        .unwrap()
        .into_iter()
        .next()
    {
        return existing.id;
    }
    store.add_root_folder(kind, path, T0_MS).await.unwrap().id
}

async fn seed_movie_wanted(
    store: &FakeEmbeddedCatalogStore,
    movie_id: i64,
    state: WantedState,
    eligible_at: i64,
    next_search_at: i64,
) {
    store
        .upsert_wanted_job(
            &WantedJob {
                target_key: format!("movie:{movie_id}"),
                kind: WantedTargetKind::Movie,
                movie_id: Some(movie_id),
                reason: WantedReason::Missing,
                state,
                eligible_at,
                next_search_at,
                ..WantedJob::default()
            },
            T0_MS,
        )
        .await
        .unwrap();
}

async fn seed_series_with_episodes(
    store: &FakeEmbeddedCatalogStore,
    tvdb_id: u32,
    title: &str,
    ep_specs: &[(u32, u32, Option<i64>)],
) -> (CatalogSeries, Vec<CatalogEpisode>) {
    let rf_id = ensure_root_folder(store, LibraryKind::Sonarr, "/tv").await;
    let seasons = vec![CatalogSeason {
        series_id: 0,
        season_number: 1,
        monitored: true,
        poster: None,
        overview: None,
    }];
    let episodes: Vec<CatalogEpisode> = ep_specs
        .iter()
        .map(|&(sn, ep, air_ms)| CatalogEpisode {
            season_number: sn,
            episode_number: ep,
            title: format!("Episode {ep}"),
            air_date_ms: air_ms,
            monitored: true,
            ..CatalogEpisode::default()
        })
        .collect();
    let series = store
        .insert_series(
            &CatalogSeries {
                tvdb_id,
                title: title.to_owned(),
                title_folded: title.to_ascii_lowercase(),
                year: Some(2024),
                series_type: "standard".to_owned(),
                status: "continuing".to_owned(),
                root_folder_id: rf_id,
                folder_path: format!("/tv/{title} (2024)"),
                season_folder: true,
                quality_profile_id: 1,
                monitored: true,
                ..CatalogSeries::default()
            },
            &seasons,
            &episodes,
            T0_MS,
        )
        .await
        .unwrap();
    seed_episode_wanted_jobs(store, series.id, ep_specs).await;
    let stored_eps = store.list_episodes(series.id).await.unwrap();
    (series, stored_eps)
}

async fn seed_episode_wanted_jobs(
    store: &FakeEmbeddedCatalogStore,
    series_id: i64,
    ep_specs: &[(u32, u32, Option<i64>)],
) {
    for &(sn, ep, air_ms) in ep_specs {
        let eligible_at = air_ms.unwrap_or(T0_MS);
        let state = if eligible_at > T0_MS {
            WantedState::WaitingAirDate
        } else {
            WantedState::Wanted
        };
        store
            .upsert_wanted_job(
                &WantedJob {
                    target_key: format!("ep:{series_id}:{sn}:{ep}"),
                    kind: WantedTargetKind::Episode,
                    series_id: Some(series_id),
                    season_number: Some(sn),
                    episode_number: Some(ep),
                    reason: WantedReason::Missing,
                    state,
                    eligible_at,
                    next_search_at: T0_MS,
                    ..WantedJob::default()
                },
                T0_MS,
            )
            .await
            .unwrap();
    }
}

// ---------------------------------------------------------------------------
// 1. Air-Date Gate Promotion
// ---------------------------------------------------------------------------

#[tokio::test]
async fn air_date_gate_promotes_due_movies_and_episodes_only() {
    let store = Arc::new(FakeEmbeddedCatalogStore::with_seeded_defaults());
    let clock = Arc::new(FakeClock::new(Timestamp(T0_MS)));
    let m_due = seed_movie(&store, 101, "Released Movie", 2026, 1, None).await;
    let m_future = seed_movie(&store, 102, "Future Movie", 2027, 1, None).await;

    store
        .upsert_wanted_job(
            &WantedJob {
                target_key: format!("movie:{}", m_due.id),
                kind: WantedTargetKind::Movie,
                movie_id: Some(m_due.id),
                reason: WantedReason::Missing,
                state: WantedState::WaitingAirDate,
                eligible_at: T0_MS,
                next_search_at: T0_MS + 90_000,
                ..WantedJob::default()
            },
            T0_MS,
        )
        .await
        .unwrap();
    store
        .upsert_wanted_job(
            &WantedJob {
                target_key: format!("movie:{}", m_future.id),
                kind: WantedTargetKind::Movie,
                movie_id: Some(m_future.id),
                reason: WantedReason::Missing,
                state: WantedState::WaitingAirDate,
                eligible_at: T0_MS + 600_000,
                next_search_at: T0_MS + 600_000,
                ..WantedJob::default()
            },
            T0_MS,
        )
        .await
        .unwrap();

    let sched = EmbeddedArrScheduler::new(store.clone(), clock.clone())
        .with_config(SchedulerConfig::for_tests());

    let rep1 = sched.tick_gates().await.unwrap();
    assert_eq!(rep1.promoted_air_date, 1);

    let jobs1 = store.list_wanted_jobs(None).await.unwrap();
    let due_job = jobs1.iter().find(|j| j.movie_id == Some(m_due.id)).unwrap();
    let fut_job = jobs1
        .iter()
        .find(|j| j.movie_id == Some(m_future.id))
        .unwrap();
    assert_eq!(due_job.state, WantedState::Wanted);
    assert_eq!(due_job.next_search_at, T0_MS);
    assert_eq!(fut_job.state, WantedState::WaitingAirDate);

    clock.advance(Duration::from_secs(600));
    let rep2 = sched.tick_gates().await.unwrap();
    assert_eq!(rep2.promoted_air_date, 1);
    let jobs2 = store.list_wanted_jobs(None).await.unwrap();
    assert!(jobs2.iter().all(|j| j.state == WantedState::Wanted));
}

// ---------------------------------------------------------------------------
// 2. Delay Profile Hold + Gates Expiry Promotion
// ---------------------------------------------------------------------------

#[tokio::test]
async fn delay_profile_holds_native_torrent_and_gates_loop_promotes_expired_hold() {
    let store = Arc::new(FakeEmbeddedCatalogStore::with_seeded_defaults());
    let clock = Arc::new(FakeClock::new(Timestamp(T0_MS)));
    let dp = store
        .save_delay_profile(
            &CatalogDelayProfile {
                id: 0,
                name: "Hold Torrents 5m".to_owned(),
                preferred_protocol: "debrid_direct".to_owned(),
                delay_seconds: 300,
                ..CatalogDelayProfile::default()
            },
            T0_MS,
        )
        .await
        .unwrap();
    let movie = seed_movie(&store, 202, "Arrival", 2016, 1, Some(dp.id)).await;
    seed_movie_wanted(&store, movie.id, WantedState::Wanted, T0_MS, T0_MS).await;

    let search = Arc::new(ScriptedSearchExecutor::new(|_| {
        vec![AutomatedCandidate::build(
            "c1",
            "nyaa",
            "Arrival.2016.1080p.WEB-DL.H264-GRP",
            torrent_locator(HASH_A),
            Some(4 * 1024 * 1024 * 1024),
            Some(40),
            CacheState::NotCached,
        )
        .unwrap()]
    }));
    let grabs = Arc::new(FakeGrabSubmitter::default());
    let sched = EmbeddedArrScheduler::new(store.clone(), clock.clone())
        .with_config(SchedulerConfig::for_tests())
        .with_search_executor(search)
        .with_grab_submitter(grabs.clone());

    let w_rep = sched.tick_wanted().await.unwrap();
    assert_eq!(w_rep.held, 1);
    assert_eq!(w_rep.grabbed, 0);
    assert!(grabs.recorded().is_empty());

    let held_job = store
        .list_wanted_jobs(None)
        .await
        .unwrap()
        .into_iter()
        .next()
        .unwrap();
    assert_eq!(held_job.state, WantedState::Held);
    assert_eq!(held_job.hold_until_ms, Some(T0_MS + 300_000));
    assert!(held_job
        .held_candidate_json
        .as_deref()
        .unwrap()
        .contains("Arrival.2016.1080p.WEB-DL.H264-GRP"));

    // Not yet expired at +120s.
    clock.advance(Duration::from_secs(120));
    assert_eq!(sched.tick_gates().await.unwrap().grabbed_held, 0);

    // Expired at +300s -> promoted and grabbed!
    clock.advance(Duration::from_secs(180));
    let g_rep = sched.tick_gates().await.unwrap();
    assert_eq!(g_rep.promoted_held, 1);
    assert_eq!(g_rep.grabbed_held, 1);
    assert_eq!(grabs.recorded().len(), 1);

    let grabbed_job = store
        .list_wanted_jobs(None)
        .await
        .unwrap()
        .into_iter()
        .next()
        .unwrap();
    assert_eq!(grabbed_job.state, WantedState::Grabbed);
    assert_eq!(grabbed_job.active_acq_id.as_deref(), Some("acq-1"));
}

// ---------------------------------------------------------------------------
// 3. RSS Unseen Grab (FshareVip > NativeTorrent) + Seen Deduplication
// ---------------------------------------------------------------------------

#[tokio::test]
async fn rss_unseen_item_grabs_best_source_tier_and_deduplicates_seen_guids() {
    let store = Arc::new(FakeEmbeddedCatalogStore::with_seeded_defaults());
    let clock = Arc::new(FakeClock::new(Timestamp(T0_MS)));
    let movie = seed_movie(&store, 603, "The Matrix", 1999, 1, None).await;
    store
        .upsert_wanted_job(
            &WantedJob {
                target_key: format!("movie:{}", movie.id),
                kind: WantedTargetKind::Movie,
                movie_id: Some(movie.id),
                reason: WantedReason::Missing,
                state: WantedState::Wanted,
                eligible_at: T0_MS,
                next_search_at: T0_MS,
                ..WantedJob::default()
            },
            T0_MS,
        )
        .await
        .unwrap();

    let poller = Arc::new(FakeRssPoller::new(vec![
        RawRssItem::new(
            "torznab-main",
            "guid-matrix-bt",
            "The.Matrix.1999.1080p.WEB-DL.x264-TOR",
            torrent_locator(HASH_A),
        )
        .with_size_bytes(5_000_000_000)
        .with_seeders(200),
        RawRssItem::new(
            "fshare-rss",
            "guid-matrix-fshare",
            "The.Matrix.1999.1080p.WEB-DL.x264-FSH",
            fshare_locator("MATRIXVIP1"),
        )
        .with_size_bytes(5_000_000_000),
    ]));
    let grabs = Arc::new(FakeGrabSubmitter::default());
    let sched = EmbeddedArrScheduler::new(store.clone(), clock)
        .with_config(SchedulerConfig::for_tests())
        .with_rss_poller(poller)
        .with_grab_submitter(grabs.clone());

    let rep1 = sched.tick_rss().await.unwrap();
    assert_eq!(rep1.polled_items, 2);
    assert_eq!(rep1.skipped_seen, 0);
    assert_eq!(rep1.grabbed, 1);

    let recorded = grabs.recorded();
    assert_eq!(recorded.len(), 1);
    assert_eq!(recorded[0].1.source_tier, SourceTier::FshareVip);
    assert_eq!(
        recorded[0].1.release_title,
        "The.Matrix.1999.1080p.WEB-DL.x264-FSH"
    );

    // Second pass with identical RSS feed skips seen GUIDs without re-parsing or grabbing.
    let rep2 = sched.tick_rss().await.unwrap();
    assert_eq!(rep2.polled_items, 2);
    assert_eq!(rep2.skipped_seen, 2);
    assert_eq!(rep2.grabbed, 0);
    assert_eq!(grabs.recorded().len(), 1);
}

// ---------------------------------------------------------------------------
// 4. RSS Seen 7-Day Pruning
// ---------------------------------------------------------------------------

#[tokio::test]
async fn rss_seen_prunes_entries_older_than_seven_days() {
    let store = Arc::new(FakeEmbeddedCatalogStore::with_seeded_defaults());
    let clock = Arc::new(FakeClock::new(Timestamp(T0_MS)));
    let seen = Arc::new(InMemoryRssSeenStore::new());
    seen.mark_seen("nyaa", "stale-guid", T0_MS).await.unwrap();
    seen.mark_seen("nyaa", "fresh-guid", T0_MS + 4 * 86_400_000)
        .await
        .unwrap();

    clock.advance(Duration::from_millis((SEVEN_DAYS_MS + 60_000) as u64));

    let poller = Arc::new(FakeRssPoller::new(Vec::new()));
    let sched = EmbeddedArrScheduler::new(store, clock)
        .with_config(SchedulerConfig::for_tests())
        .with_rss_seen_store(seen.clone())
        .with_rss_poller(poller);

    let rep = sched.tick_rss().await.unwrap();
    assert_eq!(rep.pruned_seen, 1);
    assert!(!seen.is_seen("nyaa", "stale-guid").await.unwrap());
    assert!(seen.is_seen("nyaa", "fresh-guid").await.unwrap());
}

// ---------------------------------------------------------------------------
// 5. RSS Debrid Cache Enrichment Supersedes Held Native Torrent
// ---------------------------------------------------------------------------

#[tokio::test]
async fn rss_enriches_torbox_debrid_cache_and_supersedes_held_native_torrent() {
    let store = Arc::new(FakeEmbeddedCatalogStore::with_seeded_defaults());
    let clock = Arc::new(FakeClock::new(Timestamp(T0_MS)));
    let dp = store
        .save_delay_profile(
            &CatalogDelayProfile {
                id: 0,
                name: "Prefer Debrid".to_owned(),
                preferred_protocol: "debrid_direct".to_owned(),
                delay_seconds: 600,
                ..CatalogDelayProfile::default()
            },
            T0_MS,
        )
        .await
        .unwrap();
    let movie = seed_movie(&store, 707, "Blade Runner 2049", 2017, 1, Some(dp.id)).await;
    seed_movie_wanted(&store, movie.id, WantedState::Wanted, T0_MS, T0_MS).await;

    // First: an uncached torrent on RSS enters Held state.
    let poller = Arc::new(FakeRssPoller::new(vec![RawRssItem::new(
        "torznab-1",
        "guid-uncached",
        "Blade.Runner.2049.2017.1080p.WEB-DL.x264",
        torrent_locator(HASH_A),
    )
    .with_size_bytes(6_000_000_000)]));

    let cache_checker = Arc::new(FakeCacheChecker::new(
        ProviderId::new("torbox").unwrap(),
        50,
    ));
    cache_checker.results.set_default(Ok(vec![CacheStatus {
        hash: InfoHash::parse(HASH_B).unwrap(),
        cached: true,
        files: Vec::new(),
    }]));

    let grabs = Arc::new(FakeGrabSubmitter::default());
    let sched = EmbeddedArrScheduler::new(store.clone(), clock)
        .with_config(SchedulerConfig::for_tests())
        .with_rss_poller(poller.clone())
        .with_cache_checker(cache_checker)
        .with_grab_submitter(grabs.clone());

    let r1 = sched.tick_rss().await.unwrap();
    assert_eq!(r1.held, 1);
    assert_eq!(r1.grabbed, 0);

    // Next RSS poll brings a TorBox-cached torrent (`HASH_B`) -> immediate grab!
    poller.set_items(vec![RawRssItem::new(
        "torznab-1",
        "guid-cached",
        "Blade.Runner.2049.2017.1080p.WEB-DL.x265",
        torrent_locator(HASH_B),
    )
    .with_size_bytes(6_000_000_000)]);

    let r2 = sched.tick_rss().await.unwrap();
    assert_eq!(r2.grabbed, 1);
    let recorded = grabs.recorded();
    assert_eq!(recorded.len(), 1);
    assert_eq!(recorded[0].1.source_tier, SourceTier::CachedDebrid);
    assert_eq!(
        recorded[0].1.cache_hint.as_ref().map(ProviderId::as_str),
        Some("torbox")
    );
}

// ---------------------------------------------------------------------------
// 6. RSS Anime Episode + Vietnamese VIP Preferred Cutoff-Unmet Upgrade
// ---------------------------------------------------------------------------

#[tokio::test]
async fn rss_matches_anime_plain_episode_and_cutoff_unmet_vietdub_upgrade() {
    let store = Arc::new(FakeEmbeddedCatalogStore::with_seeded_defaults());
    let clock = Arc::new(FakeClock::new(Timestamp(T0_MS)));

    // Profile 3 in seeded defaults is "Vietnamese VIP Preferred" (cutoff_custom_score = 80).
    let vi_profile_id = store
        .list_quality_profiles(LibraryKind::Radarr)
        .await
        .unwrap()
        .into_iter()
        .find(|p| p.name == "Vietnamese VIP Preferred")
        .unwrap()
        .id;
    let movie = seed_movie(&store, 808, "Interstellar", 2014, vi_profile_id, None).await;
    seed_cutoff_unmet_movie(&store, movie.id, "Interstellar (2014)").await;

    // Also seed anime series "Frieren" wanting S01E05.
    let (_series, _) =
        seed_series_with_episodes(&store, 909, "Frieren", &[(1, 5, Some(T0_MS))]).await;

    let poller = Arc::new(FakeRssPoller::new(vec![
        RawRssItem::new(
            "fshare-rss",
            "guid-interstellar-vi",
            "Interstellar.2014.2160p.WEB-DL.DV.VietDub.HEVC.mkv",
            fshare_locator("INTERVI4K"),
        )
        .with_size_bytes(18_000_000_000),
        RawRssItem::new(
            "subsplease",
            "guid-frieren-05",
            "[SubsPlease] Frieren - 05 (1080p) [ABCD1234].mkv",
            torrent_locator(HASH_C),
        )
        .with_size_bytes(1_400_000_000),
    ]));
    let grabs = Arc::new(FakeGrabSubmitter::default());
    let sched = EmbeddedArrScheduler::new(store, clock)
        .with_config(SchedulerConfig::for_tests())
        .with_rss_poller(poller)
        .with_grab_submitter(grabs.clone());

    let rep = sched.tick_rss().await.unwrap();
    assert_eq!(rep.grabbed, 2);
    assert_eq!(grabs.recorded().len(), 2);
}

// ---------------------------------------------------------------------------
// 7. Instant Fshare `on_catalog_synced` Zero-Network FTS5 Delta Grab
// ---------------------------------------------------------------------------

#[tokio::test]
async fn on_catalog_synced_runs_instant_zero_network_fshare_fts5_grab() {
    let store = Arc::new(FakeEmbeddedCatalogStore::with_seeded_defaults());
    let clock = Arc::new(FakeClock::new(Timestamp(T0_MS)));
    let movie = seed_movie(&store, 693134, "Dune Part Two", 2024, 1, None).await;
    store
        .upsert_wanted_job(
            &WantedJob {
                target_key: format!("movie:{}", movie.id),
                kind: WantedTargetKind::Movie,
                movie_id: Some(movie.id),
                reason: WantedReason::Missing,
                state: WantedState::Wanted,
                eligible_at: T0_MS,
                next_search_at: T0_MS + 1_800_000, // even if next scheduled search is 30m later!
                ..WantedJob::default()
            },
            T0_MS,
        )
        .await
        .unwrap();

    let catalog = Arc::new(InMemoryCatalogIndex::new());
    catalog
        .upsert(&[CatalogItem {
            source_item_id: "FSHDUNE2".to_owned(),
            source_id: SourceId::new("fshare-folders").unwrap(),
            name: "Dune.Part.Two.2024.1080p.BluRay.x265-VIP.mkv".to_owned(),
            locator: fshare_locator("FSHDUNE2"),
            size_bytes: Some(10_000_000_000),
            is_folder: false,
        }])
        .await
        .unwrap();

    // Remote tracker source that would fail if ever queried during `on_catalog_synced`.
    let remote_spy = Arc::new(
        FakeSearchSource::new(SourceId::new("remote-tracker").unwrap()).with_caps(SearchCaps {
            movies: true,
            episodes: true,
            season_packs: true,
            needs_external_ids: false,
        }),
    );
    remote_spy
        .results
        .set_default(Err(CoreError::unavailable("must not touch network")));

    let exec = Arc::new(
        PortSearchExecutor::new()
            .with_catalog_index(catalog.clone())
            .with_sources(vec![remote_spy.clone()]),
    );
    let grabs = Arc::new(FakeGrabSubmitter::default());
    let sched = EmbeddedArrScheduler::new(store.clone(), clock)
        .with_config(SchedulerConfig::for_tests())
        .with_catalog_index(catalog)
        .with_search_executor(exec)
        .with_grab_submitter(grabs.clone());

    let delta = sched.on_catalog_synced().await.unwrap();
    assert_eq!(delta.inspected_targets, 1);
    assert_eq!(delta.grabbed, 1);
    assert_eq!(
        remote_spy.calls.count(),
        0,
        "on_catalog_synced must make zero network tracker calls"
    );

    let recorded = grabs.recorded();
    assert_eq!(recorded.len(), 1);
    assert_eq!(recorded[0].1.source_tier, SourceTier::FshareVip);

    let hist = store.list_history(LibraryKind::Radarr, 10).await.unwrap();
    assert_eq!(hist.len(), 1);
    assert_eq!(hist[0].event_type, HistoryEventType::Grabbed);
}

// ---------------------------------------------------------------------------
// 8. >= 3 Missing Aired Episodes Grouped into Single `Target::Season` Pack Grab
// ---------------------------------------------------------------------------

#[tokio::test]
async fn wanted_loop_groups_three_or_more_missing_episodes_into_single_season_pack_grab() {
    let store = Arc::new(FakeEmbeddedCatalogStore::with_seeded_defaults());
    let clock = Arc::new(FakeClock::new(Timestamp(T0_MS)));
    let (series, _) = seed_series_with_episodes(
        &store,
        371_980,
        "Severance",
        &[
            (1, 1, Some(T0_MS - 86_400_000)),
            (1, 2, Some(T0_MS - 86_400_000)),
            (1, 3, Some(T0_MS - 86_400_000)),
            (1, 4, Some(T0_MS)),
            (1, 5, Some(T0_MS + 86_400_000)), // future unaired
        ],
    )
    .await;

    let search = Arc::new(ScriptedSearchExecutor::new(|req| match req.target {
        Target::Season { season: 1 } => vec![AutomatedCandidate::build(
            "pack-1",
            "fshare",
            "Severance.S01.1080p.ATVP.WEB-DL.DDP5.1.H.265",
            fshare_locator("SEVS01PACK"),
            Some(24_000_000_000),
            None,
            CacheState::Unknown,
        )
        .unwrap()],
        _ => Vec::new(),
    }));
    let grabs = Arc::new(FakeGrabSubmitter::default());
    let sched = EmbeddedArrScheduler::new(store.clone(), clock)
        .with_config(SchedulerConfig::for_tests())
        .with_search_executor(search.clone())
        .with_grab_submitter(grabs.clone());

    let rep = sched.tick_wanted().await.unwrap();
    assert_eq!(rep.claimed_jobs, 4);
    assert_eq!(rep.season_pack_searches, 1);
    assert_eq!(rep.episode_or_movie_searches, 0);
    assert_eq!(rep.grabbed, 1);

    let reqs = search.requests();
    assert_eq!(reqs.len(), 1);
    assert_eq!(reqs[0].target, Target::Season { season: 1 });

    let jobs = store
        .list_wanted_jobs(Some(LibraryKind::Sonarr))
        .await
        .unwrap();
    for ep in 1..=4 {
        let j = jobs.iter().find(|j| j.episode_number == Some(ep)).unwrap();
        assert_eq!(j.state, WantedState::Grabbed);
        assert_eq!(j.active_acq_id.as_deref(), Some("acq-1"));
    }
    let e5 = jobs.iter().find(|j| j.episode_number == Some(5)).unwrap();
    assert_eq!(e5.state, WantedState::WaitingAirDate);
    assert_eq!(series.title, "Severance");
}

// ---------------------------------------------------------------------------
// 9. >= 3 Missing Episodes Falls Back to `Target::Episode` When No Season Pack Exists
// ---------------------------------------------------------------------------

#[tokio::test]
async fn wanted_loop_falls_back_to_individual_episodes_when_no_season_pack_exists() {
    let store = Arc::new(FakeEmbeddedCatalogStore::with_seeded_defaults());
    let clock = Arc::new(FakeClock::new(Timestamp(T0_MS)));
    let _ = seed_series_with_episodes(
        &store,
        400_100,
        "Andor",
        &[
            (1, 1, Some(T0_MS)),
            (1, 2, Some(T0_MS)),
            (1, 3, Some(T0_MS)),
        ],
    )
    .await;

    let search = Arc::new(ScriptedSearchExecutor::new(|req| match req.target {
        // Even if a tracker returns a single S01E01 file for a Season query,
        // `is_valid_season_pack` rejects single episodes and falls back cleanly!
        Target::Season { season: 1 } => vec![AutomatedCandidate::build(
            "not-a-pack",
            "eztv",
            "Andor.S01E01.1080p.WEB-DL.x265",
            torrent_locator(HASH_A),
            Some(2_000_000_000),
            Some(50),
            CacheState::Unknown,
        )
        .unwrap()],
        Target::Episode { season: 1, episode } => vec![AutomatedCandidate::build(
            &format!("ep-{episode}"),
            "fshare",
            &format!("Andor.S01E{episode:02}.1080p.WEB-DL.x265.mkv"),
            fshare_locator(&format!("ANDORE0{episode}")),
            Some(2_500_000_000),
            None,
            CacheState::Unknown,
        )
        .unwrap()],
        _ => Vec::new(),
    }));
    let grabs = Arc::new(FakeGrabSubmitter::default());
    let sched = EmbeddedArrScheduler::new(store, clock)
        .with_config(SchedulerConfig::for_tests())
        .with_search_executor(search.clone())
        .with_grab_submitter(grabs.clone());

    let rep = sched.tick_wanted().await.unwrap();
    assert_eq!(rep.season_pack_searches, 1);
    assert_eq!(rep.episode_or_movie_searches, 3);
    assert_eq!(rep.grabbed, 3);
    assert_eq!(grabs.recorded().len(), 3);
}

// ---------------------------------------------------------------------------
// 10. < 3 Missing Episodes Skips Season Pack Search
// ---------------------------------------------------------------------------

#[tokio::test]
async fn wanted_loop_does_not_group_fewer_than_three_missing_episodes() {
    let store = Arc::new(FakeEmbeddedCatalogStore::with_seeded_defaults());
    let clock = Arc::new(FakeClock::new(Timestamp(T0_MS)));
    let _ = seed_series_with_episodes(
        &store,
        400_200,
        "Silo",
        &[(1, 1, Some(T0_MS)), (1, 2, Some(T0_MS))],
    )
    .await;

    let search = Arc::new(ScriptedSearchExecutor::new(|_| Vec::new()));
    let sched = EmbeddedArrScheduler::new(store.clone(), clock)
        .with_config(SchedulerConfig::for_tests())
        .with_search_executor(search.clone());

    let rep = sched.tick_wanted().await.unwrap();
    assert_eq!(rep.season_pack_searches, 0);
    assert_eq!(rep.episode_or_movie_searches, 2);
    assert_eq!(rep.rescheduled, 2);

    // Rescheduled back to `Wanted` with backoff, never stranded in `Searching`.
    let jobs = store.list_wanted_jobs(None).await.unwrap();
    assert!(jobs
        .iter()
        .all(|j| j.state == WantedState::Wanted && j.next_search_at > T0_MS));
}

// ---------------------------------------------------------------------------
// 11. Failed Acquisition Event -> Auto-Blocklist + Failover Grab of 2nd-Best Candidate
// ---------------------------------------------------------------------------

#[tokio::test]
async fn failed_acquisition_event_auto_blocklists_and_failover_grabs_second_best_candidate() {
    let store = Arc::new(FakeEmbeddedCatalogStore::with_seeded_defaults());
    let clock = Arc::new(FakeClock::new(Timestamp(T0_MS)));
    let bus = Arc::new(EventBus::new(32, 32));
    let movie = seed_movie(&store, 155, "The Dark Knight", 2008, 1, None).await;
    seed_movie_wanted(&store, movie.id, WantedState::Wanted, T0_MS, T0_MS).await;

    let search = build_failover_two_tier_search();
    let grabs = Arc::new(FakeGrabSubmitter::default());
    let sched = Arc::new(
        EmbeddedArrScheduler::new(store.clone(), clock)
            .with_config(SchedulerConfig::for_tests())
            .with_event_bus(bus.clone())
            .with_search_executor(search)
            .with_grab_submitter(grabs.clone()),
    );

    let (stop_tx, stop_rx) = tokio::sync::oneshot::channel::<()>();
    let loop_handle = tokio::spawn(Arc::clone(&sched).run_acquisition_event_loop(async move {
        let _ = stop_rx.await;
    }));
    tokio::task::yield_now().await;

    assert_eq!(sched.tick_wanted().await.unwrap().grabbed, 1);
    assert_eq!(grabs.recorded()[0].1.source_tier, SourceTier::FshareVip);

    bus.publish(
        Topic::Acquisition,
        DomainEvent::AcquisitionChanged {
            id: AcquisitionId::new("acq-1").unwrap(),
            state: AcquisitionState::Failed,
            progress: None,
            step_index: 0,
            step_total: 1,
            files: Vec::new(),
            fallback_reason: Some("Fshare file deleted upstream".to_owned()),
        },
    );
    for _ in 0..20 {
        if grabs.recorded().len() >= 2 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    let _ = stop_tx.send(());
    loop_handle.await.unwrap();

    assert_failover_outcome(&store, &grabs).await;
}

fn build_failover_two_tier_search() -> Arc<ScriptedSearchExecutor> {
    Arc::new(ScriptedSearchExecutor::new(|_| {
        let best_fshare = AutomatedCandidate::build(
            "cand-fshare",
            "fshare",
            "The.Dark.Knight.2008.1080p.BluRay.x264-DEAD.mkv",
            fshare_locator("DEADLINK01"),
            Some(9_000_000_000),
            None,
            CacheState::Unknown,
        )
        .unwrap();
        let second_debrid = AutomatedCandidate::build(
            "cand-debrid",
            "torznab",
            "The.Dark.Knight.2008.1080p.BluRay.x264-GOOD.mkv",
            torrent_locator(HASH_B),
            Some(9_000_000_000),
            Some(85),
            CacheState::Cached {
                provider: ProviderId::new("torbox").unwrap(),
            },
        )
        .unwrap();
        vec![best_fshare, second_debrid]
    }))
}

async fn assert_failover_outcome(store: &FakeEmbeddedCatalogStore, grabs: &FakeGrabSubmitter) {
    let dead_key = fshare_locator("DEADLINK01").dedupe_key();
    assert!(store
        .is_blocklisted(Some(&dead_key), None, T0_MS)
        .await
        .unwrap());

    let all_grabs = grabs.recorded();
    assert_eq!(all_grabs.len(), 2);
    assert_eq!(all_grabs[0].0.as_str(), "acq-1");
    assert_eq!(all_grabs[1].0.as_str(), "acq-2");
    assert_eq!(all_grabs[1].1.source_tier, SourceTier::CachedDebrid);
    assert!(all_grabs[1].1.release_title.contains("GOOD"));

    let hist = store.list_history(LibraryKind::Radarr, 10).await.unwrap();
    let events: Vec<HistoryEventType> = hist.iter().map(|h| h.event_type).collect();
    assert!(events.contains(&HistoryEventType::Failed));
    assert_eq!(
        events
            .iter()
            .filter(|&&e| e == HistoryEventType::Grabbed)
            .count(),
        2
    );

    let job = store
        .list_wanted_jobs(None)
        .await
        .unwrap()
        .into_iter()
        .next()
        .unwrap();
    assert_eq!(job.state, WantedState::Grabbed);
    assert_eq!(job.reason, WantedReason::RetryAfterFail);
    assert_eq!(job.active_acq_id.as_deref(), Some("acq-2"));
}

// ---------------------------------------------------------------------------
// 12. Failed Season-Pack Acquisition Resets All Covered Episode Jobs & Blocklists Hash
// ---------------------------------------------------------------------------

#[tokio::test]
async fn failed_season_pack_acquisition_resets_all_grouped_episodes_for_failover() {
    let store = Arc::new(FakeEmbeddedCatalogStore::with_seeded_defaults());
    let clock = Arc::new(FakeClock::new(Timestamp(T0_MS)));
    let _ = seed_series_with_episodes(
        &store,
        500_300,
        "Fallout",
        &[
            (1, 1, Some(T0_MS)),
            (1, 2, Some(T0_MS)),
            (1, 3, Some(T0_MS)),
        ],
    )
    .await;

    let search = Arc::new(ScriptedSearchExecutor::new(|_| {
        vec![AutomatedCandidate::build(
            "pack-bt",
            "nyaa",
            "Fallout.S01.1080p.AMZN.WEB-DL.H265",
            torrent_locator(HASH_A),
            Some(18_000_000_000),
            Some(30),
            CacheState::Unknown,
        )
        .unwrap()]
    }));
    let grabs = Arc::new(FakeGrabSubmitter::default());
    let mut cfg = SchedulerConfig::for_tests();
    cfg.auto_failover_grab = false;

    let sched = EmbeddedArrScheduler::new(store.clone(), clock)
        .with_config(cfg)
        .with_search_executor(search)
        .with_grab_submitter(grabs);

    assert_eq!(sched.tick_wanted().await.unwrap().grabbed, 1);

    sched
        .handle_acquisition_event(&DomainEvent::AcquisitionChanged {
            id: AcquisitionId::new("acq-1").unwrap(),
            state: AcquisitionState::Failed,
            progress: None,
            step_index: 0,
            step_total: 1,
            files: Vec::new(),
            fallback_reason: Some("corrupt swarm".to_owned()),
        })
        .await
        .unwrap();

    assert!(store
        .is_blocklisted(None, Some(HASH_A), T0_MS)
        .await
        .unwrap());

    let jobs = store
        .list_wanted_jobs(Some(LibraryKind::Sonarr))
        .await
        .unwrap();
    assert_eq!(jobs.len(), 3);
    for job in jobs {
        assert_eq!(job.state, WantedState::Wanted);
        assert_eq!(job.reason, WantedReason::RetryAfterFail);
        assert!(job.active_acq_id.is_none());
        assert_eq!(job.next_search_at, T0_MS);
    }
}

// ---------------------------------------------------------------------------
// 13. Completed Acquisition -> PostImportHook (Bazarr-lite `vi`/`en` + MediaServer)
// ---------------------------------------------------------------------------

#[tokio::test]
async fn completed_acquisition_event_fires_post_import_subtitle_and_mediaserver_hook() {
    let store = Arc::new(FakeEmbeddedCatalogStore::with_seeded_defaults());
    let clock = Arc::new(FakeClock::new(Timestamp(T0_MS)));
    let fs = Arc::new(FakeFileOps::new());
    let bus = Arc::new(EventBus::new(32, 32));

    let radarr = EmbeddedLibraryManager::new(LibraryKind::Radarr, store.clone(), fs.clone())
        .with_clock(clock.clone());
    radarr.add_root_folder("/movies").await.unwrap();

    let movie_ref = MediaRef {
        kind: MediaKind::Movie,
        ids: ExternalIds {
            tmdb: Some(27205),
            tvdb: None,
            imdb: Some("tt1375666".to_owned()),
        },
        title: "Inception".to_owned(),
        year: Some(2010),
    };
    radarr
        .add(&movie_ref, &AddOptions::default())
        .await
        .unwrap();

    let placed_path = "/movies/Inception (2010)/Inception (2010).mkv";
    fs.add_file(placed_path, 8_000_000_000);
    let acq_id = AcquisitionId::new("acq-import-99").unwrap();
    radarr
        .request_import(&PlacedFiles {
            acquisition: acq_id.clone(),
            media: movie_ref,
            target: Target::Movie,
            paths: vec![placed_path.to_owned()],
        })
        .await
        .unwrap();

    let (sub_svc, writer) = build_fake_bazarr_service(store.clone(), fs, clock.clone());
    let media_server = Arc::new(FakeMediaServer::default());
    let hook = Arc::new(SubtitleAndMediaServerHook::new(
        Some(sub_svc),
        Some(media_server.clone()),
    ));
    let sched = Arc::new(
        EmbeddedArrScheduler::new(store, clock)
            .with_config(SchedulerConfig::for_tests())
            .with_event_bus(bus)
            .with_post_import_hook(hook),
    );

    let completed_ev = DomainEvent::AcquisitionChanged {
        id: acq_id,
        state: AcquisitionState::Completed,
        progress: None,
        step_index: 1,
        step_total: 1,
        files: Vec::new(),
        fallback_reason: None,
    };
    sched.handle_acquisition_event(&completed_ev).await.unwrap();
    sched.handle_acquisition_event(&completed_ev).await.unwrap();

    let vi_sidecar = PathBuf::from("/movies/Inception (2010)/Inception (2010).vi.srt");
    let en_sidecar = PathBuf::from("/movies/Inception (2010)/Inception (2010).en.srt");
    let vi_text = writer
        .read_utf8(&vi_sidecar)
        .expect("Vietnamese sidecar written");
    assert!(vi_text.contains("Xin chào thế giới giấc mơ!"));
    assert!(writer.read_utf8(&en_sidecar).is_some());

    let updates = media_server.updates();
    assert_eq!(updates.len(), 1);
    assert_eq!(updates[0].path, placed_path);
    assert!(!updates[0].is_series);
    assert!(!updates[0].is_upgrade_replacement);
}

fn build_fake_bazarr_service(
    store: Arc<FakeEmbeddedCatalogStore>,
    fs: Arc<FakeFileOps>,
    clock: Arc<FakeClock>,
) -> (Arc<SubtitleService>, Arc<FakeSidecarWriter>) {
    let sub_store = Arc::new(InMemorySubtitleCatalogStore::new());
    let writer = Arc::new(FakeSidecarWriter::for_fake_fs(fs.clone()));
    let vi_provider = Arc::new(FakeSubtitleProvider::new("subdl"));
    for (id, lang, body) in [
        (
            "tok-vi",
            "vi",
            "1\n00:00:01,000 --> 00:00:03,000\nXin chào thế giới giấc mơ!\n",
        ),
        (
            "tok-en",
            "en",
            "1\n00:00:01,000 --> 00:00:03,000\nHello dream world!\n",
        ),
    ] {
        vi_provider.add_candidate(SubtitleCandidate {
            provider: "subdl".to_owned(),
            download_id: id.to_owned(),
            language: lang.to_owned(),
            release_name: "Inception.2010.1080p.BluRay".to_owned(),
            format: "srt".to_owned(),
            hearing_impaired: false,
            forced: false,
            download_count: 1500,
            hash_matched: true,
        });
        vi_provider.add_payload(
            id,
            SubtitlePayload {
                format: "srt".to_owned(),
                bytes: body.as_bytes().to_vec(),
            },
        );
    }
    let providers: Vec<Arc<dyn SubtitleProvider>> = vec![vi_provider];
    let svc = Arc::new(
        SubtitleService::new(store, fs, providers, clock)
            .with_subtitle_store(sub_store)
            .with_sidecar_writer(writer.clone()),
    );
    (svc, writer)
}

// ---------------------------------------------------------------------------
// 14. Metadata Refresh Loop Inserts Newly Announced Episodes & Updates Air Dates
// ---------------------------------------------------------------------------

#[tokio::test]
async fn metadata_refresh_loop_inserts_newly_announced_episodes_and_updates_release_dates() {
    let store = Arc::new(FakeEmbeddedCatalogStore::with_seeded_defaults());
    let clock = Arc::new(FakeClock::new(Timestamp(T0_MS)));
    let meta = script_refresh_metadata_provider();

    let mut movie = seed_movie(&store, 999, "Project Hail Mary", 2026, 1, None).await;
    movie.status = "announced".to_owned();
    movie.release_date_ms = Some(T0_MS + 10 * 86_400_000);
    let movie = store.save_movie(&movie, T0_MS - 1_000).await.unwrap();
    seed_movie_wanted(
        &store,
        movie.id,
        WantedState::WaitingAirDate,
        T0_MS + 10 * 86_400_000,
        T0_MS + 10 * 86_400_000,
    )
    .await;

    let (series, _) =
        seed_series_with_episodes(&store, 777, "The Last of Us", &[(1, 1, Some(T0_MS))]).await;

    let sched = EmbeddedArrScheduler::new(store.clone(), clock)
        .with_config(SchedulerConfig::for_tests())
        .with_metadata_provider(meta);

    let rep = sched.tick_metadata_refresh().await.unwrap();
    assert_eq!(rep.refreshed_movies, 1);
    assert_eq!(rep.refreshed_series, 1);
    assert_eq!(rep.synced_episodes, 3);

    let movie_job = store
        .list_wanted_jobs(Some(LibraryKind::Radarr))
        .await
        .unwrap()
        .into_iter()
        .next()
        .unwrap();
    assert_eq!(movie_job.state, WantedState::Wanted);

    let eps = store.list_episodes(series.id).await.unwrap();
    assert_eq!(eps.len(), 3);
    let series_jobs = store
        .list_wanted_jobs(Some(LibraryKind::Sonarr))
        .await
        .unwrap();
    let e2 = series_jobs
        .iter()
        .find(|j| j.episode_number == Some(2))
        .unwrap();
    let e3 = series_jobs
        .iter()
        .find(|j| j.episode_number == Some(3))
        .unwrap();
    assert_eq!(e2.state, WantedState::Wanted);
    assert_eq!(e3.state, WantedState::WaitingAirDate);
}

fn script_refresh_metadata_provider() -> Arc<FakeMetadataProvider> {
    let meta = Arc::new(FakeMetadataProvider::new());
    let season_info = SeasonInfo {
        number: 1,
        episode_count: 3,
        name: Some("Season 1".to_owned()),
        air_date: Some("2025-01-01".to_owned()),
        overview: None,
        poster: None,
    };
    meta.details.set_default(Ok(MediaDetails {
        media: MediaRef {
            kind: MediaKind::Movie,
            ids: ExternalIds {
                tmdb: Some(999),
                tvdb: Some(777),
                imdb: None,
            },
            title: "Project Hail Mary".to_owned(),
            year: Some(2026),
        },
        status: Some("Released".to_owned()),
        release_date: Some("2025-01-01".to_owned()),
        seasons: vec![season_info.clone()],
        ..MediaDetails::default()
    }));
    meta.seasons.set_default(Ok(SeasonDetails {
        season: season_info,
        episodes: vec![
            EpisodeInfo {
                season_number: 1,
                episode_number: 1,
                name: "Ep 1".to_owned(),
                air_date: Some("2025-01-01".to_owned()),
                ..EpisodeInfo::default()
            },
            EpisodeInfo {
                season_number: 1,
                episode_number: 2,
                name: "Newly Announced Aired".to_owned(),
                air_date: Some("2025-01-08".to_owned()),
                ..EpisodeInfo::default()
            },
            EpisodeInfo {
                season_number: 1,
                episode_number: 3,
                name: "Newly Announced Future".to_owned(),
                air_date: Some("2099-01-01".to_owned()),
                ..EpisodeInfo::default()
            },
        ],
    }));
    meta
}

// ---------------------------------------------------------------------------
// 15. `EmbeddedAutomationTrigger` Integration with `EmbeddedLibraryManager`
// ---------------------------------------------------------------------------

#[tokio::test]
async fn embedded_library_manager_automation_trigger_executes_add_search_missing_and_tasks() {
    let store = Arc::new(FakeEmbeddedCatalogStore::with_seeded_defaults());
    let clock = Arc::new(FakeClock::new(Timestamp(T0_MS)));
    let fs = Arc::new(FakeFileOps::new());

    let search = Arc::new(ScriptedSearchExecutor::new(|req| {
        vec![AutomatedCandidate::build(
            "auto-1",
            "fshare",
            &format!(
                "{}.2024.1080p.WEB-DL.mkv",
                req.media.title.replace(' ', ".")
            ),
            fshare_locator("AUTOVIP99"),
            Some(4_500_000_000),
            None,
            CacheState::Unknown,
        )
        .unwrap()]
    }));
    let grabs = Arc::new(FakeGrabSubmitter::default());
    let poller = Arc::new(FakeRssPoller::new(Vec::new()));

    let sched = Arc::new(
        EmbeddedArrScheduler::new(store.clone(), clock.clone())
            .with_config(SchedulerConfig::for_tests())
            .with_search_executor(search)
            .with_grab_submitter(grabs.clone())
            .with_rss_poller(poller),
    );

    let radarr = EmbeddedLibraryManager::new(LibraryKind::Radarr, store.clone(), fs)
        .with_clock(clock.clone())
        .with_automation(sched.clone());
    radarr.add_root_folder("/movies").await.unwrap();

    // `add(..., search_on_add: true)` immediately triggers search & grab via scheduler!
    let item = radarr
        .add(
            &MediaRef {
                kind: MediaKind::Movie,
                ids: ExternalIds {
                    tmdb: Some(4455),
                    tvdb: None,
                    imdb: None,
                },
                title: "Civil War".to_owned(),
                year: Some(2024),
            },
            &AddOptions {
                search_on_add: Some(true),
                ..AddOptions::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(grabs.recorded().len(), 1);
    assert!(item.monitored);

    // Manual `run_task` updates both `LibraryAdmin::tasks()` and `EmbeddedArrScheduler::tasks()`.
    for name in [
        "rss_sync",
        "wanted_search",
        "air_date_gates",
        "metadata_refresh",
        "library_rescan",
    ] {
        radarr.run_task(name).await.unwrap();
    }
    sched.run_named_task(None, "release_gates").await.unwrap();

    let manager_tasks = radarr.tasks().await.unwrap();
    assert_all_five_tasks_tracked(&manager_tasks, &sched);
}

fn assert_all_five_tasks_tracked(
    manager_tasks: &[crate::ports::ScheduledTask],
    sched: &EmbeddedArrScheduler,
) {
    assert_eq!(manager_tasks.len(), 5);
    assert!(manager_tasks
        .iter()
        .all(|t| t.last_execution == Some(Timestamp(T0_MS)) && t.next_execution.is_some()));

    let sched_tasks = sched.tasks();
    assert_eq!(sched_tasks.len(), 5);
    assert!(sched_tasks
        .iter()
        .all(|t| t.last_execution == Some(Timestamp(T0_MS)) && t.next_execution.is_some()));
    assert_eq!(
        sched.task_schedule("release_gates").unwrap().last_execution,
        Some(Timestamp(T0_MS))
    );
}

async fn seed_cutoff_unmet_movie(store: &FakeEmbeddedCatalogStore, movie_id: i64, stem: &str) {
    store
        .register_movie_file(
            movie_id,
            &crate::app::embedded_arr::store_port::CatalogFile {
                kind: crate::app::embedded_arr::store_port::CatalogMediaKind::Movie,
                relative_path: format!("{stem}.mkv"),
                absolute_path: format!("/movies/{stem}/{stem}.mkv"),
                size_bytes: 5_000_000_000,
                quality_name: "WEB-DL-1080p".to_owned(),
                quality_score: 120,
                custom_format_score: 0,
                ..Default::default()
            },
            false,
            T0_MS,
        )
        .await
        .unwrap();
    store
        .upsert_wanted_job(
            &WantedJob {
                target_key: format!("movie:{movie_id}"),
                kind: WantedTargetKind::Movie,
                movie_id: Some(movie_id),
                reason: WantedReason::CutoffUnmet,
                state: WantedState::Wanted,
                eligible_at: T0_MS,
                next_search_at: T0_MS,
                ..WantedJob::default()
            },
            T0_MS,
        )
        .await
        .unwrap();
}

// ---------------------------------------------------------------------------
// 16. `library_rescan` Adopts Untracked Disk Movies via `LibraryDiskScanner`
// ---------------------------------------------------------------------------

#[tokio::test]
async fn library_rescan_task_adopts_untracked_movies_from_disk() {
    let store = Arc::new(FakeEmbeddedCatalogStore::with_seeded_defaults());
    let clock = Arc::new(FakeClock::new(Timestamp(T0_MS)));
    let fs = Arc::new(FakeFileOps::new());
    let meta = Arc::new(FakeMetadataProvider::new());

    store
        .add_root_folder(LibraryKind::Radarr, "/movies", T0_MS)
        .await
        .unwrap();
    fs.add_file(
        "/movies/Heat (1995) {tmdb-949}/Heat.1995.1080p.BluRay.x264.mkv",
        7_500_000_000,
    );
    meta.details.set_default(Ok(MediaDetails {
        media: MediaRef {
            kind: MediaKind::Movie,
            ids: ExternalIds {
                tmdb: Some(949),
                tvdb: None,
                imdb: Some("tt0113277".to_owned()),
            },
            title: "Heat".to_owned(),
            year: Some(1995),
        },
        ..MediaDetails::default()
    }));

    let sched = EmbeddedArrScheduler::new(store.clone(), clock)
        .with_config(SchedulerConfig::for_tests())
        .with_file_ops(fs)
        .with_metadata_provider(meta);

    let adopted = sched
        .tick_library_rescan_for_kind(Some(LibraryKind::Radarr))
        .await
        .unwrap();
    assert_eq!(adopted, 1);

    let heat = store.get_movie_by_tmdb(949).await.unwrap().unwrap();
    assert!(heat.has_file);
    let files = store.list_files_for_movie(heat.id).await.unwrap();
    assert_eq!(files.len(), 1);
}

// ---------------------------------------------------------------------------
// 17. `PortSearchExecutor` Classifies All Four `SourceTier`s Accurately
// ---------------------------------------------------------------------------

#[tokio::test]
async fn port_search_executor_merges_fshare_fts5_remote_sources_and_debrid_cache_tiers() {
    let catalog = Arc::new(InMemoryCatalogIndex::new());
    catalog
        .upsert(&[CatalogItem {
            source_item_id: "F1".to_owned(),
            source_id: SourceId::new("fshare-src").unwrap(),
            name: "Oppenheimer.2023.1080p.WEB-DL.x265.mkv".to_owned(),
            locator: fshare_locator("OPPVIP"),
            size_bytes: Some(8_000_000_000),
            is_folder: false,
        }])
        .await
        .unwrap();

    let remote = Arc::new(
        FakeSearchSource::new(SourceId::new("multi-indexer").unwrap()).with_caps(SearchCaps {
            movies: true,
            episodes: false,
            season_packs: false,
            needs_external_ids: false,
        }),
    );
    remote
        .results
        .set_default(Ok(sample_multi_tier_raw_candidates()));

    let checker = Arc::new(FakeCacheChecker::new(
        ProviderId::new("torbox").unwrap(),
        50,
    ));
    checker.results.set_default(Ok(vec![
        CacheStatus {
            hash: InfoHash::parse(HASH_A).unwrap(),
            cached: true,
            files: Vec::new(),
        },
        CacheStatus {
            hash: InfoHash::parse(HASH_B).unwrap(),
            cached: false,
            files: Vec::new(),
        },
    ]));

    let exec = PortSearchExecutor::new()
        .with_catalog_index(catalog)
        .with_sources(vec![remote])
        .with_cache_checkers(vec![checker]);

    let cands = exec
        .search(&AutomatedSearchRequest {
            media: MediaRef {
                kind: MediaKind::Movie,
                ids: ExternalIds {
                    tmdb: Some(872585),
                    tvdb: None,
                    imdb: None,
                },
                title: "Oppenheimer".to_owned(),
                year: Some(2023),
            },
            target: Target::Movie,
            aliases: Vec::new(),
            local_catalog_only: false,
        })
        .await
        .unwrap();

    assert_eq!(cands.len(), 4);
    let tiers: Vec<SourceTier> = cands.iter().map(|c| c.source_tier).collect();
    assert!(tiers.contains(&SourceTier::FshareVip));
    assert!(tiers.contains(&SourceTier::CachedDebrid));
    assert!(tiers.contains(&SourceTier::DirectHttp));
    assert!(tiers.contains(&SourceTier::NativeTorrent));
}

fn sample_multi_tier_raw_candidates() -> Vec<RawCandidate> {
    vec![
        RawCandidate {
            name: "Oppenheimer.2023.1080p.WEB-DL.x265-CACHED".to_owned(),
            file_name: None,
            size_bytes: Some(8_000_000_000),
            locator: torrent_locator(HASH_A),
            info_hash: Some(InfoHash::parse(HASH_A).unwrap()),
            seeders: Some(50),
            origin_label: None,
            cache_hint: None,
            files: Vec::new(),
        },
        RawCandidate {
            name: "Oppenheimer.2023.1080p.WEB-DL.x265-DDL.mkv".to_owned(),
            file_name: None,
            size_bytes: Some(8_000_000_000),
            locator: ddl_locator("oppenheimer"),
            info_hash: None,
            seeders: None,
            origin_label: None,
            cache_hint: None,
            files: Vec::new(),
        },
        RawCandidate {
            name: "Oppenheimer.2023.1080p.WEB-DL.x265-SWARM".to_owned(),
            file_name: None,
            size_bytes: Some(8_000_000_000),
            locator: torrent_locator(HASH_B),
            info_hash: Some(InfoHash::parse(HASH_B).unwrap()),
            seeders: Some(15),
            origin_label: None,
            cache_hint: None,
            files: Vec::new(),
        },
    ]
}

// ---------------------------------------------------------------------------
// 18. All 5 Supervised Loops Are `Send + 'static` and Cancel Cleanly
// ---------------------------------------------------------------------------

#[tokio::test]
async fn all_five_supervised_run_loops_are_send_and_shutdown_cleanly_on_cancel() {
    let store = Arc::new(FakeEmbeddedCatalogStore::with_seeded_defaults());
    let clock = Arc::new(FakeClock::new(Timestamp(T0_MS)));
    let bus = Arc::new(EventBus::new(16, 16));
    let sched = Arc::new(
        EmbeddedArrScheduler::new(store, clock)
            .with_config(SchedulerConfig::for_tests())
            .with_event_bus(bus),
    );

    let (tx1, rx1) = tokio::sync::oneshot::channel::<()>();
    let (tx2, rx2) = tokio::sync::oneshot::channel::<()>();
    let (tx3, rx3) = tokio::sync::oneshot::channel::<()>();
    let (tx4, rx4) = tokio::sync::oneshot::channel::<()>();
    let (tx5, rx5) = tokio::sync::oneshot::channel::<()>();

    let h1 = tokio::spawn(Arc::clone(&sched).run_gates_loop(async {
        let _ = rx1.await;
    }));
    let h2 = tokio::spawn(Arc::clone(&sched).run_rss_loop(async {
        let _ = rx2.await;
    }));
    let h3 = tokio::spawn(Arc::clone(&sched).run_wanted_loop(async {
        let _ = rx3.await;
    }));
    let h4 = tokio::spawn(Arc::clone(&sched).run_metadata_refresh_loop(async {
        let _ = rx4.await;
    }));
    let h5 = tokio::spawn(Arc::clone(&sched).run_acquisition_event_loop(async {
        let _ = rx5.await;
    }));

    tokio::task::yield_now().await;
    let _ = tx1.send(());
    let _ = tx2.send(());
    let _ = tx3.send(());
    let _ = tx4.send(());
    let _ = tx5.send(());

    let joined = tokio::time::timeout(Duration::from_secs(2), async {
        let _ = tokio::join!(h1, h2, h3, h4, h5);
    })
    .await;
    assert!(joined.is_ok(), "all 5 automation loops must stop on cancel");
}

#[tokio::test]
async fn auto_grab_is_disabled_by_default_and_resumes_when_enabled() {
    let store = Arc::new(FakeEmbeddedCatalogStore::with_seeded_defaults());
    let clock = Arc::new(FakeClock::new(Timestamp(T0_MS)));
    let bus = Arc::new(EventBus::new(16, 16));
    let settings = Arc::new(
        SettingsService::new(Arc::new(InMemorySettingsRepo::new()), bus)
            .with_section::<LibrarySettings>(),
    );
    assert!(
        !settings
            .get::<LibrarySettings>()
            .await
            .unwrap()
            .auto_grab_enabled,
        "LibrarySettings.auto_grab_enabled must default to false"
    );

    let movie = seed_movie(&store, 27205, "Inception", 2010, 1, None).await;
    seed_movie_wanted(&store, movie.id, WantedState::Wanted, T0_MS, T0_MS).await;

    let grabs = Arc::new(FakeGrabSubmitter::default());
    let search = Arc::new(ScriptedSearchExecutor::new(|_| {
        vec![AutomatedCandidate::build(
            "cand-1",
            "fshare",
            "Inception.2010.1080p.BluRay.x264.ViE-GRP.mkv",
            fshare_locator("ABC123456789"),
            Some(8_000_000_000),
            None,
            CacheState::Unknown,
        )
        .unwrap()]
    }));
    let poller = Arc::new(FakeRssPoller::new(vec![RawRssItem {
        source_id: "rss-test".to_owned(),
        guid: "guid-1".to_owned(),
        title: "Inception.2010.1080p.BluRay.x264-GRP.mkv".to_owned(),
        locator: torrent_locator(HASH_A),
        size_bytes: Some(8_000_000_000),
        seeders: Some(25),
        info_hash: Some(InfoHash::parse(HASH_A).unwrap()),
        published_at_ms: Some(T0_MS),
        imdb_id: None,
        tmdb_id: Some(27205),
        tvdb_id: None,
        origin_label: Some("RSS".to_owned()),
    }]));

    let sched = EmbeddedArrScheduler::new(Arc::clone(&store) as _, clock)
        .with_config(SchedulerConfig::for_tests())
        .with_settings(Arc::clone(&settings))
        .with_search_executor(Arc::clone(&search) as _)
        .with_rss_poller(Arc::clone(&poller) as _)
        .with_grab_submitter(Arc::clone(&grabs) as _);

    // With default settings (auto_grab_enabled = false), none of the background grab paths run.
    let w_off = sched.tick_wanted().await.unwrap();
    let r_off = sched.tick_rss().await.unwrap();
    let c_off = sched.on_catalog_synced().await.unwrap();
    assert_eq!(w_off.grabbed, 0);
    assert_eq!(r_off.polled_items, 0);
    assert_eq!(r_off.grabbed, 0);
    assert_eq!(c_off.grabbed, 0);
    assert!(search.requests().is_empty());
    assert_eq!(poller.polls.load(Ordering::SeqCst), 0);
    assert!(grabs.recorded().is_empty());

    // Once the user enables auto-grab, wanted search grabs as expected.
    settings
        .set(LibrarySettings {
            auto_grab_enabled: true,
            ..LibrarySettings::default()
        })
        .await
        .unwrap();

    let w_on = sched.tick_wanted().await.unwrap();
    assert_eq!(w_on.grabbed, 1);
    assert_eq!(grabs.recorded().len(), 1);
}

#[tokio::test]
async fn metadata_refresh_preserves_member_backfilled_earlier_in_same_pass() {
    let store = Arc::new(FakeEmbeddedCatalogStore::with_seeded_defaults());
    let clock = Arc::new(FakeClock::new(Timestamp(T0_MS)));
    let meta = Arc::new(FakeMetadataProvider::new());
    let b = seed_movie(&store, 22, "B", 2026, 1, None).await;
    let a = seed_movie(&store, 11, "A", 2025, 1, None).await;
    let media = |movie: &CatalogMovie| MediaRef {
        kind: MediaKind::Movie,
        ids: ExternalIds {
            tmdb: Some(movie.tmdb_id),
            ..Default::default()
        },
        title: movie.title.clone(),
        year: movie.year,
    };
    meta.details.push(Ok(MediaDetails {
        media: media(&b),
        belongs_to_collection: Some(crate::ports::metadata::CollectionRef {
            id: 999,
            name: Some("Verified Collection".into()),
            poster: None,
            backdrop: None,
        }),
        ..Default::default()
    }));
    meta.pages.push(Ok(crate::ports::Page {
        items: vec![crate::ports::MediaSummary {
            media: media(&a),
            original_title: None,
            overview: None,
            poster: None,
            backdrop: None,
            release_date: None,
            rating: None,
            genre_ids: Vec::new(),
        }],
        page: 1,
        total_pages: 1,
        header: None,
    }));
    meta.details.push(Ok(MediaDetails {
        media: media(&a),
        ..Default::default()
    }));
    let sched = EmbeddedArrScheduler::new(store.clone(), clock).with_metadata_provider(meta);
    let report = sched
        .tick_metadata_refresh_for_kind(Some(LibraryKind::Radarr))
        .await
        .unwrap();
    assert_eq!(report.refreshed_movies, 2);
    let a = store.get_movie(a.id).await.unwrap().unwrap();
    let b = store.get_movie(b.id).await.unwrap().unwrap();
    assert!(a.collection_id.is_some());
    assert_eq!(a.collection_id, b.collection_id);
    assert!(a.monitored);
    assert_eq!(store.list_movies().await.unwrap().len(), 2);
}

#[tokio::test]
async fn library_rescan_reconciles_consolidated_series_and_sidecars_without_metadata_providers() {
    use crate::{
        app::embedded_arr::{CatalogFile, CatalogMediaKind},
        ports::subtitles::SubtitleCatalogStore,
    };

    let store = Arc::new(FakeEmbeddedCatalogStore::with_seeded_defaults());
    let sub_store = Arc::new(InMemorySubtitleCatalogStore::new());
    let files = Arc::new(FakeFileOps::new());
    let clock = Arc::new(FakeClock::new(Timestamp(10_000)));

    let rf = store
        .add_root_folder(LibraryKind::Sonarr, "/data/media/tv", 1_000)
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
                root_folder_id: rf.id,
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
            &[
                CatalogEpisode {
                    season_number: 6,
                    episode_number: 1,
                    title: "Black Day".to_owned(),
                    monitored: true,
                    ..CatalogEpisode::default()
                },
                CatalogEpisode {
                    season_number: 6,
                    episode_number: 2,
                    title: "Black Shirt".to_owned(),
                    monitored: true,
                    ..CatalogEpisode::default()
                },
            ],
            1_000,
        )
        .await
        .unwrap();

    let old_ep1 = "/data/media/tv/Peaky Blinders (2013)/Season 6/Peaky Blinders (2013) - S06E01.mkv";
    let old_sub1 =
        "/data/media/tv/Peaky Blinders (2013)/Season 6/Peaky Blinders (2013) - S06E01.vi.ass";
    let old_ep2 = "/data/media/tv/Peaky Blinders (2013)/Season 6/Peaky Blinders (2013) - S06E02.mkv";
    let old_sub2 =
        "/data/media/tv/Peaky Blinders (2013)/Season 6/Peaky Blinders (2013) - S06E02.vi.srt";

    let new_ep1 = "/data/media/tv/Peaky Blinders/Season 6/Peaky Blinders (2013) - S06E01.mkv";
    let new_sub1 = "/data/media/tv/Peaky Blinders/Season 6/Peaky Blinders (2013) - S06E01.vi.ass";
    let new_ep2 = "/data/media/tv/Peaky Blinders/Season 6/Peaky Blinders (2013) - S06E02.mkv";
    let new_sub2 = "/data/media/tv/Peaky Blinders/Season 6/Peaky Blinders (2013) - S06E02.vi.srt";

    let f1 = store
        .register_episode_file(
            series.id,
            &[(6, 1)],
            &CatalogFile {
                kind: CatalogMediaKind::Episode,
                relative_path: "Peaky Blinders (2013) - S06E01.mkv".to_owned(),
                absolute_path: old_ep1.to_owned(),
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
    let f2 = store
        .register_episode_file(
            series.id,
            &[(6, 2)],
            &CatalogFile {
                kind: CatalogMediaKind::Episode,
                relative_path: "Peaky Blinders (2013) - S06E02.mkv".to_owned(),
                absolute_path: old_ep2.to_owned(),
                size_bytes: 2_600_000_000,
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

    let s1 = sub_store
        .upsert_subtitle(
            &crate::ports::subtitles::CatalogSubtitleRecord {
                id: 0,
                file_id: f1.id,
                language: "vi".to_owned(),
                format: "ass".to_owned(),
                path: Some(old_sub1.to_owned()),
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
    let s2 = sub_store
        .upsert_subtitle(
            &crate::ports::subtitles::CatalogSubtitleRecord {
                id: 0,
                file_id: f2.id,
                language: "vi".to_owned(),
                format: "srt".to_owned(),
                path: Some(old_sub2.to_owned()),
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

    // Disk consolidation moved Season 6 into canonical folder.
    files.add_file(new_ep1, 2_500_000_000);
    files.add_file(new_sub1, 40_000);
    files.add_file(new_ep2, 2_600_000_000);
    files.add_file(new_sub2, 35_000);

    // Zero metadata providers configured: reconciliation must still heal in-place!
    let sched = EmbeddedArrScheduler::new(store.clone(), clock)
        .with_file_ops(files)
        .with_subtitle_store(sub_store.clone());

    let reconciled = sched
        .tick_library_rescan_for_kind(Some(LibraryKind::Sonarr))
        .await
        .unwrap();
    assert_eq!(reconciled, 2);

    let healed1 = store.get_file(f1.id).await.unwrap().unwrap();
    assert_eq!(healed1.id, f1.id);
    assert_eq!(healed1.absolute_path, new_ep1);
    assert_eq!(
        healed1.relative_path,
        "Season 6/Peaky Blinders (2013) - S06E01.mkv"
    );
    assert_eq!(healed1.quality_name, "bluray-1080p");
    assert_eq!(healed1.quality_score, 130);
    assert_eq!(
        healed1.original_release.as_deref(),
        Some("Peaky.Blinders.S06.1080p.BluRay.x264-CARVED")
    );
    assert_eq!(healed1.acquisition_id.as_deref(), Some("acq-peaky-s6"));
    assert_eq!(healed1.imported_at, 5_000);

    let healed2 = store.get_file(f2.id).await.unwrap().unwrap();
    assert_eq!(healed2.id, f2.id);
    assert_eq!(healed2.absolute_path, new_ep2);
    assert_eq!(
        healed2.relative_path,
        "Season 6/Peaky Blinders (2013) - S06E02.mkv"
    );

    let eps = store.list_episodes(series.id).await.unwrap();
    assert!(eps.iter().all(|e| e.has_file && e.cutoff_met));
    assert!(store.list_wanted_jobs(None).await.unwrap().is_empty());

    let sub1_after = sub_store
        .list_subtitles_for_file(f1.id)
        .await
        .unwrap()
        .into_iter()
        .find(|s| s.id == s1.id)
        .unwrap();
    assert_eq!(sub1_after.path.as_deref(), Some(new_sub1));
    assert_eq!(sub1_after.provider.as_deref(), Some("subdl"));
    assert_eq!(sub1_after.score, 118);

    let sub2_after = sub_store
        .list_subtitles_for_file(f2.id)
        .await
        .unwrap()
        .into_iter()
        .find(|s| s.id == s2.id)
        .unwrap();
    assert_eq!(sub2_after.path.as_deref(), Some(new_sub2));
    assert_eq!(sub2_after.provider.as_deref(), Some("subdl"));
    assert_eq!(sub2_after.score, 118);
}
