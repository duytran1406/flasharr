//! SABnzbd state mapping tests.

use flasharr_core::domain::acquisition::AcquisitionState;

use super::{
    add::add_url,
    params::SabParams,
    status::{placement_of, Placement, SabStatus},
};
use crate::emulation::newznab::nzb::{FakeNzb, NzbSource};
use crate::http::{auth_layer::RejectAllSessions, state::AppState};
use axum::{
    body::Body,
    extract::State,
    http::{Request, StatusCode},
    routing::post,
    Router,
};
use flasharr_core::{
    app::{
        acquisition::{
            AcquisitionService, KeepInDownloadFolder, PipelineConfig, PipelineParts, Supervisor,
        },
        events::EventBus,
    },
    domain::{
        acquisition::Origin,
        ids::{AcquisitionId, ClientId, ProviderId},
        locator::{Locator, TorrentSource},
        media::Target,
        time::Timestamp,
    },
    testing::{
        FakeClock, FakeDownloadClient, FakeLinkResolver, FixedProviders, InMemoryAcquisitionRepo,
        SequentialIds,
    },
};
use std::sync::Arc;
use tower::ServiceExt;

#[tokio::test]
async fn get_addfile_explains_multipart_requirement() {
    let (state, _) = state_with_acquisitions();
    let params = SabParams {
        mode: "addfile".into(),
        ..SabParams::default()
    };
    let response = super::dispatch_mode(State(state), params).await.unwrap();
    assert_eq!(response["status"], false);
    assert_eq!(
        response["error"],
        "addfile mode requires POST with multipart data"
    );
}

#[tokio::test]
async fn control_without_id_never_reports_success() {
    let (state, _) = state_with_acquisitions();
    let pause = super::queue::pause(State(state.clone()), SabParams::default())
        .await
        .unwrap();
    let resume = super::queue::resume(State(state.clone()), SabParams::default())
        .await
        .unwrap();
    let delete = super::queue::delete(State(state), SabParams::default())
        .await
        .unwrap();
    for response in [pause, resume, delete] {
        assert_eq!(response["status"], false);
    }
}

#[tokio::test]
async fn get_config_without_settings_fails_instead_of_fabricating_paths() {
    let state = State(AppState::new(Arc::new(RejectAllSessions), vec![]));
    let error = super::get_config(state).await.unwrap_err();
    assert_eq!(error.0, StatusCode::SERVICE_UNAVAILABLE);
}

#[tokio::test]
async fn post_without_multipart_still_authenticates() {
    let state = AppState::new(Arc::new(RejectAllSessions), vec![]);
    let request = Request::post("/api?mode=version")
        .body(Body::empty())
        .unwrap();
    let response = super::live_router()
        .with_state(state)
        .oneshot(request)
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn addfile_never_returns_a_fabricated_id() {
    let state = AppState::new(Arc::new(RejectAllSessions), vec![]);
    let response = upload(&state, nzb_body(FULL_TV_NZB)).await;
    assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
}

#[tokio::test]
async fn addfile_creates_an_acquisition_from_the_nzb() {
    let (state, service) = state_with_acquisitions();
    let response = upload(&state, nzb_body(FULL_TV_NZB)).await;
    assert_eq!(response.status(), StatusCode::OK);
    let body = body_json(response).await;
    assert_eq!(body["status"], true);
    let id = AcquisitionId::new(body["nzo_ids"][0].as_str().unwrap()).unwrap();
    let acquisition = service.get(&id).await.unwrap();
    // E49/E51: a season in the NZB marks it as Sonarr's, not the UI's.
    assert_eq!(acquisition.origin, Origin::Sonarr);
    assert_eq!(acquisition.title, "Test Series");
    assert_eq!(acquisition.media.as_ref().unwrap().ids.tvdb, Some(42));
    assert_eq!(acquisition.media.as_ref().unwrap().ids.tmdb, Some(84));
    assert_eq!(
        acquisition.target,
        Some(Target::Episode {
            season: 2,
            episode: 7
        })
    );
    assert!(matches!(acquisition.locator, Locator::HostedFile { .. }));
}

#[tokio::test]
async fn addfile_rejects_an_nzb_with_no_source() {
    let (state, _) = state_with_acquisitions();
    let response = upload(&state, nzb_body("<nzb><head></head></nzb>")).await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    let body = body_json(response).await;
    assert_eq!(body["status"], false);
}

#[tokio::test]
async fn addfile_queues_a_torrent_nzb_as_a_magnet() {
    let (state, service) = state_with_acquisitions();
    let nzb = r#"<meta type="torrent_info_hash">AABBCCDDEEFF00112233445566778899AABBCCDD</meta>
<meta type="title">Movie.2020.mkv</meta>
<meta type="media_type">movie</meta>"#;
    let response = upload(&state, nzb_body(nzb)).await;
    assert_eq!(response.status(), StatusCode::OK);
    let id = AcquisitionId::new(body_json(response).await["nzo_ids"][0].as_str().unwrap()).unwrap();
    let acquisition = service.get(&id).await.unwrap();
    // E51: the hash is normalised and carried in a magnet. This NZB has no
    // tracker metas, so none are invented; see `addfile_keeps_the_candidates_trackers_in_the_magnet`.
    assert_eq!(acquisition.origin, Origin::Radarr);
    match acquisition.locator {
        Locator::Torrent {
            info_hash,
            source: TorrentSource::Magnet { uri },
        } => {
            assert_eq!(
                info_hash.unwrap().to_string(),
                "aabbccddeeff00112233445566778899aabbccdd"
            );
            let uri = uri.expose();
            assert!(uri.contains("urn:btih:aabbccddeeff00112233445566778899aabbccdd"));
            assert!(!uri.contains("tr="), "no trackers, got {uri}");
        }
        other => panic!("expected a magnet, got {other:?}"),
    }
}

/// B-EMU-20: a torrent grabbed through `addfile` keeps the candidate's trackers.
#[tokio::test]
async fn addfile_keeps_the_candidates_trackers_in_the_magnet() {
    let (state, service) = state_with_acquisitions();
    let nzb = r#"<meta type="torrent_info_hash">AABBCCDDEEFF00112233445566778899AABBCCDD</meta>
<meta type="title">Movie.2020.mkv</meta>
<meta type="media_type">movie</meta>
<meta type="tracker">https://tracker1.example.com/announce</meta>
<meta type="tracker">https://tracker2.example.com/announce</meta>"#;
    let response = upload(&state, nzb_body(nzb)).await;
    assert_eq!(response.status(), StatusCode::OK);
    let id = AcquisitionId::new(body_json(response).await["nzo_ids"][0].as_str().unwrap()).unwrap();
    let acquisition = service.get(&id).await.unwrap();
    let Locator::Torrent {
        source: TorrentSource::Magnet { uri },
        ..
    } = acquisition.locator
    else {
        panic!("expected a magnet, got {:?}", acquisition.locator);
    };
    let uri = uri.expose();
    assert!(
        uri.contains("&tr=https%3A%2F%2Ftracker1.example.com%2Fannounce"),
        "tracker1 missing: {uri}"
    );
    assert!(
        uri.contains("&tr=https%3A%2F%2Ftracker2.example.com%2Fannounce"),
        "tracker2 missing: {uri}"
    );
}

/// The fake NZB a real indexer search would have handed the client.
const FULL_TV_NZB: &str = r#"<meta type="fshare_url">https://www.fshare.vn/file/ABCDEF123456</meta>
<meta type="tmdb_id">84</meta>
<meta type="tvdb_id">42</meta>
<meta type="title">Test Series</meta>
<meta type="media_type">tv</meta>
<meta type="season">2</meta>
<meta type="episode">7</meta>
<meta type="category">tv</meta>"#;

#[tokio::test]
async fn the_indexer_nzb_round_trips_through_addfile() {
    // B-EMU-23: what the Newznab download endpoint encodes is what addfile
    // decodes, with `&` and `<` in the title surviving the trip.
    let (state, service) = state_with_acquisitions();
    let encoded = FakeNzb {
        source: NzbSource::Fshare("https://www.fshare.vn/file/ABC123".into()),
        tmdb_id: Some("84".into()),
        tvdb_id: None,
        title: Some("Show & <Test>".into()),
        media_type: Some("movie".into()),
        season: None,
        episode: None,
        category: Some("movies".into()),
        trackers: Vec::new(),
    }
    .encode()
    .expect("encode");
    let response = upload(&state, nzb_body(&encoded)).await;
    assert_eq!(response.status(), StatusCode::OK);
    let id = AcquisitionId::new(body_json(response).await["nzo_ids"][0].as_str().unwrap()).unwrap();
    let acquisition = service.get(&id).await.unwrap();
    assert_eq!(acquisition.title, "Show & <Test>");
    assert_eq!(acquisition.origin, Origin::Radarr);
    assert_eq!(acquisition.target, Some(Target::Movie));
}

fn nzb_body(content: &str) -> String {
    format!(
        "--test-boundary\r\nContent-Disposition: form-data; name=\"nzbfile\"; filename=\"t.nzb\"\r\n\r\n{content}\r\n--test-boundary--\r\n"
    )
}

async fn upload(state: &AppState, body: String) -> axum::response::Response {
    async fn handler(
        state: State<AppState>,
        multipart: axum::extract::Multipart,
    ) -> Result<
        (StatusCode, axum::Json<serde_json::Value>),
        (StatusCode, axum::Json<serde_json::Value>),
    > {
        super::add::add_file(state, SabParams::default(), multipart).await
    }
    let router = Router::new()
        .route("/", post(handler))
        .with_state(state.clone());
    let request = Request::post("/")
        .header(
            "content-type",
            "multipart/form-data; boundary=test-boundary",
        )
        .body(Body::from(body))
        .unwrap();
    router.oneshot(request).await.unwrap()
}

async fn body_json(response: axum::response::Response) -> serde_json::Value {
    let bytes = axum::body::to_bytes(response.into_body(), 64 * 1024)
        .await
        .unwrap();
    serde_json::from_slice(&bytes).unwrap()
}

fn state_with_acquisitions() -> (AppState, Arc<AcquisitionService>) {
    let repo = Arc::new(InMemoryAcquisitionRepo::new());
    let resolver = Arc::new(FakeLinkResolver::new(ProviderId::new("host").unwrap()));
    let client = Arc::new(FakeDownloadClient::new(ClientId::new("engine").unwrap()));
    let supervisor = Supervisor::new(
        PipelineParts {
            repo,
            providers: Arc::new(FixedProviders::new(vec![resolver], vec![client])),
            placement: Arc::new(KeepInDownloadFolder),
            bus: Arc::new(EventBus::new(16, 16)),
            clock: Arc::new(FakeClock::new(Timestamp(0))),
            import: None,
        },
        PipelineConfig::default(),
    );
    let service = Arc::new(AcquisitionService::new(
        supervisor,
        Arc::new(SequentialIds::new("acq-")),
    ));
    let state =
        AppState::new(Arc::new(RejectAllSessions), vec![]).with_acquisitions(service.clone());
    (state, service)
}

#[tokio::test]
async fn history_pages_past_unrelated_ui_items() {
    use flasharr_core::app::acquisition::{CreateOutcome, NewAcquisition};
    use flasharr_core::domain::locator::SensitiveUrl;
    let (state, service) = state_with_acquisitions();
    for index in 0..1001 {
        let created = service
            .create(NewAcquisition {
                locator: Locator::HostedFile {
                    url: SensitiveUrl::new(format!("https://fshare.vn/file/T{index}")),
                },
                origin: if index == 0 {
                    Origin::Radarr
                } else {
                    Origin::Ui
                },
                title: Some(format!("release-{index}")),
                media: None,
                target: None,
                cache_hint: None,
                batch_id: None,
                batch_name: None,
            })
            .await
            .unwrap();
        let id = match created {
            CreateOutcome::Created(acq) => acq.id.clone(),
            _ => unreachable!(),
        };
        service.cancel(&id).await.unwrap();
    }
    let result = super::history::history(State(state), SabParams::default())
        .await
        .unwrap();
    assert_eq!(result["history"]["slots"].as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn queue_pages_past_unrelated_ui_items() {
    use flasharr_core::app::acquisition::NewAcquisition;
    use flasharr_core::domain::locator::SensitiveUrl;
    let (state, service) = state_with_acquisitions();
    for index in 0..1001 {
        service
            .create(NewAcquisition {
                locator: Locator::HostedFile {
                    url: SensitiveUrl::new(format!("https://fshare.vn/file/Q{index}")),
                },
                origin: if index == 0 {
                    Origin::Radarr
                } else {
                    Origin::Ui
                },
                title: Some(format!("release-{index}")),
                media: None,
                target: None,
                cache_hint: None,
                batch_id: None,
                batch_name: None,
            })
            .await
            .unwrap();
    }
    let result = super::queue::queue(State(state)).await.unwrap();
    assert_eq!(result["queue"]["noofslots"], 1);
}

#[tokio::test]
async fn history_never_invents_a_download_path() {
    use flasharr_core::app::acquisition::NewAcquisition;
    use flasharr_core::domain::locator::SensitiveUrl;
    let (state, service) = state_with_acquisitions();
    let created = service
        .create(NewAcquisition {
            locator: Locator::HostedFile {
                url: SensitiveUrl::new("https://www.fshare.vn/file/FAILED"),
            },
            origin: Origin::Radarr,
            title: Some("Failed release".into()),
            media: None,
            target: None,
            cache_hint: None,
            batch_id: None,
            batch_name: None,
        })
        .await
        .unwrap();
    let id = match created {
        flasharr_core::app::acquisition::CreateOutcome::Created(a) => a.id.clone(),
        _ => unreachable!(),
    };
    service.cancel(&id).await.unwrap();
    let history = super::history::history(State(state), SabParams::default())
        .await
        .unwrap();
    assert_eq!(history["history"]["slots"][0]["path"], "");
}

#[tokio::test]
async fn queue_excludes_downloads_created_by_ui() {
    use flasharr_core::app::acquisition::NewAcquisition;
    use flasharr_core::domain::locator::SensitiveUrl;
    let (state, service) = state_with_acquisitions();
    service
        .create(NewAcquisition {
            locator: Locator::HostedFile {
                url: SensitiveUrl::new("https://www.fshare.vn/file/UI123"),
            },
            origin: Origin::Ui,
            title: Some("Private UI download".into()),
            media: None,
            target: None,
            cache_hint: None,
            batch_id: None,
            batch_name: None,
        })
        .await
        .unwrap();
    let result = super::queue::queue(State(state)).await.unwrap();
    assert_eq!(result["queue"]["noofslots"], 0);
}

#[tokio::test]
async fn addurl_creates_arr_origin_visible_in_queue() {
    let repo = Arc::new(InMemoryAcquisitionRepo::new());
    let resolver = Arc::new(FakeLinkResolver::new(ProviderId::new("host").unwrap()));
    let client = Arc::new(FakeDownloadClient::new(ClientId::new("engine").unwrap()));
    let supervisor = Supervisor::new(
        PipelineParts {
            repo,
            providers: Arc::new(FixedProviders::new(vec![resolver], vec![client])),
            placement: Arc::new(KeepInDownloadFolder),
            bus: Arc::new(EventBus::new(16, 16)),
            clock: Arc::new(FakeClock::new(Timestamp(0))),
            import: None,
        },
        PipelineConfig::default(),
    );
    let service = Arc::new(AcquisitionService::new(
        supervisor,
        Arc::new(SequentialIds::new("acq-")),
    ));
    let state =
        AppState::new(Arc::new(RejectAllSessions), vec![]).with_acquisitions(service.clone());
    let params = SabParams {
        name: Some("https://www.fshare.vn/file/TEST123".into()),
        cat: Some("movies".into()),
        ..SabParams::default()
    };
    let (_, response) = add_url(State(state), params).await.unwrap();
    let id =
        flasharr_core::domain::ids::AcquisitionId::new(response["nzo_ids"][0].as_str().unwrap())
            .unwrap();
    assert_eq!(service.get(&id).await.unwrap().origin, Origin::Radarr);
}

#[test]
fn every_acquisition_state_has_a_queue_or_history_status() {
    use AcquisitionState::*;
    use Placement::{History, Queue};
    use SabStatus as S;

    for (state, expected) in [
        (Queued, (Queue, S::Queued)),
        (Resolving, (Queue, S::Downloading)),
        (Downloading, (Queue, S::Downloading)),
        (Placing, (Queue, S::Extracting)),
        (Importing, (History, S::Completed)),
        (Completed, (History, S::Completed)),
        (Paused, (Queue, S::Paused)),
        (Waiting, (Queue, S::Queued)),
        (Failed, (History, S::Failed)),
        (Cancelled, (History, S::Failed)),
    ] {
        assert_eq!(placement_of(state), expected, "{state:?}");
    }
}
