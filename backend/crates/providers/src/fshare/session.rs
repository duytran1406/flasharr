//! Login, session reuse and re-login (`specs/fshare.md` rules 5-15).
//!
//! - One login at a time per instance; callers wait for it and share the result.
//! - An API session is reused without a check for 5 minutes, then revalidated
//!   with the account call; a web session likewise after 10 minutes.
//! - Login tries the API first, then the web form.
//! - Back-off after failures: 0, 5, 10, 30 and 60 s for 0 to 4+ failures in a
//!   row. Instead of sleeping inside the caller (legacy), a login attempted too
//!   soon fails with `RateLimited`, so the supervisor can wait without holding
//!   anything. One cascade counts as one failure (bug B-FSH-07; legacy counted
//!   up to three).
//! - Sessions live in memory only and belong to one instance. When an
//!   instance's credentials change the registry builds a new instance, so an old
//!   account's session can never be reused for a new one (bug B-FSH-04).

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use flasharr_core::{
    domain::{CoreError, ErrorClass},
    ports::Secret,
};
use tokio::sync::Mutex;

use super::{
    client::{ApiSession, FshareClient},
    errors,
    web::WebSession,
};

/// Reuse an API session without checking it for this long.
pub const API_SESSION_TRUST: Duration = Duration::from_secs(5 * 60);
/// Reuse a web session without checking it for this long.
pub const WEB_SESSION_TRUST: Duration = Duration::from_secs(10 * 60);
/// Wait before the next login after 0, 1, 2, 3 and 4 or more failures.
pub const LOGIN_BACKOFF: [Duration; 5] = [
    Duration::from_secs(0),
    Duration::from_secs(5),
    Duration::from_secs(10),
    Duration::from_secs(30),
    Duration::from_secs(60),
];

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

/// The current time. Tests replace it.
pub type Now = Arc<dyn Fn() -> Instant + Send + Sync>;

#[derive(Default)]
struct State {
    api: Option<(ApiSession, Instant)>,
    web: Option<(WebSession, Instant)>,
    failures: u32,
    last_failure: Option<Instant>,
}

/// The sessions of one instance.
pub struct SessionManager {
    client: Arc<FshareClient>,
    credentials: Credentials,
    state: Mutex<State>,
    now: Now,
}

impl SessionManager {
    pub fn new(client: Arc<FshareClient>, credentials: Credentials, now: Now) -> Self {
        Self {
            client,
            credentials,
            state: Mutex::new(State::default()),
            now,
        }
    }

    /// The client this manager logs in with.
    pub fn client(&self) -> &Arc<FshareClient> {
        &self.client
    }

    /// A usable session: the API one if possible, else the web one, logging in
    /// when neither is usable.
    pub async fn session(&self) -> Result<Session, CoreError> {
        let mut state = self.state.lock().await;
        if let Some(api) = self.usable_api(&mut state).await? {
            return Ok(Session::Api(api));
        }
        if let Some(web) = self.usable_web(&mut state).await? {
            return Ok(Session::Web(web));
        }
        self.login(&mut state).await
    }

    /// A usable web session, logging in through the web form if needed. Used
    /// when the API cannot give a link.
    pub async fn web_session(&self) -> Result<WebSession, CoreError> {
        let mut state = self.state.lock().await;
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
        state.web = Some((web.clone(), (self.now)()));
        Ok(web)
    }

    /// Forgets the API session, for example after Fshare refused it.
    pub async fn drop_api(&self) {
        self.state.lock().await.api = None;
    }

    /// Forgets the web session.
    pub async fn drop_web(&self) {
        self.state.lock().await.web = None;
    }

    /// Consecutive failed logins.
    pub async fn failures(&self) -> u32 {
        self.state.lock().await.failures
    }

    async fn usable_api(&self, state: &mut State) -> Result<Option<ApiSession>, CoreError> {
        let Some((session, checked)) = state.api.clone() else {
            return Ok(None);
        };
        let now = (self.now)();
        if now.duration_since(checked) < API_SESSION_TRUST {
            return Ok(Some(session));
        }
        match self.client.account(&session).await {
            Ok(_) => {
                state.api = Some((session.clone(), now));
                Ok(Some(session))
            }
            Err(error) if error.class() == &ErrorClass::Auth => {
                state.api = None;
                Ok(None)
            }
            Err(error) => Err(error),
        }
    }

    async fn usable_web(&self, state: &mut State) -> Result<Option<WebSession>, CoreError> {
        let Some((session, checked)) = state.web.clone() else {
            return Ok(None);
        };
        let now = (self.now)();
        if now.duration_since(checked) < WEB_SESSION_TRUST {
            return Ok(Some(session));
        }
        match self.client.web_profile(&session).await {
            Ok(fresh) => {
                state.web = Some((fresh.clone(), now));
                Ok(Some(fresh))
            }
            Err(error) if error.class() == &ErrorClass::Auth => {
                state.web = None;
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
            Session::Api(api) => state.api = Some((api.clone(), now)),
            Session::Web(web) => state.web = Some((web.clone(), now)),
        }
        tracing::info!(tier = session.tier(), "logged in to Fshare");
        Ok(session)
    }

    fn check_backoff(&self, state: &State) -> Result<(), CoreError> {
        let Some(last) = state.last_failure else {
            return Ok(());
        };
        let index = usize::try_from(state.failures)
            .unwrap_or(usize::MAX)
            .min(LOGIN_BACKOFF.len() - 1);
        let wait = LOGIN_BACKOFF[index];
        let elapsed = (self.now)().duration_since(last);
        if elapsed >= wait {
            return Ok(());
        }
        Err(CoreError::rate_limited(
            wait - elapsed,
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
            }
            Some(error) => {
                state.failures = state.failures.saturating_add(1);
                state.last_failure = Some((self.now)());
                tracing::warn!(failures = state.failures, error = %error, "Fshare login failed");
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
