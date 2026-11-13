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
