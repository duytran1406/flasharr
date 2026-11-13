//! Fshare search over the crawled catalog (task M3-3).

pub mod markers;
pub mod planner;
pub mod query;
pub mod source;

pub use planner::{plan_full_season, Alternative, Plan, Request, SeasonRepository};
pub use query::expand_query_variants;
pub use source::FshareSearch;
