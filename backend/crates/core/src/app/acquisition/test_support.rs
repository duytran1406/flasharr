//! Shared setup for the pipeline tests: a supervisor and a service over the
//! in-memory fakes, and helpers to put acquisitions in a given state.

use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

use async_trait::async_trait;
use tokio::sync::broadcast;

use super::{
    AcquisitionService, CreateOutcome, Downloaded, NewAcquisition, PipelineConfig, PipelineParts,
    PlacementOutcome, PlacementStep, RetryPolicy, Supervisor,
};
use crate::{
    app::events::{Envelope, EventBus},
    domain::{
        acquisition::{Acquisition, AcquisitionState, Origin},
        event::{DomainEvent, Progress},
        ids::{AcquisitionId, ClientId, ProviderId},
        locator::{Locator, SensitiveUrl},
        plan::{Executor, Plan, StepStatus, Transport},
        time::Timestamp,
        CoreError,
    },
    ports::{
        AcquisitionRepo, ClientCommand, ClientEvent, ClientEventStream, ClientItem,
        ClientItemState, ClientJob, ClientRef, Clock, DirectLink, DownloadClient, JobPayload,
        LinkResolver, ResolveOutcome,
    },
    testing::{
        FakeClock, FakeDownloadClient, FakeLinkResolver, FixedProviders, InMemoryAcquisitionRepo,
        Recorder, Script, SequentialIds,
    },
};

pub(super) const ENGINE: &str = "engine";
pub(super) const RESOLVER: &str = "host-1";
pub(super) const LINK: &str = "https://host.example/file/ABC123";

pub(super) fn secs(seconds: u64) -> Duration {
    Duration::from_secs(seconds)
}

/// Short timings, so tests need not wait.
pub(super) fn test_config() -> PipelineConfig {
    PipelineConfig {
        retry: RetryPolicy {
            transient_delays: vec![secs(10), secs(20)],
            rate_limited_max: 3,
            rate_limited_cap: secs(60),
        },
        tick: Duration::from_millis(10),
        progress_flush: secs(3),
        client_rescan: secs(10),
        label: "flasharr".to_owned(),
        resolve_concurrency: 4,
        retry_jitter_max: Duration::ZERO,
        recovery_stagger: Duration::ZERO,
    }
}

/// A placement step that records its calls and can be told what to answer.
#[derive(Default)]
pub(super) struct FakePlacement {
    pub results: Script<Result<PlacementOutcome, CoreError>>,
    pub calls: Recorder<(AcquisitionId, String)>,
}

#[async_trait]
impl PlacementStep for FakePlacement {
    async fn place(
        &self,
        acquisition: &Acquisition,
        downloaded: &Downloaded,
    ) -> Result<PlacementOutcome, CoreError> {
        self.calls
            .record((acquisition.id.clone(), downloaded.folder.clone()));
        self.results.next().unwrap_or_else(|| {
            Ok(PlacementOutcome {
                import_needed: false,
                files: acquisition.files.clone(),
            })
        })
    }
}

/// Everything a pipeline test needs.
pub(super) struct Harness {
    pub repo: Arc<InMemoryAcquisitionRepo>,
    pub resolver: Arc<FakeLinkResolver>,
    pub client: Arc<FakeDownloadClient>,
    pub placement: Arc<FakePlacement>,
    pub providers: Arc<FixedProviders>,
    pub bus: Arc<EventBus>,
    pub clock: Arc<FakeClock>,
    pub supervisor: Arc<Supervisor>,
    pub service: AcquisitionService,
}

impl Harness {
    pub fn new() -> Self {
        Self::build(Arc::new(InMemoryAcquisitionRepo::new()), None, None)
    }

    pub fn with_config(config: PipelineConfig) -> Self {
        Self::build_with(
            Arc::new(InMemoryAcquisitionRepo::new()),
            None,
            None,
            None,
            config,
        )
    }

    pub fn with_config_and_resolver(
        config: PipelineConfig,
        resolver: Arc<dyn LinkResolver>,
    ) -> Self {
        Self::build_with(
            Arc::new(InMemoryAcquisitionRepo::new()),
            None,
            None,
            Some(resolver),
            config,
        )
    }

    /// `repo` is what the test reads and writes directly. `supervisor_repo`, when
    /// set, is what the supervisor sees (a wrapper around `repo`), and
    /// `client`, when set, replaces the fake client.
    pub fn build(
        repo: Arc<InMemoryAcquisitionRepo>,
        supervisor_repo: Option<Arc<dyn AcquisitionRepo>>,
        client: Option<Arc<dyn DownloadClient>>,
    ) -> Self {
        Self::build_with(repo, supervisor_repo, client, None, test_config())
    }

    fn build_with(
        repo: Arc<InMemoryAcquisitionRepo>,
        supervisor_repo: Option<Arc<dyn AcquisitionRepo>>,
        client: Option<Arc<dyn DownloadClient>>,
        custom_resolver: Option<Arc<dyn LinkResolver>>,
        config: PipelineConfig,
    ) -> Self {
        let clock = Arc::new(FakeClock::new(Timestamp(1_000_000)));
        let resolver = Arc::new(FakeLinkResolver::new(ProviderId::new(RESOLVER).unwrap()));
        let resolver_in_use: Arc<dyn LinkResolver> =
            custom_resolver.unwrap_or_else(|| resolver.clone());
        let fake_client = Arc::new(FakeDownloadClient::new(ClientId::new(ENGINE).unwrap()));
        let client_in_use: Arc<dyn DownloadClient> = client.unwrap_or_else(|| fake_client.clone());
        let providers = Arc::new(FixedProviders::new(
            vec![resolver_in_use],
            vec![client_in_use],
        ));
        let placement = Arc::new(FakePlacement::default());
        let bus = Arc::new(EventBus::new(256, 256));
        let parts = PipelineParts {
            repo: supervisor_repo.unwrap_or_else(|| repo.clone()),
            providers: providers.clone(),
            placement: placement.clone(),
            bus: bus.clone(),
            clock: clock.clone(),
            import: None,
        };
        let supervisor = Supervisor::new(parts, config);
        let service =
            AcquisitionService::new(supervisor.clone(), Arc::new(SequentialIds::new("acq")));
        Self {
            repo,
            resolver,
            client: fake_client,
            placement,
            providers,
            bus,
            clock,
            supervisor,
            service,
        }
    }

    // ---- creating and reading ----------------------------------------------

    /// Creates an acquisition for the default link and returns it.
    pub async fn create(&self) -> Acquisition {
        self.create_for(LINK).await
    }

    pub async fn create_for(&self, url: &str) -> Acquisition {
        match self.service.create(request(url)).await.unwrap() {
            CreateOutcome::Created(acquisition) => *acquisition,
            CreateOutcome::Duplicate(_) => panic!("expected a new acquisition"),
        }
    }

    pub async fn get(&self, id: &AcquisitionId) -> Acquisition {
        self.repo.get(id).await.unwrap().unwrap()
    }

    pub async fn state(&self, id: &AcquisitionId) -> AcquisitionState {
        self.get(id).await.state
    }

    /// The resolver will answer the next resolve with these files.
    pub fn resolves_to(&self, files: &[(&str, u64)]) {
        self.resolver
            .resolves
            .push(Ok(ResolveOutcome::Ready(links(files))));
    }

    /// An acquisition that is downloading one 1000-byte file at the client.
    pub async fn downloading(&self) -> Acquisition {
        self.resolves_to(&[("movie.mkv", 1_000)]);
        let created = self.create().await;
        self.supervisor.advance(&created.id).await.unwrap();
        let acquisition = self.get(&created.id).await;
        assert_eq!(acquisition.state, AcquisitionState::Downloading);
        acquisition
    }

    // ---- the client's side ---------------------------------------------------

    pub fn item(&self, id: &AcquisitionId, state: ClientItemState, done: u64) -> ClientItem {
        ClientItem {
            reference: reference(id),
            acquisition: Some(id.clone()),
            state,
            progress: Progress {
                done_bytes: done,
                total_bytes: Some(1_000),
                bytes_per_sec: 100,
            },
            content_path: Some(format!("/downloads/{id}")),
            files: Vec::new(),
            title: None,
        }
    }

    /// The client reports a change, as the supervisor's loop would receive it.
    pub async fn report(&self, item: ClientItem) {
        self.supervisor
            .on_client_event(ClientEvent::Changed(item))
            .await
            .unwrap();
    }

    // ---- direct manipulation ---------------------------------------------------

    /// Puts an acquisition in `state` straight into the store, as if an earlier
    /// run of the process had left it there. `remote_id` is the job id the plan
    /// recorded, when a job had been accepted.
    pub async fn insert(
        &self,
        id: &str,
        state: AcquisitionState,
        remote_id: Option<&str>,
    ) -> Acquisition {
        let engine = Executor::Engine {
            client: ClientId::new(ENGINE).unwrap(),
            resolver: ProviderId::new(RESOLVER).unwrap(),
            transport: Transport::Http,
        };
        let mut plan = Plan::new(vec![engine]).unwrap();
        if let Some(step) = plan.current_mut() {
            step.remote_id = remote_id.map(str::to_owned);
            step.status = match state {
                AcquisitionState::Downloading => StepStatus::Running,
                AcquisitionState::Placing | AcquisitionState::Importing => StepStatus::Done,
                _ => StepStatus::Pending,
            };
            if step.status == StepStatus::Done {
                step.content_path = Some(format!("/downloads/{id}"));
            }
        }
        let now = self.clock.now();
        let acquisition = Acquisition {
            id: AcquisitionId::new(id).unwrap(),
            origin: Origin::Ui,
            title: format!("Title of {id}"),
            media: None,
            target: None,
            locator: Locator::HostedFile {
                url: SensitiveUrl::new(format!("https://host.example/file/{id}")),
            },
            state,
            plan,
            error: None,
            created_at: now,
            updated_at: now,
            progress: None,
            files: Vec::new(),
            batch_id: None,
            batch_name: None,
        };
        self.repo.insert(&acquisition).await.unwrap();
        acquisition
    }

    /// Events published on the bus from now on.
    pub fn listen(&self) -> broadcast::Receiver<Arc<Envelope>> {
        self.bus.receiver()
    }
}

/// What a test listener has received so far.
pub(super) fn drain(rx: &mut broadcast::Receiver<Arc<Envelope>>) -> Vec<DomainEvent> {
    let mut events = Vec::new();
    while let Ok(envelope) = rx.try_recv() {
        events.push(envelope.event.clone());
    }
    events
}

pub(super) fn request(url: &str) -> NewAcquisition {
    NewAcquisition {
        locator: Locator::HostedFile {
            url: SensitiveUrl::new(url),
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
    }
}

pub(super) fn links(files: &[(&str, u64)]) -> Vec<DirectLink> {
    files
        .iter()
        .map(|(name, size)| DirectLink {
            url: SensitiveUrl::new(format!("https://cdn.example/{name}?token=SECRET")),
            file_name: (*name).to_owned(),
            size_bytes: Some(*size),
            expires_at: None,
            reusable: false,
            checksum: None,
            headers: Vec::new(),
            stream_kind: crate::ports::DirectLinkKind::File,
        })
        .collect()
}

pub(super) fn reference(id: &AcquisitionId) -> ClientRef {
    ClientRef {
        client: ClientId::new(ENGINE).unwrap(),
        remote_id: id.to_string(),
    }
}

/// A client that wraps the fake and can interfere, to test races: it can change
/// an acquisition's stored state while a submit is running, and it notes what
/// state an acquisition was in whenever it was told to remove a job.
pub(super) struct SpyClient {
    pub inner: Arc<FakeDownloadClient>,
    repo: Arc<InMemoryAcquisitionRepo>,
    pub change_on_submit: Mutex<Option<AcquisitionState>>,
    pub state_at_remove: Mutex<Vec<Option<AcquisitionState>>>,
}

impl SpyClient {
    pub fn new(inner: Arc<FakeDownloadClient>, repo: Arc<InMemoryAcquisitionRepo>) -> Arc<Self> {
        Arc::new(Self {
            inner,
            repo,
            change_on_submit: Mutex::new(None),
            state_at_remove: Mutex::new(Vec::new()),
        })
    }
}

#[async_trait]
impl DownloadClient for SpyClient {
    fn id(&self) -> ClientId {
        self.inner.id()
    }

    fn accepts(&self, payload: &JobPayload) -> bool {
        self.inner.accepts(payload)
    }

    async fn submit(&self, job: &ClientJob) -> Result<ClientRef, CoreError> {
        let change = self.change_on_submit.lock().unwrap().take();
        if let Some(state) = change {
            let current = self.repo.get(&job.acquisition).await?.unwrap();
            let mut changed = current.clone();
            changed.state = state;
            self.repo.save_if_state(&changed, current.state).await?;
        }
        self.inner.submit(job).await
    }

    async fn control(&self, item: &ClientRef, command: ClientCommand) -> Result<(), CoreError> {
        if matches!(command, ClientCommand::Remove { .. }) {
            let id = AcquisitionId::new(item.remote_id.clone())?;
            let state = self
                .repo
                .get(&id)
                .await?
                .map(|acquisition| acquisition.state);
            self.state_at_remove.lock().unwrap().push(state);
        }
        self.inner.control(item, command).await
    }

    async fn snapshot(&self) -> Result<Vec<ClientItem>, CoreError> {
        self.inner.snapshot().await
    }

    fn events(&self) -> ClientEventStream {
        self.inner.events()
    }
}
