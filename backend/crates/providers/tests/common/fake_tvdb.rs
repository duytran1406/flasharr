//! A local stand-in for the TVDB API.

#![allow(dead_code)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use axum::{
    extract::{Path, Query},
    http::StatusCode,
    response::IntoResponse,
    routing::{get, post},
    Json, Router,
};
use serde_json::{json, Value};
use tokio::net::TcpListener;

const SERIES_121361: &str = include_str!("../fixtures/tvdb/series_121361.json");
const EPISODES_S1: &str = include_str!("../fixtures/tvdb/episodes_s1.json");

pub async fn start() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let app = Router::new()
        .route("/login", post(login))
        .route("/series/:id/extended", get(series))
        .route("/series/:id/episodes/default", get(episodes))
        .route("/search", get(search));
    tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    format!("http://{addr}")
}

async fn login(Json(body): Json<Value>) -> impl IntoResponse {
    let key = body["apikey"].as_str().unwrap_or("");
    if key.is_empty() || key == "bad-key" {
        return (StatusCode::UNAUTHORIZED, r#"{"status":"failure"}"#).into_response();
    }
    (
        StatusCode::OK,
        Json(json!({ "status": "success", "data": { "token": "FAKE-BEARER-TOKEN" } })),
    )
        .into_response()
}

async fn series(Path(id): Path<u64>) -> impl IntoResponse {
    if id == 121361 {
        (StatusCode::OK, SERIES_121361).into_response()
    } else {
        StatusCode::NOT_FOUND.into_response()
    }
}

async fn episodes(Path(id): Path<u64>, Query(params): Query<Value>) -> impl IntoResponse {
    let season = params["season"]
        .as_str()
        .and_then(|s| s.parse::<u32>().ok())
        .or_else(|| params["season"].as_u64().and_then(|n| u32::try_from(n).ok()))
        .unwrap_or(0);
    if id == 121361 && season == 1 {
        (StatusCode::OK, EPISODES_S1).into_response()
    } else if id == 121361 {
        (
            StatusCode::OK,
            r#"{"status":"success","data":{"episodes":[]},"links":{}}"#,
        )
            .into_response()
    } else {
        StatusCode::NOT_FOUND.into_response()
    }
}

async fn search(Query(params): Query<Value>) -> impl IntoResponse {
    let query = params["query"].as_str().unwrap_or("").to_lowercase();
    if query.contains("tt0944947") || query.contains("game of thrones") {
        (
            StatusCode::OK,
            Json(json!({
                "status": "success",
                "data": {
                    "results": [
                        { "tvdb_id": "121361", "name": "Game of Thrones", "year": "2011" }
                    ]
                }
            })),
        )
            .into_response()
    } else {
        (
            StatusCode::OK,
            Json(json!({ "status": "success", "data": { "results": [] } })),
        )
            .into_response()
    }
}
