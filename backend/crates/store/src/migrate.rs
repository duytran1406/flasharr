//! Numbered SQL migrations embedded in the binary (`adr/0002`).

use std::fmt::Write;

use flasharr_core::domain::CoreError;
use rusqlite::{params, Connection};
use sha2::{Digest, Sha256};

use crate::{error::DbError, pool::now};

/// One schema change. Applied files are never edited.
#[derive(Debug, Clone, Copy)]
pub struct Migration {
    pub version: u32,
    pub name: &'static str,
    pub sql: &'static str,
}

/// Every migration of this build, in order.
pub static MIGRATIONS: &[Migration] = &[
    Migration {
        version: 1,
        name: "init",
        sql: include_str!("../migrations/0001_init.sql"),
    },
    Migration {
        version: 2,
        name: "acquisitions",
        sql: include_str!("../migrations/0002_acquisitions.sql"),
    },
    Migration {
        version: 3,
        name: "catalog",
        sql: include_str!("../migrations/0003_catalog.sql"),
    },
    Migration {
        version: 4,
        name: "metadata_cache",
        sql: include_str!("../migrations/0004_metadata_cache.sql"),
    },
    Migration {
        version: 5,
        name: "acquisition_batches",
        sql: include_str!("../migrations/0005_acquisition_batches.sql"),
    },
    Migration {
        version: 6,
        name: "embedded_arr",
        sql: include_str!("../migrations/0006_embedded_arr.sql"),
    },
    Migration {
        version: 7,
        name: "file_lifecycle",
        sql: include_str!("../migrations/0007_file_lifecycle.sql"),
    },
    Migration {
        version: 8,
        name: "user_roles",
        sql: include_str!("../migrations/0008_user_roles.sql"),
    },
    Migration {
        version: 9,
        name: "dubbing_webhook_outbox",
        sql: include_str!("../migrations/0009_dubbing_webhook_outbox.sql"),
    },
];

const CREATE_TABLE: &str = "CREATE TABLE IF NOT EXISTS schema_migrations (
    version    INTEGER PRIMARY KEY,
    name       TEXT    NOT NULL,
    checksum   TEXT    NOT NULL,
    applied_at INTEGER NOT NULL
) STRICT";

/// Applies every migration not yet recorded, each in its own transaction, and
/// returns how many were applied.
///
/// Refuses to continue when the database records a version this build does
/// not know (a newer binary wrote it) or when an applied migration's text
/// changed since it was applied.
pub(crate) fn migrate(conn: &mut Connection, migrations: &[Migration]) -> Result<usize, DbError> {
    check_order(migrations)?;
    conn.execute_batch(CREATE_TABLE)?;
    let applied = applied_versions(conn)?;
    for (version, checksum) in &applied {
        let known = migrations
            .iter()
            .find(|migration| migration.version == *version);
        match known {
            None => {
                return Err(CoreError::permanent(format!(
                    "the database has migration {version}, which this build does not know; \
                     an older build cannot open a newer database"
                ))
                .into())
            }
            Some(migration) if checksum_of(migration.sql) != *checksum => {
                return Err(CoreError::permanent(format!(
                    "migration {version} ({}) changed after it was applied",
                    migration.name
                ))
                .into())
            }
            Some(_) => {}
        }
    }
    let mut count = 0;
    for migration in migrations {
        if applied
            .iter()
            .any(|(version, _)| *version == migration.version)
        {
            continue;
        }
        apply(conn, migration)?;
        count += 1;
    }
    Ok(count)
}

fn apply(conn: &mut Connection, migration: &Migration) -> Result<(), DbError> {
    let tx = conn.transaction()?;
    tx.execute_batch(migration.sql).map_err(|error| {
        tracing::error!(%error, version = migration.version, "migration failed");
        CoreError::permanent(format!(
            "migration {} ({}) failed",
            migration.version, migration.name
        ))
    })?;
    tx.execute(
        "INSERT INTO schema_migrations (version, name, checksum, applied_at) VALUES (?1, ?2, ?3, ?4)",
        params![migration.version, migration.name, checksum_of(migration.sql), now().millis()],
    )?;
    tx.commit()?;
    tracing::info!(
        version = migration.version,
        name = migration.name,
        "migration applied"
    );
    Ok(())
}

fn applied_versions(conn: &Connection) -> Result<Vec<(u32, String)>, DbError> {
    let mut statement =
        conn.prepare("SELECT version, checksum FROM schema_migrations ORDER BY version")?;
    let rows = statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}

fn check_order(migrations: &[Migration]) -> Result<(), CoreError> {
    let ordered = migrations.windows(2).all(|pair| match pair {
        [first, second] => first.version < second.version,
        _ => true,
    });
    if ordered && migrations.first().is_none_or(|first| first.version > 0) {
        Ok(())
    } else {
        Err(CoreError::permanent(
            "migrations must have increasing versions starting above 0",
        ))
    }
}

fn checksum_of(sql: &str) -> String {
    let digest = Sha256::digest(sql.as_bytes());
    digest
        .iter()
        .fold(String::with_capacity(64), |mut out, byte| {
            let _ = write!(out, "{byte:02x}");
            out
        })
}

/// The recorded version of a migration, if applied. For tests.
#[cfg(test)]
pub(crate) fn recorded(conn: &Connection, version: u32) -> Option<String> {
    use rusqlite::OptionalExtension;
    conn.query_row(
        "SELECT name FROM schema_migrations WHERE version = ?1",
        [version],
        |row| row.get(0),
    )
    .optional()
    .ok()
    .flatten()
}

#[cfg(test)]
mod tests {
    use flasharr_core::domain::ErrorClass;

    use super::*;

    fn open() -> (tempfile::TempDir, Connection) {
        let dir = tempfile::tempdir().unwrap();
        let conn = Connection::open(dir.path().join("t.db")).unwrap();
        (dir, conn)
    }

    fn table_exists(conn: &Connection, name: &str) -> bool {
        conn.query_row(
            "SELECT count(*) FROM sqlite_master WHERE type = 'table' AND name = ?1",
            [name],
            |row| row.get::<_, i64>(0),
        )
        .unwrap()
            == 1
    }

    fn error_of(result: Result<usize, DbError>) -> CoreError {
        result.unwrap_err().into_core()
    }

    #[test]
    fn migrates_from_empty_then_is_a_no_op() {
        let (_dir, mut conn) = open();
        assert_eq!(migrate(&mut conn, MIGRATIONS).unwrap(), MIGRATIONS.len());
        for table in [
            "users",
            "sessions",
            "settings",
            "secrets",
            "plugin_instances",
            "acquisitions",
            "acquisition_files",
        ] {
            assert!(table_exists(&conn, table), "{table}");
        }
        assert!(!table_exists(&conn, "api_keys"));
        assert_eq!(recorded(&conn, 1).as_deref(), Some("init"));
        assert_eq!(recorded(&conn, 2).as_deref(), Some("acquisitions"));
        assert_eq!(recorded(&conn, 6).as_deref(), Some("embedded_arr"));
        assert!(table_exists(&conn, "library_movies"));
        assert!(table_exists(&conn, "library_subtitles"));
        assert_eq!(migrate(&mut conn, MIGRATIONS).unwrap(), 0);
    }

    #[test]
    fn a_failing_migration_rolls_back_and_is_not_recorded() {
        static BROKEN: &[Migration] = &[Migration {
            version: 1,
            name: "broken",
            sql: "CREATE TABLE half (id INTEGER); THIS IS NOT SQL;",
        }];
        let (_dir, mut conn) = open();
        let error = error_of(migrate(&mut conn, BROKEN));
        assert_eq!(error.class(), &ErrorClass::Permanent);
        assert!(!table_exists(&conn, "half"));
        assert_eq!(recorded(&conn, 1), None);
    }

    #[test]
    fn a_changed_migration_is_refused() {
        static CHANGED: &[Migration] = &[Migration {
            version: 1,
            name: "init",
            sql: "CREATE TABLE something_else (id INTEGER);",
        }];
        let (_dir, mut conn) = open();
        migrate(&mut conn, MIGRATIONS).unwrap();
        let error = error_of(migrate(&mut conn, CHANGED));
        assert!(
            error.message().contains("changed after it was applied"),
            "{error}"
        );
    }

    #[test]
    fn an_unknown_version_in_the_database_is_refused() {
        // A build newer than this one: every migration of this build, then one
        // with a version this build does not have.
        static NEWER: &[Migration] = &[
            MIGRATIONS[0],
            MIGRATIONS[1],
            Migration {
                version: 999,
                name: "later",
                sql: "CREATE TABLE later (id INTEGER);",
            },
        ];
        let (_dir, mut conn) = open();
        migrate(&mut conn, NEWER).unwrap();
        let error = error_of(migrate(&mut conn, MIGRATIONS));
        assert!(error.message().contains("does not know"), "{error}");
    }

    #[test]
    fn out_of_order_migrations_are_refused() {
        static UNORDERED: &[Migration] = &[
            Migration {
                version: 2,
                name: "b",
                sql: "",
            },
            Migration {
                version: 1,
                name: "a",
                sql: "",
            },
        ];
        let (_dir, mut conn) = open();
        assert!(migrate(&mut conn, UNORDERED).is_err());
    }
}
