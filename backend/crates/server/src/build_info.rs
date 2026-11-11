//! What this binary was built from. The values are set by `build.rs`.

/// Version of the `flasharr-server` crate.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// Git commit the binary was built from, or `unknown`.
pub const COMMIT: &str = env!("FLASHARR_VCS_REF");
/// Build date as passed to the build, or `unknown`.
pub const BUILT_AT: &str = env!("FLASHARR_BUILD_DATE");
