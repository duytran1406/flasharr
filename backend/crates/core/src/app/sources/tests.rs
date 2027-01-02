use std::sync::{
    atomic::{AtomicUsize, Ordering},
    Arc,
};

use async_trait::async_trait;

use crate::{
    app::{
        plugins::{InstanceConfig, PluginDescriptor, PluginFactory, PluginInstance, PortKind},
        registry::Registry,
        sources::{DirectEgressInfo, LocalSourceProvider, SourceLookupService},
    },
    domain::{
        ids::{ProviderId, SourceId},
        locator::{Locator, SensitiveUrl, StreamFormat, StreamHeader},
        media::MediaKind,
        source_contract::{
            IpAffinity, MaterializeRequest, SourceDescriptor, SourceLookupMode, SourceLookupQuery,
            SourceTier,
        },
        CoreError, Timestamp,
    },
    ports::{
        DirectLink, LinkResolver, PluginInstanceRecord, PluginInstanceRepo, RawCandidate,
        ResolveOutcome, SearchCaps, SearchQuery, SearchSource,
    },
    testing::{FakeProviderHealth, InMemoryPluginInstanceRepo, InMemorySecretStore, SequentialIds},
};

struct StubLocal(Vec<SourceDescriptor>);

#[async_trait]
impl LocalSourceProvider for StubLocal {
    async fn find_local(&self, _query: &SourceLookupQuery) -> Vec<SourceDescriptor> {
        self.0.clone()
    }
}

struct StubSearch {
    id: SourceId,
    calls: Arc<AtomicUsize>,
    items: Vec<RawCandidate>,
}

#[async_trait]
impl SearchSource for StubSearch {
    fn id(&self) -> SourceId {
        self.id.clone()
    }

    fn capabilities(&self) -> SearchCaps {
        SearchCaps {
            movies: true,
            episodes: true,
            ..SearchCaps::default()
        }
    }

    async fn search(&self, _query: &SearchQuery) -> Result<Vec<RawCandidate>, CoreError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        Ok(self.items.clone())
    }
}

struct StubResolver {
    id: ProviderId,
    calls: Arc<AtomicUsize>,
}

#[async_trait]
impl LinkResolver for StubResolver {
    fn id(&self) -> ProviderId {
        self.id.clone()
    }

    fn handles(&self, locator: &Locator) -> bool {
        matches!(locator, Locator::HostedFile { .. })
    }

    async fn resolve(&self, _locator: &Locator) -> Result<ResolveOutcome, CoreError> {
        let n = self.calls.fetch_add(1, Ordering::SeqCst) + 1;
        Ok(ResolveOutcome::Ready(vec![DirectLink {
            url: SensitiveUrl::new(format!("https://cdn.example/fresh-{n}.mkv")),
            file_name: "Movie.2160p.mkv".to_owned(),
            size_bytes: Some(10_000),
            expires_at: Some(Timestamp(2_000_000_000)),
            reusable: true,
            checksum: None,
            headers: Vec::new(),
            stream_kind: crate::ports::DirectLinkKind::File,
        }]))
    }

    async fn refresh(&self, link: &DirectLink) -> Result<DirectLink, CoreError> {
        Ok(link.clone())
    }

    async fn release(&self, _locator: &Locator) -> Result<(), CoreError> {
        Ok(())
    }
}

struct StubFactory {
    source: Arc<dyn SearchSource>,
    resolver: Arc<dyn LinkResolver>,
}

impl PluginFactory for StubFactory {
    fn build(&self, _config: &InstanceConfig) -> Result<PluginInstance, CoreError> {
        let mut inst = PluginInstance::health_only(Arc::new(FakeProviderHealth::new()));
        inst.search = Some(Arc::clone(&self.source));
        inst.resolver = Some(Arc::clone(&self.resolver));
        Ok(inst)
    }
}

fn query() -> SourceLookupQuery {
    SourceLookupQuery {
        kind: MediaKind::Movie,
        tmdb_id: Some(603),
        imdb_id: Some("tt0133093".to_owned()),
        tvdb_id: None,
        title: Some("The Matrix".to_owned()),
        year: Some(1999),
        season: None,
        episode: None,
        mode: SourceLookupMode::Fast,
    }
}

async fn make_registry(
    source: Arc<dyn SearchSource>,
    resolver: Arc<dyn LinkResolver>,
) -> Arc<Registry> {
    let repo = Arc::new(InMemoryPluginInstanceRepo::default());
    let _ = repo
        .upsert(&PluginInstanceRecord {
            created_at: Timestamp(1),
            id: "stub-1".to_owned(),
            plugin: "stub".to_owned(),
            name: "Stub".to_owned(),
            enabled: true,
            settings_json: "{}".to_owned(),
            updated_at: Timestamp(1),
        })
        .await;
    let secrets = Arc::new(InMemorySecretStore::default());
    let desc = PluginDescriptor {
        plugin: "stub",
        name: "Stub",
        ports: vec![PortKind::SearchSource, PortKind::LinkResolver],
        fields: vec![],
        factory: Arc::new(StubFactory { source, resolver }),
    };
    let reg = Arc::new(Registry::new(vec![desc], repo, secrets));
    let _ = reg.load_all().await;
    reg
}

#[tokio::test]
async fn lookup_ranks_local_then_stream_and_coalesces_cache() {
    let search_calls = Arc::new(AtomicUsize::new(0));
    let resolve_calls = Arc::new(AtomicUsize::new(0));
    let stream_cand = RawCandidate {
        name: "The Matrix 1080p HLS".to_owned(),
        file_name: None,
        size_bytes: None,
        locator: Locator::Stream {
            url: SensitiveUrl::new("https://stream.example/master.m3u8"),
            format: StreamFormat::Hls,
            is_hls: true,
            is_dash: false,
            required_headers: vec![StreamHeader {
                name: "Referer".to_owned(),
                value: "https://origin.example/".to_owned(),
            }],
            ip_bound: true,
            source_id: None,
            stream_label: None,
        },
        info_hash: None,
        seeders: None,
        origin_label: Some("MovieBox".to_owned()),
        cache_hint: None,
        files: Vec::new(),
    };
    let hosted_cand = RawCandidate {
        name: "The Matrix 2160p HDR".to_owned(),
        file_name: Some("Matrix.2160p.mkv".to_owned()),
        size_bytes: Some(25_000_000_000),
        locator: Locator::HostedFile {
            url: SensitiveUrl::new("https://debrid.example/file/1"),
        },
        info_hash: None,
        seeders: None,
        origin_label: Some("TorBox".to_owned()),
        cache_hint: None,
        files: Vec::new(),
    };
    let Ok(src_id) = SourceId::new("stub-src") else {
        return;
    };
    let Ok(res_id) = ProviderId::new("stub-res") else {
        return;
    };
    let source = Arc::new(StubSearch {
        id: src_id,
        calls: Arc::clone(&search_calls),
        items: vec![hosted_cand, stream_cand],
    });
    let resolver = Arc::new(StubResolver {
        id: res_id,
        calls: Arc::clone(&resolve_calls),
    });
    let local = Arc::new(StubLocal(vec![SourceDescriptor {
        id: "local-1".to_owned(),
        tier: SourceTier::Local,
        provider: "library".to_owned(),
        title: "The Matrix".to_owned(),
        file_name: Some("The.Matrix.1999.mkv".to_owned()),
        size_bytes: Some(12_000_000_000),
        resolution: Some("1080p".to_owned()),
        codec: Some("HEVC".to_owned()),
        hdr: None,
        audio_languages: vec!["eng".to_owned()],
        is_hls: false,
        is_dash: false,
        ip_affinity: IpAffinity::None,
        ip_bound: false,
        local_path: Some("/data/media/movies/The Matrix (1999).mkv".to_owned()),
        media_probe: None,
        subtitles: Vec::new(),
        materialize_id: None,
        score: 10_200,
    }]));

    let svc = SourceLookupService::new(
        make_registry(source, resolver).await,
        local,
        Arc::new(DirectEgressInfo),
        Arc::new(SequentialIds::new("src")),
    );

    let Ok(first) = svc.lookup(query()).await else {
        return;
    };
    assert!(!first.cache_hit);
    assert_eq!(first.sources.len(), 3);
    assert_eq!(first.sources[0].tier, SourceTier::Local);
    assert_eq!(first.sources[1].tier, SourceTier::HttpStream);
    assert_eq!(first.sources[2].tier, SourceTier::HostedFile);
    assert_eq!(search_calls.load(Ordering::SeqCst), 1);

    let Ok(second) = svc.lookup(query()).await else {
        return;
    };
    assert!(second.cache_hit);
    assert_eq!(search_calls.load(Ordering::SeqCst), 1);

    let Some(stream_handle) = first.sources[1].materialize_id.clone() else {
        return;
    };
    let Ok(mat_stream) = svc
        .materialize(MaterializeRequest {
            materialize_id: Some(stream_handle),
            ..MaterializeRequest::default()
        })
        .await
    else {
        return;
    };
    assert!(mat_stream.is_hls);
    assert_eq!(mat_stream.egress_tag, "direct");
    assert_eq!(mat_stream.required_headers.len(), 1);

    let Some(hosted_handle) = first.sources[2].materialize_id.clone() else {
        return;
    };
    let Ok(mat1) = svc
        .materialize(MaterializeRequest {
            materialize_id: Some(hosted_handle),
            ..MaterializeRequest::default()
        })
        .await
    else {
        return;
    };
    assert_eq!(mat1.url.expose(), "https://cdn.example/fresh-1.mkv");
    let Ok(mat2) = svc
        .materialize(MaterializeRequest {
            refresh_handle: Some(mat1.refresh_handle),
            ..MaterializeRequest::default()
        })
        .await
    else {
        return;
    };
    assert_eq!(mat2.url.expose(), "https://cdn.example/fresh-2.mkv");
    assert_eq!(resolve_calls.load(Ordering::SeqCst), 2);
}
