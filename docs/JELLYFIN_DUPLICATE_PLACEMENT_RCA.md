# Jellyfin Duplicate Titles — Flasharr V3 Placement & Naming RCA

## Executive Summary

An audit of Jellyfin (`LXC 110`, `/data/media/{tv,movies}`) and Flasharr V3 (`LXC 112`, `/appData/flasharr.db`) identified **5 duplicate TV series**, **3 mismatched movie folders**, and **1 double-year TV series folder** caused by Flasharr V3 `Placement` ignoring existing catalog `folder_path` entries and naming inconsistencies with Sonarr/Radarr.

- On disk (`/data/media/{tv,movies}`), the 5 duplicate TV folders and 3 `Doraemon_ ...` movie folders have **already been consolidated** into their canonical `library_series.folder_path` / `library_movies.folder_path` directories (same-filesystem `os.rename`, hardlinks/inodes preserved).
- `flasharr.db` was **not** manually edited; it still holds stale sibling paths for those files until Flasharr V3 runs a rescan/path-reconciliation pass.
- Jellyfin `TV Shows` now has `EnableAutomaticSeriesGrouping = true` enabled as a consumer-side safeguard.

---

## Hard Constraints

- Preserve all uncommitted `frontend/` changes currently in `/mnt/ssd/agent-workspace/flasharr` (do NOT run `git reset`, `git checkout .`, or `git stash` on unrelated files).
- Keep `flasharr-core` free of forbidden dependencies (`axum`, `reqwest`, `rusqlite`, `r2d2`, `tower`) per `scripts/check-architecture.sh`.
- Do NOT add lines to `backend/crates/core/src/app/embedded_arr/store_port.rs` (already at 2,026 lines, above the 2,000-line limit).
- Never log or echo secrets, API keys, or tokens.

---

## Verified Live Evidence

### 1. 5 Duplicate TV Series (1-to-1 match with `flasharr.db` mismatches)

Zero overlapping `SxxExx` episodes existed across any pair — different seasons of the same show were split across two folders:

| Series | `series_id` | Canonical `library_series.folder_path` | Misplaced `library_files.absolute_path` (before disk merge) |
| --- | ---: | --- | --- |
| **Chi's Sweet Adventure** | `32` | `/data/media/tv/Chi's Sweet Adventure` (S1: 51 eps) | `/data/media/tv/Chi's Sweet Adventure (2016)/Season 2/...` (S2: 25 eps) |
| **Peaky Blinders** | `34` | `/data/media/tv/Peaky Blinders` (S1–S5: 30 eps) | `/data/media/tv/Peaky Blinders (2013)/Season 6/...` (S6: 6 eps + 6 subs) |
| **Peppa Pig** | `58` | `/data/media/tv/Peppa Pig` (S3: 52 eps + `S03E03.vi.mka`) | `/data/media/tv/Peppa Pig (2004)/Season 8/...` (S8: 51 eps) |
| **Solo Leveling** | `10` | `/data/media/tv/Solo Leveling` (S2: 9 eps + old S1 `.srt`) | `/data/media/tv/Solo Leveling (2024)/Season 1/...` (S1: 12 eps) |
| **The Walking Dead: Dead City** | `15` | `/data/media/tv/The Walking Dead - Dead City` (S1–S2: 14 eps) | `/data/media/tv/The Walking Dead_ Dead City (2023)/Season 3/...` (S3: 8 eps + 8 subs) |

### 2. 3 Mismatched Doraemon Movie Folders

| Movie | `movie_id` | Canonical `library_movies.folder_path` (Radarr) | Misplaced path (before disk rename) |
| --- | ---: | --- | --- |
| **Doraemon: Nobita's Dinosaur** (2006) | `18` | `/data/media/movies/Doraemon - Nobita's Dinosaur (2006)` | `/data/media/movies/Doraemon_ Nobita's Dinosaur (2006)` |
| **Doraemon: Nobita's New Dinosaur** (2020) | `22` | `/data/media/movies/Doraemon - Nobita's New Dinosaur (2020)` | `/data/media/movies/Doraemon_ Nobita's New Dinosaur (2020)` |
| **Doraemon: Nobita and the Legend of the Sun King** (2000) | `108` | `/data/media/movies/Doraemon - Nobita and the Legend of the Sun King (2000)` | `/data/media/movies/Doraemon_ Nobita and the Legend of the Sun King (2000)` |

These 3 movies avoided duplicating in Jellyfin only because the old Radarr folders had no prior video files yet; any quality upgrade on an existing Radarr movie containing `:` in its title will create a duplicate movie folder.

### 3. Double `(Year)` Suffix

- **Bluey (2018)** (`series_id=60`): created at `/data/media/tv/Bluey (2018) (2018)/Season 1/Bluey (2018) (2018) - S01E01.mkv`.

---

## Root Cause Breakdown (4 Bugs)

1. **`Placement` ignores catalog `folder_path` (Primary Bug)**
   - **Files**:
     - `backend/crates/core/src/app/import/config.rs` (`PlacementConfigSource`)
     - `backend/crates/core/src/app/import/plan.rs` (`plan`, `Builder::movie`, `Builder::episode_path`)
     - `backend/crates/core/src/app/import/placement.rs` (`Placement::run_with`)
     - `backend/crates/server/src/infra/placement_config.rs` (`SettingsPlacementConfig`)
     - `backend/crates/server/src/bootstrap/wiring.rs` (`start_acquisitions`)
   - **Cause**: `Placement` runs before `ImportService` calls `EmbeddedLibraryManager::request_import`. `SettingsPlacementConfig` only loads `DownloadSettings` and `LibrarySettings { movies_root, series_root }` and never queries `EmbeddedCatalogStore`. `plan()` unconditionally synthesizes `{root}/{sanitize_name(title)} ({year})/...` instead of reusing the tracked `folder_path`.

2. **`EmbeddedImporter` accepts out-of-folder placements & corrupts `relative_path`**
   - **File**: `backend/crates/core/src/app/embedded_arr/importer.rs` (`import_single_movie_file`, `import_single_episode_file`, `build_catalog_file_record` lines 663–668).
   - **Cause**: When `video_path` lies outside `series.folder_path` / `movie.folder_path`, `Path::new(video_path).strip_prefix(title_folder)` fails and falls back to bare `basename`, dropping `"Season N/"` from `library_files.relative_path` and recording the misplaced sibling `absolute_path`.

3. **Duplicate `(Year)` suffix when provider title already ends with `(Year)`**
   - **Files**:
     - `backend/crates/core/src/app/import/naming.rs` (`title_with_year`, lines 144–150)
     - `backend/crates/core/src/app/embedded_arr/manager/write.rs` (`format_title_folder`, lines 828–844)
   - **Cause**: Neither function checks whether the sanitized title already ends with ` ({year})` before appending ` ({year})`.

4. **Colon replacement mismatch (`_` vs ` - `)**
   - **File**: `backend/crates/core/src/app/import/naming.rs` (`sanitize_name`, lines 39–53).
   - **Cause**: `sanitize_name` converts `:` to `_` (`The Walking Dead_ Dead City (2023)`, `Doraemon_ ...`), whereas `app::embedded_arr::naming` and Sonarr/Radarr (`ColonReplacementFormat = 4`) convert `": "` to `" - "`.

---

## Recommended Fix Design

### 1. Wire Existing Catalog `folder_path` Lookup into `Placement`

- **`backend/crates/core/src/app/import/config.rs`**:
  Add a defaulted async method on `PlacementConfigSource` so `FixedConfig` and existing test fakes remain source-compatible without adding dependencies to `flasharr-core`:
  ```rust
  async fn existing_title_folder(
      &self,
      _media: &crate::domain::media::MediaRef,
  ) -> Result<Option<PathBuf>, CoreError> {
      Ok(None)
  }
  ```
- **`backend/crates/core/src/app/embedded_arr/importer.rs`**:
  Make `fold_title` `pub` (currently `pub(crate)`) so `flasharr-server` can reuse it directly.
- **`backend/crates/server/src/infra/placement_config.rs` & `backend/crates/server/src/bootstrap/wiring.rs`**:
  - Add `catalog: Option<Arc<dyn EmbeddedCatalogStore>>` + `pub fn with_catalog(mut self, catalog: Arc<dyn EmbeddedCatalogStore>) -> Self` on `SettingsPlacementConfig`.
  - Pass `Arc::clone(&embedded.repo) as Arc<dyn EmbeddedCatalogStore>` in `start_acquisitions` (`wiring.rs`).
  - Implement `existing_title_folder(&self, media: &MediaRef)`:
    - `MediaKind::Series`: try `catalog.get_series_by_external(media.ids.tvdb, media.ids.tmdb).await?`, fallback to matching `fold_title(&media.title)` (when non-empty) against `s.title_folded` in `catalog.list_series().await?`.
    - `MediaKind::Movie`: try `media.ids.tmdb` via `catalog.get_movie_by_tmdb(tmdb).await?`, fallback to matching `fold_title(&media.title)` against `m.title_folded` in `catalog.list_movies().await?`.
    - Return `Some(PathBuf::from(folder_path.trim()))` if non-empty.
- **`backend/crates/core/src/app/import/plan.rs`, `placement.rs`, `mod.rs`**:
  - Add and re-export `pub fn plan_with_target_folder(acquisition: &Acquisition, source_dir: &Path, config: &PlacementConfig, existing_folder: Option<&Path>) -> PlanOutcome` (keep `plan(...)` delegating with `None`).
  - Validate `existing_folder`: `folder.strip_prefix(&root).ok()`, non-empty relative path, no `ParentDir`/`RootDir` components, and `is_inside(&root, &root.join(rel))`. Fall back safely to default `movie_folder` / `series_folder` if outside `root`.
  - Use validated `target_folder` in `Builder::movie` and `Builder::episode_path`.
  - Call `self.config.existing_title_folder(media).await?` in `Placement::run_with` and pass it to `plan_with_target_folder`.
  - Keep `#[cfg(test)] use super::plan::plan;` in `placement.rs` so `placement_tests.rs` compiles cleanly with `-D warnings`.

### 2. Defense-in-Depth in `EmbeddedImporter`

In `backend/crates/core/src/app/embedded_arr/importer.rs` (`import_single_movie_file`, `import_single_episode_file`), if an incoming `video_path` is not under `movie.folder_path` / `series.folder_path` (e.g. external/manual import or legacy retry):
- Relocate the file (and matching sidecars) into the canonical `folder_path` (`Season {n}/<basename>` for series, `<basename>` for movies) via `ctx.files` before registering `CatalogFile`, OR ensure `relative_path` preserves `Season {n}/<basename>` consistently with `folder_path`.

### 3. Fix Double `(Year)` Suffix & Align Colon Formatting

- In `app::import::naming::title_with_year` and `app::embedded_arr::manager::write::format_title_folder`:
  - Check `let suffix = format!(" ({year})");` and return the cleaned title as-is if it already ends with `&suffix`.
- For title folder / filename generation (`title_with_year` and `format_title_folder`), normalize `": "` -> `" - "` (matching `embedded_arr::naming` and Sonarr/Radarr smart colon formatting) before `sanitize_name` replaces remaining illegal path characters with `_`, while keeping `sanitize_name`'s low-level contract and unit tests intact.

### 4. Reconcile Stale `flasharr.db` Paths After Disk Consolidation

In `backend/crates/core/src/app/embedded_arr/scheduler/refresh.rs`:
- Verify how disk rescan handles rows whose old `library_files.absolute_path` no longer exists when the file now exists under `series.folder_path` / `movie.folder_path`.
- Ensure rescan (or a lightweight non-destructive path-repair pass) updates `library_files` (`absolute_path` + `relative_path` including `Season N/`) and `library_subtitles.path` when the old sibling path is missing on disk and the matching file exists inside the canonical `folder_path`, preserving quality/acquisition metadata without triggering spurious re-grabs.

---

## Verification Checklist

1. `cargo clippy --manifest-path backend/Cargo.toml --workspace --all-targets -- -D warnings` passes (`0` warnings).
2. Targeted tests pass:
   - `cargo test --manifest-path backend/Cargo.toml -p flasharr-core import`
   - `cargo test --manifest-path backend/Cargo.toml -p flasharr-core embedded_arr`
   - `cargo test --manifest-path backend/Cargo.toml -p flasharr-server --lib placement_config`
   - *(Note: in `placement_config` tests using `FakeEmbeddedCatalogStore`, call `insert_series` instead of `save_series`, because `save_series` only updates existing IDs.)*
3. Add unit tests covering:
   - Reusing existing Sonarr-style series folder (`/media/TV/Chi's Sweet Adventure`) for Season 2 (`Chi's Sweet Adventure (2016)` is NOT created).
   - Reusing existing Radarr-style movie folder (`/media/Movies/Doraemon - Nobita's Dinosaur (2006)`) on movie placement.
   - Confinement guard: `existing_title_folder` outside `root` safely falls back to `root`.
   - `title_with_year("Bluey (2018)", Some(2018)) == "Bluey (2018)"` and `format_title_folder("/tv", "Bluey (2018)", Some(2018)) == "/tv/Bluey (2018)"`.
   - Stale sibling `library_files` path self-heals to `<folder_path>/Season N/<file>` when consolidated on disk.
4. `scripts/check-architecture.sh` reports `0` new offenders.
5. After deploying the updated image to LXC 112 (`/opt/flasharr-v3`), run `docker compose up -d --force-recreate` (the prior container `57b45ef27e06` hit a stuck `D`-state child process during an earlier stop attempt) and trigger a Library Rescan to verify `0` `library_files` rows remain outside `library_series.folder_path` / `library_movies.folder_path`.
