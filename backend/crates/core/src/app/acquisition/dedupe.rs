//! Duplicate detection (`specs/acquisition.md` rules 41 to 43).
//!
//! Two requests are the same thing when their locators have the same
//! [`Locator::dedupe_key`]: the same info hash for a torrent, otherwise the same
//! location. A second request for something that is still being fetched is
//! refused and the existing acquisition is returned, so the caller can answer
//! "already exists" with a typed result instead of a message to be matched.
//!
//! Failed and cancelled acquisitions do not block a new request (rule 42). A
//! completed one does not either: the repository port cannot find finished rows
//! by locator, and a second copy is harmless because placement never overwrites.

use crate::{
    domain::{acquisition::Acquisition, locator::Locator, media::Target, CoreError},
    ports::AcquisitionRepo,
};

/// The answer to "is this already being fetched?".
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DuplicateCheck {
    /// Nothing unfinished has this locator.
    Free,
    /// This acquisition is still unfinished and has the same locator.
    Exists(Box<Acquisition>),
}

/// Looks for an unfinished acquisition with the same locator whose requested
/// file selection overlaps `(target, selected_files)`.
pub async fn check(
    repo: &dyn AcquisitionRepo,
    locator: &Locator,
    target: Option<&Target>,
    selected_files: &[String],
) -> Result<DuplicateCheck, CoreError> {
    let active = repo.find_active_by_locator(&locator.dedupe_key()).await?;
    // The oldest conflicting unfinished one is "the" existing acquisition.
    Ok(active
        .into_iter()
        .filter(|existing| selection_conflicts(existing, target, selected_files))
        .min_by_key(|acquisition| acquisition.created_at)
        .map_or(DuplicateCheck::Free, |existing| {
            DuplicateCheck::Exists(Box::new(existing))
        }))
}

fn selection_conflicts(
    existing: &Acquisition,
    target: Option<&Target>,
    selected_files: &[String],
) -> bool {
    let existing_files = existing.plan.selected_files();
    if existing.target.as_ref() == target && existing_files == selected_files {
        return true;
    }
    if existing_files.is_empty() && matches!(existing.target, None | Some(Target::Movie)) {
        return true;
    }
    if existing_files.is_empty() {
        if let (Some(Target::Season { season: es }), Some(Target::Episode { season: ns, .. })) =
            (existing.target.as_ref(), target)
        {
            if es == ns {
                return true;
            }
        }
    }
    if !existing_files.is_empty() && !selected_files.is_empty() {
        return existing_files
            .iter()
            .any(|ef| selected_files.iter().any(|nf| ef.eq_ignore_ascii_case(nf)));
    }
    false
}
