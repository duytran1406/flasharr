//! `/api/searches`: one search is one session (task M3-8, `adr/0005`).
//!
//! - `POST /api/searches` starts a session and answers its id.
//! - `GET /api/searches/{id}` answers the session as it stands, for a reconnect
//!   whose replay is gone.
//! - `DELETE /api/searches/{id}` explicitly cancels the search (A-M3-6).
//! - `POST /api/searches/{id}/grab` turns one candidate id into an acquisition
//!   (A-M3-5).
//!
//! The results do not travel in the response: the session publishes its events
//! on topic `search:<id>` and the browser reads them over the WebSocket of M1-7.
//! A late subscriber gets the bus's replay of what already happened, which is
//! what makes results arrive per source after a reconnect (B-SRCH-02).
//!
//! Abandon searches nobody claimed within [`NO_SUBSCRIBER_GRACE`]. Once a
//! browser subscribes or resumes, a page reload must not discard the results.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex, PoisonError},
    time::Duration,
};

use axum::{extract::State, http::StatusCode, Json};
use flasharr_core::{
    app::acquisition::{CreateOutcome, NewAcquisition},
    app::search::{intent::SearchRequest, FanoutFuture, SearchSession, SourceState, StartOutcome},
    domain::{
        acquisition::Origin,
        event::Topic,
        ids::{CandidateId, SearchId, SourceId},
        media::{MediaKind, MediaRef, Target},
        release::{explicit_season_in_path, select_torrent_file_indices, Coverage},
    },
    ports::metadata::CollectionRef,
};
use tokio_util::sync::CancellationToken;

use crate::http::{
    dto::searches::{
        GrabPathDto, GrabRequest, GrabResponse, MediaKindDto, MediaRefDto, SearchLifecycleDto,
        SearchSessionDto, SearchSourceLifecycleDto, SearchSourceStatusDto, SearchStatusDto,
        StartSearchRequest,
    },
    error::{ApiError, ErrorCode},
    extract::{ApiJson, ApiPath},
    state::AppState,
};

/// How long a new session may go without a subscriber before it is cancelled.
///
/// Long enough for the browser to receive the session id, reuse or open the
/// socket and send `subscribe` — a cold page load takes a few hundred
/// milliseconds. Short enough that a tab closed in that window does not keep a
/// search running against the sources until its deadline.
pub const NO_SUBSCRIBER_GRACE: Duration = Duration::from_secs(10);

/// Only running searches need cancellation tokens. A subscription is sticky:
/// dropping a socket on reload does not undo the initial acknowledgement.
#[derive(Debug, Default)]
pub struct SearchRuns {
    running: Mutex<HashMap<String, SearchRun>>,
}

#[derive(Debug)]
struct SearchRun {
    cancel: CancellationToken,
    claimed: bool,
}

impl SearchRuns {
    fn stop(&self, id: &SearchId) {
        if let Some(run) = self.lock_running().remove(&search_topic(id).key()) {
            run.cancel.cancel();
        }
    }

    pub(crate) fn watch(&self, topic: &str) {
        if let Some(run) = self.lock_running().get_mut(topic) {
            run.claimed = true;
        }
    }

    fn lock_running(&self) -> std::sync::MutexGuard<'_, HashMap<String, SearchRun>> {
        self.running.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Starts a search session, resumes an in-flight match, or returns a warm-cached hit.
pub async fn start(
    State(state): State<AppState>,
    ApiJson(body): ApiJson<StartSearchRequest>,
) -> Result<(StatusCode, Json<SearchSessionDto>), ApiError> {
    let service = state.searches()?;
    let request = request_of(&body)?;
    match service
        .start_or_resume(request, body.force_refresh.unwrap_or(false))
        .await?
    {
        StartOutcome::Started {
            session,
            fanout,
            evicted,
        } => {
            for old_id in evicted {
                state.search_runs.stop(&old_id);
            }
            spawn_fanout(&state, session.id.clone(), fanout);
            Ok((
                StatusCode::CREATED,
                Json(session_dto(&session, false, false)),
            ))
        }
        StartOutcome::Resumed(session) => {
            let dto = session_dto(&session, false, true);
            state.search_runs.watch(&dto.topic);
            Ok((StatusCode::OK, Json(dto)))
        }
        StartOutcome::Cached(session) => {
            Ok((StatusCode::OK, Json(session_dto(&session, true, false))))
        }
    }
}

/// The session as it stands.
pub async fn status(
    State(state): State<AppState>,
    ApiPath(id): ApiPath<String>,
) -> Result<Json<SearchStatusDto>, ApiError> {
    let service = state.searches()?;
    let id = session_id_of(&id)?;
    let session = service.session(&id).ok_or_else(unknown_session)?;
    Ok(Json(status_dto(&session)))
}

/// Cancels a session: the fan-out stops and the sources are released (A-M3-6).
pub async fn cancel(
    State(state): State<AppState>,
    ApiPath(id): ApiPath<String>,
) -> Result<StatusCode, ApiError> {
    let service = state.searches()?;
    let id = session_id_of(&id)?;
    if service.session(&id).is_none() {
        return Err(unknown_session());
    }
    state.search_runs.stop(&id);
    service.cancel(&id);
    Ok(StatusCode::NO_CONTENT)
}

/// Turns a candidate of this session into an acquisition (A-M3-5).
///
/// The browser sends the candidate id it was given; the locator never left the
/// server (spec rule 4.6), so no request here can carry a provider key.
pub async fn grab(
    State(state): State<AppState>,
    ApiPath(id): ApiPath<String>,
    ApiJson(body): ApiJson<GrabRequest>,
) -> Result<(StatusCode, Json<GrabResponse>), ApiError> {
    let searches = state.searches()?;
    let session_id = session_id_of(&id)?;
    let candidate_id = CandidateId::new(body.candidate.trim()).map_err(ApiError::from)?;
    // An unknown candidate, an ended session, and a candidate of another
    // session are all 404: the id is only valid inside its own session.
    let session = searches.session(&session_id).ok_or_else(unknown_session)?;
    let candidate = session.candidate(&candidate_id).ok_or_else(|| {
        ApiError::new(
            ErrorCode::NotFound,
            "There is no such result in this search. Search again.",
        )
    })?;
    // The acquisition service is needed only for a candidate that exists, so
    // an unknown candidate answers 404 without a build error about it.
    let acquisitions = state.acquisitions()?;
    let cache_hint = match body.path {
        // User explicitly chose the torrent client: no debrid step.
        Some(GrabPathDto::TorrentClient) => None,
        // Cached is also the default when the checker reported a hit.
        Some(GrabPathDto::Cached) | None => match candidate.cache {
            flasharr_core::domain::release::CacheState::Cached { provider } => Some(provider),
            _ => None,
        },
    };
    let target_override = body
        .target
        .as_ref()
        .map(Target::try_from)
        .transpose()
        .map_err(|message| field_error("target", &message))?;
    let target = grab_target(
        session.intent.target,
        &candidate.release.coverage,
        target_override,
    )?;
    let media = session.intent.media.clone();
    let (batch_id, batch_name) = if body.batch_id.is_none() && body.batch_name.is_none() {
        let coll_hint = session
            .intent
            .collection
            .as_ref()
            .map(|c| (Some(c.id).filter(|id| *id > 0), c.name.as_deref()));
        flasharr_core::app::acquisition::labels::canonical_title_batch(&media, coll_hint)
            .map_or((None, None), |(id, name)| (Some(id), Some(name)))
    } else {
        (body.batch_id, body.batch_name)
    };
    let selected_files = body.selected_files.unwrap_or_default();
    let candidate_paths: Vec<String> = candidate
        .files
        .iter()
        .map(|file| {
            let path = file.path.trim();
            if path.is_empty() {
                file.name.clone()
            } else {
                file.path.clone()
            }
        })
        .collect();
    let allowed_indices = if candidate_paths.is_empty() {
        None // Magnet metadata may not be available until the client starts.
    } else {
        select_torrent_file_indices(&candidate_paths, Some(&target), &selected_files)
            .map_err(|message| field_error("selected_files", &message))?
    };
    if let Target::Season { season } | Target::Episode { season, .. } = target {
        let wrong_season =
            |path: &String| explicit_season_in_path(path).is_some_and(|s| s != season);
        if selected_files.iter().any(wrong_season)
            || allowed_indices.iter().flatten().any(|&i| {
                candidate.files[i].season.is_some_and(|s| s != season)
                    || wrong_season(&candidate_paths[i])
            })
        {
            return Err(field_error(
                "selected_files",
                "The selected files belong to a different season.",
            ));
        }
    }
    super::acquisitions::ensure_library_title(&state, &media).await?;
    let initial_files = candidate
        .files
        .into_iter()
        .zip(candidate_paths)
        .enumerate()
        .filter(|(idx, _)| {
            allowed_indices
                .as_ref()
                .is_none_or(|list| list.contains(idx))
        })
        .map(
            |(_, (file, name))| flasharr_core::domain::acquisition::AcquisitionFile {
                name,
                size_bytes: (file.size_bytes > 0).then_some(file.size_bytes),
                placed_path: None,
                tracking: None,
            },
        )
        .collect();
    let request = NewAcquisition {
        locator: candidate.locator,
        origin: Origin::Ui,
        title: Some(candidate.release.name.clone()),
        media: Some(media),
        target: Some(target),
        cache_hint,
        batch_id,
        batch_name,
        initial_files,
        selected_files,
    };
    let (acquisition, duplicate) = match acquisitions.create(request).await? {
        CreateOutcome::Created(created) => (*created, false),
        CreateOutcome::Duplicate(existing) => (*existing, true),
    };
    let status = if duplicate {
        StatusCode::OK
    } else {
        StatusCode::CREATED
    };
    let registry = state.config.as_ref().map(|cfg| cfg.registry.as_ref());
    Ok((
        status,
        Json(GrabResponse {
            acquisition: crate::http::dto::acquisitions::AcquisitionDto::from_with_registry(
                &acquisition,
                registry,
            ),
            duplicate,
        }),
    ))
}

/// The validated request, or 422 naming the field that was wrong.
fn request_of(body: &StartSearchRequest) -> Result<SearchRequest, ApiError> {
    let media =
        MediaRef::try_from(&body.media).map_err(|message| field_error("media.title", &message))?;
    let target =
        Target::try_from(&body.target).map_err(|message| field_error("target", &message))?;
    let collection_name = body
        .media
        .collection_name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);
    let collection_id = body.media.collection_id.filter(|id| *id > 0);
    let collection = if collection_id.is_some() || collection_name.is_some() {
        Some(CollectionRef {
            id: collection_id.unwrap_or(0),
            name: collection_name,
            poster: None,
            backdrop: None,
        })
    } else {
        None
    };
    Ok(SearchRequest {
        media,
        target,
        collection,
    })
}

/// A season search can be narrowed to one episode, never redirected to another season.
fn grab_target(
    search: Target,
    coverage: &Coverage,
    requested: Option<Target>,
) -> Result<Target, ApiError> {
    let target = match (requested, search, coverage) {
        (Some(target), _, _) => target,
        (None, Target::Season { season }, Coverage::Episodes { episodes, .. })
            if episodes.len() == 1 =>
        {
            Target::Episode {
                season,
                episode: episodes[0],
            }
        }
        _ => search,
    };
    let in_scope = match (search, target) {
        (
            Target::Season { season },
            Target::Episode {
                season: selected, ..
            },
        ) => season == selected,
        _ => search == target,
    };
    let covered = match (target, coverage) {
        (_, Coverage::Unknown) | (Target::Movie, Coverage::Movie) => true,
        (
            Target::Episode { season, episode },
            Coverage::Episodes {
                season: found,
                episodes,
            },
        ) => season == *found && episodes.contains(&episode),
        (
            Target::Episode { season, .. } | Target::Season { season },
            Coverage::MultiSeason { seasons },
        ) => seasons.contains(&season),
        (Target::Season { season }, Coverage::Episodes { season: found, .. })
        | (
            Target::Episode { season, .. } | Target::Season { season },
            Coverage::SeasonPack { season: found },
        ) => season == *found,
        _ => false,
    };
    if !in_scope || !covered {
        return Err(field_error(
            "target",
            "The requested target does not match this search or release.",
        ));
    }
    Ok(target)
}

fn field_error(field: &str, message: &str) -> ApiError {
    ApiError::new(ErrorCode::Invalid, message.to_owned())
        .with_details(serde_json::json!({ "fields": [{ "field": field, "message": message }] }))
}

fn session_id_of(raw: &str) -> Result<SearchId, ApiError> {
    SearchId::new(raw.trim()).map_err(ApiError::from)
}

fn unknown_session() -> ApiError {
    ApiError::new(ErrorCode::NotFound, "That search has ended. Search again.")
}

fn session_dto(session: &SearchSession, cached: bool, resumed: bool) -> SearchSessionDto {
    SearchSessionDto {
        id: session.id.to_string(),
        topic: search_topic(&session.id).key(),
        media: media_dto(&session.intent.media, session.intent.collection.as_ref()),
        target: (&session.intent.target).into(),
        cached,
        resumed,
        cached_age_secs: if cached {
            session.finished_elapsed_secs()
        } else {
            None
        },
    }
}

fn search_topic(id: &SearchId) -> Topic {
    Topic::Search { search: id.clone() }
}

fn media_dto(media: &MediaRef, collection: Option<&CollectionRef>) -> MediaRefDto {
    MediaRefDto {
        kind: match media.kind {
            MediaKind::Movie => MediaKindDto::Movie,
            MediaKind::Series => MediaKindDto::Series,
        },
        tmdb: media.ids.tmdb,
        tvdb: media.ids.tvdb,
        imdb: media.ids.imdb.clone(),
        title: media.title.clone(),
        year: media.year,
        collection_id: collection.and_then(|c| (c.id > 0).then_some(c.id)),
        collection_name: collection.and_then(|c| c.name.clone()),
    }
}

fn status_dto(session: &SearchSession) -> SearchStatusDto {
    SearchStatusDto {
        id: session.id.to_string(),
        state: if session.is_finished() {
            SearchLifecycleDto::Finished
        } else {
            SearchLifecycleDto::Running
        },
        rows: session
            .all_groups()
            .iter()
            .filter_map(|group| group.to_row())
            .map(|row| (&row).into())
            .collect(),
        sources: session
            .source_states()
            .into_iter()
            .map(|(source, state)| source_status_dto(&source, &state))
            .collect(),
    }
}

fn source_status_dto(source: &SourceId, state: &SourceState) -> SearchSourceStatusDto {
    let (lifecycle, count, message) = match state {
        SourceState::Searching => (SearchSourceLifecycleDto::Searching, None, None),
        SourceState::Done { count } => (SearchSourceLifecycleDto::Done, Some(*count), None),
        SourceState::TimedOut => (SearchSourceLifecycleDto::TimedOut, None, None),
        SourceState::Failed { message } => (
            SearchSourceLifecycleDto::Failed,
            None,
            Some(message.clone()),
        ),
    };
    SearchSourceStatusDto {
        source: source.to_string(),
        state: lifecycle,
        count,
        message,
    }
}

/// Runs the fan-out on the task supervisor, so shutdown stops it.
///
/// Dropping the fan-out future aborts the outstanding source calls, so a
/// cancelled session really stops asking the sources rather than running to
/// its deadline in the background.
fn spawn_fanout(state: &AppState, id: SearchId, fanout: FanoutFuture) {
    let runs = Arc::clone(&state.search_runs);
    let service = state.searches.clone();
    let topic = search_topic(&id).key();
    let cancel = CancellationToken::new();
    runs.lock_running().insert(
        topic.clone(),
        SearchRun {
            cancel: cancel.clone(),
            claimed: false,
        },
    );
    state.tasks.spawn("search", move |shutdown| async move {
        let work = fanout.run();
        tokio::pin!(work);
        let mut check_subscriber = true;
        loop {
            tokio::select! {
                () = cancel.cancelled() => break,
                () = shutdown.cancelled() => break,
                _ = &mut work => break,
                () = tokio::time::sleep(NO_SUBSCRIBER_GRACE), if check_subscriber => {
                    check_subscriber = false;
                    if runs.lock_running().get(&topic).is_some_and(|run| !run.claimed) {
                        if let Some(service) = service {
                            service.cancel(&id);
                        }
                        break;
                    }
                }
            }
        }
        runs.lock_running().remove(&topic);
        Ok(())
    });
}

// Integration tests are in `backend/crates/server/tests/search_api.rs`.

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn episode_grab_from_season_pack_keeps_episode_target() {
        let episode = Target::Episode {
            season: 3,
            episode: 5,
        };
        for coverage in [
            Coverage::SeasonPack { season: 3 },
            Coverage::MultiSeason {
                seasons: vec![1, 2, 3],
            },
            Coverage::Episodes {
                season: 3,
                episodes: vec![1, 5],
            },
        ] {
            assert_eq!(grab_target(episode, &coverage, None), Ok(episode));
            assert_eq!(
                grab_target(Target::Season { season: 3 }, &coverage, Some(episode)),
                Ok(episode)
            );
        }
    }

    #[test]
    fn season_grab_keeps_requested_season_instead_of_the_lead_episode() {
        let season = Target::Season { season: 3 };
        let merged = Coverage::Episodes {
            season: 3,
            episodes: (1..=12).collect(),
        };
        assert_eq!(grab_target(season, &merged, None), Ok(season));
        let pack = Coverage::MultiSeason {
            seasons: vec![1, 2, 3],
        };
        assert_eq!(grab_target(season, &pack, None), Ok(season));
        let lead = Coverage::Episodes {
            season: 3,
            episodes: vec![1],
        };
        assert_eq!(grab_target(season, &lead, Some(season)), Ok(season));
        let episode = Target::Episode {
            season: 3,
            episode: 7,
        };
        assert!(grab_target(season, &lead, Some(episode)).is_err());
        assert!(grab_target(episode, &merged, Some(season)).is_err());
        assert!(grab_target(season, &pack, Some(Target::Season { season: 1 })).is_err());
        assert!(grab_target(season, &Coverage::SeasonPack { season: 1 }, None).is_err());
    }
}
