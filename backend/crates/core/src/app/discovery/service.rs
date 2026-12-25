//! Discovery service: browse media from metadata providers with library state.
//!
//! Each discovery item carries its library status (from `LibraryManager`) and
//! its typed acquisition state (from the `Acquisition` domain). The service
//! reads through the registry's metadata providers and library managers.

use std::{collections::HashMap, sync::Arc};

use crate::{
    domain::{
        acquisition::AcquisitionState,
        media::{ExternalIds, MediaKind, MediaRef},
        CoreError,
    },
    ports::{
        AcquisitionFilter, AcquisitionRepo, CharacterArtwork, CreditEntry, DiscoverQuery,
        LibraryManager, MediaDetails, MediaSummary, MetadataProvider, Page, PageRequest,
        SeasonDetails,
    },
};

/// The result of resolving a `/tv/:id` route param (ADR 0016 §4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TvResolution {
    /// The TVDB id the canonical route uses.
    pub canonical_tvdb_id: u32,
    /// The legacy TMDB id the legacy route uses.
    pub legacy_tmdb_id: u32,
    /// True when the id given was the TVDB id (the canonical route).
    pub is_canonical_tv_route: bool,
}

/// One discovery item with library and acquisition state merged in.
#[derive(Debug, Clone)]
pub struct DiscoveryItem {
    pub summary: MediaSummary,
    /// Library state when the title is in Sonarr or Radarr.
    pub library: Option<LibraryState>,
    /// Typed acquisition state when Flasharr is fetching this title.
    pub acquisition_state: Option<AcquisitionState>,
    /// When a calendar entry airs; `None` outside the calendar.
    pub air_date: Option<crate::domain::time::Timestamp>,
}

/// Library state from Sonarr or Radarr.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LibraryState {
    pub library_id: i64,
    pub monitored: bool,
    pub has_file: bool,
    pub path: Option<String>,
    /// Quality profile name, when the manager exposes it.
    pub quality_profile: Option<String>,
    /// Delay profile name, when the manager exposes it.
    pub delay_profile: Option<String>,
    /// Tags the manager has on this title.
    pub tags: Vec<String>,
    /// Root folder path of this title.
    pub root_folder_path: Option<String>,
}

/// The ports a [`DiscoveryService`] works with.
pub struct DiscoveryParts {
    pub metadata: Vec<Arc<dyn MetadataProvider>>,
    pub libraries: Vec<Arc<dyn LibraryManager>>,
    pub acquisitions: Arc<dyn AcquisitionRepo>,
}

/// Browses media from metadata providers and merges library and acquisition state.
pub struct DiscoveryService {
    metadata: Vec<Arc<dyn MetadataProvider>>,
    libraries: Vec<Arc<dyn LibraryManager>>,
    acquisitions: Arc<dyn AcquisitionRepo>,
    registry: Option<Arc<crate::app::registry::Registry>>,
}

impl DiscoveryService {
    pub fn new(parts: DiscoveryParts) -> Self {
        Self {
            metadata: parts.metadata,
            libraries: parts.libraries,
            acquisitions: parts.acquisitions,
            registry: None,
        }
    }

    /// Reads enabled plugin instances for each call; an instance configured
    /// after boot shows up in the next request (`adr/0007`).
    pub fn with_registry(mut self, registry: Arc<crate::app::registry::Registry>) -> Self {
        self.registry = Some(registry);
        self
    }

    /// Every provider: the wired ones plus every live registry instance.
    fn metadata_providers(&self) -> Vec<Arc<dyn MetadataProvider>> {
        let mut providers = self.metadata.clone();
        if let Some(registry) = &self.registry {
            providers.extend(registry.metadata_providers());
        }
        providers
    }

    /// Every manager: the wired ones plus every live registry instance.
    fn library_managers(&self) -> Vec<Arc<dyn LibraryManager>> {
        let mut managers = self.libraries.clone();
        if let Some(registry) = &self.registry {
            managers.extend(registry.library_managers());
        }
        managers
    }

    /// Trending titles.
    pub async fn trending(
        &self,
        kind: MediaKind,
        page: u32,
    ) -> Result<Page<DiscoveryItem>, CoreError> {
        let query = DiscoverQuery {
            kind,
            list: "trending".into(),
            page,
            ..DiscoverQuery::default()
        };
        self.discover(&query).await
    }

    /// Popular titles.
    pub async fn popular(
        &self,
        kind: MediaKind,
        page: u32,
    ) -> Result<Page<DiscoveryItem>, CoreError> {
        let query = DiscoverQuery {
            kind,
            list: "popular".into(),
            page,
            ..DiscoverQuery::default()
        };
        self.discover(&query).await
    }

    /// Titles matching a filter.
    pub async fn discover(&self, query: &DiscoverQuery) -> Result<Page<DiscoveryItem>, CoreError> {
        let page = self.first_provider_page(query).await?;
        self.enrich(page).await
    }

    /// Title search by text.
    pub async fn search(
        &self,
        kind: MediaKind,
        text: &str,
        page: u32,
    ) -> Result<Page<DiscoveryItem>, CoreError> {
        let query = DiscoverQuery {
            kind,
            list: "search".into(),
            query: Some(text.to_owned()),
            page,
            ..DiscoverQuery::default()
        };
        self.discover(&query).await
    }

    /// Details of one movie, with library and acquisition state.
    pub async fn movie_details(
        &self,
        media: &MediaRef,
    ) -> Result<(MediaDetails, Option<LibraryState>, Option<AcquisitionState>), CoreError> {
        let details = self.first_details(media).await?;
        let lookup_ref = merged_media_ref(media, &details.media);
        let library = self.lookup_library(&lookup_ref).await;
        let acquisition = self.lookup_acquisition(&lookup_ref).await?;
        Ok((details, library, acquisition))
    }

    /// Details of one series, with library and acquisition state.
    ///
    /// When the initial lookup fails and the caller only supplied a single
    /// numeric route id (e.g. a TVDB id passed to `/api/discovery/series/:id`
    /// or a setup with only TVDB configured), bridges external ids through any
    /// configured series library manager before propagating the error.
    pub async fn series_details(
        &self,
        media: &MediaRef,
    ) -> Result<(MediaDetails, Option<LibraryState>, Option<AcquisitionState>), CoreError> {
        match self.first_details(media).await {
            Ok(details) => {
                let lookup_ref = merged_media_ref(media, &details.media);
                let library = self.lookup_library(&lookup_ref).await;
                let acquisition = self.lookup_acquisition(&lookup_ref).await?;
                Ok((details, library, acquisition))
            }
            Err(initial_err) => {
                if media.ids.tvdb.is_none() {
                    if let Some((bridged_ids, item)) =
                        self.bridge_series_ids_from_library(media.ids.tmdb).await
                    {
                        let bridged = MediaRef {
                            kind: MediaKind::Series,
                            ids: bridged_ids,
                            title: media.title.clone(),
                            year: media.year,
                        };
                        if let Ok(details) = self.first_details(&bridged).await {
                            let lookup_ref = merged_media_ref(&bridged, &details.media);
                            let acquisition = self.lookup_acquisition(&lookup_ref).await?;
                            return Ok((details, Some(library_item_to_state(item)), acquisition));
                        }
                    }
                }
                Err(initial_err)
            }
        }
    }

    /// Related titles (similar/recommendations via discover).
    pub async fn related(
        &self,
        media: &MediaRef,
        page: u32,
    ) -> Result<Page<DiscoveryItem>, CoreError> {
        let query = DiscoverQuery {
            kind: media.kind,
            list: "similar".into(),
            year: media.year,
            source_id: media.ids.tmdb,
            page,
            ..DiscoverQuery::default()
        };
        self.discover(&query).await
    }

    /// Details of one season of a series, from the first provider that
    /// answers (ADR 0016 §7).
    pub async fn season(&self, media: &MediaRef, season: u32) -> Result<SeasonDetails, CoreError> {
        let mut last_error = None;
        for provider in &self.metadata_providers() {
            match provider.season_details(media, season).await {
                Ok(details) => return Ok(details),
                Err(e) => record_provider_error(&mut last_error, e),
            }
        }
        Err(last_error
            .unwrap_or_else(|| CoreError::unavailable("No metadata provider is configured.")))
    }

    /// Casting credits for one movie from the first provider that answers.
    pub async fn movie_credits(
        &self,
        media: &MediaRef,
    ) -> Result<crate::ports::MediaCredits, CoreError> {
        let mut last_error = None;
        for provider in &self.metadata_providers() {
            match provider.movie_credits(media).await {
                Ok(credits) => return Ok(credits),
                Err(e) => record_provider_error(&mut last_error, e),
            }
        }
        Err(last_error
            .unwrap_or_else(|| CoreError::unavailable("No metadata provider is configured.")))
    }

    /// Aggregate casting credits for one season from the first provider that answers.
    pub async fn season_credits(
        &self,
        media: &MediaRef,
        season: u32,
    ) -> Result<crate::ports::MediaCredits, CoreError> {
        let mut last_error = None;
        for provider in &self.metadata_providers() {
            match provider.season_aggregate_credits(media, season).await {
                Ok(mut credits) => {
                    self.enrich_character_artwork(media, &mut credits).await;
                    return Ok(credits);
                }
                Err(e) => record_provider_error(&mut last_error, e),
            }
        }
        Err(last_error
            .unwrap_or_else(|| CoreError::unavailable("No metadata provider is configured.")))
    }

    /// Episode casting credits, best-effort enriched with the season aggregate roster.
    pub async fn episode_credits(
        &self,
        media: &MediaRef,
        season: u32,
        episode: u32,
    ) -> Result<crate::ports::MediaCredits, CoreError> {
        let mut last_error = None;
        for provider in &self.metadata_providers() {
            match provider.episode_credits(media, season, episode).await {
                Ok(mut credits) => {
                    if let Ok(agg) = provider.season_aggregate_credits(media, season).await {
                        credits.season_aggregate_cast = agg.season_aggregate_cast;
                    }
                    self.enrich_character_artwork(media, &mut credits).await;
                    return Ok(credits);
                }
                Err(e) => record_provider_error(&mut last_error, e),
            }
        }
        Err(last_error
            .unwrap_or_else(|| CoreError::unavailable("No metadata provider is configured.")))
    }

    async fn enrich_character_artwork(
        &self,
        media: &MediaRef,
        credits: &mut crate::ports::MediaCredits,
    ) {
        if media.kind != MediaKind::Series {
            return;
        }
        let mut artwork = Vec::new();
        for provider in &self.metadata_providers() {
            match provider.character_artwork(media).await {
                Ok(items) if !items.is_empty() => {
                    artwork = items;
                    break;
                }
                Ok(_) => {}
                Err(error) => {
                    tracing::debug!(%error, "character artwork lookup failed (best-effort)");
                }
            }
        }
        if artwork.is_empty() {
            return;
        }
        apply_character_artwork(credits, &artwork);
    }

    /// Resolves a `/tv/:id` route param that may be either a TMDB id or a
    /// TVDB id (ADR 0016 §4).
    ///
    /// Checks configured series library managers first (`tvdb_id -> tmdb_id`),
    /// then tries `resolve_ids(Series, {tvdb: Some(id)})` across metadata
    /// providers: a TMDB hit means the id was a TVDB id
    /// (`is_canonical_tv_route: true`). Otherwise checks library managers by
    /// `tmdb_id` and falls back to reading `tvdb_id` from `provider.details`
    /// (`is_canonical_tv_route: false`). `NotFound` when neither mapping exists.
    pub async fn resolve_tv(&self, id: u32) -> Result<TvResolution, CoreError> {
        let library_tvdb_hit = self
            .lookup_series_library(ExternalIds {
                tmdb: None,
                tvdb: Some(id),
                imdb: None,
            })
            .await;
        if let Some(ref item) = library_tvdb_hit {
            if let Some(tmdb) = item.tmdb_id {
                return Ok(TvResolution {
                    canonical_tvdb_id: id,
                    legacy_tmdb_id: tmdb,
                    is_canonical_tv_route: true,
                });
            }
        }
        for provider in &self.metadata_providers() {
            let ids = ExternalIds {
                tmdb: None,
                tvdb: Some(id),
                imdb: None,
            };
            if let Ok(resolved) = provider.resolve_ids(MediaKind::Series, &ids).await {
                if let Some(tmdb) = resolved.tmdb {
                    return Ok(TvResolution {
                        canonical_tvdb_id: id,
                        legacy_tmdb_id: tmdb,
                        is_canonical_tv_route: true,
                    });
                }
            }
        }
        if library_tvdb_hit.is_some() {
            return Ok(TvResolution {
                canonical_tvdb_id: id,
                legacy_tmdb_id: 0,
                is_canonical_tv_route: true,
            });
        }
        if let Some(item) = self
            .lookup_series_library(ExternalIds {
                tmdb: Some(id),
                tvdb: None,
                imdb: None,
            })
            .await
        {
            if let Some(tvdb) = item.tvdb_id {
                return Ok(TvResolution {
                    canonical_tvdb_id: tvdb,
                    legacy_tmdb_id: id,
                    is_canonical_tv_route: tvdb == id,
                });
            }
        }
        for provider in &self.metadata_providers() {
            let media = MediaRef {
                kind: MediaKind::Series,
                ids: ExternalIds {
                    tmdb: Some(id),
                    tvdb: None,
                    imdb: None,
                },
                title: String::new(),
                year: None,
            };
            if let Ok(details) = provider.details(&media).await {
                if let Some(tvdb) = details.media.ids.tvdb {
                    return Ok(TvResolution {
                        canonical_tvdb_id: tvdb,
                        legacy_tmdb_id: id,
                        is_canonical_tv_route: false,
                    });
                }
            }
        }
        Err(CoreError::not_found(
            "no metadata provider maps this TV route id",
        ))
    }

    /// One TMDB collection by id: its heading and its parts, each merged with
    /// library and acquisition state like any other discovery list.
    pub async fn collection(&self, tmdb_id: u32) -> Result<Page<DiscoveryItem>, CoreError> {
        let query = DiscoverQuery {
            kind: MediaKind::Movie,
            list: "collection".into(),
            source_id: Some(tmdb_id),
            page: 1,
            ..DiscoverQuery::default()
        };
        self.discover(&query).await
    }

    /// Best official YouTube trailer/teaser for `media` from configured providers (ADR 0020).
    ///
    /// Mirrors `series_details` ID bridging so hovering a TVDB-routed library series card
    /// (`/api/discovery/trailer/tv/<tvdb_id>`) resolves its TMDB ID cleanly without 404s.
    pub async fn trailer(
        &self,
        media: &MediaRef,
    ) -> Result<Option<crate::ports::TrailerVideo>, CoreError> {
        match self.first_trailer(media).await {
            Ok(Some(video)) => return Ok(Some(video)),
            Ok(None) if media.kind != MediaKind::Series || media.ids.tvdb.is_some() => {
                return Ok(None);
            }
            Ok(None) => {}
            Err(initial_err) => {
                if media.kind == MediaKind::Series && media.ids.tvdb.is_none() {
                    if let Some((bridged_ids, _)) =
                        self.bridge_series_ids_from_library(media.ids.tmdb).await
                    {
                        let bridged = MediaRef {
                            kind: MediaKind::Series,
                            ids: bridged_ids,
                            title: media.title.clone(),
                            year: media.year,
                        };
                        if let Ok(video) = self.first_trailer(&bridged).await {
                            return Ok(video);
                        }
                    }
                }
                return Err(initial_err);
            }
        }
        if let Some((bridged_ids, _)) = self.bridge_series_ids_from_library(media.ids.tmdb).await {
            let bridged = MediaRef {
                kind: MediaKind::Series,
                ids: bridged_ids,
                title: media.title.clone(),
                year: media.year,
            };
            if let Ok(Some(video)) = self.first_trailer(&bridged).await {
                return Ok(Some(video));
            }
        }
        Ok(None)
    }

    async fn first_trailer(
        &self,
        media: &MediaRef,
    ) -> Result<Option<crate::ports::TrailerVideo>, CoreError> {
        let mut last_error = None;
        let mut any_ok = false;
        for provider in &self.metadata_providers() {
            match provider.trailer(media).await {
                Ok(Some(video)) => return Ok(Some(video)),
                Ok(None) => any_ok = true,
                Err(err) => record_provider_error(&mut last_error, err),
            }
        }
        if any_ok {
            return Ok(None);
        }
        if let Some(err) = last_error {
            return Err(err);
        }
        Ok(None)
    }

    /// Streaming watch-provider IDs and ISO-3166-1 origin countries for `media` (ADR 0020).
    pub async fn distribution_meta(
        &self,
        media: &MediaRef,
    ) -> Result<(Vec<u32>, Vec<String>), CoreError> {
        let mut last_error = None;
        for provider in &self.metadata_providers() {
            match provider.distribution_meta(media).await {
                Ok((providers, countries)) if !providers.is_empty() || !countries.is_empty() => {
                    return Ok((providers, countries));
                }
                Ok(_) => {}
                Err(err) => record_provider_error(&mut last_error, err),
            }
        }
        if media.kind == MediaKind::Series && media.ids.tvdb.is_none() {
            if let Some((bridged_ids, _)) =
                self.bridge_series_ids_from_library(media.ids.tmdb).await
            {
                let bridged = MediaRef {
                    kind: MediaKind::Series,
                    ids: bridged_ids,
                    title: media.title.clone(),
                    year: media.year,
                };
                for provider in &self.metadata_providers() {
                    if let Ok((providers, countries)) = provider.distribution_meta(&bridged).await {
                        if !providers.is_empty() || !countries.is_empty() {
                            return Ok((providers, countries));
                        }
                    }
                }
            }
        }
        if let Some(err) = last_error {
            return Err(err);
        }
        Ok((Vec::new(), Vec::new()))
    }

    /// Calendar entries from both Sonarr and Radarr, merged and sorted.
    ///
    /// Every entry is in a library by definition, so the library state comes
    /// straight from the manager's own entry rather than a second lookup, which
    /// would need an external id the entry does not carry.
    pub async fn calendar(
        &self,
        from: crate::domain::time::Timestamp,
        to: crate::domain::time::Timestamp,
    ) -> Result<Vec<DiscoveryItem>, CoreError> {
        if to.millis() < from.millis() {
            return Err(CoreError::invalid(
                "The calendar range ends before it starts.",
            ));
        }
        let active = self.active_acquisitions().await?;
        let mut items = Vec::new();
        for library in &self.library_managers() {
            for entry in library.calendar(from, to).await? {
                let kind = match entry.kind {
                    crate::ports::LibraryKind::Sonarr => MediaKind::Series,
                    crate::ports::LibraryKind::Radarr => MediaKind::Movie,
                };
                let summary = MediaSummary {
                    media: MediaRef {
                        kind,
                        ids: crate::domain::media::ExternalIds::default(),
                        title: entry.title.clone(),
                        year: entry.year,
                    },
                    original_title: None,
                    overview: None,
                    poster: None,
                    backdrop: None,
                    release_date: None,
                    rating: None,
                    genre_ids: Vec::new(),
                };
                let key = media_key(&summary.media);
                items.push(DiscoveryItem {
                    air_date: entry.air_date,
                    library: Some(LibraryState {
                        library_id: entry.library_id,
                        monitored: entry.monitored,
                        has_file: entry.has_file,
                        path: entry.path,
                        quality_profile: entry.quality_profile,
                        delay_profile: entry.delay_profile,
                        tags: entry.tags,
                        root_folder_path: entry.root_folder_path,
                    }),
                    acquisition_state: active.get(&key).copied(),
                    summary,
                });
            }
        }
        items.sort_by(|a, b| {
            a.air_date
                .cmp(&b.air_date)
                .then(a.summary.media.title.cmp(&b.summary.media.title))
        });
        Ok(items)
    }

    /// Uses the first metadata provider that returns a non-empty page.
    ///
    /// Lookup-only providers (Sonarr, Radarr, TVDB) answer `Unavailable` for
    /// `discover`; that error is skipped, not propagated, so a real catalogue
    /// provider (TMDB) gets its turn. A provider that answers `Ok` but with
    /// no items is also skipped — an empty browse page is treated the same
    /// as "I don't serve this list". When every provider either errored or
    /// returned an empty page, the last non-empty `Ok` wins; if no provider
    /// answered at all, the last error propagates (or `Unavailable` when
    /// nothing is configured).
    async fn first_provider_page(
        &self,
        query: &DiscoverQuery,
    ) -> Result<Page<MediaSummary>, CoreError> {
        let mut last_error = None;
        let mut last_empty: Option<Page<MediaSummary>> = None;
        for provider in &self.metadata_providers() {
            match provider.discover(query).await {
                Ok(page) if !page.items.is_empty() => return Ok(page),
                Ok(page) => last_empty = Some(page),
                Err(e) => record_provider_error(&mut last_error, e),
            }
        }
        if let Some(page) = last_empty {
            return Ok(page);
        }
        // Every provider errored. Surface the real error so the user can
        // see what failed (e.g. a bad TMDB key, a 404 from an endpoint).
        // The previous generic "Browsing needs a catalogue provider" message
        // hid the actual cause.
        if let Some(err) = last_error {
            return Err(err);
        }
        Err(CoreError::unavailable(
            "No metadata provider is configured.",
        ))
    }

    /// Uses the first metadata provider that has details for this title.
    async fn first_details(&self, media: &MediaRef) -> Result<MediaDetails, CoreError> {
        let mut last_error = None;
        for provider in &self.metadata_providers() {
            match provider.details(media).await {
                Ok(details) => return Ok(details),
                Err(e) => record_provider_error(&mut last_error, e),
            }
        }
        Err(last_error
            .unwrap_or_else(|| CoreError::unavailable("No metadata provider is configured.")))
    }

    /// Looks up the title in every library manager, returning the first hit.
    async fn lookup_library(&self, media: &MediaRef) -> Option<LibraryState> {
        for library in &self.library_managers() {
            if let Ok(Some(item)) = library.lookup(media).await {
                return Some(library_item_to_state(item));
            }
        }
        None
    }

    /// Looks up a series in every Sonarr-kind library manager.
    async fn lookup_series_library(&self, ids: ExternalIds) -> Option<crate::ports::LibraryItem> {
        let probe = MediaRef {
            kind: MediaKind::Series,
            ids,
            title: String::new(),
            year: None,
        };
        for library in &self.library_managers() {
            if library.kind() != crate::ports::LibraryKind::Sonarr {
                continue;
            }
            if let Ok(Some(item)) = library.lookup(&probe).await {
                return Some(item);
            }
        }
        None
    }

    /// Resolves `(ExternalIds, LibraryItem)` from Sonarr-kind library managers
    /// when a single numeric series route id may be either a TMDB id or TVDB id.
    async fn bridge_series_ids_from_library(
        &self,
        route_id: Option<u32>,
    ) -> Option<(ExternalIds, crate::ports::LibraryItem)> {
        let id = route_id?;
        if let Some(item) = self
            .lookup_series_library(ExternalIds {
                tmdb: Some(id),
                tvdb: None,
                imdb: None,
            })
            .await
        {
            let ids = ExternalIds {
                tmdb: item.tmdb_id.or(Some(id)),
                tvdb: item.tvdb_id,
                imdb: None,
            };
            return Some((ids, item));
        }
        let item = self
            .lookup_series_library(ExternalIds {
                tmdb: None,
                tvdb: Some(id),
                imdb: None,
            })
            .await?;
        let ids = ExternalIds {
            tmdb: item.tmdb_id,
            tvdb: item.tvdb_id.or(Some(id)),
            imdb: None,
        };
        Some((ids, item))
    }

    /// Finds an active acquisition for this title by normalized name.
    async fn lookup_acquisition(
        &self,
        media: &MediaRef,
    ) -> Result<Option<AcquisitionState>, CoreError> {
        let filter = AcquisitionFilter {
            states: vec![
                AcquisitionState::Queued,
                AcquisitionState::Resolving,
                AcquisitionState::Downloading,
                AcquisitionState::Placing,
                AcquisitionState::Importing,
            ],
            origin: None,
            text: None,
            batch: None,
        };
        let key = normalize(&media.title);
        if key.is_empty() {
            return Ok(None);
        }
        let page = PageRequest {
            limit: 500,
            cursor: None,
        };
        let (items, _) = self.acquisitions.list(&filter, &page).await?;
        Ok(items
            .iter()
            .find(|acq| {
                acq.media
                    .as_ref()
                    .is_some_and(|m| normalize(&m.title) == key)
            })
            .map(|acq| acq.state))
    }

    /// Enriches a page of summaries with library and acquisition state.
    async fn enrich(&self, page: Page<MediaSummary>) -> Result<Page<DiscoveryItem>, CoreError> {
        let active = self.active_acquisitions().await?;
        let mut items = Vec::with_capacity(page.items.len());
        for summary in page.items {
            let library = self.lookup_library(&summary.media).await;
            let key = media_key(&summary.media);
            let acquisition_state = active.get(&key).copied();
            items.push(DiscoveryItem {
                summary,
                library,
                acquisition_state,
                air_date: None,
            });
        }
        Ok(Page {
            items,
            page: page.page,
            total_pages: page.total_pages,
            header: page.header,
        })
    }

    /// Active acquisitions keyed by normalized media identity.
    async fn active_acquisitions(&self) -> Result<HashMap<String, AcquisitionState>, CoreError> {
        let filter = AcquisitionFilter {
            states: vec![
                AcquisitionState::Queued,
                AcquisitionState::Resolving,
                AcquisitionState::Downloading,
                AcquisitionState::Placing,
                AcquisitionState::Importing,
            ],
            origin: None,
            text: None,
            batch: None,
        };
        let page = PageRequest {
            limit: 500,
            cursor: None,
        };
        let (items, _) = self.acquisitions.list(&filter, &page).await?;
        Ok(items
            .into_iter()
            .filter_map(|acq| {
                let key = media_key(acq.media.as_ref()?);
                Some((key, acq.state))
            })
            .collect())
    }
}

fn apply_character_artwork(credits: &mut crate::ports::MediaCredits, artwork: &[CharacterArtwork]) {
    let mut by_char: HashMap<String, &CharacterArtwork> = HashMap::new();
    let mut by_person: HashMap<String, &CharacterArtwork> = HashMap::new();

    for item in artwork {
        let ckey = normalize_cast_key(&item.character_name);
        if !ckey.is_empty() {
            by_char.entry(ckey).or_insert(item);
        }
        if let Some(person) = item.person_name.as_deref() {
            let pkey = normalize_cast_key(person);
            if !pkey.is_empty() {
                by_person.entry(pkey).or_insert(item);
            }
        }
    }

    let apply_entry = |entry: &mut CreditEntry| {
        if entry.character_image.is_some() && entry.profile_path.is_some() {
            return;
        }
        let mut matched: Option<&CharacterArtwork> = None;
        if let Some(ch) = entry.character.as_deref() {
            let key = normalize_cast_key(ch);
            if let Some(hit) = by_char.get(&key) {
                matched = Some(*hit);
            } else {
                for part in ch.split('/') {
                    let pkey = normalize_cast_key(part);
                    if let Some(hit) = by_char.get(&pkey) {
                        matched = Some(*hit);
                        break;
                    }
                }
            }
        }
        if matched.is_none() {
            for role in &entry.roles {
                let key = normalize_cast_key(&role.character);
                if let Some(hit) = by_char.get(&key) {
                    matched = Some(*hit);
                    break;
                }
            }
        }
        if matched.is_none() {
            let pkey = normalize_cast_key(&entry.name);
            if let Some(hit) = by_person.get(&pkey) {
                matched = Some(*hit);
            }
        }
        if let Some(hit) = matched {
            if entry.character_image.is_none() {
                entry.character_image = hit.character_image.clone();
            }
            if entry.profile_path.is_none() {
                entry.profile_path = hit.person_image.clone();
            }
        }
    };

    for entry in &mut credits.cast {
        apply_entry(entry);
    }
    for entry in &mut credits.guest_stars {
        apply_entry(entry);
    }
    for entry in &mut credits.season_aggregate_cast {
        apply_entry(entry);
    }
}

fn normalize_cast_key(raw: &str) -> String {
    let mut s = raw.trim().to_lowercase();
    while let Some(idx) = s.rfind('(') {
        if s.ends_with(')') {
            let inside = &s[idx + 1..s.len() - 1];
            if inside.contains("voice") || inside.contains("uncredited") {
                s.truncate(idx);
                s = s.trim_end().to_owned();
                continue;
            }
        }
        break;
    }
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn record_provider_error(slot: &mut Option<CoreError>, next: CoreError) {
    let keep_existing = slot.as_ref().is_some_and(|prev| {
        prev.class() != &crate::domain::ErrorClass::Unavailable
            && next.class() == &crate::domain::ErrorClass::Unavailable
    });
    if !keep_existing {
        *slot = Some(next);
    }
}

fn merged_media_ref(query: &MediaRef, resolved: &MediaRef) -> MediaRef {
    MediaRef {
        kind: query.kind,
        ids: ExternalIds {
            tmdb: resolved.ids.tmdb.or(query.ids.tmdb),
            tvdb: resolved.ids.tvdb.or(query.ids.tvdb),
            imdb: resolved.ids.imdb.clone().or_else(|| query.ids.imdb.clone()),
        },
        title: if resolved.title.is_empty() {
            query.title.clone()
        } else {
            resolved.title.clone()
        },
        year: resolved.year.or(query.year),
    }
}

fn library_item_to_state(item: crate::ports::LibraryItem) -> LibraryState {
    LibraryState {
        library_id: item.library_id,
        monitored: item.monitored,
        has_file: item.has_file,
        path: item.path,
        quality_profile: item.quality_profile,
        delay_profile: item.delay_profile,
        tags: item.tags,
        root_folder_path: item.root_folder_path,
    }
}

fn media_key(media: &MediaRef) -> String {
    match media.kind {
        MediaKind::Series => format!("series:{}", normalize(&media.title)),
        MediaKind::Movie => format!("movie:{}", normalize(&media.title)),
    }
}

fn normalize(title: &str) -> String {
    title
        .chars()
        .filter(|ch| ch.is_alphanumeric() || ch.is_whitespace())
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

#[cfg(test)]
mod artwork_tests {
    use super::*;
    use crate::ports::MediaCredits;

    #[test]
    fn applies_tvdb_character_artwork_matching_voice_suffix() {
        let mut credits = MediaCredits {
            media: MediaRef {
                kind: MediaKind::Series,
                ids: ExternalIds {
                    tmdb: Some(12225),
                    tvdb: Some(78804),
                    imdb: None,
                },
                title: "Peppa Pig".to_owned(),
                year: Some(2004),
            },
            season_number: Some(3),
            episode_number: Some(1),
            source: "TMDB".to_owned(),
            cast: vec![CreditEntry {
                person_id: 1,
                name: "Richard Ridings".to_owned(),
                character: Some("Daddy Pig (voice)".to_owned()),
                roles: Vec::new(),
                order: Some(0),
                episode_count: None,
                known_for_department: Some("Acting".to_owned()),
                credit_group: "cast".to_owned(),
                source: "TMDB".to_owned(),
                profile_path: None,
                character_image: None,
                gender: Some(2),
            }],
            guest_stars: Vec::new(),
            season_aggregate_cast: Vec::new(),
        };

        let artwork = vec![CharacterArtwork {
            character_name: "Daddy Pig".to_owned(),
            person_name: Some("Richard Ridings".to_owned()),
            character_image: Some("https://artworks.thetvdb.com/char/daddy.jpg".to_owned()),
            person_image: Some("https://artworks.thetvdb.com/actor/richard.jpg".to_owned()),
        }];

        apply_character_artwork(&mut credits, &artwork);
        assert_eq!(
            credits.cast[0].character_image.as_deref(),
            Some("https://artworks.thetvdb.com/char/daddy.jpg")
        );
        assert_eq!(
            credits.cast[0].profile_path.as_deref(),
            Some("https://artworks.thetvdb.com/actor/richard.jpg")
        );
    }
}
