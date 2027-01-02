//! Direct HTTP/HTTPS and generic debrid link resolver (`KR3.4`).
//!
//! Complements `fshare` and `torbox` by resolving standard `http://` and
//! `https://` direct download and debrid-unrestricted links into range-probed
//! [`flasharr_core::ports::DirectLink`]s for `flasharr-engine`'s multi-segment
//! HTTP downloader, while explicitly yielding `fshare.vn` domains and non-HTTP
//! schemes (`magnet:`, `prowlarr:`, etc.).
//!
//! | File | Holds |
//! |---|---|
//! | `descriptor.rs` | `http_host` plugin descriptor, settings schema, and factory |
//! | `resolver.rs` | `HttpHostResolver` (`LinkResolver`) + SSRF-guarded probe & unrestrict client |
//! | `filename.rs` | RFC 6266 / RFC 5987 `Content-Disposition` & URL filename parser |
//! | `throttle.rs` | Per-host concurrency gate, spacing, and shared 429 cooldown |

pub mod descriptor;
pub mod filename;
pub mod resolver;
pub mod stream_resolver;
mod throttle;

pub use descriptor::{descriptor, HttpHostFactory, PLUGIN};
pub use filename::{extract_filename, parse_content_disposition, sanitize_filename};
pub use resolver::{
    is_fshare_host, parse_content_range_total, parse_custom_headers, HttpHostConfig,
    HttpHostResolver, SsrfPolicy, DEFAULT_PROVIDER_ID, LINK_LIFETIME,
};
pub use stream_resolver::{
    SearchSourceLookup, StreamResolver, STREAM_LINK_LIFETIME, STREAM_PROVIDER_ID,
};
