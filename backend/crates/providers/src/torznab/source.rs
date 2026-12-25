//! [`SearchSource`] implementation and [`TorznabRssReader`] extension for
//! direct Torznab, Newznab, and Plain-RSS feed instances.

use std::{collections::HashSet, sync::Arc};

use async_trait::async_trait;
use flasharr_core::{
    app::plugins::PluginInstance,
    domain::{
        ids::SourceId,
        media::{MediaKind, Target},
        CoreError, ErrorClass,
    },
    ports::{RawCandidate, SearchCaps, SearchQuery, SearchSource},
};

use super::{
    client::TorznabClient,
    xml::{FeedFormat, RssFeedItem},
};

/// Key in [`PluginInstance::extensions`] holding `Arc<TorznabRssReader>`.
pub const EXTENSION_KEY: &str = "torznab_rss";

/// Direct RSS poll handle exposed in [`PluginInstance::extensions`] under
/// [`EXTENSION_KEY`] (`"torznab_rss"`) for M4's `RssSyncLoop`.
#[derive(Debug, Clone)]
pub struct TorznabRssReader {
    id: SourceId,
    name: String,
    client: TorznabClient,
}

impl TorznabRssReader {
    /// Creates an RSS reader bound to `id`, `name`, and `client`.
    pub fn new(id: SourceId, name: String, client: TorznabClient) -> Self {
        Self { id, name, client }
    }

    /// Extracts the `Arc<TorznabRssReader>` attached to a [`PluginInstance`], if present.
    pub fn from_instance(instance: &PluginInstance) -> Option<Arc<Self>> {
        instance
            .extensions
            .get(EXTENSION_KEY)
            .and_then(|ext| Arc::clone(ext).downcast::<Self>().ok())
    }

    /// Configured source identifier.
    pub fn id(&self) -> &SourceId {
        &self.id
    }

    /// Display name of the configured feed instance.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Configured feed dialect (`torznab`, `newznab`, or `rss`).
    pub fn format(&self) -> FeedFormat {
        self.client.format()
    }

    /// Underlying polite HTTP client.
    pub fn client(&self) -> &TorznabClient {
        &self.client
    }

    /// Polls the RSS feed in a single HTTP read and returns parsed [`RssFeedItem`]s.
    pub async fn fetch_rss_feed(&self) -> Result<Vec<RssFeedItem>, CoreError> {
        self.client.fetch_rss_feed().await
    }

    /// Polls the RSS feed and converts items directly into deduplicated [`RawCandidate`]s.
    pub async fn fetch_candidates(&self) -> Result<Vec<RawCandidate>, CoreError> {
        let items = self.fetch_rss_feed().await?;
        Ok(items_to_candidates(items, &self.name))
    }
}

/// [`SearchSource`] adapter backed by [`TorznabClient`].
#[derive(Debug, Clone)]
pub struct TorznabSource {
    id: SourceId,
    name: String,
    client: TorznabClient,
}

impl TorznabSource {
    /// Creates a search source for one configured Torznab / Newznab / RSS instance.
    pub fn new(id: SourceId, name: String, client: TorznabClient) -> Self {
        Self { id, name, client }
    }

    /// Underlying HTTP client.
    pub fn client(&self) -> &TorznabClient {
        &self.client
    }

    async fn search_api(&self, query: &SearchQuery) -> Result<Vec<RssFeedItem>, CoreError> {
        let ids = &query.media.ids;
        let title = query.media.title.trim();
        let non_empty_title = (!title.is_empty()).then_some(title);
        match query.target {
            Target::Movie if query.media.kind == MediaKind::Series => {
                self.tv_with_fallback(non_empty_title, None, None, ids.imdb.as_deref(), ids.tvdb)
                    .await
            }
            Target::Movie => {
                self.movie_with_fallback(
                    non_empty_title,
                    query.media.year,
                    ids.imdb.as_deref(),
                    ids.tmdb,
                )
                .await
            }
            Target::Season { season } => {
                self.tv_with_fallback(
                    non_empty_title,
                    Some(season),
                    None,
                    ids.imdb.as_deref(),
                    ids.tvdb,
                )
                .await
            }
            Target::Episode { season, episode } => {
                self.tv_with_fallback(
                    non_empty_title,
                    Some(season),
                    Some(episode),
                    ids.imdb.as_deref(),
                    ids.tvdb,
                )
                .await
            }
        }
    }

    async fn movie_with_fallback(
        &self,
        title: Option<&str>,
        year: Option<u16>,
        imdb_id: Option<&str>,
        tmdb_id: Option<u32>,
    ) -> Result<Vec<RssFeedItem>, CoreError> {
        match self.client.search_movie(title, imdb_id, tmdb_id).await {
            Ok(items) if !items.is_empty() || (imdb_id.is_none() && tmdb_id.is_none()) => Ok(items),
            Ok(_) => {
                let Some(t) = title else {
                    return Ok(Vec::new());
                };
                let text = match year {
                    Some(y) => format!("{t} {y}"),
                    None => t.to_owned(),
                };
                self.client.search_text(&text).await
            }
            Err(err) if matches!(err.class(), ErrorClass::Invalid) => {
                let Some(t) = title else {
                    return Err(err);
                };
                let text = match year {
                    Some(y) if !t.contains(&y.to_string()) => format!("{t} {y}"),
                    _ => t.to_owned(),
                };
                self.client.search_text(&text).await
            }
            Err(err) => Err(err),
        }
    }

    async fn tv_with_fallback(
        &self,
        title: Option<&str>,
        season: Option<u32>,
        episode: Option<u32>,
        imdb_id: Option<&str>,
        tvdb_id: Option<u32>,
    ) -> Result<Vec<RssFeedItem>, CoreError> {
        match self
            .client
            .search_tv(title, season, episode, imdb_id, tvdb_id)
            .await
        {
            Ok(items) => Ok(items),
            Err(err) if matches!(err.class(), ErrorClass::Invalid) => {
                let Some(t) = title else {
                    return Err(err);
                };
                let fallback_q = format_tv_fallback_query(t, season, episode);
                self.client.search_text(&fallback_q).await
            }
            Err(err) => Err(err),
        }
    }
}

#[async_trait]
impl SearchSource for TorznabSource {
    fn id(&self) -> SourceId {
        self.id.clone()
    }

    fn capabilities(&self) -> SearchCaps {
        SearchCaps {
            movies: true,
            episodes: true,
            season_packs: true,
            needs_external_ids: false,
        }
    }

    async fn search(&self, query: &SearchQuery) -> Result<Vec<RawCandidate>, CoreError> {
        let items = if self.client.format().supports_api_queries() {
            self.search_api(query).await?
        } else {
            let feed = self.client.fetch_rss_feed().await?;
            filter_rss_items(feed, query)
        };
        Ok(items_to_candidates(items, &self.name))
    }
}

fn format_tv_fallback_query(title: &str, season: Option<u32>, episode: Option<u32>) -> String {
    match (season, episode) {
        (Some(s), Some(e)) => format!("{title} S{s:02}E{e:02}"),
        (Some(s), None) => format!("{title} S{s:02}"),
        _ => title.to_owned(),
    }
}

fn filter_rss_items(items: Vec<RssFeedItem>, query: &SearchQuery) -> Vec<RssFeedItem> {
    let mut phrases: Vec<Vec<String>> = Vec::new();
    for raw in std::iter::once(&query.media.title).chain(query.aliases.iter()) {
        let tokens = tokenize_words(raw);
        if !tokens.is_empty() {
            phrases.push(tokens);
        }
    }
    if phrases.is_empty() {
        return items;
    }
    items
        .into_iter()
        .filter(|item| {
            let item_words = tokenize_words(&item.title);
            phrases
                .iter()
                .any(|phrase| phrase.iter().all(|tok| item_words.iter().any(|w| w == tok)))
        })
        .collect()
}

fn tokenize_words(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|part| !part.is_empty())
        .map(str::to_lowercase)
        .collect()
}

/// Converts [`RssFeedItem`]s into deduplicated [`RawCandidate`]s.
pub fn items_to_candidates(items: Vec<RssFeedItem>, default_origin: &str) -> Vec<RawCandidate> {
    let mut seen = HashSet::new();
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        let key = item.locator.dedupe_key();
        if !seen.insert(key) {
            continue;
        }
        let origin_label = item
            .indexer_name
            .or_else(|| (!default_origin.is_empty()).then(|| default_origin.to_owned()));
        out.push(RawCandidate {
            name: item.title,
            file_name: None,
            size_bytes: item.size_bytes,
            locator: item.locator,
            info_hash: item.info_hash,
            seeders: item.seeders,
            origin_label,
            cache_hint: None,
            files: Vec::new(),
        });
    }
    out
}
