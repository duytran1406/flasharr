//! CRUD queries for `library_root_folders`, `quality_profiles`,
//! `delay_profiles`, `library_tags`, and `library_collections`.

use std::collections::HashMap;

use flasharr_core::domain::{CoreError, Timestamp};
use rusqlite::{params, Connection, OptionalExtension, Row};

use super::{
    helpers::{decode_string_list, encode_string_list, i64_to_u32, i64_to_u64, validate_json_text},
    models::{
        CatalogMediaKind, CollectionRecord, DelayProfileRecord, ProfileKind, QualityProfileRecord,
        RootFolderRecord, SaveDelayProfile, SaveQualityProfile, TagRecord, UpsertCollection,
    },
    SqliteEmbeddedLibraryRepo,
};
use crate::{error::DbError, pool::now};

pub(super) fn read_root_folder(row: &Row<'_>) -> Result<RootFolderRecord, DbError> {
    let kind_str: String = row.get(1)?;
    Ok(RootFolderRecord {
        id: row.get(0)?,
        kind: CatalogMediaKind::parse(&kind_str)?,
        path: row.get(2)?,
        created_at: Timestamp(row.get(3)?),
    })
}

fn read_quality_profile(row: &Row<'_>) -> Result<QualityProfileRecord, DbError> {
    let kind_str: String = row.get(1)?;
    let items_raw: String = row.get(5)?;
    Ok(QualityProfileRecord {
        id: row.get(0)?,
        kind: ProfileKind::parse(&kind_str)?,
        name: row.get(2)?,
        cutoff_quality: row.get(3)?,
        upgrade_allowed: row.get::<_, i64>(4)? != 0,
        items: decode_string_list(&items_raw, "quality_profiles.items_json")?,
        rules_json: row.get(6)?,
        is_default: row.get::<_, i64>(7)? != 0,
        created_at: Timestamp(row.get(8)?),
        updated_at: Timestamp(row.get(9)?),
    })
}

fn read_delay_profile(row: &Row<'_>) -> Result<DelayProfileRecord, DbError> {
    let delay_raw: i64 = row.get(3)?;
    Ok(DelayProfileRecord {
        id: row.get(0)?,
        name: row.get(1)?,
        preferred_protocol: row.get(2)?,
        delay_seconds: i64_to_u64(delay_raw, "delay_profiles.delay_seconds")?,
        created_at: Timestamp(row.get(4)?),
        updated_at: Timestamp(row.get(5)?),
    })
}

pub(super) fn read_tag(row: &Row<'_>) -> rusqlite::Result<TagRecord> {
    Ok(TagRecord {
        id: row.get(0)?,
        label: row.get(1)?,
        created_at: Timestamp(row.get(2)?),
    })
}

fn read_collection_base(row: &Row<'_>) -> Result<CollectionRecord, DbError> {
    let tmdb_raw: i64 = row.get(1)?;
    Ok(CollectionRecord {
        id: row.get(0)?,
        tmdb_id: i64_to_u32(tmdb_raw, "library_collections.tmdb_id")?,
        title: row.get(2)?,
        monitored: row.get::<_, i64>(3)? != 0,
        root_folder_id: row.get(4)?,
        quality_profile_id: row.get(5)?,
        overview: row.get(6)?,
        poster: row.get(7)?,
        movie_ids: Vec::new(),
        updated_at: Timestamp(row.get(8)?),
    })
}

pub(super) fn fetch_quality_profile(
    conn: &Connection,
    id: i64,
) -> Result<Option<QualityProfileRecord>, DbError> {
    let mut stmt = conn.prepare(
        "SELECT id, kind, name, cutoff_quality, upgrade_allowed, items_json, rules_json,
                is_default, created_at, updated_at
         FROM quality_profiles WHERE id = ?1",
    )?;
    let mut rows = stmt.query([id])?;
    match rows.next()? {
        Some(row) => Ok(Some(read_quality_profile(row)?)),
        None => Ok(None),
    }
}

pub(super) fn fetch_delay_profile(
    conn: &Connection,
    id: i64,
) -> Result<Option<DelayProfileRecord>, DbError> {
    let mut stmt = conn.prepare(
        "SELECT id, name, preferred_protocol, delay_seconds, created_at, updated_at
         FROM delay_profiles WHERE id = ?1",
    )?;
    let mut rows = stmt.query([id])?;
    match rows.next()? {
        Some(row) => Ok(Some(read_delay_profile(row)?)),
        None => Ok(None),
    }
}

fn attach_collection_movies(
    conn: &Connection,
    collections: &mut [CollectionRecord],
) -> Result<(), DbError> {
    if collections.is_empty() {
        return Ok(());
    }
    let mut stmt = conn.prepare(
        "SELECT collection_id, id FROM library_movies
         WHERE collection_id IS NOT NULL ORDER BY id ASC",
    )?;
    let mut map: HashMap<i64, Vec<i64>> = HashMap::new();
    let pairs = stmt.query_map([], |row| Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?)))?;
    for pair in pairs {
        let (cid, mid) = pair?;
        map.entry(cid).or_default().push(mid);
    }
    for col in collections {
        if let Some(ids) = map.remove(&col.id) {
            col.movie_ids = ids;
        }
    }
    Ok(())
}

pub(super) fn fetch_collection(
    conn: &Connection,
    id: i64,
) -> Result<Option<CollectionRecord>, DbError> {
    let mut stmt = conn.prepare(
        "SELECT id, tmdb_id, title, monitored, root_folder_id, quality_profile_id,
                overview, poster, updated_at
         FROM library_collections WHERE id = ?1",
    )?;
    let mut rows = stmt.query([id])?;
    let Some(row) = rows.next()? else {
        return Ok(None);
    };
    let mut col = read_collection_base(row)?;
    drop(rows);
    drop(stmt);
    attach_collection_movies(conn, std::slice::from_mut(&mut col))?;
    Ok(Some(col))
}

fn upsert_quality_profile_tx(
    conn: &Connection,
    input: &SaveQualityProfile,
) -> Result<QualityProfileRecord, DbError> {
    let name = input.name.trim();
    if name.is_empty() {
        return Err(CoreError::invalid("quality profile name cannot be empty").into());
    }
    if input.items.is_empty() {
        return Err(CoreError::invalid("quality profile must allow at least one quality").into());
    }
    validate_json_text(&input.rules_json, "quality_profiles.rules_json")?;
    let items_json = encode_string_list(&input.items)?;
    let ts = now().millis();
    if input.is_default {
        conn.execute("UPDATE quality_profiles SET is_default = 0", [])?;
    }
    let existing = match input.id {
        Some(id) if id > 0 => fetch_quality_profile(conn, id)?,
        _ => None,
    };
    let target_id = if let Some(found) = existing {
        conn.execute(
            "UPDATE quality_profiles
             SET kind = ?2, name = ?3, cutoff_quality = ?4, upgrade_allowed = ?5,
                 items_json = ?6, rules_json = ?7, is_default = ?8, updated_at = ?9
             WHERE id = ?1",
            params![
                found.id,
                input.kind.as_str(),
                name,
                input.cutoff_quality,
                i64::from(input.upgrade_allowed),
                items_json,
                input.rules_json,
                i64::from(input.is_default),
                ts
            ],
        )?;
        found.id
    } else {
        conn.execute(
            "INSERT INTO quality_profiles
                 (kind, name, cutoff_quality, upgrade_allowed, items_json, rules_json,
                  is_default, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?8)",
            params![
                input.kind.as_str(),
                name,
                input.cutoff_quality,
                i64::from(input.upgrade_allowed),
                items_json,
                input.rules_json,
                i64::from(input.is_default),
                ts
            ],
        )?;
        conn.last_insert_rowid()
    };
    fetch_quality_profile(conn, target_id)?
        .ok_or_else(|| CoreError::permanent("saved quality profile missing").into())
}

impl SqliteEmbeddedLibraryRepo {
    // --- Root folders ----------------------------------------------------

    pub async fn list_root_folders(
        &self,
        kind: Option<CatalogMediaKind>,
    ) -> Result<Vec<RootFolderRecord>, CoreError> {
        self.store
            .run(move |conn| {
                let mut out = Vec::new();
                if let Some(k) = kind {
                    let mut stmt = conn.prepare(
                        "SELECT id, kind, path, created_at FROM library_root_folders
                         WHERE kind = ?1 ORDER BY id ASC",
                    )?;
                    let mut rows = stmt.query([k.as_str()])?;
                    while let Some(row) = rows.next()? {
                        out.push(read_root_folder(row)?);
                    }
                } else {
                    let mut stmt = conn.prepare(
                        "SELECT id, kind, path, created_at FROM library_root_folders
                         ORDER BY id ASC",
                    )?;
                    let mut rows = stmt.query([])?;
                    while let Some(row) = rows.next()? {
                        out.push(read_root_folder(row)?);
                    }
                }
                Ok(out)
            })
            .await
    }

    pub async fn root_folder_by_id(&self, id: i64) -> Result<Option<RootFolderRecord>, CoreError> {
        self.store
            .run(move |conn| {
                let mut stmt = conn.prepare(
                    "SELECT id, kind, path, created_at FROM library_root_folders WHERE id = ?1",
                )?;
                let mut rows = stmt.query([id])?;
                match rows.next()? {
                    Some(row) => Ok(Some(read_root_folder(row)?)),
                    None => Ok(None),
                }
            })
            .await
    }

    pub async fn add_root_folder(
        &self,
        kind: CatalogMediaKind,
        path: &str,
    ) -> Result<RootFolderRecord, CoreError> {
        let trimmed = path.trim().to_owned();
        if trimmed.is_empty() {
            return Err(CoreError::invalid("root folder path cannot be empty"));
        }
        self.store
            .tx(move |tx| {
                let mut stmt = tx.prepare(
                    "SELECT id, kind, path, created_at FROM library_root_folders WHERE path = ?1",
                )?;
                let mut rows = stmt.query([&trimmed])?;
                if let Some(row) = rows.next()? {
                    let existing = read_root_folder(row)?;
                    if existing.kind != kind {
                        return Err(CoreError::invalid(format!(
                            "root folder {} is already registered for {}",
                            trimmed,
                            existing.kind.as_str()
                        ))
                        .into());
                    }
                    return Ok(existing);
                }
                drop(rows);
                drop(stmt);
                let ts = now().millis();
                tx.execute(
                    "INSERT INTO library_root_folders (kind, path, created_at) VALUES (?1, ?2, ?3)",
                    params![kind.as_str(), trimmed, ts],
                )?;
                let id = tx.last_insert_rowid();
                Ok(RootFolderRecord {
                    id,
                    kind,
                    path: trimmed,
                    created_at: Timestamp(ts),
                })
            })
            .await
    }

    pub async fn remove_root_folder(&self, id: i64) -> Result<(), CoreError> {
        self.store
            .tx(move |tx| {
                let in_use: i64 = tx.query_row(
                    "SELECT (SELECT COUNT(*) FROM library_movies WHERE root_folder_id = ?1)
                          + (SELECT COUNT(*) FROM library_series WHERE root_folder_id = ?1)",
                    [id],
                    |row| row.get(0),
                )?;
                if in_use > 0 {
                    return Err(CoreError::invalid(format!(
                        "root folder {id} is still used by {in_use} library item(s)"
                    ))
                    .into());
                }
                let changed = tx.execute("DELETE FROM library_root_folders WHERE id = ?1", [id])?;
                if changed == 0 {
                    return Err(CoreError::not_found(format!("root folder {id}")).into());
                }
                Ok(())
            })
            .await
    }

    // --- Quality profiles ------------------------------------------------

    pub async fn list_quality_profiles(
        &self,
        kind: Option<CatalogMediaKind>,
    ) -> Result<Vec<QualityProfileRecord>, CoreError> {
        self.store
            .run(move |conn| {
                let mut out = Vec::new();
                if let Some(k) = kind {
                    let mut stmt = conn.prepare(
                        "SELECT id, kind, name, cutoff_quality, upgrade_allowed, items_json,
                                rules_json, is_default, created_at, updated_at
                         FROM quality_profiles
                         WHERE kind IN (?1, 'any')
                         ORDER BY id ASC",
                    )?;
                    let mut rows = stmt.query([k.as_str()])?;
                    while let Some(row) = rows.next()? {
                        out.push(read_quality_profile(row)?);
                    }
                } else {
                    let mut stmt = conn.prepare(
                        "SELECT id, kind, name, cutoff_quality, upgrade_allowed, items_json,
                                rules_json, is_default, created_at, updated_at
                         FROM quality_profiles ORDER BY id ASC",
                    )?;
                    let mut rows = stmt.query([])?;
                    while let Some(row) = rows.next()? {
                        out.push(read_quality_profile(row)?);
                    }
                }
                Ok(out)
            })
            .await
    }

    pub async fn quality_profile_by_id(
        &self,
        id: i64,
    ) -> Result<Option<QualityProfileRecord>, CoreError> {
        self.store
            .run(move |conn| fetch_quality_profile(conn, id))
            .await
    }

    pub async fn default_quality_profile(
        &self,
        kind: CatalogMediaKind,
    ) -> Result<Option<QualityProfileRecord>, CoreError> {
        self.store
            .run(move |conn| {
                let mut stmt = conn.prepare(
                    "SELECT id, kind, name, cutoff_quality, upgrade_allowed, items_json,
                            rules_json, is_default, created_at, updated_at
                     FROM quality_profiles
                     WHERE kind IN (?1, 'any')
                     ORDER BY is_default DESC, id ASC LIMIT 1",
                )?;
                let mut rows = stmt.query([kind.as_str()])?;
                match rows.next()? {
                    Some(row) => Ok(Some(read_quality_profile(row)?)),
                    None => Ok(None),
                }
            })
            .await
    }

    pub async fn save_quality_profile(
        &self,
        input: &SaveQualityProfile,
    ) -> Result<QualityProfileRecord, CoreError> {
        let input = input.clone();
        self.store
            .tx(move |tx| upsert_quality_profile_tx(tx, &input))
            .await
    }

    pub async fn delete_quality_profile(&self, id: i64) -> Result<(), CoreError> {
        self.store
            .tx(move |tx| {
                let in_use: i64 = tx.query_row(
                    "SELECT (SELECT COUNT(*) FROM library_movies WHERE quality_profile_id = ?1)
                          + (SELECT COUNT(*) FROM library_series WHERE quality_profile_id = ?1)",
                    [id],
                    |row| row.get(0),
                )?;
                if in_use > 0 {
                    return Err(CoreError::invalid(format!(
                        "quality profile {id} cannot be deleted because it is used by {in_use} title(s)"
                    ))
                    .into());
                }
                let changed = tx.execute("DELETE FROM quality_profiles WHERE id = ?1", [id])?;
                if changed == 0 {
                    return Err(CoreError::not_found(format!("quality profile {id}")).into());
                }
                Ok(())
            })
            .await
    }

    // --- Delay profiles --------------------------------------------------

    pub async fn list_delay_profiles(&self) -> Result<Vec<DelayProfileRecord>, CoreError> {
        self.store
            .run(|conn| {
                let mut stmt = conn.prepare(
                    "SELECT id, name, preferred_protocol, delay_seconds, created_at, updated_at
                     FROM delay_profiles ORDER BY id ASC",
                )?;
                let mut rows = stmt.query([])?;
                let mut out = Vec::new();
                while let Some(row) = rows.next()? {
                    out.push(read_delay_profile(row)?);
                }
                Ok(out)
            })
            .await
    }

    pub async fn delay_profile_by_id(
        &self,
        id: i64,
    ) -> Result<Option<DelayProfileRecord>, CoreError> {
        self.store
            .run(move |conn| fetch_delay_profile(conn, id))
            .await
    }

    pub async fn save_delay_profile(
        &self,
        input: &SaveDelayProfile,
    ) -> Result<DelayProfileRecord, CoreError> {
        let name = input.name.trim().to_owned();
        if name.is_empty() {
            return Err(CoreError::invalid("delay profile name cannot be empty"));
        }
        let delay = i64::try_from(input.delay_seconds)
            .map_err(|_| CoreError::invalid("delay_seconds out of range"))?;
        let proto = input.preferred_protocol.trim().to_owned();
        let id_opt = input.id;
        self.store
            .tx(move |tx| {
                let ts = now().millis();
                let existing = match id_opt {
                    Some(id) if id > 0 => fetch_delay_profile(tx, id)?,
                    _ => None,
                };
                let target_id = if let Some(found) = existing {
                    tx.execute(
                        "UPDATE delay_profiles
                         SET name = ?2, preferred_protocol = ?3, delay_seconds = ?4, updated_at = ?5
                         WHERE id = ?1",
                        params![found.id, name, proto, delay, ts],
                    )?;
                    found.id
                } else {
                    tx.execute(
                        "INSERT INTO delay_profiles
                             (name, preferred_protocol, delay_seconds, created_at, updated_at)
                         VALUES (?1, ?2, ?3, ?4, ?4)",
                        params![name, proto, delay, ts],
                    )?;
                    tx.last_insert_rowid()
                };
                fetch_delay_profile(tx, target_id)?
                    .ok_or_else(|| CoreError::permanent("saved delay profile missing").into())
            })
            .await
    }

    pub async fn delete_delay_profile(&self, id: i64) -> Result<(), CoreError> {
        self.store
            .run(move |conn| {
                let changed = conn.execute("DELETE FROM delay_profiles WHERE id = ?1", [id])?;
                if changed == 0 {
                    return Err(CoreError::not_found(format!("delay profile {id}")).into());
                }
                Ok(())
            })
            .await
    }

    // --- Tags ------------------------------------------------------------

    pub async fn list_tags(&self) -> Result<Vec<TagRecord>, CoreError> {
        self.store
            .run(|conn| {
                let mut stmt =
                    conn.prepare("SELECT id, label, created_at FROM library_tags ORDER BY id ASC")?;
                let rows = stmt.query_map([], read_tag)?;
                Ok(rows.collect::<Result<Vec<_>, _>>()?)
            })
            .await
    }

    pub async fn add_tag(&self, label: &str) -> Result<TagRecord, CoreError> {
        let trimmed = label.trim().to_owned();
        if trimmed.is_empty() {
            return Err(CoreError::invalid("tag label cannot be empty"));
        }
        self.store
            .tx(move |tx| {
                if let Some(existing) = tx
                    .query_row(
                        "SELECT id, label, created_at FROM library_tags WHERE label = ?1",
                        [&trimmed],
                        read_tag,
                    )
                    .optional()?
                {
                    return Ok(existing);
                }
                let ts = now().millis();
                tx.execute(
                    "INSERT INTO library_tags (label, created_at) VALUES (?1, ?2)",
                    params![trimmed, ts],
                )?;
                Ok(TagRecord {
                    id: tx.last_insert_rowid(),
                    label: trimmed,
                    created_at: Timestamp(ts),
                })
            })
            .await
    }

    pub async fn rename_tag(&self, id: i64, label: &str) -> Result<TagRecord, CoreError> {
        let trimmed = label.trim().to_owned();
        if trimmed.is_empty() {
            return Err(CoreError::invalid("tag label cannot be empty"));
        }
        self.store
            .tx(move |tx| {
                let changed = tx.execute(
                    "UPDATE library_tags SET label = ?2 WHERE id = ?1",
                    params![id, trimmed],
                )?;
                if changed == 0 {
                    return Err(CoreError::not_found(format!("tag {id}")).into());
                }
                Ok(tx.query_row(
                    "SELECT id, label, created_at FROM library_tags WHERE id = ?1",
                    [id],
                    read_tag,
                )?)
            })
            .await
    }

    pub async fn remove_tag(&self, id: i64) -> Result<(), CoreError> {
        self.store
            .run(move |conn| {
                let changed = conn.execute("DELETE FROM library_tags WHERE id = ?1", [id])?;
                if changed == 0 {
                    return Err(CoreError::not_found(format!("tag {id}")).into());
                }
                Ok(())
            })
            .await
    }

    // --- Collections -----------------------------------------------------

    pub async fn list_collections(&self) -> Result<Vec<CollectionRecord>, CoreError> {
        self.store
            .run(|conn| {
                let mut stmt = conn.prepare(
                    "SELECT id, tmdb_id, title, monitored, root_folder_id, quality_profile_id,
                            overview, poster, updated_at
                     FROM library_collections ORDER BY title COLLATE NOCASE ASC, id ASC",
                )?;
                let mut rows = stmt.query([])?;
                let mut out = Vec::new();
                while let Some(row) = rows.next()? {
                    out.push(read_collection_base(row)?);
                }
                drop(rows);
                drop(stmt);
                attach_collection_movies(conn, &mut out)?;
                Ok(out)
            })
            .await
    }

    pub async fn collection_by_id(&self, id: i64) -> Result<Option<CollectionRecord>, CoreError> {
        self.store.run(move |conn| fetch_collection(conn, id)).await
    }

    pub async fn collection_by_tmdb_id(
        &self,
        tmdb_id: u32,
    ) -> Result<Option<CollectionRecord>, CoreError> {
        self.store
            .run(move |conn| {
                let id_opt: Option<i64> = conn
                    .query_row(
                        "SELECT id FROM library_collections WHERE tmdb_id = ?1",
                        [i64::from(tmdb_id)],
                        |row| row.get(0),
                    )
                    .optional()?;
                match id_opt {
                    Some(id) => fetch_collection(conn, id),
                    None => Ok(None),
                }
            })
            .await
    }

    pub async fn upsert_collection(
        &self,
        input: &UpsertCollection,
    ) -> Result<CollectionRecord, CoreError> {
        let input = input.clone();
        self.store
            .tx(move |tx| {
                let ts = now().millis();
                tx.execute(
                    "INSERT INTO library_collections
                         (tmdb_id, title, monitored, root_folder_id, quality_profile_id,
                          overview, poster, updated_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                     ON CONFLICT (tmdb_id) DO UPDATE SET
                         title = excluded.title,
                         monitored = excluded.monitored,
                         root_folder_id = COALESCE(excluded.root_folder_id, library_collections.root_folder_id),
                         quality_profile_id = COALESCE(excluded.quality_profile_id, library_collections.quality_profile_id),
                         overview = COALESCE(excluded.overview, library_collections.overview),
                         poster = COALESCE(excluded.poster, library_collections.poster),
                         updated_at = excluded.updated_at",
                    params![
                        i64::from(input.tmdb_id),
                        input.title,
                        i64::from(input.monitored),
                        input.root_folder_id,
                        input.quality_profile_id,
                        input.overview,
                        input.poster,
                        ts
                    ],
                )?;
                let id: i64 = tx.query_row(
                    "SELECT id FROM library_collections WHERE tmdb_id = ?1",
                    [i64::from(input.tmdb_id)],
                    |row| row.get(0),
                )?;
                fetch_collection(tx, id)?
                    .ok_or_else(|| CoreError::permanent("upserted collection missing").into())
            })
            .await
    }

    pub async fn update_collection(
        &self,
        id: i64,
        title: &str,
        monitored: bool,
        root_folder_id: Option<i64>,
        quality_profile_id: Option<i64>,
    ) -> Result<CollectionRecord, CoreError> {
        let title = title.to_owned();
        self.store
            .tx(move |tx| {
                let ts = now().millis();
                let changed = tx.execute(
                    "UPDATE library_collections
                     SET title = ?2, monitored = ?3, root_folder_id = ?4,
                         quality_profile_id = ?5, updated_at = ?6
                     WHERE id = ?1",
                    params![
                        id,
                        title,
                        i64::from(monitored),
                        root_folder_id,
                        quality_profile_id,
                        ts
                    ],
                )?;
                if changed == 0 {
                    return Err(CoreError::not_found(format!("collection {id}")).into());
                }
                fetch_collection(tx, id)?
                    .ok_or_else(|| CoreError::permanent("updated collection missing").into())
            })
            .await
    }

    pub async fn bulk_set_collections_monitored(
        &self,
        ids: &[i64],
        monitored: bool,
    ) -> Result<usize, CoreError> {
        if ids.is_empty() {
            return Ok(0);
        }
        let ids = ids.to_vec();
        self.store
            .tx(move |tx| {
                let ts = now().millis();
                let mut total = 0usize;
                for id in ids {
                    total += tx.execute(
                        "UPDATE library_collections SET monitored = ?2, updated_at = ?3 WHERE id = ?1",
                        params![id, i64::from(monitored), ts],
                    )?;
                }
                Ok(total)
            })
            .await
    }
}
