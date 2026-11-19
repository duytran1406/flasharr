//! One method per Sonarr/Radarr endpoint Flasharr uses.
//!
//! Both managers share this: they answer the same `/api/v3/` shape and differ
//! only in which resource path and which id field they use for a lookup.

use flasharr_core::domain::CoreError;

use super::{
    http::ArrClient,
    models::{
        AddMovieRequest, AddRootFolderRequest, AddSeriesRequest, AddTagRequest, ArrEpisode,
        ArrMovie, ArrSeries, BlocklistBulkDelete, BlocklistRecord, CollectionRecord,
        CollectionUpdateAllRequest, CommandRequest, CommandResponse, DelayProfileRecord,
        DiskSpaceRecord, HealthRecord, HistoryPage, ManualImportItem, ManualImportRequest,
        MonitorEpisodesRequest, MonitorMoviesRequest, MovieBulkDeleteRequest, MovieEditorRequest,
        PagingResource, QualityProfileRecord, QueueRecord, RootFolderRecord, SeasonPassRequest,
        SeriesBulkDeleteRequest, SeriesEditorRequest, SystemStatus, SystemTaskRecord, TagRecord,
        UpdateMovieRequest, UpdateSeriesRequest, WantedRecord,
    },
};

/// Series endpoints (`/api/v3/series…`).
impl ArrClient {
    /// A series by its TVDB id. `Ok(None)` when the manager answered and does
    /// not have it; a failure to ask is an error.
    pub async fn series_by_tvdb(&self, tvdb_id: u32) -> Result<Option<ArrSeries>, CoreError> {
        let path = format!("series?tvdbId={tvdb_id}");
        let series: Vec<ArrSeries> = self.get_json(&path, "the series lookup").await?;
        Ok(series.into_iter().find(|s| s.id != 0))
    }

    /// A series by its Sonarr id.
    pub async fn series(&self, id: i64) -> Result<ArrSeries, CoreError> {
        self.get_json(&format!("series/{id}"), "the series").await
    }

    /// Every series in the library.
    pub async fn all_series(&self) -> Result<Vec<ArrSeries>, CoreError> {
        self.get_json("series", "the series list").await
    }

    /// Asks Sonarr to rescan one series and returns its command.
    pub async fn rescan_series(&self, series_id: i64) -> Result<CommandResponse, CoreError> {
        let command = CommandRequest::rescan_series(series_id);
        self.post_json("command", &command, "the series rescan")
            .await
    }

    /// Every episode of one series, for import confirmation (rule 42).
    pub async fn episodes(&self, series_id: i64) -> Result<Vec<ArrEpisode>, CoreError> {
        let path = format!("episode?seriesId={series_id}");
        self.get_json(&path, "the episode list").await
    }

    /// Adds a series. `POST /api/v3/series`.
    pub async fn add_series(&self, body: &AddSeriesRequest) -> Result<ArrSeries, CoreError> {
        self.post_json("series", body, "the series add").await
    }

    /// Updates a series. `PUT /api/v3/series/{id}`.
    pub async fn update_series(
        &self,
        id: i64,
        body: &UpdateSeriesRequest,
    ) -> Result<ArrSeries, CoreError> {
        self.put_json(&format!("series/{id}"), body, "the series update")
            .await
    }

    /// Deletes a series. `DELETE /api/v3/series/{id}`.
    ///
    /// Sonarr's exclusion param is `addImportListExclusion`.
    pub async fn delete_series(
        &self,
        id: i64,
        delete_files: bool,
        add_import_list_exclusion: bool,
    ) -> Result<(), CoreError> {
        let path = format!(
            "series/{id}?deleteFiles={delete_files}&addImportListExclusion={add_import_list_exclusion}"
        );
        self.delete(&path, "the series delete").await
    }

    /// Bulk-edits series. `PUT /api/v3/series/editor`.
    ///
    /// Sonarr answers with an empty body.
    pub async fn series_editor(&self, body: &SeriesEditorRequest) -> Result<(), CoreError> {
        self.put_empty("series/editor", body, "the series bulk edit")
            .await
    }

    /// Bulk-deletes series. `DELETE /api/v3/series/editor`.
    pub async fn delete_series_bulk(
        &self,
        body: &SeriesBulkDeleteRequest,
    ) -> Result<(), CoreError> {
        self.delete_with_body("series/editor", body, "the series bulk delete")
            .await
    }

    /// Monitors or unmonitors episodes. `PUT /api/v3/episode/monitor`.
    pub async fn monitor_episodes(&self, body: &MonitorEpisodesRequest) -> Result<(), CoreError> {
        self.put_empty("episode/monitor", body, "the episode monitor")
            .await
    }

    /// Applies a season pass. `POST /api/v3/seasonpass`.
    pub async fn season_pass(&self, body: &SeasonPassRequest) -> Result<(), CoreError> {
        self.post_empty_body("seasonpass", body, "the season pass")
            .await
    }

    /// Deletes one episode file. `DELETE /api/v3/episodefile/{id}`.
    pub async fn delete_episode_file(&self, id: i64) -> Result<(), CoreError> {
        self.delete(&format!("episodefile/{id}"), "the episode file delete")
            .await
    }
}

/// History (`/api/v3/history…`).
impl ArrClient {
    /// The latest history records for one series or movie, newest first.
    ///
    /// `scope` is the query suffix that narrows the page, such as
    /// `seriesId=42`; it is built by the caller from ids, never from user text.
    pub async fn history(&self, scope: &str) -> Result<HistoryPage, CoreError> {
        let path =
            format!("history?page=1&pageSize=50&sortKey=date&sortDirection=descending&{scope}");
        self.get_json(&path, "the history").await
    }
}

/// Movie endpoints (`/api/v3/movie…`).
impl ArrClient {
    /// A movie by its TMDB id.
    pub async fn movie_by_tmdb(&self, tmdb_id: u32) -> Result<Option<ArrMovie>, CoreError> {
        let path = format!("movie?tmdbId={tmdb_id}");
        let movies: Vec<ArrMovie> = self.get_json(&path, "the movie lookup").await?;
        Ok(movies.into_iter().find(|m| m.id != 0))
    }

    /// A movie by its Radarr id.
    pub async fn movie(&self, id: i64) -> Result<ArrMovie, CoreError> {
        self.get_json(&format!("movie/{id}"), "the movie").await
    }

    /// Every movie in the library.
    pub async fn all_movies(&self) -> Result<Vec<ArrMovie>, CoreError> {
        self.get_json("movie", "the movie list").await
    }

    /// Asks Radarr to rescan one movie and returns its command.
    pub async fn rescan_movie(&self, movie_id: i64) -> Result<CommandResponse, CoreError> {
        let command = CommandRequest::rescan_movie(movie_id);
        self.post_json("command", &command, "the movie rescan")
            .await
    }

    /// Adds a movie. `POST /api/v3/movie`.
    pub async fn add_movie(&self, body: &AddMovieRequest) -> Result<ArrMovie, CoreError> {
        self.post_json("movie", body, "the movie add").await
    }

    /// Updates a movie. `PUT /api/v3/movie/{id}`.
    pub async fn update_movie(
        &self,
        id: i64,
        body: &UpdateMovieRequest,
    ) -> Result<ArrMovie, CoreError> {
        self.put_json(&format!("movie/{id}"), body, "the movie update")
            .await
    }

    /// Deletes a movie. `DELETE /api/v3/movie/{id}`.
    ///
    /// Radarr's exclusion param is `addImportExclusion`.
    pub async fn delete_movie(
        &self,
        id: i64,
        delete_files: bool,
        add_import_exclusion: bool,
    ) -> Result<(), CoreError> {
        let path = format!(
            "movie/{id}?deleteFiles={delete_files}&addImportExclusion={add_import_exclusion}"
        );
        self.delete(&path, "the movie delete").await
    }

    /// Bulk-edits movies. `PUT /api/v3/movie/editor`.
    ///
    /// Radarr answers with the updated `MovieResource[]`.
    pub async fn movie_editor(
        &self,
        body: &MovieEditorRequest,
    ) -> Result<Vec<ArrMovie>, CoreError> {
        self.put_json("movie/editor", body, "the movie bulk edit")
            .await
    }

    /// Bulk-deletes movies. `DELETE /api/v3/movie/editor`.
    pub async fn delete_movies_bulk(&self, body: &MovieBulkDeleteRequest) -> Result<(), CoreError> {
        self.delete_with_body("movie/editor", body, "the movie bulk delete")
            .await
    }

    /// Monitors or unmonitors movies. `PUT /api/v3/movie/monitor`.
    pub async fn movie_monitor(&self, body: &MonitorMoviesRequest) -> Result<(), CoreError> {
        self.put_empty("movie/monitor", body, "the movie monitor")
            .await
    }

    /// Deletes one movie file. `DELETE /api/v3/moviefile/{id}`.
    pub async fn delete_movie_file(&self, id: i64) -> Result<(), CoreError> {
        self.delete(&format!("moviefile/{id}"), "the movie file delete")
            .await
    }
}

/// Calendar (`/api/v3/calendar…`).
impl ArrClient {
    /// Titles airing or releasing between two ISO dates, inclusive.
    ///
    /// `dates` is `YYYY-MM-DD` for both ends, built by the caller from a
    /// timestamp; it is never user text.
    pub async fn calendar_series(
        &self,
        start: &str,
        end: &str,
    ) -> Result<Vec<ArrSeries>, CoreError> {
        self.get_json(&calendar_path(start, end), "the calendar")
            .await
    }

    /// Movies releasing between two ISO dates, inclusive.
    pub async fn calendar_movies(
        &self,
        start: &str,
        end: &str,
    ) -> Result<Vec<ArrMovie>, CoreError> {
        self.get_json(&calendar_path(start, end), "the calendar")
            .await
    }
}

/// `calendar?start=…&end=…&includeSeries=true`.
fn calendar_path(start: &str, end: &str) -> String {
    format!("calendar?start={start}&end={end}&includeSeries=true")
}

/// Shared endpoints.
impl ArrClient {
    /// The status of a command, by its Sonarr/Radarr id.
    pub async fn command(&self, id: i64) -> Result<CommandResponse, CoreError> {
        self.get_json(&format!("command/{id}"), "the command status")
            .await
    }

    /// Posts a command. `POST /api/v3/command`.
    ///
    /// Covers every named command (`SeriesSearch`, `RefreshMovie`, …) and the
    /// free-form task-name command (`CommandRequest::task`).
    pub async fn post_command(&self, body: &CommandRequest) -> Result<CommandResponse, CoreError> {
        self.post_json("command", body, "the command").await
    }

    /// The server's own status, for the health check.
    pub async fn system_status(&self) -> Result<SystemStatus, CoreError> {
        self.get_json("system/status", "the system status").await
    }
}

/// Queue (`/api/v3/queue…`).
impl ArrClient {
    /// The current queue page. `GET /api/v3/queue`.
    pub async fn queue(&self) -> Result<PagingResource<QueueRecord>, CoreError> {
        self.get_json("queue?page=1&pageSize=100", "the queue")
            .await
    }

    /// Removes one queue item. `DELETE /api/v3/queue/{id}`.
    pub async fn delete_queue_item(&self, id: i64) -> Result<(), CoreError> {
        self.delete(&format!("queue/{id}"), "the queue item delete")
            .await
    }

    /// Grabs one queue item. `POST /api/v3/queue/grab/{id}`.
    pub async fn grab_queue_item(&self, id: i64) -> Result<(), CoreError> {
        self.post_empty(&format!("queue/grab/{id}"), "the queue grab")
            .await
    }
}

/// History admin (`/api/v3/history…`).
impl ArrClient {
    /// Recent history across the whole library. `GET /api/v3/history`.
    pub async fn recent_history(&self) -> Result<HistoryPage, CoreError> {
        let path = "history?page=1&pageSize=50&sortKey=date&sortDirection=descending";
        self.get_json(path, "the history").await
    }

    /// Retries a failed import. `POST /api/v3/history/failed/{id}`.
    pub async fn mark_history_failed(&self, id: i64) -> Result<(), CoreError> {
        self.post_empty(&format!("history/failed/{id}"), "the failed-import retry")
            .await
    }
}

/// Blocklist (`/api/v3/blocklist…`).
impl ArrClient {
    /// The blocklist page. `GET /api/v3/blocklist`.
    pub async fn blocklist(&self) -> Result<PagingResource<BlocklistRecord>, CoreError> {
        self.get_json("blocklist?page=1&pageSize=100", "the blocklist")
            .await
    }

    /// Removes one blocklist entry. `DELETE /api/v3/blocklist/{id}`.
    pub async fn delete_blocklist_item(&self, id: i64) -> Result<(), CoreError> {
        self.delete(&format!("blocklist/{id}"), "the blocklist delete")
            .await
    }

    /// Removes blocklist entries in bulk. `DELETE /api/v3/blocklist/bulk`.
    pub async fn blocklist_bulk_delete(&self, body: &BlocklistBulkDelete) -> Result<(), CoreError> {
        self.delete_with_body("blocklist/bulk", body, "the blocklist bulk delete")
            .await
    }
}

/// Wanted (`/api/v3/wanted…`).
impl ArrClient {
    /// Missing titles. `GET /api/v3/wanted/missing`.
    pub async fn wanted_missing(&self) -> Result<PagingResource<WantedRecord>, CoreError> {
        self.get_json("wanted/missing?page=1&pageSize=100", "the missing list")
            .await
    }

    /// Cutoff-unmet titles. `GET /api/v3/wanted/cutoff`.
    pub async fn wanted_cutoff(&self) -> Result<PagingResource<WantedRecord>, CoreError> {
        self.get_json("wanted/cutoff?page=1&pageSize=100", "the cutoff list")
            .await
    }
}

/// Root folders (`/api/v3/rootfolder…`).
impl ArrClient {
    /// All root folders. `GET /api/v3/rootfolder`.
    pub async fn root_folders(&self) -> Result<Vec<RootFolderRecord>, CoreError> {
        self.get_json("rootfolder", "the root folder list").await
    }

    /// Adds a root folder. `POST /api/v3/rootfolder`.
    pub async fn add_root_folder(
        &self,
        body: &AddRootFolderRequest,
    ) -> Result<RootFolderRecord, CoreError> {
        self.post_json("rootfolder", body, "the root folder add")
            .await
    }

    /// Removes a root folder. `DELETE /api/v3/rootfolder/{id}`.
    pub async fn delete_root_folder(&self, id: i64) -> Result<(), CoreError> {
        self.delete(&format!("rootfolder/{id}"), "the root folder delete")
            .await
    }
}

/// Quality profiles (`/api/v3/qualityprofile…`).
impl ArrClient {
    /// All quality profiles. `GET /api/v3/qualityprofile`.
    pub async fn quality_profiles(&self) -> Result<Vec<QualityProfileRecord>, CoreError> {
        self.get_json("qualityprofile", "the quality profile list")
            .await
    }

    /// Saves a quality profile: `POST` when the id is new, `PUT` when it exists.
    pub async fn save_quality_profile(
        &self,
        body: &QualityProfileRecord,
    ) -> Result<QualityProfileRecord, CoreError> {
        if body.id == 0 {
            self.post_json("qualityprofile", body, "the quality profile add")
                .await
        } else {
            self.put_json(
                &format!("qualityprofile/{}", body.id),
                body,
                "the quality profile update",
            )
            .await
        }
    }

    /// Deletes a quality profile. `DELETE /api/v3/qualityprofile/{id}`.
    pub async fn delete_quality_profile(&self, id: i64) -> Result<(), CoreError> {
        self.delete(
            &format!("qualityprofile/{id}"),
            "the quality profile delete",
        )
        .await
    }
}

/// Delay profiles (`/api/v3/delayprofile…`).
impl ArrClient {
    /// All delay profiles. `GET /api/v3/delayprofile`.
    pub async fn delay_profiles(&self) -> Result<Vec<DelayProfileRecord>, CoreError> {
        self.get_json("delayprofile", "the delay profile list")
            .await
    }

    /// Saves a delay profile: `POST` when the id is new, `PUT` when it exists.
    pub async fn save_delay_profile(
        &self,
        body: &DelayProfileRecord,
    ) -> Result<DelayProfileRecord, CoreError> {
        if body.id == 0 {
            self.post_json("delayprofile", body, "the delay profile add")
                .await
        } else {
            self.put_json(
                &format!("delayprofile/{}", body.id),
                body,
                "the delay profile update",
            )
            .await
        }
    }

    /// Deletes a delay profile. `DELETE /api/v3/delayprofile/{id}`.
    pub async fn delete_delay_profile(&self, id: i64) -> Result<(), CoreError> {
        self.delete(&format!("delayprofile/{id}"), "the delay profile delete")
            .await
    }
}

/// Tags (`/api/v3/tag…`).
impl ArrClient {
    /// All tags. `GET /api/v3/tag`.
    pub async fn tags(&self) -> Result<Vec<TagRecord>, CoreError> {
        self.get_json("tag", "the tag list").await
    }

    /// Adds a tag. `POST /api/v3/tag`.
    pub async fn add_tag(&self, body: &AddTagRequest) -> Result<TagRecord, CoreError> {
        self.post_json("tag", body, "the tag add").await
    }

    /// Renames a tag. `PUT /api/v3/tag/{id}`.
    pub async fn rename_tag(&self, body: &TagRecord) -> Result<TagRecord, CoreError> {
        self.put_json(&format!("tag/{}", body.id), body, "the tag rename")
            .await
    }

    /// Deletes a tag. `DELETE /api/v3/tag/{id}`.
    pub async fn delete_tag(&self, id: i64) -> Result<(), CoreError> {
        self.delete(&format!("tag/{id}"), "the tag delete").await
    }
}

/// Collections (Radarr, `/api/v3/collection…`).
impl ArrClient {
    /// All collections. `GET /api/v3/collection`.
    pub async fn collections(&self) -> Result<Vec<CollectionRecord>, CoreError> {
        self.get_json("collection", "the collection list").await
    }

    /// Updates one collection. `PUT /api/v3/collection/{id}`.
    pub async fn update_collection(
        &self,
        body: &CollectionRecord,
    ) -> Result<CollectionRecord, CoreError> {
        self.put_json(
            &format!("collection/{}", body.id),
            body,
            "the collection update",
        )
        .await
    }

    /// Bulk-updates collections. `PUT /api/v3/collection`.
    pub async fn bulk_update_collections(
        &self,
        body: &CollectionUpdateAllRequest,
    ) -> Result<Vec<CollectionRecord>, CoreError> {
        self.put_json("collection", body, "the collection bulk update")
            .await
    }
}

/// Manual import (`/api/v3/manualimport…`).
impl ArrClient {
    /// The manual-import candidates for one title.
    ///
    /// `scope` is the query suffix that binds the scan, such as
    /// `seriesId=42` or `movieId=7`; it is built by the caller from ids.
    pub async fn manual_import_candidates(
        &self,
        scope: &str,
    ) -> Result<Vec<ManualImportItem>, CoreError> {
        let path = format!("manualimport?{scope}");
        self.get_json(&path, "the manual import candidates").await
    }

    /// Applies a manual import. `POST /api/v3/manualimport`.
    ///
    /// Radarr echoes the reprocessed array; Sonarr answers with an empty body
    /// and must use [`ArrClient::post_empty_body`] instead.
    pub async fn manual_import(
        &self,
        body: &ManualImportRequest,
    ) -> Result<Vec<ManualImportItem>, CoreError> {
        self.post_json("manualimport", body, "the manual import")
            .await
    }
}

/// Instance reads (`/api/v3/diskspace`, `/health`, `/system/task`).
impl ArrClient {
    /// Free space on the root folders. `GET /api/v3/diskspace`.
    pub async fn disk_space(&self) -> Result<Vec<DiskSpaceRecord>, CoreError> {
        self.get_json("diskspace", "the disk space list").await
    }

    /// Health issues. `GET /api/v3/health`.
    pub async fn health(&self) -> Result<Vec<HealthRecord>, CoreError> {
        self.get_json("health", "the health list").await
    }

    /// Scheduled tasks. `GET /api/v3/system/task`.
    pub async fn system_tasks(&self) -> Result<Vec<SystemTaskRecord>, CoreError> {
        self.get_json("system/task", "the system task list").await
    }
}
