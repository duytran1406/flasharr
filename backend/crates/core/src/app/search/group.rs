//! Turning raw results into candidates, and candidates into release groups.
//!
//! A group is one release, whichever sources offer it. Candidates are grouped
//! by [`ReleaseIdentity`] (same info hash, or same hosted file id, else name
//! and size) and the group records what the release covers (a movie, an
//! episode, a season pack), so the same release found by three sources is one
//! group listing three sources (`ACCEPTANCE.md` B-SRCH-13, A-M3-3).
//!
//! Parsing happens once per candidate (`parse_release`): coverage, quality and
//! the display fields all come from that one `smart_parse` result, so no name
//! is judged by two parsers (`specs/search.md` rule 40, B-SRCH-18).

use indexmap::IndexMap;

use crate::{
    app::embedded_arr::profiles::{explain_candidate_verdict, Blocklist, ProfileRules, SourceTier},
    domain::{
        ids::{CandidateId, SourceId},
        locator::Locator,
        media::Target,
        release::{
            file_select::{explicit_season_in_path, parse_episode_coordinates},
            score::{
                episode_candidate_valid, is_archive, movie_candidate_valid, season_candidate_valid,
            },
            smart_parse, CacheState, Coverage, MediaType, ParsedMedia, Release, ReleaseCandidate,
            ReleaseIdentity, Resolution,
        },
        search::{DeliveryKind, PackFileInfo, SearchRow},
    },
    ports::RawCandidate,
};

use super::intent::SearchIntent;

/// The candidate one raw result becomes, or `None` when it does not answer
/// the intent.
///
/// The filters are the domain's own (rules 46 and 47): a movie search keeps
/// only movie-like names with a valid match score, an episode search keeps only
/// the requested episode, and a season search keeps that season. Archives are
/// rejected for every intent (rule 3.8, FIX), so the intents cannot disagree
/// about them.
pub fn candidate_from_raw(
    raw: &RawCandidate,
    source: &SourceId,
    id: CandidateId,
    intent: &SearchIntent,
) -> Option<ReleaseCandidate> {
    candidate_from_raw_for_target(raw, source, id, intent, None)
}

/// Same as [`candidate_from_raw`], with the specific per-query [`Target`] that
/// returned this candidate (e.g. an expanded episode query inside a season
/// search).
///
/// Direct single-file HTTP/debrid playback URLs (`Locator::HostedFile`) can
/// never be multi-file season packs even when the upstream stream title omits
/// episode numbers (such as Jackettio season-only titles pointing at a single
/// `S02E01E02.mkv`). When that happens, coverage falls back to the queried
/// episode or [`Coverage::Unknown`] instead of mislabelling it as a
/// [`Coverage::SeasonPack`].
pub fn candidate_from_raw_for_target(
    raw: &RawCandidate,
    source: &SourceId,
    id: CandidateId,
    intent: &SearchIntent,
    query_target: Option<Target>,
) -> Option<ReleaseCandidate> {
    candidate_from_raw_for_source(raw, source, id, intent, query_target, false)
}

/// Same as [`candidate_from_raw_for_target`], with `id_matched` indicating
/// whether the source was queried using a canonical external ID (such as a
/// Stremio addon queried with `tt6356032:3:1`).
///
/// ID-matched sources trust the addon's series/season/episode mapping even when
/// anime fansub filenames omit `SxxEyy` or use romaji/original titles, while
/// still rejecting archives and filenames that explicitly claim a different
/// season or episode.
pub fn candidate_from_raw_for_source(
    raw: &RawCandidate,
    source: &SourceId,
    id: CandidateId,
    intent: &SearchIntent,
    query_target: Option<Target>,
    id_matched: bool,
) -> Option<ReleaseCandidate> {
    let name = release_name(raw);
    if is_archive(&name) {
        return None;
    }
    let effective_target = query_target.unwrap_or(intent.target);
    if id_matched {
        if !id_matched_answers_target(&name, effective_target) {
            return None;
        }
    } else if !answers_intent(&name, intent) {
        return None;
    }
    let target_season = match effective_target {
        Target::Season { season } | Target::Episode { season, .. } => Some(season),
        Target::Movie => None,
    };
    let mut release = parse_release(&name, raw.size_bytes);
    if intent.target == Target::Movie {
        release.coverage = Coverage::Movie;
    } else if id_matched {
        match effective_target {
            Target::Episode { season, episode } => {
                if let Some((Some(s), eps)) = parse_episode_coordinates(&name) {
                    if s == season && !eps.is_empty() {
                        release.coverage = Coverage::Episodes {
                            season,
                            episodes: eps,
                        };
                    } else {
                        release.coverage = Coverage::Episodes {
                            season,
                            episodes: vec![episode],
                        };
                    }
                } else if matches!(raw.locator, Locator::HostedFile { .. } | Locator::Stream { .. }) {
                    release.coverage = Coverage::Episodes {
                        season,
                        episodes: vec![episode],
                    };
                } else if matches!(release.coverage, Coverage::SeasonPack { season: s } if s == season)
                {
                    // Keep verified/matching season pack coverage for torrent locators.
                } else {
                    // Prevent smart_parse from fabricating season=1 on season-less anime files.
                    release.coverage = Coverage::Episodes {
                        season,
                        episodes: vec![episode],
                    };
                }
            }
            Target::Season { season } => {
                if matches!(raw.locator, Locator::HostedFile { .. } | Locator::Stream { .. })
                    && matches!(release.coverage, Coverage::SeasonPack { .. })
                {
                    release.coverage = Coverage::Unknown;
                } else if matches!(release.coverage, Coverage::Episodes { season: s, .. } if s != season)
                {
                    if let Some((None, eps)) = parse_episode_coordinates(&name) {
                        if !eps.is_empty() {
                            release.coverage = Coverage::Episodes {
                                season,
                                episodes: eps,
                            };
                        }
                    }
                }
            }
            Target::Movie => {
                release.coverage = Coverage::Movie;
            }
        }
    } else if matches!(raw.locator, Locator::HostedFile { .. } | Locator::Stream { .. })
        && matches!(release.coverage, Coverage::SeasonPack { .. })
    {
        release.coverage = match query_target {
            Some(Target::Episode { season, episode }) => Coverage::Episodes {
                season,
                episodes: vec![episode],
            },
            _ => Coverage::Unknown,
        };
    }
    if !raw.files.is_empty() {
        if let Some(verified) = coverage_from_pack_files_for_season(&raw.files, target_season) {
            if should_upgrade_coverage(&release.coverage, &verified) {
                release.coverage = verified;
            }
        }
    }
    Some(ReleaseCandidate {
        id,
        source: source.clone(),
        release,
        locator: raw.locator.clone(),
        info_hash: raw.info_hash.clone(),
        seeders: raw.seeders,
        cache: raw.cache_hint.clone().unwrap_or(CacheState::Unknown),
        files: raw.files.clone(),
    })
}

/// Checks whether a candidate returned by an external-ID-matched source is
/// compatible with `target`, rejecting only explicit wrong-season or
/// wrong-episode markers.
fn id_matched_answers_target(name: &str, target: Target) -> bool {
    match target {
        Target::Movie => true,
        Target::Episode { season, episode } => {
            if let Some(explicit_season) = explicit_season_in_path(name) {
                if explicit_season != season {
                    return false;
                }
            }
            if let Some((Some(s), eps)) = parse_episode_coordinates(name) {
                if s == season && !eps.is_empty() && !eps.contains(&episode) {
                    return false;
                }
            }
            true
        }
        Target::Season { season } => {
            explicit_season_in_path(name).is_none_or(|explicit_season| explicit_season == season)
        }
    }
}

/// The name to parse: the file name when the source gave one, else the
/// release name (B-SRCH-12: a stream with only `name` and `title` still has a
/// name to parse).
fn release_name(raw: &RawCandidate) -> String {
    raw.file_name
        .as_ref()
        .filter(|name| !name.trim().is_empty())
        .cloned()
        .unwrap_or_else(|| raw.name.clone())
}

/// Whether the parsed name answers the intent.
fn answers_intent(name: &str, intent: &SearchIntent) -> bool {
    let title = &intent.media.title;
    let year = intent.media.year.map(u32::from);
    let aliases = &intent.aliases;
    match intent.target {
        Target::Movie => {
            // The year of the candidate comes from its own name (rule 45); the
            // request year is the target. A request without a year constrains
            // nothing, so the file year stands in as its own target and the
            // year bonus still applies (B-SRCH-11, FIX).
            let file_year = smart_parse(name).year;
            let target_year = year.or(file_year);
            movie_candidate_valid(title, name, file_year, target_year, aliases)
        }
        Target::Episode { season, episode } => {
            episode_candidate_valid(title, name, season, episode, aliases)
        }
        Target::Season { season } => season_candidate_valid(title, name, season, aliases),
    }
}

/// One release offered by one or more sources.
#[derive(Debug, Clone)]
pub struct CandidateGroup {
    /// Every offer of this release. The first id is the group's row id; a grab
    /// may name any candidate in the group.
    pub candidates: Vec<ReleaseCandidate>,
    /// What the release covers, from the parsed name.
    pub coverage: Coverage,
    /// The best offer's quality total (`specs/search.md` rule 48).
    pub quality: i32,
    /// The most seeds any offer reports.
    pub seeders: Option<u32>,
}

impl CandidateGroup {
    /// A group holding one candidate.
    pub fn from_candidate(candidate: ReleaseCandidate) -> Self {
        Self {
            quality: quality_of(&candidate.release.name),
            coverage: candidate.release.coverage.clone(),
            seeders: candidate.seeders,
            candidates: vec![candidate],
        }
    }

    /// Folds another offer of the same release into this group.
    fn merge(&mut self, candidate: ReleaseCandidate) {
        self.quality = self.quality.max(quality_of(&candidate.release.name));
        self.seeders = self.seeders.max(candidate.seeders);
        match (&mut self.coverage, &candidate.release.coverage) {
            (
                Coverage::Episodes {
                    season: s1,
                    episodes: e1,
                },
                Coverage::Episodes {
                    season: s2,
                    episodes: e2,
                },
            ) => {
                if *s1 == *s2 {
                    e1.extend(e2.iter().copied());
                    e1.sort_unstable();
                    e1.dedup();
                } else {
                    let mut seasons = vec![*s1, *s2];
                    seasons.sort_unstable();
                    seasons.dedup();
                    self.coverage = Coverage::MultiSeason { seasons };
                }
            }
            (
                Coverage::MultiSeason { seasons },
                Coverage::Episodes { season, .. } | Coverage::SeasonPack { season },
            ) => {
                if !seasons.contains(season) {
                    seasons.push(*season);
                    seasons.sort_unstable();
                }
            }
            _ => {
                if should_upgrade_coverage(&self.coverage, &candidate.release.coverage) {
                    self.coverage = candidate.release.coverage.clone();
                }
            }
        }
        self.candidates.push(candidate);
    }

    /// The candidate id a row or a grab refers to.
    pub fn lead_id(&self) -> Option<&CandidateId> {
        self.candidates.first().map(|candidate| &candidate.id)
    }

    /// Whether any offer is already cached on a debrid service.
    pub fn cached(&self) -> bool {
        self.candidates
            .iter()
            .any(|candidate| matches!(candidate.cache, CacheState::Cached { .. }))
    }

    /// The same verified manifest must be used for display and for grab selection.
    pub(super) fn manifest(&self) -> &[PackFileInfo] {
        self.candidates
            .iter()
            .max_by_key(|candidate| candidate.files.len())
            .map_or(&[], |candidate| candidate.files.as_slice())
    }

    /// The row the browser shows for this group.
    ///
    /// The row carries no locator: the browser holds candidate ids only
    /// (A-M3-5, spec rule 4.6). `None` only for an empty group, which the
    /// grouping never builds.
    pub fn to_row(&self) -> Option<SearchRow> {
        let lead = self.candidates.first()?;
        let cache = if let Some(cached) =
            self.candidates
                .iter()
                .find_map(|candidate| match &candidate.cache {
                    CacheState::Cached { provider } => Some(CacheState::Cached {
                        provider: provider.clone(),
                    }),
                    _ => None,
                }) {
            cached
        } else if self
            .candidates
            .iter()
            .all(|candidate| matches!(candidate.cache, CacheState::NotCached))
        {
            CacheState::NotCached
        } else {
            CacheState::Unknown
        };
        let best_offer = self
            .candidates
            .iter()
            .max_by_key(|cand| SourceTier::from_candidate(cand))
            .unwrap_or(lead);
        let verdict = Some(explain_candidate_verdict(
            best_offer,
            None,
            &ProfileRules::vietnamese_vip_preferred(),
            &Blocklist::default(),
            None,
        ));
        let delivery_kind = Some(delivery_kind_of(best_offer, &cache));
        let files = self.manifest().to_vec();
        Some(SearchRow {
            id: lead.id.clone(),
            name: lead.release.name.clone(),
            coverage: self.coverage.clone(),
            quality: self.quality,
            size_bytes: lead.release.size_bytes,
            seeders: self.seeders,
            cache,
            candidates: self
                .candidates
                .iter()
                .map(|candidate| candidate.id.clone())
                .collect(),
            sources: self
                .candidates
                .iter()
                .map(|candidate| candidate.source.to_string())
                .collect(),
            verdict,
            files,
            delivery_kind,
        })
    }
}

/// A set of groups keyed by release identity, in insertion order.
///
/// `IndexMap` is deliberate: iteration order must never depend on a hash seed
/// (`ACCEPTANCE.md` B-SRCH-09 — equal groups keep a fixed tie-break).
#[derive(Debug, Default)]
pub struct GroupSet {
    groups: IndexMap<ReleaseIdentity, CandidateGroup>,
}

impl GroupSet {
    /// An empty set.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds one candidate to its group, creating the group when it is new.
    pub fn insert(&mut self, candidate: ReleaseCandidate) -> ReleaseIdentity {
        let identity = ReleaseIdentity::of(&candidate);
        if let Some(group) = self.groups.get_mut(&identity) {
            group.merge(candidate);
        } else {
            self.groups
                .insert(identity.clone(), CandidateGroup::from_candidate(candidate));
        }
        identity
    }

    /// The groups, in insertion order.
    pub fn groups(&self) -> &IndexMap<ReleaseIdentity, CandidateGroup> {
        &self.groups
    }

    /// The groups as a vector, in insertion order.
    pub fn into_vec(self) -> Vec<CandidateGroup> {
        self.groups.into_values().collect()
    }

    /// Sets the cache state of one candidate wherever it is held.
    ///
    /// The group holds its own copies of the candidates, so a cache answer
    /// has to reach both the session's candidate map and the group that shows
    /// it (B-SRCH-22).
    pub fn set_cache(&mut self, id: &CandidateId, state: CacheState) {
        for group in self.groups.values_mut() {
            for candidate in group.candidates.iter_mut() {
                if &candidate.id == id {
                    candidate.cache = state.clone();
                }
            }
        }
    }

    /// Attaches verified pack files to one candidate wherever it is held,
    /// upgrading the group's coverage when the manifest proves multi-episode or
    /// full-season coverage. Returns the touched group's identity when changed.
    pub fn set_files(
        &mut self,
        id: &CandidateId,
        files: &[PackFileInfo],
    ) -> Option<ReleaseIdentity> {
        self.set_files_for_season(id, files, None)
    }

    /// Attaches verified pack files to one candidate wherever it is held,
    /// using `fallback_season` for season-less anime manifests.
    pub fn set_files_for_season(
        &mut self,
        id: &CandidateId,
        files: &[PackFileInfo],
        fallback_season: Option<u32>,
    ) -> Option<ReleaseIdentity> {
        if files.is_empty() {
            return None;
        }
        let verified = coverage_from_pack_files_for_season(files, fallback_season);
        for (identity, group) in self.groups.iter_mut() {
            let mut changed = false;
            for candidate in group.candidates.iter_mut() {
                if &candidate.id == id && candidate.files.len() < files.len() {
                    candidate.files = files.to_vec();
                    changed = true;
                }
            }
            if changed {
                if let Some(ref cov) = verified {
                    if should_upgrade_coverage(&group.coverage, cov) {
                        group.coverage = cov.clone();
                    }
                }
                return Some(identity.clone());
            }
        }
        None
    }
}

/// The [`Release`] fields of one name, parsed once.
pub fn parse_release(name: &str, size_bytes: Option<u64>) -> Release {
    let parsed = smart_parse(name);
    let mut languages = Vec::new();
    if parsed.viet_sub {
        languages.push("vi-sub".to_owned());
    }
    if parsed.viet_dub {
        languages.push("vi-dub".to_owned());
    }
    Release {
        name: name.to_owned(),
        coverage: coverage_from(&parsed),
        resolution: parsed.resolution.as_deref().map(resolution_class),
        source: parsed.source.clone(),
        codec: parsed.video_codec.clone(),
        group: parsed.release_group.clone(),
        size_bytes,
        languages,
    }
}

/// What a name covers: a movie, episodes of one season, or a whole season.
pub fn coverage_of(name: &str) -> Coverage {
    coverage_from(&smart_parse(name))
}

fn coverage_from(parsed: &ParsedMedia) -> Coverage {
    match (parsed.season, parsed.episode) {
        (Some(season), Some(episode)) => {
            if let Ok(Some((claim_season, episodes))) =
                crate::domain::release::claims::explicit_claims(&parsed.original)
            {
                if claim_season == season && !episodes.is_empty() {
                    return Coverage::Episodes { season, episodes };
                }
            }
            Coverage::Episodes {
                season,
                episodes: vec![episode],
            }
        }
        (Some(season), None) => Coverage::SeasonPack { season },
        (None, _) if parsed.media_type == MediaType::Movie => Coverage::Movie,
        _ => Coverage::Unknown,
    }
}

/// Derives verified [`Coverage`] from a Debrid manifest's primary media files.
pub fn coverage_from_pack_files(files: &[PackFileInfo]) -> Option<Coverage> {
    coverage_from_pack_files_for_season(files, None)
}

/// Derives verified [`Coverage`] from a Debrid manifest's primary media files,
/// applying `fallback_season` when an entry carries episode numbers without an
/// explicit season (common in anime batches such as `[Erai-raws] ... - 01.mkv`).
pub fn coverage_from_pack_files_for_season(
    files: &[PackFileInfo],
    fallback_season: Option<u32>,
) -> Option<Coverage> {
    use std::collections::{BTreeMap, BTreeSet};

    let mut by_season: BTreeMap<u32, BTreeSet<u32>> = BTreeMap::new();
    for file in files {
        let Some(season) = file.season.or(fallback_season) else {
            continue;
        };
        let entry = by_season.entry(season).or_default();
        for &ep in &file.episodes {
            if ep > 0 {
                entry.insert(ep);
            }
        }
    }
    by_season.retain(|_, eps| !eps.is_empty());
    if by_season.is_empty() {
        return None;
    }
    if by_season.len() > 1 {
        return Some(Coverage::MultiSeason {
            seasons: by_season.into_keys().collect(),
        });
    }
    let (season, eps) = by_season.into_iter().next()?;
    if eps.len() >= 2 {
        Some(Coverage::SeasonPack { season })
    } else {
        Some(Coverage::Episodes {
            season,
            episodes: eps.into_iter().collect(),
        })
    }
}

/// True when `incoming` represents strictly richer non-movie coverage than `current`.
fn should_upgrade_coverage(current: &Coverage, incoming: &Coverage) -> bool {
    match (current, incoming) {
        (Coverage::Movie, _) | (_, Coverage::Unknown) => false,
        (Coverage::Unknown, _) => true,
        (Coverage::Episodes { .. }, Coverage::SeasonPack { .. } | Coverage::MultiSeason { .. }) => {
            true
        }
        (Coverage::SeasonPack { .. }, Coverage::MultiSeason { .. }) => true,
        _ => false,
    }
}

/// The quality total of a name, from the same parse (`specs/search.md` rule 48).
pub fn quality_of(name: &str) -> i32 {
    smart_parse(name).quality_attributes().total_score()
}

fn resolution_class(value: &str) -> Resolution {
    match value {
        "2160p" | "4K" | "uhd" => Resolution::Uhd2160,
        "1080p" => Resolution::Hd1080,
        "720p" => Resolution::Hd720,
        _ => Resolution::Sd,
    }
}

#[cfg(test)]
#[path = "group_tests.rs"]
mod tests;

fn delivery_kind_of(best_offer: &ReleaseCandidate, cache: &CacheState) -> DeliveryKind {
    if matches!(cache, CacheState::Cached { .. })
        && !matches!(best_offer.locator, Locator::Stream { is_hls: true, .. })
    {
        return DeliveryKind::DebridCached;
    }
    match &best_offer.locator {
        Locator::Stream { is_hls: true, .. } => DeliveryKind::HlsStream,
        Locator::Stream { .. } => DeliveryKind::DirectStream,
        Locator::HostedFile { .. } | Locator::HostedFolder { .. } => DeliveryKind::HostedFile,
        Locator::DebridItem { .. } => DeliveryKind::DebridCached,
        Locator::Torrent { .. } => DeliveryKind::Torrent,
    }
}
