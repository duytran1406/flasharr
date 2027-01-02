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
    ports::{metadata::CollectionRef, MediaDetails, SearchCaps, SearchQuery},
};

/// What a caller asks for, before any metadata is resolved.
///
/// The request carries only what the UI or the emulation knows. Resolving it
/// into a [`SearchIntent`] adds the alternative titles and, for a season, the
/// episode count; that step is bounded so it never delays the sources
/// (B-SRCH-05).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchRequest {
    pub media: MediaRef,
    pub target: Target,
    /// Optional movie collection hint known by the caller (e.g. from `/collection/:id`).
    pub collection: Option<CollectionRef>,
}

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
    /// The number of episodes in the wanted season, when the metadata said.
    /// A source without season packs is expanded into this many episode
    /// searches (B-SRCH-15); without it the source is skipped.
    pub season_episodes: Option<u32>,
    /// TMDB collection a movie belongs to, resolved from metadata or supplied by the caller.
    pub collection: Option<CollectionRef>,
}

impl SearchIntent {
    /// The intent for a media title and the part of it wanted.
    pub fn from_media(media: MediaRef, target: Target, aliases: Vec<String>) -> Self {
        Self {
            media,
            target,
            aliases,
            season_episodes: None,
            collection: None,
        }
    }

    /// The intent a request resolves to before metadata is asked.
    pub fn from_request(request: &SearchRequest) -> Self {
        Self {
            collection: request.collection.clone(),
            ..Self::from_media(request.media.clone(), request.target, Vec::new())
        }
    }

    /// The same intent with the metadata's alternative titles, missing external
    /// ids / release year, and, for a season, its episode count.
    ///
    /// Only successful details reach here, so a failed lookup leaves the
    /// request's own title and the next search asks again (B-SRCH-06: an
    /// outage is not remembered).
    pub fn with_details(self, details: &MediaDetails) -> Self {
        let mut media = self.media;
        if media.ids.tmdb.is_none() {
            media.ids.tmdb = details.media.ids.tmdb;
        }
        if media.ids.tvdb.is_none() {
            media.ids.tvdb = details.media.ids.tvdb;
        }
        if media.ids.imdb.is_none() {
            media.ids.imdb = details.media.ids.imdb.clone();
        }
        if media.year.is_none() {
            media.year = details.media.year;
        }

        let mut aliases = self.aliases;
        let title = media.title.trim();
        let candidate_aliases = std::iter::once(details.media.title.as_str())
            .chain(details.original_title.as_deref())
            .chain(details.aliases.iter().map(String::as_str));
        for alias in candidate_aliases {
            let alias = alias.trim();
            // The media title itself is not an alternative title, whether or
            // not the caller padded it; the provider often echoes it back.
            if !alias.is_empty()
                && !alias.eq_ignore_ascii_case(title)
                && !aliases
                    .iter()
                    .any(|known| known.eq_ignore_ascii_case(alias))
            {
                aliases.push(alias.to_owned());
            }
        }
        let season_episodes = match self.target {
            Target::Season { season } => {
                let found = details
                    .seasons
                    .iter()
                    .find(|info| info.number == season)
                    .map(|info| info.episode_count)
                    .filter(|count| *count > 0);
                if found.is_some()
                    && (self.season_episodes.is_none() || details.media.ids.tvdb.is_some())
                {
                    found
                } else {
                    self.season_episodes
                }
            }
            _ => None,
        };
        let collection = details.belongs_to_collection.clone().or(self.collection);
        Self {
            media,
            target: self.target,
            aliases,
            season_episodes,
            collection,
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
            season_episodes: None,
            collection: None,
        }
    }

    /// The queries one source should be asked, or an empty list when the
    /// source cannot answer this intent.
    ///
    /// A source that can search the target gets that one query. A source that
    /// cannot search a season but can search episodes is expanded into one
    /// query per episode, using the metadata's episode count; without a count
    /// it is skipped rather than asked blindly (B-SRCH-15).
    pub fn queries_for(&self, caps: &SearchCaps) -> Vec<SearchQuery> {
        if caps.needs_external_ids && !has_any_id(&self.media) {
            return Vec::new();
        }
        let supported = match self.target {
            Target::Movie => caps.movies,
            Target::Episode { .. } => caps.episodes,
            Target::Season { .. } => caps.season_packs,
        };
        if supported {
            return vec![self.query(self.target)];
        }
        match (self.target, caps.episodes, self.season_episodes) {
            (Target::Season { season }, true, Some(count)) if count > 0 => (1..=count)
                .map(|episode| self.query(Target::Episode { season, episode }))
                .collect(),
            _ => Vec::new(),
        }
    }

    /// The one query a source should be asked, or `None` when the source
    /// cannot answer this intent and must not be called.
    ///
    /// This is only the right shape for a source that answers the target in
    /// one query. When a season was expanded into several episode queries,
    /// use [`SearchIntent::queries_for`] and ask all of them.
    pub fn query_for(&self, caps: &SearchCaps) -> Option<SearchQuery> {
        if caps.needs_external_ids && !has_any_id(&self.media) {
            return None;
        }
        let supported = match self.target {
            Target::Movie => caps.movies,
            Target::Episode { .. } => caps.episodes,
            Target::Season { .. } => caps.season_packs,
        };
        supported.then(|| self.query(self.target))
    }

    fn query(&self, target: Target) -> SearchQuery {
        SearchQuery {
            media: self.media.clone(),
            target,
            aliases: self.aliases.clone(),
        }
    }
}

#[cfg(test)]
#[path = "intent_tests.rs"]
mod tests;

/// Whether any external id is known for this title.
fn has_any_id(media: &MediaRef) -> bool {
    media.ids.tmdb.is_some() || media.ids.tvdb.is_some() || media.ids.imdb.is_some()
}
