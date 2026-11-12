//! Mapping database failures to [`CoreError`] without leaking values.

use flasharr_core::domain::CoreError;
use rusqlite::ErrorCode;

/// The error a closure passed to [`crate::Store::run`] returns: either a SQLite
/// failure or a core error raised on purpose (for example "a user exists").
#[derive(Debug)]
pub enum DbError {
    Sql(rusqlite::Error),
    Core(CoreError),
}

impl From<rusqlite::Error> for DbError {
    fn from(error: rusqlite::Error) -> Self {
        Self::Sql(error)
    }
}

impl From<CoreError> for DbError {
    fn from(error: CoreError) -> Self {
        Self::Core(error)
    }
}

impl DbError {
    /// The core error to hand to callers.
    pub fn into_core(self) -> CoreError {
        match self {
            Self::Sql(error) => sql_error(&error),
            Self::Core(error) => error,
        }
    }
}

/// Busy or locked is transient; everything else is permanent. The message names
/// the kind of failure only, never SQL text or bound values.
pub(crate) fn sql_error(error: &rusqlite::Error) -> CoreError {
    tracing::debug!(%error, "database error");
    match error {
        rusqlite::Error::SqliteFailure(failure, _)
            if matches!(
                failure.code,
                ErrorCode::DatabaseBusy | ErrorCode::DatabaseLocked
            ) =>
        {
            CoreError::transient("the database is busy")
        }
        rusqlite::Error::SqliteFailure(failure, _) => {
            CoreError::permanent(format!("database error: {:?}", failure.code))
        }
        rusqlite::Error::QueryReturnedNoRows => CoreError::permanent("database error: no rows"),
        rusqlite::Error::FromSqlConversionFailure(..) | rusqlite::Error::InvalidColumnType(..) => {
            CoreError::permanent("database error: unexpected column value")
        }
        _ => CoreError::permanent("database error"),
    }
}

pub(crate) fn pool_error(error: &r2d2::Error) -> CoreError {
    tracing::warn!(%error, "no database connection available");
    CoreError::transient("no database connection available")
}

pub(crate) fn join_error(error: &tokio::task::JoinError) -> CoreError {
    tracing::error!(%error, "database task did not finish");
    CoreError::permanent("database task did not finish")
}

#[cfg(test)]
mod tests {
    use flasharr_core::domain::ErrorClass;
    use rusqlite::ffi;

    use super::*;

    fn failure(code: i32) -> rusqlite::Error {
        rusqlite::Error::SqliteFailure(ffi::Error::new(code), Some("detail".into()))
    }

    #[test]
    fn busy_and_locked_are_transient() {
        for code in [ffi::SQLITE_BUSY, ffi::SQLITE_LOCKED] {
            assert_eq!(sql_error(&failure(code)).class(), &ErrorClass::Transient);
        }
    }

    #[test]
    fn other_failures_are_permanent_and_carry_no_detail() {
        let error = sql_error(&failure(ffi::SQLITE_CONSTRAINT));
        assert_eq!(error.class(), &ErrorClass::Permanent);
        assert!(!error.message().contains("detail"));
        let error = DbError::from(rusqlite::Error::QueryReturnedNoRows).into_core();
        assert_eq!(error.class(), &ErrorClass::Permanent);
    }

    #[test]
    fn core_errors_pass_through() {
        let error = DbError::from(CoreError::invalid("a user exists")).into_core();
        assert_eq!(error.class(), &ErrorClass::Invalid);
        assert_eq!(error.message(), "a user exists");
    }
}
