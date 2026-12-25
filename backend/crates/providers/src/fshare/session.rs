//! Login, session reuse, encrypted persistence and anti-shadow-ban backoff
//! (`specs/fshare.md` rules 5-15).
//!
//! - One login at a time per instance; callers wait for it and share the result.
//! - Sessions and cached account info persist in `SecretStore` (AES-256-GCM)
//!   keyed by instance id + credential fingerprint, so restarts reuse the live
//!   session instead of forcing a fresh login and credential edits automatically
//!   invalidate the old session.
//! - An API session is reused without a check for 15 minutes; a web session for
//!   20 minutes; cached `AccountInfo` for 30 minutes so the 60s `HealthMonitor`
//!   stops hammering `/api/user/get` or triggering unnecessary re-logins.
//! - Escalating back-off after failures: `0, 5s, 10s, 60s, 5m, 15m, 30m`
//!   (exceeding the 60s `HealthMonitor` interval). Rate-limited / WAF login
//!   responses honor the full cooldown and do NOT cascade into `web_login`.

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use flasharr_core::{
    domain::{CoreError, ErrorClass},
    ports::{Secret, SecretStore},
};
use serde::{Deserialize, Serialize};
use tokio::sync::Mutex;

use super::{
    client::{AccountInfo, ApiSession, FshareClient},
    errors,
    web::WebSession,
};

/// Reuse an API session without checking it for this long.
pub const API_SESSION_TRUST: Duration = Duration::from_secs(15 * 60);
/// Reuse a web session without checking it for this long.
pub const WEB_SESSION_TRUST: Duration = Duration::from_secs(20 * 60);
/// Reuse cached account details for health checks for this long.
pub const ACCOUNT_INFO_TRUST: Duration = Duration::from_secs(30 * 60);
/// Wait before the next login after 0, 1, 2, 3, 4, 5 and 6+ consecutive failures.
pub const LOGIN_BACKOFF: [Duration; 7] = [
    Duration::from_secs(0),
    Duration::from_secs(5),
    Duration::from_secs(10),
    Duration::from_secs(60),
    Duration::from_secs(5 * 60),
    Duration::from_secs(15 * 60),
    Duration::from_secs(30 * 60),
];

const SESSION_SECRET_NAME: &str = "_fshare_session";

/// The account an instance logs in with.
#[derive(Debug, Clone)]
pub struct Credentials {
    pub email: String,
    pub password: Secret,
}

/// A usable session of either tier.
#[derive(Debug, Clone)]
pub enum Session {
    Api(ApiSession),
    Web(WebSession),
}

/// Health snapshot served by [`SessionManager::account_health`].
#[derive(Debug, Clone)]
pub enum AccountHealth {
    Api(AccountInfo),
    Web,
}

/// The current time. Tests replace it.
pub type Now = Arc<dyn Fn() -> Instant + Send + Sync>;

struct SessionPersistence {
    store: Arc<dyn SecretStore>,
    scope: String,
    fingerprint: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct StoredSession {
    fingerprint: String,
    #[serde(default)]
    api_session_id: Option<String>,
    #[serde(default)]
    api_token: Option<String>,
    #[serde(default)]
    web_cookies: Option<String>,
    #[serde(default)]
    web_csrf: Option<String>,
    #[serde(default)]
    account_type: Option<String>,
    #[serde(default)]
    account_premium: Option<bool>,
    #[serde(default)]
    account_vip_until: Option<u64>,
    #[serde(default)]
    account_traffic_used: Option<u64>,
}

struct CachedSession<T> {
    value: T,
    checked_at: Instant,
    needs_validation: bool,
}

#[derive(Default)]
struct State {
    hydrated: bool,
    api: Option<CachedSession<ApiSession>>,
    web: Option<CachedSession<WebSession>>,
    account: Option<CachedSession<AccountInfo>>,
    failures: u32,
    last_failure: Option<Instant>,
    cooldown_until: Option<Instant>,
}

/// Deterministic 128-bit fingerprint of `(email, password, app_key)` without
/// storing plaintext secrets (dual-seed FNV-1a).
pub fn credential_fingerprint(email: &str, password: &Secret, app_key: &Secret) -> String {
    let mut h1: u64 = 0xcbf2_9ce4_8422_2325;
    let mut h2: u64 = 0x8422_2325_cbf2_9ce4;
    for chunk in [
        email.trim().to_ascii_lowercase().as_bytes(),
        &[0],
        password.expose().as_bytes(),
        &[0],
        app_key.expose().as_bytes(),
    ] {
        for &b in chunk {
            h1 ^= u64::from(b);
            h1 = h1.wrapping_mul(0x0100_0000_01b3);
            h2 ^= u64::from(b.wrapping_add(0x5a));
            h2 = h2.wrapping_mul(0x0100_0000_01b3);
        }
    }
    format!("{h1:016x}{h2:016x}")
}

/// The sessions of one instance.
pub struct SessionManager {
    client: Arc<FshareClient>,
    credentials: Credentials,
    persistence: Option<SessionPersistence>,
    state: Mutex<State>,
    now: Now,
}

impl SessionManager {
    pub fn new(client: Arc<FshareClient>, credentials: Credentials, now: Now) -> Self {
        Self {
            client,
            credentials,
            persistence: None,
            state: Mutex::new(State::default()),
            now,
        }
    }

    /// Persists sessions and cached account status in `store` under `scope`,
    /// tagged with `fingerprint` so credential changes discard stale sessions.
    pub fn with_persistence(
        mut self,
        store: Arc<dyn SecretStore>,
        scope: impl Into<String>,
        fingerprint: String,
    ) -> Self {
        self.persistence = Some(SessionPersistence {
            store,
            scope: scope.into(),
            fingerprint,
        });
        self
    }

    /// The client this manager logs in with.
    pub fn client(&self) -> &Arc<FshareClient> {
        &self.client
    }

    /// A usable session: the API one if possible, else the web one, logging in
    /// when neither is usable.
    pub async fn session(&self) -> Result<Session, CoreError> {
        let mut state = self.state.lock().await;
        self.hydrate_once(&mut state).await;
        if let Some(api) = self.usable_api(&mut state).await? {
            return Ok(Session::Api(api));
        }
        if let Some(web) = self.usable_web(&mut state).await? {
            return Ok(Session::Web(web));
        }
        self.login(&mut state).await
    }

    /// Account health snapshot that reuses cached `AccountInfo` within
    /// [`ACCOUNT_INFO_TRUST`] so background health ticks never spam Fshare.
    pub async fn account_health(&self) -> Result<AccountHealth, CoreError> {
        let mut state = self.state.lock().await;
        self.hydrate_once(&mut state).await;
        let now = (self.now)();

        if let (Some(api), Some(account)) = (&state.api, &state.account) {
            if !api.needs_validation
                && !account.needs_validation
                && now.duration_since(api.checked_at) < API_SESSION_TRUST
                && now.duration_since(account.checked_at) < ACCOUNT_INFO_TRUST
            {
                return Ok(AccountHealth::Api(account.value.clone()));
            }
        }

        if let Some(api) = self.usable_api(&mut state).await? {
            let now = (self.now)();
            if let Some(account) = &state.account {
                if !account.needs_validation
                    && now.duration_since(account.checked_at) < ACCOUNT_INFO_TRUST
                {
                    return Ok(AccountHealth::Api(account.value.clone()));
                }
            }
            match self.client.account(&api).await {
                Ok(info) => {
                    let now = (self.now)();
                    state.api = Some(CachedSession {
                        value: api,
                        checked_at: now,
                        needs_validation: false,
                    });
                    state.account = Some(CachedSession {
                        value: info.clone(),
                        checked_at: now,
                        needs_validation: false,
                    });
                    self.persist(&state).await;
                    return Ok(AccountHealth::Api(info));
                }
                Err(error) if error.class() == &ErrorClass::Auth => {
                    state.api = None;
                    state.account = None;
                    self.persist(&state).await;
                }
                Err(error) => return Err(error),
            }
        }

        if self.usable_web(&mut state).await?.is_some() {
            return Ok(AccountHealth::Web);
        }

        match self.login(&mut state).await? {
            Session::Api(api) => match self.client.account(&api).await {
                Ok(info) => {
                    let now = (self.now)();
                    state.account = Some(CachedSession {
                        value: info.clone(),
                        checked_at: now,
                        needs_validation: false,
                    });
                    self.persist(&state).await;
                    Ok(AccountHealth::Api(info))
                }
                Err(error) => Err(error),
            },
            Session::Web(_) => Ok(AccountHealth::Web),
        }
    }

    /// A usable web session, logging in through the web form if needed. Used
    /// when the API cannot give a link.
    pub async fn web_session(&self) -> Result<WebSession, CoreError> {
        let mut state = self.state.lock().await;
        self.hydrate_once(&mut state).await;
        if let Some(web) = self.usable_web(&mut state).await? {
            return Ok(web);
        }
        self.check_backoff(&state)?;
        let result = self
            .client
            .web_login(&self.credentials.email, &self.credentials.password)
            .await;
        self.record(&mut state, result.as_ref().err());
        let web = result?;
        state.web = Some(CachedSession {
            value: web.clone(),
            checked_at: (self.now)(),
            needs_validation: false,
        });
        self.persist(&state).await;
        Ok(web)
    }

    /// Forgets the API session, for example after Fshare refused it.
    pub async fn drop_api(&self) {
        let mut state = self.state.lock().await;
        state.api = None;
        state.account = None;
        self.persist(&state).await;
    }

    /// Forgets the web session.
    pub async fn drop_web(&self) {
        let mut state = self.state.lock().await;
        state.web = None;
        self.persist(&state).await;
    }

    /// Consecutive failed logins.
    pub async fn failures(&self) -> u32 {
        self.state.lock().await.failures
    }

    async fn hydrate_once(&self, state: &mut State) {
        if state.hydrated {
            return;
        }
        state.hydrated = true;
        let Some(p) = &self.persistence else {
            return;
        };
        let raw = match p.store.get(&p.scope, SESSION_SECRET_NAME).await {
            Ok(Some(secret)) => secret,
            Ok(None) => return,
            Err(error) => {
                tracing::warn!(error = %error, "could not read persisted Fshare session");
                return;
            }
        };
        let Ok(stored) = serde_json::from_str::<StoredSession>(raw.expose()) else {
            let _ = p.store.delete(&p.scope, SESSION_SECRET_NAME).await;
            return;
        };
        if stored.fingerprint != p.fingerprint {
            tracing::info!("Fshare credentials changed; clearing persisted session");
            let _ = p.store.delete(&p.scope, SESSION_SECRET_NAME).await;
            return;
        }
        let now = (self.now)();
        if let (Some(sid), Some(tok)) = (stored.api_session_id, stored.api_token) {
            if !sid.is_empty() && !tok.is_empty() {
                state.api = Some(CachedSession {
                    value: ApiSession {
                        session_id: Secret::new(sid),
                        token: Secret::new(tok),
                    },
                    checked_at: now,
                    needs_validation: true,
                });
            }
        }
        if let (Some(cookies), Some(csrf)) = (stored.web_cookies, stored.web_csrf) {
            if !cookies.is_empty() && !csrf.is_empty() {
                state.web = Some(CachedSession {
                    value: WebSession {
                        cookies: Secret::new(cookies),
                        csrf: Secret::new(csrf),
                    },
                    checked_at: now,
                    needs_validation: true,
                });
            }
        }
        if let (Some(account_type), Some(premium)) = (stored.account_type, stored.account_premium) {
            state.account = Some(CachedSession {
                value: AccountInfo {
                    account_type,
                    premium,
                    vip_until: stored.account_vip_until,
                    traffic_used: stored.account_traffic_used,
                },
                checked_at: now,
                needs_validation: true,
            });
        }
        if state.api.is_some() || state.web.is_some() {
            tracing::info!("restored persisted Fshare session; will validate before login");
        }
    }

    async fn persist(&self, state: &State) {
        let Some(p) = &self.persistence else {
            return;
        };
        if state.api.is_none() && state.web.is_none() {
            let _ = p.store.delete(&p.scope, SESSION_SECRET_NAME).await;
            return;
        }
        let stored = StoredSession {
            fingerprint: p.fingerprint.clone(),
            api_session_id: state
                .api
                .as_ref()
                .map(|c| c.value.session_id.expose().to_owned()),
            api_token: state.api.as_ref().map(|c| c.value.token.expose().to_owned()),
            web_cookies: state
                .web
                .as_ref()
                .map(|c| c.value.cookies.expose().to_owned()),
            web_csrf: state.web.as_ref().map(|c| c.value.csrf.expose().to_owned()),
            account_type: state.account.as_ref().map(|c| c.value.account_type.clone()),
            account_premium: state.account.as_ref().map(|c| c.value.premium),
            account_vip_until: state.account.as_ref().and_then(|c| c.value.vip_until),
            account_traffic_used: state.account.as_ref().and_then(|c| c.value.traffic_used),
        };
        let Ok(json) = serde_json::to_string(&stored) else {
            return;
        };
        if let Err(error) = p
            .store
            .put(&p.scope, SESSION_SECRET_NAME, &Secret::new(json))
            .await
        {
            tracing::warn!(error = %error, "could not persist Fshare session");
        }
    }

    async fn usable_api(&self, state: &mut State) -> Result<Option<ApiSession>, CoreError> {
        let Some((session, checked, needs_validation)) = state
            .api
            .as_ref()
            .map(|c| (c.value.clone(), c.checked_at, c.needs_validation))
        else {
            return Ok(None);
        };
        let now = (self.now)();
        if !needs_validation && now.duration_since(checked) < API_SESSION_TRUST {
            return Ok(Some(session));
        }
        match self.client.account(&session).await {
            Ok(info) => {
                let now = (self.now)();
                state.api = Some(CachedSession {
                    value: session.clone(),
                    checked_at: now,
                    needs_validation: false,
                });
                state.account = Some(CachedSession {
                    value: info,
                    checked_at: now,
                    needs_validation: false,
                });
                self.persist(state).await;
                Ok(Some(session))
            }
            Err(error) if error.class() == &ErrorClass::Auth => {
                state.api = None;
                state.account = None;
                self.persist(state).await;
                Ok(None)
            }
            Err(error) => Err(error),
        }
    }

    async fn usable_web(&self, state: &mut State) -> Result<Option<WebSession>, CoreError> {
        let Some((session, checked, needs_validation)) = state
            .web
            .as_ref()
            .map(|c| (c.value.clone(), c.checked_at, c.needs_validation))
        else {
            return Ok(None);
        };
        let now = (self.now)();
        if !needs_validation && now.duration_since(checked) < WEB_SESSION_TRUST {
            return Ok(Some(session));
        }
        match self.client.web_profile(&session).await {
            Ok(fresh) => {
                state.web = Some(CachedSession {
                    value: fresh.clone(),
                    checked_at: (self.now)(),
                    needs_validation: false,
                });
                self.persist(state).await;
                Ok(Some(fresh))
            }
            Err(error) if error.class() == &ErrorClass::Auth => {
                state.web = None;
                self.persist(state).await;
                Ok(None)
            }
            Err(error) => Err(error),
        }
    }

    async fn login(&self, state: &mut State) -> Result<Session, CoreError> {
        self.check_backoff(state)?;
        let Credentials { email, password } = &self.credentials;
        let outcome = match self.client.api_login(email, password).await {
            Ok(api) => Ok(Session::Api(api)),
            Err(api_error) if matches!(api_error.class(), ErrorClass::RateLimited { .. }) => {
                tracing::warn!(
                    error = %api_error,
                    "Fshare API login rate-limited/blocked; skipping web fallback to avoid shadow-ban"
                );
                Err(api_error)
            }
            Err(api_error) => {
                // Log the API failure so it is not silently hidden when the
                // web fallback succeeds. Without this, "UNVERIFIED" on the UI
                // has no trace in the server logs.
                tracing::warn!(error = %api_error, "Fshare API login failed; trying web fallback");
                match self.client.web_login(email, password).await {
                    Ok(web) => Ok(Session::Web(web)),
                    Err(web_error) => Err(errors::combine(&api_error, &web_error)),
                }
            }
        };
        self.record(state, outcome.as_ref().err());
        let session = outcome?;
        let now = (self.now)();
        match &session {
            Session::Api(api) => {
                state.api = Some(CachedSession {
                    value: api.clone(),
                    checked_at: now,
                    needs_validation: false,
                });
                state.account = None;
            }
            Session::Web(web) => {
                state.web = Some(CachedSession {
                    value: web.clone(),
                    checked_at: now,
                    needs_validation: false,
                });
            }
        }
        self.persist(state).await;
        tracing::info!(tier = session.tier(), "logged in to Fshare");
        Ok(session)
    }

    fn check_backoff(&self, state: &State) -> Result<(), CoreError> {
        let Some(until) = state.cooldown_until else {
            return Ok(());
        };
        let now = (self.now)();
        if now >= until {
            return Ok(());
        }
        Err(CoreError::rate_limited(
            until.duration_since(now),
            format!(
                "Fshare: waiting before the next login after {} failed attempt(s)",
                state.failures
            ),
        ))
    }

    fn record(&self, state: &mut State, error: Option<&CoreError>) {
        match error {
            None => {
                state.failures = 0;
                state.last_failure = None;
                state.cooldown_until = None;
            }
            Some(error) => {
                let now = (self.now)();
                state.failures = state.failures.saturating_add(1);
                state.last_failure = Some(now);
                let index = usize::try_from(state.failures)
                    .unwrap_or(usize::MAX)
                    .min(LOGIN_BACKOFF.len() - 1);
                let mut wait = LOGIN_BACKOFF[index];
                if let ErrorClass::RateLimited { retry_after } = error.class() {
                    wait = wait.max(*retry_after);
                }
                state.cooldown_until = Some(now + wait);
                tracing::warn!(
                    failures = state.failures,
                    cooldown_secs = wait.as_secs(),
                    error = %error,
                    "Fshare login failed"
                );
            }
        }
    }
}

impl Session {
    /// `api` or `web`, for logs.
    pub fn tier(&self) -> &'static str {
        match self {
            Self::Api(_) => "api",
            Self::Web(_) => "web",
        }
    }
}
