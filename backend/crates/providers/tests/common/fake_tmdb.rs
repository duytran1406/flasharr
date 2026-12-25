//! A local stand-in for the TMDB API, answering with sanitized fixtures.

#![allow(dead_code)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use axum::{
    extract::{Path, Query},
    http::StatusCode,
    response::IntoResponse,
    routing::get,
    Router,
};
use serde_json::Value;
use tokio::net::TcpListener;

const MOVIE_550: &str = include_str!("../fixtures/tmdb/movie_550.json");
const SERIES_1399: &str = include_str!("../fixtures/tmdb/series_1399.json");
const SEARCH_GOT: &str = include_str!("../fixtures/tmdb/search_got.json");
const FIND_TVDB: &str = include_str!("../fixtures/tmdb/find_tvdb_121361.json");
const FIND_IMDB: &str = include_str!("../fixtures/tmdb/find_imdb_fight_club.json");
const FIND_SERIES_BY_IMDB: &str = include_str!("../fixtures/tmdb/find_series_by_imdb.json");
const SEASON_1399_1: &str = include_str!("../fixtures/tmdb/season_1399_1.json");

/// Starts a fake TMDB on a random port and returns its base URL.
pub async fn start() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let app = Router::new()
        .route("/movie/:id", get(movie_details))
        .route("/movie/:id/credits", get(movie_credits))
        .route("/tv/:id", get(series_details))
        .route("/tv/:id/season/:season", get(season_details))
        .route(
            "/tv/:id/season/:season/aggregate_credits",
            get(season_aggregate_credits),
        )
        .route(
            "/tv/:id/season/:season/episode/:episode/credits",
            get(episode_credits),
        )
        .route("/search/:kind", get(search))
        .route("/find/:id", get(find))
        .route("/trending/:kind/:window", get(trending));
    tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    format!("http://{addr}")
}

async fn movie_details(Path(id): Path<u32>) -> impl IntoResponse {
    if id == 550 {
        (StatusCode::OK, MOVIE_550).into_response()
    } else {
        StatusCode::NOT_FOUND.into_response()
    }
}

async fn series_details(Path(id): Path<u32>) -> impl IntoResponse {
    if id == 1399 {
        (StatusCode::OK, SERIES_1399).into_response()
    } else {
        StatusCode::NOT_FOUND.into_response()
    }
}

async fn season_details(Path((id, season)): Path<(u32, u32)>) -> impl IntoResponse {
    if id == 1399 && season == 1 {
        (StatusCode::OK, SEASON_1399_1).into_response()
    } else {
        StatusCode::NOT_FOUND.into_response()
    }
}

async fn search(Query(params): Query<Value>) -> impl IntoResponse {
    let query = params["query"].as_str().unwrap_or("");
    if query.to_lowercase().contains("game of thrones") {
        (StatusCode::OK, SEARCH_GOT).into_response()
    } else {
        (
            StatusCode::OK,
            r#"{"results":[],"page":1,"total_pages":0,"total_results":0}"#,
        )
            .into_response()
    }
}

async fn find(Path(id): Path<String>, Query(params): Query<Value>) -> impl IntoResponse {
    let source = params["external_source"].as_str().unwrap_or("");
    match (source, id.as_str()) {
        // A TVDB id of the series.
        ("tvdb_id", "121361") => (StatusCode::OK, FIND_TVDB).into_response(),
        // The IMDb id of the series.
        ("imdb_id", "tt0944947") => (StatusCode::OK, FIND_SERIES_BY_IMDB).into_response(),
        // The IMDb id of the movie.
        ("imdb_id", "tt0137523") => (StatusCode::OK, FIND_IMDB).into_response(),
        _ => (StatusCode::OK, r#"{"movie_results":[],"tv_results":[]}"#).into_response(),
    }
}

async fn movie_credits(Path(id): Path<u32>) -> impl IntoResponse {
    if id == 550 {
        (
            StatusCode::OK,
            r#"{"id":550,"cast":[{"id":819,"name":"Edward Norton","character":"The Narrator","order":0,"known_for_department":"Acting","profile_path":"/5XBzD5WuTyVQZeS4VI25z2moMeY.jpg","gender":2}]}"#,
        )
            .into_response()
    } else {
        StatusCode::NOT_FOUND.into_response()
    }
}

async fn season_aggregate_credits(Path((id, season)): Path<(u32, u32)>) -> impl IntoResponse {
    if id == 12225 && season == 3 {
        (
            StatusCode::OK,
            r#"{"id":12225,"cast":[
                {"id":1001,"name":"Morwenna Banks","roles":[{"character":"Mummy Pig","episode_count":20},{"character":"Madame Gazelle","episode_count":8}],"total_episode_count":20,"order":0,"known_for_department":"Acting","profile_path":"/morwenna.jpg","gender":1},
                {"id":1002,"name":"Oliver May","roles":[{"character":"George Pig","episode_count":10}],"total_episode_count":10,"order":1,"known_for_department":"Acting","gender":2},
                {"id":1003,"name":"Alice May","roles":[{"character":"George Pig","episode_count":10}],"total_episode_count":10,"order":2,"known_for_department":"Acting","gender":1}
            ]}"#,
        )
            .into_response()
    } else {
        StatusCode::NOT_FOUND.into_response()
    }
}

async fn episode_credits(Path((id, season, episode)): Path<(u32, u32, u32)>) -> impl IntoResponse {
    if id == 12225 && season == 3 && episode == 1 {
        (
            StatusCode::OK,
            r#"{"id":475852,"cast":[
                {"id":1001,"name":"Morwenna Banks","character":"Mummy Pig / Madame Gazelle","order":0,"known_for_department":"Acting"},
                {"id":1002,"name":"Oliver May","character":"George Pig","order":1,"known_for_department":"Acting"}
            ],"guest_stars":[
                {"id":1003,"name":"Alice May","character":"George Pig","order":2,"known_for_department":"Acting"}
            ]}"#,
        )
            .into_response()
    } else {
        StatusCode::NOT_FOUND.into_response()
    }
}

async fn trending() -> impl IntoResponse {
    (
        StatusCode::OK,
        r#"{"results":[],"page":1,"total_pages":0,"total_results":0}"#,
    )
        .into_response()
}
