//! `LinkResolver` for Fshare file links (`specs/fshare.md` rules 23-31).
//!
//! Order: the API (`api/session/download`) with the API session; if that fails,
//! the web download form with a web session. When both fail the error keeps
//! both causes and takes the most specific class (bug B-FSH-05). A refused API
//! session is dropped so the next call logs in again.

use std::{
    collections::{HashMap, VecDeque},
    sync::{Arc, Mutex, PoisonError},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use async_trait::async_trait;
use flasharr_core::{
    domain::{CoreError, ErrorClass, Locator, ProviderId, SensitiveUrl, Timestamp},
    ports::{DirectLink, LinkResolver, ResolveOutcome},
};

use super::{
    client::FileInfo,
    links::{FshareLink, LinkKind},
    session::{Session, SessionManager},
};

/// How long a direct link is assumed to work (the legacy assumption, not
/// documented by Fshare; an expired link is refreshed on 403 anyway).
pub const LINK_LIFETIME: Duration = Duration::from_secs(6 * 60 * 60);
/// Direct links remembered for [`LinkResolver::refresh`].
const REMEMBERED_LINKS: usize = 1_000;

/// Resolves Fshare file links for one account.
pub struct FshareResolver {
    id: ProviderId,
    sessions: Arc<SessionManager>,
    /// Direct link → the Fshare link it came from, for refresh. The port's
    /// `DirectLink` does not carry its source, so it is kept here (in memory;
    /// after a restart the acquisition is resolved again from its locator).
    origins: Mutex<(HashMap<String, FshareLink>, VecDeque<String>)>,
}

impl FshareResolver {
    pub fn new(id: ProviderId, sessions: Arc<SessionManager>) -> Self {
        Self {
            id,
            sessions,
            origins: Mutex::new((HashMap::new(), VecDeque::new())),
        }
    }

    async fn direct_link(&self, link: &FshareLink) -> Result<DirectLink, CoreError> {
        let client = self.sessions.client();
        let info = match client.file_info(&link.code).await {
            Ok(info) => info,
            Err(error) if error.class() == &ErrorClass::NotFound => return Err(error),
            Err(error) => {
                tracing::warn!(error = %error, "Fshare file information unavailable; continuing");
                FileInfo::default()
            }
        };
        let url = self.link_through_api_or_web(link).await?;
        self.remember(&url, link);
        Ok(DirectLink {
            url: SensitiveUrl::new(url),
            file_name: safe_file_name(info.name.as_deref().unwrap_or(&link.code)),
            size_bytes: info.size.filter(|size| *size > 0),
            expires_at: Some(expiry()),
            // T-E staging acceptance (2026-11-24) proved Fshare direct links
            // survive the range probe: the CDN honors repeated Range requests
            // on the same URL within the session lifetime.
            reusable: true,
            checksum: None,
            headers: Vec::new(),
            stream_kind: flasharr_core::ports::DirectLinkKind::File,
        })
    }

    async fn link_through_api_or_web(&self, link: &FshareLink) -> Result<String, CoreError> {
        let client = self.sessions.client();
        let page = link.page_url(&client.endpoints.web)?;
        let api_error = match self.sessions.session().await? {
            Session::Api(api) => match client.download_link(&api, &page).await {
                Ok(url) => return Ok(url),
                Err(error) => {
                    if matches!(error.class(), ErrorClass::RateLimited { .. }) {
                        return Err(error);
                    }
                    if error.class() == &ErrorClass::Auth {
                        self.sessions.drop_api().await;
                    }
                    if error.class() == &ErrorClass::NotFound {
                        return Err(error);
                    }
                    Some(error)
                }
            },
            Session::Web(_) => None,
        };
        let web_result = match self.sessions.web_session().await {
            Ok(web) => client.web_download_link(&web, link).await,
            Err(error) => Err(error),
        };
        match (web_result, api_error) {
            (Ok(url), _) => Ok(url),
            (Err(web_error), api_error) => {
                if web_error.class() == &ErrorClass::Auth {
                    self.sessions.drop_web().await;
                }
                Err(match api_error {
                    Some(api_error) => super::errors::combine(&api_error, &web_error),
                    None => web_error,
                })
            }
        }
    }

    fn remember(&self, direct: &str, link: &FshareLink) {
        let mut guard = self.origins.lock().unwrap_or_else(PoisonError::into_inner);
        let (map, order) = &mut *guard;
        if map.insert(direct.to_owned(), link.clone()).is_none() {
            order.push_back(direct.to_owned());
        }
        while order.len() > REMEMBERED_LINKS {
            if let Some(oldest) = order.pop_front() {
                map.remove(&oldest);
            }
        }
    }

    fn origin_of(&self, direct: &str) -> Option<FshareLink> {
        let guard = self.origins.lock().unwrap_or_else(PoisonError::into_inner);
        guard.0.get(direct).cloned()
    }
}

#[async_trait]
impl LinkResolver for FshareResolver {
    fn id(&self) -> ProviderId {
        self.id.clone()
    }

    fn handles(&self, locator: &Locator) -> bool {
        match locator {
            Locator::HostedFile { url } => {
                FshareLink::parse(url.expose()).is_ok_and(|link| link.kind == LinkKind::File)
            }
            _ => false,
        }
    }

    async fn resolve(&self, locator: &Locator) -> Result<ResolveOutcome, CoreError> {
        let Locator::HostedFile { url } = locator else {
            return Err(CoreError::unavailable("Fshare resolves file links only"));
        };
        let link = FshareLink::parse(url.expose())?;
        if link.kind != LinkKind::File {
            return Err(CoreError::invalid(
                "an Fshare folder link cannot be downloaded as a file",
            ));
        }
        Ok(ResolveOutcome::Ready(vec![self.direct_link(&link).await?]))
    }

    async fn refresh(&self, link: &DirectLink) -> Result<DirectLink, CoreError> {
        let origin = self.origin_of(link.url.expose()).ok_or_else(|| {
            CoreError::unavailable("Fshare: this link was not resolved here; resolve it again")
        })?;
        let mut fresh = self.direct_link(&origin).await?;
        fresh.file_name.clone_from(&link.file_name);
        Ok(fresh)
    }

    async fn release(&self, _locator: &Locator) -> Result<(), CoreError> {
        Ok(())
    }
}

/// A file name without path separators or parent references.
fn safe_file_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| {
            if matches!(c, '/' | '\\' | '\0') {
                '_'
            } else {
                c
            }
        })
        .collect();
    let trimmed = cleaned.trim().trim_matches('.').to_owned();
    if trimmed.is_empty() {
        "download".to_owned()
    } else {
        trimmed
    }
}

fn expiry() -> Timestamp {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| {
            i64::try_from(elapsed.as_millis()).unwrap_or(i64::MAX)
        });
    let lifetime = i64::try_from(LINK_LIFETIME.as_millis()).unwrap_or(i64::MAX);
    Timestamp(now).plus_millis(lifetime)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_names_cannot_escape_the_folder() {
        assert_eq!(safe_file_name("Movie (2010).mkv"), "Movie (2010).mkv");
        assert_eq!(safe_file_name("../../etc/passwd"), "_.._etc_passwd");
        assert_eq!(safe_file_name(".."), "download");
        assert_eq!(safe_file_name("a\\b"), "a_b");
    }
}
