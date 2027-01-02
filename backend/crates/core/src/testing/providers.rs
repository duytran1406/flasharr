//! Fakes for search sources, cache checkers and link resolvers.

use std::{sync::Mutex, time::Duration};

use async_trait::async_trait;

use crate::{
    domain::{
        ids::{ProviderId, SourceId},
        info_hash::InfoHash,
        locator::Locator,
        CoreError,
    },
    ports::{
        CacheChecker, CacheStatus, DirectLink, LinkResolver, RawCandidate, ResolveOutcome,
        SearchCaps, SearchQuery, SearchSource,
    },
};

use super::script::{lock, nothing_scripted, Recorder, Script};

/// A search source. Unscripted searches return no candidates.
pub struct FakeSearchSource {
    id: SourceId,
    caps: SearchCaps,
    delay: Mutex<Option<Duration>>,
    pub results: Script<Result<Vec<RawCandidate>, CoreError>>,
    pub calls: Recorder<SearchQuery>,
}

impl FakeSearchSource {
    /// A source that can search movies, episodes and season packs by title.
    pub fn new(id: SourceId) -> Self {
        let caps = SearchCaps {
            movies: true,
            episodes: true,
            season_packs: true,
            needs_external_ids: false,
        };
        Self {
            id,
            caps,
            delay: Mutex::new(None),
            results: Script::new(),
            calls: Recorder::new(),
        }
    }

    pub fn with_caps(mut self, caps: SearchCaps) -> Self {
        self.caps = caps;
        self
    }

    /// Makes every search wait this long before answering, to test deadlines.
    pub fn set_delay(&self, delay: Option<Duration>) {
        *lock(&self.delay) = delay;
    }
}

#[async_trait]
impl SearchSource for FakeSearchSource {
    fn id(&self) -> SourceId {
        self.id.clone()
    }

    fn capabilities(&self) -> SearchCaps {
        self.caps
    }

    async fn search(&self, query: &SearchQuery) -> Result<Vec<RawCandidate>, CoreError> {
        self.calls.record(query.clone());
        let delay = *lock(&self.delay);
        if let Some(delay) = delay {
            tokio::time::sleep(delay).await;
        }
        self.results.next().unwrap_or_else(|| Ok(Vec::new()))
    }
}

/// A debrid cache checker. Unscripted checks answer for no hash. A call with
/// more hashes than `max_batch` fails with `Invalid`, so batching bugs show up.
pub struct FakeCacheChecker {
    id: ProviderId,
    max_batch: usize,
    pub results: Script<Result<Vec<CacheStatus>, CoreError>>,
    pub calls: Recorder<Vec<InfoHash>>,
}

impl FakeCacheChecker {
    pub fn new(id: ProviderId, max_batch: usize) -> Self {
        Self {
            id,
            max_batch,
            results: Script::new(),
            calls: Recorder::new(),
        }
    }
}

#[async_trait]
impl CacheChecker for FakeCacheChecker {
    fn id(&self) -> ProviderId {
        self.id.clone()
    }

    fn max_batch(&self) -> usize {
        self.max_batch
    }

    async fn check(&self, hashes: &[InfoHash]) -> Result<Vec<CacheStatus>, CoreError> {
        self.calls.record(hashes.to_vec());
        if hashes.len() > self.max_batch {
            return Err(CoreError::invalid(format!(
                "fake: {} hashes exceed the batch limit of {}",
                hashes.len(),
                self.max_batch
            )));
        }
        self.results.next().unwrap_or_else(|| Ok(Vec::new()))
    }
}

/// A file host or debrid resolver. Unscripted `resolve` and `refresh` fail with
/// `Unavailable`; unscripted `release` succeeds.
pub struct FakeLinkResolver {
    id: ProviderId,
    handles: fn(&Locator) -> bool,
    pub resolves: Script<Result<ResolveOutcome, CoreError>>,
    pub refreshes: Script<Result<DirectLink, CoreError>>,
    pub releases: Script<Result<(), CoreError>>,
    pub resolve_calls: Recorder<Locator>,
    pub refresh_calls: Recorder<DirectLink>,
    pub release_calls: Recorder<Locator>,
}

impl FakeLinkResolver {
    /// A resolver that handles every locator.
    pub fn new(id: ProviderId) -> Self {
        Self {
            id,
            handles: |_| true,
            resolves: Script::new(),
            refreshes: Script::new(),
            releases: Script::new(),
            resolve_calls: Recorder::new(),
            refresh_calls: Recorder::new(),
            release_calls: Recorder::new(),
        }
    }

    /// Decides which locators this resolver claims.
    pub fn with_handles(mut self, handles: fn(&Locator) -> bool) -> Self {
        self.handles = handles;
        self
    }
}

#[async_trait]
impl LinkResolver for FakeLinkResolver {
    fn id(&self) -> ProviderId {
        self.id.clone()
    }

    fn handles(&self, locator: &Locator) -> bool {
        (self.handles)(locator)
    }

    async fn resolve(&self, locator: &Locator) -> Result<ResolveOutcome, CoreError> {
        self.resolve_calls.record(locator.clone());
        self.resolves
            .next()
            .unwrap_or_else(|| Err(nothing_scripted("resolve")))
    }

    async fn refresh(&self, link: &DirectLink) -> Result<DirectLink, CoreError> {
        self.refresh_calls.record(link.clone());
        self.refreshes
            .next()
            .unwrap_or_else(|| Err(nothing_scripted("refresh")))
    }

    async fn release(&self, locator: &Locator) -> Result<(), CoreError> {
        self.release_calls.record(locator.clone());
        self.releases.next().unwrap_or(Ok(()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{
        locator::SensitiveUrl,
        media::{ExternalIds, MediaKind, MediaRef, Target},
        ErrorClass,
    };

    fn query() -> SearchQuery {
        let media = MediaRef {
            kind: MediaKind::Movie,
            ids: ExternalIds::default(),
            title: "Film".into(),
            year: Some(2010),
        };
        SearchQuery {
            media,
            target: Target::Movie,
            aliases: Vec::new(),
        }
    }

    fn file(url: &str) -> Locator {
        Locator::HostedFile {
            url: SensitiveUrl::new(url),
        }
    }

    fn candidate(name: &str) -> RawCandidate {
        RawCandidate {
            name: name.into(),
            file_name: None,
            size_bytes: Some(1),
            locator: file("https://host/f"),
            info_hash: None,
            seeders: None,
            origin_label: None,
            cache_hint: None,
            files: Vec::new(),
        }
    }

    #[tokio::test]
    async fn search_source_scripts_records_and_defaults_to_empty() {
        let source = FakeSearchSource::new(SourceId::new("fshare").unwrap());
        source.results.push(Ok(vec![candidate("A")]));
        source.results.push(Err(CoreError::unavailable("down")));
        assert_eq!(source.search(&query()).await.unwrap().len(), 1);
        let error = source.search(&query()).await.unwrap_err();
        assert_eq!(error.class(), &ErrorClass::Unavailable);
        assert!(source.search(&query()).await.unwrap().is_empty());
        assert_eq!(source.calls.count(), 3);
        assert_eq!(source.calls.last().unwrap(), query());
    }

    #[tokio::test]
    async fn search_source_delay_lets_a_deadline_fire_first() {
        let source = FakeSearchSource::new(SourceId::new("slow").unwrap());
        source.set_delay(Some(Duration::from_secs(30)));
        let started = tokio::time::Instant::now();
        let outcome =
            tokio::time::timeout(Duration::from_millis(20), source.search(&query())).await;
        assert!(outcome.is_err(), "the deadline must fire first");
        assert!(started.elapsed() < Duration::from_secs(5));
        assert_eq!(source.calls.count(), 1);

        source.set_delay(Some(Duration::from_millis(1)));
        let answered = tokio::time::timeout(Duration::from_secs(5), source.search(&query())).await;
        assert!(answered.unwrap().unwrap().is_empty());
    }

    #[tokio::test]
    async fn cache_checker_enforces_its_batch_limit() {
        let checker = FakeCacheChecker::new(ProviderId::new("torbox").unwrap(), 2);
        let hash = InfoHash::parse("6162636465666768696a6b6c6d6e6f7071727374").unwrap();
        checker.results.push(Ok(vec![CacheStatus {
            hash: hash.clone(),
            cached: true,
            files: Vec::new(),
        }]));
        assert!(checker.check(std::slice::from_ref(&hash)).await.unwrap()[0].cached);
        let three = vec![hash.clone(), hash.clone(), hash];
        let error = checker.check(&three).await.unwrap_err();
        assert_eq!(error.class(), &ErrorClass::Invalid);
        let sizes: Vec<usize> = checker.calls.calls().iter().map(Vec::len).collect();
        assert_eq!(sizes, vec![1, 3]);
        assert_eq!(checker.max_batch(), 2);
    }

    #[tokio::test]
    async fn link_resolver_scripts_each_method_and_filters_locators() {
        let resolver = FakeLinkResolver::new(ProviderId::new("host").unwrap())
            .with_handles(|locator| matches!(locator, Locator::HostedFile { .. }));
        let folder = Locator::HostedFolder {
            url: SensitiveUrl::new("https://host/d"),
        };
        assert!(resolver.handles(&file("https://host/a")));
        assert!(!resolver.handles(&folder));

        let pending = ResolveOutcome::Pending {
            retry_after: Duration::from_secs(2),
        };
        resolver.resolves.push(Ok(pending.clone()));
        assert_eq!(
            resolver.resolve(&file("https://host/a")).await.unwrap(),
            pending
        );
        let error = resolver.resolve(&file("https://host/a")).await.unwrap_err();
        assert_eq!(error.class(), &ErrorClass::Unavailable);

        let link = DirectLink {
            url: SensitiveUrl::new("https://cdn/x"),
            file_name: "x".into(),
            size_bytes: None,
            expires_at: None,
            reusable: false,
            checksum: None,
            headers: Vec::new(),
            stream_kind: crate::ports::DirectLinkKind::File,
        };
        assert!(resolver.refresh(&link).await.is_err());
        resolver.release(&file("https://host/a")).await.unwrap();
        resolver.release(&file("https://host/a")).await.unwrap();
        let counts = (
            resolver.resolve_calls.count(),
            resolver.refresh_calls.count(),
            resolver.release_calls.count(),
        );
        assert_eq!(counts, (2, 1, 2));
    }
}
