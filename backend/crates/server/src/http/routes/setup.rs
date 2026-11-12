//! `/api/setup*`: creating the first administrator.
//!
//! Both routes are public. `POST /api/setup` acts only while no user exists and
//! answers `404 not_found` afterwards, whatever the body (B-SEC-02). Setup creates
//! the account and the API key only; integrations are added later in settings, so
//! a setup can never half-write integration settings (B-SEC-18).

use std::net::SocketAddr;

use axum::{
    body::Bytes,
    extract::{ConnectInfo, State},
    http::HeaderMap,
    response::Response,
    Json,
};

use crate::http::{
    dto::auth::{CredentialsRequest, SetupResponse, SetupStatusResponse},
    error::ApiError,
    session_cookie::{self, with_cookie},
    state::AppState,
};

/// `GET /api/setup/status` (public): whether setup is still needed.
pub async fn status(State(state): State<AppState>) -> Result<Json<SetupStatusResponse>, ApiError> {
    let setup_needed = state.auth()?.setup_needed().await?;
    Ok(Json(SetupStatusResponse { setup_needed }))
}

/// `POST /api/setup` (public until the first user exists): creates the
/// administrator and the API key, and logs the browser in.
pub async fn setup(
    State(state): State<AppState>,
    peer: Option<ConnectInfo<SocketAddr>>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Response, ApiError> {
    let auth = state.auth()?;
    // Checked before the body is parsed, so a closed setup answers 404 to anything.
    if !auth.setup_needed().await? {
        return Err(ApiError::not_found("Setup is already complete."));
    }
    let body: CredentialsRequest = serde_json::from_slice(&body)
        .map_err(|error| ApiError::bad_request(format!("Invalid setup request: {error}")))?;
    let outcome = auth.setup(&body.username, &body.password).await?;
    let peer = peer.map(|ConnectInfo(address)| address);
    let secure = state.client_options.secure_cookie(peer, &headers);
    let cookie = session_cookie::set(&outcome.session, secure)?;
    let body = SetupResponse {
        user: outcome.user.into(),
        api_key: outcome.api_key.expose().to_owned(),
    };
    Ok(with_cookie(Json(body), cookie))
}
