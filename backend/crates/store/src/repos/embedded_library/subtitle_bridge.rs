//! [`SubtitleCatalogStore`] implementation for [`SqliteEmbeddedLibraryRepo`].
//!
//! Persists Bazarr-lite embedded and sidecar subtitle rows directly into
//! `library_subtitles` (`0006_embedded_arr.sql` table 15) off-runtime.

use async_trait::async_trait;
use flasharr_core::{
    domain::CoreError,
    ports::subtitles::{CatalogSubtitleRecord, SubtitleCatalogStore},
};
use rusqlite::{params, Connection, OptionalExtension};

use super::{
    automation::fetch_subtitle_by_id,
    models::{LibrarySubtitleRecord, SubtitleFormat},
    SqliteEmbeddedLibraryRepo,
};
use crate::error::DbError;

fn to_port_subtitle(row: LibrarySubtitleRecord) -> CatalogSubtitleRecord {
    CatalogSubtitleRecord {
        id: row.id,
        file_id: row.file_id,
        language: row.language,
        format: row.format.as_str().to_owned(),
        path: row.path,
        provider: row.provider,
        score: row.score,
        hearing_impaired: row.hearing_impaired,
        forced: row.forced,
        created_at: row.created_at.millis(),
    }
}

#[async_trait]
impl SubtitleCatalogStore for SqliteEmbeddedLibraryRepo {
    async fn list_subtitles_for_file(
        &self,
        file_id: i64,
    ) -> Result<Vec<CatalogSubtitleRecord>, CoreError> {
        let rows = self.subtitles_for_file(file_id).await?;
        Ok(rows.into_iter().map(to_port_subtitle).collect())
    }

    async fn upsert_subtitle(
        &self,
        record: &CatalogSubtitleRecord,
        now_ms: i64,
    ) -> Result<CatalogSubtitleRecord, CoreError> {
        let fmt = SubtitleFormat::parse(record.format.trim().to_ascii_lowercase().as_str())?;
        let r = record.clone();
        self.store
            .tx(move |tx| upsert_subtitle_tx(tx, &r, fmt, now_ms))
            .await
    }

    async fn delete_subtitles_for_file(&self, file_id: i64) -> Result<usize, CoreError> {
        SqliteEmbeddedLibraryRepo::delete_subtitles_for_file(self, file_id).await
    }

    async fn update_subtitle_path(
        &self,
        subtitle_id: i64,
        new_path: &str,
    ) -> Result<bool, CoreError> {
        let path = new_path.trim().to_owned();
        if path.is_empty() {
            return Err(CoreError::invalid("Subtitle path must not be empty."));
        }
        self.store
            .tx(move |tx| {
                let changed = tx.execute(
                    "UPDATE library_subtitles SET path = ?2 WHERE id = ?1 AND path IS NOT NULL",
                    params![subtitle_id, path],
                )?;
                Ok(changed > 0)
            })
            .await
    }
}

fn upsert_subtitle_tx(
    tx: &Connection,
    r: &CatalogSubtitleRecord,
    fmt: SubtitleFormat,
    now_ms: i64,
) -> Result<CatalogSubtitleRecord, DbError> {
    let lang = r.language.trim();
    if lang.is_empty() {
        return Err(CoreError::invalid("Subtitle language must not be empty.").into());
    }
    let existing_id: Option<i64> = if fmt == SubtitleFormat::Embedded {
        tx.query_row(
            "SELECT id FROM library_subtitles
             WHERE file_id = ?1 AND language = ?2 AND format = 'embedded'
             LIMIT 1",
            params![r.file_id, lang],
            |row| row.get(0),
        )
        .optional()?
    } else if let Some(path) = r.path.as_deref() {
        tx.query_row(
            "SELECT id FROM library_subtitles
             WHERE file_id = ?1 AND language = ?2 AND path = ?3
             LIMIT 1",
            params![r.file_id, lang, path],
            |row| row.get(0),
        )
        .optional()?
    } else {
        None
    };

    let target_id = if let Some(id) = existing_id {
        tx.execute(
            "UPDATE library_subtitles
             SET format = ?2, path = ?3, provider = ?4, score = ?5,
                 hearing_impaired = ?6, forced = ?7, created_at = ?8
             WHERE id = ?1",
            params![
                id,
                fmt.as_str(),
                r.path,
                r.provider,
                i64::from(r.score),
                i64::from(r.hearing_impaired),
                i64::from(r.forced),
                now_ms
            ],
        )?;
        id
    } else {
        tx.execute(
            "INSERT INTO library_subtitles (
                 file_id, language, format, path, provider, score,
                 hearing_impaired, forced, created_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                r.file_id,
                lang,
                fmt.as_str(),
                r.path,
                r.provider,
                i64::from(r.score),
                i64::from(r.hearing_impaired),
                i64::from(r.forced),
                now_ms
            ],
        )?;
        tx.last_insert_rowid()
    };

    let saved = fetch_subtitle_by_id(tx, target_id)?
        .ok_or_else(|| CoreError::permanent("upserted subtitle row missing"))?;
    Ok(to_port_subtitle(saved))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use flasharr_core::{
        app::embedded_arr::{CatalogFile, CatalogMediaKind, CatalogMovie, EmbeddedCatalogStore},
        ports::LibraryKind,
    };

    use super::*;
    use crate::Store;

    #[tokio::test]
    async fn update_subtitle_path_repoints_sidecar_and_preserves_metadata() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path()).await.unwrap();
        let repo = SqliteEmbeddedLibraryRepo::new(store);

        let root = EmbeddedCatalogStore::add_root_folder(
            &repo,
            LibraryKind::Radarr,
            "/data/media/movies",
            1_000,
        )
        .await
        .unwrap();
        let profile = EmbeddedCatalogStore::list_quality_profiles(&repo, LibraryKind::Radarr)
            .await
            .unwrap()
            .remove(0);
        let movie = repo
            .save_movie(
                &CatalogMovie {
                    tmdb_id: 70841,
                    title: "Doraemon".to_owned(),
                    title_folded: "doraemon".to_owned(),
                    root_folder_id: root.id,
                    folder_path: "/data/media/movies/Doraemon (2006)".to_owned(),
                    quality_profile_id: profile.id,
                    ..CatalogMovie::default()
                },
                1_000,
            )
            .await
            .unwrap();
        let swap = repo
            .register_movie_file(
                movie.id,
                &CatalogFile {
                    kind: CatalogMediaKind::Movie,
                    movie_id: Some(movie.id),
                    relative_path: "Doraemon (2006).mkv".to_owned(),
                    absolute_path: "/data/media/movies/Doraemon (2006)/Doraemon (2006).mkv"
                        .to_owned(),
                    size_bytes: 1_000,
                    quality_name: "BluRay-1080p".to_owned(),
                    quality_score: 130,
                    probed_json: "{}".to_owned(),
                    ..CatalogFile::default()
                },
                true,
                1_000,
            )
            .await
            .unwrap();

        let sidecar = repo
            .upsert_subtitle(
                &CatalogSubtitleRecord {
                    id: 0,
                    file_id: swap.stored.id,
                    language: "vi".to_owned(),
                    format: "srt".to_owned(),
                    path: Some("/data/media/movies/Old/Doraemon (2006).vi.srt".to_owned()),
                    provider: Some("subdl".to_owned()),
                    score: 118,
                    hearing_impaired: false,
                    forced: true,
                    created_at: 2_000,
                },
                2_000,
            )
            .await
            .unwrap();
        let embedded = repo
            .upsert_subtitle(
                &CatalogSubtitleRecord {
                    id: 0,
                    file_id: swap.stored.id,
                    language: "en".to_owned(),
                    format: "embedded".to_owned(),
                    path: None,
                    provider: Some("probe".to_owned()),
                    score: 100,
                    hearing_impaired: false,
                    forced: false,
                    created_at: 2_000,
                },
                2_000,
            )
            .await
            .unwrap();

        let new_path = "/data/media/movies/Doraemon (2006)/Doraemon (2006).vi.srt";
        assert!(repo.update_subtitle_path(sidecar.id, new_path).await.unwrap());
        assert!(!repo.update_subtitle_path(999_999, new_path).await.unwrap());
        assert!(!repo.update_subtitle_path(embedded.id, new_path).await.unwrap());
        assert!(repo.update_subtitle_path(sidecar.id, "   ").await.is_err());

        let subs = repo.list_subtitles_for_file(swap.stored.id).await.unwrap();
        let updated = subs.iter().find(|s| s.id == sidecar.id).unwrap();
        assert_eq!(updated.path.as_deref(), Some(new_path));
        assert_eq!(updated.provider.as_deref(), Some("subdl"));
        assert_eq!(updated.score, 118);
        assert!(updated.forced);
        assert_eq!(updated.created_at, 2_000);

        let emb = subs.iter().find(|s| s.id == embedded.id).unwrap();
        assert_eq!(emb.path, None);
    }
}
