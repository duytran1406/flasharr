//! Dubarr V2 HTTP & SSE adapter.

pub mod client;
pub mod sse;

pub use client::HttpDubbingClient;
pub use sse::{connect_sse, is_relayable_event, parse_dubbing_event, SseFrame, SseParser};
