//! Dubarr V2 HTTP & SSE adapter.

pub mod client;
pub mod sse;

pub use client::HttpDubbingClient;
pub use sse::{
    build_sse_client, connect_sse, connect_sse_with_client, is_relayable_event,
    parse_dubbing_event, SseClient, SseFrame, SseParser,
};
