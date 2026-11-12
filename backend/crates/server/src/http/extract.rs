//! Request extractors whose failures use the API error shape.
//!
//! axum's own `Json`, `Query` and `Path` reject with plain text. Handlers use
//! these wrappers instead, so a malformed body or query string answers
//! `400 bad_request` like every other error.

use axum::{
    async_trait,
    extract::{
        rejection::{JsonRejection, PathRejection, QueryRejection},
        FromRequest, FromRequestParts, Path, Query, Request,
    },
    http::request::Parts,
    Json,
};
use serde::de::DeserializeOwned;

use super::error::ApiError;

/// A JSON request body.
#[derive(Debug, Clone, Copy, Default)]
pub struct ApiJson<T>(pub T);

#[async_trait]
impl<T, S> FromRequest<S> for ApiJson<T>
where
    T: DeserializeOwned,
    S: Send + Sync,
    Json<T>: FromRequest<S, Rejection = JsonRejection>,
{
    type Rejection = ApiError;

    async fn from_request(req: Request, state: &S) -> Result<Self, Self::Rejection> {
        match Json::<T>::from_request(req, state).await {
            Ok(Json(value)) => Ok(Self(value)),
            Err(rejection) => Err(ApiError::bad_request(rejection.body_text())),
        }
    }
}

/// A query string.
#[derive(Debug, Clone, Copy, Default)]
pub struct ApiQuery<T>(pub T);

#[async_trait]
impl<T, S> FromRequestParts<S> for ApiQuery<T>
where
    T: DeserializeOwned,
    S: Send + Sync,
{
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        match Query::<T>::from_request_parts(parts, state).await {
            Ok(Query(value)) => Ok(Self(value)),
            Err(rejection) => Err(query_error(&rejection)),
        }
    }
}

/// Path parameters.
#[derive(Debug, Clone, Copy, Default)]
pub struct ApiPath<T>(pub T);

#[async_trait]
impl<T, S> FromRequestParts<S> for ApiPath<T>
where
    T: DeserializeOwned + Send,
    S: Send + Sync,
{
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        match Path::<T>::from_request_parts(parts, state).await {
            Ok(Path(value)) => Ok(Self(value)),
            Err(rejection) => Err(path_error(&rejection)),
        }
    }
}

fn query_error(rejection: &QueryRejection) -> ApiError {
    ApiError::bad_request(rejection.body_text())
}

fn path_error(rejection: &PathRejection) -> ApiError {
    ApiError::bad_request(rejection.body_text())
}

#[cfg(test)]
mod tests {
    use axum::{
        body::{to_bytes, Body},
        http::{header, Request as HttpRequest, StatusCode},
        routing::{get, post},
        Router,
    };
    use serde::Deserialize;
    use serde_json::Value;
    use tower::ServiceExt;

    use super::*;

    #[derive(Deserialize)]
    struct Input {
        port: u16,
    }

    async fn echo_json(ApiJson(input): ApiJson<Input>) -> String {
        input.port.to_string()
    }

    async fn echo_query(ApiQuery(input): ApiQuery<Input>) -> String {
        input.port.to_string()
    }

    async fn echo_path(ApiPath(id): ApiPath<u32>) -> String {
        id.to_string()
    }

    fn app() -> Router {
        Router::new()
            .route("/json", post(echo_json))
            .route("/query", get(echo_query))
            .route("/items/:id", get(echo_path))
    }

    async fn call(request: HttpRequest<Body>) -> (StatusCode, Vec<u8>) {
        let response = app().oneshot(request).await.unwrap();
        let status = response.status();
        let bytes = to_bytes(response.into_body(), 64 * 1024).await.unwrap();
        (status, bytes.to_vec())
    }

    fn assert_bad_request(status: StatusCode, body: &[u8]) {
        assert_eq!(status, StatusCode::BAD_REQUEST);
        let json: Value = serde_json::from_slice(body).unwrap();
        assert_eq!(json["error"]["code"], "bad_request");
        assert!(json["error"]["message"]
            .as_str()
            .is_some_and(|m| !m.is_empty()));
    }

    #[tokio::test]
    async fn malformed_json_and_missing_content_type_use_the_error_shape() {
        let bad_body = HttpRequest::post("/json")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from("{\"port\": \"x\""))
            .unwrap();
        let (status, body) = call(bad_body).await;
        assert_bad_request(status, &body);

        let no_type = HttpRequest::post("/json")
            .body(Body::from("{\"port\": 1}"))
            .unwrap();
        let (status, body) = call(no_type).await;
        assert_bad_request(status, &body);
    }

    #[tokio::test]
    async fn bad_query_and_bad_path_use_the_error_shape() {
        let query = HttpRequest::get("/query?port=99999")
            .body(Body::empty())
            .unwrap();
        let (status, body) = call(query).await;
        assert_bad_request(status, &body);

        let path = HttpRequest::get("/items/abc").body(Body::empty()).unwrap();
        let (status, body) = call(path).await;
        assert_bad_request(status, &body);
    }

    #[tokio::test]
    async fn valid_input_reaches_the_handler() {
        let request = HttpRequest::post("/json")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from("{\"port\": 8484}"))
            .unwrap();
        let (status, body) = call(request).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body, b"8484");
    }
}
