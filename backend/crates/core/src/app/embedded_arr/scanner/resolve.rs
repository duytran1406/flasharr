//! Metadata resolution and per-folder lookup caching for [`super::LibraryDiskScanner`].

use std::{collections::HashMap, path::PathBuf, sync::Arc};

use crate::{
    domain::{
        media::{ExternalIds, MediaKind, MediaRef},
        release::{
            title_match::{calculate_unified_similarity, extract_core_title},
            vietnamese::normalize_vietnamese,
        },
        CoreError, ErrorClass,
    },
    ports::{DiscoverQuery, MediaDetails, MediaSummary, MetadataProvider},
};

use super::UnmatchedReason;

/// Cache key ensuring a dedicated movie or series folder triggers at most 1 metadata lookup.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(super) enum MetadataCacheKey {
    Folder(PathBuf),
    Loose {
        kind: MediaKind,
        title_key: String,
        year: Option<u16>,
        ids: ExternalIds,
    },
}

/// Request parameters for resolving one folder or loose file to canonical [`MediaDetails`].
pub(super) struct ResolveTarget<'a> {
    pub kind: MediaKind,
    pub cache_key: MetadataCacheKey,
    pub title: Option<&'a str>,
    pub year: Option<u16>,
    pub ids: &'a ExternalIds,
}

/// Per-scan metadata resolver with folder-scoped memoization.
pub(super) struct FolderMetadataResolver<'a> {
    providers: &'a [Arc<dyn MetadataProvider>],
    fetch_full_details: bool,
    cache: HashMap<MetadataCacheKey, Result<MediaDetails, UnmatchedReason>>,
}

impl<'a> FolderMetadataResolver<'a> {
    pub fn new(providers: &'a [Arc<dyn MetadataProvider>], fetch_full_details: bool) -> Self {
        Self {
            providers,
            fetch_full_details,
            cache: HashMap::new(),
        }
    }

    pub async fn resolve(
        &mut self,
        target: ResolveTarget<'_>,
    ) -> Result<MediaDetails, UnmatchedReason> {
        if let Some(cached) = self.cache.get(&target.cache_key) {
            return cached.clone();
        }
        let outcome = self.resolve_uncached(&target).await;
        self.cache.insert(target.cache_key, outcome.clone());
        outcome
    }

    async fn resolve_uncached(
        &self,
        target: &ResolveTarget<'_>,
    ) -> Result<MediaDetails, UnmatchedReason> {
        if has_any_id(target.ids) {
            return self
                .resolve_by_ids(target.kind, target.title, target.year, target.ids)
                .await;
        }
        let Some(title) = target.title.map(str::trim).filter(|t| !t.is_empty()) else {
            return Err(UnmatchedReason::UnparseableTitle);
        };
        self.resolve_by_search(target.kind, title, target.year)
            .await
    }

    async fn resolve_by_ids(
        &self,
        kind: MediaKind,
        title: Option<&str>,
        year: Option<u16>,
        ids: &ExternalIds,
    ) -> Result<MediaDetails, UnmatchedReason> {
        let media = MediaRef {
            kind,
            ids: ids.clone(),
            title: title.unwrap_or_default().to_owned(),
            year,
        };
        if let Some(result) = self.try_details(&media).await {
            return result;
        }

        // Cross-ID bridge (e.g. `{tvdb-67890}` -> TMDB id via `resolve_ids`).
        if ids.tmdb.is_none() && (ids.tvdb.is_some() || ids.imdb.is_some()) {
            for provider in self.providers {
                if let Ok(resolved) = provider.resolve_ids(kind, ids).await {
                    if resolved != *ids && has_any_id(&resolved) {
                        let enriched = MediaRef {
                            ids: resolved,
                            ..media.clone()
                        };
                        if let Some(result) = self.try_details(&enriched).await {
                            return result;
                        }
                    }
                }
            }
        }

        Err(UnmatchedReason::MetadataNotFound)
    }

    async fn try_details(&self, media: &MediaRef) -> Option<Result<MediaDetails, UnmatchedReason>> {
        let mut hard_error: Option<CoreError> = None;
        for provider in self.providers {
            match provider.details(media).await {
                Ok(details) => return Some(Ok(details)),
                Err(err)
                    if matches!(err.class(), ErrorClass::NotFound | ErrorClass::Unavailable) => {}
                Err(err) => hard_error = Some(err),
            }
        }
        hard_error.map(|err| Err(UnmatchedReason::ProviderError(err.to_string())))
    }

    async fn resolve_by_search(
        &self,
        kind: MediaKind,
        title: &str,
        year: Option<u16>,
    ) -> Result<MediaDetails, UnmatchedReason> {
        let query = DiscoverQuery {
            kind,
            list: "search".to_owned(),
            genre_ids: Vec::new(),
            year,
            query: Some(title.to_owned()),
            source_id: None,
            page: 1,
        };

        let mut hard_error: Option<CoreError> = None;
        for provider in self.providers {
            match provider.discover(&query).await {
                Ok(page) => {
                    if let Some(best) = pick_best_summary(&page.items, kind, title, year) {
                        return Ok(self.promote_summary(best).await);
                    }
                }
                Err(err)
                    if matches!(err.class(), ErrorClass::NotFound | ErrorClass::Unavailable) => {}
                Err(err) => hard_error = Some(err),
            }
        }

        match hard_error {
            Some(err) => Err(UnmatchedReason::ProviderError(err.to_string())),
            None => Err(UnmatchedReason::MetadataNotFound),
        }
    }

    async fn promote_summary(&self, summary: MediaSummary) -> MediaDetails {
        if self.fetch_full_details {
            for provider in self.providers {
                if let Ok(details) = provider.details(&summary.media).await {
                    return details;
                }
            }
        }
        summary_to_details(summary)
    }
}

fn has_any_id(ids: &ExternalIds) -> bool {
    ids.tmdb.is_some() || ids.tvdb.is_some() || ids.imdb.is_some()
}

/// Converts a [`MediaSummary`] from `discover` into canonical [`MediaDetails`].
fn summary_to_details(summary: MediaSummary) -> MediaDetails {
    let mut aliases = Vec::new();
    if let Some(orig) = &summary.original_title {
        if !orig.eq_ignore_ascii_case(&summary.media.title) {
            aliases.push(orig.clone());
        }
    }
    MediaDetails {
        media: summary.media,
        original_title: summary.original_title,
        aliases,
        overview: summary.overview,
        poster: summary.poster,
        backdrop: summary.backdrop,
        release_date: summary.release_date,
        vote_average: summary.rating,
        genre_ids: summary.genre_ids,
        ..MediaDetails::default()
    }
}

/// Selects the highest-scoring valid [`MediaSummary`] matching `(title, year)`.
fn pick_best_summary(
    items: &[MediaSummary],
    expected_kind: MediaKind,
    parsed_title: &str,
    parsed_year: Option<u16>,
) -> Option<MediaSummary> {
    let mut best: Option<(f32, &MediaSummary)> = None;
    for item in items {
        if item.media.kind != expected_kind {
            continue;
        }
        let Some(score) = score_summary_match(item, parsed_title, parsed_year) else {
            continue;
        };
        if best.is_none_or(|(best_score, _)| score > best_score) {
            best = Some((score, item));
        }
    }
    best.map(|(_, summary)| summary.clone())
}

fn score_summary_match(
    item: &MediaSummary,
    parsed_title: &str,
    parsed_year: Option<u16>,
) -> Option<f32> {
    let query_norm = folded_core(parsed_title);
    let cand_norm = folded_core(&item.media.title);
    let orig_norm = item.original_title.as_deref().map(folded_core);

    let title_score = if !query_norm.is_empty()
        && (query_norm == cand_norm || orig_norm.as_deref() == Some(query_norm.as_str()))
    {
        1.0
    } else {
        let aliases: Vec<String> = item.original_title.iter().cloned().collect();
        let forward = calculate_unified_similarity(parsed_title, &item.media.title, &aliases);
        let reverse = calculate_unified_similarity(&item.media.title, parsed_title, &[]);
        match (forward.is_valid, reverse.is_valid) {
            (true, true) => (forward.score + reverse.score) * 0.5,
            (true, false) => forward.score * 0.9,
            (false, true) => reverse.score * 0.9,
            (false, false) => return None,
        }
    };

    let year_adj = match (parsed_year, summary_year(item)) {
        (Some(want), Some(got)) if want == got => 0.50,
        (Some(want), Some(got)) if want.abs_diff(got) == 1 => 0.20,
        (Some(want), Some(got)) if want.abs_diff(got) == 2 => -0.05,
        (Some(_), Some(_)) => -0.45,
        _ => 0.0,
    };

    let total = title_score + year_adj;
    (total >= 0.45).then_some(total)
}

fn folded_core(text: &str) -> String {
    let core = extract_core_title(text);
    if !core.is_empty() {
        return normalize_vietnamese(&core);
    }
    normalize_vietnamese(
        &text
            .to_lowercase()
            .chars()
            .filter(|c| c.is_alphanumeric() || c.is_whitespace())
            .collect::<String>(),
    )
    .split_whitespace()
    .collect::<Vec<_>>()
    .join(" ")
}

fn summary_year(item: &MediaSummary) -> Option<u16> {
    item.media.year.or_else(|| {
        item.release_date
            .as_deref()
            .and_then(|d| d.get(..4))
            .and_then(|y| y.parse::<u16>().ok())
    })
}
