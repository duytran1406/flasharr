//! The placement planner: from an acquisition, its files and the settings to the
//! list of files to put in the library, where, and how. Pure: it touches no file.
//!
//! Rules: `specs/placement-import.md` sections 2.1 and 2.6, with these fixes of
//! legacy behaviour: every name is sanitised (rule 7); the folder comes from the
//! acquisition's media, never from a file name, so a better file name arriving
//! later cannot change the year of the folder (rule 8); a file that cannot be
//! placed is skipped and reported instead of failing the whole pack (rule 33);
//! only paths that really are under the download root are re-rooted for symlinks
//! (rule 28).

use std::path::{Component, Path, PathBuf};

use super::{
    config::{ExistingTitleTarget, PlacementConfig},
    naming::{
        classify, episode_file_name, episode_number, episode_number_for_season, is_inside,
        movie_file_name, movie_folder, safe_relative, season_folder, series_folder, FileKind,
    },
};
use crate::{
    domain::{
        acquisition::Acquisition,
        media::{MediaKind, MediaRef, Target},
        plan::{Executor, Transport},
        CoreError, Locator,
    },
    ports::LinkKind,
};

/// Why an acquisition has nothing to place at all. Its files stay where they are.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotApplicable {
    /// The acquisition says nothing about what it is, for example a pasted link.
    NoMediaInfo,
    /// A series without an episode or a season to name the files after.
    NoTarget,
    /// The library root for this kind of media is not configured.
    RootNotSet(MediaKind),
    /// The acquisition has no files yet.
    NoFiles,
}

/// Why one file is not placed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SkipReason {
    /// Subtitles, images, checksums and the like.
    NotVideo,
    /// A sample, a trailer or an extra.
    Extra,
    /// A video that is not the one wanted: another file is larger.
    NotTheMainVideo,
    /// A video in a season pack whose name says no season and episode.
    NoEpisodeNumber,
    /// A video of another season than the one asked for.
    OtherSeason { found: u32 },
    /// Another file in the pack is the same episode and is larger.
    DuplicateEpisode { season: u32, episode: u32 },
    /// The user chose to skip overwriting an existing file at the destination.
    UserSkippedConflict,
}

/// One file to place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlannedMove {
    /// Position in `Acquisition::files`.
    pub index: usize,
    /// The file's name in the acquisition.
    pub name: String,
    /// Where the file is now.
    pub source: PathBuf,
    /// What [`crate::ports::FileOps::place`] is given as the source. The same as
    /// `source`, except for a symlink when a real base is configured.
    pub link_source: PathBuf,
    /// Where the file goes.
    pub target: PathBuf,
    /// The library root `target` must stay inside.
    pub root: PathBuf,
    pub kind: LinkKind,
}

/// A file left out, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Skipped {
    pub index: usize,
    pub name: String,
    pub reason: SkipReason,
}

/// A file whose name or target is not acceptable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rejected {
    pub index: usize,
    pub name: String,
    pub error: CoreError,
}

/// What to do with the files of one acquisition. Every file is in exactly one of
/// the three lists.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Plan {
    pub moves: Vec<PlannedMove>,
    pub skipped: Vec<Skipped>,
    pub rejected: Vec<Rejected>,
}

/// The result of planning.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlanOutcome {
    NotApplicable(NotApplicable),
    Plan(Plan),
}

/// The folder an acquisition's files are downloaded into, below the download
/// root: its id. The supervisor gives this as `ClientJob::folder`, so placement
/// finds the files again.
pub fn download_folder(acquisition: &Acquisition) -> String {
    super::naming::sanitize_name(acquisition.id.as_str())
}

/// Plans the placement of `acquisition`, whose files are in `source_dir`.
pub fn plan(acquisition: &Acquisition, source_dir: &Path, config: &PlacementConfig) -> PlanOutcome {
    plan_with_target_folder(acquisition, source_dir, config, None)
}

/// Plans the placement of `acquisition`, optionally reusing a canonical catalog
/// folder (`existing`) when it is strictly confined inside a valid library root.
pub fn plan_with_target_folder(
    acquisition: &Acquisition,
    source_dir: &Path,
    config: &PlacementConfig,
    existing: Option<&ExistingTitleTarget>,
) -> PlanOutcome {
    let Some(media) = &acquisition.media else {
        return PlanOutcome::NotApplicable(NotApplicable::NoMediaInfo);
    };
    let library = &config.library;
    let configured = match media.kind {
        MediaKind::Movie => &library.movies_root,
        MediaKind::Series => &library.series_root,
    };
    if configured.trim().is_empty() {
        return PlanOutcome::NotApplicable(NotApplicable::RootNotSet(media.kind));
    }
    if acquisition.files.is_empty() {
        return PlanOutcome::NotApplicable(NotApplicable::NoFiles);
    }
    let default_root = PathBuf::from(configured.trim());
    let (root, existing_folder, season_folder) = match existing
        .and_then(|target| validate_existing_target(&default_root, target))
    {
        Some((effective_root, rel_folder, use_season_folder)) => {
            (effective_root, Some(rel_folder), use_season_folder)
        }
        None => (default_root, None, true),
    };
    let mut builder = Builder {
        acquisition,
        source_dir,
        config,
        root,
        existing_folder,
        season_folder,
        kind: link_kind(acquisition, config),
        plan: Plan::default(),
    };
    let candidates = builder.classify_files();
    match (media.kind, acquisition.target) {
        (MediaKind::Movie, _) => builder.movie(media, &candidates),
        (MediaKind::Series, Some(Target::Episode { season, episode })) => {
            // Only an explicit file selection may span seasons under an episode target.
            if builder.external()
                && !acquisition.plan.selected_files().is_empty()
                && acquisition.files.len() > 1
                && candidates.iter().any(|c| episode_number(&c.name).is_some())
            {
                builder.episodes(media, None, candidates);
            } else {
                builder.episode(media, season, episode, &candidates);
            }
        }
        (MediaKind::Series, Some(Target::Season { season })) => {
            builder.episodes(media, Some(season), candidates);
        }
        (MediaKind::Series, _) => return PlanOutcome::NotApplicable(NotApplicable::NoTarget),
    }
    // Every list in file order, whatever order the rules found them in.
    builder.plan.skipped.sort_by_key(|s| s.index);
    builder.plan.rejected.sort_by_key(|r| r.index);
    PlanOutcome::Plan(builder.plan)
}

/// Validates that `existing.folder` is strictly confined inside either its own
/// registered root (`existing.root`) or `default_root`, returning
/// `(effective_root, relative_title_folder, use_season_folder)`.
pub(super) fn validate_existing_target(
    default_root: &Path,
    existing: &ExistingTitleTarget,
) -> Option<(PathBuf, PathBuf, bool)> {
    let folder = existing.folder.as_path();
    if folder.as_os_str().is_empty() || !folder.is_absolute() {
        return None;
    }
    let mut candidate_roots: Vec<&Path> = Vec::with_capacity(2);
    if let Some(root) = existing
        .root
        .as_deref()
        .filter(|r| !r.as_os_str().is_empty() && r.is_absolute())
    {
        candidate_roots.push(root);
    }
    if !candidate_roots.contains(&default_root) {
        candidate_roots.push(default_root);
    }
    for root in candidate_roots {
        if let Some(rel) = relative_inside_root(root, folder) {
            return Some((
                root.to_path_buf(),
                rel,
                existing.season_folder.unwrap_or(true),
            ));
        }
    }
    None
}

fn relative_inside_root(root: &Path, folder: &Path) -> Option<PathBuf> {
    let stripped = folder.strip_prefix(root).ok()?;
    let mut clean = PathBuf::new();
    for comp in stripped.components() {
        match comp {
            Component::Normal(part) => clean.push(part),
            _ => return None,
        }
    }
    if clean.as_os_str().is_empty() {
        return None;
    }
    is_inside(root, &root.join(&clean)).then_some(clean)
}

/// The configured link kind, except that active torrents are never moved out
/// from under their seeding session: external clients fall back to `Symlink`
/// (rule 33) and embedded `NativeTorrent` downloads downgrade `Move` to
/// `Hardlink` (which `Placement::choose_kind` degrades to `Copy` across
/// filesystems).
fn link_kind(acquisition: &Acquisition, config: &PlacementConfig) -> LinkKind {
    if config.library.link_kind != LinkKind::Move {
        return config.library.link_kind;
    }
    match acquisition.plan.current().map(|step| &step.executor) {
        Some(Executor::External { .. }) => LinkKind::Symlink,
        Some(Executor::Engine {
            transport: Transport::NativeTorrent,
            ..
        }) => LinkKind::Hardlink,
        _ => LinkKind::Move,
    }
}

/// A video file of the acquisition that may be placed.
#[derive(Debug, Clone)]
struct Candidate {
    index: usize,
    name: String,
    relative: PathBuf,
    ext: String,
    size: u64,
}

struct Builder<'a> {
    acquisition: &'a Acquisition,
    source_dir: &'a Path,
    config: &'a PlacementConfig,
    root: PathBuf,
    existing_folder: Option<PathBuf>,
    season_folder: bool,
    kind: LinkKind,
    plan: Plan,
}

impl Builder<'_> {
    fn external(&self) -> bool {
        matches!(
            self.acquisition.plan.current().map(|step| &step.executor),
            Some(Executor::External { .. })
        )
    }

    /// Sorts the files into candidates, skipped and rejected files.
    fn classify_files(&mut self) -> Vec<Candidate> {
        let mut candidates = Vec::new();
        for (index, file) in self.acquisition.files.iter().enumerate() {
            if file
                .tracking
                .as_ref()
                .is_some_and(|tracking| !tracking.selected)
            {
                continue;
            }
            let name = file.name.clone();
            let relative = match safe_relative(&name) {
                Ok(relative) => relative,
                Err(error) => {
                    self.plan.rejected.push(Rejected { index, name, error });
                    continue;
                }
            };
            // Playback endpoints can return a successful MP4 error screen instead of the release.
            if matches!(&self.acquisition.locator, Locator::HostedFile { url }
                if url.expose().split(['?', '#']).next().is_some_and(|path|
                    path.contains("/playback/") || path.contains("/resolve/")))
                && matches!(
                    name.to_ascii_lowercase().as_str(),
                    "slate.mp4"
                        | "placeholder.mp4"
                        | "error.mp4"
                        | "uncached.mp4"
                        | "downloading.mp4"
                )
            {
                self.plan.rejected.push(Rejected {
                    index,
                    name,
                    error: CoreError::permanent(
                        "The provider returned a placeholder video. Choose another cached release.",
                    ),
                });
                continue;
            }
            match classify(&name) {
                FileKind::NotVideo => self.skip(index, name, SkipReason::NotVideo),
                FileKind::Extra => self.skip(index, name, SkipReason::Extra),
                FileKind::Video { ext } => candidates.push(Candidate {
                    index,
                    name,
                    relative,
                    ext,
                    size: file.size_bytes.unwrap_or(0),
                }),
            }
        }
        // Magnet downloads can include siblings outside the user's file selection.
        let selected = self.acquisition.plan.selected_files();
        let target = self.acquisition.target.as_ref();
        if self.external()
            && (!selected.is_empty()
                || (self.acquisition.files.len() > 1 && matches!(target, Some(Target::Episode { .. }))))
        {
            use crate::domain::release::file_select::select_torrent_file_indices;
            let paths: Vec<_> = self.acquisition.files.iter().map(|f| f.name.clone()).collect();
            match select_torrent_file_indices(&paths, target, selected) {
                Ok(Some(indices)) => candidates.retain(|c| indices.contains(&c.index)),
                Err(reason) => {
                    for c in candidates.drain(..) {
                        self.plan.rejected.push(Rejected {
                            index: c.index,
                            name: c.name,
                            error: CoreError::invalid(reason.clone()),
                        });
                    }
                }
                Ok(None) => {}
            }
        }
        candidates
    }

    fn skip(&mut self, index: usize, name: String, reason: SkipReason) {
        self.plan.skipped.push(Skipped {
            index,
            name,
            reason,
        });
    }

    /// The main video becomes `Title (Year)/Title (Year).ext`; other videos are skipped.
    fn movie(&mut self, media: &MediaRef, candidates: &[Candidate]) {
        let Some(main) = largest(candidates) else {
            return;
        };
        self.skip_others(candidates, main);
        let folder = self
            .existing_folder
            .clone()
            .unwrap_or_else(|| movie_folder(&media.title, media.year, None));
        let relative = folder.join(movie_file_name(
            &media.title,
            media.year,
            &candidates[main].ext,
        ));
        self.add_move(&candidates[main], relative);
    }

    /// The main video becomes `Series (Year)/Season n/Series (Year) - SnnEnn.ext`.
    fn episode(&mut self, media: &MediaRef, season: u32, episode: u32, candidates: &[Candidate]) {
        let Some(main) = largest(candidates) else {
            return;
        };
        self.skip_others(candidates, main);
        let relative = self.episode_path(media, season, episode, &candidates[main].ext);
        self.add_move(&candidates[main], relative);
    }

    /// Only a season request supplies context for season-less file names.
    fn episodes(&mut self, media: &MediaRef, season: Option<u32>, candidates: Vec<Candidate>) {
        let mut chosen: Vec<((u32, u32), Candidate)> = Vec::new();
        for candidate in candidates {
            let coordinates = match season {
                Some(s) => episode_number_for_season(&candidate.name, s),
                None => episode_number(&candidate.name),
            };
            let Some(pair @ (found, episode)) = coordinates else {
                self.skip(candidate.index, candidate.name, SkipReason::NoEpisodeNumber);
                continue;
            };
            if season.is_some_and(|s| found != s) {
                let reason = SkipReason::OtherSeason { found };
                self.skip(candidate.index, candidate.name, reason);
                continue;
            }
            match chosen.iter().position(|(seen, _)| *seen == pair) {
                None => chosen.push((pair, candidate)),
                Some(at) if candidate.size > chosen[at].1.size => {
                    let loser = std::mem::replace(&mut chosen[at], (pair, candidate)).1;
                    self.skip_duplicate(loser, found, episode);
                }
                Some(_) => self.skip_duplicate(candidate, found, episode),
            }
        }
        chosen.sort_by_key(|(_, candidate)| candidate.index);
        for ((season, episode), candidate) in chosen {
            let relative = self.episode_path(media, season, episode, &candidate.ext);
            self.add_move(&candidate, relative);
        }
    }

    fn skip_duplicate(&mut self, candidate: Candidate, season: u32, episode: u32) {
        let reason = SkipReason::DuplicateEpisode { season, episode };
        self.skip(candidate.index, candidate.name, reason);
    }

    fn skip_others(&mut self, candidates: &[Candidate], keep: usize) {
        for (at, candidate) in candidates.iter().enumerate() {
            if at != keep {
                let (index, name) = (candidate.index, candidate.name.clone());
                self.skip(index, name, SkipReason::NotTheMainVideo);
            }
        }
    }

    fn episode_path(&self, media: &MediaRef, season: u32, episode: u32, ext: &str) -> PathBuf {
        let folder = self
            .existing_folder
            .clone()
            .unwrap_or_else(|| PathBuf::from(series_folder(&media.title, media.year)));
        let dir = if self.season_folder {
            folder.join(season_folder(season))
        } else {
            folder
        };
        dir.join(episode_file_name(
            &media.title,
            media.year,
            season,
            episode,
            ext,
        ))
    }

    /// Adds a move to `root/relative_target`, or rejects it if that would leave the root.
    fn add_move(&mut self, candidate: &Candidate, relative_target: PathBuf) {
        let target = self.root.join(relative_target);
        if !is_inside(&self.root, &target) {
            self.plan.rejected.push(Rejected {
                index: candidate.index,
                name: candidate.name.clone(),
                error: CoreError::invalid("The library path would leave the library folder."),
            });
            return;
        }
        // qBittorrent reports the file itself as content_path for a single file.
        let source = if self.acquisition.files.len() == 1
            && self.acquisition.files[0].tracking.is_some()
            && self.source_dir.ends_with(&candidate.relative)
            && self.external()
        {
            self.source_dir.to_path_buf()
        } else {
            self.source_dir.join(&candidate.relative)
        };
        let link_source = self.link_source(&source);
        self.plan.moves.push(PlannedMove {
            index: candidate.index,
            name: candidate.name.clone(),
            source,
            link_source,
            target,
            root: self.root.clone(),
            kind: self.kind,
        });
    }

    /// For a symlink with a real base configured: the same file as the library
    /// manager sees it. Only a path under the download root is re-rooted.
    fn link_source(&self, source: &Path) -> PathBuf {
        let base = self.config.library.symlink_real_base.as_deref();
        match (self.kind, base) {
            (LinkKind::Symlink, Some(base)) => source
                .strip_prefix(&self.config.download_root)
                .map_or_else(|_| source.to_path_buf(), |rest| Path::new(base).join(rest)),
            _ => source.to_path_buf(),
        }
    }
}

/// The index of the largest candidate; the first one when sizes are equal.
fn largest(candidates: &[Candidate]) -> Option<usize> {
    let mut best: Option<usize> = None;
    for (at, candidate) in candidates.iter().enumerate() {
        if best.is_none_or(|b| candidate.size > candidates[b].size) {
            best = Some(at);
        }
    }
    best
}

#[cfg(test)]
#[path = "plan_tests.rs"]
mod tests;

#[cfg(test)]
mod native_torrent_tests {
    use std::path::Path;

    use super::*;
    use crate::{
        app::import::test_support::{acquisition, config, media},
        domain::{
            ids::{ClientId, ProviderId},
            media::{MediaKind, Target},
            plan::{Executor, Plan as StepPlan, Transport},
        },
    };

    fn planned(outcome: PlanOutcome) -> Plan {
        match outcome {
            PlanOutcome::Plan(plan) => plan,
            PlanOutcome::NotApplicable(reason) => panic!("expected a plan, got {reason:?}"),
        }
    }

    fn native_torrent_plan() -> StepPlan {
        StepPlan::new(vec![Executor::Engine {
            client: ClientId::new("engine").unwrap(),
            resolver: ProviderId::new("engine").unwrap(),
            transport: Transport::NativeTorrent,
        }])
        .unwrap()
    }

    #[test]
    fn move_is_downgraded_to_hardlink_for_native_torrent_but_preserved_for_http() {
        let source = Path::new("/downloads/a1");
        let http_acq = acquisition(
            "a1",
            Some(media(MediaKind::Movie, "Film", Some(2000))),
            Some(Target::Movie),
            &[("Film.2000.1080p.mkv", 100)],
        );
        let http_plan = planned(plan(&http_acq, source, &config(LinkKind::Move)));
        assert_eq!(http_plan.moves[0].kind, LinkKind::Move);

        let mut bt_acq = http_acq;
        bt_acq.plan = native_torrent_plan();
        let bt_move_plan = planned(plan(&bt_acq, source, &config(LinkKind::Move)));
        assert_eq!(bt_move_plan.moves[0].kind, LinkKind::Hardlink);

        // Explicit non-Move link kinds remain untouched for NativeTorrent.
        for explicit in [LinkKind::Hardlink, LinkKind::Copy, LinkKind::Symlink] {
            let bt_explicit = planned(plan(&bt_acq, source, &config(explicit)));
            assert_eq!(bt_explicit.moves[0].kind, explicit);
        }
    }
}
