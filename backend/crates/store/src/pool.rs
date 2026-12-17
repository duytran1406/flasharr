//! The connection pool and the only way to reach a connection.

use std::{
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use flasharr_core::domain::{CoreError, Timestamp};
use r2d2::Pool;
use r2d2_sqlite::SqliteConnectionManager;
use rusqlite::{Connection, Transaction, TransactionBehavior};

use crate::{
    error::{join_error, pool_error, DbError},
    migrate::{migrate, Migration, MIGRATIONS},
};

const DATABASE_FILE: &str = "flasharr.db";
const POOL_SIZE: u32 = 16;
const BUSY_TIMEOUT: Duration = Duration::from_secs(5);

/// The database. Cheap to clone; clones share one pool.
#[derive(Clone, Debug)]
pub struct Store {
    pool: Pool<SqliteConnectionManager>,
}

impl Store {
    /// Opens `data_dir/flasharr.db`, creating the directory and file if needed,
    /// and applies every pending migration.
    pub async fn open(data_dir: &Path) -> Result<Self, CoreError> {
        Self::open_with(data_dir.join(DATABASE_FILE), MIGRATIONS).await
    }

    /// Opens a database file with a given list of migrations. For tests.
    pub async fn open_with(
        path: PathBuf,
        migrations: &'static [Migration],
    ) -> Result<Self, CoreError> {
        tokio::task::spawn_blocking(move || open_blocking(&path, migrations))
            .await
            .map_err(|error| join_error(&error))?
    }

    /// Runs `f` with a pooled connection on a blocking thread.
    pub async fn run<T, F>(&self, f: F) -> Result<T, CoreError>
    where
        T: Send + 'static,
        F: FnOnce(&mut Connection) -> Result<T, DbError> + Send + 'static,
    {
        let pool = self.pool.clone();
        tokio::task::spawn_blocking(move || {
            let mut conn = pool.get().map_err(|error| pool_error(&error))?;
            f(&mut conn).map_err(DbError::into_core)
        })
        .await
        .map_err(|error| join_error(&error))?
    }

    /// Runs `f` inside an immediate transaction on a blocking thread. The
    /// transaction commits when `f` returns `Ok` and rolls back otherwise.
    pub async fn tx<T, F>(&self, f: F) -> Result<T, CoreError>
    where
        T: Send + 'static,
        F: FnOnce(&Transaction<'_>) -> Result<T, DbError> + Send + 'static,
    {
        self.run(move |conn| {
            let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let value = f(&tx)?;
            tx.commit()?;
            Ok(value)
        })
        .await
    }
}

fn open_blocking(path: &Path, migrations: &[Migration]) -> Result<Store, CoreError> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|error| {
            tracing::error!(%error, dir = %parent.display(), "cannot create the data directory");
            CoreError::permanent("cannot create the data directory")
        })?;
    }
    // Switch the file to WAL once, before the pool opens several connections at
    // the same time. WAL is stored in the file, so the per-connection setting is
    // then a no-op; without this, connections racing to switch a new file log
    // "database is locked" (seen on first start, 2026-11-12).
    Connection::open(path)
        .and_then(|mut conn| configure_connection(&mut conn))
        .map_err(|error| {
            tracing::error!(%error, path = %path.display(), "cannot open the database");
            CoreError::permanent("cannot open the database")
        })?;
    let manager = SqliteConnectionManager::file(path).with_init(configure_connection);
    let pool = Pool::builder()
        .max_size(POOL_SIZE)
        .build(manager)
        .map_err(|error| pool_error(&error))?;
    let mut conn = pool.get().map_err(|error| pool_error(&error))?;
    let applied = migrate(&mut conn, migrations).map_err(DbError::into_core)?;
    tracing::info!(applied, path = %path.display(), "database ready");
    drop(conn);
    Ok(Store { pool })
}

/// Runs on every new connection: WAL journal, `synchronous = NORMAL` (crash-safe
/// for WAL without blocking every reader/writer burst on a full disk flush
/// barrier), foreign keys and a busy timeout.
fn configure_connection(conn: &mut Connection) -> Result<(), rusqlite::Error> {
    conn.busy_timeout(BUSY_TIMEOUT)?;
    let mode: String =
        conn.pragma_update_and_check(None, "journal_mode", "WAL", |row| row.get(0))?;
    if !mode.eq_ignore_ascii_case("wal") {
        tracing::warn!(%mode, "SQLite did not switch to WAL journal mode");
    }
    conn.pragma_update(None, "synchronous", "NORMAL")?;
    conn.pragma_update(None, "foreign_keys", true)?;
    Ok(())
}

/// The current time, for `updated_at` columns the ports do not pass in.
pub(crate) fn now() -> Timestamp {
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| i64::try_from(elapsed.as_millis()).unwrap_or(i64::MAX))
        .unwrap_or(0);
    Timestamp(millis)
}

#[cfg(test)]
mod tests {
    use flasharr_core::domain::ErrorClass;

    use super::*;

    #[tokio::test]
    async fn every_connection_has_wal_and_foreign_keys() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path()).await.unwrap();
        let (mode, keys): (String, i64) = store
            .run(|conn| {
                let mode = conn.query_row("PRAGMA journal_mode", [], |row| row.get(0))?;
                let keys = conn.query_row("PRAGMA foreign_keys", [], |row| row.get(0))?;
                Ok((mode, keys))
            })
            .await
            .unwrap();
        assert_eq!(mode.to_ascii_lowercase(), "wal");
        assert_eq!(keys, 1);
        assert!(dir.path().join("flasharr.db").exists());
    }

    #[tokio::test]
    async fn a_failing_transaction_rolls_back() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path()).await.unwrap();
        let result: Result<(), CoreError> = store
            .tx(|tx| {
                tx.execute("INSERT INTO settings VALUES ('a', '{}', 1)", [])?;
                Err(CoreError::invalid("stop").into())
            })
            .await;
        assert_eq!(result.unwrap_err().class(), &ErrorClass::Invalid);
        let count: i64 = store
            .run(|conn| Ok(conn.query_row("SELECT count(*) FROM settings", [], |row| row.get(0))?))
            .await
            .unwrap();
        assert_eq!(count, 0);
    }

    #[test]
    fn now_is_after_2026() {
        assert!(now().millis() > 1_767_225_600_000);
    }
}
