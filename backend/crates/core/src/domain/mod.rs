//! The vocabulary of Flasharr: what is searched, fetched and tracked.
//!
//! Types here carry data and validate their own invariants. Behaviour lives in
//! `app/`, except the acquisition state machine ([`acquisition::transition`]).

pub mod acquisition;
pub mod error;
pub mod event;
pub mod ids;
pub mod info_hash;
pub mod locator;
pub mod media;
pub mod media_probe;
pub mod plan;
pub mod release;
pub mod search;
pub mod source_contract;
pub mod time;

pub use acquisition::{
    AcquisitionEvent, AcquisitionFile, AcquisitionState, InvalidTransition, transition,
};
pub use error::{CoreError, ErrorClass, FieldError};
pub use ids::{AcquisitionId, CandidateId, ClientId, ProviderId, SearchId, SourceId};
pub use info_hash::InfoHash;
pub use locator::{Locator, SensitiveUrl, StreamFormat, StreamHeader};
pub use time::Timestamp;

pub mod youtube;
