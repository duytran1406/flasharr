//! Time and id generation, so app services are deterministic under test.

use crate::domain::time::Timestamp;

/// The current time.
pub trait Clock: Send + Sync {
    fn now(&self) -> Timestamp;
}

/// New unique ids for acquisitions, searches and candidates.
pub trait IdGenerator: Send + Sync {
    /// A new id, unique for the life of the database. Not secret and not guessable
    /// enough to be used as a credential.
    fn new_id(&self) -> String;
}
