//! `/api/searches`: one search is one session (task M3-8, `adr/0005`).
//!
//! - `POST /api/searches` starts a session and answers its id.
//! - `GET /api/searches/{id}` answers the session as it stands, for a reconnect
//!   whose replay is gone.
//! - `DELETE /api/searches/{id}` cancels it: closing the dialog stops the search
//!   on the server (A-M3-6).
//! - `POST /api/searches/{id}/grab` turns one candidate id into an acquisition
//!   (A-M3-5).
//!
//! The results do not travel in the response: the session publishes its events
//! on topic `search:<id>` and the browser reads them over the WebSocket of M1-7.
//! A late subscriber gets the bus's replay of what already happened, which is
//! what makes results arrive per source after a reconnect (B-SRCH-02).
//!
//! A session that no socket subscribed to within [`NO_SUBSCRIBER_GRACE`] is
//! cancelled, so a tab closed before it subscribed does not leave a search
//! running against the sources for its whole deadline. When a socket drops its
//! subscription (or the socket closes), the session is cancelled the same way
//! (A-M3-6).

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
        release::Coverage,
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

/// The fan-out tasks of the running searches, and which topics a socket watches.
///
/// The fan-out is a supervised task, so shutdown stops it; this adds the two
/// other ways it ends: the caller cancels (`DELETE`), or nobody is watching
/// any more.
#[derive(Debug, Default)]
pub struct SearchRuns {
    running: Mutex<HashMap<SearchId, CancellationToken>>,
    /// How many sockets are subscribed to each topic key.
    watching: Mutex<HashMap<String, usize>>,
}

impl SearchRuns {
    /// Remembers a session's cancellation token so it can be stopped.
    pub fn start(&self, id: SearchId, token: CancellationToken) {
        self.lock_running().insert(id, token);
    }

    /// Stops a session's fan-out and forgets it. True when it was running.
    pub fn stop(&self, id: &SearchId) -> bool {
        match self.lock_running().remove(id) {
            Some(token) => {
                token.cancel();
                true
            }
            None => false,
        }
    }

    /// Records that a socket subscribed to `topic`.
    pub fn watch(&self, topic: &str) {
        *self.lock_watching().entry(topic.to_owned()).or_insert(0) += 1;
    }

    /// Records that a socket stopped subscribing to `topic`.
    pub fn unwatch(&self, topic: &str) {
        let mut watching = self.lock_watching();
        if let Some(count) = watching.get_mut(topic) {
            *count = count.saturating_sub(1);
            if *count == 0 {
                watching.remove(topic);
            }
        }
    }

    /// Whether any socket is subscribed to `topic`.
    pub fn is_watched(&self, topic: &str) -> bool {
        self.lock_watching().contains_key(topic)
    }

    fn lock_running(&self) -> std::sync::MutexGuard<'_, HashMap<SearchId, CancellationToken>> {
        self.running.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn lock_watching(&self) -> std::sync::MutexGuard<'_, HashMap<String, usize>> {
        self.watching.lock().unwrap_or_else(PoisonError::into_inner)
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
            let token = CancellationToken::new();
            state.search_runs.start(session.id.clone(), token.clone());
            spawn_fanout(&state, fanout, token);
            spawn_no_subscriber_watch(&state, Arc::clone(&session));
            Ok((
                StatusCode::CREATED,
                Json(session_dto(&session, false, false)),
            ))
        }
        StartOutcome::Resumed(session) => {
            Ok((StatusCode::OK, Json(session_dto(&session, false, true))))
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
    let candidate = searches
        .candidate(&session_id, &candidate_id)
        .ok_or_else(|| {
            ApiError::new(
                ErrorCode::NotFound,
                "There is no such result in this search. Search again.",
            )
        })?;
    let session = searches.session(&session_id);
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
    let (media, target, collection) =
        correlate_grab_metadata(session.as_deref(), &candidate.release.coverage, target_override);
    let identified_media = media.as_ref().ok_or_else(|| {
        ApiError::new(
            ErrorCode::Invalid,
            "Cannot grab without an identified title. Select a title and search again.",
        )
    })?;
    super::acquisitions::ensure_library_title(&state, identified_media).await?;
    let (batch_id, batch_name) = if body.batch_id.is_none() && body.batch_name.is_none() {
        if let Some(ref media_ref) = media {
            let coll_hint = collection
                .as_ref()
                .map(|c| (Some(c.id).filter(|id| *id > 0), c.name.as_deref()));
            flasharr_core::app::acquisition::labels::canonical_title_batch(media_ref, coll_hint)
                .map_or((None, None), |(id, name)| (Some(id), Some(name)))
        } else {
            (None, None)
        }
    } else {
        (body.batch_id.clone(), body.batch_name.clone())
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
    let allowed_indices =
        flasharr_core::domain::release::file_select::select_torrent_file_indices(
            &candidate_paths,
            target.as_ref(),
            &selected_files,
        )
        .ok()
        .flatten();
    let initial_files = candidate
        .files
        .into_iter()
        .enumerate()
        .filter(|(idx, _)| {
            allowed_indices
                .as_ref()
                .is_none_or(|list| list.contains(idx))
        })
        .map(|(_, file)| {
            let path = file.path.trim();
            let name = if path.is_empty() {
                file.name
            } else {
                file.path
            };
            flasharr_core::domain::acquisition::AcquisitionFile {
                name,
                size_bytes: (file.size_bytes > 0).then_some(file.size_bytes),
                placed_path: None,
                tracking: None,
            }
        })
        .collect();
    let request = NewAcquisition {
        locator: candidate.locator,
        origin: Origin::Ui,
        title: Some(candidate.release.name.clone()),
        media,
        target,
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

fn correlate_grab_metadata(
    session: Option<&SearchSession>,
    coverage: &Coverage,
    target_override: Option<Target>,
) -> (Option<MediaRef>, Option<Target>, Option<CollectionRef>) {
    let Some(session) = session else {
        return (None, target_override, None);
    };
    let mut media = session.intent.media.clone();
    let has_ids = media.ids.tmdb.is_some() || media.ids.tvdb.is_some() || media.ids.imdb.is_some();
    if let Some(explicit) = target_override {
        if !has_ids && matches!(explicit, Target::Episode { .. } | Target::Season { .. }) {
            media.kind = MediaKind::Series;
        }
        return (Some(media), Some(explicit), session.intent.collection.clone());
    }
    let target = match (session.intent.target, coverage) {
        // Never widen a single-episode search/grab into a full-season download when
        // the selected candidate comes from a season or multi-season pack; keeping
        // `Target::Episode` lets TorBox and native BitTorrent select only that episode.
        (
            ep @ Target::Episode { .. },
            Coverage::SeasonPack { .. } | Coverage::MultiSeason { .. },
        ) => {
            if !has_ids {
                media.kind = MediaKind::Series;
            }
            ep
        }
        (Target::Season { season }, Coverage::MultiSeason { seasons })
            if seasons.contains(&season) =>
        {
            if !has_ids {
                media.kind = MediaKind::Series;
            }
            Target::Season { season }
        }
        (_, Coverage::Episodes { season, episodes }) => {
            if !has_ids {
                media.kind = MediaKind::Series;
            }
            if episodes.len() == 1 {
                Target::Episode {
                    season: *season,
                    episode: episodes[0],
                }
            } else {
                Target::Season { season: *season }
            }
        }
        (_, Coverage::SeasonPack { season }) => {
            if !has_ids {
                media.kind = MediaKind::Series;
            }
            Target::Season { season: *season }
        }
        (_, Coverage::MultiSeason { seasons }) => {
            if !has_ids {
                media.kind = MediaKind::Series;
            }
            seasons
                .first()
                .copied()
                .map_or(session.intent.target, |season| Target::Season { season })
        }
        (_, Coverage::Movie | Coverage::Unknown) => session.intent.target,
    };
    (Some(media), Some(target), session.intent.collection.clone())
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
fn spawn_fanout(state: &AppState, fanout: FanoutFuture, cancel: CancellationToken) {
    state.tasks.spawn("search", move |shutdown| async move {
        tokio::select! {
            () = cancel.cancelled() => {}
            () = shutdown.cancelled() => {}
            _ = fanout.run() => {}
        }
        Ok(())
    });
}

/// Cancels a session nobody subscribed to within the grace period.
fn spawn_no_subscriber_watch(state: &AppState, session: Arc<SearchSession>) {
    let runs = Arc::clone(&state.search_runs);
    let service = state.searches.clone();
    let topic = search_topic(&session.id).key();
    state
        .tasks
        .spawn("search-grace", move |shutdown| async move {
            tokio::select! {
                () = shutdown.cancelled() => return Ok(()),
                () = tokio::time::sleep(NO_SUBSCRIBER_GRACE) => {}
            }
            // A finished search is not cancelled: its retention is what lets a
            // grab resolve a candidate the user is still looking at.
            if session.is_finished() || runs.is_watched(&topic) {
                return Ok(());
            }
            tracing::debug!(search = %session.id, "no subscriber; cancelling the search");
            runs.stop(&session.id);
            if let Some(service) = service {
                service.cancel(&session.id);
            }
            Ok(())
        });
}

// Integration tests are in `backend/crates/server/tests/search_api.rs`.

#[cfg(test)]
mod tests {
    use super::*;
    use flasharr_core::{
        app::search::intent::SearchIntent,
        domain::media::{ExternalIds, MediaKind, MediaRef, Target},
    };

    fn series_session(target: Target) -> SearchSession {
        SearchSession::with_default_retention(
            SearchId::new("search-test").unwrap(),
            SearchIntent::from_media(
                MediaRef {
                    kind: MediaKind::Series,
                    ids: ExternalIds {
                        tmdb: Some(12345),
                        tvdb: None,
                        imdb: None,
                    },
                    title: "The Penguins of Madagascar".into(),
                    year: Some(2008),
                },
                target,
                Vec::new(),
            ),
        )
    }

    #[test]
    fn episode_grab_from_season_pack_keeps_episode_target() {
        let session = series_session(Target::Episode {
            season: 1,
            episode: 1,
        });
        let (_, target, _) =
            correlate_grab_metadata(Some(&session), &Coverage::SeasonPack { season: 1 }, None);
        assert_eq!(
            target,
            Some(Target::Episode {
                season: 1,
                episode: 1
            })
        );

        let (_, target_multi, _) = correlate_grab_metadata(
            Some(&session),
            &Coverage::MultiSeason {
                seasons: vec![1, 2, 3],
            },
            None,
        );
        assert_eq!(
            target_multi,
            Some(Target::Episode {
                season: 1,
                episode: 1
            })
        );
    }

    #[test]
    fn season_grab_from_multi_season_keeps_requested_season() {
        let session = series_session(Target::Season { season: 2 });
        let (_, target, _) = correlate_grab_metadata(
            Some(&session),
            &Coverage::MultiSeason {
                seasons: vec![1, 2, 3],
            },
            None,
        );
        assert_eq!(target, Some(Target::Season { season: 2 }));
    }

    #[test]
    fn explicit_target_override_keeps_single_episode_from_season_pack() {
        let session = series_session(Target::Season { season: 1 });
        let (_, target, _) = correlate_grab_metadata(
            Some(&session),
            &Coverage::SeasonPack { season: 1 },
            Some(Target::Episode {
                season: 1,
                episode: 5,
            }),
        );
        assert_eq!(
            target,
            Some(Target::Episode {
                season: 1,
                episode: 5
            })
        );
    }
}
