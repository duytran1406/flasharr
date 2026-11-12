//! The event bus (ARCHITECTURE section 8, `adr/0003`).
//!
//! Publishers call [`EventBus::publish`]. The WebSocket layer in the server crate
//! takes a [`EventBus::receiver`], filters by the topics a socket subscribed to,
//! batches per tick, and uses [`EventBus::replay`] when a client reconnects with
//! the last sequence number it saw.

mod bus;
mod ring;

pub use bus::{Envelope, EventBus, Replay};
