//! Shared profile loading, blocklist construction, season-pack validation,
//! delay-hold serialization, and grab/history persistence helpers.

use serde::{Deserialize, Serialize};

use crate::{
    app::embedded_arr::{
        importer::parse_episode_numbers,
        profiles::{
            pick_best_candidate_with_runtime, Blocklist, CandidateVerdict, InstalledFile,
            ProfileRules, QualityRung, SourceTier,
        },
        store_port::{
            CatalogEpisode, CatalogFile, CatalogHistoryEntry, CatalogMovie, CatalogQualityProfile,
            CatalogSeries, EmbeddedCatalogStore, HistoryEventType, WantedJob, WantedState,
        },
    },
    domain::{
        ids::{AcquisitionId, ProviderId, SourceId},
        locator::Locator,
        media::{ExternalIds, MediaKind, MediaRef, Target},
        release::{smart_parse, CacheState, ReleaseCandidate},
        CoreError,
    },
    ports::LibraryKind,
};

use super::{
    ports::{AutomatedCandidate, AutomatedGrabRequest},
    EmbeddedArrScheduler,
};

/// In-memory metadata remembered for every automated grab so zero-poll `EventBus`
/// failover knows exact `dedupe_key`, `info_hash`, and covered `WantedJob` keys.
#[derive(Debug, Clone)]
pub(super) struct TrackedGrab {
    pub kind: LibraryKind,
    pub movie_id: Option<i64>,
    pub series_id: Option<i64>,
    pub season_number: Option<u32>,
    pub episode_number: Option<u32>,
    pub target_keys: Vec<String>,
    pub release_title: String,
    pub quality_name: String,
    pub total_score: i32,
    pub source_id: String,
    pub dedupe_key: String,
    pub info_hash: Option<String>,
}

/// JSON payload persisted in `wanted_jobs.held_candidate_json` while a delay profile holds a grab.
///
/// Includes top-level `title` so `EmbeddedLibraryManager::queue` renders the held release name.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct HeldCandidatePayload {
    pub title: String,
    pub is_series: bool,
    pub movie_id: Option<i64>,
    pub series_id: Option<i64>,
    pub season_number: Option<u32>,
    pub episode_number: Option<u32>,
    pub target_keys: Vec<String>,
    pub media: MediaRef,
    pub target: Target,
    pub locator: Locator,
    pub source_id: String,
    pub source_tier: SourceTier,
    pub cache_hint: Option<String>,
    pub quality_name: String,
    pub total_score: i64,
    pub info_hash: Option<String>,
}

impl HeldCandidatePayload {
    pub fn library_kind(&self) -> LibraryKind {
        if self.is_series {
            LibraryKind::Sonarr
        } else {
            LibraryKind::Radarr
        }
    }
}

/// Outcome of judging and acting on candidates for one wanted target.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum TargetDecision {
    Grabbed(AcquisitionId),
    Held,
    NoMatch,
}

/// Parameters describing one wanted movie, season-pack, or episode target being judged.
pub(super) struct JudgeTargetCtx<'a> {
    pub kind: LibraryKind,
    pub movie_id: Option<i64>,
    pub series_id: Option<i64>,
    pub season_number: Option<u32>,
    pub episode_number: Option<u32>,
    pub media: MediaRef,
    pub target: Target,
    pub profile: &'a ProfileRules,
    pub blocklist: &'a Blocklist,
    pub current_installed: Option<InstalledFile>,
    pub runtime_minutes: Option<u32>,
}

pub(super) fn movie_media_and_aliases(movie: &CatalogMovie) -> (MediaRef, Vec<String>) {
    let media = MediaRef {
        kind: MediaKind::Movie,
        ids: ExternalIds {
            tmdb: (movie.tmdb_id > 0).then_some(movie.tmdb_id),
            tvdb: None,
            imdb: movie.imdb_id.clone(),
        },
        title: movie.title.clone(),
        year: movie.year,
    };
    let mut aliases = movie.aliases.clone();
    if let Some(orig) = movie
        .original_title
        .as_ref()
        .filter(|s| !s.trim().is_empty())
    {
        if !aliases.iter().any(|a| a.eq_ignore_ascii_case(orig)) {
            aliases.push(orig.clone());
        }
    }
    (media, aliases)
}

pub(super) fn series_media_and_aliases(series: &CatalogSeries) -> (MediaRef, Vec<String>) {
    let media = MediaRef {
        kind: MediaKind::Series,
        ids: ExternalIds {
            tmdb: series.tmdb_id,
            tvdb: (series.tvdb_id > 0).then_some(series.tvdb_id),
            imdb: series.imdb_id.clone(),
        },
        title: series.title.clone(),
        year: series.year,
    };
    let mut aliases = series.aliases.clone();
    if let Some(orig) = series
        .original_title
        .as_ref()
        .filter(|s| !s.trim().is_empty())
    {
        if !aliases.iter().any(|a| a.eq_ignore_ascii_case(orig)) {
            aliases.push(orig.clone());
        }
    }
    (media, aliases)
}

/// Loads [`ProfileRules`] for `quality_profile_id` and overlays `delay_profile_id` hold seconds.
pub(super) async fn load_profile_rules(
    store: &dyn EmbeddedCatalogStore,
    kind: LibraryKind,
    quality_profile_id: i64,
    delay_profile_id: Option<i64>,
) -> Result<ProfileRules, CoreError> {
    let catalog_qp = resolve_catalog_profile(store, kind, quality_profile_id).await?;
    let mut rules = profile_rules_from_catalog(&catalog_qp);

    if let Some(dp_id) = delay_profile_id {
        let delays = store.list_delay_profiles().await?;
        if let Some(dp) = delays.into_iter().find(|d| d.id == dp_id) {
            if dp.delay_seconds > 0 && !dp.preferred_protocol.eq_ignore_ascii_case("torrent") {
                rules.torrent_hold_seconds = rules.torrent_hold_seconds.max(dp.delay_seconds);
            }
        }
    }
    Ok(rules)
}

/// Builds [`ProfileRules`] from a persisted [`CatalogQualityProfile`] row.
pub(crate) fn profile_rules_from_catalog(catalog_qp: &CatalogQualityProfile) -> ProfileRules {
    let mut rules = parse_or_preset_rules(catalog_qp);
    rules.name.clone_from(&catalog_qp.name);
    rules.upgrade_allowed = catalog_qp.upgrade_allowed;

    let parsed_items: Vec<QualityRung> = catalog_qp
        .items
        .iter()
        .filter_map(|item| QualityRung::parse_flexible(item))
        .collect();
    if !parsed_items.is_empty() {
        rules.allowed_qualities = parsed_items;
    }
    if let Some(cutoff) = QualityRung::parse_flexible(&catalog_qp.cutoff_quality) {
        rules.cutoff_quality = cutoff;
    }
    rules
}

async fn resolve_catalog_profile(
    store: &dyn EmbeddedCatalogStore,
    kind: LibraryKind,
    profile_id: i64,
) -> Result<CatalogQualityProfile, CoreError> {
    if let Some(found) = store.get_quality_profile(profile_id).await? {
        return Ok(found);
    }
    let list = store.list_quality_profiles(kind).await?;
    if let Some(def) = list.iter().find(|p| p.is_default).or_else(|| list.first()) {
        return Ok(def.clone());
    }
    Ok(CatalogQualityProfile {
        id: profile_id,
        name: "Standard 1080p".to_owned(),
        cutoff_quality: "WEB-DL-1080p".to_owned(),
        upgrade_allowed: true,
        items: vec!["WEB-DL-1080p".to_owned()],
        rules_json: "{}".to_owned(),
        ..CatalogQualityProfile::default()
    })
}

fn parse_or_preset_rules(qp: &CatalogQualityProfile) -> ProfileRules {
    let trimmed = qp.rules_json.trim();
    if trimmed.is_empty() || trimmed == "{}" {
        return ProfileRules::preset_by_name(&qp.name).unwrap_or_default();
    }
    ProfileRules::from_rules_json(trimmed)
        .or_else(|_| ProfileRules::preset_by_name(&qp.name).ok_or(()))
        .unwrap_or_default()
}

/// Builds an in-memory [`Blocklist`] from all active (non-expired) rows in `store`.
pub(super) async fn load_active_blocklist(
    store: &dyn EmbeddedCatalogStore,
    kind: LibraryKind,
    now_ms: i64,
) -> Result<Blocklist, CoreError> {
    let rows = store.list_blocklist(kind).await?;
    let mut bl = Blocklist::new();
    for entry in rows {
        if entry.expires_at.is_some_and(|exp| exp <= now_ms) {
            continue;
        }
        bl.insert_dedupe_key(entry.dedupe_key);
        if let Some(hash) = entry.info_hash {
            bl.insert_info_hash(hash);
        }
    }
    Ok(bl)
}

pub(super) async fn load_installed_movie_file(
    store: &dyn EmbeddedCatalogStore,
    movie: &CatalogMovie,
    profile: &ProfileRules,
) -> Result<Option<InstalledFile>, CoreError> {
    if !movie.has_file {
        return Ok(None);
    }
    let files = store.list_files_for_movie(movie.id).await?;
    Ok(files
        .first()
        .and_then(|f| catalog_file_to_installed(f, profile)))
}

pub(super) fn find_installed_episode_file(
    ep: &CatalogEpisode,
    series_files: &[CatalogFile],
    profile: &ProfileRules,
) -> Option<InstalledFile> {
    if !ep.has_file {
        return None;
    }
    let file = ep
        .file_id
        .and_then(|fid| series_files.iter().find(|f| f.id == fid))?;
    catalog_file_to_installed(file, profile)
}

fn catalog_file_to_installed(file: &CatalogFile, profile: &ProfileRules) -> Option<InstalledFile> {
    let quality = QualityRung::parse_flexible(&file.quality_name).or_else(|| {
        file.original_release
            .as_deref()
            .and_then(|r| InstalledFile::from_release_name(r, profile).map(|i| i.quality))
    })?;
    let hint_cf = file
        .original_release
        .as_deref()
        .map_or(0, |r| profile.score_release_name(r));
    let custom_format_score = file.custom_format_score.max(hint_cf);
    Some(InstalledFile::new(quality, custom_format_score))
}

/// True when `candidate` is a genuine season pack (or multi-episode pack covering
/// `>= min_episodes`) for `season`, rather than a single-episode release.
pub(super) fn is_valid_season_pack(
    candidate: &ReleaseCandidate,
    season: u32,
    min_episodes: usize,
) -> bool {
    let name = &candidate.release.name;
    let parsed = smart_parse(name);
    if parsed.season == Some(season) && parsed.episode.is_none() {
        return match parse_episode_numbers(name, None) {
            Some((s, eps)) => s == season && eps.len() >= min_episodes,
            None => true,
        };
    }
    if let Some((s, eps)) = parse_episode_numbers(name, None) {
        return s == season && eps.len() >= min_episodes;
    }
    false
}

impl EmbeddedArrScheduler {
    /// Judges `candidates` for `ctx` and either submits a grab, holds for delay, or leaves unmatched.
    pub(super) async fn judge_and_apply_target(
        &self,
        ctx: &JudgeTargetCtx<'_>,
        jobs: &[WantedJob],
        candidates: &[AutomatedCandidate],
        now_ms: i64,
    ) -> Result<TargetDecision, CoreError> {
        if candidates.is_empty() || jobs.is_empty() {
            return Ok(TargetDecision::NoMatch);
        }
        let release_cands: Vec<ReleaseCandidate> =
            candidates.iter().map(|c| c.candidate.clone()).collect();
        let selection = pick_best_candidate_with_runtime(
            &release_cands,
            ctx.current_installed.as_ref(),
            ctx.profile,
            ctx.blocklist,
            ctx.runtime_minutes,
        );
        let Some(winner) = selection.winner else {
            return Ok(TargetDecision::NoMatch);
        };
        match winner.verdict {
            CandidateVerdict::Chosen {
                quality,
                source_tier,
                total_score,
                ..
            } => {
                self.apply_chosen_candidate(
                    ctx,
                    jobs,
                    winner.candidate,
                    quality,
                    source_tier,
                    total_score,
                    now_ms,
                )
                .await
            }
            CandidateVerdict::Held {
                quality,
                source_tier,
                total_score,
                hold_seconds,
                ..
            } => {
                self.apply_held_candidate(
                    ctx,
                    jobs,
                    winner.candidate,
                    quality,
                    source_tier,
                    total_score,
                    hold_seconds,
                    now_ms,
                )
                .await
            }
            CandidateVerdict::Rejected { .. } => Ok(TargetDecision::NoMatch),
        }
    }

    #[allow(clippy::too_many_arguments)]
    async fn apply_chosen_candidate(
        &self,
        ctx: &JudgeTargetCtx<'_>,
        jobs: &[WantedJob],
        cand: &ReleaseCandidate,
        quality: QualityRung,
        source_tier: SourceTier,
        total_score: i64,
        now_ms: i64,
    ) -> Result<TargetDecision, CoreError> {
        // If already Held with a higher-or-equal score candidate, do not churn.
        if jobs.iter().all(|j| j.state == WantedState::Held)
            && existing_hold_beats(jobs, total_score)
        {
            return Ok(TargetDecision::NoMatch);
        }
        let Some(submitter) = &self.grab_submitter else {
            return Ok(TargetDecision::NoMatch);
        };
        let cache_hint = match &cand.cache {
            CacheState::Cached { provider } => Some(provider.clone()),
            _ => None,
        };
        let req = AutomatedGrabRequest {
            kind: ctx.kind,
            release_title: cand.release.name.clone(),
            locator: cand.locator.clone(),
            media: ctx.media.clone(),
            target: ctx.target,
            source_id: cand.source.clone(),
            source_tier,
            cache_hint,
            quality_name: quality.as_str().to_owned(),
            total_score,
        };
        let acq_id = submitter.submit_grab(&req).await?;
        let info_hash = cand
            .info_hash
            .as_ref()
            .or_else(|| cand.locator.info_hash())
            .map(|h| h.as_str().to_owned());
        self.persist_grab_outcome(ctx, jobs, &req, info_hash, &acq_id, now_ms)
            .await?;
        Ok(TargetDecision::Grabbed(acq_id))
    }

    async fn persist_grab_outcome(
        &self,
        ctx: &JudgeTargetCtx<'_>,
        jobs: &[WantedJob],
        req: &AutomatedGrabRequest,
        info_hash: Option<String>,
        acq_id: &AcquisitionId,
        now_ms: i64,
    ) -> Result<(), CoreError> {
        let mut target_keys = Vec::with_capacity(jobs.len());
        for job in jobs {
            target_keys.push(job.target_key.clone());
            let mut updated = job.clone();
            updated.state = WantedState::Grabbed;
            updated.active_acq_id = Some(acq_id.as_str().to_owned());
            updated.held_candidate_json = None;
            updated.hold_until_ms = None;
            updated.last_error = None;
            self.store.upsert_wanted_job(&updated, now_ms).await?;
        }
        let dedupe_key = req.locator.dedupe_key();
        let score_i32 = i32::try_from(req.total_score).unwrap_or(i32::MAX);
        self.store
            .append_history(
                &CatalogHistoryEntry {
                    id: 0,
                    kind: ctx.kind,
                    movie_id: ctx.movie_id,
                    series_id: ctx.series_id,
                    season_number: ctx.season_number,
                    episode_number: ctx.episode_number,
                    event_type: HistoryEventType::Grabbed,
                    release_title: req.release_title.clone(),
                    quality_name: Some(req.quality_name.clone()),
                    score: Some(score_i32),
                    source_id: Some(req.source_id.as_str().to_owned()),
                    dedupe_key: Some(dedupe_key.clone()),
                    info_hash: info_hash.clone(),
                    acquisition_id: Some(acq_id.as_str().to_owned()),
                    file_path: None,
                    message: Some(format!("Automated grab via {}", req.source_tier)),
                    created_at: now_ms,
                },
                now_ms,
            )
            .await?;
        self.record_tracked_grab(
            acq_id.as_str(),
            TrackedGrab {
                kind: ctx.kind,
                movie_id: ctx.movie_id,
                series_id: ctx.series_id,
                season_number: ctx.season_number,
                episode_number: ctx.episode_number,
                target_keys,
                release_title: req.release_title.clone(),
                quality_name: req.quality_name.clone(),
                total_score: score_i32,
                source_id: req.source_id.as_str().to_owned(),
                dedupe_key,
                info_hash,
            },
        );
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    async fn apply_held_candidate(
        &self,
        ctx: &JudgeTargetCtx<'_>,
        jobs: &[WantedJob],
        cand: &ReleaseCandidate,
        quality: QualityRung,
        source_tier: SourceTier,
        total_score: i64,
        hold_seconds: u64,
        now_ms: i64,
    ) -> Result<TargetDecision, CoreError> {
        if existing_hold_beats(jobs, total_score) {
            return Ok(TargetDecision::Held);
        }
        let hold_ms = i64::try_from(hold_seconds.saturating_mul(1_000)).unwrap_or(i64::MAX);
        let until_ms = now_ms.saturating_add(hold_ms);
        let cache_hint = match &cand.cache {
            CacheState::Cached { provider } => Some(provider.as_str().to_owned()),
            _ => None,
        };
        let info_hash = cand
            .info_hash
            .as_ref()
            .or_else(|| cand.locator.info_hash())
            .map(|h| h.as_str().to_owned());
        let payload = HeldCandidatePayload {
            title: cand.release.name.clone(),
            is_series: ctx.kind == LibraryKind::Sonarr,
            movie_id: ctx.movie_id,
            series_id: ctx.series_id,
            season_number: ctx.season_number,
            episode_number: ctx.episode_number,
            target_keys: jobs.iter().map(|j| j.target_key.clone()).collect(),
            media: ctx.media.clone(),
            target: ctx.target,
            locator: cand.locator.clone(),
            source_id: cand.source.as_str().to_owned(),
            source_tier,
            cache_hint,
            quality_name: quality.as_str().to_owned(),
            total_score,
            info_hash,
        };
        let json = serde_json::to_string(&payload)
            .map_err(|e| CoreError::permanent(format!("held candidate json serialize: {e}")))?;
        for job in jobs {
            let mut updated = job.clone();
            updated.state = WantedState::Held;
            updated.held_candidate_json = Some(json.clone());
            updated.hold_until_ms = Some(until_ms);
            updated.next_search_at = until_ms;
            self.store.upsert_wanted_job(&updated, now_ms).await?;
            self.cache_held_payload(updated.id, payload.clone());
        }
        Ok(TargetDecision::Held)
    }

    /// Submits a previously held payload (`tick_gates` expiry or manual `trigger_grab_held`).
    pub(super) async fn submit_held_payload(
        &self,
        payload: &HeldCandidatePayload,
        job: &WantedJob,
        append_history: bool,
        now_ms: i64,
    ) -> Result<Option<AcquisitionId>, CoreError> {
        let Some(submitter) = &self.grab_submitter else {
            return Ok(None);
        };
        let dedupe_key = payload.locator.dedupe_key();
        if self
            .store
            .is_blocklisted(Some(&dedupe_key), payload.info_hash.as_deref(), now_ms)
            .await?
        {
            return Ok(None);
        }
        let req = build_held_grab_request(payload)?;
        let acq_id = submitter.submit_grab(&req).await?;
        let mut updated = job.clone();
        updated.state = WantedState::Grabbed;
        updated.active_acq_id = Some(acq_id.as_str().to_owned());
        updated.held_candidate_json = None;
        updated.hold_until_ms = None;
        updated.last_error = None;
        self.store.upsert_wanted_job(&updated, now_ms).await?;

        self.finalize_held_grab_audit(payload, job, &acq_id, dedupe_key, append_history, now_ms)
            .await?;
        Ok(Some(acq_id))
    }

    async fn finalize_held_grab_audit(
        &self,
        payload: &HeldCandidatePayload,
        job: &WantedJob,
        acq_id: &AcquisitionId,
        dedupe_key: String,
        append_history: bool,
        now_ms: i64,
    ) -> Result<(), CoreError> {
        let kind = payload.library_kind();
        let score_i32 = i32::try_from(payload.total_score).unwrap_or(i32::MAX);
        if append_history {
            self.store
                .append_history(
                    &CatalogHistoryEntry {
                        id: 0,
                        kind,
                        movie_id: payload.movie_id,
                        series_id: payload.series_id,
                        season_number: payload.season_number,
                        episode_number: payload.episode_number,
                        event_type: HistoryEventType::Grabbed,
                        release_title: payload.title.clone(),
                        quality_name: Some(payload.quality_name.clone()),
                        score: Some(score_i32),
                        source_id: Some(payload.source_id.clone()),
                        dedupe_key: Some(dedupe_key.clone()),
                        info_hash: payload.info_hash.clone(),
                        acquisition_id: Some(acq_id.as_str().to_owned()),
                        file_path: None,
                        message: Some("Held delay candidate promoted and grabbed.".to_owned()),
                        created_at: now_ms,
                    },
                    now_ms,
                )
                .await?;
        }
        let keys = if payload.target_keys.is_empty() {
            vec![job.target_key.clone()]
        } else {
            payload.target_keys.clone()
        };
        self.record_tracked_grab(
            acq_id.as_str(),
            TrackedGrab {
                kind,
                movie_id: payload.movie_id,
                series_id: payload.series_id,
                season_number: payload.season_number,
                episode_number: payload.episode_number,
                target_keys: keys,
                release_title: payload.title.clone(),
                quality_name: payload.quality_name.clone(),
                total_score: score_i32,
                source_id: payload.source_id.clone(),
                dedupe_key,
                info_hash: payload.info_hash.clone(),
            },
        );
        Ok(())
    }
}

fn build_held_grab_request(
    payload: &HeldCandidatePayload,
) -> Result<AutomatedGrabRequest, CoreError> {
    let source_id = SourceId::new(&payload.source_id).or_else(|_| SourceId::new("held-source"))?;
    let cache_hint = payload
        .cache_hint
        .as_deref()
        .and_then(|raw| ProviderId::new(raw).ok());
    Ok(AutomatedGrabRequest {
        kind: payload.library_kind(),
        release_title: payload.title.clone(),
        locator: payload.locator.clone(),
        media: payload.media.clone(),
        target: payload.target,
        source_id,
        source_tier: payload.source_tier,
        cache_hint,
        quality_name: payload.quality_name.clone(),
        total_score: payload.total_score,
    })
}

fn existing_hold_beats(jobs: &[WantedJob], candidate_score: i64) -> bool {
    jobs.iter()
        .filter_map(|j| j.held_candidate_json.as_deref())
        .filter_map(|raw| serde_json::from_str::<HeldCandidatePayload>(raw).ok())
        .any(|held| held.total_score >= candidate_score)
}
