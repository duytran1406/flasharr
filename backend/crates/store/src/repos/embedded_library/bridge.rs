//! [`EmbeddedCatalogStore`] implementation for [`SqliteEmbeddedLibraryRepo`].
//!
//! Bridges `flasharr-core::app::embedded_arr::EmbeddedLibraryManager` directly onto
//! the 15 `STRICT` SQLite tables of `0006_embedded_arr.sql`, executing all database
//! reads and transactions off the async runtime via [`crate::Store::run`] and
//! [`crate::Store::tx`].

use std::collections::{HashMap, HashSet};

use async_trait::async_trait;
use flasharr_core::{
    app::embedded_arr::store_port::{
        CatalogBlocklistEntry, CatalogCollection, CatalogDelayProfile, CatalogEpisode, CatalogFile,
        CatalogHistoryEntry, CatalogMovie, CatalogQualityProfile, CatalogRootFolder, CatalogSeason,
        CatalogSeries, CatalogTag, EmbeddedCatalogStore, FileSwapOutcome, WantedJob,
    },
    domain::{CoreError, Timestamp},
    ports::LibraryKind,
};
use rusqlite::{params, Connection, OptionalExtension};

use super::{
    automation::{fetch_blocklist_by_id, fetch_history_by_id},
    bridge_map::{
        fold_or_keep, normalize_movie_status_str, normalize_series_status_str,
        normalize_series_type_str, rewrite_tag_across_titles, store_kind,
        sync_embedded_subtitles_tx, to_catalog_blocklist, to_catalog_collection,
        to_catalog_delay_profile, to_catalog_episode, to_catalog_file, to_catalog_history,
        to_catalog_movie, to_catalog_quality_profile, to_catalog_root_folder, to_catalog_season,
        to_catalog_series, to_catalog_tag, to_profile_kind, to_wanted_job, wanted_target_str,
    },
    files::{fetch_file_by_id, read_library_file, FILE_COLUMNS},
    helpers::{encode_string_list, validate_json_text},
    movies::{fetch_movie_by_id, query_movies_where},
    profiles::{fetch_collection, fetch_delay_profile, fetch_quality_profile, read_tag},
    series::{fetch_series_by_id, read_episode, EPISODE_SELECT},
    wanted::{fetch_wanted_by_key, read_wanted_job, WANTED_COLUMNS},
    SqliteEmbeddedLibraryRepo,
};
use crate::error::DbError;

impl SqliteEmbeddedLibraryRepo {
    /// Read the movie catalog and its current files in one SQLite snapshot.
    pub async fn movies_with_files(
        &self,
        id: Option<i64>,
    ) -> Result<Vec<(CatalogMovie, Option<CatalogFile>)>, CoreError> {
        self.store
            .run(move |conn| {
                let tx = conn.transaction()?;
                let (movies, files) = if let Some(id) = id {
                    (
                        fetch_movie_by_id(&tx, id)?.into_iter().collect(),
                        query_files_where(&tx, "WHERE movie_id = ?1 ORDER BY id", [id])?,
                    )
                } else {
                    (
                        query_movies_where(&tx, "ORDER BY m.title_folded, m.id", &[])?,
                        query_files_where(&tx, "WHERE movie_id IS NOT NULL ORDER BY id", [])?,
                    )
                };
                let mut files: HashMap<_, _> = files
                    .into_iter()
                    .filter_map(|file| file.movie_id.map(|id| (id, file)))
                    .collect();
                Ok(movies
                    .into_iter()
                    .map(|movie| {
                        let file = files.remove(&movie.id);
                        (to_catalog_movie(movie), file)
                    })
                    .collect())
            })
            .await
    }

    /// Read canonical episode numbers and their file associations atomically.
    pub async fn episodes_with_files(
        &self,
        series_id: i64,
    ) -> Result<Vec<(CatalogEpisode, Option<CatalogFile>)>, CoreError> {
        self.store
            .run(move |conn| {
                let tx = conn.transaction()?;
                if fetch_series_by_id(&tx, series_id)?.is_none() {
                    return Err(CoreError::not_found("Series not found.").into());
                }
                let episodes = query_episodes_for_series(&tx, series_id)?;
                let files: HashMap<_, _> =
                    query_files_where(&tx, "WHERE series_id = ?1", [series_id])?
                        .into_iter()
                        .map(|file| (file.id, file))
                        .collect();
                Ok(episodes
                    .into_iter()
                    .map(|episode| {
                        let file = episode.file_id.and_then(|id| files.get(&id)).cloned();
                        (episode, file)
                    })
                    .collect())
            })
            .await
    }

    /// Read one episode and the linked file, if present.
    pub async fn episode_with_file(
        &self,
        id: i64,
    ) -> Result<Option<(CatalogEpisode, Option<CatalogFile>)>, CoreError> {
        self.store
            .run(move |conn| {
                let tx = conn.transaction()?;
                let sql = format!("{EPISODE_SELECT} WHERE ep.id = ?1");
                let mut stmt = tx.prepare(&sql)?;
                let mut rows = stmt.query([id])?;
                let Some(episode) = rows.next()?.map(read_episode).transpose()? else {
                    return Ok(None);
                };
                let file = match episode.file_id {
                    Some(id) => fetch_file_by_id(&tx, id)?
                        .filter(|file| file.series_id == Some(episode.series_id))
                        .map(to_catalog_file),
                    None => None,
                };
                Ok(Some((to_catalog_episode(episode), file)))
            })
            .await
    }
}

#[async_trait]
impl EmbeddedCatalogStore for SqliteEmbeddedLibraryRepo {
    async fn list_root_folders(
        &self,
        kind: LibraryKind,
    ) -> Result<Vec<CatalogRootFolder>, CoreError> {
        let rows =
            SqliteEmbeddedLibraryRepo::list_root_folders(self, Some(store_kind(kind))).await?;
        Ok(rows.into_iter().map(to_catalog_root_folder).collect())
    }

    async fn get_root_folder(&self, id: i64) -> Result<Option<CatalogRootFolder>, CoreError> {
        Ok(self
            .root_folder_by_id(id)
            .await?
            .map(to_catalog_root_folder))
    }

    async fn add_root_folder(
        &self,
        kind: LibraryKind,
        path: &str,
        now_ms: i64,
    ) -> Result<CatalogRootFolder, CoreError> {
        let trimmed = path.trim().to_owned();
        if trimmed.is_empty() {
            return Err(CoreError::invalid("Root folder path must not be empty."));
        }
        let sk = store_kind(kind);
        self.store
            .tx(move |tx| {
                let exists: Option<i64> = tx
                    .query_row(
                        "SELECT id FROM library_root_folders WHERE path = ?1",
                        [&trimmed],
                        |r| r.get(0),
                    )
                    .optional()?;
                if exists.is_some() {
                    return Err(CoreError::invalid(format!(
                        "Root folder '{trimmed}' already exists."
                    ))
                    .into());
                }
                tx.execute(
                    "INSERT INTO library_root_folders (kind, path, created_at) VALUES (?1, ?2, ?3)",
                    params![sk.as_str(), trimmed, now_ms],
                )?;
                Ok(CatalogRootFolder {
                    id: tx.last_insert_rowid(),
                    kind,
                    path: trimmed,
                    created_at: now_ms,
                })
            })
            .await
    }

    async fn remove_root_folder(&self, id: i64) -> Result<bool, CoreError> {
        self.store
            .tx(move |tx| {
                let used: i64 = tx.query_row(
                    "SELECT (SELECT COUNT(*) FROM library_movies WHERE root_folder_id = ?1)
                          + (SELECT COUNT(*) FROM library_series WHERE root_folder_id = ?1)",
                    [id],
                    |r| r.get(0),
                )?;
                if used > 0 {
                    return Err(CoreError::invalid(format!(
                        "Cannot delete root folder {id}: referenced by {used} library title(s)."
                    ))
                    .into());
                }
                let changed = tx.execute("DELETE FROM library_root_folders WHERE id = ?1", [id])?;
                Ok(changed > 0)
            })
            .await
    }

    async fn list_quality_profiles(
        &self,
        kind: LibraryKind,
    ) -> Result<Vec<CatalogQualityProfile>, CoreError> {
        let rows =
            SqliteEmbeddedLibraryRepo::list_quality_profiles(self, Some(store_kind(kind))).await?;
        Ok(rows.into_iter().map(to_catalog_quality_profile).collect())
    }

    async fn get_quality_profile(
        &self,
        id: i64,
    ) -> Result<Option<CatalogQualityProfile>, CoreError> {
        Ok(self
            .quality_profile_by_id(id)
            .await?
            .map(to_catalog_quality_profile))
    }

    async fn save_quality_profile(
        &self,
        profile: &CatalogQualityProfile,
        now_ms: i64,
    ) -> Result<CatalogQualityProfile, CoreError> {
        let p = profile.clone();
        self.store
            .tx(move |tx| save_quality_profile_bridge_tx(tx, &p, now_ms))
            .await
    }

    async fn delete_quality_profile(&self, id: i64) -> Result<bool, CoreError> {
        self.store
            .tx(move |tx| {
                let in_use: i64 = tx.query_row(
                    "SELECT (SELECT COUNT(*) FROM library_movies WHERE quality_profile_id = ?1)
                          + (SELECT COUNT(*) FROM library_series WHERE quality_profile_id = ?1)",
                    [id],
                    |r| r.get(0),
                )?;
                if in_use > 0 {
                    return Err(CoreError::invalid(format!(
                        "Cannot delete quality profile {id}: it is currently in use by {in_use} library title(s)."
                    ))
                    .into());
                }
                let changed = tx.execute("DELETE FROM quality_profiles WHERE id = ?1", [id])?;
                Ok(changed > 0)
            })
            .await
    }

    async fn list_delay_profiles(&self) -> Result<Vec<CatalogDelayProfile>, CoreError> {
        let rows = SqliteEmbeddedLibraryRepo::list_delay_profiles(self).await?;
        Ok(rows.into_iter().map(to_catalog_delay_profile).collect())
    }

    async fn save_delay_profile(
        &self,
        profile: &CatalogDelayProfile,
        now_ms: i64,
    ) -> Result<CatalogDelayProfile, CoreError> {
        let p = profile.clone();
        self.store
            .tx(move |tx| save_delay_profile_bridge_tx(tx, &p, now_ms))
            .await
    }

    async fn delete_delay_profile(&self, id: i64) -> Result<bool, CoreError> {
        self.store
            .run(move |conn| {
                let changed = conn.execute("DELETE FROM delay_profiles WHERE id = ?1", [id])?;
                Ok(changed > 0)
            })
            .await
    }

    async fn list_tags(&self) -> Result<Vec<CatalogTag>, CoreError> {
        let rows = SqliteEmbeddedLibraryRepo::list_tags(self).await?;
        Ok(rows.into_iter().map(to_catalog_tag).collect())
    }

    async fn ensure_tag(&self, label: &str, now_ms: i64) -> Result<CatalogTag, CoreError> {
        let trimmed = label.trim().to_owned();
        if trimmed.is_empty() {
            return Err(CoreError::invalid("Tag label must not be empty."));
        }
        self.store
            .tx(move |tx| {
                if let Some(found) = tx
                    .query_row(
                        "SELECT id, label, created_at FROM library_tags WHERE label = ?1 COLLATE NOCASE",
                        [&trimmed],
                        read_tag,
                    )
                    .optional()?
                {
                    return Ok(to_catalog_tag(found));
                }
                tx.execute(
                    "INSERT INTO library_tags (label, created_at) VALUES (?1, ?2)",
                    params![trimmed, now_ms],
                )?;
                Ok(CatalogTag {
                    id: tx.last_insert_rowid(),
                    label: trimmed,
                    created_at: now_ms,
                })
            })
            .await
    }

    async fn rename_tag(&self, id: i64, label: &str) -> Result<Option<CatalogTag>, CoreError> {
        let trimmed = label.trim().to_owned();
        if trimmed.is_empty() {
            return Err(CoreError::invalid("Tag label must not be empty."));
        }
        self.store
            .tx(move |tx| {
                let conflict: Option<i64> = tx
                    .query_row(
                        "SELECT id FROM library_tags WHERE id != ?1 AND label = ?2 COLLATE NOCASE",
                        params![id, trimmed],
                        |r| r.get(0),
                    )
                    .optional()?;
                if conflict.is_some() {
                    return Err(
                        CoreError::invalid(format!("Tag '{trimmed}' already exists.")).into(),
                    );
                }
                let Some(existing) = tx
                    .query_row(
                        "SELECT id, label, created_at FROM library_tags WHERE id = ?1",
                        [id],
                        read_tag,
                    )
                    .optional()?
                else {
                    return Ok(None);
                };
                tx.execute(
                    "UPDATE library_tags SET label = ?2 WHERE id = ?1",
                    params![id, trimmed],
                )?;
                rewrite_tag_across_titles(tx, &existing.label, Some(&trimmed))?;
                Ok(Some(CatalogTag {
                    id,
                    label: trimmed,
                    created_at: existing.created_at.millis(),
                }))
            })
            .await
    }

    async fn remove_tag(&self, id: i64) -> Result<bool, CoreError> {
        self.store
            .tx(move |tx| {
                let Some(existing) = tx
                    .query_row(
                        "SELECT id, label, created_at FROM library_tags WHERE id = ?1",
                        [id],
                        read_tag,
                    )
                    .optional()?
                else {
                    return Ok(false);
                };
                tx.execute("DELETE FROM library_tags WHERE id = ?1", [id])?;
                rewrite_tag_across_titles(tx, &existing.label, None)?;
                Ok(true)
            })
            .await
    }

    async fn list_collections(&self) -> Result<Vec<CatalogCollection>, CoreError> {
        let rows = SqliteEmbeddedLibraryRepo::list_collections(self).await?;
        Ok(rows.into_iter().map(to_catalog_collection).collect())
    }

    async fn upsert_collection_by_tmdb(
        &self,
        col: &CatalogCollection,
        now_ms: i64,
    ) -> Result<CatalogCollection, CoreError> {
        let c = col.clone();
        self.store
            .tx(move |tx| {
                tx.execute(
                    "INSERT INTO library_collections
                         (tmdb_id, title, monitored, root_folder_id, quality_profile_id,
                          overview, poster, updated_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                     ON CONFLICT (tmdb_id) DO UPDATE SET
                         title = excluded.title,
                         overview = COALESCE(excluded.overview, library_collections.overview),
                         poster = COALESCE(excluded.poster, library_collections.poster),
                         updated_at = excluded.updated_at",
                    params![
                        i64::from(c.tmdb_id),
                        c.title,
                        i64::from(c.monitored),
                        c.root_folder_id,
                        c.quality_profile_id,
                        c.overview,
                        c.poster,
                        now_ms
                    ],
                )?;
                let id: i64 = tx.query_row(
                    "SELECT id FROM library_collections WHERE tmdb_id = ?1",
                    [i64::from(c.tmdb_id)],
                    |r| r.get(0),
                )?;
                let saved = fetch_collection(tx, id)?
                    .ok_or_else(|| CoreError::permanent("upserted collection missing"))?;
                Ok(to_catalog_collection(saved))
            })
            .await
    }

    async fn attach_collection_movies(
        &self,
        collection_id: i64,
        tmdb_ids: &[u32],
        now_ms: i64,
    ) -> Result<(), CoreError> {
        let ids = tmdb_ids.to_vec();
        self.store
            .tx(move |tx| {
                if fetch_collection(tx, collection_id)?.is_none() {
                    return Err(CoreError::not_found("collection").into());
                }
                let mut update = tx.prepare_cached(
                "UPDATE library_movies SET collection_id = ?1, updated_at = ?2 WHERE tmdb_id = ?3"
            )?;
                for id in ids.into_iter().filter(|id| *id > 0) {
                    update.execute(params![collection_id, now_ms, i64::from(id)])?;
                }
                Ok(())
            })
            .await
    }

    async fn update_collection(
        &self,
        col: &CatalogCollection,
        now_ms: i64,
    ) -> Result<Option<CatalogCollection>, CoreError> {
        let c = col.clone();
        self.store
            .tx(move |tx| update_collection_bridge_tx(tx, &c, now_ms))
            .await
    }

    async fn bulk_touch_collections(
        &self,
        ids: &[i64],
        monitored: bool,
        now_ms: i64,
    ) -> Result<usize, CoreError> {
        if ids.is_empty() {
            return Ok(0);
        }
        let ids = ids.to_vec();
        self.store
            .tx(move |tx| {
                let mut count = 0usize;
                for id in ids {
                    count += tx.execute(
                        "UPDATE library_collections SET monitored = ?2, updated_at = ?3 WHERE id = ?1",
                        params![id, i64::from(monitored), now_ms],
                    )?;
                }
                Ok(count)
            })
            .await
    }

    async fn list_movies(&self) -> Result<Vec<CatalogMovie>, CoreError> {
        Ok(self
            .all_movies()
            .await?
            .into_iter()
            .map(to_catalog_movie)
            .collect())
    }

    async fn get_movie(&self, id: i64) -> Result<Option<CatalogMovie>, CoreError> {
        Ok(self.movie_by_id(id).await?.map(to_catalog_movie))
    }

    async fn get_movie_by_tmdb(&self, tmdb_id: u32) -> Result<Option<CatalogMovie>, CoreError> {
        Ok(self.movie_by_tmdb_id(tmdb_id).await?.map(to_catalog_movie))
    }

    async fn save_movie(
        &self,
        movie: &CatalogMovie,
        now_ms: i64,
    ) -> Result<CatalogMovie, CoreError> {
        let m = movie.clone();
        self.store
            .tx(move |tx| save_movie_bridge_tx(tx, &m, now_ms))
            .await
    }

    async fn delete_movie(
        &self,
        id: i64,
    ) -> Result<Option<(CatalogMovie, Vec<CatalogFile>)>, CoreError> {
        self.store
            .tx(move |tx| {
                let Some(movie) = fetch_movie_by_id(tx, id)? else {
                    return Ok(None);
                };
                let files = query_files_where(tx, "WHERE movie_id = ?1 ORDER BY id ASC", [id])?;
                tx.execute("DELETE FROM library_movies WHERE id = ?1", [id])?;
                Ok(Some((to_catalog_movie(movie), files)))
            })
            .await
    }

    async fn list_series(&self) -> Result<Vec<CatalogSeries>, CoreError> {
        Ok(self
            .all_series()
            .await?
            .into_iter()
            .map(to_catalog_series)
            .collect())
    }

    async fn get_series(&self, id: i64) -> Result<Option<CatalogSeries>, CoreError> {
        Ok(self.series_by_id(id).await?.map(to_catalog_series))
    }

    async fn get_series_by_external(
        &self,
        tvdb_id: Option<u32>,
        tmdb_id: Option<u32>,
    ) -> Result<Option<CatalogSeries>, CoreError> {
        Ok(self
            .series_by_tvdb_or_tmdb(tvdb_id, tmdb_id)
            .await?
            .map(to_catalog_series))
    }

    async fn insert_series(
        &self,
        series: &CatalogSeries,
        seasons: &[CatalogSeason],
        episodes: &[CatalogEpisode],
        now_ms: i64,
    ) -> Result<CatalogSeries, CoreError> {
        let s = series.clone();
        let sn = seasons.to_vec();
        let ep = episodes.to_vec();
        self.store
            .tx(move |tx| insert_series_bridge_tx(tx, &s, &sn, &ep, now_ms))
            .await
    }

    async fn save_series(
        &self,
        series: &CatalogSeries,
        now_ms: i64,
    ) -> Result<Option<CatalogSeries>, CoreError> {
        let s = series.clone();
        self.store
            .tx(move |tx| save_series_bridge_tx(tx, &s, now_ms))
            .await
    }

    async fn sync_series_episodes(
        &self,
        series_id: i64,
        seasons: &[CatalogSeason],
        episodes: &[CatalogEpisode],
        now_ms: i64,
    ) -> Result<Vec<CatalogEpisode>, CoreError> {
        let sn = seasons.to_vec();
        let ep = episodes.to_vec();
        self.store
            .tx(move |tx| {
                ensure_series_exists(tx, series_id)?;
                sync_seasons_and_episodes_tx(tx, series_id, &sn, &ep, now_ms)?;
                query_episodes_for_series(tx, series_id)
            })
            .await
    }

    async fn list_seasons(&self, series_id: i64) -> Result<Vec<CatalogSeason>, CoreError> {
        Ok(self
            .seasons_for_series(series_id)
            .await?
            .into_iter()
            .map(to_catalog_season)
            .collect())
    }

    async fn list_episodes(&self, series_id: i64) -> Result<Vec<CatalogEpisode>, CoreError> {
        Ok(self
            .episodes_for_series(series_id)
            .await?
            .into_iter()
            .map(to_catalog_episode)
            .collect())
    }

    async fn set_season_monitored(
        &self,
        series_id: i64,
        season: u32,
        monitored: bool,
        now_ms: i64,
    ) -> Result<usize, CoreError> {
        self.store
            .tx(move |tx| {
                ensure_series_exists(tx, series_id)?;
                tx.execute(
                    "INSERT INTO library_seasons (series_id, season_number, monitored, poster, overview)
                     VALUES (?1, ?2, ?3, NULL, NULL)
                     ON CONFLICT (series_id, season_number) DO UPDATE SET monitored = excluded.monitored",
                    params![series_id, i64::from(season), i64::from(monitored)],
                )?;
                let changed = tx.execute(
                    "UPDATE library_episodes SET monitored = ?3, updated_at = ?4
                     WHERE series_id = ?1 AND season_number = ?2",
                    params![series_id, i64::from(season), i64::from(monitored), now_ms],
                )?;
                Ok(changed.max(1))
            })
            .await
    }

    async fn set_episodes_monitored(
        &self,
        series_id: i64,
        episodes: &[(u32, u32)],
        monitored: bool,
        now_ms: i64,
    ) -> Result<usize, CoreError> {
        let pairs = episodes.to_vec();
        self.store
            .tx(move |tx| {
                ensure_series_exists(tx, series_id)?;
                let mut changed = 0usize;
                for (season, ep) in pairs {
                    changed += tx.execute(
                        "UPDATE library_episodes SET monitored = ?4, updated_at = ?5
                         WHERE series_id = ?1 AND season_number = ?2 AND episode_number = ?3",
                        params![
                            series_id,
                            i64::from(season),
                            i64::from(ep),
                            i64::from(monitored),
                            now_ms
                        ],
                    )?;
                }
                Ok(changed)
            })
            .await
    }

    async fn delete_series(
        &self,
        id: i64,
    ) -> Result<Option<(CatalogSeries, Vec<CatalogFile>)>, CoreError> {
        self.store
            .tx(move |tx| {
                let Some(series) = fetch_series_by_id(tx, id)? else {
                    return Ok(None);
                };
                let files = query_files_where(tx, "WHERE series_id = ?1 ORDER BY id ASC", [id])?;
                tx.execute("DELETE FROM library_series WHERE id = ?1", [id])?;
                Ok(Some((to_catalog_series(series), files)))
            })
            .await
    }

    async fn list_files_for_movie(&self, movie_id: i64) -> Result<Vec<CatalogFile>, CoreError> {
        Ok(self
            .files_for_movie(movie_id)
            .await?
            .into_iter()
            .map(to_catalog_file)
            .collect())
    }

    async fn list_files_for_series(&self, series_id: i64) -> Result<Vec<CatalogFile>, CoreError> {
        Ok(self
            .files_for_series(series_id)
            .await?
            .into_iter()
            .map(to_catalog_file)
            .collect())
    }

    async fn get_file(&self, file_id: i64) -> Result<Option<CatalogFile>, CoreError> {
        Ok(self.file_by_id(file_id).await?.map(to_catalog_file))
    }

    async fn find_files_by_acquisition(
        &self,
        acquisition_id: &str,
    ) -> Result<Vec<CatalogFile>, CoreError> {
        let acq = acquisition_id.to_owned();
        self.store
            .run(move |conn| {
                query_files_where(conn, "WHERE acquisition_id = ?1 ORDER BY id ASC", [acq])
            })
            .await
    }

    async fn register_movie_file(
        &self,
        movie_id: i64,
        file: &CatalogFile,
        cutoff_met: bool,
        now_ms: i64,
    ) -> Result<FileSwapOutcome, CoreError> {
        let f = file.clone();
        self.store
            .tx(move |tx| register_movie_file_bridge_tx(tx, movie_id, &f, cutoff_met, now_ms))
            .await
    }

    async fn register_episode_file(
        &self,
        series_id: i64,
        episodes: &[(u32, u32)],
        file: &CatalogFile,
        cutoff_met: bool,
        now_ms: i64,
    ) -> Result<FileSwapOutcome, CoreError> {
        let f = file.clone();
        let eps = episodes.to_vec();
        self.store
            .tx(move |tx| {
                register_episode_file_bridge_tx(tx, series_id, &eps, &f, cutoff_met, now_ms)
            })
            .await
    }

    async fn update_file_path(
        &self,
        file_id: i64,
        relative_path: &str,
        absolute_path: &str,
    ) -> Result<Option<CatalogFile>, CoreError> {
        let rel = relative_path.to_owned();
        let abs = absolute_path.to_owned();
        self.store
            .tx(move |tx| {
                let changed = tx.execute(
                    "UPDATE library_files SET relative_path = ?2, absolute_path = ?3 WHERE id = ?1",
                    params![file_id, rel, abs],
                )?;
                if changed == 0 {
                    return Ok(None);
                }
                Ok(fetch_file_by_id(tx, file_id)?.map(to_catalog_file))
            })
            .await
    }

    async fn set_file_cutoff_met(
        &self,
        file_id: i64,
        cutoff_met: bool,
        now_ms: i64,
    ) -> Result<(), CoreError> {
        self.store
            .tx(move |tx| {
                tx.execute(
                    "UPDATE library_episodes SET cutoff_met = ?2, updated_at = ?3 WHERE file_id = ?1",
                    params![file_id, i64::from(cutoff_met), now_ms],
                )?;
                tx.execute(
                    "UPDATE library_movies SET cutoff_met = ?2, updated_at = ?3
                     WHERE id IN (SELECT movie_id FROM library_files WHERE id = ?1 AND movie_id IS NOT NULL)",
                    params![file_id, i64::from(cutoff_met), now_ms],
                )?;
                Ok(())
            })
            .await
    }

    async fn delete_file(
        &self,
        file_id: i64,
        now_ms: i64,
    ) -> Result<Option<CatalogFile>, CoreError> {
        self.store
            .tx(move |tx| delete_file_bridge_tx(tx, file_id, now_ms))
            .await
    }

    async fn list_wanted_jobs(
        &self,
        kind: Option<LibraryKind>,
    ) -> Result<Vec<WantedJob>, CoreError> {
        self.store
            .run(move |conn| {
                let clause = match kind {
                    None => "",
                    Some(LibraryKind::Radarr) => "WHERE kind = 'movie'",
                    Some(LibraryKind::Sonarr) => "WHERE kind IN ('season', 'episode')",
                };
                let sql = format!(
                    "SELECT {WANTED_COLUMNS} FROM wanted_jobs {clause} ORDER BY next_search_at ASC, id ASC"
                );
                let mut stmt = conn.prepare(&sql)?;
                let mut rows = stmt.query([])?;
                let mut out = Vec::new();
                while let Some(row) = rows.next()? {
                    out.push(to_wanted_job(read_wanted_job(row)?));
                }
                Ok(out)
            })
            .await
    }

    async fn get_wanted_job(&self, id: i64) -> Result<Option<WantedJob>, CoreError> {
        Ok(self.wanted_job_by_id(id).await?.map(to_wanted_job))
    }

    async fn upsert_wanted_job(
        &self,
        job: &WantedJob,
        now_ms: i64,
    ) -> Result<WantedJob, CoreError> {
        let j = job.clone();
        self.store
            .tx(move |tx| upsert_wanted_bridge_tx(tx, &j, now_ms))
            .await
    }

    async fn remove_wanted_job_by_key(&self, target_key: &str) -> Result<bool, CoreError> {
        let key = target_key.to_owned();
        self.store
            .run(move |conn| {
                let changed =
                    conn.execute("DELETE FROM wanted_jobs WHERE target_key = ?1", [key])?;
                Ok(changed > 0)
            })
            .await
    }

    async fn promote_due_air_date_gates(&self, now_ms: i64) -> Result<usize, CoreError> {
        self.promote_due_gates(Timestamp(now_ms)).await
    }

    async fn list_history(
        &self,
        kind: LibraryKind,
        limit: usize,
    ) -> Result<Vec<CatalogHistoryEntry>, CoreError> {
        let lim = u32::try_from(limit).unwrap_or(u32::MAX);
        let rows = self
            .list_release_history(Some(store_kind(kind)), lim)
            .await?;
        Ok(rows.into_iter().map(to_catalog_history).collect())
    }

    async fn get_history_entry(&self, id: i64) -> Result<Option<CatalogHistoryEntry>, CoreError> {
        Ok(self
            .release_history_by_id(id)
            .await?
            .map(to_catalog_history))
    }

    async fn append_history(
        &self,
        entry: &CatalogHistoryEntry,
        now_ms: i64,
    ) -> Result<CatalogHistoryEntry, CoreError> {
        let e = entry.clone();
        self.store
            .tx(move |tx| append_history_bridge_tx(tx, &e, now_ms))
            .await
    }

    async fn list_blocklist(
        &self,
        kind: LibraryKind,
    ) -> Result<Vec<CatalogBlocklistEntry>, CoreError> {
        let rows = SqliteEmbeddedLibraryRepo::list_blocklist(self, Some(store_kind(kind))).await?;
        Ok(rows.into_iter().map(to_catalog_blocklist).collect())
    }

    async fn add_blocklist(
        &self,
        entry: &CatalogBlocklistEntry,
        now_ms: i64,
    ) -> Result<CatalogBlocklistEntry, CoreError> {
        let e = entry.clone();
        self.store
            .tx(move |tx| add_blocklist_bridge_tx(tx, &e, now_ms))
            .await
    }

    async fn remove_blocklist(&self, kind: LibraryKind, id: i64) -> Result<bool, CoreError> {
        let sk = store_kind(kind);
        self.store
            .run(move |conn| {
                let changed = conn.execute(
                    "DELETE FROM blocklist WHERE id = ?1 AND kind = ?2",
                    params![id, sk.as_str()],
                )?;
                Ok(changed > 0)
            })
            .await
    }

    async fn clear_blocklist(&self, kind: LibraryKind) -> Result<usize, CoreError> {
        SqliteEmbeddedLibraryRepo::clear_blocklist(self, Some(store_kind(kind))).await
    }

    async fn is_blocklisted(
        &self,
        dedupe_key: Option<&str>,
        info_hash: Option<&str>,
        now_ms: i64,
    ) -> Result<bool, CoreError> {
        self.is_blocked(dedupe_key, info_hash, Timestamp(now_ms))
            .await
    }
}

fn save_quality_profile_bridge_tx(
    tx: &Connection,
    p: &CatalogQualityProfile,
    now_ms: i64,
) -> Result<CatalogQualityProfile, DbError> {
    let name = p.name.trim();
    if name.is_empty() {
        return Err(CoreError::invalid("Quality profile name must not be empty.").into());
    }
    let dup: Option<i64> = tx
        .query_row(
            "SELECT id FROM quality_profiles WHERE id != ?1 AND name = ?2 COLLATE NOCASE",
            params![p.id, name],
            |r| r.get(0),
        )
        .optional()?;
    if dup.is_some() {
        return Err(CoreError::invalid(format!(
            "A quality profile named '{name}' already exists."
        ))
        .into());
    }
    let pk = to_profile_kind(p.kind);
    let items_json = encode_string_list(&p.items)?;
    let existing = if p.id > 0 {
        fetch_quality_profile(tx, p.id)?
    } else {
        None
    };
    let rules = if p.rules_json.trim().is_empty() {
        existing
            .as_ref()
            .map_or_else(|| "{}".to_owned(), |e| e.rules_json.clone())
    } else {
        validate_json_text(&p.rules_json, "quality_profiles.rules_json")?;
        p.rules_json.clone()
    };
    if p.is_default {
        tx.execute(
            "UPDATE quality_profiles SET is_default = 0 WHERE kind = ?1",
            [pk.as_str()],
        )?;
    }
    let id = if let Some(found) = existing {
        tx.execute(
            "UPDATE quality_profiles
             SET kind = ?2, name = ?3, cutoff_quality = ?4, upgrade_allowed = ?5,
                 items_json = ?6, rules_json = ?7, is_default = ?8, updated_at = ?9
             WHERE id = ?1",
            params![
                found.id,
                pk.as_str(),
                name,
                p.cutoff_quality,
                i64::from(p.upgrade_allowed),
                items_json,
                rules,
                i64::from(p.is_default),
                now_ms
            ],
        )?;
        found.id
    } else {
        tx.execute(
            "INSERT INTO quality_profiles
                 (kind, name, cutoff_quality, upgrade_allowed, items_json, rules_json,
                  is_default, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?8)",
            params![
                pk.as_str(),
                name,
                p.cutoff_quality,
                i64::from(p.upgrade_allowed),
                items_json,
                rules,
                i64::from(p.is_default),
                now_ms
            ],
        )?;
        tx.last_insert_rowid()
    };
    let saved = fetch_quality_profile(tx, id)?
        .ok_or_else(|| CoreError::permanent("saved quality profile missing"))?;
    Ok(to_catalog_quality_profile(saved))
}

fn save_delay_profile_bridge_tx(
    tx: &Connection,
    p: &CatalogDelayProfile,
    now_ms: i64,
) -> Result<CatalogDelayProfile, DbError> {
    let name = p.name.trim();
    if name.is_empty() {
        return Err(CoreError::invalid("Delay profile name must not be empty.").into());
    }
    let delay = i64::try_from(p.delay_seconds)
        .map_err(|_| CoreError::invalid("delay_seconds out of range"))?;
    let dup: Option<i64> = tx
        .query_row(
            "SELECT id FROM delay_profiles WHERE id != ?1 AND name = ?2 COLLATE NOCASE",
            params![p.id, name],
            |r| r.get(0),
        )
        .optional()?;
    if dup.is_some() {
        return Err(CoreError::invalid(format!("Delay profile '{name}' already exists.")).into());
    }
    let existing = if p.id > 0 {
        fetch_delay_profile(tx, p.id)?
    } else {
        None
    };
    let id = if let Some(found) = existing {
        tx.execute(
            "UPDATE delay_profiles
             SET name = ?2, preferred_protocol = ?3, delay_seconds = ?4, updated_at = ?5
             WHERE id = ?1",
            params![found.id, name, p.preferred_protocol.trim(), delay, now_ms],
        )?;
        found.id
    } else {
        tx.execute(
            "INSERT INTO delay_profiles
                 (name, preferred_protocol, delay_seconds, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?4)",
            params![name, p.preferred_protocol.trim(), delay, now_ms],
        )?;
        tx.last_insert_rowid()
    };
    let saved = fetch_delay_profile(tx, id)?
        .ok_or_else(|| CoreError::permanent("saved delay profile missing"))?;
    Ok(to_catalog_delay_profile(saved))
}

fn update_collection_bridge_tx(
    tx: &Connection,
    c: &CatalogCollection,
    now_ms: i64,
) -> Result<Option<CatalogCollection>, DbError> {
    let changed = tx.execute(
        "UPDATE library_collections
         SET tmdb_id = ?2, title = ?3, monitored = ?4, root_folder_id = ?5,
             quality_profile_id = ?6, updated_at = ?7
         WHERE id = ?1",
        params![
            c.id,
            i64::from(c.tmdb_id),
            c.title,
            i64::from(c.monitored),
            c.root_folder_id,
            c.quality_profile_id,
            now_ms
        ],
    )?;
    if changed == 0 {
        return Ok(None);
    }
    if !c.movie_ids.is_empty() {
        tx.execute(
            "UPDATE library_movies SET collection_id = NULL WHERE collection_id = ?1",
            [c.id],
        )?;
        for mid in &c.movie_ids {
            tx.execute(
                "UPDATE library_movies SET collection_id = ?2 WHERE id = ?1",
                params![mid, c.id],
            )?;
        }
    }
    Ok(fetch_collection(tx, c.id)?.map(to_catalog_collection))
}

fn save_movie_bridge_tx(
    tx: &Connection,
    m: &CatalogMovie,
    now_ms: i64,
) -> Result<CatalogMovie, DbError> {
    let folded = fold_or_keep(&m.title_folded, &m.title);
    let aliases = encode_string_list(&m.aliases)?;
    let genres = encode_string_list(&m.genres)?;
    let tags = encode_string_list(&m.tags)?;
    let status = normalize_movie_status_str(&m.status);
    let min_avail = normalize_movie_status_str(&m.minimum_availability);
    let id = if m.id > 0 {
        let changed = tx.execute(
            "UPDATE library_movies
             SET imdb_id = ?2, title = ?3, title_folded = ?4, original_title = ?5,
                 aliases_json = ?6, year = ?7, runtime_minutes = ?8, status = ?9,
                 minimum_availability = ?10, release_date_ms = ?11, digital_date_ms = ?12,
                 physical_date_ms = ?13, overview = ?14, poster = ?15, backdrop = ?16,
                 genres_json = ?17, rating = ?18, collection_id = ?19, root_folder_id = ?20,
                 folder_path = ?21, quality_profile_id = ?22, delay_profile_id = ?23,
                 tags_json = ?24, monitored = ?25, cutoff_met = ?26, refreshed_at = ?27,
                 updated_at = ?28
             WHERE id = ?1",
            params![
                m.id,
                m.imdb_id,
                m.title,
                folded,
                m.original_title,
                aliases,
                m.year.map(i64::from),
                m.runtime_minutes.map(i64::from),
                status,
                min_avail,
                m.release_date_ms,
                m.digital_date_ms,
                m.physical_date_ms,
                m.overview,
                m.poster,
                m.backdrop,
                genres,
                m.rating.map(f64::from),
                m.collection_id,
                m.root_folder_id,
                m.folder_path,
                m.quality_profile_id,
                m.delay_profile_id,
                tags,
                i64::from(m.monitored),
                i64::from(m.cutoff_met),
                m.refreshed_at,
                now_ms
            ],
        )?;
        if changed == 0 {
            return Err(CoreError::not_found("Movie not found.").into());
        }
        m.id
    } else {
        insert_new_movie_row(
            tx, m, &folded, &aliases, &genres, &tags, status, min_avail, now_ms,
        )?
    };
    let saved =
        fetch_movie_by_id(tx, id)?.ok_or_else(|| CoreError::permanent("saved movie missing"))?;
    Ok(to_catalog_movie(saved))
}

#[allow(clippy::too_many_arguments)]
fn insert_new_movie_row(
    tx: &Connection,
    m: &CatalogMovie,
    folded: &str,
    aliases: &str,
    genres: &str,
    tags: &str,
    status: &str,
    min_avail: &str,
    now_ms: i64,
) -> Result<i64, DbError> {
    let dup: Option<i64> = tx
        .query_row(
            "SELECT id FROM library_movies WHERE tmdb_id = ?1",
            [i64::from(m.tmdb_id)],
            |r| r.get(0),
        )
        .optional()?;
    if dup.is_some() {
        return Err(CoreError::invalid(format!(
            "Movie with TMDB id {} is already in the library.",
            m.tmdb_id
        ))
        .into());
    }
    tx.execute(
        "INSERT INTO library_movies (
             tmdb_id, imdb_id, title, title_folded, original_title, aliases_json,
             year, runtime_minutes, status, minimum_availability, release_date_ms,
             digital_date_ms, physical_date_ms, overview, poster, backdrop,
             genres_json, rating, collection_id, root_folder_id, folder_path,
             quality_profile_id, delay_profile_id, tags_json, monitored,
             has_file, cutoff_met, size_on_disk, refreshed_at, created_at, updated_at
         ) VALUES (
             ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16,
             ?17, ?18, ?19, ?20, ?21, ?22, ?23, ?24, ?25, 0, 0, 0, ?26, ?26, ?26
         )",
        params![
            i64::from(m.tmdb_id),
            m.imdb_id,
            m.title,
            folded,
            m.original_title,
            aliases,
            m.year.map(i64::from),
            m.runtime_minutes.map(i64::from),
            status,
            min_avail,
            m.release_date_ms,
            m.digital_date_ms,
            m.physical_date_ms,
            m.overview,
            m.poster,
            m.backdrop,
            genres,
            m.rating.map(f64::from),
            m.collection_id,
            m.root_folder_id,
            m.folder_path,
            m.quality_profile_id,
            m.delay_profile_id,
            tags,
            i64::from(m.monitored),
            now_ms
        ],
    )?;
    Ok(tx.last_insert_rowid())
}

fn insert_series_bridge_tx(
    tx: &Connection,
    s: &CatalogSeries,
    seasons: &[CatalogSeason],
    episodes: &[CatalogEpisode],
    now_ms: i64,
) -> Result<CatalogSeries, DbError> {
    let dup: Option<i64> = tx
        .query_row(
            "SELECT id FROM library_series WHERE tvdb_id = ?1",
            [i64::from(s.tvdb_id)],
            |r| r.get(0),
        )
        .optional()?;
    if dup.is_some() {
        return Err(CoreError::invalid(format!(
            "Series with TVDB id {} is already in the library.",
            s.tvdb_id
        ))
        .into());
    }
    let folded = fold_or_keep(&s.title_folded, &s.title);
    let aliases = encode_string_list(&s.aliases)?;
    let genres = encode_string_list(&s.genres)?;
    let tags = encode_string_list(&s.tags)?;
    let stype = normalize_series_type_str(&s.series_type);
    let status = normalize_series_status_str(&s.status);
    tx.execute(
        "INSERT INTO library_series (
             tvdb_id, tmdb_id, imdb_id, title, title_folded, original_title,
             aliases_json, year, series_type, status, network, runtime_minutes,
             overview, poster, backdrop, genres_json, rating, root_folder_id,
             folder_path, season_folder, quality_profile_id, delay_profile_id,
             tags_json, monitored, next_air_date_ms, refreshed_at, created_at, updated_at
         ) VALUES (
             ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16,
             ?17, ?18, ?19, ?20, ?21, ?22, ?23, ?24, ?25, ?26, ?26, ?26
         )",
        params![
            i64::from(s.tvdb_id),
            s.tmdb_id.map(i64::from),
            s.imdb_id,
            s.title,
            folded,
            s.original_title,
            aliases,
            s.year.map(i64::from),
            stype,
            status,
            s.network,
            s.runtime_minutes.map(i64::from),
            s.overview,
            s.poster,
            s.backdrop,
            genres,
            s.rating.map(f64::from),
            s.root_folder_id,
            s.folder_path,
            i64::from(s.season_folder),
            s.quality_profile_id,
            s.delay_profile_id,
            tags,
            i64::from(s.monitored),
            s.next_air_date_ms,
            now_ms
        ],
    )?;
    let series_id = tx.last_insert_rowid();
    sync_seasons_and_episodes_tx(tx, series_id, seasons, episodes, now_ms)?;
    let saved = fetch_series_by_id(tx, series_id)?
        .ok_or_else(|| CoreError::permanent("inserted series missing"))?;
    Ok(to_catalog_series(saved))
}

fn save_series_bridge_tx(
    tx: &Connection,
    s: &CatalogSeries,
    now_ms: i64,
) -> Result<Option<CatalogSeries>, DbError> {
    let folded = fold_or_keep(&s.title_folded, &s.title);
    let aliases = encode_string_list(&s.aliases)?;
    let genres = encode_string_list(&s.genres)?;
    let tags = encode_string_list(&s.tags)?;
    let stype = normalize_series_type_str(&s.series_type);
    let status = normalize_series_status_str(&s.status);
    let changed = tx.execute(
        "UPDATE library_series
         SET tmdb_id = ?2, imdb_id = ?3, title = ?4, title_folded = ?5,
             original_title = ?6, aliases_json = ?7, year = ?8, series_type = ?9,
             status = ?10, network = ?11, runtime_minutes = ?12, overview = ?13,
             poster = ?14, backdrop = ?15, genres_json = ?16, rating = ?17,
             root_folder_id = ?18, folder_path = ?19, season_folder = ?20,
             quality_profile_id = ?21, delay_profile_id = ?22, tags_json = ?23,
             monitored = ?24, next_air_date_ms = ?25, refreshed_at = ?26, updated_at = ?27
         WHERE id = ?1",
        params![
            s.id,
            s.tmdb_id.map(i64::from),
            s.imdb_id,
            s.title,
            folded,
            s.original_title,
            aliases,
            s.year.map(i64::from),
            stype,
            status,
            s.network,
            s.runtime_minutes.map(i64::from),
            s.overview,
            s.poster,
            s.backdrop,
            genres,
            s.rating.map(f64::from),
            s.root_folder_id,
            s.folder_path,
            i64::from(s.season_folder),
            s.quality_profile_id,
            s.delay_profile_id,
            tags,
            i64::from(s.monitored),
            s.next_air_date_ms,
            s.refreshed_at,
            now_ms
        ],
    )?;
    if changed == 0 {
        return Ok(None);
    }
    Ok(fetch_series_by_id(tx, s.id)?.map(to_catalog_series))
}

fn ensure_series_exists(tx: &Connection, series_id: i64) -> Result<bool, DbError> {
    let mon: Option<i64> = tx
        .query_row(
            "SELECT monitored FROM library_series WHERE id = ?1",
            [series_id],
            |r| r.get(0),
        )
        .optional()?;
    match mon {
        Some(v) => Ok(v != 0),
        None => Err(CoreError::not_found("Series not found.").into()),
    }
}

fn sync_seasons_and_episodes_tx(
    tx: &Connection,
    series_id: i64,
    seasons: &[CatalogSeason],
    episodes: &[CatalogEpisode],
    now_ms: i64,
) -> Result<(), DbError> {
    for sn in seasons {
        tx.execute(
            "INSERT INTO library_seasons (series_id, season_number, monitored, poster, overview)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT (series_id, season_number) DO UPDATE SET
                 poster = COALESCE(excluded.poster, library_seasons.poster),
                 overview = COALESCE(excluded.overview, library_seasons.overview)",
            params![
                series_id,
                i64::from(sn.season_number),
                i64::from(sn.monitored),
                sn.poster,
                sn.overview
            ],
        )?;
    }
    for ep in episodes {
        tx.execute(
            "INSERT OR IGNORE INTO library_seasons (series_id, season_number, monitored, poster, overview)
             VALUES (?1, ?2, ?3, NULL, NULL)",
            params![series_id, i64::from(ep.season_number), i64::from(ep.monitored)],
        )?;
        tx.execute(
            "INSERT INTO library_episodes (
                 series_id, season_number, episode_number, absolute_number, title,
                 overview, air_date_ms, air_date_utc, monitored, has_file, cutoff_met,
                 file_id, updated_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)
             ON CONFLICT (series_id, season_number, episode_number) DO UPDATE SET
                 absolute_number = COALESCE(excluded.absolute_number, library_episodes.absolute_number),
                 title = CASE WHEN excluded.title != '' THEN excluded.title ELSE library_episodes.title END,
                 overview = COALESCE(excluded.overview, library_episodes.overview),
                 air_date_ms = COALESCE(excluded.air_date_ms, library_episodes.air_date_ms),
                 air_date_utc = COALESCE(excluded.air_date_utc, library_episodes.air_date_utc),
                 updated_at = excluded.updated_at",
            params![
                series_id,
                i64::from(ep.season_number),
                i64::from(ep.episode_number),
                ep.absolute_number.map(i64::from),
                ep.title,
                ep.overview,
                ep.air_date_ms,
                ep.air_date_utc,
                i64::from(ep.monitored),
                i64::from(ep.has_file),
                i64::from(ep.cutoff_met),
                ep.file_id,
                now_ms
            ],
        )?;
    }
    Ok(())
}

fn query_episodes_for_series(
    conn: &Connection,
    series_id: i64,
) -> Result<Vec<CatalogEpisode>, DbError> {
    let sql = format!(
        "{EPISODE_SELECT} WHERE ep.series_id = ?1
         ORDER BY ep.season_number ASC, ep.episode_number ASC"
    );
    let mut stmt = conn.prepare(&sql)?;
    let mut rows = stmt.query([series_id])?;
    let mut out = Vec::new();
    while let Some(row) = rows.next()? {
        out.push(to_catalog_episode(read_episode(row)?));
    }
    Ok(out)
}

fn query_files_where<P: rusqlite::Params>(
    conn: &Connection,
    where_and_order: &str,
    params_arg: P,
) -> Result<Vec<CatalogFile>, DbError> {
    let sql = format!("SELECT {FILE_COLUMNS} FROM library_files {where_and_order}");
    let mut stmt = conn.prepare(&sql)?;
    let mut rows = stmt.query(params_arg)?;
    let mut out = Vec::new();
    while let Some(row) = rows.next()? {
        out.push(to_catalog_file(read_library_file(row)?));
    }
    Ok(out)
}

fn register_movie_file_bridge_tx(
    tx: &Connection,
    movie_id: i64,
    file: &CatalogFile,
    cutoff_met: bool,
    now_ms: i64,
) -> Result<FileSwapOutcome, DbError> {
    if fetch_movie_by_id(tx, movie_id)?.is_none() {
        return Err(CoreError::not_found("Movie not found.").into());
    }
    let replaced = query_files_where(tx, "WHERE movie_id = ?1 ORDER BY id ASC", [movie_id])?;
    let was_upgrade = !replaced.is_empty();
    tx.execute(
        "DELETE FROM library_files WHERE movie_id = ?1 OR absolute_path = ?2",
        params![movie_id, file.absolute_path],
    )?;
    let new_id = insert_catalog_file_row(tx, "movie", Some(movie_id), None, file, now_ms)?;
    sync_embedded_subtitles_tx(tx, new_id, &file.probed_json, now_ms)?;
    tx.execute(
        "UPDATE library_movies
         SET has_file = 1, cutoff_met = ?2, size_on_disk = ?3, updated_at = ?4
         WHERE id = ?1",
        params![movie_id, i64::from(cutoff_met), file.size_bytes, now_ms],
    )?;
    let stored = fetch_file_by_id(tx, new_id)?
        .map(to_catalog_file)
        .ok_or_else(|| CoreError::permanent("registered movie file missing"))?;
    Ok(FileSwapOutcome {
        stored,
        replaced,
        was_upgrade,
    })
}

fn register_episode_file_bridge_tx(
    tx: &Connection,
    series_id: i64,
    episodes: &[(u32, u32)],
    file: &CatalogFile,
    cutoff_met: bool,
    now_ms: i64,
) -> Result<FileSwapOutcome, DbError> {
    let default_monitored = ensure_series_exists(tx, series_id)?;
    if episodes.is_empty() {
        return Err(CoreError::invalid("Episode file must cover at least one episode.").into());
    }
    ensure_sqlite_episodes_exist(tx, series_id, episodes, default_monitored, now_ms)?;
    let (displaced_ids, mut was_upgrade) =
        collect_displaced_episode_files(tx, series_id, episodes)?;
    let mut prior_snapshots = Vec::new();
    for &fid in &displaced_ids {
        if let Some(f) = fetch_file_by_id(tx, fid)?.map(to_catalog_file) {
            prior_snapshots.push(f);
        }
    }
    tx.execute(
        "DELETE FROM library_files WHERE absolute_path = ?1",
        [&file.absolute_path],
    )?;
    let new_id = insert_catalog_file_row(tx, "episode", None, Some(series_id), file, now_ms)?;
    sync_embedded_subtitles_tx(tx, new_id, &file.probed_json, now_ms)?;
    for &(season, ep) in episodes {
        tx.execute(
            "UPDATE library_episodes
             SET has_file = 1, cutoff_met = ?4, file_id = ?5, updated_at = ?6
             WHERE series_id = ?1 AND season_number = ?2 AND episode_number = ?3",
            params![
                series_id,
                i64::from(season),
                i64::from(ep),
                i64::from(cutoff_met),
                new_id,
                now_ms
            ],
        )?;
    }
    let replaced = purge_unreferenced_episode_files(tx, prior_snapshots, new_id)?;
    if !replaced.is_empty() {
        was_upgrade = true;
    }
    tx.execute(
        "UPDATE library_series SET updated_at = ?2 WHERE id = ?1",
        params![series_id, now_ms],
    )?;
    let stored = fetch_file_by_id(tx, new_id)?
        .map(to_catalog_file)
        .ok_or_else(|| CoreError::permanent("registered episode file missing"))?;
    Ok(FileSwapOutcome {
        stored,
        replaced,
        was_upgrade,
    })
}

fn ensure_sqlite_episodes_exist(
    tx: &Connection,
    series_id: i64,
    episodes: &[(u32, u32)],
    monitored: bool,
    now_ms: i64,
) -> Result<(), DbError> {
    for &(season, ep) in episodes {
        tx.execute(
            "INSERT OR IGNORE INTO library_seasons (series_id, season_number, monitored, poster, overview)
             VALUES (?1, ?2, ?3, NULL, NULL)",
            params![series_id, i64::from(season), i64::from(monitored)],
        )?;
        tx.execute(
            "INSERT OR IGNORE INTO library_episodes (
                 series_id, season_number, episode_number, absolute_number, title,
                 overview, air_date_ms, air_date_utc, monitored, has_file, cutoff_met,
                 file_id, updated_at
             ) VALUES (?1, ?2, ?3, NULL, ?4, NULL, NULL, NULL, ?5, 0, 0, NULL, ?6)",
            params![
                series_id,
                i64::from(season),
                i64::from(ep),
                format!("Episode {ep}"),
                i64::from(monitored),
                now_ms
            ],
        )?;
    }
    Ok(())
}

fn collect_displaced_episode_files(
    tx: &Connection,
    series_id: i64,
    episodes: &[(u32, u32)],
) -> Result<(Vec<i64>, bool), DbError> {
    let mut ids = Vec::new();
    let mut seen = HashSet::new();
    let mut was_upgrade = false;
    for &(season, ep) in episodes {
        let row_opt: Option<(i64, Option<i64>)> = tx
            .query_row(
                "SELECT has_file, file_id FROM library_episodes
                 WHERE series_id = ?1 AND season_number = ?2 AND episode_number = ?3",
                params![series_id, i64::from(season), i64::from(ep)],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        if let Some((has_f, fid_opt)) = row_opt {
            if has_f != 0 {
                was_upgrade = true;
            }
            if let Some(fid) = fid_opt {
                was_upgrade = true;
                if seen.insert(fid) {
                    ids.push(fid);
                }
            }
        }
    }
    Ok((ids, was_upgrade))
}

fn purge_unreferenced_episode_files(
    tx: &Connection,
    prior_snapshots: Vec<CatalogFile>,
    new_id: i64,
) -> Result<Vec<CatalogFile>, DbError> {
    let mut replaced = Vec::new();
    for old in prior_snapshots {
        if old.id == new_id {
            continue;
        }
        let refs: i64 = tx.query_row(
            "SELECT COUNT(*) FROM library_episodes WHERE file_id = ?1",
            [old.id],
            |r| r.get(0),
        )?;
        if refs == 0 {
            tx.execute("DELETE FROM library_files WHERE id = ?1", [old.id])?;
            replaced.push(old);
        }
    }
    Ok(replaced)
}

fn insert_catalog_file_row(
    tx: &Connection,
    kind_str: &str,
    movie_id: Option<i64>,
    series_id: Option<i64>,
    file: &CatalogFile,
    now_ms: i64,
) -> Result<i64, DbError> {
    let probed = if file.probed_json.trim().is_empty() {
        "{}"
    } else {
        validate_json_text(&file.probed_json, "library_files.probed_json")?;
        file.probed_json.as_str()
    };
    let placed = if file.placed_kind.trim().is_empty() {
        "hardlink"
    } else {
        file.placed_kind.as_str()
    };
    let hdr_json = encode_string_list(&file.hdr_flags)?;
    let lang_json = encode_string_list(&file.languages)?;
    tx.execute(
        "INSERT INTO library_files (
             kind, movie_id, series_id, relative_path, absolute_path, size_bytes,
             quality_name, quality_score, custom_format_score, resolution, source,
             video_codec, audio_codec, hdr_flags, languages_json, probed_json,
             release_group, original_release, acquisition_id, placed_kind, imported_at
         ) VALUES (
             ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15,
             ?16, ?17, ?18, ?19, ?20, ?21
         )",
        params![
            kind_str,
            movie_id,
            series_id,
            file.relative_path,
            file.absolute_path,
            file.size_bytes.max(0),
            file.quality_name,
            i64::from(file.quality_score),
            i64::from(file.custom_format_score),
            file.resolution,
            file.source,
            file.video_codec,
            file.audio_codec,
            hdr_json,
            lang_json,
            probed,
            file.release_group,
            file.original_release,
            file.acquisition_id,
            placed,
            now_ms
        ],
    )?;
    Ok(tx.last_insert_rowid())
}

fn delete_file_bridge_tx(
    tx: &Connection,
    file_id: i64,
    now_ms: i64,
) -> Result<Option<CatalogFile>, DbError> {
    let Some(record) = fetch_file_by_id(tx, file_id)? else {
        return Ok(None);
    };
    tx.execute(
        "UPDATE library_episodes
         SET has_file = 0, cutoff_met = 0, file_id = NULL, updated_at = ?2
         WHERE file_id = ?1",
        params![file_id, now_ms],
    )?;
    tx.execute("DELETE FROM library_files WHERE id = ?1", [file_id])?;
    if let Some(movie_id) = record.movie_id {
        let rem: i64 = tx.query_row(
            "SELECT COALESCE(SUM(size_bytes), 0) FROM library_files WHERE movie_id = ?1",
            [movie_id],
            |r| r.get(0),
        )?;
        let has_rem = i64::from(rem > 0);
        tx.execute(
            "UPDATE library_movies
             SET has_file = ?2,
                 cutoff_met = CASE WHEN ?2 = 0 THEN 0 ELSE cutoff_met END,
                 size_on_disk = ?3,
                 updated_at = ?4
             WHERE id = ?1",
            params![movie_id, has_rem, rem, now_ms],
        )?;
    }
    if let Some(series_id) = record.series_id {
        tx.execute(
            "UPDATE library_series SET updated_at = ?2 WHERE id = ?1",
            params![series_id, now_ms],
        )?;
    }
    Ok(Some(to_catalog_file(record)))
}

fn upsert_wanted_bridge_tx(
    tx: &Connection,
    j: &WantedJob,
    now_ms: i64,
) -> Result<WantedJob, DbError> {
    if let Some(raw) = j.held_candidate_json.as_deref() {
        validate_json_text(raw, "wanted_jobs.held_candidate_json")?;
    }
    tx.execute(
        "INSERT INTO wanted_jobs (
             target_key, kind, movie_id, series_id, season_number,
             episode_number, reason, state, eligible_at, last_searched_at,
             next_search_at, attempts, active_acq_id, held_candidate_json,
             hold_until_ms, last_error, updated_at
         ) VALUES (
             ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17
         )
         ON CONFLICT (target_key) DO UPDATE SET
             reason = excluded.reason,
             state = excluded.state,
             eligible_at = excluded.eligible_at,
             last_searched_at = COALESCE(excluded.last_searched_at, wanted_jobs.last_searched_at),
             next_search_at = excluded.next_search_at,
             active_acq_id = excluded.active_acq_id,
             held_candidate_json = excluded.held_candidate_json,
             hold_until_ms = excluded.hold_until_ms,
             last_error = excluded.last_error,
             updated_at = excluded.updated_at",
        params![
            j.target_key,
            wanted_target_str(j.kind),
            j.movie_id,
            j.series_id,
            j.season_number.map(i64::from),
            j.episode_number.map(i64::from),
            j.reason.as_str(),
            j.state.as_str(),
            j.eligible_at,
            j.last_searched_at,
            j.next_search_at,
            i64::from(j.attempts),
            j.active_acq_id,
            j.held_candidate_json,
            j.hold_until_ms,
            j.last_error,
            now_ms
        ],
    )?;
    let saved = fetch_wanted_by_key(tx, &j.target_key)?
        .ok_or_else(|| CoreError::permanent("upserted wanted job missing"))?;
    Ok(to_wanted_job(saved))
}

fn append_history_bridge_tx(
    tx: &Connection,
    e: &CatalogHistoryEntry,
    now_ms: i64,
) -> Result<CatalogHistoryEntry, DbError> {
    let sk = store_kind(e.kind);
    let norm_hash = e.info_hash.as_deref().map(str::to_ascii_lowercase);
    tx.execute(
        "INSERT INTO release_history (
             kind, movie_id, series_id, season_number, episode_number,
             event_type, release_title, quality_name, score, source_id,
             dedupe_key, info_hash, acquisition_id, file_path, message, created_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)",
        params![
            sk.as_str(),
            e.movie_id,
            e.series_id,
            e.season_number.map(i64::from),
            e.episode_number.map(i64::from),
            e.event_type.as_str(),
            e.release_title,
            e.quality_name,
            e.score.map(i64::from),
            e.source_id,
            e.dedupe_key,
            norm_hash,
            e.acquisition_id,
            e.file_path,
            e.message,
            now_ms
        ],
    )?;
    let id = tx.last_insert_rowid();
    let saved = fetch_history_by_id(tx, id)?
        .ok_or_else(|| CoreError::permanent("inserted release history missing"))?;
    Ok(to_catalog_history(saved))
}

fn add_blocklist_bridge_tx(
    tx: &Connection,
    e: &CatalogBlocklistEntry,
    now_ms: i64,
) -> Result<CatalogBlocklistEntry, DbError> {
    if e.dedupe_key.trim().is_empty() {
        return Err(CoreError::invalid("Blocklist dedupe_key cannot be empty.").into());
    }
    let sk = store_kind(e.kind);
    let norm_hash = e
        .info_hash
        .as_deref()
        .map(|h| h.trim().to_ascii_lowercase())
        .filter(|h| !h.is_empty());
    tx.execute(
        "INSERT INTO blocklist (
             kind, movie_id, series_id, release_title, quality_name,
             dedupe_key, info_hash, reason, expires_at, created_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        params![
            sk.as_str(),
            e.movie_id,
            e.series_id,
            e.release_title,
            e.quality_name,
            e.dedupe_key.trim(),
            norm_hash,
            e.reason,
            e.expires_at,
            now_ms
        ],
    )?;
    let id = tx.last_insert_rowid();
    let saved = fetch_blocklist_by_id(tx, id)?
        .ok_or_else(|| CoreError::permanent("inserted blocklist entry missing"))?;
    Ok(to_catalog_blocklist(saved))
}
