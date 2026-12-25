//! Read queries and record-to-port mappers (`lookup`, `all`, `episodes`, `calendar`).

use std::collections::HashMap;

use crate::{
    domain::{
        media::{MediaKind, MediaRef},
        time::Timestamp,
        CoreError,
    },
    ports::{CollectionRef, LibraryEntry, LibraryEpisode, LibraryItem, LibraryKind},
};

use super::{
    super::store_port::{CatalogCollection, CatalogMovie, CatalogSeries, EmbeddedCatalogStore},
    EmbeddedLibraryManager,
};

pub(super) struct LookupMaps {
    pub root_paths: HashMap<i64, String>,
    pub quality_names: HashMap<i64, String>,
    pub delay_names: HashMap<i64, String>,
    pub collections: HashMap<i64, CatalogCollection>,
}

impl LookupMaps {
    pub async fn load(
        store: &dyn EmbeddedCatalogStore,
        kind: LibraryKind,
    ) -> Result<Self, CoreError> {
        let root_paths = store
            .list_root_folders(kind)
            .await?
            .into_iter()
            .map(|r| (r.id, r.path))
            .collect();
        let quality_names = store
            .list_quality_profiles(kind)
            .await?
            .into_iter()
            .map(|p| (p.id, p.name))
            .collect();
        let delay_names = store
            .list_delay_profiles()
            .await?
            .into_iter()
            .map(|d| (d.id, d.name))
            .collect();
        let collections = if kind == LibraryKind::Radarr {
            store
                .list_collections()
                .await?
                .into_iter()
                .map(|c| (c.id, c))
                .collect()
        } else {
            HashMap::new()
        };
        Ok(Self {
            root_paths,
            quality_names,
            delay_names,
            collections,
        })
    }

    fn collection_ref(&self, id: Option<i64>) -> Option<CollectionRef> {
        let col = self.collections.get(&id?)?;
        Some(CollectionRef {
            tmdb_id: col.tmdb_id,
            name: col.title.clone(),
        })
    }
}

impl EmbeddedLibraryManager {
    pub(super) async fn lookup_impl(
        &self,
        media: &MediaRef,
    ) -> Result<Option<LibraryItem>, CoreError> {
        match (self.kind, media.kind) {
            (LibraryKind::Radarr, MediaKind::Movie) => {
                let tmdb = media
                    .ids
                    .tmdb
                    .ok_or_else(|| CoreError::invalid("Movie lookup requires a TMDB id."))?;
                let Some(movie) = self.store.get_movie_by_tmdb(tmdb).await? else {
                    return Ok(None);
                };
                let maps = LookupMaps::load(self.store.as_ref(), self.kind).await?;
                Ok(Some(movie_to_item(&movie, &maps)))
            }
            (LibraryKind::Sonarr, MediaKind::Series) => {
                if media.ids.tvdb.is_none() && media.ids.tmdb.is_none() {
                    return Err(CoreError::invalid(
                        "Series lookup requires a TVDB or TMDB id.",
                    ));
                }
                let Some(series) = self
                    .store
                    .get_series_by_external(media.ids.tvdb, media.ids.tmdb)
                    .await?
                else {
                    return Ok(None);
                };
                let maps = LookupMaps::load(self.store.as_ref(), self.kind).await?;
                Ok(Some(series_to_item(&series, &maps)))
            }
            (LibraryKind::Radarr, MediaKind::Series) => Err(CoreError::invalid(
                "Embedded movie manager cannot look up a series.",
            )),
            (LibraryKind::Sonarr, MediaKind::Movie) => Err(CoreError::invalid(
                "Embedded series manager cannot look up a movie.",
            )),
        }
    }

    pub(super) async fn all_impl(&self, kind: LibraryKind) -> Result<Vec<LibraryEntry>, CoreError> {
        if kind != self.kind {
            return Err(CoreError::invalid(format!(
                "Library kind mismatch: manager is {:?}, asked for {:?}.",
                self.kind, kind
            )));
        }
        let maps = LookupMaps::load(self.store.as_ref(), self.kind).await?;
        match self.kind {
            LibraryKind::Radarr => {
                let movies = self.store.list_movies().await?;
                Ok(movies
                    .iter()
                    .map(|m| movie_to_entry(m, &maps, effective_movie_air_ms(m)))
                    .collect())
            }
            LibraryKind::Sonarr => {
                let series_list = self.store.list_series().await?;
                Ok(series_list
                    .iter()
                    .map(|s| series_to_entry(s, &maps, s.next_air_date_ms))
                    .collect())
            }
        }
    }

    pub(super) async fn episodes_impl(
        &self,
        library_id: i64,
    ) -> Result<Vec<LibraryEpisode>, CoreError> {
        if self.kind == LibraryKind::Radarr {
            return Ok(Vec::new());
        }
        if self.store.get_series(library_id).await?.is_none() {
            return Err(CoreError::not_found(format!(
                "Series {library_id} does not exist in the embedded library."
            )));
        }
        let files: HashMap<i64, String> = self
            .store
            .list_files_for_series(library_id)
            .await?
            .into_iter()
            .map(|f| (f.id, f.absolute_path))
            .collect();
        let eps = self.store.list_episodes(library_id).await?;
        Ok(eps
            .into_iter()
            .map(|ep| LibraryEpisode {
                season: ep.season_number,
                episode: ep.episode_number,
                title: ep.title,
                air_date: ep.air_date_ms.map(Timestamp),
                monitored: ep.monitored,
                has_file: ep.has_file,
                cutoff_met: ep.cutoff_met,
                overview: ep.overview,
                file_id: ep.file_id,
                file_path: ep.file_id.and_then(|fid| files.get(&fid).cloned()),
            })
            .collect())
    }

    pub(super) async fn calendar_impl(
        &self,
        from: Timestamp,
        to: Timestamp,
    ) -> Result<Vec<LibraryEntry>, CoreError> {
        if to.millis() < from.millis() {
            return Err(CoreError::invalid(
                "Calendar range end timestamp precedes start timestamp.",
            ));
        }
        let (lo, hi) = (from.millis(), to.millis());
        let maps = LookupMaps::load(self.store.as_ref(), self.kind).await?;
        match self.kind {
            LibraryKind::Radarr => {
                let movies = self.store.list_movies().await?;
                let mut entries: Vec<LibraryEntry> = movies
                    .iter()
                    .filter_map(|m| {
                        let at = effective_movie_air_ms(m)?;
                        (at >= lo && at <= hi).then(|| movie_to_entry(m, &maps, Some(at)))
                    })
                    .collect();
                entries.sort_by(|a, b| {
                    a.air_date
                        .cmp(&b.air_date)
                        .then_with(|| a.title.cmp(&b.title))
                });
                Ok(entries)
            }
            LibraryKind::Sonarr => self.calendar_series(&maps, lo, hi).await,
        }
    }

    async fn calendar_series(
        &self,
        maps: &LookupMaps,
        lo: i64,
        hi: i64,
    ) -> Result<Vec<LibraryEntry>, CoreError> {
        let series_list = self.store.list_series().await?;
        let mut entries = Vec::new();
        for s in &series_list {
            let eps = self.store.list_episodes(s.id).await?;
            let earliest_in_window = eps
                .iter()
                .filter_map(|ep| ep.air_date_ms)
                .filter(|&ms| ms >= lo && ms <= hi)
                .min();
            if let Some(air_ms) = earliest_in_window {
                entries.push(series_to_entry(s, maps, Some(air_ms)));
            }
        }
        entries.sort_by(|a, b| {
            a.air_date
                .cmp(&b.air_date)
                .then_with(|| a.title.cmp(&b.title))
        });
        Ok(entries)
    }
}

pub(super) fn effective_movie_air_ms(m: &CatalogMovie) -> Option<i64> {
    m.digital_date_ms
        .or(m.release_date_ms)
        .or(m.physical_date_ms)
}

pub(super) fn movie_to_item(m: &CatalogMovie, maps: &LookupMaps) -> LibraryItem {
    LibraryItem {
        library_id: m.id,
        monitored: m.monitored,
        has_file: m.has_file,
        path: Some(m.folder_path.clone()),
        quality_profile: maps.quality_names.get(&m.quality_profile_id).cloned(),
        delay_profile: m
            .delay_profile_id
            .and_then(|id| maps.delay_names.get(&id).cloned()),
        tags: m.tags.clone(),
        root_folder_path: maps.root_paths.get(&m.root_folder_id).cloned(),
        size_on_disk: Some(m.size_on_disk),
        status: Some(m.status.clone()),
        genres: m.genres.clone(),
        rating: m.rating,
        poster: m.poster.clone(),
        tmdb_id: Some(m.tmdb_id),
        tvdb_id: None,
        collection: maps.collection_ref(m.collection_id),
    }
}

pub(super) fn series_to_item(s: &CatalogSeries, maps: &LookupMaps) -> LibraryItem {
    LibraryItem {
        library_id: s.id,
        monitored: s.monitored,
        has_file: s.episode_file_count > 0,
        path: Some(s.folder_path.clone()),
        quality_profile: maps.quality_names.get(&s.quality_profile_id).cloned(),
        delay_profile: s
            .delay_profile_id
            .and_then(|id| maps.delay_names.get(&id).cloned()),
        tags: s.tags.clone(),
        root_folder_path: maps.root_paths.get(&s.root_folder_id).cloned(),
        size_on_disk: Some(s.size_on_disk),
        status: Some(s.status.clone()),
        genres: s.genres.clone(),
        rating: s.rating,
        poster: s.poster.clone(),
        tmdb_id: s.tmdb_id,
        tvdb_id: Some(s.tvdb_id),
        collection: None,
    }
}

pub(super) fn movie_to_entry(
    m: &CatalogMovie,
    maps: &LookupMaps,
    air_ms: Option<i64>,
) -> LibraryEntry {
    LibraryEntry {
        library_id: m.id,
        kind: LibraryKind::Radarr,
        title: m.title.clone(),
        year: m.year,
        monitored: m.monitored,
        has_file: m.has_file,
        path: Some(m.folder_path.clone()),
        season_count: None,
        episode_file_count: None,
        total_episode_count: None,
        coverage_episode_count: None,
        coverage_file_count: None,
        runtime_minutes: m.runtime_minutes,
        air_date: air_ms.map(Timestamp),
        quality_profile: maps.quality_names.get(&m.quality_profile_id).cloned(),
        delay_profile: m
            .delay_profile_id
            .and_then(|id| maps.delay_names.get(&id).cloned()),
        tags: m.tags.clone(),
        root_folder_path: maps.root_paths.get(&m.root_folder_id).cloned(),
        size_on_disk: Some(m.size_on_disk),
        status: Some(m.status.clone()),
        genres: m.genres.clone(),
        rating: m.rating,
        poster: m.poster.clone(),
        tmdb_id: Some(m.tmdb_id),
        tvdb_id: None,
        collection: maps.collection_ref(m.collection_id),
    }
}

pub(super) fn series_to_entry(
    s: &CatalogSeries,
    maps: &LookupMaps,
    air_ms: Option<i64>,
) -> LibraryEntry {
    LibraryEntry {
        library_id: s.id,
        kind: LibraryKind::Sonarr,
        title: s.title.clone(),
        year: s.year,
        monitored: s.monitored,
        has_file: s.episode_file_count > 0,
        path: Some(s.folder_path.clone()),
        season_count: Some(s.season_count),
        episode_file_count: Some(s.episode_file_count),
        total_episode_count: Some(s.total_episode_count),
        coverage_episode_count: Some(s.coverage_episode_count),
        coverage_file_count: Some(s.coverage_file_count),
        runtime_minutes: s.runtime_minutes,
        air_date: air_ms.map(Timestamp),
        quality_profile: maps.quality_names.get(&s.quality_profile_id).cloned(),
        delay_profile: s
            .delay_profile_id
            .and_then(|id| maps.delay_names.get(&id).cloned()),
        tags: s.tags.clone(),
        root_folder_path: maps.root_paths.get(&s.root_folder_id).cloned(),
        size_on_disk: Some(s.size_on_disk),
        status: Some(s.status.clone()),
        genres: s.genres.clone(),
        rating: s.rating,
        poster: s.poster.clone(),
        tmdb_id: s.tmdb_id,
        tvdb_id: Some(s.tvdb_id),
        collection: None,
    }
}

/// Parses an ISO date prefix (`YYYY-MM-DD` or RFC3339 `YYYY-MM-DDTHH:MM:SS...`)
/// into midnight UTC milliseconds since Unix epoch (Howard Hinnant's algorithm).
pub(super) fn parse_iso_date_ms(text: &str) -> Option<i64> {
    let date_part = text.trim().get(..10)?;
    let mut parts = date_part.split('-');
    let year: i64 = parts.next()?.parse().ok()?;
    let month: u32 = parts.next()?.parse().ok()?;
    let day: u32 = parts.next()?.parse().ok()?;
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let y = year - i64::from(month <= 2);
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let m = i64::from(month);
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + i64::from(day) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some(days * 86_400_000)
}

/// Extracts a 4-digit year from `"YYYY-MM-DD..."`.
pub(super) fn year_from_date(text: Option<&str>) -> Option<u16> {
    text?.trim().get(..4)?.parse().ok()
}
