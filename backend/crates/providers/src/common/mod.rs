//! Helpers every provider uses. A provider module may import from here, never
//! from another provider (ARCHITECTURE section 2).

pub mod http;
pub mod net_guard;

#[cfg(test)]
mod net_guard_tests;
