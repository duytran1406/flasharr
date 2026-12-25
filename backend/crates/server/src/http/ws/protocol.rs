//! Messages on the WebSocket (ARCHITECTURE section 8, `adr/0003`).
//!
//! Every message is one JSON text frame, tagged by `type`. The socket carries
//! subscriptions and events only; commands stay on HTTP.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::http::dto::EventDto;

/// What the browser sends.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(tag = "type", rename_all = "snake_case")]
#[ts(export)]
pub enum ClientMessage {
    /// Start receiving a topic. With `after`, the server first sends what was
    /// published after that sequence number, or `resync` if it no longer can.
    Subscribe {
        topic: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional, type = "number")]
        after: Option<u64>,
    },
    /// Stop receiving a topic.
    Unsubscribe { topic: String },
    /// The answer to `ping`.
    Pong,
}

/// One event within an `events` frame.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct EventItem {
    /// Position in the topic.
    #[ts(type = "number")]
    pub seq: u64,
    pub event: EventDto,
}

/// What the server sends.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(tag = "type", rename_all = "snake_case")]
#[ts(export)]
pub enum ServerMessage {
    /// The subscription is active. `latest` is the newest sequence number of the
    /// topic; keep it to resubscribe after a reconnect.
    Subscribed {
        topic: String,
        #[ts(type = "number")]
        latest: u64,
    },
    /// Everything that changed in one topic during one tick, oldest first, with
    /// only the newest event per item.
    Events {
        topic: String,
        #[ts(type = "number")]
        latest: u64,
        items: Vec<EventItem>,
    },
    /// Events of this topic were missed: reload its data over HTTP.
    Resync { topic: String },
    /// Answer with `pong`. Two unanswered pings close the socket.
    Ping,
    /// The last client message was not understood. The socket stays open.
    Error { message: String },
}

/// The canonical key of a topic name sent by a client, or `None` when it is not
/// a topic this server publishes.
pub fn parse_topic(name: &str) -> Option<String> {
    match name {
        "acquisition" | "settings" | "provider" | "system" | "dubbing" => Some(name.to_owned()),
        _ if name.starts_with("search:") && name.len() > "search:".len() => Some(name.to_owned()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn client_messages_parse_from_their_wire_form() {
        let subscribe: ClientMessage = serde_json::from_value(
            json!({"type": "subscribe", "topic": "acquisition", "after": 4}),
        )
        .unwrap();
        assert_eq!(
            subscribe,
            ClientMessage::Subscribe {
                topic: "acquisition".into(),
                after: Some(4)
            }
        );
        let fresh: ClientMessage =
            serde_json::from_value(json!({"type": "subscribe", "topic": "settings"})).unwrap();
        assert_eq!(
            fresh,
            ClientMessage::Subscribe {
                topic: "settings".into(),
                after: None
            }
        );
        let pong: ClientMessage = serde_json::from_value(json!({"type": "pong"})).unwrap();
        assert_eq!(pong, ClientMessage::Pong);
        assert!(serde_json::from_value::<ClientMessage>(json!({"type": "view"})).is_err());
    }

    #[test]
    fn server_messages_are_tagged_by_type() {
        let resync = serde_json::to_value(ServerMessage::Resync {
            topic: "acquisition".into(),
        })
        .unwrap();
        assert_eq!(resync, json!({"type": "resync", "topic": "acquisition"}));
        assert_eq!(
            serde_json::to_value(ServerMessage::Ping).unwrap(),
            json!({"type": "ping"})
        );
    }

    #[test]
    fn only_known_topics_are_accepted() {
        for good in ["acquisition", "settings", "provider", "system", "dubbing", "search:s1"] {
            assert_eq!(parse_topic(good).as_deref(), Some(good));
        }
        for bad in [
            "",
            "Acquisition",
            "torrent",
            "torrent:qbit-main",
            "torrent:",
            "torrent: ",
            "search:",
            "downloads",
            "other:x",
        ] {
            assert_eq!(parse_topic(bad), None, "{bad:?}");
        }
    }
}
