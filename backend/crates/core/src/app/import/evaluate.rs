//! Download conflict evaluation engine.
//!
//! When placement detects that a destination file already exists on disk,
//! [`evaluate_acquisition`] compares the existing Library file (catalog metadata
//! and optional on-disk header probe) against the incoming download file and the
//! title's quality profile, producing an explainable recommendation so the user
//! can choose to **Overwrite** or **Skip** each conflict.

use std::path::Path;

use crate::{
    app::{
        embedded_arr::{
            importer::{
                basename_of, build_catalog_file_record, find_catalog_movie, find_catalog_series,
                parse_episode_numbers,
            },
            profiles::{
                evaluate_candidate, Blocklist, CandidateVerdict, InstalledFile, JudgeReason,
                ProfileRules, QualityRung,
            },
            scheduler::judge_support::profile_rules_from_catalog,
            store_port::{
                is_cutoff_met, CatalogEpisode, CatalogFile, CatalogMediaKind,
                CatalogQualityProfile, EmbeddedCatalogStore,
            },
        },
        import::{InspectedMoveStatus, Placement},
    },
    domain::{
        acquisition::{Acquisition, AcquisitionFileState, AcquisitionState},
        ids::{CandidateId, SourceId},
        media::{MediaKind, MediaRef, Target},
        media_probe::{self, ContainerFormat, MediaProbeReport, ProbeError},
        release::{smart_parse, CacheState, Coverage, Release, ReleaseCandidate, Resolution},
        CoreError,
    },
    ports::LibraryKind,
};

/// Suggested action for a file conflict.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConflictRecommendation {
    Overwrite,
    Skip,
    Review,
}

/// Classification of the incoming file relative to the existing file on disk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConflictVerdict {
    Upgrade,
    BetterCustomFormat,
    AdditionalEpisodes,
    SameQuality,
    Downgrade,
    UntrackedExisting,
    Unknown,
}

/// Summary of the quality profile governing the conflicting title.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EvaluationProfile {
    pub id: i64,
    pub name: String,
    pub cutoff_quality: String,
    pub upgrade_allowed: bool,
    pub allowed_qualities: Vec<String>,
}

/// Media and quality metadata snapshot for either side of a conflict.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileMediaSnapshot {
    pub path: String,
    pub file_name: String,
    pub original_release: Option<String>,
    pub size_bytes: Option<u64>,
    pub quality_name: Option<String>,
    pub quality_score: Option<i32>,
    pub custom_format_score: Option<i32>,
    pub total_score: Option<i32>,
    pub resolution: Option<String>,
    pub source: Option<String>,
    pub video_codec: Option<String>,
    pub audio_codec: Option<String>,
    pub audio_channels: Option<u32>,
    pub hdr_flags: Vec<String>,
    pub languages: Vec<String>,
    pub release_group: Option<String>,
    pub container: Option<String>,
    pub episodes: Vec<u32>,
    pub cutoff_met: Option<bool>,
    pub tracked_in_library: bool,
    pub imported_at: Option<i64>,
}

/// Computed comparison and recommendation for one conflicting file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConflictComparison {
    pub recommendation: ConflictRecommendation,
    pub verdict: ConflictVerdict,
    pub summary: String,
    pub size_delta_bytes: Option<i64>,
    pub score_delta: Option<i32>,
    pub profile_reasons: Vec<String>,
    pub covers_additional_episodes: Vec<u32>,
}

/// Full evaluation payload for one conflicting destination file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileConflictEvaluation {
    pub file_name: String,
    pub target_path: String,
    pub episode_label: Option<String>,
    pub source_exists: bool,
    pub current_resolution: Option<crate::domain::plan::ConflictResolution>,
    pub existing: FileMediaSnapshot,
    pub incoming: FileMediaSnapshot,
    pub comparison: ConflictComparison,
}

/// Complete evaluation report for an acquisition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AcquisitionEvaluation {
    pub acquisition_id: String,
    pub title: String,
    pub state: AcquisitionState,
    pub can_resolve: bool,
    pub cannot_resolve_reason: Option<String>,
    pub library_title: Option<String>,
    pub library_id: Option<i64>,
    pub media_kind: Option<MediaKind>,
    pub quality_profile: Option<EvaluationProfile>,
    pub conflicts: Vec<FileConflictEvaluation>,
    pub ready_files: usize,
    pub already_placed_files: usize,
    pub skipped_files: usize,
}

struct CatalogContext {
    library_id: i64,
    library_title: String,
    kind: LibraryKind,
    folder_path: String,
    profile: Option<CatalogQualityProfile>,
    rules: Option<ProfileRules>,
    files: Vec<CatalogFile>,
    episodes: Vec<CatalogEpisode>,
}

/// Evaluates an acquisition's placement plan against the live filesystem and
/// embedded Library catalog without mutating any state or file.
pub async fn evaluate_acquisition(
    acquisition: &Acquisition,
    placement: &Placement,
    catalog: Option<&dyn EmbeddedCatalogStore>,
) -> Result<AcquisitionEvaluation, CoreError> {
    let content_folder = acquisition
        .plan
        .current()
        .and_then(|step| step.content_path.as_deref())
        .map(Path::new);
    let inspection = placement
        .inspect_for_evaluation(acquisition, content_folder)
        .await?;
    let ctx = load_catalog_context(catalog, acquisition.media.as_ref()).await?;

    let quality_profile = ctx
        .as_ref()
        .and_then(|c| c.profile.as_ref())
        .map(|qp| EvaluationProfile {
            id: qp.id,
            name: qp.name.clone(),
            cutoff_quality: qp.cutoff_quality.clone(),
            upgrade_allowed: qp.upgrade_allowed,
            allowed_qualities: qp.items.clone(),
        });

    let mut conflicts = Vec::new();
    let mut ready_files = 0usize;
    let mut already_placed_files = 0usize;
    let mut skipped_files = inspection.skipped_count;

    for inspected in inspection.moves {
        match inspected.status {
            InspectedMoveStatus::AlreadyPlaced { .. } => already_placed_files += 1,
            InspectedMoveStatus::Ready { .. } => ready_files += 1,
            InspectedMoveStatus::UserSkipped => skipped_files += 1,
            InspectedMoveStatus::Conflict {
                source_exists,
                source_size,
                target_size,
            } => {
                let target_str = inspected.planned.target.to_string_lossy().into_owned();
                let source_str = inspected.planned.source.to_string_lossy().into_owned();
                let (existing_probe, incoming_probe, incoming_probe_error) =
                    probe_pair_blocking(target_str.clone(), source_exists.then_some(source_str))
                        .await;

                let existing_cat = ctx
                    .as_ref()
                    .and_then(|c| c.files.iter().find(|f| f.absolute_path == target_str));
                let catalog_kind = match ctx.as_ref().map(|c| c.kind) {
                    Some(LibraryKind::Radarr) => CatalogMediaKind::Movie,
                    Some(LibraryKind::Sonarr) => CatalogMediaKind::Episode,
                    None => match acquisition.media.as_ref().map(|m| m.kind) {
                        Some(MediaKind::Movie) => CatalogMediaKind::Movie,
                        _ => CatalogMediaKind::Episode,
                    },
                };
                let folder_hint = ctx.as_ref().map_or("", |c| c.folder_path.as_str());

                let existing = build_existing_snapshot(
                    existing_cat,
                    &target_str,
                    target_size,
                    catalog_kind,
                    folder_hint,
                    existing_probe.as_ref(),
                    ctx.as_ref().and_then(|c| c.profile.as_ref()),
                    ctx.as_ref().and_then(|c| c.rules.as_ref()),
                    ctx.as_ref().map_or(&[], |c| c.episodes.as_slice()),
                );
                let incoming = build_incoming_snapshot(
                    acquisition,
                    &inspected.planned.name,
                    &inspected.planned.source.to_string_lossy(),
                    source_size,
                    catalog_kind,
                    folder_hint,
                    incoming_probe.as_ref(),
                    ctx.as_ref().and_then(|c| c.profile.as_ref()),
                    ctx.as_ref().and_then(|c| c.rules.as_ref()),
                );

                let episode_label = format_episode_label(
                    &target_str,
                    acquisition.target,
                    &incoming.episodes,
                    &existing.episodes,
                );
                let comparison = compare_snapshots(
                    acquisition,
                    &existing,
                    &incoming,
                    ctx.as_ref().and_then(|c| c.rules.as_ref()),
                    incoming_probe_error.as_deref(),
                );
                let current_resolution = acquisition
                    .plan
                    .post()
                    .conflict_resolutions
                    .get(&inspected.planned.name)
                    .copied();

                conflicts.push(FileConflictEvaluation {
                    file_name: inspected.planned.name,
                    target_path: target_str,
                    episode_label,
                    source_exists,
                    current_resolution,
                    existing,
                    incoming,
                    comparison,
                });
            }
        }
    }

    let has_failed_tracked = acquisition.files.iter().any(|f| {
        f.tracking
            .as_ref()
            .is_some_and(|t| t.selected && t.ready && t.state == AcquisitionFileState::Failed)
    });
    let state_resolvable = (acquisition.state == AcquisitionState::Failed
        && acquisition.plan.download_done())
        || (matches!(
            acquisition.state,
            AcquisitionState::Downloading | AcquisitionState::Placing
        ) && has_failed_tracked);

    let (can_resolve, cannot_resolve_reason) = if !state_resolvable {
        (
            false,
            Some("This download is not in a placement-failed state that can be resolved.".into()),
        )
    } else if conflicts.iter().any(|c| !c.source_exists) {
        (
            true,
            Some(
                "One or more downloaded source files are missing from disk. You can still skip them or re-download the task."
                    .into(),
            ),
        )
    } else {
        (true, None)
    };

    Ok(AcquisitionEvaluation {
        acquisition_id: acquisition.id.to_string(),
        title: acquisition.title.clone(),
        state: acquisition.state,
        can_resolve,
        cannot_resolve_reason,
        library_title: ctx.as_ref().map(|c| c.library_title.clone()),
        library_id: ctx.as_ref().map(|c| c.library_id),
        media_kind: acquisition.media.as_ref().map(|m| m.kind),
        quality_profile,
        conflicts,
        ready_files,
        already_placed_files,
        skipped_files,
    })
}

async fn load_catalog_context(
    catalog: Option<&dyn EmbeddedCatalogStore>,
    media: Option<&MediaRef>,
) -> Result<Option<CatalogContext>, CoreError> {
    let (Some(store), Some(media)) = (catalog, media) else {
        return Ok(None);
    };
    match media.kind {
        MediaKind::Movie => {
            let Some(movie) = find_catalog_movie(store, media).await? else {
                return Ok(None);
            };
            let profile = store.get_quality_profile(movie.quality_profile_id).await?;
            let rules = profile.as_ref().map(profile_rules_from_catalog);
            let files = store.list_files_for_movie(movie.id).await?;
            Ok(Some(CatalogContext {
                library_id: movie.id,
                library_title: movie.title,
                kind: LibraryKind::Radarr,
                folder_path: movie.folder_path,
                profile,
                rules,
                files,
                episodes: Vec::new(),
            }))
        }
        MediaKind::Series => {
            let Some(series) = find_catalog_series(store, media).await? else {
                return Ok(None);
            };
            let profile = store.get_quality_profile(series.quality_profile_id).await?;
            let rules = profile.as_ref().map(profile_rules_from_catalog);
            let files = store.list_files_for_series(series.id).await?;
            let episodes = store.list_episodes(series.id).await?;
            Ok(Some(CatalogContext {
                library_id: series.id,
                library_title: series.title,
                kind: LibraryKind::Sonarr,
                folder_path: series.folder_path,
                profile,
                rules,
                files,
                episodes,
            }))
        }
    }
}

async fn probe_pair_blocking(
    target_path: String,
    source_path: Option<String>,
) -> (
    Option<MediaProbeReport>,
    Option<MediaProbeReport>,
    Option<String>,
) {
    tokio::task::spawn_blocking(move || {
        let existing_probe = match media_probe::probe_path(Path::new(&target_path)) {
            Ok(report) if report.container != ContainerFormat::Unknown => Some(report),
            _ => None,
        };
        let (incoming_probe, incoming_err) = match source_path {
            None => (None, None),
            Some(src) => match media_probe::probe_path(Path::new(&src)) {
                Ok(report) if report.container != ContainerFormat::Unknown => (Some(report), None),
                Ok(_) => (None, None),
                Err(ProbeError::Io(_)) => (None, None),
                Err(ProbeError::Safety(err)) => {
                    (None, Some(format!("Safety check failed: {err}")))
                }
                Err(ProbeError::MalformedContainer { container, reason }) => (
                    None,
                    Some(format!("Malformed {container:?} container: {reason}")),
                ),
            },
        };
        (existing_probe, incoming_probe, incoming_err)
    })
    .await
    .unwrap_or((None, None, None))
}

#[allow(clippy::too_many_arguments)]
fn build_existing_snapshot(
    catalog_file: Option<&CatalogFile>,
    target_path: &str,
    disk_size: Option<u64>,
    kind: CatalogMediaKind,
    folder_hint: &str,
    probe: Option<&MediaProbeReport>,
    profile: Option<&CatalogQualityProfile>,
    rules: Option<&ProfileRules>,
    episodes: &[CatalogEpisode],
) -> FileMediaSnapshot {
    let base_record = match catalog_file {
        Some(f) => f.clone(),
        None => build_catalog_file_record(
            kind,
            folder_hint,
            target_path,
            disk_size.and_then(|s| i64::try_from(s).ok()).unwrap_or(0),
            None,
            None,
        ),
    };
    let tracked = catalog_file.is_some();
    let release_for_score = base_record
        .original_release
        .as_deref()
        .unwrap_or_else(|| basename_of(target_path));
    let cf_score = if tracked {
        base_record.custom_format_score
    } else {
        rules
            .map(|r| r.score_release_name(release_for_score))
            .unwrap_or(base_record.custom_format_score)
    };
    let quality_score = base_record.quality_score;
    let total_score = quality_score.saturating_add(cf_score);
    let cutoff_met = profile.map(|p| is_cutoff_met(p, quality_score, cf_score));

    let mut ep_nums: Vec<u32> = if let Some(cf) = catalog_file {
        episodes
            .iter()
            .filter(|e| e.file_id == Some(cf.id))
            .map(|e| e.episode_number)
            .collect()
    } else {
        Vec::new()
    };
    if ep_nums.is_empty() && kind == CatalogMediaKind::Episode {
        if let Some((_, parsed_eps)) = parse_episode_numbers(target_path, None) {
            ep_nums = parsed_eps;
        }
    }
    ep_nums.sort_unstable();
    ep_nums.dedup();

    let effective_size = disk_size.or_else(|| {
        u64::try_from(base_record.size_bytes)
            .ok()
            .filter(|&s| s > 0)
    });

    snapshot_from_parts(
        target_path,
        base_record,
        effective_size,
        quality_score,
        cf_score,
        total_score,
        probe,
        ep_nums,
        cutoff_met,
        tracked,
        catalog_file.map(|f| f.imported_at),
    )
}

#[allow(clippy::too_many_arguments)]
fn build_incoming_snapshot(
    acquisition: &Acquisition,
    file_name: &str,
    source_path: &str,
    disk_size: Option<u64>,
    kind: CatalogMediaKind,
    folder_hint: &str,
    probe: Option<&MediaProbeReport>,
    profile: Option<&CatalogQualityProfile>,
    rules: Option<&ProfileRules>,
) -> FileMediaSnapshot {
    let hint = (!acquisition.title.trim().is_empty()).then_some(acquisition.title.as_str());
    let record = build_catalog_file_record(
        kind,
        folder_hint,
        file_name,
        disk_size.and_then(|s| i64::try_from(s).ok()).unwrap_or(0),
        hint,
        Some(acquisition.id.as_str()),
    );
    let score_from_file = rules.map(|r| r.score_release_name(file_name)).unwrap_or(0);
    let score_from_title = rules
        .map(|r| r.score_release_name(&acquisition.title))
        .unwrap_or(0);
    let cf_score = if rules.is_some() {
        score_from_file.max(score_from_title)
    } else {
        record.custom_format_score
    };
    let quality_score = record.quality_score;
    let total_score = quality_score.saturating_add(cf_score);
    let cutoff_met = profile.map(|p| is_cutoff_met(p, quality_score, cf_score));

    let mut ep_nums = if kind == CatalogMediaKind::Episode {
        parse_episode_numbers(file_name, acquisition.target)
            .or_else(|| parse_episode_numbers(&acquisition.title, acquisition.target))
            .map(|(_, eps)| eps)
            .unwrap_or_default()
    } else {
        Vec::new()
    };
    ep_nums.sort_unstable();
    ep_nums.dedup();

    snapshot_from_parts(
        source_path,
        record,
        disk_size,
        quality_score,
        cf_score,
        total_score,
        probe,
        ep_nums,
        cutoff_met,
        false,
        None,
    )
}

#[allow(clippy::too_many_arguments)]
fn snapshot_from_parts(
    path: &str,
    mut record: CatalogFile,
    size_bytes: Option<u64>,
    quality_score: i32,
    custom_format_score: i32,
    total_score: i32,
    probe: Option<&MediaProbeReport>,
    episodes: Vec<u32>,
    cutoff_met: Option<bool>,
    tracked_in_library: bool,
    imported_at: Option<i64>,
) -> FileMediaSnapshot {
    let mut audio_channels = None;
    let mut container = None;
    if let Some(report) = probe {
        container = match report.container {
            ContainerFormat::Matroska => Some("MKV".to_owned()),
            ContainerFormat::WebM => Some("WebM".to_owned()),
            ContainerFormat::Mp4 => Some("MP4".to_owned()),
            ContainerFormat::MpegTs => Some("MPEG-TS".to_owned()),
            ContainerFormat::Avi => Some("AVI".to_owned()),
            ContainerFormat::Unknown => None,
        };
        if record.resolution.is_none() {
            record.resolution = report.primary_resolution_label().map(str::to_owned);
        }
        if let Some(v) = report.video_tracks.first() {
            if record.video_codec.is_none() && !v.codec.is_empty() {
                record.video_codec = Some(v.codec.clone());
            }
            if let Some(hdr) = v.hdr_hint.as_deref() {
                let flag = if hdr.eq_ignore_ascii_case("DolbyVision") {
                    "DV"
                } else {
                    "HDR"
                };
                if !record.hdr_flags.iter().any(|f| f == flag) {
                    record.hdr_flags.push(flag.to_owned());
                }
            }
        }
        if let Some(a) = report.audio_tracks.first() {
            if record.audio_codec.is_none() && !a.codec.is_empty() {
                record.audio_codec = Some(a.codec.clone());
            }
            audio_channels = a.channels;
        }
        for (present, tag) in [
            (report.has_audio_lang("vi"), "vi-dub"),
            (report.has_embedded_subtitle_lang("vi"), "vi-sub"),
            (report.has_embedded_subtitle_lang("en"), "en-sub"),
        ] {
            if present && !record.languages.iter().any(|l| l == tag) {
                record.languages.push(tag.to_owned());
            }
        }
    }

    FileMediaSnapshot {
        path: path.to_owned(),
        file_name: basename_of(path).to_owned(),
        original_release: record.original_release,
        size_bytes,
        quality_name: Some(record.quality_name).filter(|s| !s.is_empty()),
        quality_score: Some(quality_score),
        custom_format_score: Some(custom_format_score),
        total_score: Some(total_score),
        resolution: record.resolution,
        source: record.source,
        video_codec: record.video_codec,
        audio_codec: record.audio_codec,
        audio_channels,
        hdr_flags: record.hdr_flags,
        languages: record.languages,
        release_group: record.release_group,
        container,
        episodes,
        cutoff_met,
        tracked_in_library,
        imported_at,
    }
}

fn compare_snapshots(
    acquisition: &Acquisition,
    existing: &FileMediaSnapshot,
    incoming: &FileMediaSnapshot,
    rules: Option<&ProfileRules>,
    incoming_probe_error: Option<&str>,
) -> ConflictComparison {
    let size_delta_bytes = match (incoming.size_bytes, existing.size_bytes) {
        (Some(inc), Some(ext)) => {
            i64::try_from(inc).ok().zip(i64::try_from(ext).ok()).map(|(i, e)| i - e)
        }
        _ => None,
    };
    let existing_total = existing.total_score.unwrap_or(0);
    let incoming_total = incoming.total_score.unwrap_or(0);
    let existing_q = existing.quality_score.unwrap_or(0);
    let incoming_q = incoming.quality_score.unwrap_or(0);
    let score_delta = Some(incoming_total - existing_total);

    let covers_additional_episodes: Vec<u32> = incoming
        .episodes
        .iter()
        .copied()
        .filter(|ep| !existing.episodes.contains(ep))
        .collect();

    let mut profile_reasons = Vec::new();
    if let Some(err) = incoming_probe_error {
        profile_reasons.push(err.to_owned());
        return ConflictComparison {
            recommendation: ConflictRecommendation::Skip,
            verdict: ConflictVerdict::Downgrade,
            summary: "Incoming file failed container safety verification.".into(),
            size_delta_bytes,
            score_delta,
            profile_reasons,
            covers_additional_episodes,
        };
    }

    let profile_verdict = rules.and_then(|r| {
        let existing_release = existing
            .original_release
            .as_deref()
            .unwrap_or(&existing.file_name);
        let installed = InstalledFile::from_release_name(existing_release, r).or_else(|| {
            existing
                .quality_name
                .as_deref()
                .and_then(QualityRung::parse_flexible)
                .map(|q| InstalledFile::new(q, existing.custom_format_score.unwrap_or(0)))
        });
        let incoming_name = incoming
            .original_release
            .as_deref()
            .unwrap_or(&incoming.file_name);
        let parsed_inc = smart_parse(incoming_name);
        let resolution = match parsed_inc
            .resolution
            .as_deref()
            .or(incoming.resolution.as_deref())
            .map(|s| s.to_ascii_lowercase())
            .as_deref()
        {
            Some("2160p" | "4k") => Some(Resolution::Uhd2160),
            Some("1080p") => Some(Resolution::Hd1080),
            Some("720p") => Some(Resolution::Hd720),
            Some("480p" | "576p" | "sd") => Some(Resolution::Sd),
            _ => None,
        };
        let (Ok(id), Ok(source)) = (CandidateId::new("eval"), SourceId::new("evaluation")) else {
            return None;
        };
        let candidate = ReleaseCandidate {
            id,
            source,
            release: Release {
                name: incoming_name.to_owned(),
                coverage: Coverage::Unknown,
                resolution,
                source: incoming.source.clone(),
                codec: incoming.video_codec.clone(),
                group: incoming.release_group.clone(),
                size_bytes: incoming.size_bytes,
                languages: incoming.languages.clone(),
            },
            locator: acquisition.locator.clone(),
            info_hash: acquisition.locator.info_hash().cloned(),
            seeders: None,
            cache: CacheState::Unknown,
            files: Vec::new(),
        };
        let verdict = evaluate_candidate(&candidate, installed.as_ref(), r, &Blocklist::new());
        for reason in verdict.reasons() {
            profile_reasons.push(describe_judge_reason(reason));
        }
        Some(verdict)
    });

    let (verdict, recommendation, summary) = match profile_verdict.as_ref() {
        Some(CandidateVerdict::Chosen { .. } | CandidateVerdict::Held { .. }) => {
            if incoming_q > existing_q {
                (
                    ConflictVerdict::Upgrade,
                    ConflictRecommendation::Overwrite,
                    format!(
                        "Incoming {} upgrades existing {} under the active quality profile.",
                        incoming.quality_name.as_deref().unwrap_or("release"),
                        existing.quality_name.as_deref().unwrap_or("file")
                    ),
                )
            } else {
                (
                    ConflictVerdict::BetterCustomFormat,
                    ConflictRecommendation::Overwrite,
                    "Incoming file achieves a higher custom format score under the active profile."
                        .into(),
                )
            }
        }
        _ if !covers_additional_episodes.is_empty() && incoming_q >= existing_q => {
            let extra = covers_additional_episodes
                .iter()
                .map(|e| format!("E{e:02}"))
                .collect::<Vec<_>>()
                .join(", ");
            (
                ConflictVerdict::AdditionalEpisodes,
                ConflictRecommendation::Overwrite,
                format!("Incoming release covers additional episode(s) ({extra}) not in the existing file."),
            )
        }
        Some(CandidateVerdict::Rejected { .. }) => {
            if incoming_total > existing_total {
                (
                    ConflictVerdict::Upgrade,
                    ConflictRecommendation::Review,
                    "Incoming file scores higher, but the quality profile blocked automatic upgrade."
                        .into(),
                )
            } else if incoming_total < existing_total {
                (
                    ConflictVerdict::Downgrade,
                    ConflictRecommendation::Skip,
                    "Incoming file scores lower than the existing file in Library.".into(),
                )
            } else if !existing.tracked_in_library {
                (
                    ConflictVerdict::UntrackedExisting,
                    ConflictRecommendation::Review,
                    "Existing file is on disk but not tracked in Library. Review before overwriting."
                        .into(),
                )
            } else {
                (
                    ConflictVerdict::SameQuality,
                    ConflictRecommendation::Skip,
                    "Incoming file matches the existing quality with no profile gain.".into(),
                )
            }
        }
        None => {
            if incoming_total > existing_total {
                (
                    ConflictVerdict::Upgrade,
                    ConflictRecommendation::Overwrite,
                    "Incoming file has a higher quality score than the existing file.".into(),
                )
            } else if incoming_total < existing_total {
                (
                    ConflictVerdict::Downgrade,
                    ConflictRecommendation::Skip,
                    "Incoming file has a lower quality score than the existing file.".into(),
                )
            } else if !existing.tracked_in_library {
                (
                    ConflictVerdict::UntrackedExisting,
                    ConflictRecommendation::Review,
                    "Existing file is on disk but not tracked in Library. Review before overwriting."
                        .into(),
                )
            } else {
                (
                    ConflictVerdict::SameQuality,
                    ConflictRecommendation::Skip,
                    "Incoming and existing files have the same quality score.".into(),
                )
            }
        }
    };

    ConflictComparison {
        recommendation,
        verdict,
        summary,
        size_delta_bytes,
        score_delta,
        profile_reasons,
        covers_additional_episodes,
    }
}

fn describe_judge_reason(reason: &JudgeReason) -> String {
    match reason {
        JudgeReason::Blocklisted { matched_key } => format!("Blocklisted ({matched_key})"),
        JudgeReason::BlockedGroup { group } => format!("Blocked release group ({group})"),
        JudgeReason::UnknownQuality => "Incoming quality could not be determined".into(),
        JudgeReason::DisallowedQuality { quality } => {
            format!("Quality {quality} is not allowed in this profile")
        }
        JudgeReason::BelowMinCustomScore {
            score,
            min_required,
        } => format!("Custom format score {score} is below minimum {min_required}"),
        JudgeReason::RequiredCustomFormatMissing { format } => {
            format!("Missing required custom format: {format}")
        }
        JudgeReason::RuntimeSizeTooSmall { detail } => format!("File too small: {detail}"),
        JudgeReason::RuntimeSizeTooLarge { detail } => format!("File too large: {detail}"),
        JudgeReason::UpgradesDisabled => "Upgrades are disabled in this quality profile".into(),
        JudgeReason::CutoffAlreadyMet {
            current_quality,
            current_custom_score,
        } => format!("Cutoff already met ({current_quality}, CF {current_custom_score})"),
        JudgeReason::UpgradeDropsQuality { current, candidate } => {
            format!("Would downgrade from {current} to {candidate}")
        }
        JudgeReason::UpgradeInsufficientCustomScore {
            current_score,
            candidate_score,
            min_delta,
        } => format!(
            "Custom format gain too small ({candidate_score} vs {current_score}, need +{min_delta})"
        ),
        JudgeReason::QualityRungAccepted { quality, .. } => format!("Quality accepted: {quality}"),
        JudgeReason::CustomFormatMatched { format, points } => {
            format!("Matched custom format {format} ({points:+})")
        }
        JudgeReason::SourceTierPreference { tier, points } => {
            format!("Source preference {tier:?} ({points:+})")
        }
        JudgeReason::UpgradeQualityClimb { from, to } => {
            format!("Quality upgrade from {from} to {to}")
        }
        JudgeReason::UpgradeCustomFormatGain {
            quality,
            score_delta,
        } => format!("Custom format upgrade at {quality} ({score_delta:+})"),
        JudgeReason::SeedersTieBreak { seeders } => format!("Seeders tie-break: {seeders}"),
        JudgeReason::ProtocolDelayHold { hold_seconds } => {
            format!("Protocol delay hold: {hold_seconds}s")
        }
    }
}

fn format_episode_label(
    target_path: &str,
    target: Option<Target>,
    incoming_eps: &[u32],
    existing_eps: &[u32],
) -> Option<String> {
    let season = parse_episode_numbers(target_path, target)
        .map(|(s, _)| s)
        .or(match target {
            Some(Target::Episode { season, .. } | Target::Season { season }) => Some(season),
            _ => None,
        })?;
    let eps = if !incoming_eps.is_empty() {
        incoming_eps
    } else if !existing_eps.is_empty() {
        existing_eps
    } else {
        return Some(format!("S{season:02}"));
    };
    if eps.len() == 1 {
        Some(format!("S{season:02}E{:02}", eps[0]))
    } else {
        Some(format!(
            "S{season:02}E{:02}–E{:02}",
            eps[0],
            eps[eps.len() - 1]
        ))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::{
        app::{
            embedded_arr::{
                importer::fold_title, CatalogEpisode, CatalogSeries, FakeEmbeddedCatalogStore,
            },
            import::{test_support, FixedConfig},
        },
        domain::{
            media::ExternalIds,
            plan::StepStatus,
        },
        ports::LinkKind,
        testing::FakeFileOps,
    };

    fn make_spidey_catalog() -> Arc<FakeEmbeddedCatalogStore> {
        Arc::new(FakeEmbeddedCatalogStore::with_seeded_defaults())
    }

    async fn setup_series(
        catalog: &FakeEmbeddedCatalogStore,
        existing_release: &str,
        existing_quality: &str,
        existing_q_score: i32,
        existing_size: i64,
        existing_path: &str,
    ) {
        let root = catalog
            .add_root_folder(LibraryKind::Sonarr, "/media/TV", 100)
            .await
            .unwrap();
        let series = catalog
            .insert_series(
                &CatalogSeries {
                    tvdb_id: 404_491,
                    tmdb_id: Some(127_635),
                    title: "Spidey and His Amazing Friends".into(),
                    title_folded: fold_title("Spidey and His Amazing Friends"),
                    year: Some(2021),
                    root_folder_id: root.id,
                    folder_path: "/media/TV/Spidey and His Amazing Friends (2021)".into(),
                    season_folder: true,
                    quality_profile_id: 1,
                    ..CatalogSeries::default()
                },
                &[],
                &[CatalogEpisode {
                    season_number: 3,
                    episode_number: 27,
                    title: "Zola's Novel Idea".into(),
                    has_file: false,
                    ..CatalogEpisode::default()
                }],
                100,
            )
            .await
            .unwrap();
        let file = CatalogFile {
            kind: CatalogMediaKind::Episode,
            series_id: Some(series.id),
            relative_path: "Season 3/Spidey and His Amazing Friends (2021) - S03E27.mkv".into(),
            absolute_path: existing_path.into(),
            size_bytes: existing_size,
            quality_name: existing_quality.into(),
            quality_score: existing_q_score,
            custom_format_score: 0,
            resolution: Some("1080p".into()),
            video_codec: Some("hevc".into()),
            original_release: Some(existing_release.into()),
            ..CatalogFile::default()
        };
        catalog
            .register_episode_file(series.id, &[(3, 27)], &file, false, 100)
            .await
            .unwrap();
    }

    fn failed_series_acq(id: &str, name: &str, size: u64) -> Acquisition {
        let mut acq = test_support::acquisition(
            id,
            Some(MediaRef {
                kind: MediaKind::Series,
                ids: ExternalIds {
                    tvdb: Some(404_491),
                    tmdb: Some(127_635),
                    imdb: None,
                },
                title: "Spidey and His Amazing Friends".into(),
                year: Some(2021),
            }),
            Some(Target::Season { season: 3 }),
            &[(name, size)],
        );
        acq.title = name.to_owned();
        acq.state = AcquisitionState::Failed;
        acq.plan.current_mut().unwrap().status = StepStatus::Done;
        acq.plan.post_mut().placement = StepStatus::Failed {
            reason: "already exists".into(),
        };
        acq
    }

    #[tokio::test]
    async fn evaluates_multi_episode_upgrade_against_existing_episode() {
        let target = "/media/TV/Spidey and His Amazing Friends (2021)/Season 3/Spidey and His Amazing Friends (2021) - S03E27.mkv";
        let incoming_name = "Marvels Spidey and His Amazing Friends S03E27E28 Zolas Novel Idea - Greatest Hits 1080p HULU WEB-DL DDP5 1 H 264-LAZY.mkv";
        let fs = Arc::new(FakeFileOps::new());
        fs.add_dir("/media/TV/Spidey and His Amazing Friends (2021)/Season 3");
        fs.add_file(target, 565_978_558);
        fs.add_file(format!("/downloads/a1/{incoming_name}"), 1_071_576_180);

        let catalog = make_spidey_catalog();
        setup_series(
            &catalog,
            "Spidey.And.His.Amazing.Friends.S03E27.1080p.HEVC.x265-MeGusta.mkv",
            "Unknown-1080p",
            120,
            565_978_558,
            target,
        )
        .await;

        let placement = Placement::new(fs, Arc::new(FixedConfig(test_support::config(LinkKind::Move))));
        let acq = failed_series_acq("a1", incoming_name, 1_071_576_180);
        let eval = evaluate_acquisition(&acq, &placement, Some(catalog.as_ref()))
            .await
            .unwrap();

        assert!(eval.can_resolve);
        assert_eq!(eval.conflicts.len(), 1);
        assert!(eval.quality_profile.is_some());
        let conflict = &eval.conflicts[0];
        assert!(conflict.source_exists);
        assert_eq!(conflict.episode_label.as_deref(), Some("S03E27–E28"));
        assert_eq!(conflict.existing.episodes, vec![27]);
        assert_eq!(conflict.incoming.episodes, vec![27, 28]);
        assert_eq!(conflict.comparison.covers_additional_episodes, vec![28]);
        assert_eq!(
            conflict.comparison.recommendation,
            ConflictRecommendation::Overwrite
        );
        assert!(conflict.comparison.size_delta_bytes.unwrap() > 0);
    }

    #[tokio::test]
    async fn evaluates_downgrade_as_skip() {
        let target = "/media/TV/Spidey and His Amazing Friends (2021)/Season 3/Spidey and His Amazing Friends (2021) - S03E27.mkv";
        let incoming_name = "Spidey.and.His.Amazing.Friends.S03E27.720p.HDTV.x264-LOL.mkv";
        let fs = Arc::new(FakeFileOps::new());
        fs.add_dir("/media/TV/Spidey and His Amazing Friends (2021)/Season 3");
        fs.add_file(target, 1_500_000_000);
        fs.add_file(format!("/downloads/a2/{incoming_name}"), 400_000_000);

        let catalog = make_spidey_catalog();
        setup_series(
            &catalog,
            "Spidey.and.His.Amazing.Friends.S03E27.1080p.BluRay.x264-GROUP.mkv",
            "bluray-1080p",
            400,
            1_500_000_000,
            target,
        )
        .await;

        let placement = Placement::new(fs, Arc::new(FixedConfig(test_support::config(LinkKind::Move))));
        let acq = failed_series_acq("a2", incoming_name, 400_000_000);
        let eval = evaluate_acquisition(&acq, &placement, Some(catalog.as_ref()))
            .await
            .unwrap();

        assert_eq!(eval.conflicts.len(), 1);
        assert_eq!(
            eval.conflicts[0].comparison.verdict,
            ConflictVerdict::Downgrade
        );
        assert_eq!(
            eval.conflicts[0].comparison.recommendation,
            ConflictRecommendation::Skip
        );
    }

    #[tokio::test]
    async fn evaluates_untracked_existing_file_and_missing_source() {
        let target = "/media/Movies/Film (2000)/Film (2000).mkv";
        let incoming_name = "Film.2000.1080p.WEB-DL.mkv";
        let fs = Arc::new(FakeFileOps::new());
        fs.add_dir("/media/Movies/Film (2000)");
        fs.add_file(target, 1_000);
        // Intentionally do NOT add source file to simulate missing download.

        let placement = Placement::new(fs, Arc::new(FixedConfig(test_support::config(LinkKind::Move))));
        let mut acq = test_support::acquisition(
            "m1",
            Some(test_support::media(MediaKind::Movie, "Film", Some(2000))),
            Some(Target::Movie),
            &[(incoming_name, 1_000)],
        );
        acq.state = AcquisitionState::Failed;
        acq.plan.current_mut().unwrap().status = StepStatus::Done;
        acq.plan.post_mut().placement = StepStatus::Failed {
            reason: "already exists".into(),
        };

        let eval = evaluate_acquisition(&acq, &placement, None).await.unwrap();
        assert_eq!(eval.conflicts.len(), 1);
        assert!(!eval.conflicts[0].source_exists);
        assert!(eval.cannot_resolve_reason.is_some());
        assert!(!eval.conflicts[0].existing.tracked_in_library);
    }
}
