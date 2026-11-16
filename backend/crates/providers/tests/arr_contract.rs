//! The Sonarr/Radarr adapter contract (`tasks/M5-sonarr-radarr.md` M5-1).
//!
//! Runs against the fake of `common/fake_arr.rs`, mounted under `/sonarr` and
//! `/radarr`, so base-path joining is proved, not assumed. No network.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::sync::Arc;

use common::fake_arr;
use flasharr_core::{
    domain::{
        ids::AcquisitionId,
        media::{ExternalIds, MediaKind, MediaRef, Target},
    },
    ports::{
        ImportStatus, ImportTicket, LibraryKind, LibraryManager, PlacedFiles, ProviderHealth,
        Secret,
    },
};
use flasharr_providers::arr::{
    health::ArrHealth,
    http::{errors, ArrClient},
    radarr::RadarrManager,
    sonarr::SonarrManager,
    ticket::{TicketSpec, TicketTarget},
};

fn series_media(tvdb: u32) -> MediaRef {
    MediaRef {
        kind: MediaKind::Series,
        ids: ExternalIds {
            tvdb: Some(tvdb),
            ..ExternalIds::default()
        },
        title: "Example Show".to_owned(),
        year: None,
    }
}

fn movie_media(tmdb: u32) -> MediaRef {
    MediaRef {
        kind: MediaKind::Movie,
        ids: ExternalIds {
            tmdb: Some(tmdb),
            ..ExternalIds::default()
        },
        title: "Example Movie".to_owned(),
        year: None,
    }
}

fn client(base: &str) -> Arc<ArrClient> {
    Arc::new(ArrClient::new(base, Secret::new(fake_arr::API_KEY)).unwrap())
}

fn placed(media: MediaRef, target: Target) -> PlacedFiles {
    PlacedFiles {
        acquisition: AcquisitionId::new("acq-1").unwrap(),
        media,
        target,
        paths: vec!["/downloads/Example.mkv".to_owned()],
    }
}

fn episode(season: u32, number: u32) -> Target {
    Target::Episode {
        season,
        episode: number,
    }
}

// ---------------------------------------------------------------------------
// Base path, auth header
// ---------------------------------------------------------------------------

#[tokio::test]
async fn base_path_is_preserved_and_key_is_sent() {
    let (base, fake) = fake_arr::start_sonarr().await;
    let sonarr = SonarrManager::new(client(&base));

    sonarr.lookup(&series_media(999)).await.unwrap();

    let seen = fake.last().expect("the fake saw the lookup");
    assert_eq!(seen.path, "/sonarr/api/v3/series");
    assert_eq!(seen.query, vec![("tvdbId".to_owned(), "999".to_owned())]);
    assert_eq!(seen.api_key.as_deref(), Some(fake_arr::API_KEY));
}

#[tokio::test]
async fn trailing_slash_in_base_does_not_double_it() {
    let (base, fake) = fake_arr::start_sonarr().await;
    let client = ArrClient::new(&format!("{base}/"), Secret::new(fake_arr::API_KEY)).unwrap();
    let sonarr = SonarrManager::new(Arc::new(client));

    sonarr.lookup(&series_media(999)).await.unwrap();

    let seen = fake.last().expect("the fake saw the lookup");
    assert_eq!(seen.path, "/sonarr/api/v3/series");
}

// ---------------------------------------------------------------------------
// Lookup by the manager-specific id
// ---------------------------------------------------------------------------

#[tokio::test]
async fn sonarr_looks_up_by_tvdb_id() {
    let (base, _fake) = fake_arr::start_sonarr().await;
    let sonarr = SonarrManager::new(client(&base));

    let item = sonarr.lookup(&series_media(999)).await.unwrap().unwrap();

    assert_eq!(item.library_id, 42);
    assert!(item.monitored);
    assert!(item.has_file, "episodeFileCount > 0 means has_file");
    assert_eq!(item.path.as_deref(), Some("/tv/Example Show"));
    assert_eq!(sonarr.kind(), LibraryKind::Sonarr);
}

#[tokio::test]
async fn radarr_looks_up_by_tmdb_id() {
    let (base, fake) = fake_arr::start_radarr().await;
    let radarr = RadarrManager::new(client(&base));

    let item = radarr.lookup(&movie_media(550)).await.unwrap().unwrap();

    assert_eq!(item.library_id, 77);
    assert!(!item.has_file);
    assert_eq!(item.path.as_deref(), Some("/movies/Example Movie"));
    assert_eq!(radarr.kind(), LibraryKind::Radarr);
    let seen = fake.last().unwrap();
    assert_eq!(seen.path, "/radarr/api/v3/movie");
    assert_eq!(seen.query, vec![("tmdbId".to_owned(), "550".to_owned())]);
}

#[tokio::test]
async fn lookup_absent_returns_none() {
    let (base, _fake) = fake_arr::start_sonarr().await;
    let sonarr = SonarrManager::new(client(&base));

    assert!(sonarr.lookup(&series_media(1234)).await.unwrap().is_none());
}

#[tokio::test]
async fn lookup_without_the_id_is_an_error_not_none() {
    let (base, _fake) = fake_arr::start_sonarr().await;
    let sonarr = SonarrManager::new(client(&base));
    let mut media = series_media(999);
    media.ids.tvdb = None;

    assert!(sonarr.lookup(&media).await.is_err());
}

// ---------------------------------------------------------------------------
// Non-2xx mapping
// ---------------------------------------------------------------------------

#[tokio::test]
async fn unauthorized_is_an_auth_error() {
    // A wrong key: the fake answers 401.
    let (base, _fake) = fake_arr::start_sonarr().await;
    let sonarr = SonarrManager::new(Arc::new(
        ArrClient::new(&base, Secret::new("WRONG")).unwrap(),
    ));

    let error = sonarr.lookup(&series_media(999)).await.unwrap_err();
    assert_eq!(error.class(), &flasharr_core::domain::ErrorClass::Auth);
    assert!(!error.message().contains(fake_arr::API_KEY));
}

#[tokio::test]
async fn provider_error_bodies_are_not_exposed() {
    let (base, fake) = fake_arr::start_sonarr().await;
    fake.set_command_body(r#"{"id":125,"name":"RescanSeries","status":"failed","message":"sensitive-provider-error"}"#);
    let sonarr = SonarrManager::new(client(&base));
    let status = sonarr
        .import_status(&sonarr_ticket(
            TicketTarget::Episode {
                season: 2,
                episode: 7,
            },
            vec![],
            "acq-1",
        ))
        .await
        .unwrap();
    let ImportStatus::Failed { message } = status else {
        panic!("expected failure")
    };
    assert!(!message.contains("sensitive-provider-error"));
}

#[tokio::test]
async fn a_missing_endpoint_is_a_not_found_error() {
    let (base, _fake) = fake_arr::start_sonarr().await;
    let client = client(&base);

    let error = client.series(9999).await.unwrap_err();
    assert_eq!(error.class(), &flasharr_core::domain::ErrorClass::NotFound);
}

#[tokio::test]
async fn a_server_error_is_unavailable_and_has_no_url() {
    let (base, fake) = fake_arr::start_sonarr().await;
    fake.set_force_status(500);
    let sonarr = SonarrManager::new(client(&base));

    let error = sonarr.lookup(&series_media(999)).await.unwrap_err();
    assert_eq!(
        error.class(),
        &flasharr_core::domain::ErrorClass::Unavailable
    );
    assert!(!error.message().contains("127.0.0.1"));
    assert!(!error.message().contains(fake_arr::API_KEY));
}

// ---------------------------------------------------------------------------
// Malformed responses
// ---------------------------------------------------------------------------

/// A ticket whose command id answers with a body that has no `id`.
#[tokio::test]
async fn a_command_body_without_id_is_a_bad_body_error() {
    let (base, fake) = fake_arr::start_sonarr().await;
    fake.set_command_body(r#"{"name":"RescanSeries","status":"queued"}"#);
    let sonarr = SonarrManager::new(client(&base));
    let ticket = sonarr_ticket(
        TicketTarget::Episode {
            season: 2,
            episode: 7,
        },
        vec![],
        "acq-1",
    );

    let error = sonarr.import_status(&ticket).await.unwrap_err();
    assert_eq!(
        error.class(),
        &flasharr_core::domain::ErrorClass::Unavailable
    );
}

/// The ticket format itself: anything that is not one of ours is rejected, and
/// nothing defaults to a usable id.
#[test]
fn malformed_tickets_are_errors_never_defaulted() {
    for ticket in [
        "",
        " ",
        "0",
        "-4",
        "abc",
        "12.5",
        "v1",
        "v2:sonarr:42:1:movie:-:acq-1",
        "v1:emby:42:1:movie:-:acq-1",
        "v1:sonarr:0:1:movie:-:acq-1",
        "v1:sonarr:42:x:movie:-:acq-1",
        "v1:sonarr:42:1:season:-:acq-1",
        "v1:sonarr:42:1:s2e:-:acq-1",
        "v1:sonarr:42:1:movie:notanumber:acq-1",
        "v1:sonarr:42:1:movie:-:",
    ] {
        let error = TicketSpec::parse(&ImportTicket(ticket.to_owned())).unwrap_err();
        assert_eq!(
            error.class(),
            &flasharr_core::domain::ErrorClass::Unavailable,
            "ticket {ticket:?} must be rejected"
        );
    }
}

/// An acquisition id may contain colons, and the last field takes them all.
#[test]
fn a_ticket_round_trips_an_acquisition_id_with_colons() {
    let ticket = sonarr_ticket(TicketTarget::Movie, vec![], "acq:with:colons");
    assert_eq!(
        TicketSpec::parse(&ticket).unwrap().acquisition.as_str(),
        "acq:with:colons"
    );
}

#[tokio::test]
async fn an_unknown_command_status_is_not_pending() {
    let (base, fake) = fake_arr::start_sonarr().await;
    fake.set_command_body(r#"{"id":123,"name":"RescanSeries","status":"pendingz"}"#);
    let sonarr = SonarrManager::new(client(&base));
    let ticket = sonarr_ticket(
        TicketTarget::Episode {
            season: 2,
            episode: 7,
        },
        vec![],
        "acq-1",
    );

    let error = sonarr.import_status(&ticket).await.unwrap_err();
    assert_eq!(
        error.class(),
        &flasharr_core::domain::ErrorClass::Unavailable
    );
}

// ---------------------------------------------------------------------------
// Import request
// ---------------------------------------------------------------------------

/// The ticket a rescan for one series hands back.
fn sonarr_ticket(
    target: TicketTarget,
    baseline_file_ids: Vec<i64>,
    acquisition: &str,
) -> ImportTicket {
    TicketSpec {
        kind: LibraryKind::Sonarr,
        library_id: 42,
        command_id: 123,
        target,
        baseline_file_ids,
        acquisition: AcquisitionId::new(acquisition).unwrap(),
    }
    .encode()
}

fn radarr_ticket(baseline_file_ids: Vec<i64>, acquisition: &str) -> ImportTicket {
    TicketSpec {
        kind: LibraryKind::Radarr,
        library_id: 77,
        command_id: 123,
        target: TicketTarget::Movie,
        baseline_file_ids,
        acquisition: AcquisitionId::new(acquisition).unwrap(),
    }
    .encode()
}

#[tokio::test]
async fn request_import_sends_a_rescan_and_returns_a_self_describing_ticket() {
    let (base, fake) = fake_arr::start_sonarr().await;
    let sonarr = SonarrManager::new(client(&base));

    let ticket = sonarr
        .request_import(&placed(series_media(999), episode(2, 7)))
        .await
        .unwrap();

    let parsed = TicketSpec::parse(&ticket).unwrap();
    assert_eq!(parsed.kind, LibraryKind::Sonarr);
    assert_eq!(parsed.library_id, 42);
    assert_eq!(parsed.command_id, 123);
    assert_eq!(
        parsed.target,
        TicketTarget::Episode {
            season: 2,
            episode: 7
        }
    );
    assert_eq!(
        parsed.acquisition.as_str(),
        "acq-1",
        "confirmation matches the history downloadId against this"
    );
    // No episode had a file, so the baseline is empty.
    assert!(parsed.baseline_file_ids.is_empty());

    let command = fake
        .requests()
        .into_iter()
        .find(|seen| seen.method == "POST")
        .expect("the rescan was sent");
    assert_eq!(command.path, "/sonarr/api/v3/command");
    let body = command.body.expect("the command body");
    assert_eq!(body["name"], "RescanSeries");
    assert_eq!(body["seriesId"], 42);
}

#[tokio::test]
async fn request_import_records_the_files_that_already_existed() {
    // An upgrade: the episode already has a file. Its id goes into the ticket
    // so it cannot confirm the import by itself (rule 45).
    let (base, fake) = fake_arr::start_sonarr().await;
    fake.set_episode_body(
        r#"[{"seasonNumber":2,"episodeNumber":7,"hasFile":true,"episodeFileId":31}]"#,
    );
    let sonarr = SonarrManager::new(client(&base));

    let ticket = sonarr
        .request_import(&placed(series_media(999), episode(2, 7)))
        .await
        .unwrap();

    assert_eq!(
        TicketSpec::parse(&ticket).unwrap().baseline_file_ids,
        vec![31]
    );
}

#[tokio::test]
async fn radarr_request_import_sends_a_movie_rescan() {
    let (base, fake) = fake_arr::start_radarr().await;
    let radarr = RadarrManager::new(client(&base));

    let ticket = radarr
        .request_import(&placed(movie_media(550), Target::Movie))
        .await
        .unwrap();

    let parsed = TicketSpec::parse(&ticket).unwrap();
    assert_eq!(parsed.kind, LibraryKind::Radarr);
    assert_eq!(parsed.library_id, 77);
    assert_eq!(parsed.target, TicketTarget::Movie);
    assert!(parsed.baseline_file_ids.is_empty());
    let body = fake.last().unwrap().body.expect("the command body");
    assert_eq!(body["name"], "RescanMovie");
    assert_eq!(body["movieId"], 77);
}

#[tokio::test]
async fn request_import_refuses_the_wrong_media_kind() {
    let (base, _fake) = fake_arr::start_sonarr().await;
    let sonarr = SonarrManager::new(client(&base));
    assert!(sonarr
        .request_import(&placed(movie_media(550), Target::Movie))
        .await
        .is_err());

    let (base, _fake) = fake_arr::start_radarr().await;
    let radarr = RadarrManager::new(client(&base));
    assert!(radarr
        .request_import(&placed(series_media(999), episode(1, 1)))
        .await
        .is_err());
}

#[tokio::test]
async fn asking_twice_for_the_same_acquisition_returns_the_same_ticket() {
    let (base, fake) = fake_arr::start_sonarr().await;
    let sonarr = SonarrManager::new(client(&base));
    let files = placed(series_media(999), episode(2, 7));

    let first = sonarr.request_import(&files).await.unwrap();
    let second = sonarr.request_import(&files).await.unwrap();

    assert_eq!(first, second);
    let posts = fake
        .requests()
        .into_iter()
        .filter(|seen| seen.method == "POST")
        .count();
    assert_eq!(posts, 1, "the second ask must not send a second rescan");
}

// ---------------------------------------------------------------------------
// Import confirmation: the file signal and the history signal (rule 42)
// ---------------------------------------------------------------------------

/// A completed rescan alone is not proof (rules 38 and 45).
#[tokio::test]
async fn a_completed_rescan_does_not_prove_the_new_file_was_imported() {
    let (base, fake) = fake_arr::start_sonarr().await;
    fake.set_command_body(r#"{"id":123,"name":"RescanSeries","status":"completed"}"#);
    fake.set_episode_body(
        r#"[{"seasonNumber":2,"episodeNumber":7,"hasFile":true,"episodeFileId":31}]"#,
    );
    let sonarr = SonarrManager::new(client(&base));

    // The episode already had that file before the import.
    let ticket = sonarr_ticket(
        TicketTarget::Episode {
            season: 2,
            episode: 7,
        },
        vec![31],
        "acq-1",
    );
    assert_eq!(
        sonarr.import_status(&ticket).await.unwrap(),
        ImportStatus::Pending,
        "the file was already there, so it proves nothing about this import"
    );
}

#[tokio::test]
async fn a_new_episode_file_confirms_the_import() {
    let (base, fake) = fake_arr::start_sonarr().await;
    fake.set_command_body(r#"{"id":123,"name":"RescanSeries","status":"completed"}"#);
    fake.set_episode_body(
        r#"[{"seasonNumber":2,"episodeNumber":7,"hasFile":true,"episodeFileId":31}]"#,
    );
    let sonarr = SonarrManager::new(client(&base));

    let ticket = sonarr_ticket(
        TicketTarget::Episode {
            season: 2,
            episode: 7,
        },
        vec![],
        "acq-1",
    );
    assert_eq!(
        sonarr.import_status(&ticket).await.unwrap(),
        ImportStatus::Imported
    );
}

#[tokio::test]
async fn an_episode_of_another_season_does_not_confirm() {
    let (base, fake) = fake_arr::start_sonarr().await;
    fake.set_command_body(r#"{"id":123,"name":"RescanSeries","status":"completed"}"#);
    fake.set_episode_body(
        r#"[{"seasonNumber":3,"episodeNumber":7,"hasFile":true,"episodeFileId":31}]"#,
    );
    let sonarr = SonarrManager::new(client(&base));

    let ticket = sonarr_ticket(
        TicketTarget::Episode {
            season: 2,
            episode: 7,
        },
        vec![],
        "acq-1",
    );
    assert_eq!(
        sonarr.import_status(&ticket).await.unwrap(),
        ImportStatus::Pending
    );
}

#[tokio::test]
async fn a_season_pack_confirms_when_every_episode_has_a_file() {
    let (base, fake) = fake_arr::start_sonarr().await;
    fake.set_command_body(r#"{"id":123,"name":"RescanSeries","status":"completed"}"#);
    fake.set_episode_body(
        r#"[{"seasonNumber":2,"episodeNumber":1,"hasFile":true,"episodeFileId":1},
            {"seasonNumber":2,"episodeNumber":2,"hasFile":false}]"#,
    );
    let sonarr = SonarrManager::new(client(&base));

    let ticket = sonarr_ticket(TicketTarget::Season { season: 2 }, vec![], "acq-1");
    assert_eq!(
        sonarr.import_status(&ticket).await.unwrap(),
        ImportStatus::Pending,
        "one episode of the season is still missing"
    );

    fake.set_episode_body(
        r#"[{"seasonNumber":2,"episodeNumber":1,"hasFile":true,"episodeFileId":1},
            {"seasonNumber":2,"episodeNumber":2,"hasFile":true,"episodeFileId":2}]"#,
    );
    assert_eq!(
        sonarr.import_status(&ticket).await.unwrap(),
        ImportStatus::Imported
    );
}

#[tokio::test]
async fn a_new_movie_file_confirms_the_import() {
    let (base, fake) = fake_arr::start_radarr().await;
    fake.set_command_body(r#"{"id":123,"name":"RescanMovie","status":"completed"}"#);
    fake.set_movie_body(
        r#"{"id":77,"monitored":true,"hasFile":true,"path":"/movies/M","movieFile":{"id":5}}"#,
    );
    let radarr = RadarrManager::new(client(&base));

    assert_eq!(
        radarr
            .import_status(&radarr_ticket(vec![], "acq-1"))
            .await
            .unwrap(),
        ImportStatus::Imported
    );
    assert_eq!(
        radarr
            .import_status(&radarr_ticket(vec![5], "acq-1"))
            .await
            .unwrap(),
        ImportStatus::Pending,
        "the movie file is the one that was already there"
    );
}

#[tokio::test]
async fn a_movie_without_a_file_is_pending() {
    let (base, fake) = fake_arr::start_radarr().await;
    fake.set_command_body(r#"{"id":123,"name":"RescanMovie","status":"completed"}"#);
    let radarr = RadarrManager::new(client(&base));

    assert_eq!(
        radarr
            .import_status(&radarr_ticket(vec![], "acq-1"))
            .await
            .unwrap(),
        ImportStatus::Pending
    );
}

#[tokio::test]
async fn history_confirms_an_import_whose_file_id_did_not_change() {
    let (base, fake) = fake_arr::start_radarr().await;
    fake.set_command_body(r#"{"id":123,"name":"RescanMovie","status":"completed"}"#);
    fake.set_movie_body(
        r#"{"id":77,"monitored":true,"hasFile":true,"path":"/movies/M","movieFile":{"id":5}}"#,
    );
    fake.set_history_body(
        r#"{"page":1,"pageSize":50,"records":[{"eventType":"downloadFolderImported","downloadId":"ACQ-1"}]}"#,
    );
    let radarr = RadarrManager::new(client(&base));

    // Case-insensitive downloadId match (rule 42), so an upgrade confirms even
    // though the file id is the baseline one.
    assert_eq!(
        radarr
            .import_status(&radarr_ticket(vec![5], "acq-1"))
            .await
            .unwrap(),
        ImportStatus::Imported
    );
    let history = fake
        .requests()
        .into_iter()
        .find(|seen| seen.path.ends_with("/history"))
        .expect("the history was read");
    assert_eq!(
        history.query,
        vec![
            ("page".to_owned(), "1".to_owned()),
            ("pageSize".to_owned(), "50".to_owned()),
            ("sortKey".to_owned(), "date".to_owned()),
            ("sortDirection".to_owned(), "descending".to_owned()),
            ("movieId".to_owned(), "77".to_owned()),
        ]
    );
}

#[tokio::test]
async fn history_for_another_download_or_event_does_not_confirm() {
    let (base, fake) = fake_arr::start_sonarr().await;
    fake.set_command_body(r#"{"id":123,"name":"RescanSeries","status":"completed"}"#);
    fake.set_episode_body(
        r#"[{"seasonNumber":2,"episodeNumber":7,"hasFile":true,"episodeFileId":31}]"#,
    );
    fake.set_history_body(
        r#"{"records":[
            {"eventType":"downloadFolderImported","downloadId":"some-other-download"},
            {"eventType":"grabbed","downloadId":"acq-1"}
        ]}"#,
    );
    let sonarr = SonarrManager::new(client(&base));

    let ticket = sonarr_ticket(
        TicketTarget::Episode {
            season: 2,
            episode: 7,
        },
        vec![31],
        "acq-1",
    );
    assert_eq!(
        sonarr.import_status(&ticket).await.unwrap(),
        ImportStatus::Pending
    );
}

#[tokio::test]
async fn import_status_maps_each_command_status() {
    let (base, fake) = fake_arr::start_sonarr().await;
    let sonarr = SonarrManager::new(client(&base));
    let ticket = sonarr_ticket(
        TicketTarget::Episode {
            season: 2,
            episode: 7,
        },
        vec![],
        "acq-1",
    );

    fake.set_command_body(r#"{"id":123,"name":"RescanSeries","status":"queued"}"#);
    assert_eq!(
        sonarr.import_status(&ticket).await.unwrap(),
        ImportStatus::Pending
    );
    fake.set_command_body(r#"{"id":123,"name":"RescanSeries","status":"started"}"#);
    assert_eq!(
        sonarr.import_status(&ticket).await.unwrap(),
        ImportStatus::Pending
    );
    fake.set_command_body(
        r#"{"id":123,"name":"RescanSeries","status":"failed","message":"Series not found on disk"}"#,
    );
    match sonarr.import_status(&ticket).await.unwrap() {
        ImportStatus::Failed { message } => {
            assert_eq!(message, "Sonarr rejected the import request.")
        }
        other => panic!("expected Failed, got {other:?}"),
    }
    fake.set_command_body(r#"{"id":123,"name":"RescanSeries","status":"aborted"}"#);
    match sonarr.import_status(&ticket).await.unwrap() {
        ImportStatus::Failed { message } => {
            assert_eq!(message, "Sonarr rejected the import request.")
        }
        other => panic!("expected Failed, got {other:?}"),
    }
}

#[tokio::test]
async fn a_ticket_for_the_other_manager_is_rejected() {
    let (base, _fake) = fake_arr::start_sonarr().await;
    let sonarr = SonarrManager::new(client(&base));
    // A Radarr ticket must not be read as Sonarr ids.
    assert!(sonarr
        .import_status(&radarr_ticket(vec![], "acq-1"))
        .await
        .is_err());
}

// ---------------------------------------------------------------------------
// Health
// ---------------------------------------------------------------------------

#[tokio::test]
async fn health_reports_the_server_version() {
    let (base, _fake) = fake_arr::start_sonarr().await;
    let health = ArrHealth::new(client(&base), "Sonarr");

    let status = health.check().await;
    assert!(status.healthy, "{}", status.message);
    assert!(status.message.contains("Sonarr 4.0.0.748"));
}

#[tokio::test]
async fn health_is_unhealthy_with_a_bad_key() {
    let (base, _fake) = fake_arr::start_radarr().await;
    let health = ArrHealth::new(
        Arc::new(ArrClient::new(&base, Secret::new("WRONG")).unwrap()),
        "Radarr",
    );

    let status = health.check().await;
    assert!(!status.healthy);
    assert!(!status.message.contains("WRONG"));
}

// ---------------------------------------------------------------------------
// Error helpers
// ---------------------------------------------------------------------------

#[test]
fn base_url_rejects_credentials_queries_and_fragments() {
    for base in [
        "https://user:pass@example.test/sonarr",
        "https://example.test/sonarr?token=secret",
        "https://example.test/sonarr#fragment",
    ] {
        assert!(ArrClient::new(base, Secret::new("test-key")).is_err());
    }
}

#[test]
fn error_messages_do_not_include_the_key() {
    let client = ArrClient::new("https://host.test/sonarr", Secret::new("SECRET-KEY")).unwrap();
    // The base is reachable here; the key must not be in the base.
    assert_eq!(client.base(), "https://host.test/sonarr");
    let message = errors::auth().message().to_owned();
    assert!(!message.contains("SECRET-KEY"));
}
