//! `GET /api/images/:size/*path`: TMDB image proxy (task M7-1).
//!
//! The network call lives in `flasharr_providers::tmdb::images`, which owns the
//! size allowlist and the path check; this handler keeps the HTTP shape and the
//! cache headers. Session required, like every route.

use axum::{
    body::Body,
    extract::State,
    http::{header, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
};

use crate::http::{error::ApiError, extract::ApiPath, state::AppState};

/// One year, public: a TMDB image key never changes its contents.
const CACHE_CONTROL: &str = "public, max-age=31536000, immutable";

/// `GET /api/images/:size/*path`
pub async fn proxy_image(
    State(_state): State<AppState>,
    ApiPath((size, path)): ApiPath<(String, String)>,
) -> Result<Response, ApiError> {
    let image = flasharr_providers::tmdb::images::fetch(&size, &path).await?;
    let mut response = (StatusCode::OK, Body::from(image.bytes)).into_response();
    let headers = response.headers_mut();
    if let Ok(value) = HeaderValue::from_str(&image.content_type) {
        headers.insert(header::CONTENT_TYPE, value);
    }
    headers.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static(CACHE_CONTROL),
    );
    Ok(response)
}
