//! The library state a season search needs.
//!
//! `core::ports::LibraryManager` knows a title, not its episodes: its
//! [`LibraryItem`](flasharr_core::ports::LibraryItem) says whether the manager
//! holds a file for the title as a whole. A season search needs to know which
//! episodes of a season are already there, so that it does not ask the add-ons
//! for them (B-SRCH-25).
//!
//! The trait lives here because the frozen `LibraryManager` port cannot carry
//! episode-level state. The Sonarr adapter of task M5 implements it; until then
//! a source without one searches every episode.

use std::collections::BTreeSet;

use async_trait::async_trait;
use flasharr_core::{
    domain::media::MediaRef,
    ports::{LibraryItem, LibraryManager},
};

/// The episodes of a season the library already holds.
#[async_trait]
pub trait EpisodeLibrary: Send + Sync {
    /// The episodes of `season` that already have a file, as episode numbers.
    ///
    /// An empty answer means the library holds none of them, which is also the
    /// answer when the title is unknown to the library.
    async fn present_episodes(
        &self,
        media: &MediaRef,
        season: u32,
    ) -> Result<BTreeSet<u32>, flasharr_core::domain::CoreError>;
}

/// A library manager that knows nothing about episodes.
///
/// It is the fallback when no adapter implements [`EpisodeLibrary`]: the season
/// search then asks the add-ons for every episode.
#[derive(Clone, Copy, Debug, Default)]
pub struct NoEpisodeLibrary;

#[async_trait]
impl EpisodeLibrary for NoEpisodeLibrary {
    async fn present_episodes(
        &self,
        _media: &MediaRef,
        _season: u32,
    ) -> Result<BTreeSet<u32>, flasharr_core::domain::CoreError> {
        Ok(BTreeSet::new())
    }
}

/// Wraps a [`LibraryManager`] so it can be used as an [`EpisodeLibrary`].
///
/// The manager's own answer is used only to decide whether the title is known
/// at all. When it holds a file for the title, no episode is known to be
/// missing from the episode-level data, so the search asks for all of them.
#[derive(Clone)]
pub struct ManagerAsEpisodeLibrary<M: LibraryManager> {
    manager: std::sync::Arc<M>,
}

impl<M: LibraryManager> ManagerAsEpisodeLibrary<M> {
    pub fn new(manager: std::sync::Arc<M>) -> Self {
        Self { manager }
    }
}

#[async_trait]
impl<M: LibraryManager> EpisodeLibrary for ManagerAsEpisodeLibrary<M> {
    async fn present_episodes(
        &self,
        media: &MediaRef,
        _season: u32,
    ) -> Result<BTreeSet<u32>, flasharr_core::domain::CoreError> {
        let item: Option<LibraryItem> = self.manager.lookup(media).await?;
        // The manager knows the title but not its episodes; nothing is skipped.
        let _ = item;
        Ok(BTreeSet::new())
    }
}

#[async_trait]
impl EpisodeLibrary for flasharr_core::app::embedded_arr::EmbeddedLibraryManager {
    async fn present_episodes(
        &self,
        media: &MediaRef,
        season: u32,
    ) -> Result<BTreeSet<u32>, flasharr_core::domain::CoreError> {
        let present = self.present_episodes_for_media(media, season).await?;
        Ok(present.into_iter().collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn the_fallback_reports_no_present_episodes() {
        let library = NoEpisodeLibrary;
        let media = MediaRef {
            kind: flasharr_core::domain::media::MediaKind::Series,
            ids: Default::default(),
            title: "Show".into(),
            year: None,
        };
        let present = library.present_episodes(&media, 1).await.unwrap();
        assert!(present.is_empty());
    }
}
