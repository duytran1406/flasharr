//! Fixed ceilings for untrusted provider scripts; callers cannot raise them.
use std::time::Duration;

pub const MAX_SCRIPT_BYTES: usize = 256 * 1024;
pub const MAX_ARGUMENT_BYTES: usize = 64 * 1024;
pub const MAX_RESULT_BYTES: usize = 1024 * 1024;
pub const MAX_HEAP_BYTES: usize = 16 * 1024 * 1024;
pub const MAX_STACK_BYTES: usize = 256 * 1024;
pub const MAX_FETCH_BYTES: usize = 512 * 1024;
pub const MAX_FETCHES: usize = 4;
pub const EXECUTION_TIMEOUT: Duration = Duration::from_secs(2);
pub const FETCH_TIMEOUT: Duration = Duration::from_secs(1);
