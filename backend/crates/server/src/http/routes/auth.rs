//! `/api/auth/*`: login, logout, the current user, password and API key.

use std::net::SocketAddr;

use axum::{
    extract::{ConnectInfo, State},
    http::{HeaderMap, StatusCode},
    response::Response,
    Extension, Json,
};

use crate::http::{
    auth_layer::{session_token, SessionUser},
    dto::auth::{
        ApiKeyResponse, ApiKeyStatusResponse, ChangePasswordRequest, CredentialsRequest,
        SessionResponse,
    },
    error::ApiError,
    extract::ApiJson,
    session_cookie::{self, with_cookie},
    state::AppState,
};

fn peer_of(peer: Option<ConnectInfo<SocketAddr>>) -> Option<SocketAddr> {
    peer.map(|ConnectInfo(address)| address)
}

/// `POST /api/auth/login` (public). Throttled per client after 8 failures.
pub async fn login(
    State(state): State<AppState>,
    peer: Option<ConnectInfo<SocketAddr>>,
    headers: HeaderMap,
    ApiJson(body): ApiJson<CredentialsRequest>,
) -> Result<Response, ApiError> {
    let auth = state.auth()?;
    let peer = peer_of(peer);
    let client = state.client_options.client_key(peer, &headers);
    let outcome = auth.login(&body.username, &body.password, &client).await?;
    let secure = state.client_options.secure_cookie(peer, &headers);
    let cookie = session_cookie::set(&outcome.session, secure)?;
    let body = SessionResponse {
        user: outcome.user.into(),
    };
    Ok(with_cookie(Json(body), cookie))
}

/// `POST /api/auth/logout`: ends this session and removes the cookie.
pub async fn logout(
    State(state): State<AppState>,
    peer: Option<ConnectInfo<SocketAddr>>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let auth = state.auth()?;
    if let Some(token) = session_token(&headers) {
        auth.logout(token).await?;
    }
    let secure = state.client_options.secure_cookie(peer_of(peer), &headers);
    Ok(with_cookie(
        StatusCode::NO_CONTENT,
        session_cookie::clear(secure)?,
    ))
}

/// `GET /api/auth/me`: the logged-in user.
pub async fn me(
    State(state): State<AppState>,
    Extension(user): Extension<SessionUser>,
) -> Result<Json<SessionResponse>, ApiError> {
    let user = state.auth()?.user(user.user_id).await?;
    Ok(Json(SessionResponse { user: user.into() }))
}

/// `PUT /api/auth/password`: changes the password, ends every other session and
/// sets a new session cookie for this browser.
pub async fn change_password(
    State(state): State<AppState>,
    Extension(user): Extension<SessionUser>,
    peer: Option<ConnectInfo<SocketAddr>>,
    headers: HeaderMap,
    ApiJson(body): ApiJson<ChangePasswordRequest>,
) -> Result<Response, ApiError> {
    let auth = state.auth()?;
    let session = auth
        .change_password(user.user_id, &body.current_password, &body.new_password)
        .await?;
    let secure = state.client_options.secure_cookie(peer_of(peer), &headers);
    let cookie = session_cookie::set(&session, secure)?;
    Ok(with_cookie(StatusCode::NO_CONTENT, cookie))
}

/// `GET /api/auth/api-key`: only whether the key is set (B-SEC-02).
pub async fn api_key_status(
    State(state): State<AppState>,
) -> Result<Json<ApiKeyStatusResponse>, ApiError> {
    let is_set = state.auth()?.api_key_is_set().await?;
    Ok(Json(ApiKeyStatusResponse { is_set }))
}

/// `POST /api/auth/api-key/rotate`: a new key, returned this once.
pub async fn rotate_api_key(
    State(state): State<AppState>,
) -> Result<Json<ApiKeyResponse>, ApiError> {
    let key = state.auth()?.rotate_api_key().await?;
    Ok(Json(ApiKeyResponse {
        api_key: key.expose().to_owned(),
    }))
}
