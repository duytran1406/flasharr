//! Tests of the acquisitions wire types: what they show and what they never show.

use flasharr_core::domain::{
    acquisition::{Acquisition, AcquisitionState},
    event::Progress,
    ids::{AcquisitionId, ClientId, ProviderId},
    locator::TorrentSource,
    plan::{Executor, Plan, Transport},
    time::Timestamp,
};

use super::*;

fn acquisition() -> Acquisition {
    let plan = Plan::new(vec![Executor::Engine {
        client: ClientId::new("engine").unwrap(),
        resolver: ProviderId::new("host-1").unwrap(),
        transport: Transport::Http,
    }])
    .unwrap();
    Acquisition {
        id: AcquisitionId::new("a1").unwrap(),
        origin: Origin::Ui,
        title: "File from host.example".to_owned(),
        media: None,
        target: None,
        locator: Locator::HostedFile {
            url: SensitiveUrl::new("https://user:pw@host.example/file/ABC?token=SECRET123"),
        },
        state: AcquisitionState::Downloading,
        plan,
        error: None,
        created_at: Timestamp(1_000),
        updated_at: Timestamp(2_000),
        progress: Some(Progress {
            done_bytes: 250,
            total_bytes: Some(1_000),
            bytes_per_sec: 50,
        }),
        files: vec![AcquisitionFile {
            name: "movie.mkv".to_owned(),
            size_bytes: Some(1_000),
            placed_path: None,
            tracking: None,
        }],
        batch_id: None,
        batch_name: None,
    }
}

#[test]
fn the_dto_shows_progress_and_never_the_link() {
    let dto = AcquisitionDto::from(&acquisition());
    let json = serde_json::to_string(&dto).unwrap();
    assert!(!json.contains("SECRET123"), "{json}");
    assert!(!json.contains("pw"), "{json}");
    assert_eq!(dto.source.display, "https://host.example/…");
    assert_eq!(dto.progress.unwrap().percent, Some(25.0));
    assert_eq!(dto.state, AcquisitionStateDto::Downloading);
    assert_eq!(dto.created_at, 1_000);
}

#[test]
fn percent_is_absent_without_a_total_and_never_above_100() {
    let unknown = TransferDto::from(Progress {
        done_bytes: 5,
        total_bytes: None,
        bytes_per_sec: 0,
    });
    assert_eq!(unknown.percent, None);
    let over = TransferDto::from(Progress {
        done_bytes: 2_000,
        total_bytes: Some(1_000),
        bytes_per_sec: 0,
    });
    assert_eq!(over.percent, Some(100.0));
    let empty = TransferDto::from(Progress {
        done_bytes: 0,
        total_bytes: Some(0),
        bytes_per_sec: 0,
    });
    assert_eq!(empty.percent, None);
}

#[test]
fn failure_reasons_and_errors_are_scrubbed_of_urls() {
    let mut acq = acquisition();
    acq.error = Some(CoreError::transient(
        "GET https://cdn.example/dl/9f8e?token=SECRET123 failed. Try magnet:?xt=urn:btih:abc again",
    ));
    let json = serde_json::to_string(&AcquisitionDto::from(&acq)).unwrap();
    for secret in ["SECRET123", "9f8e", "btih"] {
        assert!(!json.contains(secret), "{secret} leaked: {json}");
    }
    assert!(json.contains("https://cdn.example/…"), "{json}");
    assert!(json.contains("\"class\":\"transient\""), "{json}");
}

#[test]
fn a_long_message_is_cut() {
    let long = "word ".repeat(200);
    let scrubbed = scrub_message(&long);
    assert_eq!(scrubbed.chars().count(), MAX_MESSAGE_CHARS + 1);
    assert!(scrubbed.ends_with('…'));
}

#[test]
fn every_error_class_has_a_name() {
    let cases = [
        (CoreError::transient("t"), "transient"),
        (
            CoreError::rate_limited(std::time::Duration::from_secs(1), "r"),
            "rate_limited",
        ),
        (CoreError::auth("a"), "auth"),
        (CoreError::unavailable("u"), "unavailable"),
        (CoreError::invalid("i"), "invalid"),
        (CoreError::not_found("n"), "not_found"),
        (CoreError::permanent("p"), "permanent"),
    ];
    for (error, name) in cases {
        assert_eq!(AcquisitionErrorDto::from(&error).class, name);
    }
}

#[test]
fn locators_of_every_kind_have_a_safe_display() {
    let torrent = Locator::Torrent {
        info_hash: None,
        source: TorrentSource::Magnet {
            uri: SensitiveUrl::new("magnet:?xt=urn:btih:abc&tr=http://t/announce?passkey=K"),
        },
    };
    assert_eq!(source_of(&torrent).display, "torrent");
    let uploaded = Locator::Torrent {
        info_hash: flasharr_core::domain::info_hash::InfoHash::parse(
            "6eaf2d89d7a8e1ea1c640340f6b49e9126cc3df1",
        )
        .ok(),
        source: TorrentSource::TorrentBytes {
            bytes_base64: "ZDQ6aW5mb2Q2Omxlbmd0aGkxMjNlNDpuYW1lNDp0ZXN0ZWU=".to_owned(),
            filename: Some("secret-passkey.torrent".to_owned()),
        },
    };
    assert_eq!(source_of(&uploaded).kind, SourceKindDto::Torrent);
    assert_eq!(
        source_of(&uploaded).display,
        "6eaf2d89d7a8e1ea1c640340f6b49e9126cc3df1"
    );
    let debrid = Locator::DebridItem {
        provider: ProviderId::new("p").unwrap(),
        remote_id: "12345".to_owned(),
    };
    assert_eq!(source_of(&debrid).kind, SourceKindDto::DebridItem);
    assert!(!source_of(&debrid).display.contains("12345"));
}

#[test]
fn file_tracking_is_optional_and_preserves_independent_progress() {
    let legacy: FileDto = serde_json::from_value(serde_json::json!({
        "name": "01.mkv", "size_bytes": 100, "placed_path": null,
    }))
    .unwrap();
    assert!(legacy.tracking.is_none());
    let mut acq = acquisition();
    assert_eq!(
        serde_json::to_value(&acq.files[0]).unwrap(),
        serde_json::to_value(FileDto::from(&acq.files[0])).unwrap()
    );
    assert!(serde_json::to_value(&legacy)
        .unwrap()
        .get("tracking")
        .is_none());
    acq.files[0].tracking = Some(AcquisitionFileTracking {
        index: Some(7),
        done_bytes: 37,
        selected: true,
        ready: false,
        state: AcquisitionFileState::Downloading,
        error: Some("GET https://cdn.example/file?token=SECRET123 failed".to_owned()),
        ticket: None,
        import_started_at: None,
    });
    let dto = AcquisitionDto::from(&acq);
    let file = dto.files[0].tracking.as_ref().unwrap();
    assert_eq!(file.index, Some(7));
    assert_eq!(file.done_bytes, 37);
    assert_eq!(file.state, FileStateDto::Downloading);
    assert!(!file.ready);
    assert!(!serde_json::to_string(&dto).unwrap().contains("SECRET123"));
}
