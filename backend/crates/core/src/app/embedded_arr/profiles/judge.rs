//! Release candidate evaluation, cutoff/upgrade judging, blocklist enforcement,
//! and single-best-edition selection.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use super::{ExtractedTraits, ProfileRules, QualityRung, SourceTier};
use crate::domain::{
    release::{smart_parse, ReleaseCandidate},
    search::{ReleaseVerdict, TraitScore},
};

/// Summary of an existing on-disk file for upgrade & cutoff evaluation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstalledFile {
    pub quality: QualityRung,
    pub custom_format_score: i32,
}

impl InstalledFile {
    /// Creates an [`InstalledFile`] summary from known quality rung and score.
    pub fn new(quality: QualityRung, custom_format_score: i32) -> Self {
        Self {
            quality,
            custom_format_score,
        }
    }

    /// Parses an existing release/file name against `profile` to derive [`InstalledFile`].
    pub fn from_release_name(name: &str, profile: &ProfileRules) -> Option<Self> {
        let parsed = smart_parse(name);
        let quality = QualityRung::from_parsed(&parsed, None)?;
        let custom_format_score = profile.score_release_name(name);
        Some(Self {
            quality,
            custom_format_score,
        })
    }
}

/// Fast in-memory blocklist matcher keyed by `dedupe_key` and normalized `info_hash`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Blocklist {
    dedupe_keys: HashSet<String>,
    info_hashes: HashSet<String>,
}

impl Blocklist {
    /// Empty blocklist.
    pub fn new() -> Self {
        Self::default()
    }

    /// Inserts a blocked locator `dedupe_key`.
    pub fn insert_dedupe_key(&mut self, key: impl Into<String>) {
        let trimmed = key.into().trim().to_owned();
        if !trimmed.is_empty() {
            self.dedupe_keys.insert(trimmed);
        }
    }

    /// Inserts a blocked BitTorrent `info_hash` (normalized lowercase).
    pub fn insert_info_hash(&mut self, hash: impl AsRef<str>) {
        let norm = hash.as_ref().trim().to_ascii_lowercase();
        if !norm.is_empty() {
            self.info_hashes.insert(norm.clone());
            self.dedupe_keys.insert(format!("btih:{norm}"));
        }
    }

    /// Builder-style addition of a `dedupe_key`.
    pub fn with_dedupe_key(mut self, key: impl Into<String>) -> Self {
        self.insert_dedupe_key(key);
        self
    }

    /// Builder-style addition of an `info_hash`.
    pub fn with_info_hash(mut self, hash: impl AsRef<str>) -> Self {
        self.insert_info_hash(hash);
        self
    }

    /// Returns the matched key when `candidate` is blocklisted.
    pub fn matched_reason(&self, candidate: &ReleaseCandidate) -> Option<String> {
        let dedupe = candidate.locator.dedupe_key();
        if self.dedupe_keys.contains(&dedupe) {
            return Some(dedupe);
        }
        let hash = candidate
            .info_hash
            .as_ref()
            .or_else(|| candidate.locator.info_hash())
            .map(|h| h.as_str().to_ascii_lowercase());
        if let Some(h) = hash {
            if self.info_hashes.contains(&h) || self.dedupe_keys.contains(&format!("btih:{h}")) {
                return Some(format!("info_hash:{h}"));
            }
        }
        None
    }
}

/// Explainable step in a candidate's judging audit trail.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "rule", rename_all = "snake_case")]
pub enum JudgeReason {
    Blocklisted {
        matched_key: String,
    },
    BlockedGroup {
        group: String,
    },
    UnknownQuality,
    DisallowedQuality {
        quality: QualityRung,
    },
    BelowMinCustomScore {
        score: i32,
        min_required: i32,
    },
    RequiredCustomFormatMissing {
        format: String,
    },
    RuntimeSizeTooSmall {
        detail: String,
    },
    RuntimeSizeTooLarge {
        detail: String,
    },
    UpgradesDisabled,
    CutoffAlreadyMet {
        current_quality: QualityRung,
        current_custom_score: i32,
    },
    UpgradeDropsQuality {
        current: QualityRung,
        candidate: QualityRung,
    },
    UpgradeInsufficientCustomScore {
        current_score: i32,
        candidate_score: i32,
        min_delta: i32,
    },
    QualityRungAccepted {
        quality: QualityRung,
        rung_index: usize,
        points: i32,
    },
    CustomFormatMatched {
        format: String,
        points: i32,
    },
    SourceTierPreference {
        tier: SourceTier,
        points: i32,
    },
    UpgradeQualityClimb {
        from: QualityRung,
        to: QualityRung,
    },
    UpgradeCustomFormatGain {
        quality: QualityRung,
        score_delta: i32,
    },
    SeedersTieBreak {
        seeders: u32,
    },
    ProtocolDelayHold {
        hold_seconds: u64,
    },
}

/// Outcome of judging a single [`ReleaseCandidate`] against a profile.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "verdict", rename_all = "snake_case")]
pub enum CandidateVerdict {
    /// Candidate passed all checks and is ready to grab immediately.
    Chosen {
        quality: QualityRung,
        rung_index: usize,
        custom_format_score: i32,
        source_tier: SourceTier,
        total_score: i64,
        reasons: Vec<JudgeReason>,
    },
    /// Candidate passed all checks, but is held for a protocol delay window.
    Held {
        quality: QualityRung,
        rung_index: usize,
        custom_format_score: i32,
        source_tier: SourceTier,
        total_score: i64,
        hold_seconds: u64,
        reasons: Vec<JudgeReason>,
    },
    /// Candidate was refused by one or more hard-rejection or upgrade rules.
    Rejected { reasons: Vec<JudgeReason> },
}

impl CandidateVerdict {
    /// True when this verdict is [`CandidateVerdict::Chosen`].
    pub fn is_chosen(&self) -> bool {
        matches!(self, Self::Chosen { .. })
    }

    /// True when this verdict is [`CandidateVerdict::Held`].
    pub fn is_held(&self) -> bool {
        matches!(self, Self::Held { .. })
    }

    /// True when this verdict is [`CandidateVerdict::Rejected`].
    pub fn is_rejected(&self) -> bool {
        matches!(self, Self::Rejected { .. })
    }

    /// True when the candidate passed (`Chosen` or `Held`).
    pub fn is_passing(&self) -> bool {
        !self.is_rejected()
    }

    /// Audit trail reasons recorded while judging the candidate.
    pub fn reasons(&self) -> &[JudgeReason] {
        match self {
            Self::Chosen { reasons, .. }
            | Self::Held { reasons, .. }
            | Self::Rejected { reasons } => reasons,
        }
    }

    /// Total combined score for passing candidates (`None` when rejected).
    pub fn total_score(&self) -> Option<i64> {
        match self {
            Self::Chosen { total_score, .. } | Self::Held { total_score, .. } => Some(*total_score),
            Self::Rejected { .. } => None,
        }
    }

    /// Detected [`SourceTier`] for passing candidates.
    pub fn source_tier(&self) -> Option<SourceTier> {
        match self {
            Self::Chosen { source_tier, .. } | Self::Held { source_tier, .. } => Some(*source_tier),
            Self::Rejected { .. } => None,
        }
    }

    /// Detected [`QualityRung`] for passing candidates.
    pub fn quality(&self) -> Option<QualityRung> {
        match self {
            Self::Chosen { quality, .. } | Self::Held { quality, .. } => Some(*quality),
            Self::Rejected { .. } => None,
        }
    }

    /// Custom format score for passing candidates.
    pub fn custom_format_score(&self) -> Option<i32> {
        match self {
            Self::Chosen {
                custom_format_score,
                ..
            }
            | Self::Held {
                custom_format_score,
                ..
            } => Some(*custom_format_score),
            Self::Rejected { .. } => None,
        }
    }
}

/// Evaluates one [`ReleaseCandidate`] without runtime size bounds (`runtime_minutes = None`).
pub fn evaluate_candidate(
    candidate: &ReleaseCandidate,
    current_installed: Option<&InstalledFile>,
    profile: &ProfileRules,
    blocklist: &Blocklist,
) -> CandidateVerdict {
    evaluate_candidate_with_runtime(candidate, current_installed, profile, blocklist, None)
}

/// Evaluates one [`ReleaseCandidate`] with optional `runtime_minutes` for MiB/min fake detection.
pub fn evaluate_candidate_with_runtime(
    candidate: &ReleaseCandidate,
    current_installed: Option<&InstalledFile>,
    profile: &ProfileRules,
    blocklist: &Blocklist,
    runtime_minutes: Option<u32>,
) -> CandidateVerdict {
    let parsed = smart_parse(&candidate.release.name);
    let traits = ExtractedTraits::from_parsed(&parsed, Some(&candidate.release));
    let quality_opt = QualityRung::from_parsed(&parsed, Some(&candidate.release));
    let (base_custom_score, base_matched) = profile.custom_weights.score_traits(&traits);
    let (rule_custom_score, rule_matched, missing_required) =
        profile.score_custom_rules(&candidate.release.name);
    let custom_score = base_custom_score.saturating_add(rule_custom_score);
    let mut matched_formats: Vec<(String, i32)> = base_matched
        .into_iter()
        .map(|(k, pts)| (k.to_owned(), pts))
        .collect();
    matched_formats.extend(rule_matched);

    let hard_rejections = collect_hard_rejections(
        candidate,
        profile,
        blocklist,
        &traits,
        quality_opt,
        (custom_score, &missing_required),
        runtime_minutes,
    );
    if !hard_rejections.is_empty() {
        return CandidateVerdict::Rejected {
            reasons: hard_rejections,
        };
    }

    let Some(quality) = quality_opt else {
        return CandidateVerdict::Rejected {
            reasons: vec![JudgeReason::UnknownQuality],
        };
    };
    let Some(rung_index) = profile.rung_position(quality) else {
        return CandidateVerdict::Rejected {
            reasons: vec![JudgeReason::DisallowedQuality { quality }],
        };
    };

    let mut upgrade_reasons = Vec::new();
    if let Some(current) = current_installed {
        if let Err(rejection) =
            check_upgrade_eligibility(profile, current, quality, rung_index, custom_score)
        {
            return CandidateVerdict::Rejected {
                reasons: vec![rejection],
            };
        }
        record_upgrade_gain(
            &mut upgrade_reasons,
            profile,
            current,
            quality,
            custom_score,
        );
    }

    build_passing_verdict(
        candidate,
        profile,
        quality,
        rung_index,
        custom_score,
        &matched_formats,
        upgrade_reasons,
    )
}

fn collect_hard_rejections(
    candidate: &ReleaseCandidate,
    profile: &ProfileRules,
    blocklist: &Blocklist,
    traits: &ExtractedTraits,
    quality_opt: Option<QualityRung>,
    (custom_score, missing_required): (i32, &[String]),
    runtime_minutes: Option<u32>,
) -> Vec<JudgeReason> {
    let mut rejections = Vec::new();
    if let Some(matched_key) = blocklist.matched_reason(candidate) {
        rejections.push(JudgeReason::Blocklisted { matched_key });
    }
    for group in &traits.groups {
        if profile
            .blocked_groups
            .iter()
            .any(|blocked| blocked.trim().eq_ignore_ascii_case(group))
        {
            rejections.push(JudgeReason::BlockedGroup {
                group: group.clone(),
            });
        }
    }
    for missing in missing_required {
        rejections.push(JudgeReason::RequiredCustomFormatMissing {
            format: missing.clone(),
        });
    }
    match quality_opt {
        None => rejections.push(JudgeReason::UnknownQuality),
        Some(q) if profile.rung_position(q).is_none() => {
            rejections.push(JudgeReason::DisallowedQuality { quality: q });
        }
        Some(_) => {}
    }
    if custom_score < profile.min_custom_score {
        rejections.push(JudgeReason::BelowMinCustomScore {
            score: custom_score,
            min_required: profile.min_custom_score,
        });
    }
    check_runtime_size_guard(
        &mut rejections,
        candidate.release.size_bytes,
        runtime_minutes,
        profile,
    );
    rejections
}

fn check_runtime_size_guard(
    rejections: &mut Vec<JudgeReason>,
    size_bytes: Option<u64>,
    runtime_minutes: Option<u32>,
    profile: &ProfileRules,
) {
    let Some(bytes) = size_bytes else {
        return;
    };
    if bytes == 0 && profile.min_mib_per_min.is_some() {
        rejections.push(JudgeReason::RuntimeSizeTooSmall {
            detail: "0.00 MiB total (empty payload)".to_owned(),
        });
        return;
    }
    let Some(mins) = runtime_minutes.filter(|&m| m > 0) else {
        return;
    };
    let mib = (bytes as f64) / (1024.0 * 1024.0);
    let mib_per_min = mib / f64::from(mins);
    if let Some(min_rate) = profile.min_mib_per_min {
        if mib_per_min < min_rate {
            rejections.push(JudgeReason::RuntimeSizeTooSmall {
                detail: format!("{mib_per_min:.2} MiB/min < min {min_rate:.2} MiB/min"),
            });
        }
    }
    if let Some(max_rate) = profile.max_mib_per_min {
        if mib_per_min > max_rate {
            rejections.push(JudgeReason::RuntimeSizeTooLarge {
                detail: format!("{mib_per_min:.2} MiB/min > max {max_rate:.2} MiB/min"),
            });
        }
    }
}

fn check_upgrade_eligibility(
    profile: &ProfileRules,
    current: &InstalledFile,
    cand_quality: QualityRung,
    cand_rung_idx: usize,
    cand_custom_score: i32,
) -> Result<(), JudgeReason> {
    if !profile.upgrade_allowed {
        return Err(JudgeReason::UpgradesDisabled);
    }
    if profile.is_cutoff_met(current) {
        return Err(JudgeReason::CutoffAlreadyMet {
            current_quality: current.quality,
            current_custom_score: current.custom_format_score,
        });
    }
    match profile.effective_rung_order(current.quality) {
        (true, cur_idx) => {
            if cand_rung_idx < cur_idx {
                return Err(JudgeReason::UpgradeDropsQuality {
                    current: current.quality,
                    candidate: cand_quality,
                });
            }
            if cand_rung_idx == cur_idx {
                let min_delta = profile.min_upgrade_custom_score_delta.max(1);
                let delta = cand_custom_score - current.custom_format_score;
                if delta < min_delta {
                    return Err(JudgeReason::UpgradeInsufficientCustomScore {
                        current_score: current.custom_format_score,
                        candidate_score: cand_custom_score,
                        min_delta,
                    });
                }
            }
        }
        (false, _) => {
            if cand_quality < current.quality {
                return Err(JudgeReason::UpgradeDropsQuality {
                    current: current.quality,
                    candidate: cand_quality,
                });
            }
        }
    }
    Ok(())
}

fn record_upgrade_gain(
    reasons: &mut Vec<JudgeReason>,
    profile: &ProfileRules,
    current: &InstalledFile,
    cand_quality: QualityRung,
    cand_custom_score: i32,
) {
    let climbed = match (
        profile.rung_position(current.quality),
        profile.rung_position(cand_quality),
    ) {
        (Some(cur_idx), Some(cand_idx)) => cand_idx > cur_idx,
        _ => cand_quality > current.quality,
    };
    if climbed {
        reasons.push(JudgeReason::UpgradeQualityClimb {
            from: current.quality,
            to: cand_quality,
        });
    } else {
        reasons.push(JudgeReason::UpgradeCustomFormatGain {
            quality: cand_quality,
            score_delta: cand_custom_score - current.custom_format_score,
        });
    }
}

fn build_passing_verdict(
    candidate: &ReleaseCandidate,
    profile: &ProfileRules,
    quality: QualityRung,
    rung_index: usize,
    custom_format_score: i32,
    matched_formats: &[(String, i32)],
    upgrade_reasons: Vec<JudgeReason>,
) -> CandidateVerdict {
    let source_tier = SourceTier::from_candidate(candidate);
    let quality_points = quality.base_points() + (rung_index as i32 * 2);
    let source_points = source_tier.bonus_points();
    let total_score =
        i64::from(quality_points) + i64::from(custom_format_score) + i64::from(source_points);

    let mut reasons = Vec::with_capacity(4 + matched_formats.len() + upgrade_reasons.len());
    reasons.push(JudgeReason::QualityRungAccepted {
        quality,
        rung_index,
        points: quality_points,
    });
    for (name, pts) in matched_formats {
        reasons.push(JudgeReason::CustomFormatMatched {
            format: name.clone(),
            points: *pts,
        });
    }
    reasons.push(JudgeReason::SourceTierPreference {
        tier: source_tier,
        points: source_points,
    });
    reasons.extend(upgrade_reasons);
    if let Some(seeders) = candidate.seeders.filter(|&s| s > 0) {
        reasons.push(JudgeReason::SeedersTieBreak { seeders });
    }

    if source_tier == SourceTier::NativeTorrent && profile.torrent_hold_seconds > 0 {
        reasons.push(JudgeReason::ProtocolDelayHold {
            hold_seconds: profile.torrent_hold_seconds,
        });
        CandidateVerdict::Held {
            quality,
            rung_index,
            custom_format_score,
            source_tier,
            total_score,
            hold_seconds: profile.torrent_hold_seconds,
            reasons,
        }
    } else {
        CandidateVerdict::Chosen {
            quality,
            rung_index,
            custom_format_score,
            source_tier,
            total_score,
            reasons,
        }
    }
}

/// The winning candidate chosen by [`pick_best_candidate`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectedCandidate<'a> {
    pub index: usize,
    pub candidate: &'a ReleaseCandidate,
    pub verdict: CandidateVerdict,
}

/// Result of single-best-edition selection across all offered candidates.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CandidateSelection<'a> {
    /// Winning candidate (`None` when every candidate was rejected or input was empty).
    pub winner: Option<SelectedCandidate<'a>>,
    /// Per-candidate verdict and audit trail in the same order as `candidates`.
    pub evaluations: Vec<CandidateVerdict>,
}

/// Evaluates all candidates and selects the single best edition (`runtime_minutes = None`).
pub fn pick_best_candidate<'a>(
    candidates: &'a [ReleaseCandidate],
    current_installed: Option<&InstalledFile>,
    profile: &ProfileRules,
    blocklist: &Blocklist,
) -> CandidateSelection<'a> {
    pick_best_candidate_with_runtime(candidates, current_installed, profile, blocklist, None)
}

/// Evaluates all candidates (with optional `runtime_minutes`) and picks the single best edition.
pub fn pick_best_candidate_with_runtime<'a>(
    candidates: &'a [ReleaseCandidate],
    current_installed: Option<&InstalledFile>,
    profile: &ProfileRules,
    blocklist: &Blocklist,
    runtime_minutes: Option<u32>,
) -> CandidateSelection<'a> {
    let evaluations: Vec<CandidateVerdict> = candidates
        .iter()
        .map(|cand| {
            evaluate_candidate_with_runtime(
                cand,
                current_installed,
                profile,
                blocklist,
                runtime_minutes,
            )
        })
        .collect();

    let mut best_idx: Option<usize> = None;
    for (idx, verdict) in evaluations.iter().enumerate() {
        if !verdict.is_passing() {
            continue;
        }
        let Some(prev_idx) = best_idx else {
            best_idx = Some(idx);
            continue;
        };
        if let (Some(curr_cand), Some(prev_cand), Some(prev_verdict)) = (
            candidates.get(idx),
            candidates.get(prev_idx),
            evaluations.get(prev_idx),
        ) {
            if candidate_rank_key(curr_cand, verdict) > candidate_rank_key(prev_cand, prev_verdict)
            {
                best_idx = Some(idx);
            }
        }
    }

    let winner = best_idx.and_then(|index| {
        let candidate = candidates.get(index)?;
        let verdict = evaluations.get(index)?.clone();
        Some(SelectedCandidate {
            index,
            candidate,
            verdict,
        })
    });

    CandidateSelection {
        winner,
        evaluations,
    }
}

/// Deterministic comparison key for passing candidates:
/// `(is_chosen_not_held, total_score, source_tier, rung_index, custom_format_score, seeders)`.
fn candidate_rank_key(
    candidate: &ReleaseCandidate,
    verdict: &CandidateVerdict,
) -> (bool, i64, SourceTier, usize, i32, u32) {
    match verdict {
        CandidateVerdict::Chosen {
            rung_index,
            custom_format_score,
            source_tier,
            total_score,
            ..
        } => (
            true,
            *total_score,
            *source_tier,
            *rung_index,
            *custom_format_score,
            candidate.seeders.unwrap_or(0),
        ),
        CandidateVerdict::Held {
            rung_index,
            custom_format_score,
            source_tier,
            total_score,
            ..
        } => (
            false,
            *total_score,
            *source_tier,
            *rung_index,
            *custom_format_score,
            candidate.seeders.unwrap_or(0),
        ),
        CandidateVerdict::Rejected { .. } => (false, i64::MIN, SourceTier::NativeTorrent, 0, 0, 0),
    }
}

/// Evaluates `candidate` against `profile` and `blocklist` and formats a UI-ready
/// [`ReleaseVerdict`] ("Why Chosen / Why Rejected" — ADR 0020 P0.3).
pub fn explain_candidate_verdict(
    candidate: &ReleaseCandidate,
    current_installed: Option<&InstalledFile>,
    profile: &ProfileRules,
    blocklist: &Blocklist,
    runtime_minutes: Option<u32>,
) -> ReleaseVerdict {
    let parsed = smart_parse(&candidate.release.name);
    let detected_rung =
        QualityRung::from_parsed(&parsed, Some(&candidate.release)).map(|q| q.as_str().to_owned());
    let source_tier = SourceTier::from_candidate(candidate);
    let verdict = evaluate_candidate_with_runtime(
        candidate,
        current_installed,
        profile,
        blocklist,
        runtime_minutes,
    );

    let mut matched_traits = Vec::new();
    let mut rejection_reasons = Vec::new();
    for reason in verdict.reasons() {
        match reason {
            JudgeReason::QualityRungAccepted {
                quality, points, ..
            } => {
                matched_traits.push(TraitScore {
                    label: quality.as_str().to_owned(),
                    points: *points,
                });
            }
            JudgeReason::CustomFormatMatched { format, points } => {
                matched_traits.push(TraitScore {
                    label: humanize_format_label(format),
                    points: *points,
                });
            }
            JudgeReason::SourceTierPreference { tier, points } if *points != 0 => {
                matched_traits.push(TraitScore {
                    label: humanize_tier_label(*tier),
                    points: *points,
                });
            }
            JudgeReason::Blocklisted { matched_key } => {
                rejection_reasons.push(format!("Blocklisted ({matched_key})"));
            }
            JudgeReason::BlockedGroup { group } => {
                rejection_reasons.push(format!("Blocked release group: {group}"));
            }
            JudgeReason::RequiredCustomFormatMissing { format } => {
                rejection_reasons.push(format!("Missing required format: {format}"));
            }
            JudgeReason::UnknownQuality => {
                rejection_reasons.push("Unrecognized resolution/source quality".to_owned());
            }
            JudgeReason::DisallowedQuality { quality } => {
                rejection_reasons.push(format!("Quality {quality} not allowed by profile"));
            }
            JudgeReason::BelowMinCustomScore {
                score,
                min_required,
            } => {
                rejection_reasons
                    .push(format!("Custom score {score} below minimum {min_required}"));
            }
            JudgeReason::RuntimeSizeTooSmall { detail } => {
                rejection_reasons.push(format!("Size below bitrate floor ({detail})"));
            }
            JudgeReason::RuntimeSizeTooLarge { detail } => {
                rejection_reasons.push(format!("Size exceeds bitrate ceiling ({detail})"));
            }
            JudgeReason::UpgradesDisabled => {
                rejection_reasons.push("Quality upgrades disabled in profile".to_owned());
            }
            JudgeReason::CutoffAlreadyMet {
                current_quality, ..
            } => {
                rejection_reasons.push(format!("Cutoff already met ({current_quality})"));
            }
            JudgeReason::UpgradeDropsQuality { current, candidate } => {
                rejection_reasons.push(format!(
                    "Would downgrade quality ({current} -> {candidate})"
                ));
            }
            JudgeReason::UpgradeInsufficientCustomScore {
                current_score,
                candidate_score,
                min_delta,
            } => {
                rejection_reasons.push(format!(
                    "Score gain +{} below required +{min_delta} (current {current_score})",
                    candidate_score - current_score
                ));
            }
            _ => {}
        }
    }

    let total_score = verdict
        .total_score()
        .and_then(|s| i32::try_from(s).ok())
        .unwrap_or_else(|| profile.score_release_name(&candidate.release.name));

    ReleaseVerdict {
        accepted: verdict.is_passing(),
        total_score,
        quality_rung: verdict
            .quality()
            .map(|q| q.as_str().to_owned())
            .or(detected_rung),
        source_tier: source_tier.as_str().to_owned(),
        matched_traits,
        rejection_reasons,
    }
}

fn humanize_format_label(raw: &str) -> String {
    match raw {
        "viet_dub" => "VietDub".to_owned(),
        "viet_sub" => "VietSub".to_owned(),
        "dolby_vision" => "Dolby Vision".to_owned(),
        "hdr10_plus" => "HDR10+".to_owned(),
        "hdr" => "HDR".to_owned(),
        "av1" => "AV1".to_owned(),
        "hevc" => "HEVC".to_owned(),
        "atmos" => "Atmos".to_owned(),
        other => other.to_owned(),
    }
}

fn humanize_tier_label(tier: SourceTier) -> String {
    match tier {
        SourceTier::FshareVip => "Fshare VIP".to_owned(),
        SourceTier::CachedDebrid => "Cached Debrid".to_owned(),
        SourceTier::DirectHttp => "Direct HTTP".to_owned(),
        SourceTier::NativeTorrent => "BitTorrent".to_owned(),
    }
}
