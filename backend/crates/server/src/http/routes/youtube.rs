//! Official YouTube metadata and embed handlers; never downloads or updates tools.
//! Register behind the shared `require_session` layer, never in `PUBLIC_ROUTES`.

use axum::{Json, extract::State};
use flasharr_core::ports::youtube::YouTubeProvider;

use crate::http::{
    dto::youtube::{
        YouTubeItemDto, YouTubeMaterializeRequestDto, YouTubePlaybackDto, YouTubeSearchQueryDto,
        YouTubeTestResponseDto, YouTubeTranscriptDto,
    },
    error::{ApiError, ErrorCode},
    extract::{ApiJson, ApiPath, ApiQuery},
    state::AppState,
};

pub(crate) fn provider(state: &AppState) -> Result<std::sync::Arc<dyn YouTubeProvider>, ApiError> {
    state
        .config
        .as_ref()
        .and_then(|config| {
            config.registry.instances().into_iter().find_map(|live| {
                live.instance
                    .extensions
                    .get("youtube")?
                    .downcast_ref::<std::sync::Arc<dyn YouTubeProvider>>()
                    .cloned()
            })
        })
        .ok_or_else(|| {
            ApiError::new(
                ErrorCode::Unavailable,
                "YouTube provider is not configured.",
            )
        })
}

fn validate_video_id(id: &str) -> Result<(), ApiError> {
    if id.len() == 11
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
    {
        Ok(())
    } else {
        Err(ApiError::new(
            ErrorCode::Invalid,
            "Invalid YouTube video ID.",
        ))
    }
}

/// `GET /api/youtube/search?q=&kind=&limit=`.
pub async fn search(
    State(state): State<AppState>,
    ApiQuery(query): ApiQuery<YouTubeSearchQueryDto>,
) -> Result<Json<Vec<YouTubeItemDto>>, ApiError> {
    let (q, kind, limit) = query
        .validate()
        .map_err(|m| ApiError::new(ErrorCode::Invalid, m))?;
    let items = provider(&state)?.search(&q, &kind, limit).await?;
    Ok(Json(items.into_iter().map(Into::into).collect()))
}

/// `GET /api/youtube/video/:id`.
pub async fn video(
    State(state): State<AppState>,
    ApiPath(id): ApiPath<String>,
) -> Result<Json<YouTubeItemDto>, ApiError> {
    validate_video_id(&id)?;
    Ok(Json(provider(&state)?.video(&id).await?.into()))
}

/// `GET /api/youtube/transcript/:id`; unsupported authorization returns unavailable.
pub async fn transcript(
    State(state): State<AppState>,
    ApiPath(id): ApiPath<String>,
) -> Result<Json<YouTubeTranscriptDto>, ApiError> {
    validate_video_id(&id)?;
    let transcript = provider(&state)?.transcript(&id).await?;
    Ok(Json(YouTubeTranscriptDto {
        video_id: id,
        transcript,
    }))
}

/// `POST /api/youtube/test`; probes only the configured encrypted credentials.
pub async fn test(State(state): State<AppState>) -> Result<Json<YouTubeTestResponseDto>, ApiError> {
    provider(&state)?.test().await?;
    Ok(Json(YouTubeTestResponseDto { ok: true }))
}

/// YouTube branch of `POST /api/sources/materialize`; official embed only.
pub async fn materialize(
    State(state): State<AppState>,
    ApiJson(body): ApiJson<YouTubeMaterializeRequestDto>,
) -> Result<Json<YouTubePlaybackDto>, ApiError> {
    validate_video_id(&body.video_id)?;
    Ok(Json(
        provider(&state)?.materialize(&body.video_id).await?.into(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::{
        auth_layer::{RejectAllSessions, is_public},
        routes::Verb,
    };
    use std::sync::Arc;

    #[test]
    fn validates_only_bare_video_ids() {
        assert!(validate_video_id("AbC012_-xyz").is_ok());
        for id in [
            "",
            "short",
            "AbC012_-xyz?x=1",
            "https://youtube.com/x",
            "AbC012_-xy ",
            "AbC012_-xyé",
        ] {
            assert!(validate_video_id(id).is_err());
        }
    }

    #[test]
    fn missing_provider_is_unavailable() {
        let state = AppState::new(Arc::new(RejectAllSessions), vec![]);
        assert!(
            matches!(provider(&state), Err(error) if error == ApiError::new(ErrorCode::Unavailable, "YouTube provider is not configured."))
        );
    }

    #[tokio::test]
    async fn handlers_require_session() -> Result<(), Box<dyn std::error::Error>> {
        use crate::http::auth_layer::require_session;
        use axum::{
            Router,
            body::Body,
            http::{Request, StatusCode},
            middleware,
            routing::{get, post},
        };
        use tower::ServiceExt;
        let state = AppState::new(Arc::new(RejectAllSessions), vec![]);
        let app = Router::new()
            .route("/api/youtube/search", get(search))
            .route("/api/youtube/video/:id", get(video))
            .route("/api/youtube/transcript/:id", get(transcript))
            .route("/api/youtube/test", post(test))
            .route("/api/sources/materialize", post(materialize))
            .route_layer(middleware::from_fn_with_state(
                state.clone(),
                require_session,
            ))
            .with_state(state);
        for (method, path) in [
            ("GET", "/api/youtube/search?q=synthetic"),
            ("GET", "/api/youtube/video/AbC012_-xyz"),
            ("GET", "/api/youtube/transcript/AbC012_-xyz"),
            ("POST", "/api/youtube/test"),
            ("POST", "/api/sources/materialize"),
        ] {
            let request = Request::builder()
                .method(method)
                .uri(path)
                .body(Body::empty())?;
            assert_eq!(
                app.clone().oneshot(request).await?.status(),
                StatusCode::UNAUTHORIZED
            );
        }
        Ok(())
    }

    #[test]
    fn routes_are_not_public() {
        for (verb, path) in [
            (Verb::Get, "/api/youtube/search"),
            (Verb::Get, "/api/youtube/video/:id"),
            (Verb::Get, "/api/youtube/transcript/:id"),
            (Verb::Post, "/api/youtube/test"),
            (Verb::Post, "/api/sources/materialize"),
        ] {
            assert!(!is_public(verb, path));
        }
    }
}
