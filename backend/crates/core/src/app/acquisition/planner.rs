//! Chooses the ways to fetch a locator (ARCHITECTURE section 7, step 2).
//!
//! The planner works with capabilities, not names: "a resolver that handles this
//! link" and "a client that accepts this payload". M4 extends it with debrid
//! services and fallbacks; the inputs it needs already come through ports.

use crate::{
    domain::{
        locator::Locator,
        plan::{Executor, Plan},
        CoreError,
    },
    ports::JobPayload,
};

use super::providers::Providers;

/// Builds the plan for a locator, or says why nothing can fetch it.
pub fn plan_for(locator: &Locator, providers: &dyn Providers) -> Result<Plan, CoreError> {
    let executors = match locator {
        Locator::HostedFile { .. } | Locator::HostedFolder { .. } => {
            vec![through_engine(locator, providers)?]
        }
        Locator::Torrent { .. } => vec![through_torrent_client(locator, providers)?],
        Locator::DebridItem { .. } => {
            return Err(CoreError::unavailable(
                "Items that already live on a debrid service cannot be fetched yet.",
            ))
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
    })
}

/// A torrent: a client that takes torrents does the whole job.
fn through_torrent_client(
    locator: &Locator,
    providers: &dyn Providers,
) -> Result<Executor, CoreError> {
    let payload = JobPayload::Torrent(locator.clone());
    providers
        .clients()
        .into_iter()
        .find(|client| client.accepts(&payload))
        .map(|client| Executor::External {
            client: client.id(),
        })
        .ok_or_else(|| {
            CoreError::unavailable("No download client that takes torrents is configured.")
        })
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::{
        domain::{
            ids::{ClientId, ProviderId},
            info_hash::InfoHash,
            locator::{SensitiveUrl, TorrentSource},
            ErrorClass,
        },
        ports::{DownloadClient, LinkResolver},
        testing::{FakeDownloadClient, FakeLinkResolver, FixedProviders},
    };

    fn file(url: &str) -> Locator {
        Locator::HostedFile {
            url: SensitiveUrl::new(url),
        }
    }

    fn engine() -> Arc<FakeDownloadClient> {
        Arc::new(
            FakeDownloadClient::new(ClientId::new("engine").unwrap())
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
        let plan = plan_for(&file("https://b.example/f/1"), &providers).unwrap();
        assert_eq!(plan.steps().len(), 1);
        assert_eq!(
            plan.current().unwrap().executor,
            Executor::Engine {
                client: ClientId::new("engine").unwrap(),
                resolver: ProviderId::new("host-b").unwrap(),
            }
        );
    }

    #[test]
    fn a_link_nobody_handles_is_unavailable_and_says_what_to_do() {
        let providers = FixedProviders::new(
            vec![host_resolver("host-a", "a.example") as Arc<dyn LinkResolver>],
            vec![engine() as Arc<dyn DownloadClient>],
        );
        let error = plan_for(&file("https://other.example/x"), &providers).unwrap_err();
        assert_eq!(error.class(), &ErrorClass::Unavailable);
        assert!(error.message().contains("Settings"));
    }

    #[test]
    fn no_client_for_http_is_unavailable() {
        let providers = FixedProviders::new(
            vec![host_resolver("host-a", "a.example") as Arc<dyn LinkResolver>],
            Vec::new(),
        );
        let error = plan_for(&file("https://a.example/x"), &providers).unwrap_err();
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
        let only_http = FixedProviders::new(Vec::new(), vec![engine() as Arc<dyn DownloadClient>]);
        assert!(plan_for(&torrent, &only_http).is_err());

        let second = Arc::new(FakeDownloadClient::new(ClientId::new("client-2").unwrap()));
        let with_second = FixedProviders::new(Vec::new(), vec![second as Arc<dyn DownloadClient>]);
        let plan = plan_for(&torrent, &with_second).unwrap();
        assert_eq!(
            plan.current().unwrap().executor,
            Executor::External {
                client: ClientId::new("client-2").unwrap()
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
        assert!(plan_for(&item, &providers).is_err());
    }
}
