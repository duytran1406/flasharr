//! Docker stamps the image at packaging time. Native builds use `build.rs`.

use std::sync::LazyLock;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub static COMMIT: LazyLock<String> =
    LazyLock::new(|| stamp("FLASHARR_VCS_REF", env!("FLASHARR_VCS_REF")));
pub static BUILT_AT: LazyLock<String> =
    LazyLock::new(|| stamp("FLASHARR_BUILD_DATE", env!("FLASHARR_BUILD_DATE")));

fn stamp(key: &str, fallback: &str) -> String {
    let value = std::env::var(key).unwrap_or_default();
    match value.trim() {
        "" => fallback.to_owned(),
        stamp => stamp.to_owned(),
    }
}
