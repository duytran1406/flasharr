//! Tests of the query parsing of the acquisitions routes. The routes themselves
//! are exercised end to end in `server/tests/acquisitions_api.rs`.

use flasharr_core::domain::acquisition::AcquisitionState;

use super::*;

#[test]
fn a_state_list_parses_in_the_order_written() {
    assert_eq!(
        states_of(Some("downloading,failed")).unwrap(),
        vec![AcquisitionState::Downloading, AcquisitionState::Failed]
    );
    assert!(states_of(Some("  ")).unwrap().is_empty());
    assert!(states_of(None).unwrap().is_empty());
    let error = states_of(Some("downloading,nope")).unwrap_err();
    assert_eq!(error.code(), ErrorCode::Invalid);
    assert!(error.message().contains("nope"), "{}", error.message());
}

#[test]
fn only_the_one_sort_the_repository_can_do_is_accepted() {
    let ok = AcquisitionListQuery {
        sort: Some(ONLY_SORT.to_owned()),
        ..AcquisitionListQuery::default()
    };
    assert!(filter_of(&ok).is_ok());
    let refused = AcquisitionListQuery {
        sort: Some("title".to_owned()),
        ..AcquisitionListQuery::default()
    };
    let error = filter_of(&refused).unwrap_err();
    assert_eq!(error.code(), ErrorCode::Invalid);
    assert_eq!(error.status(), 422);
}

#[test]
fn a_blank_search_and_a_blank_link_are_not_filters_and_not_ids() {
    let query = AcquisitionListQuery {
        q: Some("   ".to_owned()),
        origin: Some(crate::http::dto::acquisitions::OriginDto::Sonarr),
        ..AcquisitionListQuery::default()
    };
    let filter = filter_of(&query).unwrap();
    assert!(filter.text.is_none());
    assert_eq!(
        filter.origin,
        Some(flasharr_core::domain::acquisition::Origin::Sonarr)
    );

    let error = id_of("  ").unwrap_err();
    assert_eq!(error.status(), 422);
}

#[tokio::test]
async fn old_standalone_acquisitions_project_current_confirmed_library_collection() {
    use crate::http::auth_layer::{SessionUser, SessionValidator};
    use flasharr_core::app::embedded_arr::{CatalogCollection, CatalogMovie, EmbeddedCatalogStore};
    use std::sync::Arc;
    struct NoSession;
    #[async_trait::async_trait]
    impl SessionValidator for NoSession {
        async fn validate(&self, _: &str) -> Option<SessionUser> {
            None
        }
    }
    let dir = tempfile::tempdir().unwrap();
    let store = flasharr_store::Store::open(dir.path()).await.unwrap();
    let repo = Arc::new(flasharr_store::SqliteEmbeddedLibraryRepo::new(store));
    let root = repo
        .add_root_folder(
            flasharr_store::embedded_library::CatalogMediaKind::Movie,
            "/movies",
        )
        .await
        .unwrap();
    let profile = repo
        .default_quality_profile(flasharr_store::embedded_library::CatalogMediaKind::Movie)
        .await
        .unwrap()
        .unwrap();
    let movie = repo
        .save_movie(
            &CatalogMovie {
                tmdb_id: 603,
                title: "Old A".into(),
                root_folder_id: root.id,
                quality_profile_id: profile.id,
                folder_path: "/movies/A".into(),
                status: "released".into(),
                minimum_availability: "released".into(),
                ..Default::default()
            },
            1,
        )
        .await
        .unwrap();
    let state = AppState::new(Arc::new(NoSession), vec![]).with_embedded_library(Arc::clone(&repo));
    let mut dto: AcquisitionDto = serde_json::from_value(serde_json::json!({
        "id":"old-a", "origin":"ui", "title":"Old A", "state":"downloading",
        "source":{"kind":"hosted_file","display":"host"}, "progress":null, "files":[],
        "error":null, "created_at":1, "updated_at":2, "step_index":0, "step_total":1,
        "fallback_reason":null, "batch_id":"media:movie:603", "batch_name":"Old A",
        "media_ref":{"type":"movie","tmdb":603,"title":"Old A"}
    }))
    .unwrap();
    hydrate_collections(&state, std::slice::from_mut(&mut dto))
        .await
        .unwrap();
    assert_eq!(dto.media_ref.as_ref().unwrap().collection_id, None);
    let collection = repo
        .upsert_collection_by_tmdb(
            &CatalogCollection {
                tmdb_id: 974787,
                title: "Confirmed collection".into(),
                ..Default::default()
            },
            3,
        )
        .await
        .unwrap();
    repo.attach_collection_movies(collection.id, &[movie.tmdb_id], 3)
        .await
        .unwrap();
    hydrate_collections(&state, std::slice::from_mut(&mut dto))
        .await
        .unwrap();
    assert_eq!(dto.media_ref.as_ref().unwrap().collection_id, Some(974787));
    assert_eq!(
        dto.media_ref.as_ref().unwrap().collection_name.as_deref(),
        Some("Confirmed collection")
    );
    assert_eq!(dto.batch_id.as_deref(), Some("media:movie:603"));
    assert_eq!(dto.updated_at, 2);
    // Unknown title with stale/name-only association must remain standalone.
    dto.media_ref.as_mut().unwrap().tmdb = Some(123);
    hydrate_collections(&state, std::slice::from_mut(&mut dto))
        .await
        .unwrap();
    assert_eq!(dto.media_ref.as_ref().unwrap().collection_id, None);
    assert_eq!(dto.media_ref.as_ref().unwrap().collection_name, None);
}

#[test]
fn needs_evaluation_flag_detects_already_exists_placement_conflicts() {
    use flasharr_core::domain::{
        acquisition::{Acquisition, AcquisitionState, Origin},
        ids::{AcquisitionId, ClientId, ProviderId},
        locator::{Locator, SensitiveUrl},
        plan::{Executor, Plan, StepStatus, Transport},
        time::Timestamp,
        CoreError,
    };
    let mut acq = Acquisition {
        id: AcquisitionId::new("acq-conflict").unwrap(),
        origin: Origin::Ui,
        title: "Spidey S03E27E28".into(),
        media: None,
        target: None,
        locator: Locator::HostedFile {
            url: SensitiveUrl::new("https://example.com/file.mkv"),
        },
        state: AcquisitionState::Failed,
        progress: None,
        files: Vec::new(),
        plan: Plan::new(vec![Executor::Engine {
            client: ClientId::new("engine").unwrap(),
            resolver: ProviderId::new("torbox").unwrap(),
            transport: Transport::Http,
        }])
        .unwrap(),
        error: Some(CoreError::invalid(
            "/data/media/tv/Spidey (2021)/Season 3/Spidey (2021) - S03E27.mkv already exists.",
        )),
        created_at: Timestamp(1),
        updated_at: Timestamp(2),
        batch_id: None,
        batch_name: None,
    };
    // Download not finished yet -> not a placement conflict.
    assert!(!crate::http::dto::acquisitions::has_placement_conflict(&acq));

    // Download finished and placement failed with "already exists" -> needs evaluation.
    acq.plan.current_mut().unwrap().status = StepStatus::Done;
    acq.plan.post_mut().placement = StepStatus::Failed {
        reason: "already exists".into(),
    };
    assert!(crate::http::dto::acquisitions::has_placement_conflict(&acq));

    // After user submits resolution and state transitions back to Placing -> false.
    acq.state = AcquisitionState::Placing;
    acq.error = None;
    acq.plan.post_mut().placement = StepStatus::Pending;
    assert!(!crate::http::dto::acquisitions::has_placement_conflict(&acq));
}
