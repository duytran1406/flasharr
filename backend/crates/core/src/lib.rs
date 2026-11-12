//! Domain types, ports (traits) and application services.
//!
//! This crate must not depend on an HTTP, database or web framework crate:
//! see `docs/refactor/ARCHITECTURE.md` section 2.

pub mod app;
pub mod domain;
pub mod ports;

#[cfg(any(test, feature = "testing"))]
pub mod testing;
