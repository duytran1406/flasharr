//! Identifier newtypes. Each wraps a non-empty string so ids of different kinds
//! cannot be mixed up.

use std::fmt;

use serde::{Deserialize, Serialize};

use super::error::CoreError;

macro_rules! string_id {
    ($(#[$doc:meta])* $name:ident) => {
        $(#[$doc])*
        #[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
        #[serde(try_from = "String", into = "String")]
        pub struct $name(String);

        impl $name {
            /// Builds the id, rejecting an empty or whitespace-only value.
            pub fn new(value: impl Into<String>) -> Result<Self, CoreError> {
                let value = value.into();
                if value.trim().is_empty() {
                    return Err(CoreError::invalid(concat!(stringify!($name), " must not be empty")));
                }
                Ok(Self(value))
            }

            /// The id as a string slice.
            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(&self.0)
            }
        }

        impl TryFrom<String> for $name {
            type Error = CoreError;
            fn try_from(value: String) -> Result<Self, Self::Error> {
                Self::new(value)
            }
        }

        impl From<$name> for String {
            fn from(id: $name) -> Self {
                id.0
            }
        }
    };
}

string_id!(
    /// One acquisition, for its whole life.
    AcquisitionId
);
string_id!(
    /// A configured search source instance (for example one Stremio add-on).
    SourceId
);
string_id!(
    /// A configured provider instance: a file host or debrid account.
    ProviderId
);
string_id!(
    /// A configured download client instance: the internal engine or one qBittorrent server.
    ClientId
);
string_id!(
    /// One candidate within a search session.
    CandidateId
);
string_id!(
    /// One search session.
    SearchId
);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::ErrorClass;

    #[test]
    fn empty_ids_are_rejected() {
        for value in ["", "   "] {
            let error = SourceId::new(value).unwrap_err();
            assert_eq!(error.class(), &ErrorClass::Invalid);
        }
    }

    #[test]
    fn ids_round_trip_through_serde_as_plain_strings() {
        let id = ClientId::new("qbit-main").unwrap();
        let json = serde_json::to_string(&id).unwrap();
        assert_eq!(json, "\"qbit-main\"");
        let back: ClientId = serde_json::from_str(&json).unwrap();
        assert_eq!(back, id);
        assert!(serde_json::from_str::<ClientId>("\"\"").is_err());
    }
}
