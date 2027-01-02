//! The acquisition pipeline over its real parts: the supervisor, the SQLite
//! store and the download engine, fetching from a local HTTP server.
//!
//! The fakes in `flasharr-core` prove the supervisor's decisions; these tests
//! prove that the real engine and the real store agree with them, including the
//! exit criterion of milestone M2 that a restart in the middle of a download
//! continues from the bytes already on disk.

// Clippy's "allowed in tests" setting does not reach the helpers of an
// integration-test crate.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::{
    net::SocketAddr,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use axum::{
    body::{Body, Bytes},
    extract::State,
    http::{header, HeaderMap, StatusCode},
    response::Response,
    routing::get,
    Router,
};
use flasharr_core::{
    app::{
        acquisition::{
            AcquisitionService, CreateOutcome, KeepInDownloadFolder, NewAcquisition,
            PipelineConfig, PipelineParts, Supervisor,
        },
        events::EventBus,
    },
    domain::{
        acquisition::{Acquisition, AcquisitionState, Origin},
        ids::{AcquisitionId, ClientId, ProviderId},
        locator::{Locator, SensitiveUrl},
        time::Timestamp,
    },
    ports::{
        AcquisitionRepo, ClientCommand, ClientItemState, ClientRef, Clock, DirectLink,
        DownloadClient, IdGenerator, LinkResolver, ResolveOutcome,
    },
    testing::{FakeLinkResolver, FixedProviders},
};
use flasharr_engine::{DownloadSettings, Engine, EngineConfig, ResolverLookup};
use flasharr_store::{SqliteAcquisitionRepo, Store};
use tokio_util::sync::CancellationToken;

// ---- a file host that supports ranges -----------------------------------------

#[derive(Clone)]
struct Host {
    content: Arc<Vec<u8>>,
    chunk_delay: Duration,
    /// The offset of every request, and how many bytes were sent in answer.
    requests: Arc<Mutex<Vec<(usize, usize)>>>,
}

async fn serve_file(State(host): State<Host>, headers: HeaderMap) -> Response {
    let start = headers
        .get(header::RANGE)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("bytes="))
        .and_then(|value| value.split('-').next())
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or(0);
    let total = host.content.len();
    let body: Vec<u8> = host.content[start.min(total)..].to_vec();
    host.requests.lock().unwrap().push((start, body.len()));
    let delay = host.chunk_delay;
    let stream = futures_util::stream::unfold((body, 0_usize), move |(body, sent)| async move {
        if sent >= body.len() {
            return None;
        }
        let end = (sent + 16_384).min(body.len());
        tokio::time::sleep(delay).await;
        let chunk = Bytes::copy_from_slice(&body[sent..end]);
        Some((Ok::<_, std::convert::Infallible>(chunk), (body, end)))
    });
    let length = total.saturating_sub(start);
    let mut response = Response::new(Body::from_stream(stream));
    *response.status_mut() = if start > 0 {
        StatusCode::PARTIAL_CONTENT
    } else {
        StatusCode::OK
    };
    let h = response.headers_mut();
    h.insert(header::ACCEPT_RANGES, "bytes".parse().unwrap());
    h.insert(header::CONTENT_LENGTH, length.to_string().parse().unwrap());
    if start > 0 {
        let range = format!("bytes {start}-{}/{total}", total - 1);
        h.insert(header::CONTENT_RANGE, range.parse().unwrap());
    }
    response
}

async fn start_host(size: usize, chunk_delay: Duration) -> (SocketAddr, Host) {
    // Starts like a Matroska file, so the engine's content check accepts it.
    let mut content = vec![0x1A, 0x45, 0xDF, 0xA3];
    content.extend((0..size).map(|index| (index % 251) as u8));
    let host = Host {
        content: Arc::new(content),
        chunk_delay,
        requests: Arc::new(Mutex::new(Vec::new())),
    };
    let app = Router::new()
        .route("/movie.mkv", get(serve_file))
        .with_state(host.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (addr, host)
}

// ---- one process's worth of pipeline ----------------------------------------------

struct WallClock;

impl Clock for WallClock {
    fn now(&self) -> Timestamp {
        let elapsed = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
        Timestamp(i64::try_from(elapsed.as_millis()).unwrap())
    }
}

struct Counter(Mutex<u32>);

impl IdGenerator for Counter {
    fn new_id(&self) -> String {
        let mut next = self.0.lock().unwrap();
        *next += 1;
        format!("dl{next}")
    }
}

struct Process {
    engine: Arc<Engine>,
    service: AcquisitionService,
    repo: Arc<dyn AcquisitionRepo>,
    stop: CancellationToken,
    tasks: Vec<tokio::task::JoinHandle<()>>,
}

impl Process {
    /// What a start of the server builds: an engine and a supervisor over the
    /// store and the download folder.
    async fn start(store: &Store, root: &Path, addr: SocketAddr) -> Self {
        let resolver = Arc::new(FakeLinkResolver::new(ProviderId::new("host-1").unwrap()));
        resolver
            .resolves
            .set_default(Ok(ResolveOutcome::Ready(vec![DirectLink {
                url: SensitiveUrl::new(format!("http://{addr}/movie.mkv")),
                file_name: "movie.mkv".to_owned(),
                size_bytes: None,
                expires_at: None,
                reusable: false,
                checksum: None,
                headers: Vec::new(),
                stream_kind: flasharr_core::ports::DirectLinkKind::File,
            }])));
        let for_engine = Arc::clone(&resolver);
        let lookup: ResolverLookup =
            Arc::new(move |_| Some(for_engine.clone() as Arc<dyn LinkResolver>));
        let engine_config = EngineConfig {
            progress_interval: Duration::from_millis(50),
            ..EngineConfig::default()
        };
        let engine = Engine::new(ClientId::new("engine").unwrap(), engine_config, lookup).unwrap();
        engine.apply_settings(&DownloadSettings {
            download_root: root.display().to_string(),
            max_concurrent: 2,
            ..DownloadSettings::default()
        });

        let repo: Arc<dyn AcquisitionRepo> = Arc::new(SqliteAcquisitionRepo::new(store.clone()));
        let providers = FixedProviders::new(
            vec![resolver as Arc<dyn LinkResolver>],
            vec![engine.clone() as Arc<dyn DownloadClient>],
        );
        let parts = PipelineParts {
            repo: repo.clone(),
            providers: Arc::new(providers),
            placement: Arc::new(KeepInDownloadFolder),
            bus: Arc::new(EventBus::new(256, 256)),
            clock: Arc::new(WallClock),
            import: None,
        };
        let config = PipelineConfig {
            tick: Duration::from_millis(50),
            progress_flush: Duration::from_millis(200),
            ..PipelineConfig::default()
        };
        let supervisor = Supervisor::new(parts, config);
        let stop = CancellationToken::new();
        let tasks = vec![
            tokio::spawn(Arc::clone(&supervisor).run(stop.clone().cancelled_owned())),
            tokio::spawn(Arc::clone(&engine).run_ticker(stop.clone())),
        ];
        let service = AcquisitionService::new(supervisor, Arc::new(Counter(Mutex::new(0))));
        Self {
            engine,
            service,
            repo,
            stop,
            tasks,
        }
    }

    /// Stops the loops, as the end of a process does.
    async fn stop(self) -> Arc<Engine> {
        self.stop.cancel();
        for task in self.tasks {
            task.await.unwrap();
        }
        self.engine
    }

    async fn state(&self, id: &AcquisitionId) -> AcquisitionState {
        self.repo.get(id).await.unwrap().unwrap().state
    }

    async fn wait_for(&self, id: &AcquisitionId, wanted: AcquisitionState) -> Acquisition {
        for _ in 0..1_200 {
            let current = self.repo.get(id).await.unwrap().unwrap();
            if current.state == wanted {
                return current;
            }
            assert_ne!(
                current.state,
                AcquisitionState::Failed,
                "the download failed: {:?}",
                current.error
            );
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        panic!(
            "gave up waiting for {wanted:?}; it is {:?}",
            self.state(id).await
        );
    }
}

async fn open_store(dir: &Path) -> Store {
    Store::open(dir).await.unwrap()
}

async fn create(process: &Process, addr: SocketAddr) -> AcquisitionId {
    let request = NewAcquisition {
        locator: Locator::HostedFile {
            url: SensitiveUrl::new(format!("http://{addr}/page/movie")),
        },
        origin: Origin::Ui,
        title: None,
        media: None,
        target: None,
        cache_hint: None,
        batch_id: None,
        batch_name: None,
        initial_files: Vec::new(),
        selected_files: Vec::new(),
    };
    match process.service.create(request).await.unwrap() {
        CreateOutcome::Created(created) => created.id,
        CreateOutcome::Duplicate(_) => panic!("expected a new download"),
    }
}

fn part_size(root: &Path, id: &AcquisitionId) -> u64 {
    let part: PathBuf = root.join(id.as_str()).join("movie.mkv.part");
    std::fs::metadata(part).map_or(0, |meta| meta.len())
}

// ---- the tests ----------------------------------------------------------------

#[tokio::test]
async fn a_link_is_downloaded_through_the_real_engine_and_store() {
    let (addr, host) = start_host(600_000, Duration::ZERO).await;
    let data = tempfile::tempdir().unwrap();
    let downloads = tempfile::tempdir().unwrap();
    let store = open_store(data.path()).await;
    let process = Process::start(&store, downloads.path(), addr).await;

    let id = create(&process, addr).await;
    let done = process.wait_for(&id, AcquisitionState::Completed).await;

    let file = downloads.path().join(id.as_str()).join("movie.mkv");
    assert_eq!(std::fs::read(&file).unwrap(), *host.content);
    assert!(!file.with_file_name("movie.mkv.part").exists());
    assert_eq!(done.title, "movie.mkv");
    assert_eq!(done.progress.unwrap().done_bytes, host.content.len() as u64);
    // The engine let go of the finished job; the files stay.
    let still_held = process.engine.snapshot().await.unwrap();
    assert!(still_held.is_empty(), "{still_held:?}");
    process.stop().await;
}

#[tokio::test]
async fn a_restart_in_the_middle_of_a_download_continues_from_the_bytes_on_disk() {
    let (addr, host) = start_host(2_000_000, Duration::from_millis(15)).await;
    let data = tempfile::tempdir().unwrap();
    let downloads = tempfile::tempdir().unwrap();
    let store = open_store(data.path()).await;

    // First run: start the download and let some of it arrive.
    let first = Process::start(&store, downloads.path(), addr).await;
    let id = create(&first, addr).await;
    first.wait_for(&id, AcquisitionState::Downloading).await;
    for _ in 0..400 {
        if part_size(downloads.path(), &id) >= 300_000 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert!(
        part_size(downloads.path(), &id) >= 300_000,
        "some bytes arrived"
    );

    // The process dies: its loops stop, and the engine's transfer stops with it.
    let reference = ClientRef {
        client: ClientId::new("engine").unwrap(),
        remote_id: id.to_string(),
    };
    let engine = Arc::clone(&first.engine);
    let stored_state = first.state(&id).await;
    let first_engine = first.stop().await;
    engine
        .control(&reference, ClientCommand::Pause)
        .await
        .unwrap();
    for _ in 0..200 {
        let items = first_engine.snapshot().await.unwrap();
        if items
            .iter()
            .all(|item| item.state == ClientItemState::Paused)
        {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    drop(first_engine);
    drop(engine);
    assert_eq!(stored_state, AcquisitionState::Downloading);
    let on_disk = part_size(downloads.path(), &id);
    assert!(on_disk >= 300_000);
    let first_requests = host.requests.lock().unwrap().len();

    // Second run: a new engine that knows no jobs, over the same store and folder.
    let second = Process::start(&store, downloads.path(), addr).await;
    second.wait_for(&id, AcquisitionState::Completed).await;

    let file = downloads.path().join(id.as_str()).join("movie.mkv");
    assert_eq!(std::fs::read(&file).unwrap(), *host.content);
    let requests = host.requests.lock().unwrap().clone();
    let (start, sent) = requests[first_requests];
    assert!(
        start as u64 >= on_disk.saturating_sub(16_384 * 4),
        "the new request starts at {start}, where the old one stopped near {on_disk}"
    );
    assert!(
        sent < host.content.len(),
        "{sent} bytes were sent again out of {}",
        host.content.len()
    );
    second.stop().await;
}
