//! The frontend build, served for every path that is not an API route.

use std::path::Path;

use tower_http::services::{ServeDir, ServeFile};

/// Serves files from `dir`, and `dir/index.html` for any path that is not a file,
/// so the single-page app's own routes load. API paths never reach this service:
/// the API router answers every `/api` path itself (see `http::build_api`).
pub fn frontend(dir: &Path) -> ServeDir<ServeFile> {
    ServeDir::new(dir)
        .append_index_html_on_directories(true)
        .fallback(ServeFile::new(dir.join("index.html")))
}
