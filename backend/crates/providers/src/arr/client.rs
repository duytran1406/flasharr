//! One method per Sonarr/Radarr endpoint Flasharr uses.
//!
//! Both managers share this: they answer the same `/api/v3/` shape and differ
//! only in which resource path and which id field they use for a lookup.

use flasharr_core::domain::CoreError;

use super::{
    http::ArrClient,
    models::{
        ArrEpisode, ArrMovie, ArrSeries, CommandRequest, CommandResponse, HistoryPage, SystemStatus,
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

    /// The server's own status, for the health check.
    pub async fn system_status(&self) -> Result<SystemStatus, CoreError> {
        self.get_json("system/status", "the system status").await
    }
}
