//! A search session: its state for as long as a grab may refer to it.
//!
//! The session holds everything a browser and the grab path need from one
//! search: the ordered list of groups, every candidate by id, and each
//! source's state. It keeps that state for a short time after the search
//! finishes, so a grab can name a candidate id from a result the user is
//! still looking at, and so the Newznab emulation can reuse the same search
//! (task M3-7; ARCHITECTURE section 6).
//!
//! It is state only: the fan-out publishes events, the API reads the session.

use std::{
    collections::{BTreeMap, HashMap, HashSet},
    sync::{Mutex, PoisonError},
    time::{Duration, Instant},
};

use crate::domain::{
    ids::{CandidateId, ProviderId, SearchId, SourceId},
    info_hash::InfoHash,
    media::Target,
    release::{CacheState, Coverage, ReleaseCandidate, ReleaseIdentity},
    search::{PackFileInfo, SearchRow},
};

use super::{
    group::{CandidateGroup, GroupSet},
    intent::SearchIntent,
    order::insert_positions,
    rank::rank_group,
};

/// How long a finished session keeps its results (45-minute warm cache).
pub const DEFAULT_RETENTION: Duration = Duration::from_secs(45 * 60);

/// Where one source stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SourceState {
    Searching,
    Done {
        count: usize,
    },
    /// The per-source timeout passed without an answer.
    TimedOut,
    /// The source answered with an error.
    Failed {
        message: String,
    },
}

/// What one batch of candidates did to the session.
#[derive(Debug, Clone)]
pub struct Batch {
    /// Every row this batch touched, with its final display index and the
    /// group as it now stands (a merged row may hold several sources).
    pub rows: Vec<(usize, CandidateGroup)>,
    /// Every candidate this batch added and the row it belongs to.
    pub placements: Vec<(usize, CandidateId)>,
}

/// One search, from start until its retention ends.
#[derive(Debug)]
pub struct SearchSession {
    pub id: SearchId,
    pub intent: SearchIntent,
    /// Every candidate by id, for grab resolution.
    candidates: Mutex<HashMap<CandidateId, ReleaseCandidate>>,
    /// The groups and what they hold.
    groups: Mutex<GroupSet>,
    /// The display order: identity and rank, best first. Rows are never
    /// re-sorted once shown (ARCHITECTURE section 6).
    order: Mutex<Vec<(ReleaseIdentity, f32)>>,
    /// Per-source state, keyed by source so the API output is deterministic.
    source_states: Mutex<BTreeMap<SourceId, SourceState>>,
    /// Cache answers learned during streaming per-source checks so late-arriving
    /// candidates sharing an already-checked hash receive their badge immediately.
    known_cache: Mutex<HashMap<InfoHash, CacheState>>,
    /// Verified pack file manifests learned from `mylist` or `checkcached?list_files=true`.
    known_files: Mutex<HashMap<InfoHash, Vec<PackFileInfo>>>,
    created_at: Instant,
    finished_at: Mutex<Option<Instant>>,
    retention: Duration,
}

impl SearchSession {
    /// A session that keeps its results for `retention` after it finishes.
    pub fn new(id: SearchId, intent: SearchIntent, retention: Duration) -> Self {
        Self {
            id,
            intent,
            candidates: Mutex::new(HashMap::new()),
            groups: Mutex::new(GroupSet::new()),
            order: Mutex::new(Vec::new()),
            source_states: Mutex::new(BTreeMap::new()),
            known_cache: Mutex::new(HashMap::new()),
            known_files: Mutex::new(HashMap::new()),
            created_at: Instant::now(),
            finished_at: Mutex::new(None),
            retention,
        }
    }

    /// A session with the default retention.
    pub fn with_default_retention(id: SearchId, intent: SearchIntent) -> Self {
        Self::new(id, intent, DEFAULT_RETENTION)
    }

    /// Adds one source's candidates, groups them with what is already there,
    /// and returns the rows and placements the client must apply.
    ///
    /// New groups are inserted by rank; a group already shown keeps its
    /// position and only gains offers (stability, ARCHITECTURE section 6).
    /// A candidate id already in the session is ignored, so a source retry
    /// cannot duplicate a row.
    pub fn add_candidates(&self, candidates: Vec<ReleaseCandidate>) -> Batch {
        let fallback_season = match self.intent.target {
            Target::Season { season } | Target::Episode { season, .. } => Some(season),
            Target::Movie => None,
        };
        let mut groups = self.lock_groups();
        let mut by_id = self.lock_candidates();
        let known = self.lock_known_cache();
        let mut known_files = self.lock_known_files();
        let mut touched: Vec<ReleaseIdentity> = Vec::new();
        let mut added: Vec<(ReleaseIdentity, CandidateId)> = Vec::new();
        for mut candidate in candidates {
            if by_id.contains_key(&candidate.id) {
                continue;
            }
            if candidate.cache == CacheState::Unknown {
                if let Some(state) = candidate.info_hash.as_ref().and_then(|h| known.get(h)) {
                    candidate.cache = state.clone();
                }
            }
            if let Some(ref hash) = candidate.info_hash {
                if !candidate.files.is_empty() {
                    let entry = known_files.entry(hash.clone()).or_default();
                    if entry.len() < candidate.files.len() {
                        *entry = candidate.files.clone();
                    }
                } else if let Some(files) = known_files.get(hash) {
                    candidate.files = files.clone();
                    if let Some(verified) =
                        super::group::coverage_from_pack_files_for_season(files, fallback_season)
                    {
                        if matches!(
                            (&candidate.release.coverage, &verified),
                            (Coverage::Unknown, _)
                                | (
                                    Coverage::Episodes { .. },
                                    Coverage::SeasonPack { .. } | Coverage::MultiSeason { .. }
                                )
                                | (Coverage::SeasonPack { .. }, Coverage::MultiSeason { .. })
                        ) {
                            candidate.release.coverage = verified;
                        }
                    }
                }
            }
            let candidate_id = candidate.id.clone();
            let identity = groups.insert(candidate.clone());
            by_id.insert(candidate_id.clone(), candidate);
            added.push((identity.clone(), candidate_id));
            if !touched.contains(&identity) {
                touched.push(identity);
            }
        }
        drop(known_files);
        drop(known);
        let mut order = self.lock_order();
        let current: Vec<(ReleaseIdentity, f32)> = order.clone();
        let new_groups = unshown_ranked(&current, &groups, &touched);
        let positions = insert_positions(&current, &new_groups);
        for ((identity, rank), position) in new_groups.iter().zip(positions) {
            if let Some(position) = position {
                order.insert(position, (identity.clone(), *rank));
            }
        }
        let rows = final_rows(&order, &groups, &touched);
        let placements = placements(&order, &added);
        Batch { rows, placements }
    }

    /// Records where one source now stands.
    pub fn set_source_state(&self, source: SourceId, state: SourceState) {
        self.lock_states().insert(source, state);
    }

    /// Marks the search finished; retention starts now.
    pub fn finish(&self) {
        *self.lock_finished() = Some(Instant::now());
    }

    /// Keep the chosen locator, but grab the torrent coverage shown on the merged row.
    pub fn candidate(&self, id: &CandidateId) -> Option<ReleaseCandidate> {
        let mut candidate = self.lock_candidates().get(id).cloned()?;
        if candidate.info_hash.is_some() {
            let groups = self.lock_groups();
            if let Some(group) = groups.groups().get(&ReleaseIdentity::of(&candidate)) {
                candidate.release.coverage = group.coverage.clone();
                candidate.files = group.manifest().to_vec();
            }
        }
        Some(candidate)
    }

    /// Every group in display order.
    pub fn all_groups(&self) -> Vec<CandidateGroup> {
        let groups = self.lock_groups();
        self.lock_order()
            .iter()
            .filter_map(|(identity, _)| groups.groups().get(identity).cloned())
            .collect()
    }

    /// The number of groups shown.
    pub fn group_count(&self) -> usize {
        self.lock_order().len()
    }

    /// The number of distinct candidates found.
    pub fn candidate_count(&self) -> usize {
        self.lock_candidates().len()
    }

    /// Every info hash any candidate carries, once each (for the cache check).
    pub fn torrent_hashes(&self) -> Vec<InfoHash> {
        let mut seen = HashSet::new();
        self.lock_candidates()
            .values()
            .filter_map(|candidate| candidate.info_hash.clone())
            .filter(|hash| seen.insert(hash.clone()))
            .collect()
    }

    /// Info hashes belonging to candidates whose cache state is still unknown,
    /// OR cached pack candidates whose verified file manifest has not been fetched yet.
    pub fn unchecked_torrent_hashes(&self) -> Vec<InfoHash> {
        let is_season_search = matches!(self.intent.target, Target::Season { .. });
        let mut seen = HashSet::new();
        self.lock_candidates()
            .values()
            .filter(|candidate| {
                candidate.cache == CacheState::Unknown
                    || (candidate.files.is_empty()
                        && (is_season_search
                            || matches!(
                                candidate.release.coverage,
                                Coverage::SeasonPack { .. }
                                    | Coverage::MultiSeason { .. }
                                    | Coverage::Unknown
                            )))
            })
            .filter_map(|candidate| candidate.info_hash.clone())
            .filter(|hash| seen.insert(hash.clone()))
            .collect()
    }

    /// Applies debrid cache answers and returns the candidates whose state
    /// changed, best first by row so the event order is deterministic.
    ///
    /// A hash the checker did not answer keeps [`CacheState::Unknown`] — the
    /// port says a missing hash is unknown, not "not cached". An already
    /// cached candidate is never downgraded to `NotCached` by another checker.
    pub fn apply_cache_stats(
        &self,
        stats: &[(InfoHash, bool, ProviderId)],
    ) -> Vec<(CandidateId, CacheState)> {
        let expanded: Vec<_> = stats
            .iter()
            .map(|(hash, cached, provider)| (hash.clone(), *cached, provider.clone(), Vec::new()))
            .collect();
        self.apply_cache_results(&expanded).0
    }

    /// Applies debrid cache answers AND verified pack file manifests, returning
    /// `(cache_updates, updated_rows)` so live clients receive newly discovered
    /// inner files and upgraded season-pack coverage immediately.
    pub fn apply_cache_results(
        &self,
        stats: &[(InfoHash, bool, ProviderId, Vec<PackFileInfo>)],
    ) -> (Vec<(CandidateId, CacheState)>, Vec<SearchRow>) {
        let fallback_season = match self.intent.target {
            Target::Season { season } | Target::Episode { season, .. } => Some(season),
            Target::Movie => None,
        };
        let mut groups = self.lock_groups();
        let mut by_id = self.lock_candidates();
        let mut known = self.lock_known_cache();
        let mut known_files = self.lock_known_files();
        let mut answers: HashMap<&InfoHash, CacheState> = HashMap::new();
        let mut file_answers: HashMap<&InfoHash, &[PackFileInfo]> = HashMap::new();
        for (hash, cached, provider, files) in stats {
            let state = if *cached {
                CacheState::Cached {
                    provider: provider.clone(),
                }
            } else {
                CacheState::NotCached
            };
            let entry = answers.entry(hash).or_insert_with(|| state.clone());
            if matches!(state, CacheState::Cached { .. }) {
                *entry = state.clone();
            }
            let remembered = known.entry(hash.clone()).or_insert_with(|| state.clone());
            if matches!(state, CacheState::Cached { .. }) {
                *remembered = state;
            }
            if !files.is_empty() {
                let current_best = file_answers.get(hash).map_or(0, |f| f.len());
                if current_best < files.len() {
                    file_answers.insert(hash, files.as_slice());
                }
                let remembered_files = known_files.entry(hash.clone()).or_default();
                if remembered_files.len() < files.len() {
                    *remembered_files = files.clone();
                }
            }
        }
        let mut changed = Vec::new();
        let mut touched_identities: Vec<ReleaseIdentity> = Vec::new();
        for candidate in by_id.values_mut() {
            let Some(hash) = candidate.info_hash.as_ref() else {
                continue;
            };
            if let Some(state) = answers.get(&hash) {
                if !(matches!(candidate.cache, CacheState::Cached { .. })
                    && matches!(state, CacheState::NotCached))
                    && &candidate.cache != state
                {
                    candidate.cache = state.clone();
                    // The row reads the group's copies of the candidates, so the
                    // same offer must be updated there too; the group's identity,
                    // quality and order do not change (B-SRCH-22).
                    groups.set_cache(&candidate.id, state.clone());
                    changed.push((candidate.id.clone(), state.clone()));
                }
            }
            if let Some(files) = file_answers.get(&hash) {
                if candidate.files.len() < files.len() {
                    candidate.files = (*files).to_vec();
                    if let Some(identity) =
                        groups.set_files_for_season(&candidate.id, files, fallback_season)
                    {
                        if !touched_identities.contains(&identity) {
                            touched_identities.push(identity);
                        }
                    }
                }
            }
        }
        changed.sort_by(|(a, _), (b, _)| a.as_str().cmp(b.as_str()));
        let updated_rows: Vec<SearchRow> = touched_identities
            .iter()
            .filter_map(|identity| groups.groups().get(identity)?.to_row())
            .collect();
        (changed, updated_rows)
    }

    /// Whether the session may still be read or grabbed from.
    ///
    /// True while the search runs; after it finishes, true for `retention`.
    pub fn is_alive(&self) -> bool {
        match *self.lock_finished() {
            None => true,
            Some(finished_at) => finished_at.elapsed() < self.retention,
        }
    }

    /// Whether the search has finished.
    pub fn is_finished(&self) -> bool {
        self.lock_finished().is_some()
    }

    /// Seconds elapsed since this session finished (`None` while still running).
    pub fn finished_elapsed_secs(&self) -> Option<u32> {
        let finished_at = (*self.lock_finished())?;
        u32::try_from(finished_at.elapsed().as_secs()).ok()
    }

    /// How long the session has existed.
    pub fn age(&self) -> Duration {
        self.created_at.elapsed()
    }

    /// Every source's state.
    pub fn source_states(&self) -> BTreeMap<SourceId, SourceState> {
        self.lock_states().clone()
    }

    fn lock_candidates(&self) -> std::sync::MutexGuard<'_, HashMap<CandidateId, ReleaseCandidate>> {
        self.candidates
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn lock_groups(&self) -> std::sync::MutexGuard<'_, GroupSet> {
        self.groups.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn lock_order(&self) -> std::sync::MutexGuard<'_, Vec<(ReleaseIdentity, f32)>> {
        self.order.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn lock_states(&self) -> std::sync::MutexGuard<'_, BTreeMap<SourceId, SourceState>> {
        self.source_states
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn lock_known_cache(&self) -> std::sync::MutexGuard<'_, HashMap<InfoHash, CacheState>> {
        self.known_cache
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn lock_known_files(&self) -> std::sync::MutexGuard<'_, HashMap<InfoHash, Vec<PackFileInfo>>> {
        self.known_files
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn lock_finished(&self) -> std::sync::MutexGuard<'_, Option<Instant>> {
        self.finished_at
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }
}

/// The touched identities that are not shown yet, each with its rank.
///
/// The check against the pending list keeps a duplicated touch from inserting
/// the same row twice. Ranks are read after the merge, so a group that gained
/// a better offer ranks by it for this insertion.
fn unshown_ranked(
    current: &[(ReleaseIdentity, f32)],
    groups: &GroupSet,
    touched: &[ReleaseIdentity],
) -> Vec<(ReleaseIdentity, f32)> {
    let mut pending: Vec<(ReleaseIdentity, f32)> = Vec::new();
    for identity in touched {
        let shown = current.iter().any(|(key, _)| key == identity);
        let queued = pending.iter().any(|(key, _)| key == identity);
        if shown || queued {
            continue;
        }
        let rank = groups.groups().get(identity).map(rank_group).unwrap_or(0.0);
        pending.push((identity.clone(), rank));
    }
    pending
}

/// Each touched identity with its final display index.
fn final_rows(
    order: &[(ReleaseIdentity, f32)],
    groups: &GroupSet,
    touched: &[ReleaseIdentity],
) -> Vec<(usize, CandidateGroup)> {
    touched
        .iter()
        .filter_map(|identity| {
            let index = order.iter().position(|(shown, _)| shown == identity)?;
            let group = groups.groups().get(identity)?.clone();
            Some((index, group))
        })
        .collect()
}

/// Each added candidate with its row's final display index.
fn placements(
    order: &[(ReleaseIdentity, f32)],
    added: &[(ReleaseIdentity, CandidateId)],
) -> Vec<(usize, CandidateId)> {
    added
        .iter()
        .filter_map(|(identity, candidate)| {
            let index = order.iter().position(|(shown, _)| shown == identity)?;
            Some((index, candidate.clone()))
        })
        .collect()
}

#[cfg(test)]
#[path = "session_tests.rs"]
mod tests;
