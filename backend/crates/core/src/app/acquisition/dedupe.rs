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
    domain::{acquisition::Acquisition, locator::Locator, CoreError},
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

/// Looks for an unfinished acquisition with the same locator.
pub async fn check(
    repo: &dyn AcquisitionRepo,
    locator: &Locator,
) -> Result<DuplicateCheck, CoreError> {
    let active = repo.find_active_by_locator(&locator.dedupe_key()).await?;
    // The oldest unfinished one is "the" existing acquisition.
    Ok(active
        .into_iter()
        .min_by_key(|acquisition| acquisition.created_at)
        .map_or(DuplicateCheck::Free, |existing| {
            DuplicateCheck::Exists(Box::new(existing))
        }))
}
