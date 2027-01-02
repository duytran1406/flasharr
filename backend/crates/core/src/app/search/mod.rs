//! Search: one session, every source, grouped results in a stable order.
//!
//! The pieces, in the order a search runs:
//!
//! - [`intent`] — what is wanted, and the one query each source gets.
//! - [`fanout`] — calls every source with a deadline and a concurrency cap,
//!   publishing events as answers arrive.
//! - [`group`] — one parse per candidate, then candidates of the same release
//!   become one group.
//! - [`rank`] — one rank per group, from the attributes the row shows.
//! - [`order`] — the stable insertion rule: a shown group never moves.
//! - [`session`] — the state a grab and the Newznab emulation read afterwards.
//! - [`refs`] — the opaque references that keep download URLs server-side.
//! - [`service`] — what the HTTP layer and the emulation call.
//!
//! Nothing here names a provider: the service talks to the `SearchSource` and
//! `CacheChecker` ports only. If a decision needed to know which provider it
//! was dealing with, a port would be missing something.

pub mod fanout;
pub mod group;
pub mod intent;
pub mod order;
pub mod rank;
pub mod refs;
pub mod service;
pub mod session;

pub use fanout::{run_fanout, FanoutConfig};
pub use group::{
    candidate_from_raw, candidate_from_raw_for_source, candidate_from_raw_for_target,
    CandidateGroup, GroupSet,
};
pub use intent::SearchIntent;
pub use order::insert_positions;
pub use rank::{rank_group, rank_groups};
pub use refs::DownloadRefStore;
pub use service::{FanoutFuture, SearchCacheKey, SearchService, StartOutcome, SESSION_RETENTION};
pub use session::{Batch, SearchSession, SourceState, DEFAULT_RETENTION};
