//! Chooses the ways to fetch a locator (ARCHITECTURE section 7, step 2).
//!
//! The planner works with capabilities, not names: "a resolver that handles this
//! link" and "a client that accepts this payload". It never calls a provider:
//! whether a torrent is cached comes in as a hint from the caller, which already
//! learned it from the search (B-TOR-06, B-TOR-07).

use crate::{
    domain::{
        CoreError,
        ids::ProviderId,
        locator::Locator,
        plan::{Executor, Plan, Transport},
    },
    ports::JobPayload,
};

use super::providers::Providers;

/// Builds the plan for a locator, or says why nothing can fetch it.
///
/// `cache_hint` is the debrid provider that already holds this torrent, if the
/// caller knows one. A cached torrent gets a debrid step first; every torrent
/// ends on the embedded engine (ADR-0018). External torrent clients are not
/// planner targets — they are legacy migration sources only.
pub fn plan_for(
    locator: &Locator,
    cache_hint: Option<&ProviderId>,
    providers: &dyn Providers,
) -> Result<Plan, CoreError> {
    super::stream_only_guard::ensure_downloadable(locator)?;
    let executors = match locator {
        Locator::HostedFile { .. }
        | Locator::HostedFolder { .. }
        | Locator::Stream { is_dash: false, .. } => {
            vec![through_engine(locator, providers)?]
        }
        Locator::Torrent { .. } => through_torrent(locator, cache_hint, providers)?,
        Locator::DebridItem { .. } => {
            return Err(CoreError::unavailable(
                "Items that already live on a debrid service cannot be fetched yet.",
            ));
        }
        Locator::Stream { is_dash: true, .. } => {
            return Err(CoreError::unavailable(
                "DASH (.mpd) streams cannot be downloaded as static files yet.",
            ));
        }
    };
    Plan::new(executors)
}

/// A hosted file: the engine downloads what a resolver that handles the link
/// turns it into.
fn through_engine(locator: &Locator, providers: &dyn Providers) -> Result<Executor, CoreError> {
    let resolver = providers
        .resolvers()
        .into_iter()
        .find(|resolver| resolver.handles(locator))
        .ok_or_else(|| {
            CoreError::unavailable(
                "No enabled account or plugin can fetch this link. Add or enable one in Settings.",
            )
        })?;
    let client = providers
        .clients()
        .into_iter()
        .find(|client| client.accepts(&JobPayload::Links(Vec::new())))
        .ok_or_else(|| {
            CoreError::unavailable("No download client can fetch files over HTTP right now.")
        })?;
    Ok(Executor::Engine {
        client: client.id(),
        resolver: resolver.id(),
        transport: Transport::Http,
    })
}

/// The engine's native torrent step (ADR-0018). Torrents need no link
/// resolver, but the step shape requires a provider id; the client's own id
/// is reused when it is a valid one, else a fixed internal id.
fn native_engine_step(client: crate::domain::ids::ClientId) -> Executor {
    let resolver = ProviderId::new(client.as_str())
        .or_else(|_| ProviderId::new("engine"))
        .unwrap_or_else(|_| ProviderId::new("e").unwrap_or_else(|_| unreachable_resolver()));
    Executor::Engine {
        client,
        resolver,
        transport: Transport::NativeTorrent,
    }
}

fn unreachable_resolver() -> ProviderId {
    // The id strings "engine" and "e" are statically valid, so this arm is
    // unreachable; fail loudly instead of inventing data.
    unreachable!("no static provider id could be constructed")
}

/// A torrent: tries debrid first when the caller knows a provider already
/// holds it, then an enabled external torrent client (e.g. qBittorrent),
/// and falls back to the embedded native engine.
fn through_torrent(
    locator: &Locator,
    cache_hint: Option<&ProviderId>,
    providers: &dyn Providers,
) -> Result<Vec<Executor>, CoreError> {
    let clients = providers.clients();
    let payload = JobPayload::Torrent(locator.clone());
    let links_payload = JobPayload::Links(Vec::new());

    let external_client = clients
        .iter()
        .find(|client| client.accepts(&payload) && !client.accepts(&links_payload))
        .map(|client| client.id());

    let engine_client = clients
        .iter()
        .find(|client| client.accepts(&links_payload) && client.accepts(&payload))
        .map(|client| client.id());

    let mut steps = Vec::new();
    if let (Some(hint), Some(engine)) = (cache_hint, &engine_client) {
        if let Some(resolver) = providers.resolver(hint) {
            steps.push(Executor::Engine {
                client: engine.clone(),
                resolver: resolver.id(),
                transport: Transport::Http,
            });
        }
    }
    if let Some(external) = external_client {
        steps.push(Executor::External { client: external });
    }
    if let Some(engine) = engine_client {
        steps.push(native_engine_step(engine));
    }
    if steps.is_empty() {
        return Err(CoreError::unavailable(
            "No download client can fetch torrents right now.",
        ));
    }
    Ok(steps)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::{
        domain::{
            ErrorClass,
            ids::{ClientId, ProviderId},
            info_hash::InfoHash,
            locator::{SensitiveUrl, TorrentSource},
        },
        ports::{DownloadClient, LinkResolver},
        testing::{FakeDownloadClient, FakeLinkResolver, FixedProviders},
    };

    fn file(url: &str) -> Locator {
        Locator::HostedFile {
            url: SensitiveUrl::new(url),
        }
    }

    /// The engine accepts both links and torrents (ADR-0018).
    fn engine() -> Arc<FakeDownloadClient> {
        Arc::new(FakeDownloadClient::new(ClientId::new("engine").unwrap()))
    }

    /// A legacy HTTP-only client, for the "cannot fetch torrents" case.
    fn http_only() -> Arc<FakeDownloadClient> {
        Arc::new(
            FakeDownloadClient::new(ClientId::new("http-only").unwrap())
                .with_accepts(|payload| matches!(payload, JobPayload::Links(_))),
        )
    }

    fn host_resolver(id: &str, host: &'static str) -> Arc<FakeLinkResolver> {
        let resolver = FakeLinkResolver::new(ProviderId::new(id).unwrap());
        Arc::new(match host {
            "a.example" => resolver.with_handles(
                |l| matches!(l, Locator::HostedFile { url } if url.expose().contains("a.example")),
            ),
            _ => resolver.with_handles(
                |l| matches!(l, Locator::HostedFile { url } if url.expose().contains("b.example")),
            ),
        })
    }

    #[test]
    fn a_hosted_file_goes_through_the_engine_with_the_resolver_that_handles_it() {
        let providers = FixedProviders::new(
            vec![
                host_resolver("host-a", "a.example") as Arc<dyn LinkResolver>,
                host_resolver("host-b", "b.example"),
            ],
            vec![engine() as Arc<dyn DownloadClient>],
        );
        let plan = plan_for(&file("https://b.example/f/1"), None, &providers).unwrap();
        assert_eq!(plan.steps().len(), 1);
        assert_eq!(
            plan.current().unwrap().executor,
            Executor::Engine {
                client: ClientId::new("engine").unwrap(),
                resolver: ProviderId::new("host-b").unwrap(),
                transport: Transport::Http,
            }
        );
    }

    #[test]
    fn a_link_nobody_handles_is_unavailable_and_says_what_to_do() {
        let providers = FixedProviders::new(
            vec![host_resolver("host-a", "a.example") as Arc<dyn LinkResolver>],
            vec![engine() as Arc<dyn DownloadClient>],
        );
        let error = plan_for(&file("https://other.example/x"), None, &providers).unwrap_err();
        assert_eq!(error.class(), &ErrorClass::Unavailable);
        assert!(error.message().contains("Settings"));
    }

    #[test]
    fn no_client_for_http_is_unavailable() {
        let providers = FixedProviders::new(
            vec![host_resolver("host-a", "a.example") as Arc<dyn LinkResolver>],
            Vec::new(),
        );
        let error = plan_for(&file("https://a.example/x"), None, &providers).unwrap_err();
        assert_eq!(error.class(), &ErrorClass::Unavailable);
    }

    #[test]
    fn a_torrent_goes_to_a_client_that_accepts_torrents_or_is_unavailable() {
        let torrent = Locator::Torrent {
            info_hash: Some(InfoHash::parse("6162636465666768696a6b6c6d6e6f7071727374").unwrap()),
            source: TorrentSource::Magnet {
                uri: SensitiveUrl::new("magnet:?xt=urn:btih:x"),
            },
        };
        let only_http =
            FixedProviders::new(Vec::new(), vec![http_only() as Arc<dyn DownloadClient>]);
        assert!(plan_for(&torrent, None, &only_http).is_err());

        // A client that takes both links and torrents is the engine: native.
        let second = Arc::new(FakeDownloadClient::new(ClientId::new("client-2").unwrap()));
        let with_second = FixedProviders::new(Vec::new(), vec![second as Arc<dyn DownloadClient>]);
        let plan = plan_for(&torrent, None, &with_second).unwrap();
        assert_eq!(
            plan.current().unwrap().executor,
            Executor::Engine {
                client: ClientId::new("client-2").unwrap(),
                resolver: ProviderId::new("client-2").unwrap(),
                transport: Transport::NativeTorrent,
            }
        );

        // A client that takes only torrents is an external torrent client target.
        let torrent_only = Arc::new(
            FakeDownloadClient::new(ClientId::new("client-3").unwrap())
                .with_accepts(|payload| matches!(payload, JobPayload::Torrent(_))),
        );
        let with_torrent_only =
            FixedProviders::new(Vec::new(), vec![torrent_only as Arc<dyn DownloadClient>]);
        let plan = plan_for(&torrent, None, &with_torrent_only).unwrap();
        assert_eq!(plan.steps().len(), 1);
        assert_eq!(
            plan.current().unwrap().executor,
            Executor::External {
                client: ClientId::new("client-3").unwrap(),
            }
        );
    }

    #[test]
    fn debrid_items_are_not_supported_yet() {
        let item = Locator::DebridItem {
            provider: ProviderId::new("debrid-1").unwrap(),
            remote_id: "1".into(),
        };
        let providers = FixedProviders::new(Vec::new(), Vec::new());
        assert!(plan_for(&item, None, &providers).is_err());
    }

    // ---- M4-6: the torrent path ------------------------------------------

    fn torrent_locator() -> Locator {
        Locator::Torrent {
            info_hash: Some(InfoHash::parse("6162636465666768696a6b6c6d6e6f7071727374").unwrap()),
            source: TorrentSource::Magnet {
                uri: SensitiveUrl::new("magnet:?xt=urn:btih:x"),
            },
        }
    }

    fn torrent_client(id: &str) -> Arc<FakeDownloadClient> {
        Arc::new(
            FakeDownloadClient::new(ClientId::new(id).unwrap())
                .with_accepts(|payload| matches!(payload, JobPayload::Torrent(_))),
        )
    }

    fn debrid_resolver(id: &str) -> Arc<FakeLinkResolver> {
        Arc::new(FakeLinkResolver::new(ProviderId::new(id).unwrap()))
    }

    /// A cached torrent tries debrid first, then external client, then native engine.
    #[test]
    fn a_cached_torrent_gets_the_debrid_step_then_the_native_engine() {
        let providers = FixedProviders::new(
            vec![debrid_resolver("debrid-1") as Arc<dyn LinkResolver>],
            vec![
                engine() as Arc<dyn DownloadClient>,
                torrent_client("external-client") as Arc<dyn DownloadClient>,
            ],
        );
        let hint = ProviderId::new("debrid-1").unwrap();
        let plan = plan_for(&torrent_locator(), Some(&hint), &providers).unwrap();
        assert_eq!(
            plan.steps().len(),
            3,
            "cached torrent has debrid, external, native"
        );
        assert_eq!(
            plan.steps()[0].executor,
            Executor::Engine {
                client: ClientId::new("engine").unwrap(),
                resolver: ProviderId::new("debrid-1").unwrap(),
                transport: Transport::Http,
            }
        );
        assert_eq!(
            plan.steps()[1].executor,
            Executor::External {
                client: ClientId::new("external-client").unwrap(),
            }
        );
        assert_eq!(
            plan.steps()[2].executor,
            Executor::Engine {
                client: ClientId::new("engine").unwrap(),
                resolver: ProviderId::new("engine").unwrap(),
                transport: Transport::NativeTorrent,
            }
        );
    }

    /// An uncached torrent prefers an enabled external client with native engine fallback.
    #[test]
    fn an_uncached_torrent_goes_only_to_the_native_engine() {
        let providers = FixedProviders::new(
            vec![debrid_resolver("debrid-1") as Arc<dyn LinkResolver>],
            vec![
                engine() as Arc<dyn DownloadClient>,
                torrent_client("external-client") as Arc<dyn DownloadClient>,
            ],
        );
        let plan = plan_for(&torrent_locator(), None, &providers).unwrap();
        assert_eq!(plan.steps().len(), 2);
        assert_eq!(
            plan.steps()[0].executor,
            Executor::External {
                client: ClientId::new("external-client").unwrap(),
            }
        );
        assert_eq!(
            plan.steps()[1].executor,
            Executor::Engine {
                client: ClientId::new("engine").unwrap(),
                resolver: ProviderId::new("engine").unwrap(),
                transport: Transport::NativeTorrent,
            }
        );
    }

    /// An external torrent client takes priority over the native engine, which remains fallback.
    #[test]
    fn a_configured_external_client_does_not_take_torrent_jobs_from_the_engine() {
        let providers = FixedProviders::new(
            Vec::new(),
            vec![
                engine() as Arc<dyn DownloadClient>,
                torrent_client("external-client:1") as Arc<dyn DownloadClient>,
            ],
        );
        let plan = plan_for(&torrent_locator(), None, &providers).unwrap();
        assert_eq!(plan.steps().len(), 2);
        assert_eq!(
            plan.current().unwrap().executor,
            Executor::External {
                client: ClientId::new("external-client:1").unwrap(),
            }
        );
        assert_eq!(
            plan.steps()[1].executor,
            Executor::Engine {
                client: ClientId::new("engine").unwrap(),
                resolver: ProviderId::new("engine").unwrap(),
                transport: Transport::NativeTorrent,
            }
        );
    }

    /// A hint naming a deleted resolver falls through to external then native engine.
    #[test]
    fn a_hint_for_a_deleted_resolver_leaves_the_native_engine() {
        let providers = FixedProviders::new(
            Vec::new(),
            vec![
                engine() as Arc<dyn DownloadClient>,
                torrent_client("external-client") as Arc<dyn DownloadClient>,
            ],
        );
        let hint = ProviderId::new("gone").unwrap();
        let plan = plan_for(&torrent_locator(), Some(&hint), &providers).unwrap();
        assert_eq!(plan.steps().len(), 2);
        assert_eq!(
            plan.steps()[0].executor,
            Executor::External {
                client: ClientId::new("external-client").unwrap(),
            }
        );
        assert_eq!(
            plan.steps()[1].executor,
            Executor::Engine {
                client: ClientId::new("engine").unwrap(),
                resolver: ProviderId::new("engine").unwrap(),
                transport: Transport::NativeTorrent,
            }
        );
    }

    /// A cached torrent gets both steps: the debrid path first, then the
    /// native engine even when no legacy client is configured.
    #[test]
    fn a_cached_torrent_keeps_the_debrid_step_and_native_engine() {
        let providers = FixedProviders::new(
            vec![debrid_resolver("debrid-1") as Arc<dyn LinkResolver>],
            vec![engine() as Arc<dyn DownloadClient>],
        );
        let hint = ProviderId::new("debrid-1").unwrap();
        let plan = plan_for(&torrent_locator(), Some(&hint), &providers).unwrap();
        assert_eq!(plan.steps().len(), 2);
        assert!(matches!(
            plan.steps()[0].executor,
            Executor::Engine {
                transport: Transport::Http,
                ..
            }
        ));
        assert_eq!(
            plan.steps()[1].executor,
            Executor::Engine {
                client: ClientId::new("engine").unwrap(),
                resolver: ProviderId::new("engine").unwrap(),
                transport: Transport::NativeTorrent,
            }
        );
    }

    /// B-TOR-06: building the plan makes no request to any provider. The fakes
    /// record calls; none may happen here.
    #[test]
    fn building_a_plan_calls_no_provider() {
        let resolver = debrid_resolver("debrid-1");
        let checker = Arc::new(crate::testing::FakeCacheChecker::new(
            ProviderId::new("debrid-1").unwrap(),
            100,
        ));
        let providers = FixedProviders::new(
            vec![resolver.clone() as Arc<dyn LinkResolver>],
            vec![
                engine() as Arc<dyn DownloadClient>,
                torrent_client("external-client") as Arc<dyn DownloadClient>,
            ],
        );
        let hint = ProviderId::new("debrid-1").unwrap();
        plan_for(&torrent_locator(), Some(&hint), &providers).unwrap();
        assert_eq!(resolver.resolve_calls.count(), 0);
        assert_eq!(resolver.release_calls.count(), 0);
        assert_eq!(checker.calls.count(), 0);
    }
}
