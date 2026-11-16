use super::*;
use axum::{
    body::{to_bytes, Body},
    http::{Method, Request, StatusCode},
};
use flasharr_core::app::{events::EventBus, search::SearchService};
use tower::ServiceExt;

fn test_deps() -> Arc<NewznabDeps> {
    Arc::new(NewznabDeps {
        search: SearchDeps {
            service: Arc::new(SearchService::new(
                Vec::new(),
                Vec::new(),
                Arc::new(EventBus::new(8, 8)),
                Arc::new(flasharr_core::testing::SequentialIds::new("s-")),
            )),
            metadata: Vec::new(),
            host: "localhost:8484".to_owned(),
            api_key: "test-api-key".to_owned(),
        },
        refs: Arc::new(InMemoryRefStore::new()),
        api_key: "test-api-key".to_owned(),
    })
}

async fn call(app: Router, method: Method, path: &str, key: Option<&str>) -> (StatusCode, String) {
    let mut request = Request::builder().method(method).uri(path);
    if let Some(k) = key {
        request = request.header("X-Api-Key", k);
    }
    let request = request.body(Body::empty()).unwrap();
    let response = app.oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), 1024 * 1024).await.unwrap();
    (status, String::from_utf8_lossy(&bytes).into_owned())
}

#[tokio::test]
async fn caps_returns_the_xml_document() {
    let app = newznab_router(test_deps());
    let (status, body) = call(app, Method::GET, "/?t=caps&apikey=test-api-key", None).await;
    assert_eq!(status, StatusCode::OK);
    assert!(body.contains("<caps>"), "{body}");
    assert!(body.contains(r#"<server title="Fshare Indexer""#), "{body}");
}

#[tokio::test]
async fn wrong_key_is_401_with_newznab_error_xml() {
    let app = newznab_router(test_deps());
    let (status, body) = call(app, Method::GET, "/?t=caps&apikey=wrong", None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert!(body.contains("<error"), "{body}");
    assert!(
        body.contains(&error_codes::BAD_API_KEY.to_string()),
        "{body}"
    );
}

#[tokio::test]
async fn missing_key_is_401() {
    let app = newznab_router(test_deps());
    let (status, body) = call(app, Method::GET, "/?t=caps", None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert!(body.contains("<error"), "{body}");
}

#[tokio::test]
async fn empty_search_returns_an_empty_feed() {
    let app = newznab_router(test_deps());
    let (status, body) = call(app, Method::GET, "/?t=search&apikey=test-api-key", None).await;
    assert_eq!(status, StatusCode::OK);
    assert!(body.contains("No results found"), "{body}");
}

#[tokio::test]
async fn unknown_function_is_error_300() {
    let app = newznab_router(test_deps());
    let (status, body) = call(app, Method::GET, "/?t=nonsense&apikey=test-api-key", None).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(body.contains("code=\"300\""), "{body}");
    assert!(body.contains("Unknown function"), "{body}");
}

#[tokio::test]
async fn download_with_fcode_returns_nzb() {
    let app = newznab_router(test_deps());
    let (status, body) = call(
        app,
        Method::GET,
        "/download?fcode=ABC123&apikey=test-api-key",
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(body.contains("<nzb"), "{body}");
    assert!(body.contains("fshare_url"), "{body}");
}

#[tokio::test]
async fn invalid_fcode_never_forms_a_response_header() {
    let app = newznab_router(test_deps());
    let (status, _) = call(
        app,
        Method::GET,
        "/download?fcode=A%0d%0aX&apikey=test-api-key",
        None,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn download_needs_the_key() {
    let app = newznab_router(test_deps());
    let (status, _) = call(app, Method::GET, "/download?fcode=ABC123", None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn b_emu_20_trackers_survive_the_nzb_roundtrip() {
    // The download link an indexer search issues carries the candidate's
    // trackers, the fake NZB keeps them, and addfile builds a magnet with them.
    let app = newznab_router(test_deps());
    let t1 = "https://tracker1.example.com/announce";
    let t2 = "https://tracker2.example.com/announce";
    let hash = "aabbccddeeff00112233445566778899aabbccdd";
    let link = format!(
        "/download?info_hash={hash}&title=Test&tracker={}&tracker={}&apikey=test-api-key",
        super::search::url_encode(t1),
        super::search::url_encode(t2)
    );
    let (status, body) = call(app, Method::GET, &link, None).await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        body.contains(r#"<meta type="tracker">https://tracker1.example.com/announce</meta>"#),
        "tracker1 missing: {body}"
    );
    assert!(
        body.contains(r#"<meta type="tracker">https://tracker2.example.com/announce</meta>"#),
        "tracker2 missing: {body}"
    );
    let nzb = super::nzb::FakeNzb::decode(&body).expect("decode");
    assert_eq!(nzb.trackers, vec![t1, t2]);
}
