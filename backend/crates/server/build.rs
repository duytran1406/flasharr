//! Passes the build stamp into the binary.
//!
//! `VCS_REF` (git commit) and `BUILD_DATE` come from the environment of the build,
//! normally as Docker build arguments. Both default to `unknown`.

use std::env;

fn main() {
    let stamps = [
        ("VCS_REF", "FLASHARR_VCS_REF"),
        ("BUILD_DATE", "FLASHARR_BUILD_DATE"),
    ];
    for (source, target) in stamps {
        let value = env::var(source)
            .ok()
            .map(|raw| raw.trim().to_owned())
            .filter(|trimmed| !trimmed.is_empty())
            .unwrap_or_else(|| "unknown".to_owned());
        println!("cargo:rustc-env={target}={value}");
        println!("cargo:rerun-if-env-changed={source}");
    }
    println!("cargo:rerun-if-changed=build.rs");
}
