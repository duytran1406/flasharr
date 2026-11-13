//! What a search is for: one media title and the part of it wanted.
//!
//! The intent is built once (by the API layer or the emulation) from the media
//! details and its alternative titles; every source then gets one
//! [`SearchQuery`] built from the same intent, so all sources are judged
//! against the same titles. Sources that cannot answer the intent are skipped
//! by [`SearchIntent::query_for`] before any call is made, which keeps the
//! first source request within 500 ms of the search starting
//! (`ACCEPTANCE.md` B-SRCH-05, spec rule 2.3 FIX: enrichment is not run
//! sequentially in front of the fan-out).

use crate::{
    domain::media::{MediaRef, Target},
    ports::{SearchCaps, SearchQuery},
};

/// One search: a media title, the part of it wanted, and the titles to try.
///
/// The intent carries the aliases resolved by the metadata providers, so the
/// fan-out never re-resolves them (B-SRCH-07: a repeated search of the same
/// series does not re-fetch its episode index or aliases).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchIntent {
    pub media: MediaRef,
    pub target: Target,
    /// Other titles of the same media (translations, original title), best first.
    pub aliases: Vec<String>,
}

impl SearchIntent {
    /// The intent for a media title and the part of it wanted.
    pub fn from_media(media: MediaRef, target: Target, aliases: Vec<String>) -> Self {
        Self {
            media,
            target,
            aliases,
        }
    }

    /// A free-text intent: the query title is searched as-is, with no aliases
    /// and no target beyond the whole title.
    pub fn free_text(title: String) -> Self {
        let media = MediaRef {
            kind: crate::domain::media::MediaKind::Movie,
            ids: crate::domain::media::ExternalIds::default(),
            title,
            year: None,
        };
        Self {
            media,
            target: Target::Movie,
            aliases: Vec::new(),
        }
    }

    /// The query one source should be asked, or `None` when the source cannot
    /// answer this intent and must not be called.
    ///
    /// A source that cannot search the wanted target kind is skipped outright;
    /// a source that needs external ids (and a title alone will not do) is
    /// skipped when no id is known. Everything else gets the same query, so
    /// grouping later sees one shared identity per source.
    pub fn query_for(&self, caps: &SearchCaps) -> Option<SearchQuery> {
        let supported = match self.target {
            Target::Movie => caps.movies,
            Target::Episode { .. } => caps.episodes,
            Target::Season { .. } => caps.season_packs,
        };
        if !supported {
            return None;
        }
        if caps.needs_external_ids && !has_any_id(&self.media) {
            return None;
        }
        Some(SearchQuery {
            media: self.media.clone(),
            target: self.target,
            aliases: self.aliases.clone(),
        })
    }
}

#[cfg(test)]
#[path = "intent_tests.rs"]
mod tests;

/// Whether any external id is known for this title.
fn has_any_id(media: &MediaRef) -> bool {
    media.ids.tmdb.is_some() || media.ids.tvdb.is_some() || media.ids.imdb.is_some()
}
